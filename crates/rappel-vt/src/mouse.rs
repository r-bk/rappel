use crate::mods::Mods;
use std::io::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
    Back,
    Forward,
}

impl MouseButton {
    fn code(self) -> u8 {
        match self {
            MouseButton::Left => 0,
            MouseButton::Middle => 1,
            MouseButton::Right => 2,
            MouseButton::WheelUp => 64,
            MouseButton::WheelDown => 65,
            MouseButton::WheelRight => 66,
            MouseButton::WheelLeft => 67,
            MouseButton::Back => 128,
            MouseButton::Forward => 129,
        }
    }

    fn is_wheel(self) -> bool {
        matches!(
            self,
            MouseButton::WheelUp
                | MouseButton::WheelDown
                | MouseButton::WheelLeft
                | MouseButton::WheelRight
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Motion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent {
    pub action: MouseAction,
    pub button: Option<MouseButton>,
    pub row: u16,
    pub col: u16,
    pub mods: Mods,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Tracking {
    #[default]
    Off,
    Click,
    Drag,
    Motion,
}

#[derive(Default)]
pub(crate) struct Mouse {
    pub(crate) tracking: Tracking,
    pub(crate) sgr: bool,
    last: Option<(u16, u16)>,
}

impl Mouse {
    pub(crate) fn set_tracking(&mut self, tracking: Tracking, on: bool) {
        self.tracking = if on { tracking } else { Tracking::Off };
        self.last = None;
    }

    pub(crate) fn encode(&mut self, event: &MouseEvent, out: &mut Vec<u8>) {
        let cell = (event.row, event.col);
        let reported = match (self.tracking, event.action, event.button) {
            (Tracking::Off, ..) | (_, MouseAction::Press | MouseAction::Release, None) => false,
            (_, MouseAction::Release, Some(button)) => !button.is_wheel(),
            (_, MouseAction::Press, Some(_)) => true,
            (Tracking::Click, MouseAction::Motion, _)
            | (Tracking::Drag, MouseAction::Motion, None) => false,
            (_, MouseAction::Motion, _) => self.last != Some(cell),
        };
        if !reported {
            return;
        }
        let release = event.action == MouseAction::Release;
        let mut code = match event.button {
            Some(_) if release && !self.sgr => 3,
            Some(button) => button.code(),
            None => 3,
        };
        for (mods, bit) in [(Mods::SHIFT, 4), (Mods::ALT, 8), (Mods::CTRL, 16)] {
            if event.mods.contains(mods) {
                code += bit;
            }
        }
        if event.action == MouseAction::Motion {
            code += 32;
        }
        let (x, y) = (u32::from(event.col) + 1, u32::from(event.row) + 1);
        if self.sgr {
            let end = if release { 'm' } else { 'M' };
            let _ = write!(out, "\x1b[<{code};{x};{y}{end}");
        } else if let (Ok(x), Ok(y)) = (u8::try_from(x + 32), u8::try_from(y + 32)) {
            out.extend_from_slice(&[0x1b, b'[', b'M', code + 32, x, y]);
        } else {
            return;
        }
        self.last = Some(cell);
    }
}
