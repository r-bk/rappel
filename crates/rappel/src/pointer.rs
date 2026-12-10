use std::time::{Duration, Instant};

use rappel_linux::{PointerEvent, PointerKind, PointerShape};
use rappel_ui::row_offset;
use rappel_vt::{
    Key, KeyAction, KeyEvent, Mods, MouseAction, MouseButton, MouseEvent, PointerName,
    SelectionKind, Snapshot, Terminal,
};

const ROWS_PER_STEP: usize = 3;
const MAX_CLICKS: u8 = 3;

pub struct Pointer {
    cell: (f64, f64),
    row_height: u32,
    scale: f64,
    origin: (f64, f64),
    pane: Option<u32>,
    swipe: Swipe,
    held: Option<Held>,
    tracking: bool,
    named: Option<PointerName>,
    clicks: Clicks,
    drag: Drag,
    double_click: Duration,
    primary_paste: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub redraw: bool,
    pub copy: Option<String>,
    pub paste: bool,
}

#[derive(Default)]
struct Clicks {
    count: u8,
    at: Option<Instant>,
    from: (f64, f64),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    Off,
    Pending((u16, u16)),
    Selecting((u16, u16)),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Held {
    button: MouseButton,
    reported: bool,
}

#[derive(Default)]
struct Swipe {
    x: f64,
    y: f64,
    reports: bool,
}

impl Pointer {
    pub fn new(double_click: Duration, primary_paste: bool) -> Pointer {
        Pointer {
            cell: (1.0, 1.0),
            row_height: 1,
            scale: 1.0,
            origin: (0.0, 0.0),
            pane: None,
            swipe: Swipe::default(),
            held: None,
            tracking: false,
            named: None,
            clicks: Clicks::default(),
            drag: Drag::Off,
            double_click,
            primary_paste,
        }
    }

    pub fn set_clicks(&mut self, double_click: Duration, primary_paste: bool) {
        self.double_click = double_click;
        self.primary_paste = primary_paste;
    }

    pub fn set_cell(&mut self, (width, height): (u32, u32), scale: f64) {
        let logical = |pixels: u32| f64::from(pixels.max(1)) / scale;
        self.cell = (logical(width), logical(height));
        self.row_height = height.max(1);
        self.scale = scale;
    }

    pub fn set_terminal(&mut self, tracking: bool, named: Option<PointerName>) {
        self.tracking = tracking;
        self.named = named;
    }

    pub fn set_origin(&mut self, origin: (f64, f64)) {
        self.origin = origin;
    }

    pub fn holds(&self) -> bool {
        self.held.is_some()
    }

    pub fn shape(&self) -> PointerShape {
        match self.named {
            Some(name) => PointerShape::Named(name),
            None if self.tracking => PointerShape::Arrow,
            None => PointerShape::Text,
        }
    }

    pub fn pane(&self) -> Option<u32> {
        self.pane
    }

    pub fn aim(&mut self, pane: u32, (tracking, named): (bool, Option<PointerName>)) {
        self.held = None;
        self.swipe = Swipe::default();
        self.drag = Drag::Off;
        self.clicks = Clicks::default();
        self.pane = Some(pane);
        self.set_terminal(tracking, named);
    }

    pub fn without_terminal(&mut self, event: &PointerEvent) -> bool {
        match event.kind {
            PointerKind::Enter => true,
            PointerKind::Leave => {
                self.held = None;
                self.swipe = Swipe::default();
                self.drag = Drag::Off;
                true
            }
            PointerKind::Motion => !self.tracking && self.held.is_none(),
            PointerKind::Press(_)
            | PointerKind::Release(_)
            | PointerKind::Wheel { .. }
            | PointerKind::Scroll { .. } => false,
        }
    }

    pub fn handle(
        &mut self,
        event: &PointerEvent,
        now: Instant,
        terminal: &mut Terminal,
        shown: &Snapshot,
        input: &mut Vec<u8>,
    ) -> Outcome {
        let cell = self.cell((event.x, event.y), terminal, shown);
        self.tracking = terminal.mouse_tracking();
        self.named = terminal.pointer_shape();
        let reports = self.reports(event);
        let outcome = match event.kind {
            PointerKind::Press(MouseButton::Left) if !reports => {
                let count =
                    self.clicks
                        .press(now, self.double_click, (event.x, event.y), self.cell.0);
                self.select(count, cell, terminal)
            }
            PointerKind::Press(MouseButton::Middle) if !reports && self.primary_paste => Outcome {
                paste: true,
                ..Outcome::default()
            },
            PointerKind::Release(MouseButton::Left) => self.end_drag(terminal),
            PointerKind::Motion
                if !reports
                    && self
                        .held
                        .is_some_and(|held| held.button == MouseButton::Left) =>
            {
                self.drag_to(cell, terminal)
            }
            _ => Outcome::default(),
        };
        let redraw = self.forward(event, cell, reports, terminal, input);
        Outcome {
            redraw: outcome.redraw || redraw,
            ..outcome
        }
    }

