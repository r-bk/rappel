mod common;

use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

use common::{
    APP_ID, configure, focused, lavapipe, logged, logs, reference_client, session, start,
    start_with, theme,
};
use rappel_harness::{Client, Frame, Session, Window};
use rappel_text::RasterKind;
use rappel_ui::{FontSpec, Fonts};

const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const STRIP_HEIGHT: i32 = 37;
const TAB_BAR_HEIGHT: i32 = 41;
const TOP: i32 = STRIP_HEIGHT + TAB_BAR_HEIGHT;
const STRIP: [u8; 3] = [0x2e, 0x2e, 0x32];
const STRIP_BACKDROP: [u8; 3] = [0x22, 0x22, 0x26];
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const KEY_ESC: u32 = 1;
const KEY_E: u32 = 18;
const KEY_T: u32 = 20;
const KEY_I: u32 = 23;
const KEY_ENTER: u32 = 28;
const KEY_X: u32 = 45;
const KEY_LEFTALT: u32 = 56;
const KEY_F4: u32 = 62;
const KEY_LEFT: u32 = 105;
const KEY_LEFTMETA: u32 = 125;
const IDLE: Duration = Duration::from_secs(6);
const LEAVE_TIME: Duration = Duration::from_secs(1);

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn foreground() -> [u8; 3] {
    let color = theme().palette.foreground;
    [color.r, color.g, color.b]
}

fn cell() -> (i32, i32) {
    let mut fonts = Fonts::new(&FontSpec::new(FAMILY, POINTS), RasterKind::default()).unwrap();
    let cell = fonts.cell(1.0).unwrap();
    (cell.width as i32, cell.height as i32)
}

fn maximized(session: &Session, window: &Window) -> bool {
    session
        .eval(&format!(
            "global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() == {}).is_maximized()",
            window.id
        ))
        .unwrap()
}

fn shown(session: &mut Session, rappel: &mut Client) -> Window {
    session
        .wait_for("the strip in the window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let corner = ((window.x + 3) as u32, (window.y + 3) as u32);
            let pixel = rgb(session.frame()?.pixel(corner.0, corner.1));
            Ok((pixel == STRIP).then_some(window))
        })
        .unwrap()
}

fn double_click(session: &Session, (x, y): (f64, f64)) {
    session.move_pointer(x, y).unwrap();
    for _ in 0..2 {
        session.hold_button(BTN_LEFT).unwrap();
        session.release_button(BTN_LEFT).unwrap();
    }
}

fn bright(frame: &Frame, [left, top, right, bottom]: [i32; 4]) -> bool {
    (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .any(|(x, y)| {
            rgb(frame.pixel(x as u32, y as u32))
                .iter()
                .all(|&c| c > 0xc0)
        })
}

// Exercises window mode of the rappel binary on GNOME Shell.
// Simulates rappel started with --window on a shell that prints the
// sample: a window of 80 by 24 cells, with the strip and the tab bar above
// them, opens rather than a band over the work area, starts the shell on
// a grid of that size, shows the sample from the top left corner below
// the tab bar, and binds no hotkey.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_a_window_of_80_by_24_cells() {
    logs();
    let mut session = session(1);
    // Start rappel in window mode; it takes the focus.
    let mut rappel = start(&mut session, &["--window"]);
    let window = focused(&session, APP_ID).unwrap().unwrap();
    // The window holds 80 by 24 cells, the strip and the tab bar, and is
    // not maximized.
    let (width, height) = cell();
    assert_eq!(
        (window.width, window.height),
        (80 * width, 24 * height + TOP)
    );
    assert!(!maximized(&session, &window));
    // The full block in the top left corner of the sample shows in the
    // top left corner of the terminal, below the strip and the tab bar.
    let block = ((window.x + 3) as u32, (window.y + TOP + 3) as u32);
    session
        .wait_for("the sample in the window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let pixel = rgb(session.frame()?.pixel(block.0, block.1));
            Ok((pixel == foreground()).then_some(()))
        })
        .unwrap();
    // The shell got a grid of 80 by 24 cells.
    assert!(logged(session.dir(), "cols=80 rows=24"));
    // rappel bound no hotkey.
    assert!(!logged(session.dir(), "the hotkey is bound"));
}

