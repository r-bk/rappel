mod common;

use std::{fs, path::Path, thread, time::Duration};

use common::{
    APP_ID, BAND_LINE, close, default_band, focused, foreground, lavapipe, logs, rgb, session,
    start_with, theme, wait_for_hotkey,
};
use rappel_harness::{Frame, Session};
use rappel_ui::TabBarView;

const BTN_LEFT: u32 = 0x110;
const KEY_ESC: u32 = 1;
const KEY_E: u32 = 18;
const KEY_T: u32 = 20;
const KEY_ENTER: u32 = 28;
const KEY_LEFTCTRL: u32 = 29;
const KEY_S: u32 = 31;
const KEY_A: u32 = 30;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_SLASH: u32 = 53;
const BUTTON: i32 = 28;
const GAP: i32 = 6;
const TABS: usize = 14;

// The pixels of an area in the color of the label.
fn label(frame: &Frame, [x, y, width, height]: [i32; 4]) -> Vec<(i32, i32)> {
    let color = theme().copy_label.background;
    let color = [color.r, color.g, color.b];
    (y..y + height)
        .flat_map(|row| (x..x + width).map(move |col| (col, row)))
        .filter(|&(col, row)| close(rgb(frame.pixel(col as u32, row as u32)), color))
        .collect()
}

// Waits until the label shows in the tab bar of the band, or until it does
// not, and returns its pixels. It never shows over the terminal.
fn wait_label(session: &mut Session, what: &str, wanted: bool) -> Vec<(i32, i32)> {
    session
        .wait_for(what, |session| {
            let frame = session.frame()?;
            let [x, y, width, height] = default_band(session);
            let bar = height - BAND_LINE - TabBarView::height(1.0) as i32;
            let covering = label(&frame, [x, y, width, bar]);
            assert!(covering.is_empty(), "the label covers the terminal");
            let shown = label(&frame, [x, y + bar, width, height - bar]);
            Ok(((shown.len() > 1000) == wanted && (wanted || shown.is_empty())).then_some(shown))
        })
        .unwrap()
}

// The square of a button of the tab bar with its left edge at `left`.
fn button(session: &Session, frame: &Frame, left: i32) -> Vec<[u8; 3]> {
    let [_, y, _, height] = default_band(session);
    let top = y + height - BAND_LINE - GAP - BUTTON;
    (top..top + BUTTON)
        .flat_map(|row| (left..left + BUTTON).map(move |col| (col, row)))
        .map(|(col, row)| rgb(frame.pixel(col as u32, row as u32)))
        .collect()
}

fn started(session: &Session) -> usize {
    fs::read_to_string(session.dir().join("log/rappel"))
        .unwrap_or_default()
        .matches("the shell started")
        .count()
}

fn wait_typed(session: &mut Session, typed: &Path) -> String {
    session
        .wait_for("the program to read a line", |_| {
            Ok(fs::read_to_string(typed)
                .ok()
                .filter(|line| !line.is_empty()))
        })
        .unwrap()
}

fn ctrl_shift(session: &Session, key: u32) {
    for key in [KEY_LEFTCTRL, KEY_LEFTSHIFT] {
        session.hold_key(key).unwrap();
    }
    session.press_key(key).unwrap();
    for key in [KEY_LEFTSHIFT, KEY_LEFTCTRL] {
        session.release_key(key).unwrap();
    }
}

