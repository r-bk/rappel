use std::time::{Duration, Instant};

use rappel_text::Error;
use rappel_ui::{Area, Fonts, Popup, TooltipView};

const HOVER: Duration = Duration::from_millis(500);
const BROWSE: Duration = Duration::from_millis(60);
const BROWSE_END: Duration = Duration::from_millis(500);

type Point = (i32, i32);

#[derive(Default)]
pub struct TabTips {
    over: Option<(usize, Point)>,
    due: Option<Instant>,
    shown: Option<(usize, Point)>,
    browse_until: Option<Instant>,
    view: TooltipView,
}

impl TabTips {
    pub fn pointer(&mut self, over: Option<(usize, Point)>, now: Instant) -> bool {
        let tab = over.map(|(tab, _)| tab);
        if self.shown.is_some_and(|(shown, _)| Some(shown) == tab) {
            self.over = over;
            return false;
        }
        let browsing = self.browsing(now);
        let hidden = self.hide(now);
        self.over = over;
        let delay = if browsing { BROWSE } else { HOVER };
        self.due = over.map(|_| now + delay);
        hidden
    }

    pub fn press(&mut self, now: Instant) -> bool {
        self.due = None;
        self.hide(now)
    }

    pub fn leave(&mut self, now: Instant) -> bool {
        self.over = None;
        self.press(now)
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.due
    }

