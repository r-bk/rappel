mod common;

use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

use common::{
    APP_ID, PADDING, PADDING_BOTTOM, configure, focused, lavapipe, logged, logs, reference_client,
    session, start, start_with, theme,
};
use rappel_harness::{Client, Frame, Session, Window};
use rappel_text::RasterKind;
use rappel_ui::{FontSpec, Fonts};

const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const TOP: i32 = 41;
const BAR: [u8; 3] = [0x2e, 0x2e, 0x32];
const BAR_BACKDROP: [u8; 3] = [0x28, 0x28, 0x2c];
const UBUNTU_BUTTONS: &str = ":minimize,maximize,close";
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;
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

fn minimized(session: &Session, window: &Window) -> bool {
    session
        .eval(&format!(
            "global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() == {}).minimized",
            window.id
        ))
        .unwrap()
}

fn shown(session: &mut Session, rappel: &mut Client) -> Window {
    session
        .wait_for("the header bar in the window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let top = ((window.x + 20) as u32, (window.y + 3) as u32);
            let pixel = rgb(session.frame()?.pixel(top.0, top.1));
            Ok((pixel == BAR).then_some(window))
        })
        .unwrap()
}

fn empty_bar(window: &Window) -> (f64, f64) {
    (f64::from(window.x + 400), f64::from(window.y + 20))
}

fn button(window: &Window, from_end: i32) -> (f64, f64) {
    let right = window.x + window.width - 7 - 17;
    (f64::from(right - from_end * 37), f64::from(window.y + 20))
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
// sample: a window of 80 by 24 cells, with the header bar above them,
// opens rather than a band over the work area, starts the shell on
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
    // The window holds 80 by 24 cells inside their padding and the header
    // bar, and is not maximized.
    let (width, height) = cell();
    assert_eq!(
        (window.width, window.height),
        (
            80 * width + 2 * PADDING,
            TOP + PADDING + 24 * height + PADDING_BOTTOM
        )
    );
    assert!(!maximized(&session, &window));
    // The full block in the top left corner of the sample shows in the
    // top left corner of the terminal, below the header bar.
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
// header bar as a window without the focus, and keeps the sample, since
// the setting applies to the band alone.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_the_window_when_it_loses_the_focus() {
    logs();
    let mut session = session(1);
    configure(&session, "hide-on-focus-loss #true\n");
    // Start rappel in window mode, and wait for the header bar and the
    // full block in the top left corner of the sample.
    let mut rappel = start(&mut session, &["--window"]);
    let window = shown(&mut session, &mut rappel);
    let bar = ((window.x + 20) as u32, (window.y + 3) as u32);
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
    for (x, y) in [bar, block] {
        let (x, y) = (x as i32, y as i32);
        let covered = (other.x..other.x + other.width).contains(&x)
            && (other.y..other.y + other.height).contains(&y);
        assert!(!covered, "the reference client covers ({x}, {y})");
    }
    // Wait longer than a hide takes. The window shows the header bar in
    // the color of a window without the focus, and the block, and rappel
    // logged no hide.
    thread::sleep(LEAVE_TIME);
    let frame = session.frame().unwrap();
    assert_eq!(rgb(frame.pixel(bar.0, bar.1)), BAR_BACKDROP);
    assert_eq!(rgb(frame.pixel(block.0, block.1)), foreground());
    assert!(!logged(session.dir(), "the band lost the focus"));
    assert!(!rappel.has_exited(), "rappel exited");
    assert!(!client.is_finished(), "the reference client stopped");
}

// Exercises the header bar of window mode on GNOME Shell.
// Simulates Ubuntu's window buttons and a shell that sets its title with
// OSC 2 and prints a full block: the tab shows the title, the window
// buttons show at the end of the bar, minimize, maximize and close, the
// title of the window follows, and the terminal starts below the bar.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_title_in_its_tab_and_the_window_buttons() {
    logs();
    let mut session = session(1);
    session
        .set_setting(
            "org.gnome.desktop.wm.preferences",
            "button-layout",
            UBUNTU_BUTTONS,
        )
        .unwrap();
    // Start rappel in window mode on the script that sets the title.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/titled.sh");
    let vars = [("VK_DRIVER_FILES", lavapipe()), ("SHELL", script.into())];
    let mut rappel = start_with(&mut session, &["--window"], vars);
    // The window takes the title that the shell set, and the block shows
    // below the header bar.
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
    // The bar has its own background, the tab its title in white 20 px
    // from its left edge, and each window button its icon in white in the
    // middle of a disc of 24 px.
    let frame = session.frame().unwrap();
    let (x, y) = (window.x, window.y);
    assert_eq!(rgb(frame.pixel((x + 20) as u32, (y + 3) as u32)), BAR);
    assert!(bright(&frame, [x + 20, y + 12, x + 140, y + 34]));
    assert!(!bright(&frame, [x + 3, y + 3, x + 18, y + 34]));
    for from_end in 0..3 {
        let (cx, cy) = button(&window, from_end);
        let (cx, cy) = (cx as i32, cy as i32);
        assert!(
            bright(&frame, [cx - 5, cy - 5, cx + 5, cy + 5]),
            "button {from_end}"
        );
        assert!(
            !bright(&frame, [cx - 12, cy - 14, cx + 12, cy - 9]),
            "button {from_end}"
        );
    }
}

