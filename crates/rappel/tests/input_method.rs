mod common;

use std::{fs, path::Path, thread, time::Duration};

use common::{
    close, configure, default_band, lavapipe, logs, rgb, session, start_with, theme,
    wait_for_hotkey,
};
use rappel_harness::Session;

const KEY_EQUAL: u32 = 13;
const KEY_E: u32 = 18;
const KEY_ENTER: u32 = 28;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_F: u32 = 33;

// Sets the input sources of the desktop, given as a JavaScript array of
// pairs of a type and a name.
fn set_sources(session: &Session, sources: &str) {
    let set: bool = session
        .eval(&format!(
            "(() => {{
                const settings = new Gio.Settings({{ schema_id: 'org.gnome.desktop.input-sources' }});
                const set = settings.set_value('sources', new GLib.Variant('a(ss)', {sources}));
                Gio.Settings.sync();
                return set;
            }})()"
        ))
        .unwrap();
    assert!(set);
}

// Tells whether rappel has text input enabled, as GNOME Shell's input
// method shows.
fn takes_text(session: &Session) -> bool {
    session
        .eval("Main.inputMethod._currentFocus !== null")
        .unwrap()
}

// Switches the session to a German layout and waits until GNOME Shell
// passes keys through IBus with it.
fn use_german_layout(session: &mut Session) {
    set_sources(session, "[['xkb', 'de']]");
    session
        .wait_for("IBus to serve the German layout", |session| {
            let ready: bool = session.eval(
                "(() => {
                    const im = Main.inputMethod;
                    return !!(im && im._context && im._currentSource
                        && im._currentSource.id === 'de');
                })()",
            )?;
            Ok(ready.then_some(()))
        })
        .unwrap();
}

// Counts the pixels in the colors of the cursor in the top left corner of
// the band, where the cursor of an empty screen stands.
fn cursor_pixels(session: &Session) -> usize {
    let frame = session.frame().unwrap();
    let [x, y, _, _] = default_band(session);
    let cursor = theme().cursor;
    let cursor = [cursor.r, cursor.g, cursor.b];
    let mut count = 0;
    for row in y..y + 60 {
        for col in x..x + 200 {
            if close(rgb(frame.pixel(col as u32, row as u32)), cursor) {
                count += 1;
            }
        }
    }
    count
}

// Counts the pixels of the band in the colors of the current match of the
// search, which are those of the block cursor.
fn marked_pixels(session: &Session) -> usize {
    let frame = session.frame().unwrap();
    let [x, y, width, height] = default_band(session);
    let current = theme().cursor;
    let current = [current.r, current.g, current.b];
    let mut count = 0;
    for row in y..y + height {
        for col in x..x + width {
            if close(rgb(frame.pixel(col as u32, row as u32)), current) {
                count += 1;
            }
        }
    }
    count
}

// Exercises text from an input method in rappel: the preedit shows at the
// cursor, which turns into a bar after it, the text it commits reaches the
// shell as typed, and while the search field has the keys the text goes
// to the field.
// Simulates typing e with an acute accent on a German layout, which IBus
// composes as it composes the text of any input method, with input
// methods turned on in config.kdl, since a layout alone leaves them off:
// first at the prompt of a program that reads a line, then in the search
// field, to find the letter in the line the program prints next.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn types_text_from_the_input_method() {
    logs();
    let mut session = session(1);
    // Stop the cursor from blinking, so that every frame shows it, and
    // pick the blue accent, whose cursor color the theme of the test takes.
    session
        .set_flag("org.gnome.desktop.interface", "cursor-blink", false)
        .unwrap();
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    use_german_layout(&mut session);
    configure(&session, "input-method #true\n");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("TYPED_LOG", typed.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // Wait until the program reads, with the block cursor in the first
    // cell.
    let ready = session.dir().join("typed.ready");
    session
        .wait_for("the program to read", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok((ready.exists() && cursor_pixels(session) > 100).then_some(()))
        })
        .unwrap();
    let block = cursor_pixels(&session);
    // The dead acute shows as a preedit, and the cursor becomes a bar
    // after it.
    session.press_key(KEY_EQUAL).unwrap();
    session
        .wait_for("the preedit with a bar after it", |session| {
            let bar = cursor_pixels(session);
            Ok((bar > 0 && bar < block / 2).then_some(()))
        })
        .unwrap();
    // e composes the letter, which the program reads with the line.
    session.press_key(KEY_E).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    session
        .wait_for("the program to read the letter", |_| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(fs::read_to_string(&typed)
                .is_ok_and(|text| text == "\u{e9}\n")
                .then_some(()))
        })
        .unwrap();
    // The program prints a word with the letter and hides the cursor.
    let printed = session.dir().join("typed.printed");
    session
        .wait_for("the word printed", |_| Ok(printed.exists().then_some(())))
        .unwrap();
    // In the search field the composed letter finds itself in the word.
    for key in [KEY_LEFTCTRL, KEY_LEFTSHIFT] {
        session.hold_key(key).unwrap();
    }
    session.press_key(KEY_F).unwrap();
    for key in [KEY_LEFTSHIFT, KEY_LEFTCTRL] {
        session.release_key(key).unwrap();
    }
    session.press_key(KEY_EQUAL).unwrap();
    session.press_key(KEY_E).unwrap();
    session
        .wait_for("the letter found", |session| {
            Ok((marked_pixels(session) > 50).then_some(()))
        })
        .unwrap();
}

// Exercises input-method "auto", the default: rappel takes text input only
// while the input sources of the desktop hold an input method, and follows
// a change of them while it runs.
// Simulates a desktop with a US layout alone, then a user who adds a
// Japanese engine in GNOME's settings, then removes it again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn follows_the_input_sources_of_the_desktop() {
    logs();
    let mut session = session(1);
    // With a layout alone, rappel shows without text input.
    set_sources(&session, "[['xkb', 'us']]");
    let mut rappel = start_with(&mut session, &[], [("VK_DRIVER_FILES", lavapipe())]);
    thread::sleep(Duration::from_millis(500));
    assert!(!takes_text(&session));
    // Wait until rappel has bound its hotkey, before a setting changes.
    wait_for_hotkey(&mut session, &mut rappel);
    // An input method among the sources turns text input on.
    set_sources(&session, "[['xkb', 'us'], ['ibus', 'mozc-jp']]");
    session
        .wait_for("rappel to take text input", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(takes_text(session).then_some(()))
        })
        .unwrap();
    // A layout alone again turns it off.
    set_sources(&session, "[['xkb', 'us']]");
    session
        .wait_for("rappel to drop text input", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok((!takes_text(session)).then_some(()))
        })
        .unwrap();
}
