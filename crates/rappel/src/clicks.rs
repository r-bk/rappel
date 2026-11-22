use std::time::{Duration, Instant};

use rappel_store::TabId;

const DISTANCE: f64 = 5.0;

#[derive(Clone, Copy)]
struct Last {
    count: u8,
    at: Instant,
    x: f64,
    y: f64,
}

pub struct Clicks {
    last: Option<Last>,
    double_click: Duration,
}

impl Clicks {
    pub fn new(double_click: Duration) -> Clicks {
        Clicks {
            last: None,
            double_click,
        }
    }

    pub fn set_double_click(&mut self, double_click: Duration) {
        self.double_click = double_click;
    }

    pub fn press(&mut self, (x, y): (f64, f64), now: Instant) -> u8 {
        let last = match self.last {
            Some(last)
                if now.saturating_duration_since(last.at) < self.double_click
                    && (x - last.x).abs() < DISTANCE
                    && (y - last.y).abs() < DISTANCE =>
            {
                Last {
                    count: last.count.saturating_add(1),
                    at: now,
                    ..last
                }
            }
            _ => Last {
                count: 1,
                at: now,
                x,
                y,
            },
        };
        self.last = Some(last);
        last.count
    }

    pub fn forget(&mut self) {
        self.last = None;
    }
}

pub struct TabClicks {
    clicks: Clicks,
    tab: Option<TabId>,
}

impl TabClicks {
    pub fn new(double_click: Duration) -> TabClicks {
        TabClicks {
            clicks: Clicks::new(double_click),
            tab: None,
        }
    }

    pub fn set_double_click(&mut self, double_click: Duration) {
        self.clicks.set_double_click(double_click);
    }

    pub fn press(&mut self, tab: Option<TabId>, at: (f64, f64), now: Instant) -> u8 {
        if tab != self.tab {
            self.clicks.forget();
            self.tab = tab;
        }
        if tab.is_none() {
            return 0;
        }
        self.clicks.press(at, now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the count of the clicks on the tabs of the bar.
    // Simulates presses 1 px apart within the double-click time: twice on
    // one tab, then on the tab next to it, then beside the tabs and on
    // that tab again.
    #[test]
    fn counts_the_clicks_of_one_tab() {
        let (one, two) = (TabId::new(), TabId::new());
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut clicks = TabClicks::new(Duration::from_millis(400));
        // Two presses on one tab make a double click.
        assert_eq!(clicks.press(Some(one), (10.0, 10.0), at(0)), 1);
        assert_eq!(clicks.press(Some(one), (11.0, 10.0), at(100)), 2);
        // A press on the next tab, 1 px away, starts a count of its own.
        assert_eq!(clicks.press(Some(two), (12.0, 10.0), at(200)), 1);
        // A press beside the tabs counts nothing and ends the count, so
        // the next press on the tab is a first click again.
        assert_eq!(clicks.press(None, (13.0, 10.0), at(250)), 0);
        assert_eq!(clicks.press(Some(two), (12.0, 10.0), at(300)), 1);
    }
}