// Exercises moving the window by its header bar on GNOME Shell.
// Simulates a drag on the bar right of the tabs 100 px to the right and
// 80 px down, in steps of 10 px to the side and 8 px down, which passes
// GTK's threshold of 8 px with the first step.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn moves_the_window_by_its_header_bar() {
    logs();
    let mut session = session(1);
    let mut rappel = start(&mut session, &["--window"]);
    let before = shown(&mut session, &mut rappel);
    // Drag the bar from a point right of the tabs and their buttons.
    let (x, y) = empty_bar(&before);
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

// Exercises the clicks on the header bar of window mode on GNOME Shell.
// Simulates a double click on the bar right of the tabs, which maximizes
// the window, a second one, which brings it back, a right click on the
// tab, which opens the tab's menu until Escape closes it, and a right
// click right of the tabs, which opens the window menu of GNOME Shell
// until Escape closes it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn maximizes_and_opens_the_menu_from_its_header_bar() {
    logs();
    let mut session = session(1);
    let mut rappel = start(&mut session, &["--window"]);
    let before = shown(&mut session, &mut rappel);
    // A double click maximizes the window over the work area.
    double_click(&session, empty_bar(&before));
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
    // A double click on the bar of the maximized window brings it back to
    // its size. It comes once the 400 ms of the first one are over, as GTK
    // counts the presses of a run, and the bar may be where it was.
    thread::sleep(Duration::from_millis(500));
    let maximized_window = shown(&mut session, &mut rappel);
    double_click(&session, empty_bar(&maximized_window));
    session
        .wait_for("the window to come back", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| {
                !maximized(session, window)
                    && (window.width, window.height) == (before.width, before.height)
            }))
        })
        .unwrap();
    // A right click on the tab opens the menu of the tab and no window
    // menu, and Escape closes the menu of the tab.
    let window = shown(&mut session, &mut rappel);
    let menu = "Main.wm._windowMenuManager._manager.activeMenu != null";
    session
        .move_pointer(f64::from(window.x + 32), f64::from(window.y + 20))
        .unwrap();
    session.hold_button(BTN_RIGHT).unwrap();
    session.release_button(BTN_RIGHT).unwrap();
    thread::sleep(Duration::from_millis(300));
    assert!(!session.eval::<bool>(menu).unwrap());
    session.press_key(KEY_ESC).unwrap();
    // A right click right of the tabs opens the window menu where the
    // pointer is, and Escape closes it.
    let (x, y) = empty_bar(&window);
    session.move_pointer(x, y).unwrap();
    session.hold_button(BTN_RIGHT).unwrap();
    session.release_button(BTN_RIGHT).unwrap();
    session
        .wait_for("the window menu", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(session.eval::<bool>(menu)?.then_some(()))
        })
        .unwrap();
    let at: [f64; 2] = session
        .eval("Main.wm._windowMenuManager._sourceActor.get_position()")
        .unwrap();
    assert_eq!(at, [x, y]);
    session.press_key(KEY_ESC).unwrap();
    session
        .wait_for("the window menu to close", |session| {
            Ok((!session.eval::<bool>(menu)?).then_some(()))
        })
        .unwrap();
}

