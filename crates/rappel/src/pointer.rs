use rappel_linux::{PointerEvent, PointerKind};
use rappel_vt::{Mods, MouseAction, MouseButton, MouseEvent, Terminal};

pub struct Pointer {
    cell: (f64, f64),
    held: Option<Held>,
    tracking: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Held {
    button: MouseButton,
    reported: bool,
}

impl Pointer {
    pub fn new() -> Pointer {
        Pointer {
            cell: (1.0, 1.0),
            held: None,
            tracking: false,
        }
    }

    pub fn set_cell(&mut self, (width, height): (u32, u32), scale: f64) {
        let logical = |pixels: u32| f64::from(pixels.max(1)) / scale;
        self.cell = (logical(width), logical(height));
    }

    pub fn set_tracking(&mut self, tracking: bool) {
        self.tracking = tracking;
    }

    pub fn without_terminal(&mut self, event: &PointerEvent) -> bool {
        match event.kind {
            PointerKind::Enter => true,
            PointerKind::Leave => {
                self.held = None;
                true
            }
            PointerKind::Motion => !self.tracking && self.held.is_none(),
            PointerKind::Press(_) | PointerKind::Release(_) | PointerKind::Wheel { .. } => false,
        }
    }

    pub fn handle(&mut self, event: &PointerEvent, terminal: &mut Terminal, input: &mut Vec<u8>) {
        let (row, col) = self.cell_at(event.x, event.y, terminal);
        self.tracking = terminal.mouse_tracking();
        let reports = self.reports(event);
        let mut report = |action, button| {
            let mouse = MouseEvent {
                action,
                button,
                row,
                col,
                mods: event.mods,
            };
            terminal.encode_mouse(&mouse, input);
        };
        match event.kind {
            PointerKind::Press(button) => {
                self.held.get_or_insert(Held {
                    button,
                    reported: reports,
                });
                if reports {
                    report(MouseAction::Press, Some(button));
                }
            }
            PointerKind::Release(button) => {
                if self.held.is_some_and(|held| held.button == button) {
                    self.held = None;
                }
                if reports {
                    report(MouseAction::Release, Some(button));
                }
            }
            PointerKind::Motion if reports => {
                report(MouseAction::Motion, self.held.map(|held| held.button));
            }
            PointerKind::Wheel { x, y } if reports => {
                for (steps, back, forth) in [
                    (y, MouseButton::WheelUp, MouseButton::WheelDown),
                    (x, MouseButton::WheelLeft, MouseButton::WheelRight),
                ] {
                    let button = if steps < 0 { back } else { forth };
                    for _ in 0..steps.unsigned_abs() {
                        report(MouseAction::Press, Some(button));
                    }
                }
            }
            PointerKind::Motion | PointerKind::Wheel { .. } => {}
            PointerKind::Enter | PointerKind::Leave => {}
        }
    }

    fn reports(&self, event: &PointerEvent) -> bool {
        match (event.kind, self.held) {
            (PointerKind::Motion, Some(held)) => held.reported,
            (PointerKind::Release(button), Some(held)) if held.button == button => held.reported,
            _ => self.tracking && !event.mods.contains(Mods::SHIFT),
        }
    }