// Exercises hide-on-focus-loss in window mode on GNOME Shell.
// Simulates a user who runs rappel --window with the setting on, then
// opens another window, which takes the focus: rappel's window draws its
// strip as a window without the focus, and keeps the sample, since the
// setting applies to the band alone.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_the_window_when_it_loses_the_focus() {
    logs();
    let mut session = session(1);
    configure(&session, "hide-on-focus-loss #true\n");
    // Start rappel in window mode, and wait for the strip and the full
    // block in the top left corner of the sample.
    let mut rappel = start(&mut session, &["--window"]);
    let window = shown(&mut session, &mut rappel);
    let strip = ((window.x + 3) as u32, (window.y + 3) as u32);
    let block = ((window.x + 3) as u32, (window.y + TOP + 3) as u32);
    session
        .wait_for("the sample in the window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let pixel = rgb(session.frame()?.pixel(block.0, block.1));
            Ok((pixel == foreground()).then_some(()))
        })
        .unwrap();
    // Start the reference client, which takes the focus, and check that it
    // leaves both points uncovered.
    let (client, other) = reference_client(&mut session);
    for (x, y) in [strip, block] {
        let (x, y) = (x as i32, y as i32);
        let covered = (other.x..other.x + other.width).contains(&x)
            && (other.y..other.y + other.height).contains(&y);
        assert!(!covered, "the reference client covers ({x}, {y})");
    }
    // Wait longer than a hide takes. The window shows the strip in the
    // color of a window without the focus, and the block, and rappel
    // logged no hide.
    thread::sleep(LEAVE_TIME);
    let frame = session.frame().unwrap();
    assert_eq!(rgb(frame.pixel(strip.0, strip.1)), STRIP_BACKDROP);
    assert_eq!(rgb(frame.pixel(block.0, block.1)), foreground());
    assert!(!logged(session.dir(), "the band lost the focus"));
    assert!(!rappel.has_exited(), "rappel exited");
    assert!(!client.is_finished(), "the reference client stopped");
}

// Exercises the strip of window mode on GNOME Shell.
// Simulates a shell that sets its title with OSC 2 and prints a full
// block: the strip shows the title and the cross of the close button in
// white on its own background, the title of the window follows, and the
// terminal starts below the strip and the tab bar.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_title_in_a_strip_above_the_terminal() {
    logs();
    let mut session = session(1);
    // Start rappel in window mode on the script that sets the title.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/titled.sh");
    let vars = [("VK_DRIVER_FILES", lavapipe()), ("SHELL", script.into())];
    let mut rappel = start_with(&mut session, &["--window"], vars);
    // The window takes the title that the shell set, and the block shows
    // below the strip and the tab bar.
    let window = session
        .wait_for("the title and the block", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let block = (window.x + 3, window.y + TOP + 3);
            let pixel = rgb(session.frame()?.pixel(block.0 as u32, block.1 as u32));
            Ok((window.title == "Notes in vim" && pixel == foreground()).then_some(window))
        })
        .unwrap();
    // The strip has its own background, with the title in white in its
    // middle and the cross of the close button at its right end.
    let frame = session.frame().unwrap();
    let (x, y, width) = (window.x, window.y, window.width);
    assert_eq!(rgb(frame.pixel((x + 3) as u32, (y + 3) as u32)), STRIP);
    let middle = x + width / 2;
    assert!(bright(&frame, [middle - 60, y + 8, middle + 60, y + 29]));
    let button = x + width - 34;
    assert!(bright(&frame, [button + 8, y + 11, button + 22, y + 25]));
    assert!(!bright(&frame, [x + 3, y + 3, x + 40, y + 34]));
}