    pub fn step<'a>(
        &mut self,
        now: Instant,
        cut: impl Fn(Point) -> Option<(usize, &'a str)>,
    ) -> bool {
        let Some((_, at)) = self.over else {
            return false;
        };
        if let Some((_, anchor)) = self.shown {
            return match cut(at) {
                Some((tab, text)) => {
                    self.shown = Some((tab, anchor));
                    self.view.show(text, anchor)
                }
                None => self.hide(now),
            };
        }
        if self.due.is_none_or(|due| now < due) {
            return false;
        }
        self.due = None;
        let Some((tab, text)) = cut(at) else {
            return false;
        };
        self.shown = Some((tab, at));
        self.browse_until = None;
        self.view.show(text, at);
        true
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        bounds: Area,
    ) -> Result<Option<Popup<'_>>, Error> {
        if self.shown.is_none() {
            return Ok(None);
        }
        self.view.popup(fonts, scale, bounds).map(Some)
    }

    fn browsing(&self, now: Instant) -> bool {
        self.shown.is_some() || self.browse_until.is_some_and(|until| now < until)
    }

    fn hide(&mut self, now: Instant) -> bool {
        if self.shown.take().is_none() {
            return false;
        }
        self.browse_until = Some(now + BROWSE_END);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: Point = (40, 20);
    const TITLE: &str = "a long title";

    fn ms(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    fn cut(tab: usize) -> impl Fn(Point) -> Option<(usize, &'static str)> {
        move |_| Some((tab, TITLE))
    }

    fn shown(tips: &TabTips) -> Option<usize> {
        tips.shown.map(|(tab, _)| tab)
    }

    // Exercises the delay before the tooltip of a cut title: it shows once
    // the pointer has rested 500 ms on the tab, and each motion before
    // that starts the wait again.
    // Simulates the pointer entering a tab, moving on it after 300 ms, and
    // resting there.
    #[test]
    fn shows_the_title_once_the_pointer_rests() {
        let start = Instant::now();
        let mut tips = TabTips::default();
        // The pointer enters the tab, and nothing shows before 500 ms.
        assert!(!tips.pointer(Some((0, AT)), start));
        assert_eq!(tips.deadline(), Some(ms(start, 500)));
        assert!(!tips.step(ms(start, 300), cut(0)));
        // A motion at 300 ms waits 500 ms again.
        assert!(!tips.pointer(Some((0, (41, 20))), ms(start, 300)));
        assert!(!tips.step(ms(start, 700), cut(0)));
        assert_eq!(shown(&tips), None);
        // At 800 ms the tooltip shows where the pointer rests, and the
        // wait is over.
        assert!(tips.step(ms(start, 800), cut(0)));
        assert_eq!(tips.shown, Some((0, (41, 20))));
        assert_eq!(tips.deadline(), None);
        // A motion on the same tab leaves it where it is.
        assert!(!tips.pointer(Some((0, (60, 20))), ms(start, 900)));
        assert!(!tips.step(ms(start, 900), cut(0)));
        assert_eq!(tips.shown, Some((0, (41, 20))));
    }

    // Exercises a title that fits: its tab shows no tooltip, however long
    // the pointer rests on it.
    // Simulates the pointer resting on a tab whose title is not cut.
    #[test]
    fn shows_nothing_for_a_title_that_fits() {
        let start = Instant::now();
        let mut tips = TabTips::default();
        tips.pointer(Some((0, AT)), start);
        // The wait ends with no title to show, and nothing more is waited for.
        assert!(!tips.step(ms(start, 600), |_| None));
        assert_eq!((shown(&tips), tips.deadline()), (None, None));
    }

    // Exercises the browse mode of GTK: while a tooltip shows, and for
    // 500 ms after it hid, the tooltip of the next tab shows after 60 ms;
    // later the wait is 500 ms again.
    // Simulates the pointer moving from a tab with a tooltip to a second
    // tab, then leaving the bar and coming back after 200 ms and after
    // 600 ms.
    #[test]
    fn shows_the_next_title_sooner_while_browsing() {
        let start = Instant::now();
        let mut tips = TabTips::default();
        tips.pointer(Some((0, AT)), start);
        assert!(tips.step(ms(start, 500), cut(0)));
        // Onto the second tab the first tooltip hides, and the next comes
        // after 60 ms.
        assert!(tips.pointer(Some((1, AT)), ms(start, 1000)));
        assert_eq!(shown(&tips), None);
        assert_eq!(tips.deadline(), Some(ms(start, 1060)));
        assert!(tips.step(ms(start, 1060), cut(1)));
        assert_eq!(shown(&tips), Some(1));
        // Off the bar it hides; back on a tab 200 ms later the wait is
        // still 60 ms.
        assert!(tips.leave(ms(start, 1100)));
        tips.pointer(Some((0, AT)), ms(start, 1300));
        assert_eq!(tips.deadline(), Some(ms(start, 1360)));
        // Off again, and back 600 ms after it hid, the wait is 500 ms.
        assert!(tips.step(ms(start, 1360), cut(0)));
        assert!(tips.leave(ms(start, 1400)));
        tips.pointer(Some((0, AT)), ms(start, 2000));
        assert_eq!(tips.deadline(), Some(ms(start, 2500)));
    }

    // Exercises what hides a tooltip: a press, a title that no longer
    // needs one, and the pointer leaving the tab.
    // Simulates a press of a button or a key on the tab, a title that
    // changes to one that fits, and the pointer leaving the bar.
    #[test]
    fn hides_at_a_press_a_title_that_fits_and_a_leave() {
        let start = Instant::now();
        let mut tips = TabTips::default();
        tips.pointer(Some((0, AT)), start);
        tips.step(ms(start, 500), cut(0));
        // A press hides it and waits for nothing until the pointer moves.
        assert!(tips.press(ms(start, 600)));
        assert_eq!((shown(&tips), tips.deadline()), (None, None));
        assert!(!tips.step(ms(start, 650), cut(0)));
        // A motion waits 60 ms, as the press came within 500 ms of the
        // tooltip.
        tips.pointer(Some((0, AT)), ms(start, 700));
        assert!(tips.step(ms(start, 760), cut(0)));
        // A title that changes while it shows changes in it, and one that
        // fits hides it.
        let longer = |_| Some((0, "another long title"));
        assert!(tips.step(ms(start, 800), longer));
        assert!(!tips.step(ms(start, 850), longer));
        assert!(tips.step(ms(start, 900), |_| None));
        assert_eq!(shown(&tips), None);
        // The pointer leaving the bar before the wait ends shows nothing.
        tips.pointer(Some((0, AT)), ms(start, 1000));
        assert!(!tips.leave(ms(start, 1010)));
        assert!(!tips.step(ms(start, 2000), cut(0)));
        assert_eq!(shown(&tips), None);
    }

    // Exercises a tab bar that changes under a still pointer: the tooltip
    // shows the cut title of the tab that lies under the pointer now, and
    // hides once no such title lies there.
    // Simulates tabs that slide under a resting pointer after a tab
    // closed: one while the pointer waits, one with a cut title while the
    // tooltip shows, and one whose title fits.
    #[test]
    fn follows_the_tab_under_a_still_pointer() {
        let start = Instant::now();
        let mut tips = TabTips::default();
        // The pointer rests on tab 1, and tab 0 slides under it before
        // the wait ends: the tooltip shows the title of tab 0.
        tips.pointer(Some((1, AT)), start);
        assert!(tips.step(ms(start, 500), cut(0)));
        assert_eq!(shown(&tips), Some(0));
        // A motion on tab 0 leaves the tooltip as it is.
        assert!(!tips.pointer(Some((0, (41, 20))), ms(start, 600)));
        assert_eq!(shown(&tips), Some(0));
        // At the point where the pointer rests now, tab 1 with another cut
        // title slides under it: the tooltip shows that title in place.
        let under = |at: Point| (at == (41, 20)).then_some((1, "another long title"));
        assert!(tips.step(ms(start, 700), under));
        assert_eq!(tips.shown, Some((1, AT)));
        // A tab whose title fits slides under it, and the tooltip hides.
        assert!(tips.step(ms(start, 800), |_| None));
        assert_eq!(shown(&tips), None);
    }
}
