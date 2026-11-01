mod common;

use common::logs;
use rappel_harness::{Session, SessionOptions};

const APP_ID: &str = "io.github.r_bk.Rappel.Reference";
const FIRST_COLOR: [u8; 4] = [0x20, 0x60, 0xc0, 0xff];

// Exercises a client window in the session.
// Simulates the reference client mapping its toplevel on an empty desktop.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_reference_client() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start the reference client.
    let mut client = session
        .spawn("reference", env!("CARGO_BIN_EXE_reference"), [""; 0])
        .unwrap();
    // The shell maps its window at the size it asked for, inside the
    // monitor, and gives it the focus.
    let window = session
        .wait_for("the reference client to get the focus", |session| {
            assert!(!client.has_exited(), "the reference client exited");
            let windows = session.windows()?;
            Ok(windows
                .into_iter()
                .find(|window| window.app_id == APP_ID && window.focused))
        })
        .unwrap();
    assert_eq!((window.width, window.height), (320, 240));
    assert!(window.x >= 0 && window.x + window.width <= 1280);
    assert!(window.y >= 0 && window.y + window.height <= 800);
}

// Exercises the screen cast of the monitor.
// Simulates checking what the reference client shows on screen.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn captures_the_reference_client() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start the reference client and wait until it has the focus, which
    // the shell gives it once the window is placed.
    let _client = session
        .spawn("reference", env!("CARGO_BIN_EXE_reference"), [""; 0])
        .unwrap();
    let window = session
        .wait_for("the reference client to get the focus", |session| {
            Ok(session
                .windows()?
                .into_iter()
                .find(|window| window.app_id == APP_ID && window.focused))
        })
        .unwrap();
    // A frame of the monitor shows the client's first color in its window.
    let center = (
        (window.x + window.width / 2) as u32,
        (window.y + window.height / 2) as u32,
    );
    let frame = session
        .wait_for("the reference client on screen", |session| {
            let frame = session.frame()?;
            Ok((frame.pixel(center.0, center.1) == FIRST_COLOR).then_some(frame))
        })
        .unwrap();
    assert_eq!((frame.width, frame.height), (1280, 800));
    assert!(frame.pts > 0);
}
