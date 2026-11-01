mod common;

use common::logs;
use rappel_harness::{Session, SessionOptions};

const APP_ID: &str = "io.github.r_bk.Rappel.Reference";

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