    fn cell_at(&self, x: f64, y: f64, terminal: &Terminal) -> (u16, u16) {
        let index = |at: f64, size: f64, count: u16| {
            ((at / size).floor().max(0.0) as u16).min(count.saturating_sub(1))
        };
        (
            index(y, self.cell.1, terminal.rows()),
            index(x, self.cell.0, terminal.cols()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (u32, u32) = (10, 20);

    fn pointer() -> Pointer {
        let mut pointer = Pointer::new();
        pointer.set_cell(CELL, 1.0);
        pointer
    }

    fn at(kind: PointerKind, col: u16, row: u16, mods: Mods) -> PointerEvent {
        PointerEvent {
            kind,
            x: f64::from(col) * f64::from(CELL.0) + 3.0,
            y: f64::from(row) * f64::from(CELL.1) + 7.0,
            mods,
        }
    }

    fn sent(pointer: &mut Pointer, terminal: &mut Terminal, events: &[PointerEvent]) -> String {
        let mut input = Vec::new();
        for event in events {
            pointer.handle(event, terminal, &mut input);
        }
        String::from_utf8(input).unwrap()
    }

    // Exercises the reports of the pointer to a program that asks for them.
    // Simulates a program that sets modes 1002 and 1006, as tmux and vim do,
    // a click, a drag into another cell with Ctrl held, the wheel down and
    // up, a click past the edge of the grid, and a click with Shift held,
    // which rappel keeps for itself.
    #[test]
    fn reports_the_pointer_to_programs_that_ask_for_it() {
        let mut terminal = Terminal::new(20, 5);
        let mut pointer = pointer();
        let none = Mods::default();
        let left = MouseButton::Left;
        // Without a mode, nothing is reported.
        let click = [
            at(PointerKind::Press(left), 2, 1, none),
            at(PointerKind::Release(left), 2, 1, none),
        ];
        assert_eq!(sent(&mut pointer, &mut terminal, &click), "");
        // With modes 1002 and 1006, a click reports its press and release
        // at its cell, counted from one.
        terminal.advance(b"\x1b[?1002h\x1b[?1006h");
        assert_eq!(
            sent(&mut pointer, &mut terminal, &click),
            "\x1b[<0;3;2M\x1b[<0;3;2m"
        );
        // A drag reports the motion with the button held and Ctrl.
        let drag = [
            at(PointerKind::Press(left), 2, 1, Mods::CTRL),
            at(PointerKind::Motion, 4, 1, Mods::CTRL),
            at(PointerKind::Release(left), 4, 1, Mods::CTRL),
        ];
        assert_eq!(
            sent(&mut pointer, &mut terminal, &drag),
            "\x1b[<16;3;2M\x1b[<48;5;2M\x1b[<16;5;2m"
        );
        // A step of the wheel is a press of button 4 or 5.
        let wheel = [
            at(PointerKind::Wheel { x: 0, y: 2 }, 0, 0, none),
            at(PointerKind::Wheel { x: 0, y: -1 }, 0, 0, none),
        ];
        assert_eq!(
            sent(&mut pointer, &mut terminal, &wheel),
            "\x1b[<65;1;1M\x1b[<65;1;1M\x1b[<64;1;1M"
        );
        // A click past the grid takes its last cell.
        let past = [PointerEvent {
            x: 1000.0,
            y: -5.0,
            ..at(PointerKind::Press(left), 0, 0, none)
        }];
        assert_eq!(sent(&mut pointer, &mut terminal, &past), "\x1b[<0;20;1M");
        // With Shift held, nothing is reported.
        let shifted = [at(PointerKind::Press(left), 2, 1, Mods::SHIFT)];
        assert_eq!(sent(&mut pointer, &mut terminal, &shifted), "");
    }

    // Exercises who gets the gesture of a button: the program or rappel,
    // as its press decided, whatever Shift does before the release.
    // Simulates Shift pressed between the press and the release over tmux,
    // and Shift let go before the drag and the release that select.
    #[test]
    fn keeps_a_gesture_with_whoever_got_its_press() {
        let mut terminal = Terminal::new(20, 5);
        terminal.advance(b"\x1b[?1002h\x1b[?1006h");
        let left = MouseButton::Left;
        let none = Mods::default();
        // A press that went to the program sends its release there, with
        // Shift held by then, which the release reports.
        let shift_late = [
            at(PointerKind::Press(left), 1, 1, none),
            at(PointerKind::Release(left), 1, 1, Mods::SHIFT),
        ];
        assert_eq!(
            sent(&mut pointer(), &mut terminal, &shift_late),
            "\x1b[<0;2;2M\x1b[<4;2;2m"
        );
        // A press with Shift sends nothing of its gesture, with Shift let
        // go before the motion and the release.
        let shift_early = [
            at(PointerKind::Press(left), 1, 1, Mods::SHIFT),
            at(PointerKind::Motion, 3, 1, none),
            at(PointerKind::Release(left), 3, 1, none),
        ];
        assert_eq!(sent(&mut pointer(), &mut terminal, &shift_early), "");
    }

    // Exercises the pointer events that need no terminal, and the leave,
    // which ends a gesture.
    // Simulates a drag over tmux when the band hides before the release,
    // and the motion that comes when it shows again.
    #[test]
    fn forgets_the_buttons_when_the_pointer_leaves() {
        let mut terminal = Terminal::new(20, 5);
        let mut pointer = pointer();
        let left = MouseButton::Left;
        let none = Mods::default();
        // Without a program that asks for the pointer, an entry and a
        // motion with no button need no terminal.
        assert!(pointer.without_terminal(&at(PointerKind::Enter, 1, 1, none)));
        assert!(pointer.without_terminal(&at(PointerKind::Motion, 1, 1, none)));
        // While a program asks for it, a motion does.
        terminal.advance(b"\x1b[?1002h\x1b[?1006h");
        pointer.set_tracking(true);
        assert!(!pointer.without_terminal(&at(PointerKind::Motion, 1, 1, none)));
        // A press, then a leave, which ends the gesture.
        let press = [at(PointerKind::Press(left), 1, 1, none)];
        assert_eq!(sent(&mut pointer, &mut terminal, &press), "\x1b[<0;2;2M");
        assert!(pointer.without_terminal(&at(PointerKind::Leave, 1, 1, none)));
        // A motion after it carries no button, which mode 1002 drops.
        let motion = [at(PointerKind::Motion, 3, 1, none)];
        assert_eq!(sent(&mut pointer, &mut terminal, &motion), "");
    }
}