// Exercises the close button of the header bar on GNOME Shell.
// Simulates GNOME's own window buttons and a click on the close button,
// alone at the end of the bar, which ends rappel and its shell.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn closes_from_the_close_button() {
    logs();
    let mut session = session(1);
    let mut rappel = start(&mut session, &["--window"]);
    let window = shown(&mut session, &mut rappel);
    // The button is 34 px wide, 7 px from the right edge.
    let (x, y) = button(&window, 0);
    session.click(x, y).unwrap();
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
    // window shows its header bar.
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
// 25 px around it shows the desktop past the shadow, a drag from the 12 px
// of the margin nearest the bottom right corner resizes the window by the
// drag but not below the smallest window, and a maximized window has no
// margin, so that its header bar reaches the corner of the work area.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn resizes_from_a_transparent_margin() {
    logs();
    let mut session = session(1);
    let desktop = session.frame().unwrap();
    let mut rappel = start(&mut session, &["--window"]);
    let before = shown(&mut session, &mut rappel);
    // The margin left of the window and below it shows the desktop, which
    // the shadow no longer darkens 24 px out.
    let frame = session.frame().unwrap();
    for (x, y) in [
        (before.x - 24, before.y + 100),
        (before.x + 100, before.y + before.height + 24),
    ] {
        let (x, y) = (x as u32, y as u32);
        let near = rgb(frame.pixel(x, y))
            .iter()
            .zip(rgb(desktop.pixel(x, y)))
            .all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(near, "({x}, {y})");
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
    // header bar, at the left edge.
    let after = shown(&mut session, &mut rappel);
    assert_eq!((after.x, after.y), (before.x, before.y));
    // A drag far up and to the left stops at the smallest window: the
    // header bar with room for its close button and for the new-tab and
    // tab-list buttons, and one row inside its padding.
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
    let smallest = (
        (47 + 68).max(2 * cell().0 + 2 * PADDING),
        TOP + PADDING + cell().1 + PADDING_BOTTOM,
    );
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
    // Maximized by a double click in the 6 px left of the close button,
    // the window has no margin: the header bar starts at the corner of the
    // work area.
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    let gap = after.x + after.width - 47 + 2;
    double_click(&session, (f64::from(gap), f64::from(after.y + 18)));
    session
        .wait_for("the header bar at the corner of the work area", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let corner = rgb(session.frame()?.pixel(area[0] as u32, area[1] as u32));
            Ok((maximized(session, &window) && corner == BAR).then_some(()))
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

// Exercises the window buttons and a titlebar setting on GNOME Shell.
// Simulates Ubuntu's window buttons: a click on maximize maximizes the
// window, a click on the same button, now restore, brings it back, and a
// click on minimize minimizes it; then a middle click right of the tabs
// under action-middle-click-titlebar set to minimize.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn minimizes_and_maximizes_from_the_window_buttons() {
    logs();
    let mut session = session(1);
    session
        .set_setting(
            "org.gnome.desktop.wm.preferences",
            "button-layout",
            UBUNTU_BUTTONS,
        )
        .unwrap();
    let mut rappel = start(&mut session, &["--window"]);
    let before = shown(&mut session, &mut rappel);
    // Maximize, the second button from the end, maximizes the window over
    // the work area.
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    let (x, y) = button(&before, 1);
    session.click(x, y).unwrap();
    let wide = session
        .wait_for("the window to maximize", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| {
                maximized(session, window)
                    && [window.x, window.y, window.width, window.height] == area
            }))
        })
        .unwrap();
    // The same button of the maximized window brings it back, once rappel
    // has drawn the buttons where the maximized window has them.
    thread::sleep(Duration::from_millis(500));
    let (x, y) = button(&wide, 1);
    session.click(x, y).unwrap();
    let back = session
        .wait_for("the window to come back", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| {
                !maximized(session, window)
                    && (window.width, window.height) == (before.width, before.height)
            }))
        })
        .unwrap();
    // Minimize, the third button from the end, minimizes the window.
    thread::sleep(Duration::from_millis(500));
    let (x, y) = button(&back, 2);
    session.click(x, y).unwrap();
    session
        .wait_for("the window to minimize", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(minimized(session, &back).then_some(()))
        })
        .unwrap();
    // Shown again, with the middle click set to minimize, a middle click
    // right of the tabs minimizes it.
    session
        .eval::<bool>(&format!(
            "(Main.activateWindow(global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() == {})), true)",
            back.id
        ))
        .unwrap();
    let again = shown(&mut session, &mut rappel);
    session
        .set_setting(
            "org.gnome.desktop.wm.preferences",
            "action-middle-click-titlebar",
            "minimize",
        )
        .unwrap();
    thread::sleep(Duration::from_millis(500));
    let (x, y) = empty_bar(&again);
    session.move_pointer(x, y).unwrap();
    session.hold_button(BTN_MIDDLE).unwrap();
    session.release_button(BTN_MIDDLE).unwrap();
    session
        .wait_for("the window to minimize on a middle click", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(minimized(session, &again).then_some(()))
        })
        .unwrap();
}