    fn select(&mut self, count: u8, (row, col): (u16, u16), terminal: &mut Terminal) -> Outcome {
        match count {
            1 => {
                terminal.clear_selection();
                self.drag = Drag::Pending((row, col));
            }
            2 | 3 => {
                let kind = if count == 2 {
                    SelectionKind::Words
                } else {
                    SelectionKind::Lines
                };
                terminal.select(row, col, kind);
                self.drag = Drag::Selecting((row, col));
            }
            _ => {}
        }
        Outcome {
            redraw: true,
            ..Outcome::default()
        }
    }

    fn drag_to(&mut self, cell: (u16, u16), terminal: &mut Terminal) -> Outcome {
        match self.drag {
            Drag::Pending(from) if from != cell => {
                terminal.select(from.0, from.1, SelectionKind::Cells);
            }
            Drag::Selecting(last) if last != cell => {}
            Drag::Off | Drag::Pending(_) | Drag::Selecting(_) => return Outcome::default(),
        }
        terminal.extend_selection(cell.0, cell.1);
        self.drag = Drag::Selecting(cell);
        Outcome {
            redraw: true,
            ..Outcome::default()
        }
    }

    fn end_drag(&mut self, terminal: &Terminal) -> Outcome {
        let selecting = matches!(self.drag, Drag::Selecting(_));
        self.drag = Drag::Off;
        Outcome {
            copy: selecting
                .then(|| terminal.selection_text())
                .flatten()
                .filter(|text| !text.is_empty()),
            ..Outcome::default()
        }
    }

    fn forward(
        &mut self,
        event: &PointerEvent,
        (row, col): (u16, u16),
        reports: bool,
        terminal: &mut Terminal,
        input: &mut Vec<u8>,
    ) -> bool {
        let alternate = terminal.alternate_screen();
        let arrows = terminal.alternate_scroll();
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
                false
            }
            PointerKind::Release(button) => {
                if self.held.is_some_and(|held| held.button == button) {
                    self.held = None;
                }
                if reports {
                    report(MouseAction::Release, Some(button));
                }
                false
            }
            PointerKind::Motion if reports => {
                report(MouseAction::Motion, self.held.map(|held| held.button));
                false
            }
            PointerKind::Wheel { x, y } if reports => {
                for button in wheel_buttons(x, y) {
                    report(MouseAction::Press, Some(button));
                }
                false
            }
            PointerKind::Wheel { .. } if alternate && !arrows => false,
            PointerKind::Wheel { y, .. } if alternate => {
                let key = if y < 0 { Key::Up } else { Key::Down };
                for _ in 0..rows(y) {
                    terminal.encode_key(&arrow(key), input);
                }
                false
            }
            PointerKind::Wheel { y, .. } => {
                let before = terminal.view_offset();
                if y < 0 {
                    terminal.scroll_view_up(rows(y));
                } else {
                    terminal.scroll_view_down(rows(y));
                }
                terminal.view_offset() != before
            }
            PointerKind::Scroll { x, y } if reports => {
                let (x, y) = self.swipe.steps(true, (x, y), self.cell);
                for button in wheel_buttons(x, y) {
                    report(MouseAction::Press, Some(button));
                }
                false
            }
            PointerKind::Scroll { .. } if alternate && !arrows => false,
            PointerKind::Scroll { x, y } if alternate => {
                let (_, steps) = self.swipe.steps(false, (x, y), self.cell);
                let key = if steps < 0 { Key::Up } else { Key::Down };
                for _ in 0..steps.unsigned_abs() {
                    terminal.encode_key(&arrow(key), input);
                }
                false
            }
            PointerKind::Scroll { y, .. } => {
                self.swipe = Swipe::default();
                let before = (terminal.view_offset(), terminal.view_fraction());
                terminal.scroll_view_by(-y / self.cell.1);
                (terminal.view_offset(), terminal.view_fraction()) != before
            }
            PointerKind::Motion | PointerKind::Enter | PointerKind::Leave => false,
        }
    }

    fn reports(&self, event: &PointerEvent) -> bool {
        match (event.kind, self.held) {
            (PointerKind::Motion, Some(held)) => held.reported,
            (PointerKind::Release(button), Some(held)) if held.button == button => held.reported,
            _ => self.tracking && !event.mods.contains(Mods::SHIFT),
        }
    }

    pub fn cell(&self, (x, y): (f64, f64), terminal: &Terminal, shown: &Snapshot) -> (u16, u16) {
        let (left, top) = self.origin;
        let (row, col) = self.cell_at(x - left, y - top, terminal);
        let text = shown
            .rows()
            .get(usize::from(row))
            .map_or(usize::from(col), |shown| shown.text_col(usize::from(col)));
        (row, u16::try_from(text).unwrap_or(col))
    }

    fn cell_at(&self, x: f64, y: f64, terminal: &Terminal) -> (u16, u16) {
        let index = |at: f64, size: f64, count: u16| {
            ((at / size).floor().max(0.0) as u16).min(count.saturating_sub(1))
        };
        let offset = row_offset(terminal.view_fraction(), self.row_height);
        let rows = terminal.rows().saturating_add(u16::from(offset > 0));
        let offset = f64::from(offset) / self.scale;
        (
            index(y + offset, self.cell.1, rows),
            index(x, self.cell.0, terminal.cols()),
        )
    }
}

