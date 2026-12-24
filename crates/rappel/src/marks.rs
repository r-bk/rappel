use std::time::{Duration, Instant};

use rappel_text::DOTS_STEPS;
use rappel_ui::{Mark, Status};
use rappel_vt::{BlockKind, ProgramState, ProgramStatus, Progress};

use crate::toggle::Motion;

const STALE: Duration = Duration::from_secs(15);
const SPIN: Duration = Duration::from_secs(4);
const CLAUDE_CODE: &str = "claude-code";

#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    progress: Option<(Progress, Instant)>,
    state: Option<(ProgramState, Option<BlockKind>)>,
    status: Option<Status>,
    unseen: bool,
    attention: bool,
    claude: bool,
}

impl Marks {
    pub fn set_progress(&mut self, progress: Option<Progress>, now: Instant) -> bool {
        let shown = self.progress.map(|(shown, _)| shown);
        let kept = shown.and_then(Progress::value);
        self.progress = progress.map(|progress| match progress {
            Progress::Paused(None) => (Progress::Paused(kept), now),
            progress => (progress, now),
        });
        self.progress.map(|(progress, _)| progress) != shown
    }

    pub fn set_status(&mut self, status: Option<&ProgramStatus>, seen: bool) -> (bool, bool) {
        let before = self.mark();
        let state = status.map(|status| (status.state, status.kind));
        let turned = state != self.state;
        self.state = state;
        self.status = status.and_then(|status| match status.state {
            ProgramState::Idle => None,
            ProgramState::Working => Some(Status::Working(status.progress)),
            ProgramState::Blocked => Some(Status::Blocked),
            ProgramState::Done => Some(Status::Done),
            ProgramState::Error => Some(Status::Error),
        });
        if turned {
            self.unseen = !seen;
            if !seen && matches!(self.status, Some(Status::Blocked | Status::Error)) {
                self.attention = true;
            }
        }
        (self.mark() != before, turned)
    }

    pub fn set_program(&mut self, program: Option<&str>) -> bool {
        let claude = program == Some(CLAUDE_CODE);
        std::mem::replace(&mut self.claude, claude) != claude
    }

    pub fn runs_claude(&self) -> bool {
        self.claude
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.progress.map(|(_, at)| at + STALE)
    }

    pub fn expire(&mut self, now: Instant) -> bool {
        let stale = self.deadline().is_some_and(|deadline| deadline <= now);
        if stale {
            self.progress = None;
        }
        stale
    }

    pub fn call(&mut self) -> bool {
        !std::mem::replace(&mut self.attention, true)
    }

    pub fn seen(&mut self) {
        self.attention = false;
        self.unseen = false;
    }

