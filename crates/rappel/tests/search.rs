mod common;

use std::{fs, path::Path};

use common::{
    BAND_LINE, PADDING, PADDING_BOTTOM, close, default_band, lavapipe, logs, rgb, session,
    start_with, theme,
};
use rappel_harness::Session;
use rappel_ui::{Rgba, TabBarView};

const KEY_ESC: u32 = 1;
const KEY_BACKSPACE: u32 = 14;
const KEY_ENTER: u32 = 28;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_LEFTALT: u32 = 56;
const KEY_C: u32 = 46;
const KEY_D: u32 = 32;
const KEY_E: u32 = 18;
const KEY_F: u32 = 33;
const KEY_K: u32 = 37;
const KEY_L: u32 = 38;
const KEY_N: u32 = 49;
const KEY_O: u32 = 24;
const KEY_X: u32 = 45;
const BTN_LEFT: u32 = 0x110;
const MARGIN: i32 = 6;
const FIELD: i32 = 416;
const ROW: i32 = 46;
const INSET: i32 = 7;
const END: i32 = 4;
const BUTTON: i32 = 24;
const GAP: i32 = 2;

fn rgb_of(color: Rgba) -> [u8; 3] {
    [color.r, color.g, color.b]
}

fn type_keys(session: &Session, keys: &[u32]) {
    for &key in keys {
        session.press_key(key).unwrap();
    }
}

fn chord(session: &Session, mods: &[u32], key: u32) {
    for &held in mods {
        session.hold_key(held).unwrap();
    }
    session.press_key(key).unwrap();
    for &held in mods.iter().rev() {
        session.release_key(held).unwrap();
    }
}

// The right end and the middle of the search field, which floats at the
// bottom right of the terminal, above the tab bar.
fn field(session: &Session) -> (i32, i32) {
    let [x, y, width, height] = default_band(session);
    let right = x + width - BAND_LINE - PADDING - MARGIN;
    let bar = TabBarView::height(1.0) as i32;
    let bottom = y + height - BAND_LINE - bar - PADDING_BOTTOM - MARGIN;
    (right, bottom - ROW / 2)
}

// Counts the pixels of the band in the colors of the current match, the
// block cursor's, with the mean row they lie on, and tells whether the
// search field shows, by the background of a popover at its left end.
fn look(session: &Session) -> (usize, f64, bool) {
    let frame = session.frame().unwrap();
    let [x, y, width, height] = default_band(session);
    let current = rgb_of(theme().cursor);
    let (mut marked, mut rows) = (0, 0);
    for row in y..y + height {
        for col in x..x + width {
            if close(rgb(frame.pixel(col as u32, row as u32)), current) {
                marked += 1;
                rows += row as usize;
            }
        }
    }
    let middle = rows as f64 / marked.max(1) as f64;
    let (right, mid) = field(session);
    let shown = rgb(frame.pixel((right - FIELD + 4) as u32, mid as u32));
    let popover = rgb_of(theme().search.field.background);
    (marked, middle, close(shown, popover))
}

fn wait_look(session: &mut Session, what: &str, wanted: impl Fn(usize, bool) -> bool) {
    wait_mark(session, what, |marked, _, shown| wanted(marked, shown));
}

fn wait_mark(session: &mut Session, what: &str, wanted: impl Fn(usize, f64, bool) -> bool) -> f64 {
    session
        .wait_for(what, |session| {
            let (marked, middle, shown) = look(session);
            Ok(wanted(marked, middle, shown).then_some(middle))
        })
        .unwrap()
}

// Clicks the button to the older match, or the one to the newer match, at
// the right end of the search field.
fn step(session: &Session, older: bool) {
    let (right, mid) = field(session);
    let newer = right - INSET - END - BUTTON / 2;
    let x = if older { newer - BUTTON - GAP } else { newer };
    session.move_pointer(f64::from(x), f64::from(mid)).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    session.release_button(BTN_LEFT).unwrap();
}