impl Clicks {
    fn press(&mut self, now: Instant, repeat: Duration, at: (f64, f64), reach: f64) -> u8 {
        let soon = self
            .at
            .is_some_and(|before| now.saturating_duration_since(before) <= repeat);
        let near = (at.0 - self.from.0).hypot(at.1 - self.from.1) <= reach;
        if self.count > 0 && soon && near {
            self.count = (self.count + 1).min(MAX_CLICKS);
        } else {
            self.count = 1;
            self.from = at;
        }
        self.at = Some(now);
        self.count
    }
}

impl Swipe {
    fn steps(
        &mut self,
        reports: bool,
        (x, y): (f64, f64),
        (width, height): (f64, f64),
    ) -> (i32, i32) {
        if self.reports != reports {
            *self = Swipe {
                reports,
                ..Swipe::default()
            };
        }
        (add(&mut self.x, x, width), add(&mut self.y, y, height))
    }
}

fn add(rest: &mut f64, distance: f64, size: f64) -> i32 {
    if *rest * distance < 0.0 {
        *rest = 0.0;
    }
    *rest += distance;
    let steps = (*rest / size).trunc();
    *rest -= steps * size;
    steps as i32
}

fn wheel_buttons(x: i32, y: i32) -> impl Iterator<Item = MouseButton> {
    [
        (y, MouseButton::WheelUp, MouseButton::WheelDown),
        (x, MouseButton::WheelLeft, MouseButton::WheelRight),
    ]
    .into_iter()
    .flat_map(|(steps, back, forth)| {
        let button = if steps < 0 { back } else { forth };
        std::iter::repeat_n(button, steps.unsigned_abs() as usize)
    })
}

fn rows(steps: i32) -> usize {
    usize::try_from(steps.unsigned_abs())
        .unwrap_or(usize::MAX)
        .saturating_mul(ROWS_PER_STEP)
}

