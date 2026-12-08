use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use rappel_sysmon::{Options, Program, Reading, Sampler};

use crate::claude::activity::{Activity, Watch};

pub struct Sampling {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub options: Options,
    pub programs: bool,
    pub claude: bool,
}

#[derive(Default)]
pub struct Sample {
    pub reading: Reading,
    pub programs: Vec<Program>,
    pub scanned: bool,
    pub claude: Option<Activity>,
    run: u64,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    wanted: Option<Wanted>,
    changes: u64,
    run: u64,
    samples: VecDeque<Sample>,
    spare: Vec<Sample>,
    closing: bool,
}

#[derive(Default)]
struct Schedule {
    run: Option<u64>,
    at: Option<Instant>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Sampling {
    pub fn start(
        sampler: impl Sampler + Send + 'static,
        mut watch: Watch,
        wake: impl Fn() + Send + 'static,
    ) -> Option<Sampling> {
        let shared = Arc::new(Shared::default());
        let kept = shared.clone();
        let spawned = thread::Builder::new()
            .name("sysmon".to_owned())
            .spawn(move || sample(sampler, &mut watch, &kept, &wake));
        match spawned {
            Ok(thread) => Some(Sampling {
                shared,
                thread: Some(thread),
            }),
            Err(error) => {
                tracing::warn!(%error, "cannot start the thread of the system monitor, so its panel stays empty");
                None
            }
        }
    }

    pub fn want(&self, wanted: Option<&Wanted>) {
        let mut state = self.shared.lock();
        state.wanted = wanted.cloned();
        state.changes += 1;
        self.shared.changed.notify_one();
    }

    pub fn start_over(&self) {
        let mut state = self.shared.lock();
        state.run += 1;
        let State { samples, spare, .. } = &mut *state;
        spare.extend(samples.drain(..));
        self.shared.changed.notify_one();
    }

    pub fn take(&self) -> Option<Sample> {
        self.shared.lock().samples.pop_front()
    }

    pub fn give_back(&self, sample: Sample) {
        self.shared.lock().spare.push(sample);
    }
}

impl Drop for Sampling {
    fn drop(&mut self) {
        self.shared.lock().closing = true;
        self.shared.changed.notify_one();
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            tracing::warn!("the thread of the system monitor panicked");
        }
    }
}

impl Schedule {
    fn change(&mut self, old: Option<&Wanted>, new: Option<&Wanted>) {
        let alike = |(old, new): (&Wanted, &Wanted)| {
            let (old_options, new_options) = (&old.options, &new.options);
            old_options.cards == new_options.cards
                && old_options.per_core == new_options.per_core
                && old.programs == new.programs
                && old.claude == new.claude
        };
        if !old.zip(new).is_some_and(alike) {
            self.at = None;
        }
    }

    fn due(&self, run: u64, interval: Duration, now: Instant) -> Instant {
        match self.at {
            Some(at) if self.run == Some(run) => at + interval,
            _ => now,
        }
    }

    fn sampled(&mut self, run: u64, now: Instant) -> bool {
        let fresh = self.run != Some(run);
        self.run = Some(run);
        self.at = Some(now);
        fresh
    }
}