// Exercises the label of copy mode on GNOME Shell: it shows in the tab bar
// while copy mode lasts, never over the terminal, hides while the search
// field shows, takes its room from the tabs, and a click on it leaves copy
// mode.
// Simulates a program that reads a line, Ctrl+Shift+S, a letter that copy
// mode takes, / and Escape for the search field, Escape again to leave,
// then more tabs than the bar shows, copy mode with a letter that it takes
// and left with a click on the label, and a line typed after.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn labels_the_tab_bar_while_copy_mode_lasts() {
    logs();
    let mut session = session(1);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("TYPED_LOG", typed.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    wait_for_hotkey(&mut session, &mut rappel);
    // Before copy mode the band shows no label.
    wait_label(&mut session, "no label at first", false);
    // Ctrl+Shift+S shows it, and a letter goes to copy mode.
    ctrl_shift(&session, KEY_S);
    let alone = wait_label(&mut session, "the label", true);
    session.press_key(KEY_A).unwrap();
    // The label hides while the search field of copy mode shows, and shows
    // again once that closes, since copy mode still lasts.
    session.press_key(KEY_SLASH).unwrap();
    session.press_key(KEY_A).unwrap();
    wait_label(&mut session, "no label with the search field", false);
    session.press_key(KEY_ESC).unwrap();
    wait_label(&mut session, "the label after the search", true);
    // Escape leaves copy mode, and the label goes.
    session.press_key(KEY_ESC).unwrap();
    wait_label(&mut session, "no label after Escape", false);
    // More tabs than the bar shows push the new-tab button to its end, 6 px
    // before the tab-list button, which ends 6 px before the end of the
    // bar.
    for _ in 1..TABS {
        ctrl_shift(&session, KEY_T);
    }
    let [x, _, width, _] = default_band(&session);
    let list = x + width - BAND_LINE - GAP - BUTTON;
    let end = list - GAP - BUTTON;
    let new_tab = session
        .wait_for("the new-tab button at the end of the bar", |session| {
            let pixels = button(session, &session.frame()?, end);
            let plus = pixels.iter().any(|&pixel| close(pixel, foreground()));
            Ok((plus && started(session) == TABS).then_some(pixels))
        })
        .unwrap();
    // In copy mode the label takes that place, as large as before, and the
    // new-tab button shows 6 px before it, with the tabs before that.
    ctrl_shift(&session, KEY_S);
    let full = wait_label(&mut session, "the label in a full bar", true);
    assert_eq!(full.len(), alone.len());
    let left = full.iter().map(|&(x, _)| x).min().unwrap();
    session
        .wait_for("the new-tab button before the label", |session| {
            let pixels = button(session, &session.frame()?, left - GAP - BUTTON);
            Ok((pixels == new_tab).then_some(()))
        })
        .unwrap();
    // A click on the label leaves copy mode too, which gives the tabs their
    // room back.
    session.press_key(KEY_A).unwrap();
    let (x, y) = full[full.len() / 2];
    session.click(f64::from(x), f64::from(y)).unwrap();
    wait_label(&mut session, "no label after a click", false);
    session
        .wait_for("the new-tab button back at the end", |session| {
            Ok((button(session, &session.frame()?, end) == new_tab).then_some(()))
        })
        .unwrap();
    // Only what is typed after copy mode reaches the program.
    session.press_key(KEY_E).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    assert_eq!(wait_typed(&mut session, &typed), "e\n");
    // The click opened no tab.
    assert_eq!(started(&session), TABS);
    assert!(!rappel.has_exited(), "rappel exited");
}

// Exercises a press on the label in window mode, where the bar right of the
// tabs is the title bar: it leaves copy mode and does nothing else.
// Simulates a double click on the label, and a line typed after it, then a
// double click at the same place without the label.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_a_press_on_the_label_from_the_title_bar() {
    logs();
    let mut session = session(1);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("TYPED_LOG", typed.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &["--window"], vars);
    let maximized = |session: &Session| -> bool {
        session
            .eval("global.display.focus_window.is_maximized()")
            .unwrap()
    };
    let double_click = |session: &Session, (x, y): (i32, i32)| {
        session.move_pointer(f64::from(x), f64::from(y)).unwrap();
        for _ in 0..2 {
            session.hold_button(BTN_LEFT).unwrap();
            session.release_button(BTN_LEFT).unwrap();
        }
    };
    // The label shows in the bar of the window.
    ctrl_shift(&session, KEY_S);
    let shown = session
        .wait_for("the label in the window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let area = [window.x, window.y, window.width, window.height];
            let shown = label(&session.frame()?, area);
            Ok((shown.len() > 1000).then_some(shown))
        })
        .unwrap();
    // The first press of a double click on it leaves copy mode, so a line
    // typed after reaches the program, and the title bar gets only the
    // second press, so the window keeps its size.
    let at = shown[shown.len() / 2];
    double_click(&session, at);
    session.press_key(KEY_E).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    assert_eq!(wait_typed(&mut session, &typed), "e\n");
    assert!(!maximized(&session), "the press reached the title bar");
    // Without the label both presses reach the title bar there, which
    // maximizes the window. They come once the 400 ms of the first double
    // click are over.
    thread::sleep(Duration::from_millis(500));
    double_click(&session, at);
    session
        .wait_for("the window to maximize", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(maximized(session).then_some(()))
        })
        .unwrap();
}
