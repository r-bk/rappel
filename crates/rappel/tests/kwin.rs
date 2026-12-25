mod common;

use std::{fs, path::Path};

use common::{
    APP_ID, Band, focused, kwin_session, lavapipe, logs, reference_client, start_with,
    wait_for_hotkey,
};

const KEY_ENTER: u32 = 28;
const KEY_A: u32 = 30;
const KEY_F12: u32 = 88;

// Exercises the hotkey through the GlobalShortcuts portal on KWin.
// Simulates a user of Plasma who confirmed rappel's F12 shortcut before,
// hides the band with it, shows it again, moves to another window and
// presses F12 once more.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn toggles_the_band_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1) else {
        return;
    };
    // The band shows at the top centre of the work area, with the focus.
    let mut band = Band::start(&mut session);
    // F12 hides it, and F12 again shows it with the focus.
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    session.press_key(KEY_F12).unwrap();
    band.wait_shown(&mut session);
    // Another window takes the focus, and F12 gives it back to the band.
    let (client, _) = reference_client(&mut session);
    session.press_key(KEY_F12).unwrap();
    session
        .wait_for("rappel to get the focus back", |session| {
            assert!(!band.rappel.has_exited(), "rappel exited");
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, APP_ID)
        })
        .unwrap();
}

// Exercises the keyboard of the band on KWin.
// Simulates a user who types a letter and Enter into the shell.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn types_into_the_band_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1) else {
        return;
    };
    // The shell of the band writes the line that it reads to a file.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/typed.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("TYPED_LOG", typed.clone().into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    wait_for_hotkey(&mut session, &mut rappel);
    session
        .wait_for("the shell to read", |_| {
            Ok(typed.with_extension("ready").exists().then_some(()))
        })
        .unwrap();
    // The letter reaches it.
    session.press_key(KEY_A).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    session
        .wait_for("the shell to write the line", |_| {
            let line = fs::read_to_string(&typed).unwrap_or_default();
            Ok((line == "a\n").then_some(()))
        })
        .unwrap();
}

// Exercises the wheel over the band on KWin.
// Simulates a user who turns the wheel one notch down and two up over a
// program that asked for reports of the mouse.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn reports_the_notches_of_the_wheel_on_kwin() {
    logs();
    let Some(mut session) = kwin_session(1) else {
        return;
    };
    // The program turns the reports on, prints the block that the band is
    // found by, and writes the line that it reads to a file.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/wheel.sh");
    let typed = session.dir().join("typed");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("TYPED_LOG", typed.clone().into_os_string()),
    ];
    let band = Band::start_with(&mut session, vars);
    // The wheel turns over the band, and Enter ends the line.
    let (x, y) = band.block;
    session.move_pointer(f64::from(x), f64::from(y)).unwrap();
    session.scroll(1).unwrap();
    session.scroll(-2).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    let line = session
        .wait_for("the program to write the reports", |_| {
            let line = fs::read_to_string(&typed).unwrap_or_default();
            Ok(line.ends_with('\n').then_some(line))
        })
        .unwrap();
    // Each notch is a report of its own: button 65 is down, 64 is up.
    let count = |report: &str| line.matches(report).count();
    assert_eq!((count("\x1b[<65;"), count("\x1b[<64;")), (1, 2), "{line:?}");
}