fn sample(mut sampler: impl Sampler, watch: &mut Watch, shared: &Shared, wake: &impl Fn()) {
    let mut wanted: Option<Wanted> = None;
    let mut seen = 0;
    let mut schedule = Schedule::default();
    let mut scanned = false;
    let mut state = shared.lock();
    loop {
        if state.closing {
            return;
        }
        if state.changes != seen {
            seen = state.changes;
            schedule.change(wanted.as_ref(), state.wanted.as_ref());
            wanted.clone_from(&state.wanted);
        }
        let Some(Wanted {
            options,
            programs,
            claude,
        }) = &wanted
        else {
            state = shared
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        let now = Instant::now();
        let due = schedule.due(state.run, options.interval, now);
        if now < due {
            state = shared
                .changed
                .wait_timeout(state, due - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
            continue;
        }
        let run = state.run;
        let mut sample = state.spare.pop().unwrap_or_default();
        drop(state);
        if schedule.sampled(run, now) {
            sampler.reset();
            scanned = false;
        }
        sampler.read(options, now, &mut sample.reading);
        if *programs {
            sampler.read_programs(now, &mut sample.programs);
        } else {
            sample.programs.clear();
            if scanned {
                sampler.forget_programs();
            }
        }
        sample.scanned = *programs;
        scanned = *programs;
        sample.claude = claude.then(|| watch.read(SystemTime::now()));
        sample.run = run;
        state = shared.lock();
        if state.run == run {
            state.samples.push_back(sample);
            wake();
        } else {
            state.spare.push(sample);
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::{
        fs,
        path::PathBuf,
        sync::mpsc::{self, Receiver},
    };

    use rappel_store::{ClaudeLimits, ClaudeStore, ClaudeWindow};
    use rappel_sysmon::Card;

    use super::*;

    const WAIT: Duration = Duration::from_secs(10);
    const HOUR: Duration = Duration::from_secs(3600);

    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct Counts {
        pub reads: usize,
        pub resets: usize,
        pub scans: usize,
        pub forgets: usize,
    }

    #[derive(Clone)]
    pub struct Counter(pub Arc<Mutex<Counts>>);

    impl Sampler for Counter {
        fn read(&mut self, _: &Options, _: Instant, reading: &mut Reading) {
            self.0.lock().unwrap().reads += 1;
            reading.cpu = Some(0.5);
        }

        fn reset(&mut self) {
            self.0.lock().unwrap().resets += 1;
        }

        fn read_programs(&mut self, _: Instant, programs: &mut Vec<Program>) {
            self.0.lock().unwrap().scans += 1;
            programs.clear();
            programs.push(Program {
                name: "sh".into(),
                processes: 1,
                cpu: Some(0.25),
                memory: 4096,
                disk: None,
            });
        }

        fn forget_programs(&mut self) {
            self.0.lock().unwrap().forgets += 1;
        }
    }

    pub fn counted() -> (Counter, Arc<Mutex<Counts>>) {
        let counts = Arc::new(Mutex::new(Counts::default()));
        (Counter(counts.clone()), counts)
    }

    pub fn woken() -> (impl Fn() + Clone + Send + 'static, Receiver<()>) {
        let (sender, receiver) = mpsc::channel();
        let wake = move || {
            let _ = sender.send(());
        };
        (wake, receiver)
    }

    fn hourly() -> Wanted {
        Wanted {
            options: Options {
                interval: HOUR,
                ..Options::default()
            },
            programs: false,
            claude: false,
        }
    }

    fn unwatched() -> Watch {
        Watch::at(PathBuf::from("/proc"), None, None)
    }

    fn counts(counts: &Arc<Mutex<Counts>>) -> (usize, usize) {
        let counts = counts.lock().unwrap();
        (counts.reads, counts.resets)
    }

    // Exercises the samples that the thread takes and hands over.
    // Simulates a sample every hour, so that only the samples taken at
    // once come within the test: the first one, one after a change of
    // the cards, and one after a start over.
    #[test]
    fn samples_at_once_when_what_to_read_changes() {
        let (counter, counted) = counted();
        let (wake, woken) = woken();
        let sampling = Sampling::start(counter, unwatched(), wake).unwrap();
        // The first sample comes at once, after a reset of the sampler,
        // and wakes the main loop.
        let mut wanted = hourly();
        sampling.want(Some(&wanted));
        woken.recv_timeout(WAIT).unwrap();
        let sample = sampling.take().unwrap();
        assert_eq!(sample.reading.cpu, Some(0.5));
        assert_eq!(counts(&counted), (1, 1));
        sampling.give_back(sample);
        assert!(sampling.take().is_none());
        // Fewer cards are read at once, without a reset.
        wanted.options.cards = vec![Card::Cpu];
        sampling.want(Some(&wanted));
        woken.recv_timeout(WAIT).unwrap();
        assert!(sampling.take().is_some());
        assert_eq!(counts(&counted), (2, 1));
        // A start over resets the sampler before its first sample.
        sampling.start_over();
        woken.recv_timeout(WAIT).unwrap();
        assert!(sampling.take().is_some());
        assert_eq!(counts(&counted), (3, 2));
        // A pause takes no sample.
        sampling.want(None);
        drop(sampling);
        assert_eq!(counts(&counted), (3, 2));
    }

    // Exercises the samples of an earlier run.
    // Simulates a sample that the main loop has not taken yet when
    // sampling starts over.
    #[test]
    fn drops_the_samples_of_an_earlier_run() {
        let (counter, _) = counted();
        let (wake, woken) = woken();
        let sampling = Sampling::start(counter, unwatched(), wake).unwrap();
        // A sample waits for the main loop.
        sampling.want(Some(&hourly()));
        woken.recv_timeout(WAIT).unwrap();
        // A start over drops it.
        sampling.start_over();
        let first = sampling.take();
        assert!(first.is_none_or(|sample| sample.run == 1));
    }

    // Exercises the scan of the programs.
    // Simulates a sample every hour that asks for the programs, then one
    // that no longer does, in the sample that the main loop gave back.
    #[test]
    fn scans_the_programs_only_while_asked() {
        let (counter, counted) = counted();
        let (wake, woken) = woken();
        let sampling = Sampling::start(counter, unwatched(), wake).unwrap();
        // A sample that asks for the programs scans them too.
        let mut wanted = Wanted {
            programs: true,
            ..hourly()
        };
        sampling.want(Some(&wanted));
        woken.recv_timeout(WAIT).unwrap();
        let sample = sampling.take().unwrap();
        assert!(sample.scanned);
        assert_eq!(sample.programs.len(), 1);
        sampling.give_back(sample);
        // One that no longer asks for them comes at once, without them,
        // and the sampler forgets its last scan.
        wanted.programs = false;
        sampling.want(Some(&wanted));
        woken.recv_timeout(WAIT).unwrap();
        let sample = sampling.take().unwrap();
        assert!(!sample.scanned);
        assert!(sample.programs.is_empty());
        let counts = counted.lock().unwrap();
        assert_eq!((counts.scans, counts.forgets), (1, 1));
    }

    // Exercises the reading of Claude Code.
    // Simulates a sample every hour that asks for it, with limits that
    // the status line reported, then one that no longer does, in the
    // sample that the main loop gave back.
    #[test]
    fn reads_claude_code_only_while_asked() {
        let dir =
            std::env::temp_dir().join(format!("rappel-sampling-claude-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let resets = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;
        let path = dir.join("claude.db");
        ClaudeStore::open(&path)
            .unwrap()
            .set_limits(ClaudeLimits {
                five_hour: Some(ClaudeWindow {
                    used: 42.0,
                    resets_at: resets,
                }),
                seven_day: None,
            })
            .unwrap();
        let (counter, _) = counted();
        let (wake, woken) = woken();
        let watch = Watch::at(PathBuf::from("/proc"), None, Some(path));
        let sampling = Sampling::start(counter, watch, wake).unwrap();
        // A sample that asks for Claude Code reads its limits.
        let mut wanted = Wanted {
            claude: true,
            ..hourly()
        };
        sampling.want(Some(&wanted));
        woken.recv_timeout(WAIT).unwrap();
        let sample = sampling.take().unwrap();
        let used = sample
            .claude
            .and_then(|claude| claude.five_hour)
            .map(|limit| limit.used);
        assert_eq!(used, Some(42.0));
        sampling.give_back(sample);
        // One that no longer asks comes at once, without them.
        wanted.claude = false;
        sampling.want(Some(&wanted));
        woken.recv_timeout(WAIT).unwrap();
        assert_eq!(sampling.take().unwrap().claude, None);
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises when the next sample is due.
    // Simulates a first sample, a change of the interval alone, a change
    // of the cards, of the cores and of the scan, a pause, and a new run.
    #[test]
    fn keeps_the_time_of_the_last_sample_unless_the_reads_change() {
        let start = Instant::now();
        let second = Duration::from_secs(1);
        let mut schedule = Schedule::default();
        let wanted = |options: Options, programs| Wanted {
            options,
            programs,
            claude: false,
        };
        let options = Options::default();
        let first = wanted(options.clone(), false);
        // Before the first sample, the next one is due at once, and it is
        // the first of its run.
        schedule.change(None, Some(&first));
        assert_eq!(schedule.due(0, second, start), start);
        assert!(schedule.sampled(0, start));
        // After it, the next one is due an interval later, and it is not
        // the first of its run.
        assert_eq!(schedule.due(0, second, start), start + second);
        // A change of the interval alone counts it from the last sample.
        let quicker = Options {
            interval: second / 4,
            ..options.clone()
        };
        schedule.change(Some(&first), Some(&wanted(quicker, false)));
        assert_eq!(schedule.due(0, second / 4, start), start + second / 4);
        assert!(!schedule.sampled(0, start + second / 4));
        // A change of the cards, of the cores, of the scan or of the
        // reading of Claude Code samples at once.
        let now = start + second / 2;
        let fewer = Options {
            cards: vec![Card::Cpu],
            ..options.clone()
        };
        let cores = Options {
            per_core: true,
            ..options.clone()
        };
        let claude = Wanted {
            claude: true,
            ..first.clone()
        };
        for changed in [
            wanted(fewer, false),
            wanted(cores, false),
            wanted(options.clone(), true),
            claude,
        ] {
            schedule.change(Some(&first), Some(&changed));
            assert_eq!(schedule.due(0, second, now), now);
            schedule.sampled(0, now);
        }
        // So does the end of a pause.
        schedule.change(Some(&first), None);
        schedule.change(None, Some(&first));
        assert_eq!(schedule.due(0, second, now), now);
        schedule.sampled(0, now);
        // A new run samples at once, and its first sample says so.
        assert_eq!(schedule.due(1, second, now), now);
        assert!(schedule.sampled(1, now));
    }
}
