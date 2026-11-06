use rappel_vt::{Mods, MouseAction, MouseButton, MouseEvent, Terminal};

fn event(action: MouseAction, button: Option<MouseButton>, row: u16, col: u16) -> MouseEvent {
    MouseEvent {
        action,
        button,
        row,
        col,
        mods: Mods::default(),
    }
}

fn press(button: MouseButton, row: u16, col: u16) -> MouseEvent {
    event(MouseAction::Press, Some(button), row, col)
}

fn release(button: MouseButton, row: u16, col: u16) -> MouseEvent {
    event(MouseAction::Release, Some(button), row, col)
}

fn motion(button: Option<MouseButton>, row: u16, col: u16) -> MouseEvent {
    event(MouseAction::Motion, button, row, col)
}

fn encode(term: &mut Terminal, events: &[MouseEvent]) -> Vec<u8> {
    let mut out = Vec::new();
    for event in events {
        term.encode_mouse(event, &mut out);
    }
    out
}

// Exercises the terminal without mouse tracking: no event is reported,
// and the binary is told that the mouse is its own.
// Simulates a shell, where the mouse selects text instead.
#[test]
fn nothing_is_reported_without_tracking() {
    let mut term = Terminal::new(20, 5);
    assert!(!term.mouse_tracking());
    let events = [
        press(MouseButton::Left, 1, 1),
        motion(Some(MouseButton::Left), 1, 2),
        release(MouseButton::Left, 1, 2),
    ];
    assert_eq!(encode(&mut term, &events), b"");
}

// Exercises mode 1000 in xterm's default encoding: presses and releases
// are reported, a release as button 3, with the modifiers added to the
// button code and the coordinates counted from 1, each plus 32 in one
// byte. Motion is not reported, and neither is the release of a wheel.
// Simulates a program such as mc that wants clicks only.
#[test]
fn click_tracking_reports_presses_and_releases() {
    let mut term = Terminal::new(20, 5);
    term.advance(b"\x1b[?1000h");
    assert!(term.mouse_tracking());
    // Press and release the left button on row 3, column 5.
    let events = [
        press(MouseButton::Left, 2, 4),
        motion(Some(MouseButton::Left), 2, 6),
        release(MouseButton::Left, 2, 6),
    ];
    assert_eq!(encode(&mut term, &events), b"\x1b[M %#\x1b[M#'#");
    // The middle and the right button, and the wheel, whose step left is
    // button 7 and right button 6: a wheel step is a press only.
    let events = [
        press(MouseButton::Middle, 0, 0),
        press(MouseButton::Right, 0, 0),
        press(MouseButton::WheelUp, 0, 0),
        release(MouseButton::WheelUp, 0, 0),
        press(MouseButton::WheelDown, 0, 0),
        press(MouseButton::WheelLeft, 0, 0),
        press(MouseButton::WheelRight, 0, 0),
        press(MouseButton::Back, 0, 0),
        press(MouseButton::Forward, 0, 0),
    ];
    let codes: Vec<u8> = encode(&mut term, &events)
        .chunks(6)
        .map(|report| report[3] - 32)
        .collect();
    assert_eq!(codes, [1, 2, 64, 65, 67, 66, 128, 129]);
    // Shift adds 4, Alt 8 and Ctrl 16.
    let mut event = press(MouseButton::Right, 0, 0);
    event.mods = Mods::SHIFT | Mods::ALT | Mods::CTRL | Mods::SUPER;
    assert_eq!(encode(&mut term, &[event]), b"\x1b[M>!!");
}

// Exercises mode 1002: motion is reported while a button is down, with
// 32 added to the code, and only when it reaches another cell.
// Simulates a program that lets the user drag a selection or a window
// border, such as tmux.
#[test]
fn drag_tracking_reports_motion_with_a_button() {
    let mut term = Terminal::new(20, 5);
    term.advance(b"\x1b[?1002h");
    let events = [
        // Motion without a button is not reported.
        motion(None, 0, 0),
        // The press is reported.
        press(MouseButton::Left, 0, 0),
        // Motion inside the cell of the press is not reported.
        motion(Some(MouseButton::Left), 0, 0),
        // Motion to another cell is reported as the left button plus 32.
        motion(Some(MouseButton::Left), 0, 1),
        // Motion inside the same cell again is not reported.
        motion(Some(MouseButton::Left), 0, 1),
        // Motion to a new cell with the right button carries that button.
        motion(Some(MouseButton::Right), 1, 1),
        // The release is reported as button 3.
        release(MouseButton::Left, 1, 1),
    ];
    // Only the press, the two moves to new cells and the release are sent.
    assert_eq!(
        encode(&mut term, &events),
        b"\x1b[M !!\x1b[M@\"!\x1b[MB\"\"\x1b[M#\"\""
    );
}

