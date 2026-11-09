mod common;

use std::{os::unix::net::UnixStream, thread};

use common::{APP_ID, focused, logged, logs, session, start};
use rappel_harness::{Client, Error, Session, Window, reference};
use rappel_ui::Palette;
use wayland_client::Connection;

const KEY_F11: u32 = 87;

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn foreground() -> [u8; 3] {
    let color = Palette::default().foreground;
    [color.r, color.g, color.b]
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
    remap: bool,
}

impl Band {
    fn start(session: &mut Session, args: &[&str]) -> Band {
        let desktop = session.frame().unwrap();
        let mut rappel = start(session, args);
        session
            .wait_for("the hotkey to be bound", |session| {
                assert!(!rappel.has_exited(), "rappel exited");
                Ok(logged(session.dir(), "the hotkey is bound").then_some(()))
            })
            .unwrap();
        let window = rappel_window(session).unwrap().unwrap();
        let block = ((window.x + 3) as u32, (window.y + 3) as u32);
        let desktop = rgb(desktop.pixel(block.0, block.1));
        assert_ne!(
            desktop,
            foreground(),
            "the desktop has the color of the sample under the block"
        );
        let mut band = Band {
            rappel,
            window,
            block,
            desktop,
            remap: args.contains(&"--remap"),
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
                Ok((focused && shown == foreground()).then_some(()))
            })
            .unwrap();
    }

    fn wait_hidden(&mut self, session: &mut Session) {
        session
            .wait_for("the band to hide", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let window = rappel_window(session)?;
                let gone = if self.remap {
                    window.is_none()
                } else {
                    window.is_some_and(|window| window.minimized)
                };
                let shown = rgb(session.frame()?.pixel(self.block.0, self.block.1));
                Ok((gone && close(shown, self.desktop)).then_some(()))
            })
            .unwrap();
    }
}

// Exercises the hotkey through the GlobalShortcuts portal on GNOME Shell.
// Simulates a user who approved rappel's F11 shortcut before, moved to
// another window, and presses F11: the portal hands rappel an activation
// token, with which it takes the focus back.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_the_focus_on_the_hotkey() {
    logs();
    // Install rappel's desktop file in the session, with its shortcut
    // already approved, so that no dialog asks for it.
    let mut session = session(1);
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
    // F11 gives rappel the focus back, while the reference client still
    // runs and would keep the focus without the hotkey's token.
    session.press_key(KEY_F11).unwrap();
    session
        .wait_for("rappel to get the focus back", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, APP_ID)
        })
        .unwrap();
}

// Exercises hiding and showing rappel with the hotkey on GNOME Shell.
// Simulates a user who presses F11 while rappel has the focus, which
// hides the band, and F11 again, which brings it back with the focus.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn hides_and_shows_the_band_on_the_hotkey() {
    logs();
    let mut session = session(1);
    // Start rappel and wait until the band is on screen.
    let mut band = Band::start(&mut session, &[]);
    // F11 hides the band.
    session.press_key(KEY_F11).unwrap();
    band.wait_hidden(&mut session);
    // F11 again shows the band, with the focus.
    session.press_key(KEY_F11).unwrap();
    band.wait_shown(&mut session);
}

// Exercises showing rappel without the hotkey on GNOME Shell.
// Simulates a user who hides rappel with F11, then picks its window in
// alt-tab or the overview, which activates it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_band_when_picked_while_hidden() {
    logs();
    let mut session = session(1);
    // Start rappel, wait until the band is on screen, and hide it with
    // F11.
    let mut band = Band::start(&mut session, &[]);
    session.press_key(KEY_F11).unwrap();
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

// Exercises hiding and showing rappel with the hotkey when --remap makes it
// recreate its window on every show.
// Simulates a user who presses F11 while rappel has the focus, which
// destroys rappel's window, and F11 again, which shows the band in a new
// window. That window lets clicks through outside the band, as the first
// one did, while the band takes its own.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn remaps_the_band_on_the_hotkey() {
    logs();
    let mut session = session(1);
    // Start the reference client, which the band will cover in part.
    let socket = session.wayland_socket();
    let client = thread::spawn(move || {
        let stream = UnixStream::connect(socket).unwrap();
        let connection = Connection::from_socket(stream).unwrap();
        reference::run(&connection)
    });
    let below = session
        .wait_for("the reference client to get the focus", |session| {
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, reference::APP_ID)
        })
        .unwrap();
    // Start rappel with --remap and wait until the band is on screen.
    let mut band = Band::start(&mut session, &["--remap"]);
    // F11 hides the band and destroys rappel's window.
    session.press_key(KEY_F11).unwrap();
    band.wait_hidden(&mut session);
    // F11 again shows the band, with the focus, in a new window with the
    // title of the first.
    session.press_key(KEY_F11).unwrap();
    band.wait_shown(&mut session);
    let window = rappel_window(&session).unwrap().unwrap();
    assert_ne!(window.id, band.window.id);
    assert_eq!(window.title, band.window.title);
    // A click on the reference client below the band reaches it.
    let band_bottom = window.y + window.height / 2;
    let target = (below.x + below.width / 2, below.y + below.height - 10);
    assert!(target.1 > band_bottom);
    session
        .click(f64::from(target.0), f64::from(target.1))
        .unwrap();
    session
        .wait_for("the reference client to get the focus back", |session| {
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, reference::APP_ID)
        })
        .unwrap();
    // A click in the band reaches rappel.
    session
        .click(f64::from(band.block.0), f64::from(band.block.1))
        .unwrap();
    session
        .wait_for("rappel to get the focus back", |session| {
            assert!(!band.rappel.has_exited(), "rappel exited");
            focused(session, APP_ID)
        })
        .unwrap();
}