// Exercises moving the window by its strip on GNOME Shell.
// Simulates a drag on the strip 100 px to the right and 80 px down, in
// steps of 10 px to the side and 8 px down, which passes GTK's threshold
// of 8 px with the first step.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn moves_the_window_by_its_strip() {
    logs();
    let mut session = session(1);
    let mut rappel = start(&mut session, &["--window"]);
    let before = shown(&mut session, &mut rappel);
    // Drag the strip from a point left of the title.
    let (x, y) = (f64::from(before.x + 60), f64::from(before.y + 18));
    session.move_pointer(x, y).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    for step in 1..=10 {
        let step = f64::from(step);
        session
            .move_pointer(x + step * 10.0, y + step * 8.0)
            .unwrap();
    }
    session.release_button(BTN_LEFT).unwrap();
    // GNOME Shell moves the window from where the press was, so the window
    // follows the whole drag.
    let moved = (before.x + 100, before.y + 80);
    let after = session
        .wait_for("the window to move", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| (window.x, window.y) == moved))
        })
        .unwrap();
    assert_eq!((after.width, after.height), (before.width, before.height));
}

// Exercises the clicks on the strip of window mode on GNOME Shell.
// Simulates a double click on the strip, which maximizes the window, a
// second one, which brings it back, and a right click, which opens the
// window menu of GNOME Shell until Escape closes it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn maximizes_and_opens_the_menu_from_its_strip() {
    logs();
    let mut session = session(1);
    let mut rappel = start(&mut session, &["--window"]);
    let before = shown(&mut session, &mut rappel);
    let on_strip = (f64::from(before.x + 60), f64::from(before.y + 18));
    // A double click maximizes the window over the work area.
    double_click(&session, on_strip);
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    session
        .wait_for("the window to maximize", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| {
                maximized(session, window)
                    && [window.x, window.y, window.width, window.height] == area
            }))
        })
        .unwrap();
    // A double click on the strip of the maximized window brings it back
    // to its size. It comes once the 400 ms of the first one are over, as
    // GTK counts the presses of a run, and the strip may be where it was.
    thread::sleep(Duration::from_millis(500));
    let maximized_window = shown(&mut session, &mut rappel);
    let on_strip = (
        f64::from(maximized_window.x + 60),
        f64::from(maximized_window.y + 18),
    );
    double_click(&session, on_strip);
    session
        .wait_for("the window to come back", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| {
                !maximized(session, window)
                    && (window.width, window.height) == (before.width, before.height)
            }))
        })
        .unwrap();
    // A right click on the strip opens the window menu where the pointer
    // is, and Escape closes it.
    let window = shown(&mut session, &mut rappel);
    session
        .move_pointer(f64::from(window.x + 60), f64::from(window.y + 18))
        .unwrap();
    session.hold_button(BTN_RIGHT).unwrap();
    session.release_button(BTN_RIGHT).unwrap();
    let menu = "Main.wm._windowMenuManager._manager.activeMenu !== null";
    session
        .wait_for("the window menu", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(session.eval::<bool>(menu)?.then_some(()))
        })
        .unwrap();
    let at: [f64; 2] = session
        .eval("Main.wm._windowMenuManager._sourceActor.get_position()")
        .unwrap();
    assert_eq!(at, [f64::from(window.x + 60), f64::from(window.y + 18)]);
    session.press_key(KEY_ESC).unwrap();
    session
        .wait_for("the window menu to close", |session| {
            Ok((!session.eval::<bool>(menu)?).then_some(()))
        })
        .unwrap();
}

// Exercises the close button of the strip on GNOME Shell.
// Simulates a click on the cross at the right end of the strip, which
// ends rappel and its shell.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn closes_from_the_close_button() {
    logs();
    let mut session = session(1);
    let mut rappel = start(&mut session, &["--window"]);
    let window = shown(&mut session, &mut rappel);
    // The button is 30 px wide, 3 px from the top and 4 px from the right.
    let button = (
        f64::from(window.x + window.width - 4 - 15),
        f64::from(window.y + 3 + 15),
    );
    session.click(button.0, button.1).unwrap();
    session
        .wait_for("rappel to exit", |session| {
            let gone = !session
                .windows()?
                .iter()
                .any(|window| window.app_id == APP_ID);
            Ok((rappel.has_exited() && gone).then_some(()))
        })
        .unwrap();
}

