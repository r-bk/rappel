mod common;

use common::logs;
use rappel_harness::{
    App, Desktop, Frame, Session, SessionOptions, Toplevel,
    errors::kind::{CAPTURE_FAILED, UNSUPPORTED},
    reference::APP_ID,
};

const FIRST_COLOR: [u8; 4] = [0x20, 0x60, 0xc0, 0xff];
const SECOND_COLOR: [u8; 4] = [0xe0, 0xa0, 0x20, 0xff];
const KEY_A: u32 = 30;
const KEY_D: u32 = 32;
const KEY_LEFTCTRL: u32 = 29;
const KEY_F12: u32 = 88;

fn session(options: SessionOptions) -> Option<Session> {
    if !Desktop::Labwc.is_installed() {
        eprintln!("skipped: labwc is not on the PATH");
        return None;
    }
    Some(Session::start(options).unwrap())
}

fn options(width: u32, height: u32, monitors: u32) -> SessionOptions {
    SessionOptions {
        desktop: Desktop::Labwc,
        width,
        height,
        monitors,
        ..SessionOptions::default()
    }
}

fn find(frame: &Frame, color: [u8; 4]) -> Option<(f64, f64)> {
    let at = |index: u32| (index % frame.width, index / frame.width);
    (0..frame.width * frame.height)
        .map(at)
        .find(|&(x, y)| frame.pixel(x, y) == color)
        .map(|(x, y)| (f64::from(x), f64::from(y)))
}

fn wait_color(session: &mut Session, color: [u8; 4]) -> (f64, f64) {
    session
        .wait_for("the color on screen", |session| {
            Ok(find(&session.frame()?, color))
        })
        .unwrap()
}

fn wait_focus(session: &mut Session, focus: &[bool]) {
    session
        .wait_for("the windows to take their focus", |session| {
            let toplevels = session.toplevels()?;
            let ours = toplevels.iter().all(|toplevel| toplevel.app_id == APP_ID);
            let now: Vec<bool> = toplevels.iter().map(|toplevel| toplevel.focused).collect();
            Ok((ours && now == focus).then_some(()))
        })
        .unwrap();
}

// Exercises the start and the stop of an isolated headless labwc.
// Simulates a test that needs an empty desktop with two monitors.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn starts_and_stops_an_isolated_labwc() {
    logs();
    let Some(session) = session(options(1280, 720, 2)) else {
        return;
    };
    let dir = session.dir().to_owned();
    // No window is open, and a frame shows either monitor, but no third one.
    assert_eq!(session.toplevels().unwrap(), []);
    for monitor in 0..2 {
        let frame = session.frame_of(monitor).unwrap();
        assert_eq!((frame.width, frame.height), (1280, 720));
    }
    assert_eq!(session.frame_of(2).unwrap_err().kind(), CAPTURE_FAILED);
    // What labwc cannot do says so.
    assert_eq!(session.windows().unwrap_err().kind(), UNSUPPORTED);
    assert_eq!(session.eval::<i32>("1").unwrap_err().kind(), UNSUPPORTED);
    assert_eq!(session.scroll(1).unwrap_err().kind(), UNSUPPORTED);
    let other = Session::start(options(1024, 768, 1)).err().unwrap();
    assert_eq!(other.kind(), UNSUPPORTED);
    // Stopping the session removes its directory.
    drop(session);
    assert!(!dir.exists());
}

// Exercises the keys, the pointer, the windows and the frames of a labwc
// session.
// Simulates a user with two windows who types into one, clicks the other,
// makes it fullscreen and closes it with a key.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn drives_the_reference_client_on_labwc() {
    logs();
    let Some(mut session) = session(options(1280, 720, 1)) else {
        return;
    };
    let start = |session: &Session, name: &str| {
        session
            .spawn(name, env!("CARGO_BIN_EXE_reference"), [""; 0])
            .unwrap()
    };
    let mut first = start(&session, "first");
    // labwc gives the new window the focus, and it shows its first color.
    wait_focus(&mut session, &[true]);
    wait_color(&mut session, FIRST_COLOR);
    // Fullscreen it covers the corner of the monitor, and then no longer.
    let corner = |session: &Session| session.frame().unwrap().pixel(0, 0);
    let desktop = corner(&session);
    for (fullscreen, color) in [(true, FIRST_COLOR), (false, desktop)] {
        session.set_fullscreen(APP_ID, fullscreen).unwrap();
        session
            .wait_for("the change to fullscreen", |session| {
                let [Toplevel { fullscreen: is, .. }] = session.toplevels()?[..] else {
                    return Ok(None);
                };
                Ok((is == fullscreen && corner(session) == color).then_some(()))
            })
            .unwrap();
    }
    // A key changes its color.
    session.press_key(KEY_A).unwrap();
    wait_color(&mut session, SECOND_COLOR);
    // A second window takes the focus and leaves a part of the first free.
    let _second = start(&session, "second");
    wait_focus(&mut session, &[false, true]);
    wait_color(&mut session, FIRST_COLOR);
    let (x, y) = wait_color(&mut session, SECOND_COLOR);
    // A click there gives the first the focus back.
    session.click(x, y).unwrap();
    wait_focus(&mut session, &[true, false]);
    // The D key ends it.
    session.press_key(KEY_D).unwrap();
    session
        .wait_for("the reference client to end", |_| {
            Ok(first.has_exited().then_some(()))
        })
        .unwrap();
    wait_focus(&mut session, &[true]);
}

// Exercises a key binding with a modifier, and the modifiers that the
// harness holds.
// Simulates a user whose Ctrl+F12 opens the reference client, and who
// presses F12 alone first.
#[test]
#[ignore = "starts labwc; cargo xtask harness runs it"]
fn runs_the_binding_of_a_key_with_a_modifier() {
    logs();
    let app = App {
        id: APP_ID.to_owned(),
        exec: env!("CARGO_BIN_EXE_reference").into(),
        shortcuts: vec![("--animate".to_owned(), "C-F12".to_owned())],
    };
    let Some(mut session) = session(SessionOptions {
        apps: vec![app],
        ..options(1280, 720, 1)
    }) else {
        return;
    };
    // F12 alone runs nothing, and neither does F12 after Ctrl went up.
    session.press_key(KEY_F12).unwrap();
    session.press_key(KEY_LEFTCTRL).unwrap();
    session.press_key(KEY_F12).unwrap();
    // F12 while Ctrl is down opens the client, once.
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.press_key(KEY_F12).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
    wait_focus(&mut session, &[true]);
    // The D key ends it, and no other client is there.
    session.press_key(KEY_D).unwrap();
    wait_focus(&mut session, &[]);
}
