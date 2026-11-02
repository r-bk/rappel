mod common;

use std::{os::unix::net::UnixStream, thread};

use common::{APP_ID, focused, logged, logs, session, start};
use rappel_harness::{Client, Error, Session, Window, reference};
use wayland_client::Connection;

const KEY_F12: u32 = 88;
const WHITE: [u8; 3] = [255, 255, 255];

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)
}

fn rappel_window(session: &Session) -> Result<Option<Window>, Error> {
    Ok(session
        .windows()?
        .into_iter()
        .find(|window| window.app_id == APP_ID))
}

struct Band {
    rappel: Client,
    window: Window,
    block: (u32, u32),
    desktop: [u8; 3],
}

impl Band {
    fn start(session: &mut Session) -> Band {
        let desktop = session.frame().unwrap();
        let mut rappel = start(session, &[]);
        session
            .wait_for("the hotkey to be bound", |session| {
                assert!(!rappel.has_exited(), "rappel exited");
                Ok(logged(session.dir(), "the hotkey is bound").then_some(()))
            })
            .unwrap();
        let window = rappel_window(session).unwrap().unwrap();
        let block = ((window.x + 3) as u32, (window.y + 3) as u32);
        let desktop = rgb(desktop.pixel(block.0, block.1));
        assert_ne!(desktop, WHITE, "the desktop is white under the block");
        let mut band = Band {
            rappel,
            window,
            block,
            desktop,
        };
        band.wait_shown(session);
        band
    }

    fn wait_shown(&mut self, session: &mut Session) {
        session
            .wait_for("the band to show", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let focused = focused(session, APP_ID)?.is_some_and(|window| !window.minimized);
                let shown = rgb(session.frame()?.pixel(self.block.0, self.block.1));
                Ok((focused && shown == WHITE).then_some(()))
            })
            .unwrap();
    }

    fn wait_hidden(&mut self, session: &mut Session) {
        session
            .wait_for("the band to hide", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let minimized = rappel_window(session)?.is_some_and(|window| window.minimized);
                let shown = rgb(session.frame()?.pixel(self.block.0, self.block.1));
                Ok((minimized && close(shown, self.desktop)).then_some(()))
            })
            .unwrap();
    }
}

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

// Exercises hiding and showing rappel with the hotkey on GNOME Shell.
// Simulates a user who presses F12 while rappel has the focus, which
// hides the band, and F12 again, which brings it back with the focus.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn hides_and_shows_the_band_on_the_hotkey() {
    logs();
    let mut session = session();
    // Start rappel and wait until the band is on screen.
    let mut band = Band::start(&mut session);
    // F12 hides the band.
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    // F12 again shows the band, with the focus.
    session.press_key(KEY_F12).unwrap();
    band.wait_shown(&mut session);
}

// Exercises showing rappel without the hotkey on GNOME Shell.
// Simulates a user who hides rappel with F12, then picks its window in
// alt-tab or the overview, which activates it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_band_when_picked_while_hidden() {
    logs();
    let mut session = session();
    // Start rappel, wait until the band is on screen, and hide it with
    // F12.
    let mut band = Band::start(&mut session);
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    // Activate the minimized window, as alt-tab and the overview do; the
    // band shows, with the focus.
    session
        .eval::<bool>(&format!(
            "global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() == {}).activate(global.get_current_time()); true",
            band.window.id
        ))
        .unwrap();
    band.wait_shown(&mut session);
}