fn arrow(key: Key) -> KeyEvent {
    KeyEvent {
        key,
        action: KeyAction::Press,
        mods: Mods::default(),
        consumed: Mods::default(),
        text: String::new(),
        base: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (u32, u32) = (10, 20);
    const DOUBLE_CLICK: Duration = Duration::from_millis(400);

    fn pointer() -> Pointer {
        let mut pointer = Pointer::new(DOUBLE_CLICK, true);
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

    fn handle(
        pointer: &mut Pointer,
        event: &PointerEvent,
        now: Instant,
        terminal: &mut Terminal,
        input: &mut Vec<u8>,
    ) -> Outcome {
        let mut shown = Snapshot::default();
        terminal.snapshot(&mut shown);
        shown.reorder();
        pointer.handle(event, now, terminal, &shown, input)
    }

    fn sent(pointer: &mut Pointer, terminal: &mut Terminal, events: &[PointerEvent]) -> String {
        let mut input = Vec::new();
        for event in events {
            handle(pointer, event, Instant::now(), terminal, &mut input);
        }
        String::from_utf8(input).unwrap()
    }

    fn wheel(steps: i32) -> PointerEvent {
        at(PointerKind::Wheel { x: 0, y: steps }, 0, 0, Mods::default())
    }

    fn swipe(y: f64) -> PointerEvent {
        at(PointerKind::Scroll { x: 0.0, y }, 0, 0, Mods::default())
    }

    // Exercises the pointer over a terminal below the strip of window mode.
    // Simulates a strip 37 px tall inside a margin of 12 px: a click in
    // the strip, and a drag that starts in the terminal and goes up into
    // the strip.
    #[test]
    fn leaves_the_strip_to_the_window() {
        let mut terminal = Terminal::new(20, 5);
        terminal.advance(b"one two");
        let mut pointer = pointer();
        pointer.set_origin((12.0, 49.0));
        let none = Mods::default();
        let left = MouseButton::Left;
        let below = |kind, col, row| PointerEvent {
            x: at(kind, col, row, none).x + 12.0,
            y: at(kind, col, row, none).y + 49.0,
            ..at(kind, col, row, none)
        };
        let strip = |kind| PointerEvent {
            y: 20.0,
            ..at(kind, 2, 0, none)
        };
        // Nothing holds the pointer before a press.
        assert!(!pointer.holds());
        // A double click below the strip selects the word in the first
        // row of the terminal.
        let mut input = Vec::new();
        for kind in [
            PointerKind::Press(left),
            PointerKind::Release(left),
            PointerKind::Press(left),
        ] {
            handle(
                &mut pointer,
                &below(kind, 5, 0),
                Instant::now(),
                &mut terminal,
                &mut input,
            );
        }
        assert_eq!(terminal.selection_text().as_deref(), Some("two"));
        // Held down, the drag keeps the pointer as it goes up into the
        // strip, where it takes the first row, until the release.
        let up = strip(PointerKind::Motion);
        assert!(pointer.holds());
        handle(&mut pointer, &up, Instant::now(), &mut terminal, &mut input);
        assert_eq!(terminal.selection_text().as_deref(), Some("one two"));
        handle(
            &mut pointer,
            &strip(PointerKind::Release(left)),
            Instant::now(),
            &mut terminal,
            &mut input,
        );
        assert!(!pointer.holds());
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

    // Exercises the wheel over a program that does not ask for the pointer.
    // Simulates a shell whose output filled the scrollback, scrolled back
    // and forth by the wheel, and less on the alternate screen, which
    // scrolls by the cursor keys that the wheel turns into, in both modes
    // of those keys.
    #[test]
    fn scrolls_the_scrollback_with_the_wheel() {
        let mut terminal = Terminal::new(10, 3);
        let mut pointer = pointer();
        let mut input = Vec::new();
        for line in 1..=10 {
            terminal.advance(format!("{line}\r\n").as_bytes());
        }
        let mut turn = |steps, terminal: &mut Terminal| {
            handle(
                &mut pointer,
                &wheel(steps),
                Instant::now(),
                terminal,
                &mut input,
            )
            .redraw
        };
        // A step up moves the view three rows back, and asks for a frame.
        assert!(turn(-1, &mut terminal));
        assert_eq!(terminal.view_offset(), 3);
        // The view stops at the oldest row kept.
        assert!(turn(-5, &mut terminal));
        assert_eq!(terminal.view_offset(), 8);
        assert!(!turn(-1, &mut terminal));
        // Steps down move it forward, down to the screen.
        assert!(turn(2, &mut terminal));
        assert_eq!(terminal.view_offset(), 2);
        assert!(turn(1, &mut terminal));
        assert_eq!(terminal.view_offset(), 0);
        assert!(input.is_empty());
        // On the alternate screen a step sends three cursor keys.
        terminal.advance(b"\x1b[?1049h");
        let keys = [wheel(1), wheel(-1)];
        assert_eq!(
            sent(&mut pointer, &mut terminal, &keys),
            "\x1b[B\x1b[B\x1b[B\x1b[A\x1b[A\x1b[A"
        );
        // With the cursor keys in application mode, they follow it.
        terminal.advance(b"\x1b[?1h");
        assert_eq!(
            sent(&mut pointer, &mut terminal, &[wheel(-1)]),
            "\x1bOA\x1bOA\x1bOA"
        );
    }

    // Exercises mode 1007 on the alternate screen: while it is reset, the
    // wheel and the touchpad send no cursor keys and leave the view where
    // it is, a program that asks for the pointer still gets the wheel, and
    // setting the mode again brings the keys back.
    // Simulates a program that resets the mode and then asks for the
    // pointer, as Codex does, under steps of the wheel and two fingers that
    // scroll a row.
    #[test]
    fn sends_no_keys_for_the_wheel_while_alternate_scroll_is_reset() {
        let mut terminal = Terminal::new(10, 3);
        let mut pointer = pointer();
        for line in 1..=10 {
            terminal.advance(format!("{line}\r\n").as_bytes());
        }
        terminal.advance(b"\x1b[?1049h\x1b[?1007l");
        // The wheel and the touchpad send nothing, and ask for no frame.
        let mut input = Vec::new();
        for event in [wheel(1), wheel(-1), swipe(20.0)] {
            let outcome = handle(
                &mut pointer,
                &event,
                Instant::now(),
                &mut terminal,
                &mut input,
            );
            assert!(!outcome.redraw);
        }
        assert!(input.is_empty());
        assert_eq!(terminal.view_offset(), 0);
        // A program that asks for the pointer still gets the steps.
        terminal.advance(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(
            sent(&mut pointer, &mut terminal, &[wheel(1)]),
            "\x1b[<65;1;1M"
        );
        // Once the program lets the pointer go and sets the mode again, the
        // keys come back.
        terminal.advance(b"\x1b[?1000l\x1b[?1007h");
        assert_eq!(
            sent(&mut pointer, &mut terminal, &[wheel(1)]),
            "\x1b[B\x1b[B\x1b[B"
        );
    }

    // Exercises the touchpad over a shell on the primary screen.
    // Simulates a shell whose output filled the scrollback, under two
    // fingers that scroll up a quarter of a row and then three quarters,
    // down past the bottom, up past the oldest row, and down with Shift
    // held over a program that asks for the pointer: the view moves as far
    // as the fingers do, in fractions of a row of 20 px.
    #[test]
    fn scrolls_the_scrollback_by_pixels_with_the_touchpad() {
        let mut terminal = Terminal::new(10, 3);
        let mut pointer = pointer();
        let mut input = Vec::new();
        for line in 1..=10 {
            terminal.advance(format!("{line}\r\n").as_bytes());
        }
        let mut scroll = |event: PointerEvent, terminal: &mut Terminal| {
            handle(&mut pointer, &event, Instant::now(), terminal, &mut input).redraw
        };
        let position = |terminal: &Terminal| (terminal.view_offset(), terminal.view_fraction());
        // Scrolling up 5 px moves the view a quarter of a row back, so it
        // starts one row back, moved up by three quarters of a row.
        assert!(scroll(swipe(-5.0), &mut terminal));
        assert_eq!(position(&terminal), (1, 0.75));
        assert!(scroll(swipe(-15.0), &mut terminal));
        assert_eq!(position(&terminal), (1, 0.0));
        // Down past the bottom stops there, and asks for no frame after.
        assert!(scroll(swipe(30.0), &mut terminal));
        assert_eq!(position(&terminal), (0, 0.0));
        assert!(!scroll(swipe(5.0), &mut terminal));
        // Up past the oldest row stops on it.
        assert!(scroll(swipe(-1000.0), &mut terminal));
        assert_eq!(position(&terminal), (8, 0.0));
        // With Shift held over a program that asks for the pointer, the
        // touchpad still moves the view.
        terminal.advance(b"\x1b[?1000h");
        let shifted = PointerEvent {
            mods: Mods::SHIFT,
            ..swipe(10.0)
        };
        assert!(scroll(shifted, &mut terminal));
        assert_eq!(position(&terminal), (8, 0.5));
        assert!(input.is_empty());
    }

    // Exercises the touchpad over programs, which move their rows by whole
    // rows: a row of distance sends a cursor key on the alternate screen
    // and a step of the wheel to a program that asks for the pointer, and
    // the distance left below a row stays with the program it went to.
    // Simulates less on the alternate screen, under fingers that scroll a
    // row and a half down, half a row more, then turn up, and scroll again
    // around the pointer leaving the band, and then a program that sets
    // modes 1000 and 1006, under fingers that scroll down and to the
    // right, and that lets the pointer go again.
    #[test]
    fn sends_whole_rows_of_the_touchpad_to_programs() {
        let mut terminal = Terminal::new(10, 3);
        let mut pointer = pointer();
        terminal.advance(b"\x1b[?1049h");
        // A row of distance sends a key, and the rest waits for the next.
        assert_eq!(sent(&mut pointer, &mut terminal, &[swipe(30.0)]), "\x1b[B");
        assert_eq!(sent(&mut pointer, &mut terminal, &[swipe(10.0)]), "\x1b[B");
        // A turn the other way drops the rest.
        let turn = [swipe(15.0), swipe(-25.0)];
        assert_eq!(sent(&mut pointer, &mut terminal, &turn), "\x1b[A");
        // So does the pointer leaving the band, which the main loop handles
        // without the terminal: 15 px before and 15 px after send no key.
        assert_eq!(sent(&mut pointer, &mut terminal, &[swipe(15.0)]), "");
        let leave = at(PointerKind::Leave, 0, 0, Mods::default());
        assert!(pointer.without_terminal(&leave));
        assert_eq!(sent(&mut pointer, &mut terminal, &[swipe(15.0)]), "");
        // A program that asks for the pointer gets a step for each row
        // down, and for each cell to the right.
        terminal.advance(b"\x1b[?1000h\x1b[?1006h");
        let right = at(
            PointerKind::Scroll { x: 25.0, y: 0.0 },
            0,
            0,
            Mods::default(),
        );
        assert_eq!(
            sent(&mut pointer, &mut terminal, &[swipe(45.0), right]),
            "\x1b[<65;1;1M\x1b[<65;1;1M\x1b[<66;1;1M\x1b[<66;1;1M"
        );
        assert_eq!(terminal.view_offset(), 0);
        // The rest that the program left does not reach the cursor keys
        // once it lets the pointer go: 15 px after 15 px send no key.
        terminal.advance(b"\x1b[?1000l");
        assert_eq!(sent(&mut pointer, &mut terminal, &[swipe(15.0)]), "");
    }

    // Exercises the cell under the pointer over a view scrolled by pixels.
    // Simulates a shell scrolled back half a row, whose rows move up 10 px,
    // and a double click 5 px above the bottom of the last row, where the
    // row below the view shows.
    #[test]
    fn selects_in_the_row_that_the_touchpad_brings_in() {
        let mut terminal = Terminal::new(20, 3);
        terminal.advance(b"zero\r\none\r\ntwo\r\nthree");
        let mut pointer = pointer();
        let mut input = Vec::new();
        handle(
            &mut pointer,
            &swipe(-10.0),
            Instant::now(),
            &mut terminal,
            &mut input,
        );
        // Double-click low in the last row.
        let low = |kind| PointerEvent {
            kind,
            x: 3.0,
            y: 55.0,
            mods: Mods::default(),
        };
        let left = MouseButton::Left;
        let events: Vec<(PointerEvent, Duration)> = [0, 100]
            .into_iter()
            .flat_map(|after| {
                let after = Duration::from_millis(after);
                [
                    (low(PointerKind::Press(left)), after),
                    (low(PointerKind::Release(left)), after),
                ]
            })
            .collect();
        // The word of the row below the view is copied.
        let start = Instant::now();
        assert_eq!(
            copied(&mut pointer, &mut terminal, start, &events).as_deref(),
            Some("three")
        );
    }

    fn copied(
        pointer: &mut Pointer,
        terminal: &mut Terminal,
        start: Instant,
        events: &[(PointerEvent, Duration)],
    ) -> Option<String> {
        let mut input = Vec::new();
        let mut copy = None;
        for (event, after) in events {
            let outcome = handle(pointer, event, start + *after, terminal, &mut input);
            copy = outcome.copy.or(copy);
        }
        assert!(input.is_empty());
        copy
    }

    fn click(col: u16, row: u16, after: u64, mods: Mods) -> [(PointerEvent, Duration); 2] {
        let after = Duration::from_millis(after);
        let left = MouseButton::Left;
        [
            (at(PointerKind::Press(left), col, row, mods), after),
            (at(PointerKind::Release(left), col, row, mods), after),
        ]
    }

    // Exercises selecting text with the pointer, which copies the text to
    // the primary selection when the button comes up.
    // Simulates a drag across a word, a click that clears the selection,
    // double and triple clicks, clicks too slow or too far apart to count
    // as one, a fourth quick click, clicks as slow under a longer
    // double-click time of the desktop, and a drag with Shift held over a
    // program that asks for the pointer.
    #[test]
    fn selects_text_with_drags_and_clicks() {
        let mut terminal = Terminal::new(20, 3);
        terminal.advance(b"hello world\r\nsecond line");
        let mut pointer = pointer();
        let start = Instant::now();
        let none = Mods::default();
        let left = MouseButton::Left;
        let drag = |mods| {
            [
                (at(PointerKind::Press(left), 0, 0, mods), Duration::ZERO),
                (at(PointerKind::Motion, 2, 0, mods), Duration::ZERO),
                (at(PointerKind::Motion, 4, 0, mods), Duration::ZERO),
                (at(PointerKind::Release(left), 4, 0, mods), Duration::ZERO),
            ]
        };
        // A drag selects the cells it crosses.
        let copy = copied(&mut pointer, &mut terminal, start, &drag(none));
        assert_eq!(copy.as_deref(), Some("hello"));
        // A click alone clears the selection and copies nothing.
        let copy = copied(&mut pointer, &mut terminal, start, &click(2, 1, 1000, none));
        assert_eq!((copy, terminal.selection_text()), (None, None));
        // A double click selects a word.
        let double = [click(7, 0, 2000, none), click(8, 0, 2200, none)].concat();
        let copy = copied(&mut pointer, &mut terminal, start, &double);
        assert_eq!(copy.as_deref(), Some("world"));
        // A triple click selects the line.
        let triple = [
            click(1, 1, 3000, none),
            click(1, 1, 3300, none),
            click(1, 1, 3600, none),
        ]
        .concat();
        let copy = copied(&mut pointer, &mut terminal, start, &triple);
        assert_eq!(copy.as_deref(), Some("second line\n"));
        // A fourth quick click still selects the line.
        let copy = copied(&mut pointer, &mut terminal, start, &click(1, 1, 3900, none));
        assert_eq!(copy.as_deref(), Some("second line\n"));
        // A second click after the double-click time starts over.
        let slow = [click(7, 0, 5000, none), click(7, 0, 5600, none)].concat();
        assert_eq!(copied(&mut pointer, &mut terminal, start, &slow), None);
        // So does a second click more than a cell away from the first.
        let far = [click(7, 0, 7000, none), click(9, 0, 7100, none)].concat();
        assert_eq!(copied(&mut pointer, &mut terminal, start, &far), None);
        // With a double-click time of a second, the slow clicks select a
        // word.
        pointer.set_clicks(Duration::from_secs(1), true);
        let slow = [click(7, 0, 9000, none), click(7, 0, 9600, none)].concat();
        let copy = copied(&mut pointer, &mut terminal, start, &slow);
        assert_eq!(copy.as_deref(), Some("world"));
        // With Shift held, a program that asks for the pointer gets nothing,
        // and the drag selects.
        terminal.advance(b"\x1b[?1000h");
        let copy = copied(&mut pointer, &mut terminal, start, &drag(Mods::SHIFT));
        assert_eq!(copy.as_deref(), Some("hello"));
    }

    // Exercises the pointer over a row whose cells show in another order
    // than that of its text: a drag, a double click, a report to a program
    // and the cell under the pointer all go to the cell of the text that
    // shows where the pointer is.
    // Simulates a Latin word and two Hebrew words, which show from right to
    // left after it, a drag over the two letters that show left of the
    // first letter of the first Hebrew word, a double click on the last
    // letter of the second word, and a click over a program that sets modes
    // 1000 and 1006.
    #[test]
    fn maps_the_pointer_to_the_cell_of_the_text_under_it() {
        let mut terminal = Terminal::new(10, 2);
        terminal.advance("AB \u{5d0}\u{5d1}\u{5d2} \u{5d3}\u{5d4}".as_bytes());
        let mut pointer = pointer();
        let start = Instant::now();
        let none = Mods::default();
        let left = MouseButton::Left;
        // Columns 3 to 8 show the text from its column 8 down to 3: the
        // drag over columns 6 and 7 crosses the second and the third letter
        // of the first word.
        let drag = [
            (at(PointerKind::Press(left), 6, 0, none), Duration::ZERO),
            (at(PointerKind::Motion, 7, 0, none), Duration::ZERO),
            (at(PointerKind::Release(left), 7, 0, none), Duration::ZERO),
        ];
        let copy = copied(&mut pointer, &mut terminal, start, &drag);
        assert_eq!(copy.as_deref(), Some("\u{5d1}\u{5d2}"));
        // A double click on column 3, which shows the last letter of the
        // text, selects the second word.
        let double = [click(3, 0, 1000, none), click(3, 0, 1100, none)].concat();
        let copy = copied(&mut pointer, &mut terminal, start, &double);
        assert_eq!(copy.as_deref(), Some("\u{5d3}\u{5d4}"));
        // The cell under the pointer in column 8 is the first letter.
        let mut shown = Snapshot::default();
        terminal.snapshot(&mut shown);
        shown.reorder();
        let over = at(PointerKind::Motion, 8, 0, none);
        assert_eq!(pointer.cell((over.x, over.y), &terminal, &shown), (0, 3));
        // A program gets the column of the text, counted from one.
        terminal.advance(b"\x1b[?1000h\x1b[?1006h");
        let click = [
            at(PointerKind::Press(left), 3, 0, none),
            at(PointerKind::Release(left), 3, 0, none),
        ];
        assert_eq!(
            sent(&mut pointer, &mut terminal, &click),
            "\x1b[<0;9;1M\x1b[<0;9;1m"
        );
    }

    // Exercises the middle button, which pastes the primary selection.
    // Simulates a middle click over a shell, over a program that asks for
    // the pointer, and over that program with Shift held, then the same
    // clicks with `gtk-enable-primary-paste` off.
    #[test]
    fn pastes_the_primary_selection_on_a_middle_click() {
        let middle = |mods| at(PointerKind::Press(MouseButton::Middle), 1, 1, mods);
        let press = |pointer: &mut Pointer, mods, terminal: &mut Terminal, input: &mut Vec<u8>| {
            handle(pointer, &middle(mods), Instant::now(), terminal, input).paste
        };
        let mut terminal = Terminal::new(20, 3);
        let mut pointer = pointer();
        let mut input = Vec::new();
        // Over a shell, the click pastes.
        assert!(press(
            &mut pointer,
            Mods::default(),
            &mut terminal,
            &mut input
        ));
        // A program that asks for the pointer gets the click instead.
        terminal.advance(b"\x1b[?1000h");
        assert!(!press(
            &mut pointer,
            Mods::default(),
            &mut terminal,
            &mut input
        ));
        // With Shift held, the click pastes again.
        assert!(press(&mut pointer, Mods::SHIFT, &mut terminal, &mut input));
        assert_eq!(input, b"\x1b[M!\"\"");
        // With primary paste off, the click pastes nothing over a shell,
        // nor with Shift held over the program, which still gets the click
        // without Shift.
        let mut terminal = Terminal::new(20, 3);
        pointer.set_clicks(DOUBLE_CLICK, false);
        let mut input = Vec::new();
        assert!(!press(
            &mut pointer,
            Mods::default(),
            &mut terminal,
            &mut input
        ));
        terminal.advance(b"\x1b[?1000h");
        assert!(!press(&mut pointer, Mods::SHIFT, &mut terminal, &mut input));
        assert!(input.is_empty());
        assert!(!press(
            &mut pointer,
            Mods::default(),
            &mut terminal,
            &mut input
        ));
        assert_eq!(input, b"\x1b[M!\"\"");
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

    // Exercises the shape of the pointer over the cells: the shape that a
    // program sets, else the arrow while a program takes the mouse, else
    // the text cursor.
    // Simulates a program that takes the mouse, sets the hand over a link
    // of its own, lets the mouse go and gives the pointer back, and then a
    // shape that the IO thread reports for a tab that shows.
    #[test]
    fn shows_the_shape_that_a_program_sets_over_the_cells() {
        let mut terminal = Terminal::new(10, 3);
        let mut pointer = pointer();
        let motion = [at(PointerKind::Motion, 1, 1, Mods::default())];
        assert_eq!(pointer.shape(), PointerShape::Text);
        // While the program takes the mouse, the arrow.
        terminal.advance(b"\x1b[?1000h");
        sent(&mut pointer, &mut terminal, &motion);
        assert_eq!(pointer.shape(), PointerShape::Arrow);
        // The shape that it sets shows instead, and stays once it lets the
        // mouse go.
        let hand = PointerShape::Named(PointerName::Pointer);
        terminal.advance(b"\x1b]22;pointer\x1b\\");
        sent(&mut pointer, &mut terminal, &motion);
        assert_eq!(pointer.shape(), hand);
        terminal.advance(b"\x1b[?1000l");
        sent(&mut pointer, &mut terminal, &motion);
        assert_eq!(pointer.shape(), hand);
        // An empty name gives the text cursor back.
        terminal.advance(b"\x1b]22;\x1b\\");
        sent(&mut pointer, &mut terminal, &motion);
        assert_eq!(pointer.shape(), PointerShape::Text);
        // The state of the IO thread sets it too.
        pointer.set_terminal(true, Some(PointerName::Wait));
        assert_eq!(pointer.shape(), PointerShape::Named(PointerName::Wait));
    }

    // Exercises aiming the pointer at the pane under it.
    // Simulates a click in a pane, then a second one at the same place in
    // the pane beside it as fast as a double click.
    #[test]
    fn counts_the_clicks_of_each_pane_alone() {
        let mut first = Terminal::new(20, 3);
        first.advance(b"one two");
        let mut second = Terminal::new(20, 3);
        second.advance(b"three four");
        let mut pointer = pointer();
        let left = MouseButton::Left;
        let none = Mods::default();
        let click = [
            at(PointerKind::Press(left), 1, 0, none),
            at(PointerKind::Release(left), 1, 0, none),
        ];
        // The pointer aims at the first pane and clicks in it.
        pointer.aim(7, (false, None));
        assert_eq!(pointer.pane(), Some(7));
        sent(&mut pointer, &mut first, &click);
        // It aims at the second pane, where the next press is a first
        // click, which selects nothing, rather than a double click, which
        // would select a word.
        pointer.aim(8, (false, None));
        assert_eq!(pointer.pane(), Some(8));
        sent(&mut pointer, &mut second, &click[..1]);
        assert_eq!(second.selection_text(), None);
        // A program that asks for the pointer gives it the arrow there.
        pointer.aim(8, (true, None));
        assert_eq!(pointer.shape(), PointerShape::Arrow);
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
        pointer.set_terminal(true, None);
        assert!(!pointer.without_terminal(&at(PointerKind::Motion, 1, 1, none)));
        // A press, then a leave, which ends the gesture.
        let press = [at(PointerKind::Press(left), 1, 1, none)];
        assert_eq!(sent(&mut pointer, &mut terminal, &press), "\x1b[<0;2;2M");
        assert!(pointer.without_terminal(&at(PointerKind::Leave, 1, 1, none)));
        // A motion after it carries no button, which mode 1002 drops.
        let motion = [at(PointerKind::Motion, 3, 1, none)];
        assert_eq!(sent(&mut pointer, &mut terminal, &motion), "");
    }

    // Exercises the end of a selecting drag: the release of its button, or
    // the pointer leaving.
    // Simulates Shift let go early in a drag that selects over tmux, and
    // the band hiding in the middle of a drag.
    #[test]
    fn keeps_selecting_until_the_button_comes_up_or_the_pointer_leaves() {
        let mut terminal = Terminal::new(20, 3);
        terminal.advance(b"hello world\r\nsecond line\x1b[?1002h");
        let mut pointer = pointer();
        let start = Instant::now();
        let left = MouseButton::Left;
        let none = Mods::default();
        let now = Duration::ZERO;
        // A drag that Shift started selects to its end, with Shift let go
        // before the motion and the release, and sends nothing.
        let drag = [
            (at(PointerKind::Press(left), 0, 0, Mods::SHIFT), now),
            (at(PointerKind::Motion, 4, 0, none), now),
            (at(PointerKind::Release(left), 4, 0, none), now),
        ];
        let copy = copied(&mut pointer, &mut terminal, start, &drag);
        assert_eq!(copy.as_deref(), Some("hello"));
        // A drag that the pointer leaves extends no more after it.
        terminal.advance(b"\x1b[?1002l");
        let later = Duration::from_secs(1);
        let begun = [
            (at(PointerKind::Press(left), 0, 1, none), later),
            (at(PointerKind::Motion, 3, 1, none), later),
        ];
        copied(&mut pointer, &mut terminal, start, &begun);
        assert!(pointer.without_terminal(&at(PointerKind::Leave, 3, 1, none)));
        let after = [(at(PointerKind::Motion, 9, 1, none), later)];
        copied(&mut pointer, &mut terminal, start, &after);
        assert_eq!(terminal.selection_text().as_deref(), Some("seco"));
    }
}
