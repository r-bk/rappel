use std::time::{Duration, Instant};

use rappel_ui::Mark;
use rappel_vt::Progress;

const STALE: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    progress: Option<(Progress, Instant)>,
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
    }

    pub fn mark(&self) -> Mark {
        Mark {
            progress: self.progress.map(|(progress, _)| progress),
            status: None,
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