// Exercises a close request on the window of window mode on GNOME Shell.
// Simulates a user who presses Alt+F4 on the window, which ends rappel
// and its shell, as in other terminals.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn quits_on_a_close_request() {
    logs();
    let mut session = session(1);
    let mut rappel = start(&mut session, &["--window"]);
    shown(&mut session, &mut rappel);
    // Alt+F4 asks the window to close.
    session.hold_key(KEY_LEFTALT).unwrap();
    session.press_key(KEY_F4).unwrap();
    session.release_key(KEY_LEFTALT).unwrap();
    // rappel ends without an error, and its window goes.
    let status = session
        .wait_for("rappel to exit", |_| Ok(rappel.exit_status()))
        .unwrap();
    assert!(status.success(), "rappel ended with {status}");
    session
        .wait_for("the window to go", |session| {
            let gone = !session
                .windows()?
                .iter()
                .any(|window| window.app_id == APP_ID);
            Ok(gone.then_some(()))
        })
        .unwrap();
}

// Exercises the exit of window mode on GNOME Shell, with every Vulkan
// driver of the machine.
// Simulates a user who types exit into the shell of a window that has
// stayed idle longer than nouveau keeps an idle NVIDIA GPU powered. On a
// machine with such a GPU, Vulkan opened it at start-up, and closing it
// powers it up again, which takes about 2 s: the window leaves the screen
// before that, and rappel ends after it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn leaves_the_screen_at_once_when_the_shell_exits() {
    logs();
    let mut session = session(1);
    // Start rappel on /bin/sh with every Vulkan driver, and wait until the
    // window shows its strip.
    let mut rappel = start_with(&mut session, &["--window"], [("SHELL", "/bin/sh".into())]);
    shown(&mut session, &mut rappel);
    // Leave the window idle past the 5 s after which nouveau powers an
    // idle GPU down.
    thread::sleep(IDLE);
    // Type exit, then press Enter.
    for key in [KEY_E, KEY_X, KEY_I, KEY_T] {
        session.press_key(key).unwrap();
    }
    let pressed = Instant::now();
    session.press_key(KEY_ENTER).unwrap();
    // The window leaves the list of windows within a second.
    session
        .wait_for("the window to leave", |session| {
            let windows = session.windows()?;
            Ok((!windows.iter().any(|window| window.app_id == APP_ID)).then_some(()))
        })
        .unwrap();
    let elapsed = pressed.elapsed();
    assert!(elapsed < LEAVE_TIME, "the window left after {elapsed:?}");
    // rappel then ends on its own, and without an error.
    let status = session
        .wait_for("rappel to end", |_| Ok(rappel.exit_status()))
        .unwrap();
    assert!(status.success(), "rappel ended with {status}");
}