// Exercises the search on GNOME Shell: Ctrl+Shift+F opens the field, the
// typed text finds the match in the scrollback and scrolls the view to it,
// a text that is not there marks nothing, Escape closes the field, no key
// typed into the field reaches the program, the field opens again without
// searching until Enter, its buttons go to the older and the newer match,
// and a click outside it closes it.
// Simulates a program that prints a word three times, 3 lines apart, then
// 200 lines that push it into the scrollback, with the cursor hidden, and
// then reads a line.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn finds_a_word_in_the_scrollback() {
    logs();
    let mut session = session(1);
    // Pick the blue accent, whose cursor color the theme of the test
    // takes.
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/found.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("SEARCH_LOG", typed.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // Wait until the program has printed its lines, then open the field:
    // nothing is marked.
    let ready = session.dir().join("typed.ready");
    session
        .wait_for("the program to print", |_| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(ready.exists().then_some(()))
        })
        .unwrap();
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_F);
    wait_look(&mut session, "the search field", |marked, shown| {
        shown && marked == 0
    });
    // Typing the word finds it in the scrollback, and the view scrolls to
    // it: its six cells take the colors of the cursor.
    type_keys(&session, &[KEY_N, KEY_E, KEY_E, KEY_D, KEY_L, KEY_E]);
    wait_look(&mut session, "the word marked", |marked, shown| {
        shown && marked > 200
    });
    // One more letter finds nothing and marks nothing, and Backspace finds
    // the word again. Enter goes to an older one, and Alt+C, which matches
    // case, keeps it.
    session.press_key(KEY_X).unwrap();
    wait_look(&mut session, "no match", |marked, _| marked == 0);
    session.press_key(KEY_BACKSPACE).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    chord(&session, &[KEY_LEFTALT], KEY_C);
    wait_look(&mut session, "the word marked again", |marked, _| {
        marked > 200
    });
    // Escape closes the field and clears the marks.
    session.press_key(KEY_ESC).unwrap();
    wait_look(&mut session, "the field closed", |marked, shown| {
        !shown && marked == 0
    });
    // The program reads only what is typed after the field closed.
    type_keys(&session, &[KEY_O, KEY_K, KEY_ENTER]);
    session
        .wait_for("the program to read a line", |_| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(fs::read_to_string(&typed).ok())
        })
        .map(|line| assert_eq!(line, "ok\n"))
        .unwrap();
    // The field opens again with the word, and marks nothing until Enter
    // searches it again.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_F);
    wait_look(&mut session, "the field again", |marked, shown| {
        shown && marked == 0
    });
    session.press_key(KEY_ENTER).unwrap();
    let newest = wait_mark(&mut session, "the word found again", |marked, _, shown| {
        shown && marked > 200
    });
    // The button to the older match moves the mark up to the word 3 lines
    // above, which the view already shows, and again to the first word,
    // by as many rows, which a jump past the end to the newest word would
    // not do. The button to the newer match moves it back down by as many
    // rows.
    step(&session, true);
    let older = wait_mark(&mut session, "the older word", |marked, middle, _| {
        marked > 200 && middle < newest - 30.0
    });
    let rows = newest - older;
    step(&session, true);
    let oldest = wait_mark(&mut session, "the oldest word", |marked, middle, _| {
        marked > 200 && middle < older - 30.0
    });
    assert!(
        (older - oldest - rows).abs() < 2.0,
        "{older} {oldest} {rows}"
    );
    step(&session, false);
    let newer = wait_mark(&mut session, "the newer word", |marked, middle, _| {
        marked > 200 && middle > oldest + 30.0
    });
    assert!(
        (newer - oldest - rows).abs() < 2.0,
        "{newer} {oldest} {rows}"
    );
    // A click in the terminal closes the field and clears the marks.
    let [x, y, width, height] = default_band(&session);
    let inside = (f64::from(x + width / 4), f64::from(y + height / 2));
    session.move_pointer(inside.0, inside.1).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    session.release_button(BTN_LEFT).unwrap();
    wait_look(
        &mut session,
        "the field closed by a click",
        |marked, shown| !shown && marked == 0,
    );
}
