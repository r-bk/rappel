use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use rappel_render::{Acquired, Wait};
use rustix::time::{ClockId, clock_gettime};

const LATE: Duration = Duration::from_millis(250);
const SPAN: Duration = Duration::from_secs(10);
const NAP: Duration = Duration::from_millis(1);
const PRESSURE: &str = "/proc/pressure";

#[derive(Default)]
pub struct Slowness {
    since: Option<Instant>,
    turn: Option<Clock>,
    ended: Option<Instant>,
    kept: Duration,
    asked: bool,
    typed: Option<Instant>,
    last_input: Option<Instant>,
    waits: Waits,
    seen: Seen,
}

#[derive(Clone, Copy)]
pub struct Clock {
    at: Instant,
    cpu: Duration,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Seen {
    input: Duration,
    input_before: Duration,
    turn: Duration,
    turn_cpu: Duration,
    waits: Waits,
    answer: Duration,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct Waits {
    images: Duration,
    gpu: Duration,
    skipped: u32,
}

impl Clock {
    pub fn now() -> Clock {
        let cpu = clock_gettime(ClockId::ThreadCPUTime);
        Clock {
            at: Instant::now(),
            cpu: Duration::new(cpu.tv_sec as u64, cpu.tv_nsec as u32),
        }
    }
}

impl Slowness {
    pub fn start_turn(&mut self, now: Clock, input: Option<Duration>) {
        self.turn = Some(now);
        let slept = self
            .ended
            .is_none_or(|ended| now.at.saturating_duration_since(ended) >= NAP);
        if slept {
            self.kept = Duration::ZERO;
        }
        let Some(input) = input else {
            return;
        };
        self.count_input(now.at);
        if self.asked {
            self.typed.get_or_insert(now.at);
        }
        if input >= LATE {
            self.notice(now.at);
            if input > self.seen.input {
                self.seen.input = input;
                self.seen.input_before = input.saturating_sub(self.kept);
            }
        }
    }

    pub fn end_turn(&mut self, now: Clock) {
        let Some(start) = self.turn.take() else {
            return;
        };
        self.ended = Some(now.at);
        self.kept = now.at.saturating_duration_since(start.at);
        if self.kept >= LATE {
            self.notice(now.at);
            if self.kept > self.seen.turn {
                self.seen.turn = self.kept;
                self.seen.turn_cpu = now.cpu.saturating_sub(start.cpu);
            }
        }
        let waits = std::mem::take(&mut self.waits);
        if self.since.is_some() {
            self.seen.waits.images += waits.images;
            self.seen.waits.gpu += waits.gpu;
            self.seen.waits.skipped += waits.skipped;
        }
    }

    pub fn wait_for_image(&mut self, now: Instant, wait: Wait, acquired: Acquired) {
        match wait.gpu {
            true => self.waits.gpu += wait.time,
            false => self.waits.images += wait.time,
        }
        self.waits.skipped += u32::from(acquired == Acquired::Skipped);
        let seen = self
            .last_input
            .is_some_and(|at| now.saturating_duration_since(at) <= wait.time + LATE);
        if wait.time >= LATE && seen {
            self.notice(now);
        }
    }

    pub fn ask_frame(&mut self, now: Instant) {
        self.asked = true;
        let recent = |at: Instant| now.saturating_duration_since(at) < LATE;
        if self.last_input.is_some_and(recent) {
            self.typed.get_or_insert(now);
        }
    }

    pub fn answer_frame(&mut self, now: Instant) {
        self.wait_for_answer(now);
        self.asked = false;
        self.typed = None;
    }

    pub fn count_input(&mut self, now: Instant) {
        self.last_input = Some(now);
    }

    pub fn forget_input(&mut self) {
        self.typed = None;
        self.last_input = None;
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.since.map(|since| since + SPAN)
    }

    pub fn report(&mut self, now: Instant) {
        if self.deadline().is_some_and(|deadline| now >= deadline) {
            self.wait_for_answer(now);
            self.log();
            self.since = None;
            self.seen = Seen::default();
        }
    }

    fn wait_for_answer(&mut self, now: Instant) {
        let Some(typed) = self.typed else {
            return;
        };
        let answer = now
            .saturating_duration_since(typed)
            .saturating_sub(self.kept);
        if answer >= LATE {
            self.seen.answer = self.seen.answer.max(answer);
            self.notice(now);
        }
    }

    fn notice(&mut self, now: Instant) {
        if self.since.is_none() {
            self.since = Some(now);
        }
    }

    fn log(&self) {
        let seen = &self.seen;
        tracing::warn!(
            input_late_ms = seen.input.as_millis(),
            input_late_before_rappel_ms = seen.input_before.as_millis(),
            longest_turn_ms = seen.turn.as_millis(),
            longest_turn_cpu_ms = seen.turn_cpu.as_millis(),
            waited_for_images_ms = seen.waits.images.as_millis(),
            waited_for_gpu_ms = seen.waits.gpu.as_millis(),
            skipped_frames = seen.waits.skipped,
            compositor_answer_ms = seen.answer.as_millis(),
            cpu_pressure = pressure("cpu"),
            memory_pressure = pressure("memory"),
            io_pressure = pressure("io"),
            "rappel was slow within the last 10 seconds"
        );
    }
}

impl Drop for Slowness {
    fn drop(&mut self) {
        if self.since.is_some() {
            self.log();
        }
    }
}

fn pressure(resource: &str) -> Option<f64> {
    let text = fs::read_to_string(Path::new(PRESSURE).join(resource)).ok()?;
    share(&text)
}

fn share(text: &str) -> Option<f64> {
    let line = text.lines().find(|line| line.starts_with("some "))?;
    let share = line
        .split(' ')
        .find_map(|field| field.strip_prefix("avg10="))?;
    share.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::from_secs(100);

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    struct Loop {
        slowness: Slowness,
        epoch: Instant,
        at: Duration,
        cpu: Duration,
    }

    impl Loop {
        fn new() -> Loop {
            Loop {
                slowness: Slowness::default(),
                epoch: Instant::now(),
                at: START,
                cpu: Duration::ZERO,
            }
        }

        fn now(&self) -> Instant {
            self.epoch + self.at
        }

        fn clock(&self) -> Clock {
            Clock {
                at: self.now(),
                cpu: self.cpu,
            }
        }

        fn wake(&mut self, after: u64, input: Option<u64>) {
            self.at += ms(after);
            self.slowness.start_turn(self.clock(), input.map(ms));
        }

        fn work(&mut self, time: u64, cpu: u64) {
            self.at += ms(time);
            self.cpu += ms(cpu);
            self.slowness.end_turn(self.clock());
        }
    }

    // Exercises a rappel that is fast, which logs nothing.
    // Simulates a key that comes at once, whose frame waits a little for its
    // image and is answered soon, then a window that nobody sees: its frame
    // goes unanswered for a minute, without a key or after the focus left.
    #[test]
    fn notices_nothing_while_rappel_is_fast() {
        let mut rappel = Loop::new();
        // The frame of the key comes and goes in time.
        rappel.wake(5_000, Some(2));
        let wait = Wait {
            time: ms(3),
            gpu: false,
        };
        rappel
            .slowness
            .wait_for_image(rappel.now(), wait, Acquired::Ready);
        rappel.slowness.ask_frame(rappel.now());
        rappel.work(8, 5);
        rappel.wake(16, None);
        rappel.slowness.answer_frame(rappel.now());
        rappel.work(8, 5);
        // A frame long after the last key is not timed.
        rappel.wake(5_000, None);
        rappel.slowness.ask_frame(rappel.now());
        rappel.work(8, 5);
        rappel.wake(60_000, None);
        rappel.slowness.answer_frame(rappel.now());
        // Neither is one after the focus left, which the last key made.
        rappel.work(8, 5);
        rappel.wake(10, Some(1));
        rappel.slowness.forget_input();
        rappel.slowness.ask_frame(rappel.now());
        rappel.work(8, 5);
        rappel.wake(60_000, None);
        rappel.slowness.answer_frame(rappel.now());
        assert_eq!(rappel.slowness.deadline(), None);
        assert_eq!(rappel.slowness.seen, Seen::default());
    }

    // Exercises the wait for an image, and the key that comes during it.
    // Simulates images that come back late with an idle GPU, then a GPU that
    // is late itself.
    #[test]
    fn tells_a_late_image_from_a_late_gpu() {
        let mut rappel = Loop::new();
        rappel.wake(1_000, None);
        let late = |gpu| Wait {
            time: ms(1_000),
            gpu,
        };
        rappel
            .slowness
            .wait_for_image(rappel.now(), late(false), Acquired::Skipped);
        rappel.work(1_003, 2);
        // The key was pressed 800 ms ago, all of them within the last turn.
        rappel.wake(0, Some(800));
        rappel
            .slowness
            .wait_for_image(rappel.now(), late(true), Acquired::Skipped);
        rappel.work(1_001, 1);
        assert_eq!(
            rappel.slowness.seen,
            Seen {
                input: ms(800),
                turn: ms(1_003),
                turn_cpu: ms(2),
                waits: Waits {
                    images: ms(1_000),
                    gpu: ms(1_000),
                    skipped: 2,
                },
                ..Seen::default()
            }
        );
    }

    // Exercises a late image that keeps no turn, since another thread waits
    // for it. It counts only when someone uses rappel.
    // Simulates images that take 600 ms, long after the last key, then right
    // after one.
    #[test]
    fn notices_a_late_image_after_a_key() {
        let mut rappel = Loop::new();
        let wait = Wait {
            time: ms(600),
            gpu: false,
        };
        rappel.wake(1_000, Some(1));
        rappel.work(1, 1);
        rappel.wake(60_000, None);
        rappel
            .slowness
            .wait_for_image(rappel.now(), wait, Acquired::Ready);
        rappel.work(1, 1);
        assert_eq!(rappel.slowness.deadline(), None);
        // The key comes just before the wait, and rappel draws its echo.
        rappel.wake(1_000, Some(1));
        rappel.work(1, 1);
        rappel.wake(610, None);
        rappel
            .slowness
            .wait_for_image(rappel.now(), wait, Acquired::Ready);
        rappel.work(1, 1);
        assert_eq!(rappel.slowness.seen.waits.images, ms(600));
        assert_eq!(rappel.slowness.seen.input, ms(0));
    }

    // Exercises a late image after a request that is no key of the window.
    // Simulates the hotkey, which shows the band 20 ms before its first image
    // starts to take 600 ms.
    #[test]
    fn notices_a_late_image_after_a_request() {
        let mut rappel = Loop::new();
        let wait = Wait {
            time: ms(600),
            gpu: false,
        };
        rappel.wake(60_000, None);
        rappel.slowness.count_input(rappel.now());
        rappel.work(1, 1);
        rappel.wake(620, None);
        rappel
            .slowness
            .wait_for_image(rappel.now(), wait, Acquired::Ready);
        rappel.work(1, 1);
        assert_eq!(rappel.slowness.seen.waits.images, ms(600));
    }

    // Exercises a key that was late before rappel could read it.
    // Simulates a compositor that passes a key on after 500 ms, while rappel
    // sleeps, 4 s after a turn of 600 ms that has no part in it. Then a key
    // that is later, but only by a turn that has just ended.
    #[test]
    fn tells_a_key_that_came_late() {
        let mut rappel = Loop::new();
        rappel.wake(1_000, None);
        rappel.work(600, 4);
        rappel.wake(4_000, Some(500));
        assert_eq!(rappel.slowness.seen.input, ms(500));
        assert_eq!(rappel.slowness.seen.input_before, ms(500));
        // Both numbers are of the latest key.
        rappel.work(900, 4);
        rappel.wake(0, Some(850));
        assert_eq!(rappel.slowness.seen.input, ms(850));
        assert_eq!(rappel.slowness.seen.input_before, ms(0));
    }

    // Exercises the wait for the compositor to ask for the next frame.
    // Simulates a click that rappel draws, whose frame is answered after
    // 700 ms, a key that comes while an older frame is unanswered, and a
    // turn of 600 ms that keeps rappel from reading an answer, which is not
    // the compositor's time.
    #[test]
    fn counts_a_late_answer_after_a_key() {
        let mut rappel = Loop::new();
        rappel.wake(1_000, Some(1));
        rappel.slowness.ask_frame(rappel.now());
        rappel.work(0, 0);
        rappel.wake(700, None);
        rappel.slowness.answer_frame(rappel.now());
        assert_eq!(rappel.slowness.seen.answer, ms(700));
        // A key counts from its own time, not from that of the frame.
        rappel.slowness.seen = Seen::default();
        rappel.wake(5_000, None);
        rappel.slowness.ask_frame(rappel.now());
        rappel.work(0, 0);
        rappel.wake(2_000, Some(1));
        rappel.work(0, 0);
        rappel.wake(400, None);
        rappel.slowness.answer_frame(rappel.now());
        assert_eq!(rappel.slowness.seen.answer, ms(400));
        // The next answer waits for rappel itself.
        rappel.slowness.seen = Seen::default();
        rappel.slowness.ask_frame(rappel.now());
        rappel.work(0, 0);
        rappel.wake(100, Some(1));
        rappel.work(600, 600);
        rappel.wake(0, None);
        rappel.slowness.answer_frame(rappel.now());
        assert_eq!(rappel.slowness.seen.answer, ms(0));
    }

    // Exercises the time of the report, and what it leaves behind.
    // Simulates one slow turn, with a report asked for before and after the
    // 10 s that it covers.
    #[test]
    fn reports_once_per_span() {
        let mut rappel = Loop::new();
        rappel.wake(1_000, None);
        rappel.work(400, 400);
        assert_eq!(rappel.slowness.deadline(), Some(rappel.now() + SPAN));
        // Nothing goes before the end of the span.
        rappel.slowness.report(rappel.now() + SPAN - ms(1));
        assert_eq!(rappel.slowness.seen.turn, ms(400));
        // The report clears what it covers.
        rappel.slowness.report(rappel.now() + SPAN);
        assert_eq!(rappel.slowness.deadline(), None);
        assert_eq!(rappel.slowness.seen, Seen::default());
    }

    // Exercises the share of time that programs waited for a resource.
    // Simulates the file of the kernel, and a kernel without it.
    #[test]
    fn reads_the_pressure_on_a_resource() {
        let text = "some avg10=12.34 avg60=5.00 avg300=1.00 total=1\nfull avg10=0.00 avg60=0.00";
        assert_eq!(share(text), Some(12.34));
        assert_eq!(share(""), None);
    }
}