// Exercises the margin of window mode on GNOME Shell.
// Simulates rappel opening its window over the desktop: the margin of
// 12 px around it shows the desktop, a drag from the margin at the
// bottom right corner resizes the window by the drag but not below the
// smallest window, and a maximized window has no margin, so that its
// strip reaches the corner of the work area.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn resizes_from_a_transparent_margin() {
    logs();
    let mut session = session(1);
    let desktop = session.frame().unwrap();
    let mut rappel = start(&mut session, &["--window"]);
    let before = shown(&mut session, &mut rappel);
    // The margin left of the window and below it shows the desktop.
    let frame = session.frame().unwrap();
    for (x, y) in [
        (before.x - 6, before.y + 100),
        (before.x + 100, before.y + before.height + 6),
    ] {
        let (x, y) = (x as u32, y as u32);
        assert_eq!(frame.pixel(x, y), desktop.pixel(x, y));
    }
    // A drag from the margin at the bottom right corner resizes the window
    // by the drag.
    let corner = (
        f64::from(before.x + before.width + 6),
        f64::from(before.y + before.height + 6),
    );
    session.move_pointer(corner.0, corner.1).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    for step in 1..=10 {
        let step = f64::from(step);
        session
            .move_pointer(corner.0 + step * 5.0, corner.1 + step * 4.0)
            .unwrap();
    }
    session.release_button(BTN_LEFT).unwrap();
    let grown = (before.width + 50, before.height + 40);
    session
        .wait_for("the window to grow", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| (window.width, window.height) == grown))
        })
        .unwrap();
    // The window keeps its place, so the terminal still starts below the
    // strip and the tab bar, at the left edge.
    let after = shown(&mut session, &mut rappel);
    assert_eq!((after.x, after.y), (before.x, before.y));
    // A drag far up and to the left stops at the smallest window: the
    // strip with room for its close button, the tab bar, and one row.
    let corner = (
        f64::from(after.x + after.width + 6),
        f64::from(after.y + after.height + 6),
    );
    session.move_pointer(corner.0, corner.1).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    for step in 1..=10 {
        let step = f64::from(step);
        session
            .move_pointer(corner.0 - step * 100.0, corner.1 - step * 100.0)
            .unwrap();
    }
    session.release_button(BTN_LEFT).unwrap();
    let smallest = (38, TOP + cell().1);
    session
        .wait_for("the smallest window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(
                focused(session, APP_ID)?
                    .filter(|window| (window.width, window.height) == smallest),
            )
        })
        .unwrap();
    let after = shown(&mut session, &mut rappel);
    // Maximized by a double click left of the close button, the window
    // has no margin: the strip starts at the corner of the work area.
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    double_click(&session, (f64::from(after.x + 2), f64::from(after.y + 18)));
    session
        .wait_for("the strip at the corner of the work area", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let corner = rgb(session.frame()?.pixel(area[0] as u32, area[1] as u32));
            Ok((maximized(session, &window) && corner == STRIP).then_some(()))
        })
        .unwrap();
}

// Exercises a tiled window of window mode on GNOME Shell.
// Simulates Super+Left, which tiles the window to the left half of the
// work area: the window keeps its margin, as GTK keeps its own, but a drag
// from the margin at its right no longer resizes it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_no_resize_while_tiled() {
    logs();
    let mut session = session(1);
    let desktop = session.frame().unwrap();
    let mut rappel = start(&mut session, &["--window"]);
    shown(&mut session, &mut rappel);
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    // Super+Left tiles the window to the left half of the work area.
    session.hold_key(KEY_LEFTMETA).unwrap();
    session.press_key(KEY_LEFT).unwrap();
    session.release_key(KEY_LEFTMETA).unwrap();
    let half = [area[0], area[1], area[2] / 2, area[3]];
    let tiled = session
        .wait_for("the window to tile", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?
                .filter(|window| [window.x, window.y, window.width, window.height] == half))
        })
        .unwrap();
    // The margin right of the window shows the desktop, and a drag from it
    // leaves the size as it is.
    let edge = (
        f64::from(tiled.x + tiled.width + 6),
        f64::from(tiled.y + tiled.height / 2),
    );
    let (x, y) = (edge.0 as u32, edge.1 as u32);
    assert_eq!(session.frame().unwrap().pixel(x, y), desktop.pixel(x, y));
    session.move_pointer(edge.0, edge.1).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    for step in 1..=10 {
        session
            .move_pointer(edge.0 + f64::from(step) * 10.0, edge.1)
            .unwrap();
    }
    session.release_button(BTN_LEFT).unwrap();
    thread::sleep(Duration::from_millis(500));
    let after = focused(&session, APP_ID).unwrap().unwrap();
    assert_eq!((after.width, after.height), (tiled.width, tiled.height));
}
