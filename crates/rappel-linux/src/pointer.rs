use rappel_vt::{Mods, MouseButton};
use smithay_client_toolkit::seat::pointer::{
    AxisScroll, BTN_EXTRA, BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, BTN_SIDE,
};

const STEP: i32 = 120;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub x: f64,
    pub y: f64,
    pub mods: Mods,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    Enter,
    Leave,
    Motion,
    Press(MouseButton),
    Release(MouseButton),
    Wheel { x: i32, y: i32 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerShape {
    #[default]
    Text,
    Arrow,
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
    pub(crate) fn steps(&mut self, horizontal: &AxisScroll, vertical: &AxisScroll) -> (i32, i32) {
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
