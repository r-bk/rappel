use std::time::{Duration, Instant};

use rappel_ui::{Mark, Status};
use rappel_vt::{BlockKind, ProgramState, ProgramStatus, Progress};

const STALE: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    progress: Option<(Progress, Instant)>,
    state: Option<(ProgramState, Option<BlockKind>)>,
    status: Option<Status>,
    unseen: bool,
    attention: bool,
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
        }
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
        // Working shows the ring.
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
}
