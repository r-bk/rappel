mod common;

use std::{ffi::OsString, fs, os::unix::net::UnixStream, path::Path, thread, time::Duration};

use common::{
    APP_ID, configure, default_band, focused, lavapipe, logged, logs, sample, session, start,
    start_with, work_area,
};
use rappel_harness::{Area, Client, Error, Session, Window, reference};
use rappel_ui::Palette;
use wayland_client::Connection;

const KEY_F11: u32 = 87;
const RED: [u8; 3] = [0xff, 0, 0];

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
}

impl Band {
    fn start(session: &mut Session) -> Band {
        Band::start_with(
            session,
            [("VK_DRIVER_FILES", lavapipe()), ("SHELL", sample())],
        )
    }

    fn start_with(
        session: &mut Session,
        vars: impl IntoIterator<Item = (&'static str, OsString)>,
    ) -> Band {
        let desktop = session.frame().unwrap();
        let mut rappel = start_with(session, &[], vars);
        session
            .wait_for("the hotkey to be bound", |session| {
                assert!(!rappel.has_exited(), "rappel exited");
                Ok(logged(session.dir(), "the hotkey is bound").then_some(()))
            })
            .unwrap();
        let window = rappel_window(session).unwrap().unwrap();
        let [x, y, ..] = default_band(session);
        let block = ((x + 3) as u32, (y + 3) as u32);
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
        };
        band.wait_shown(session);
        band
    }

    fn wait_shown(&mut self, session: &mut Session) {
        session
            .wait_for("the band to show", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let focused = focused(session, APP_ID)?.is_some();
                let shown = rgb(session.frame()?.pixel(self.block.0, self.block.1));
                Ok((focused && shown == foreground()).then_some(()))
            })
            .unwrap();
    }

    fn wait_hidden(&mut self, session: &mut Session) {
        session
            .wait_for("the band to hide", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let gone = rappel_window(session)?.is_none();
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

// Exercises hiding and showing rappel with the hotkey, which recreates its
// window on every show.
// Simulates a user who presses F11 while rappel has the focus, which
// destroys rappel's window, and F11 again, which shows the band in a new
// window. That window lets clicks through outside the band, as the first
// one did, while the band takes its own. The band is half as high as the
// work area, so that it shows the whole sample and leaves the reference
// client in part below it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn remaps_the_band_on_the_hotkey() {
    logs();
    let mut session = session(1);
    configure(&session, "placement height=\"50%\"\n");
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
    // Start rappel and wait until the band is on screen.
    let mut band = Band::start(&mut session);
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
    let [_, top, _, height] = work_area(&session);
    let band_bottom = top + (f64::from(height) * 0.5).round() as i32;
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

// Exercises the first frames of a show after the text changed while the
// band was hidden.
// Simulates a program that recolors its text while the band is hidden,
// in a synchronized update that it leaves set, so that rappel draws
// nothing for a second after the show. The band's surface outlives the
// window, so the new window would show the text of the hide meanwhile,
// or a trace of it from the fade, unless the hide left the surface
// transparent: every frame shows the desktop or the new color.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_no_text_of_the_hide_on_the_next_show() {
    logs();
    let mut session = session(1);
    // Start rappel on a script that prints a block in the color of the
    // text, and once a file exists, sets mode 2026 and prints the block
    // again in red.
    let recolor = session.dir().join("recolor");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/recolor.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("RECOLOR", recolor.clone().into_os_string()),
    ];
    let mut band = Band::start_with(&mut session, vars);
    // F11 hides the band.
    session.press_key(KEY_F11).unwrap();
    band.wait_hidden(&mut session);
    // Create the file, wait until the script has printed the red block,
    // and give rappel time to read it.
    fs::write(&recolor, "").unwrap();
    let done = recolor.with_extension("done");
    session
        .wait_for("the script to print the red block", |_| {
            assert!(!band.rappel.has_exited(), "rappel exited");
            Ok(done.exists().then_some(()))
        })
        .unwrap();
    thread::sleep(Duration::from_millis(500));
    // Record the pixels around the block, and show the band with F11
    // until the block shows red, once synchronized output times out.
    let recording = session
        .record(Area {
            x: band.block.0 - 2,
            y: band.block.1 - 2,
            width: 4,
            height: 4,
        })
        .unwrap();
    session.press_key(KEY_F11).unwrap();
    recording
        .wait_for("the red block", |frame| close(rgb(frame.pixel(2, 2)), RED))
        .unwrap();
    // Every frame showed the desktop or the red block.
    let frames = recording.stop().unwrap();
    let old = frames
        .iter()
        .map(|frame| rgb(frame.pixel(2, 2)))
        .filter(|&shown| !close(shown, band.desktop) && !close(shown, RED))
        .count();
    assert_eq!(old, 0, "{old} of {} frames show the old text", frames.len());
}