fn erf(x: f64) -> f64 {
    let a = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * a);
    let poly = ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736)
        * t
        + 0.254_829_592)
        * t;
    x.signum() * (1.0 - poly * (-a * a).exp())
}

// The share of the desktop that libadwaita's shadows of a window with the
// focus cover a pixel out from the straight edge of the window.
fn shadow(out: f64) -> f64 {
    let cast = |blur: f64, spread: f64, alpha: f64| {
        let sigma = blur / 2.0;
        alpha * (0.5 - 0.5 * erf((out - spread) / (sigma * 2f64.sqrt())))
    };
    let line = if out < 1.0 { 0.05 } else { 0.0 };
    1.0 - (1.0 - cast(14.0, 5.0, 0.15)) * (1.0 - cast(5.0, 2.0, 0.1)) * (1.0 - line)
}

fn close_to(pixel: [u8; 3], wanted: [f64; 3], tolerance: f64) -> bool {
    pixel
        .iter()
        .zip(wanted)
        .all(|(&got, want)| (f64::from(got) - want).abs() <= tolerance)
}

// Exercises the frame of a libadwaita window on GNOME Shell.
// Simulates rappel opening its window over the desktop: the corners are
// rounded, the shadow darkens the desktop around the window, also beyond
// the arc of a corner, a line of white at 7% runs inside its edge, the
// pointer goes through the shadow farther than 12 px out, and the
// maximized window has none of them.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_the_frame_of_a_libadwaita_window() {
    logs();
    let mut session = session(1);
    let desktop = session.frame().unwrap();
    let mut rappel = start(&mut session, &["--window"]);
    let window = shown(&mut session, &mut rappel);
    let frame = session.frame().unwrap();
    let (x, y) = (window.x, window.y);
    let at = |x: i32, y: i32| rgb(frame.pixel(x as u32, y as u32));
    let under = |x: i32, y: i32| rgb(desktop.pixel(x as u32, y as u32)).map(f64::from);
    // The corner of the window lies outside its rounded corner, 4 px out
    // from its arc, where the shadow covers the desktop.
    let out = 15.0 - 13.5_f64.hypot(13.5);
    let wanted = under(x + 1, y + 1).map(|c| c * (1.0 - shadow(-out)));
    let got = at(x + 1, y + 1);
    assert!(close_to(got, wanted, 3.0), "corner: {got:?} {wanted:?}");
    // Inside the top and the left edge runs a line of white at 7% over the
    // bar and over the terminal.
    let over = |color: [u8; 3]| color.map(|c| f64::from(c) + (255.0 - f64::from(c)) * 0.07);
    assert!(
        close_to(at(x + 100, y), over(BAR), 1.5),
        "{:?}",
        at(x + 100, y)
    );
    let background = theme().palette.background;
    let terminal = [background.r, background.g, background.b];
    assert!(
        close_to(at(x, y + 200), over(terminal), 1.5),
        "{:?}",
        at(x, y + 200)
    );
    // Out from the left edge the shadows darken the desktop, by less the
    // farther out.
    for out in [0, 4, 10, 20] {
        let wanted = under(x - 1 - out, y + 200).map(|c| c * (1.0 - shadow(f64::from(out) + 0.5)));
        let got = at(x - 1 - out, y + 200);
        assert!(
            close_to(got, wanted, 2.0),
            "{out} px out: {got:?} {wanted:?}"
        );
    }
    // The 12 px of the margin nearest the window take the pointer, and
    // farther out GNOME Shell picks what lies below, as the input region of
    // the window ends there. The pick mode 1 is Clutter's reactive mode.
    let picked = |x: i32, y: i32| -> String {
        session
            .eval(&format!(
                "let a = global.stage.get_actor_at_pos(1, {x}, {y});
                while (a && !a.meta_window) a = a.get_parent();
                a ? a.meta_window.get_wm_class() ?? '' : ''"
            ))
            .unwrap()
    };
    assert_eq!(picked(x - 6, y + 200), APP_ID);
    assert_ne!(picked(x - 20, y + 200), APP_ID);
    // Maximized by a double click right of the tabs, the window has square
    // corners and no outline.
    double_click(&session, empty_bar(&window));
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    session
        .wait_for("the square corner of the maximized window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let frame = session.frame()?;
            let corner = rgb(frame.pixel(area[0] as u32, area[1] as u32));
            let edge = rgb(frame.pixel(area[0] as u32, (area[1] + 200) as u32));
            Ok((maximized(session, &window) && corner == BAR && edge == terminal).then_some(()))
        })
        .unwrap();
}