    pub fn mark(&self) -> Mark {
        let status = match self.status {
            Some(Status::Done | Status::Error) if !self.unseen => None,
            status => status,
        };
        Mark {
            progress: self.progress.map(|(progress, _)| progress),
            status,
            attention: self.attention,
            agent: self.claude,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Spin {
    start: Instant,
    motion: Motion,
}

impl Spin {
    pub fn new(start: Instant) -> Spin {
        Spin {
            start,
            motion: Motion::default(),
        }
    }

    pub fn set_motion(&mut self, motion: Motion) {
        self.motion = motion;
    }

    pub fn turn(&self, now: Instant) -> u8 {
        if self.motion != Motion::Full {
            return DOTS_STEPS - 1;
        }
        let steps = self.elapsed(now) / step().as_nanos();
        u8::try_from(steps % u128::from(DOTS_STEPS)).unwrap_or_default()
    }

    pub fn deadline(&self, now: Instant) -> Option<Instant> {
        if self.motion != Motion::Full {
            return None;
        }
        let into = self.elapsed(now) % step().as_nanos();
        Some(now + step() - Duration::from_nanos(u64::try_from(into).unwrap_or_default()))
    }

    fn elapsed(&self, now: Instant) -> u128 {
        now.saturating_duration_since(self.start).as_nanos()
    }
}

fn step() -> Duration {
    SPIN / u32::from(DOTS_STEPS)
}

pub fn gather(marks: impl IntoIterator<Item = Mark>) -> Mark {
    marks
        .into_iter()
        .fold(Mark::default(), |gathered, mark| Mark {
            progress: gathered.progress.or(mark.progress),
            status: match (gathered.status, mark.status) {
                (Some(kept), Some(status)) if need(status) > need(kept) => Some(status),
                (kept, status) => kept.or(status),
            },
            attention: gathered.attention || mark.attention,
            agent: gathered.agent || mark.agent,
        })
}

fn need(status: Status) -> u8 {
    match status {
        Status::Working(_) => 0,
        Status::Done => 1,
        Status::Blocked => 2,
        Status::Error => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the progress of a tab: a pause without a value keeps the
    // value shown before, a progress without a report for 15 s goes, a new
    // report starts the 15 s again, and only a report that changes what
    // the tab shows says so.
    // Simulates a copy that runs, pauses twice, runs on and stalls.
    #[test]
    fn keeps_the_value_through_a_pause_and_drops_a_stale_progress() {
        let start = Instant::now();
        let mut marks = Marks::default();
        assert_eq!(marks.deadline(), None);
        assert!(marks.set_progress(Some(Progress::Normal(40)), start));
        // A pause without a value keeps the 40, and the same pause again
        // changes nothing that shows.
        let paused = start + Duration::from_secs(10);
        assert!(marks.set_progress(Some(Progress::Paused(None)), paused));
        assert_eq!(marks.mark().progress, Some(Progress::Paused(Some(40))));
        assert!(!marks.set_progress(Some(Progress::Paused(None)), paused));
        // The pause started the 15 s again.
        assert_eq!(marks.deadline(), Some(paused + STALE));
        assert!(!marks.expire(start + STALE));
        assert!(marks.mark().progress.is_some());
        // Without a report for 15 s, the progress goes.
        assert!(marks.expire(paused + STALE));
        assert_eq!(marks.mark().progress, None);
        assert_eq!(marks.deadline(), None);
        assert!(!marks.expire(paused + STALE));
        // A report of no progress removes it at once, and again changes
        // nothing.
        marks.set_progress(Some(Progress::Indeterminate), paused);
        assert!(marks.set_progress(None, paused));
        assert_eq!(marks.mark().progress, None);
        assert!(!marks.set_progress(None, paused));
    }

    fn status(state: ProgramState, kind: Option<BlockKind>) -> ProgramStatus {
        ProgramStatus {
            state,
            kind,
            progress: None,
            app: None,
            title: None,
            message: None,
        }
    }

    // Exercises the status of a tab: idle shows nothing, working and
    // blocked show while they last, done and error until the tab shows,
    // blocked and error that come while the tab does not show want the
    // user, and only a new state or kind counts as a turn.
    // Simulates Claude Code in a tab that does not show: it works, waits
    // for a permission, asks a question, works again with a share, is done,
    // and fails in a second session that the user looks at.
    #[test]
    fn shows_the_status_of_a_program() {
        let mut marks = Marks::default();
        // Idle is a turn that shows nothing.
        assert_eq!(
            marks.set_status(Some(&status(ProgramState::Idle, None)), false),
            (false, true)
        );
        // Working shows the dots.
        let working = status(ProgramState::Working, None);
        assert_eq!(marks.set_status(Some(&working), false), (true, true));
        assert_eq!(marks.mark().status, Some(Status::Working(None)));
        assert!(!marks.mark().attention);
        // A permission, then a question: each a turn that wants the user.
        let permission = status(ProgramState::Blocked, Some(BlockKind::Permission));
        assert_eq!(marks.set_status(Some(&permission), false), (true, true));
        assert_eq!(marks.mark().status, Some(Status::Blocked));
        assert!(marks.mark().attention);
        let question = status(ProgramState::Blocked, Some(BlockKind::Question));
        assert_eq!(marks.set_status(Some(&question), false), (false, true));
        // The user looks: the line goes, the block stays.
        marks.seen();
        assert_eq!(marks.mark().status, Some(Status::Blocked));
        assert!(!marks.mark().attention);
        // A new share of the same state is no turn.
        let share = |progress| ProgramStatus {
            progress: Some(progress),
            ..working.clone()
        };
        assert_eq!(marks.set_status(Some(&share(10)), false), (true, true));
        assert_eq!(marks.set_status(Some(&share(20)), false), (true, false));
        assert_eq!(marks.mark().status, Some(Status::Working(Some(20))));
        // Done shows until the tab shows.
        let done = status(ProgramState::Done, None);
        assert_eq!(marks.set_status(Some(&done), false), (true, true));
        assert_eq!(marks.mark().status, Some(Status::Done));
        assert!(!marks.mark().attention);
        marks.seen();
        assert_eq!(marks.mark().status, None);
        // A failure while the tab shows wants nothing, and a clear is a
        // turn.
        let error = status(ProgramState::Error, None);
        assert_eq!(marks.set_status(Some(&error), true), (false, true));
        assert_eq!(marks.mark(), Mark::default());
        assert_eq!(marks.set_status(None, true), (false, true));
    }

    // Exercises the attention of a tab: it stays until the tab shows, and
    // only the first call says that it changed.
    // Simulates a tab that rang the bell twice while another one showed,
    // and the user who switches to it.
    #[test]
    fn keeps_the_attention_until_the_tab_shows() {
        let mut marks = Marks::default();
        assert!(!marks.mark().attention);
        assert!(marks.call());
        assert!(!marks.call());
        assert!(marks.mark().attention);
        marks.seen();
        assert!(!marks.mark().attention);
    }

    // Exercises the program of a tab: Claude Code marks it as an agent
    // until another program or none runs, and only a change says so.
    // Simulates Claude Code that starts, reports again, ends, and another
    // program that reports its status.
    #[test]
    fn marks_the_tab_that_runs_claude_code() {
        let mut marks = Marks::default();
        // Claude Code marks the tab, and its second report changes nothing.
        assert!(marks.set_program(Some("claude-code")));
        assert!(marks.mark().agent);
        assert!(!marks.set_program(Some("claude-code")));
        // Its end drops the mark.
        assert!(marks.set_program(None));
        assert!(!marks.mark().agent);
        // Another program does not mark it.
        assert!(!marks.set_program(Some("aider")));
        assert!(!marks.mark().agent);
    }

    // Exercises the mark of a tab gathered from those of its panes, the
    // focused pane first: any attention or agent, the status that most
    // needs the user, and the first progress.
    // Simulates a tab whose focused pane copies with a progress while
    // Claude Code works in a second pane and a third fails, then one whose
    // focused pane reports nothing while two others report progress and
    // two programs work.
    #[test]
    fn gathers_the_marks_of_the_panes_of_a_tab() {
        let pane = |progress, status, attention, agent| Mark {
            progress,
            status,
            attention,
            agent,
        };
        // A lone pane gives its own mark, and no pane none.
        let copying = pane(Some(Progress::Normal(40)), None, false, false);
        assert_eq!(gather([copying]), copying);
        assert_eq!(gather([]), Mark::default());
        // The failure needs the user more than the work, and the agent and
        // the attention of other panes count.
        let claude = pane(None, Some(Status::Working(None)), false, true);
        let failed = pane(None, Some(Status::Error), true, false);
        assert_eq!(
            gather([copying, claude, failed]),
            pane(Some(Progress::Normal(40)), Some(Status::Error), true, true)
        );
        // Blocked comes before done, and done before working.
        let blocked = pane(None, Some(Status::Blocked), false, false);
        let done = pane(None, Some(Status::Done), false, false);
        assert_eq!(
            gather([claude, done, blocked]).status,
            Some(Status::Blocked)
        );
        assert_eq!(gather([claude, done]).status, Some(Status::Done));
        // Between two that need the user as much, and two progresses, the
        // first pane wins.
        let quiet = Mark::default();
        let first = pane(
            Some(Progress::Normal(10)),
            Some(Status::Working(Some(10))),
            false,
            false,
        );
        let second = pane(
            Some(Progress::Normal(90)),
            Some(Status::Working(Some(90))),
            false,
            false,
        );
        assert_eq!(
            gather([quiet, first, second]),
            pane(
                Some(Progress::Normal(10)),
                Some(Status::Working(Some(10))),
                false,
                false
            )
        );
    }

    // Exercises the clock of the dots: a step a second that wraps after
    // four seconds, a deadline at the start of the next second, and dots
    // that stand still at their last step, all three lit, with no
    // deadline, while the desktop reduces or turns off animations.
    // Simulates the loop of the binary asking at moments within and at the
    // edges of the steps, before and after the desktop changes its motion.
    #[test]
    fn steps_the_dots_once_a_second() {
        let start = Instant::now();
        let mut spin = Spin::new(start);
        let step = Duration::from_secs(1);
        assert_eq!(SPIN / u32::from(DOTS_STEPS), step);
        // The first step is turn 0 until its end, the next one turn 1.
        assert_eq!(spin.turn(start), 0);
        assert_eq!(spin.deadline(start), Some(start + step));
        let within = start + step / 2;
        assert_eq!(spin.turn(within), 0);
        assert_eq!(spin.deadline(within), Some(start + step));
        assert_eq!(spin.turn(start + step), 1);
        assert_eq!(spin.deadline(start + step), Some(start + step * 2));
        // The last step of a round is turn 3, and the next round starts
        // again at 0.
        assert_eq!(spin.turn(start + step * 3), 3);
        assert_eq!(spin.turn(start + step * 4), 0);
        // A moment before the start counts as the start.
        assert_eq!(spin.turn(start.checked_sub(step).unwrap_or(start)), 0);
        // Reduced and no animations hold the dots still, all three lit.
        for motion in [Motion::Reduced, Motion::Off] {
            spin.set_motion(motion);
            assert_eq!(spin.turn(start + step * 5), 3);
            assert_eq!(spin.deadline(start + step * 5), None);
        }
        spin.set_motion(Motion::Full);
        assert_eq!(spin.turn(start + step * 5), 1);
    }
}
