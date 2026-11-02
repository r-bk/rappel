mod common;

use std::{os::unix::net::UnixStream, thread};

use common::{APP_ID, focused, logged, logs, session, start};
use rappel_harness::reference;
use wayland_client::Connection;

const KEY_F12: u32 = 88;

// Exercises the hotkey through the GlobalShortcuts portal on GNOME Shell.
// Simulates a user who approved rappel's F12 shortcut before, moved to
// another window, and presses F12: the portal hands rappel an activation
// token, with which it takes the focus back.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_the_focus_on_the_hotkey() {
    logs();
    // Install rappel's desktop file in the session, with its shortcut
    // already approved, so that no dialog asks for it.
    let mut session = session();
    // Start rappel and wait until its hotkey is bound.
    let mut rappel = start(&mut session, &[]);
    session
        .wait_for("the hotkey to be bound", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "the hotkey is bound").then_some(()))
        })
        .unwrap();
    // Start the reference client, which takes the focus.
    let socket = session.wayland_socket();
    let client = thread::spawn(move || {
        let stream = UnixStream::connect(socket).unwrap();
        let connection = Connection::from_socket(stream).unwrap();
        reference::run(&connection)
    });
    session
        .wait_for("the reference client to get the focus", |session| {
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, reference::APP_ID)
        })
        .unwrap();
    // F12 gives rappel the focus back, while the reference client still
    // runs and would keep the focus without the hotkey's token.
    session.press_key(KEY_F12).unwrap();
    session
        .wait_for("rappel to get the focus back", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, APP_ID)
        })
        .unwrap();
}