// Exercises mode 1003: motion is reported with or without a button, as
// button 3 when none is down.
// Simulates a program that highlights what is under the pointer.
#[test]
fn motion_tracking_reports_all_motion() {
    let mut term = Terminal::new(20, 5);
    term.advance(b"\x1b[?1003h");
    // Motion without a button in the first cell, again in the same cell,
    // then in the last cell.
    let events = [motion(None, 0, 0), motion(None, 0, 0), motion(None, 4, 19)];
    // The first and last are reported as button 3 plus 32; the repeat in
    // the same cell is not.
    assert_eq!(encode(&mut term, &events), b"\x1b[MC!!\x1b[MC4%");
}

// Exercises mode 1006: reports in decimal after `CSI <`, ending with `M`
// for a press or motion and `m` for a release, which keeps its button.
// Simulates vim and tmux, which ask for SGR reports.
#[test]
fn sgr_reports_name_the_released_button() {
    let mut term = Terminal::new(20, 5);
    term.advance(b"\x1b[?1003h\x1b[?1006h");
    let mut ctrl = press(MouseButton::Right, 3, 9);
    ctrl.mods = Mods::CTRL;
    let events = [
        press(MouseButton::Left, 0, 4),
        release(MouseButton::Left, 0, 4),
        motion(None, 1, 4),
        ctrl,
        release(MouseButton::WheelUp, 0, 0),
    ];
    assert_eq!(
        encode(&mut term, &events),
        b"\x1b[<0;5;1M\x1b[<0;5;1m\x1b[<35;5;2M\x1b[<18;10;4M"
    );
    // Resetting 1006 brings back the default encoding.
    term.advance(b"\x1b[?1006l");
    assert_eq!(
        encode(&mut term, &[press(MouseButton::Left, 0, 0)]),
        b"\x1b[M !!"
    );
}

// Exercises coordinates: a cell past the screen is reported as its last
// row or column, and the default encoding drops a report past column or
// row 223, which does not fit in a byte, while SGR reports it.
// Simulates a drag that leaves the window, and a wide window on a large
// monitor.
#[test]
fn coordinates_are_clamped_and_limited() {
    let mut term = Terminal::new(300, 5);
    term.advance(b"\x1b[?1000h");
    // Row 10 of a screen of 5 rows is reported as row 5.
    assert_eq!(
        encode(&mut term, &[press(MouseButton::Left, 9, 0)]),
        b"\x1b[M !%"
    );
    // Column 223 is the last one that fits; past it nothing is sent.
    assert_eq!(
        encode(&mut term, &[press(MouseButton::Left, 0, 222)]),
        b"\x1b[M \xff!"
    );
    assert_eq!(encode(&mut term, &[press(MouseButton::Left, 0, 223)]), b"");
    // SGR reports any column, and the last one for a column past it.
    term.advance(b"\x1b[?1006h");
    assert_eq!(
        encode(&mut term, &[press(MouseButton::Left, 0, 65535)]),
        b"\x1b[<0;300;1M"
    );
}

// Exercises the switches between the tracking modes: setting one replaces
// the others, resetting any of them turns tracking off, DECRQM reports the
// one in use, and RIS turns tracking off.
// Simulates a program that moves from click to drag tracking, and another
// that resets every mode on exit.
#[test]
fn tracking_modes_replace_each_other() {
    let mut term = Terminal::new(20, 5);
    let report = |term: &mut Terminal| {
        term.advance(b"\x1b[?1000$p\x1b[?1002$p\x1b[?1003$p\x1b[?1006$p");
        let mut out = Vec::new();
        term.take_replies(&mut out);
        String::from_utf8(out).unwrap()
    };
    assert_eq!(
        report(&mut term),
        "\x1b[?1000;2$y\x1b[?1002;2$y\x1b[?1003;2$y\x1b[?1006;2$y"
    );
    // Set 1000, then 1002 and 1006: 1002 replaces 1000.
    term.advance(b"\x1b[?1000h\x1b[?1002;1006h");
    assert_eq!(
        report(&mut term),
        "\x1b[?1000;2$y\x1b[?1002;1$y\x1b[?1003;2$y\x1b[?1006;1$y"
    );
    // Resetting 1000, which 1002 replaced, still turns tracking off.
    term.advance(b"\x1b[?1000l");
    assert!(!term.mouse_tracking());
    term.advance(b"\x1b[?1002h");
    // RIS turns tracking and SGR reports off.
    term.advance(b"\x1bc");
    assert!(!term.mouse_tracking());
    assert_eq!(
        report(&mut term),
        "\x1b[?1000;2$y\x1b[?1002;2$y\x1b[?1003;2$y\x1b[?1006;2$y"
    );
}
