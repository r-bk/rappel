use std::time::{Duration, Instant};

use rappel_linux::{PointerEvent, PointerKind};
use rappel_ui::Control;
use rappel_vt::MouseButton;

const DRAG_THRESHOLD: u32 = 8;
const DOUBLE_CLICK_DISTANCE: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Move,
    DoubleClick { x: f64, y: f64 },
    MiddleClick { x: f64, y: f64 },
    RightClick { x: f64, y: f64 },
    Click(Control),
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
    Button(Control),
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
    drag_threshold: f64,
}

impl Strip {
    pub fn new(double_click: Duration) -> Strip {
        Strip {
            press: None,
            clicks: None,
            double_click,
            drag_threshold: f64::from(DRAG_THRESHOLD),
        }
    }

    pub fn set_double_click(&mut self, double_click: Duration) {
        self.double_click = double_click;
    }

    pub fn set_drag_threshold(&mut self, threshold: u32) {
        self.drag_threshold = f64::from(threshold);
    }

    pub fn holds(&self) -> bool {
        self.press.is_some()
    }

    pub fn pressed(&self) -> Option<Control> {
        match self.press {
            Some(Press::Button(control)) => Some(control),
            _ => None,
        }
    }

    pub fn handle(
        &mut self,
        event: &PointerEvent,
        now: Instant,
        button: Option<Control>,
    ) -> Option<Action> {
        let (x, y) = (event.x, event.y);
        match event.kind {
            PointerKind::Press(MouseButton::Left) if button.is_some() => {
                self.press = button.map(Press::Button);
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
                    return (clicks.count == 2).then_some(Action::DoubleClick { x, y });
                }
                self.press = Some(Press::Drag { x, y });
                None
            }
            PointerKind::Press(MouseButton::Middle) if button.is_none() => {
                self.press = Some(Press::Done);
                self.clicks = None;
                Some(Action::MiddleClick { x, y })
            }
            PointerKind::Press(MouseButton::Right) if button.is_none() => {
                self.press = Some(Press::Done);
                self.clicks = None;
                Some(Action::RightClick { x, y })
            }
            PointerKind::Motion => match self.press {
                Some(Press::Drag {
                    x: from_x,
                    y: from_y,
                }) if (x - from_x).abs() > self.drag_threshold
                    || (y - from_y).abs() > self.drag_threshold =>
                {
                    self.press = Some(Press::Done);
                    self.clicks = None;
                    Some(Action::Move)
                }
                _ => None,
            },
            PointerKind::Release(released) => {
                let pressed = self.pressed();
                self.press = None;
                match (released, pressed) {
                    (MouseButton::Left, Some(control)) if button == Some(control) => {
                        Some(Action::Click(control))
                    }
                    _ => None,
                }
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

    fn handle(strip: &mut Strip, event: &PointerEvent, now: Instant) -> Option<Action> {
        let button = CLOSE.contains(event.x, event.y).then_some(Control::Close);
        strip.handle(event, now, button)
    }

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

    // Exercises a drag on a title bar.
    // Simulates a press and moves of the pointer, first within GTK's
    // default threshold of 8 px and then past it, then past a threshold of
    // 16 px that the desktop sets.
    #[test]
    fn moves_the_window_once_a_drag_passes_the_threshold() {
        let mut strip = Strip::new(ms(400));
        let now = Instant::now();
        let left = MouseButton::Left;
        // A press holds the pointer, a short move does nothing.
        assert_eq!(
            handle(
                &mut strip,
                &event(PointerKind::Press(left), 100.0, 20.0),
                now
            ),
            None
        );
        assert!(strip.holds());
        assert_eq!(
            handle(&mut strip, &event(PointerKind::Motion, 108.0, 28.0), now),
            None
        );
        // A move of 9 px from the press moves the window, once.
        let far = event(PointerKind::Motion, 109.0, 20.0);
        assert_eq!(handle(&mut strip, &far, now), Some(Action::Move));
        assert_eq!(handle(&mut strip, &far, now), None);
        // The strip keeps the pointer until the release, which does
        // nothing, so that no program below sees a release alone.
        assert!(strip.holds());
        let release = event(PointerKind::Release(left), 109.0, 60.0);
        assert_eq!(handle(&mut strip, &release, now), None);
        assert!(!strip.holds());
        // With the desktop's drag-threshold at 16 px, a move of 9 px does
        // not move the window, and one of 17 px does.
        strip.set_drag_threshold(16);
        handle(
            &mut strip,
            &event(PointerKind::Press(left), 100.0, 20.0),
            now,
        );
        assert_eq!(handle(&mut strip, &far, now), None);
        let farther = event(PointerKind::Motion, 117.0, 20.0);
        assert_eq!(handle(&mut strip, &farther, now), Some(Action::Move));
    }

    // Exercises the clicks on a title bar.
    // Simulates clicks close in time and place, as GTK counts them, clicks
    // too far apart in time or in place, a right and a middle click between
    // two clicks, a leave in the middle of a press, and clicks as far apart
    // in time under a longer double-click time of the desktop.
    #[test]
    fn reports_double_middle_and_right_clicks() {
        let mut strip = Strip::new(ms(400));
        let now = Instant::now();
        let left = MouseButton::Left;
        let click = |strip: &mut Strip, at: Instant, x: f64| {
            let press = handle(strip, &event(PointerKind::Press(left), x, 20.0), at);
            let release = handle(strip, &event(PointerKind::Release(left), x, 20.0), at);
            assert_eq!(release, None);
            press
        };
        // The second of clicks less than 400 ms apart and less than 5 px
        // from the first is a double click, and the third and fourth of the
        // same run are nothing.
        assert_eq!(click(&mut strip, now, 100.0), None);
        assert_eq!(
            click(&mut strip, now + ms(300), 104.0),
            Some(Action::DoubleClick { x: 104.0, y: 20.0 })
        );
        assert_eq!(click(&mut strip, now + ms(400), 104.0), None);
        assert_eq!(click(&mut strip, now + ms(500), 103.0), None);
        // Too late or too far apart, the next click is a first one.
        assert_eq!(click(&mut strip, now + ms(1000), 104.0), None);
        assert_eq!(click(&mut strip, now + ms(1100), 120.0), None);
        // A right click and a middle click count where they are pressed,
        // and each starts the count again.
        for (button, action) in [
            (MouseButton::Right, Action::RightClick { x: 120.0, y: 20.0 }),
            (
                MouseButton::Middle,
                Action::MiddleClick { x: 120.0, y: 20.0 },
            ),
        ] {
            let press = event(PointerKind::Press(button), 120.0, 20.0);
            assert_eq!(handle(&mut strip, &press, now + ms(1200)), Some(action));
            let up = event(PointerKind::Release(button), 120.0, 20.0);
            assert_eq!(handle(&mut strip, &up, now + ms(1200)), None);
            assert_eq!(click(&mut strip, now + ms(1300), 120.0), None);
        }
        // A leave drops the press, as when a move starts.
        handle(
            &mut strip,
            &event(PointerKind::Press(left), 100.0, 20.0),
            now,
        );
        handle(&mut strip, &event(PointerKind::Leave, 100.0, 20.0), now);
        assert!(!strip.holds());
        // With a double-click time of a second, clicks 600 ms apart are a
        // double click.
        strip.set_double_click(ms(1000));
        assert_eq!(click(&mut strip, now + ms(3000), 100.0), None);
        assert_eq!(
            click(&mut strip, now + ms(3600), 100.0),
            Some(Action::DoubleClick { x: 100.0, y: 20.0 })
        );
    }

    // Exercises a button of a title bar.
    // Simulates a click on the close button, a press on it released
    // elsewhere, a press elsewhere released on it, and a right and a
    // middle click on it.
    #[test]
    fn clicks_a_button_on_a_press_and_a_release_over_it() {
        let mut strip = Strip::new(ms(400));
        let now = Instant::now();
        let left = MouseButton::Left;
        let on = |kind| event(kind, 380.0, 18.0);
        let off = |kind| event(kind, 300.0, 18.0);
        // A press and a release on the button click it, a drag from it
        // does not move the window, and the button shows pressed in
        // between.
        assert_eq!(handle(&mut strip, &on(PointerKind::Press(left)), now), None);
        assert_eq!(strip.pressed(), Some(Control::Close));
        assert_eq!(handle(&mut strip, &off(PointerKind::Motion), now), None);
        assert_eq!(
            handle(&mut strip, &on(PointerKind::Release(left)), now),
            Some(Action::Click(Control::Close))
        );
        assert_eq!(strip.pressed(), None);
        // A press on it released elsewhere does nothing, nor does a press
        // elsewhere released on it.
        handle(&mut strip, &on(PointerKind::Press(left)), now);
        assert_eq!(
            handle(&mut strip, &off(PointerKind::Release(left)), now),
            None
        );
        handle(&mut strip, &off(PointerKind::Press(left)), now + ms(1000));
        assert_eq!(
            handle(&mut strip, &on(PointerKind::Release(left)), now),
            None
        );
        // A right or a middle click on it does nothing.
        for button in [MouseButton::Right, MouseButton::Middle] {
            assert_eq!(
                handle(&mut strip, &on(PointerKind::Press(button)), now),
                None
            );
        }
    }
}
