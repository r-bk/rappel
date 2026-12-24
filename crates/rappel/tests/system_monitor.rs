mod common;

use std::path::Path;

use common::{configure, lavapipe, logs, session, shown_size, sizes, start_with, wait_for_hotkey};
use rappel_harness::Session;

const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_M: u32 = 50;

fn toggle(session: &Session) {
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(KEY_M).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
}

// Exercises the room that the system monitor panel takes from the
// terminal of the band, through its key and through a reload.
// Simulates a user who turned the panel on in config.kdl, hidden at start,
// and who, while the band shows a shell that records each size of its
// terminal, shows the panel with Ctrl+Shift+M and hides it again, then sets
// it in config.kdl to show on the left of the terminal.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn makes_room_for_the_system_monitor_panel() {
    logs();
    let mut session = session(1);
    let path = session.dir().join("sizes");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sizes.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into()),
        ("SIZES", path.clone().into()),
    ];
    configure(&session, "system-monitor enabled=#true show=#false\n");
    let mut rappel = start_with(&mut session, &[], vars);
    // The hidden start begins the shell at a grid estimated from the whole
    // monitor, and the first show gives it the grid of the band.
    let first = shown_size(&mut session, &path);
    wait_for_hotkey(&mut session, &mut rappel);
    // The key shows the panel between the top edge and the terminal,
    // which loses rows and keeps its columns.
    toggle(&session);
    let shown = session
        .wait_for("the grid under the panel", |_| {
            Ok(sizes(&path).last().copied().filter(|&size| size != first))
        })
        .unwrap();
    assert!(
        shown.0 < first.0 && shown.1 == first.1,
        "{first:?} then {shown:?}"
    );
    // The key hides the panel again, and the terminal takes its rows back.
    toggle(&session);
    session
        .wait_for("the grid without the panel", |_| {
            Ok((sizes(&path).last() == Some(&first)).then_some(()))
        })
        .unwrap();
    // A reload shows the panel on the left of the terminal, which loses
    // columns and keeps its rows.
    configure(
        &session,
        "system-monitor {\n    enabled #true\n    show #true\n    side \"left\"\n}\n",
    );
    let left = session
        .wait_for("the grid beside the panel", |_| {
            Ok(sizes(&path).last().copied().filter(|&size| size != first))
        })
        .unwrap();
    assert!(
        left.0 == first.0 && left.1 < first.1,
        "{first:?} then {left:?}"
    );
    assert!(!rappel.has_exited(), "rappel exited");
}
