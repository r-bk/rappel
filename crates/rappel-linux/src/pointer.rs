use rappel_vt::{Mods, MouseButton, PointerName};
use smithay_client_toolkit::{
    reexports::client::protocol::wl_pointer::AxisSource,
    seat::pointer::{AxisScroll, BTN_EXTRA, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE},
};

const STEP: i32 = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub x: f64,
    pub y: f64,
    pub mods: Mods,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerKind {
    Enter,
    Leave,
    Motion,
    Press(MouseButton),
    Release(MouseButton),
    Wheel { x: i32, y: i32 },
    Scroll { x: f64, y: f64 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerShape {
    #[default]
    Text,
    Arrow,
    Hand,
    Resize(Edge),
    Named(PointerName),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

pub(crate) fn button(code: u32) -> Option<MouseButton> {
    match code {
        BTN_LEFT => Some(MouseButton::Left),
        BTN_MIDDLE => Some(MouseButton::Middle),
        BTN_RIGHT => Some(MouseButton::Right),
        BTN_SIDE => Some(MouseButton::Back),
        BTN_EXTRA => Some(MouseButton::Forward),
        _ => None,
    }
}

#[derive(Default)]
pub(crate) struct Wheel {
    x: i32,
    y: i32,
}

impl Wheel {
    pub(crate) fn scroll(
        &mut self,
        source: Option<AxisSource>,
        horizontal: &AxisScroll,
        vertical: &AxisScroll,
    ) -> Option<PointerKind> {
        let stepped = |axis: &AxisScroll| axis.value120 != 0 || axis.discrete != 0;
        let wheel = match source {
            Some(AxisSource::Wheel | AxisSource::WheelTilt) => true,
            Some(_) => false,
            None => stepped(horizontal) || stepped(vertical),
        };
        if wheel {
            return match self.steps(horizontal, vertical) {
                (0, 0) => None,
                (x, y) => Some(PointerKind::Wheel { x, y }),
            };
        }
        let (x, y) = (horizontal.absolute, vertical.absolute);
        (x != 0.0 || y != 0.0).then_some(PointerKind::Scroll { x, y })
    }

    fn steps(&mut self, horizontal: &AxisScroll, vertical: &AxisScroll) -> (i32, i32) {
        (add(&mut self.x, horizontal), add(&mut self.y, vertical))
    }
}

fn add(rest: &mut i32, axis: &AxisScroll) -> i32 {
    let value = if axis.value120 != 0 {
        axis.value120
    } else {
        axis.discrete.saturating_mul(STEP)
    };
    if value == 0 {
        return 0;
    }
    if value.signum() != rest.signum() {
        *rest = 0;
    }
    *rest = rest.saturating_add(value);
    let steps = *rest / STEP;
    *rest -= steps * STEP;
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wheel(value120: i32, discrete: i32) -> AxisScroll {
        AxisScroll {
            value120,
            discrete,
            ..AxisScroll::default()
        }
    }

    // Exercises the turn of wheel events into whole steps.
    // Simulates a wheel with notches, a high-resolution wheel that sends
    // quarter steps, a change of direction in the middle of a step, an
    // older seat that sends only discrete steps, and a touchpad, which
    // sends neither.
    #[test]
    fn adds_wheel_fractions_up_to_whole_steps() {
        let none = AxisScroll::default();
        let mut wheel_state = Wheel::default();
        // A notch is one step, down and up.
        assert_eq!(wheel_state.steps(&none, &wheel(120, 0)), (0, 1));
        assert_eq!(wheel_state.steps(&none, &wheel(-240, 0)), (0, -2));
        // Quarter steps add up to one step.
        for _ in 0..3 {
            assert_eq!(wheel_state.steps(&none, &wheel(30, 0)), (0, 0));
        }
        assert_eq!(wheel_state.steps(&none, &wheel(30, 0)), (0, 1));
        // A turn the other way drops the fraction kept so far.
        assert_eq!(wheel_state.steps(&none, &wheel(90, 0)), (0, 0));
        assert_eq!(wheel_state.steps(&none, &wheel(-60, 0)), (0, 0));
        assert_eq!(wheel_state.steps(&none, &wheel(-60, 0)), (0, -1));
        // Discrete steps count when no value120 comes, on either axis.
        assert_eq!(wheel_state.steps(&wheel(0, -1), &wheel(0, 2)), (-1, 2));
        // A touchpad sends a distance alone, which gives no step.
        let finger = AxisScroll {
            absolute: 12.5,
            ..AxisScroll::default()
        };
        assert_eq!(wheel_state.steps(&finger, &finger), (0, 0));
    }

    // Exercises the source of a scroll: a wheel gives steps, and every
    // other source its distance.
    // Simulates a notch of a wheel, which also sends a distance of 10, a
    // tilt of the wheel, a touchpad, a trackpoint that scrolls by a
    // button, a touchpad whose fingers lift, and a seat that sends no
    // source, with steps and without.
    #[test]
    fn passes_on_the_distance_of_sources_that_are_not_a_wheel() {
        let none = AxisScroll::default();
        let moved = |absolute: f64, value120: i32| AxisScroll {
            absolute,
            value120,
            ..AxisScroll::default()
        };
        let mut state = Wheel::default();
        let mut scroll =
            |source, horizontal, vertical| state.scroll(source, &horizontal, &vertical);
        // A wheel gives its steps and drops its distance, tilted too.
        let notch = moved(10.0, 120);
        assert_eq!(
            scroll(Some(AxisSource::Wheel), none, notch),
            Some(PointerKind::Wheel { x: 0, y: 1 })
        );
        assert_eq!(
            scroll(Some(AxisSource::WheelTilt), notch, none),
            Some(PointerKind::Wheel { x: 1, y: 0 })
        );
        // A touchpad and a trackpoint give their distance.
        assert_eq!(
            scroll(Some(AxisSource::Finger), moved(-1.5, 0), moved(12.5, 0)),
            Some(PointerKind::Scroll { x: -1.5, y: 12.5 })
        );
        assert_eq!(
            scroll(Some(AxisSource::Continuous), none, moved(-3.0, 0)),
            Some(PointerKind::Scroll { x: 0.0, y: -3.0 })
        );
        // Lifting the fingers moves nothing.
        let stop = AxisScroll {
            stop: true,
            ..AxisScroll::default()
        };
        assert_eq!(scroll(Some(AxisSource::Finger), none, stop), None);
        // Without a source, steps make a wheel and a distance alone does
        // not.
        assert_eq!(
            scroll(None, none, notch),
            Some(PointerKind::Wheel { x: 0, y: 1 })
        );
        assert_eq!(
            scroll(None, none, moved(4.0, 0)),
            Some(PointerKind::Scroll { x: 0.0, y: 4.0 })
        );
    }

    // Exercises the buttons that reach the binary.
    // Simulates a mouse with side buttons, which the kernel names BTN_SIDE
    // and BTN_EXTRA and GTK numbers 8 and 9, and a button rappel ignores.
    #[test]
    fn names_the_buttons_of_a_mouse() {
        assert_eq!(button(BTN_LEFT), Some(MouseButton::Left));
        assert_eq!(button(BTN_MIDDLE), Some(MouseButton::Middle));
        assert_eq!(button(BTN_RIGHT), Some(MouseButton::Right));
        assert_eq!(button(BTN_SIDE), Some(MouseButton::Back));
        assert_eq!(button(BTN_EXTRA), Some(MouseButton::Forward));
        assert_eq!(button(BTN_EXTRA + 1), None);
    }
}
