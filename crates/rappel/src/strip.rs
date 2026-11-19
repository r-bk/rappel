use std::time::{Duration, Instant};

use rappel_linux::{PointerEvent, PointerKind};
use rappel_vt::MouseButton;

const DRAG_THRESHOLD: f64 = 8.0;
const DOUBLE_CLICK_DISTANCE: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Move,
    ToggleMaximized,
    Menu { x: f64, y: f64 },
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Button {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Button {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Drag { x: f64, y: f64 },
    Close,
    Done,
}

#[derive(Clone, Copy)]
struct Clicks {
    count: u8,
    at: Instant,
    x: f64,
    y: f64,
}

pub struct Strip {
    press: Option<Press>,
    clicks: Option<Clicks>,
    double_click: Duration,
}

impl Strip {
    pub fn new(double_click: Duration) -> Strip {
        Strip {
            press: None,
            clicks: None,
            double_click,
        }
    }

    pub fn set_double_click(&mut self, double_click: Duration) {
        self.double_click = double_click;
    }

    pub fn holds(&self) -> bool {
        self.press.is_some()
    }

    pub fn handle(&mut self, event: &PointerEvent, now: Instant, close: Button) -> Option<Action> {
        let (x, y) = (event.x, event.y);
        match event.kind {
            PointerKind::Press(MouseButton::Left) if close.contains(x, y) => {
                self.press = Some(Press::Close);
                self.clicks = None;
                None
            }
            PointerKind::Press(MouseButton::Left) => {
                let clicks = match self.clicks {
                    Some(clicks)
                        if now.saturating_duration_since(clicks.at) < self.double_click
                            && (x - clicks.x).abs() < DOUBLE_CLICK_DISTANCE
                            && (y - clicks.y).abs() < DOUBLE_CLICK_DISTANCE =>
                    {
                        Clicks {
                            count: clicks.count.saturating_add(1),
                            at: now,
                            ..clicks
                        }
                    }
                    _ => Clicks {
                        count: 1,
                        at: now,
                        x,
                        y,
                    },
                };
                self.clicks = Some(clicks);
                if clicks.count > 1 {
                    self.press = Some(Press::Done);
                    return (clicks.count == 2).then_some(Action::ToggleMaximized);
                }
                self.press = Some(Press::Drag { x, y });
                None
            }
            PointerKind::Press(MouseButton::Right) if !close.contains(x, y) => {
                self.press = Some(Press::Done);
                self.clicks = None;
                Some(Action::Menu { x, y })
            }
            PointerKind::Motion => match self.press {
                Some(Press::Drag {
                    x: from_x,
                    y: from_y,
                }) if (x - from_x).abs() > DRAG_THRESHOLD
                    || (y - from_y).abs() > DRAG_THRESHOLD =>
                {
                    self.press = Some(Press::Done);
                    self.clicks = None;
                    Some(Action::Move)
                }
                _ => None,
            },
            PointerKind::Release(button) => {
                let closes = button == MouseButton::Left
                    && self.press == Some(Press::Close)
                    && close.contains(x, y);
                self.press = None;
                closes.then_some(Action::Close)
            }
            PointerKind::Leave => {
                self.press = None;
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use rappel_vt::Mods;

    use super::*;

    const CLOSE: Button = Button {
        x: 366.0,
        y: 3.0,
        width: 30.0,
        height: 30.0,
    };

    fn event(kind: PointerKind, x: f64, y: f64) -> PointerEvent {
        PointerEvent {
            kind,
            x,
            y,
            mods: Mods::default(),
        }
    }

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    // Exercises a drag on the strip of window mode.
    // Simulates a press on the strip and moves of the pointer, first
    // within GTK's threshold of 8 px and then past it.
    #[test]
    fn moves_the_window_once_a_drag_passes_the_threshold() {
        let mut strip = Strip::new(ms(400));
        let now = Instant::now();
        let left = MouseButton::Left;
        // A press holds the pointer, a short move does nothing.
        assert_eq!(
            strip.handle(&event(PointerKind::Press(left), 100.0, 20.0), now, CLOSE),
            None
        );
        assert!(strip.holds());
        assert_eq!(
            strip.handle(&event(PointerKind::Motion, 108.0, 28.0), now, CLOSE),
            None
        );
        // A move of 9 px from the press moves the window, once.
        let far = event(PointerKind::Motion, 109.0, 20.0);
        assert_eq!(strip.handle(&far, now, CLOSE), Some(Action::Move));
        assert_eq!(strip.handle(&far, now, CLOSE), None);
        // The strip keeps the pointer until the release, which does
        // nothing, so that no program below sees a release alone.
        assert!(strip.holds());
        let release = event(PointerKind::Release(left), 109.0, 60.0);
        assert_eq!(strip.handle(&release, now, CLOSE), None);
        assert!(!strip.holds());
    }

    // Exercises the clicks on the strip of window mode.
    // Simulates clicks close in time and place, as GTK counts them, clicks
    // too far apart in time or in place, a right click between two
    // clicks, a leave in the middle of a press, and clicks as far apart in
    // time under a longer double-click time of the desktop.
    #[test]
    fn maximizes_on_a_double_click_and_opens_the_menu_on_a_right_click() {
        let mut strip = Strip::new(ms(400));
        let now = Instant::now();
        let left = MouseButton::Left;
        let click = |strip: &mut Strip, at: Instant, x: f64| {
            let press = strip.handle(&event(PointerKind::Press(left), x, 20.0), at, CLOSE);
            let release = strip.handle(&event(PointerKind::Release(left), x, 20.0), at, CLOSE);
            assert_eq!(release, None);
            press
        };
        // The second of clicks less than 400 ms apart and less than 5 px
        // from the first toggles the maximized state, and the third and
        // fourth of the same run do nothing.
        assert_eq!(click(&mut strip, now, 100.0), None);
        assert_eq!(
            click(&mut strip, now + ms(300), 104.0),
            Some(Action::ToggleMaximized)
        );
        assert_eq!(click(&mut strip, now + ms(400), 104.0), None);
        assert_eq!(click(&mut strip, now + ms(500), 103.0), None);
        // Too late or too far apart, the next click is a first one.
        assert_eq!(click(&mut strip, now + ms(1000), 104.0), None);
        assert_eq!(click(&mut strip, now + ms(1100), 120.0), None);
        // A right click opens the window menu where it is, and starts the
        // count again.
        let right = event(PointerKind::Press(MouseButton::Right), 120.0, 20.0);
        assert_eq!(
            strip.handle(&right, now + ms(1200), CLOSE),
            Some(Action::Menu { x: 120.0, y: 20.0 })
        );
        let up = event(PointerKind::Release(MouseButton::Right), 120.0, 20.0);
        strip.handle(&up, now + ms(1200), CLOSE);
        assert_eq!(click(&mut strip, now + ms(1300), 120.0), None);
        // A leave drops the press, as when a move starts.
        strip.handle(&event(PointerKind::Press(left), 100.0, 20.0), now, CLOSE);
        strip.handle(&event(PointerKind::Leave, 100.0, 20.0), now, CLOSE);
        assert!(!strip.holds());
        // With a double-click time of a second, clicks 600 ms apart toggle
        // the maximized state.
        strip.set_double_click(ms(1000));
        assert_eq!(click(&mut strip, now + ms(3000), 100.0), None);
        assert_eq!(
            click(&mut strip, now + ms(3600), 100.0),
            Some(Action::ToggleMaximized)
        );
    }

    // Exercises the close button of the strip.
    // Simulates a click on the button, a press on it released elsewhere,
    // a press elsewhere released on it, and a right click on it.
    #[test]
    fn closes_on_a_click_of_the_close_button() {
        let mut strip = Strip::new(ms(400));
        let now = Instant::now();
        let left = MouseButton::Left;
        let on = |kind| event(kind, 380.0, 18.0);
        let off = |kind| event(kind, 300.0, 18.0);
        // A press and a release on the button close the window, and a drag
        // from it does not move it.
        assert_eq!(
            strip.handle(&on(PointerKind::Press(left)), now, CLOSE),
            None
        );
        assert_eq!(strip.handle(&off(PointerKind::Motion), now, CLOSE), None);
        assert_eq!(
            strip.handle(&on(PointerKind::Release(left)), now, CLOSE),
            Some(Action::Close)
        );
        // A press on it released elsewhere does nothing, nor does a press
        // elsewhere released on it.
        strip.handle(&on(PointerKind::Press(left)), now, CLOSE);
        assert_eq!(
            strip.handle(&off(PointerKind::Release(left)), now, CLOSE),
            None
        );
        strip.handle(&off(PointerKind::Press(left)), now + ms(1000), CLOSE);
        assert_eq!(
            strip.handle(&on(PointerKind::Release(left)), now, CLOSE),
            None
        );
        // A right click on it opens no menu.
        let right = on(PointerKind::Press(MouseButton::Right));
        assert_eq!(strip.handle(&right, now, CLOSE), None);
    }
}
