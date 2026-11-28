mod common;

use std::{fs, os::unix::net::UnixStream, path::Path, thread, time::Duration};

use common::{
    APP_ID, Band, changed, close, configure, default_band, focused, lavapipe, logged, logs,
    rappel_window, rgb, run, sample, session, start, work_area,
};
use rappel_harness::{App, Area, Frame, Recording, Session, SessionOptions, reference};
use wayland_client::Connection;

const KEY_F12: u32 = 88;
const RED: [u8; 3] = [0xff, 0, 0];
const KEY_ESC: u32 = 1;
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const SHORTCUTS_DIALOG: &str = "org.gnome.Settings.GlobalShortcutsProvider";
const BOUND: &str = "the hotkey is bound";
const INTERFACE: &str = "org.gnome.desktop.interface";
const A11Y: &str = "org.gnome.desktop.a11y.interface";

// Exercises the hotkey through the GlobalShortcuts portal on GNOME Shell.
// Simulates a user who approved rappel's F12 shortcut before, turned
// hide-on-focus-loss off, moved to another window, and presses F12: the
// portal hands rappel an activation token, with which it takes the focus
// back.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_the_focus_on_the_hotkey() {
    logs();
    // Install rappel's desktop file in the session, with its shortcut
    // already approved, so that no dialog asks for it.
    let mut session = session(1);
    configure(&session, "hide-on-focus-loss #false\n");
    // Start rappel and wait until its hotkey is bound.
    let mut rappel = start(&mut session, &[]);
    session
        .wait_for("the hotkey to be bound", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "the hotkey is bound").then_some(()))
        })
        .unwrap();
    // The log names the key that GNOME stored for the hotkey.
    assert!(logged(session.dir(), "Press F12"));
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
    // Give rappel the time to learn that it lost the focus: GNOME Shell
    // tells it in a configure that can come later than the hotkey, all the
    // more since rappel takes text input, and a hotkey that rappel takes
    // while it still holds the focus hides the band.
    thread::sleep(Duration::from_millis(500));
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

// Exercises hiding and showing rappel with the hotkey, which recreates its
// window on every show.
// Simulates a user who presses F12 while rappel has the focus, which
// destroys rappel's window, and F12 again, which shows the band in a new
// window. That window lets clicks through outside the band, as the first
// one did, while the band takes its own. The band is half as high as the
// work area, so that it shows the whole sample and leaves the reference
// client in part below it, and hide-on-focus-loss is off, so that the band
// stays when the reference client takes the click.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn remaps_the_band_on_the_hotkey() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "appearance {\n    placement height=\"50%\"\n}\nhide-on-focus-loss #false\n",
    );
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
    // F12 hides the band and destroys rappel's window.
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    // F12 again shows the band, with the focus, in a new window with the
    // title of the first.
    session.press_key(KEY_F12).unwrap();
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
// transparent: every frame shows the desktop or the new color. The
// desktop's animations are on, so that the hide fades.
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
    // Turn the animations on, so that the hide fades.
    turn_animations_on(&mut session);
    // F12 hides the band.
    session.press_key(KEY_F12).unwrap();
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
    // Record the pixels around the block, and show the band with F12
    // until the block shows red, once synchronized output times out.
    let recording = session
        .record(Area {
            x: band.block.0 - 2,
            y: band.block.1 - 2,
            width: 4,
            height: 4,
        })
        .unwrap();
    session.press_key(KEY_F12).unwrap();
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

fn record_the_middle_row(session: &Session) -> (Recording, u32, u32) {
    let [x, y, width, height] = default_band(session);
    let recording = session
        .record(Area {
            x: x as u32,
            y: (y + height / 2) as u32,
            width: width as u32,
            height: 1,
        })
        .unwrap();
    recording.wait_for("a frame of the band", |_| true).unwrap();
    (recording, 3, width as u32 / 2)
}

fn turn_animations_on(session: &mut Session) {
    session
        .set_flag(INTERFACE, "enable-animations", true)
        .unwrap();
    session
        .wait_for("rappel to follow the animations", |session| {
            Ok(changed(session.dir(), "enable-animations", "true").then_some(()))
        })
        .unwrap();
}

fn assert_band_and_desktop_differ(frames: &[Frame], at: u32) {
    let (first, last) = (&frames[0], &frames[frames.len() - 1]);
    assert!(
        !close(rgb(first.pixel(at, 0)), rgb(last.pixel(at, 0))),
        "the band has the color of the desktop at x {at}"
    );
}

fn between(frames: &[Frame], at: u32) -> usize {
    let (first, last) = (&frames[0], &frames[frames.len() - 1]);
    let (band, desktop) = (rgb(first.pixel(at, 0)), rgb(last.pixel(at, 0)));
    frames
        .iter()
        .map(|frame| rgb(frame.pixel(at, 0)))
        .filter(|&shown| !close(shown, band) && !close(shown, desktop))
        .count()
}

fn shrunk(frames: &[Frame], edge: u32, middle: u32) -> bool {
    let last = &frames[frames.len() - 1];
    let desktop = |at: u32| rgb(last.pixel(at, 0));
    frames.iter().any(|frame| {
        close(rgb(frame.pixel(edge, 0)), desktop(edge))
            && !close(rgb(frame.pixel(middle, 0)), desktop(middle))
    })
}

// Exercises how the band goes when it hides.
// Simulates the hotkey while the band shows, with the desktop's animations
// on, and records a row of pixels across the middle of the band until it
// has gone. The band shrinks around its middle while it fades, so a frame
// shows the desktop near its left edge while its middle still shows the
// band; a band that only faded would change both at once.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shrinks_the_band_around_its_middle_while_it_hides() {
    logs();
    let mut session = session(1);
    let mut band = Band::start(&mut session);
    // Turn the animations on, which the sessions of the harness turn off.
    turn_animations_on(&mut session);
    // Record the row through the middle of the band, from its left edge.
    let (recording, edge, middle) = record_the_middle_row(&session);
    // F12 hides the band.
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    let frames = recording.stop().unwrap();
    // The first frame shows the band in its middle, the last one the
    // desktop, and a frame shows the desktop at the edge and the band in
    // the middle.
    assert_band_and_desktop_differ(&frames, middle);
    assert!(
        shrunk(&frames, edge, middle),
        "none of {} frames shows the band shrunk",
        frames.len()
    );
}

// Exercises how the band goes when it hides with the desktop's animations
// off, as the sessions of these tests have them.
// Simulates the hotkey while the band shows, and records a row of pixels
// across the middle of the band until it has gone: every frame shows the
// band as it was or the desktop, near its edge and in its middle.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn hides_the_band_at_once_without_animations() {
    logs();
    let mut session = session(1);
    let mut band = Band::start(&mut session);
    // Record the row through the middle of the band, from its left edge.
    let (recording, edge, middle) = record_the_middle_row(&session);
    // F12 hides the band.
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    let frames = recording.stop().unwrap();
    // The first frame shows the band and the last one the desktop, near
    // the edge and in the middle, and no frame shows the band fading.
    for at in [edge, middle] {
        assert_band_and_desktop_differ(&frames, at);
        let fading = between(&frames, at);
        assert_eq!(
            fading,
            0,
            "{fading} of {} frames show the band fading at x {at}",
            frames.len()
        );
    }
}

// Exercises how the band goes when it hides with reduced motion.
// Simulates a user who turns Reduced Motion on in Settings, with the
// desktop's animations on, then the hotkey while the band shows: a frame
// shows the band fading, and none shows it shrunk.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn fades_the_band_without_shrinking_it_with_reduced_motion() {
    logs();
    let mut session = session(1);
    let mut band = Band::start(&mut session);
    // Reduced motion reaches rappel as the portal's `reduced-motion`.
    session
        .set_setting(A11Y, "reduced-motion", "reduce")
        .unwrap();
    session
        .wait_for("rappel to follow reduced motion", |session| {
            Ok(changed(session.dir(), "reduced-motion", "uint32 1").then_some(()))
        })
        .unwrap();
    // Turn the animations on, which the sessions of the harness turn off.
    turn_animations_on(&mut session);
    // Record the row through the middle of the band, from its left edge.
    let (recording, edge, middle) = record_the_middle_row(&session);
    // F12 hides the band.
    session.press_key(KEY_F12).unwrap();
    band.wait_hidden(&mut session);
    let frames = recording.stop().unwrap();
    // A frame shows the band fading in its middle, and none shows it
    // shrunk.
    assert_band_and_desktop_differ(&frames, middle);
    assert!(
        between(&frames, middle) > 0,
        "none of {} frames shows the band fading",
        frames.len()
    );
    assert!(
        !shrunk(&frames, edge, middle),
        "a frame of {} shows the band shrunk",
        frames.len()
    );
}

// Exercises a hotkey that the user refuses.
// Simulates the first start of rappel, for which GNOME asks in a dialog
// to add the F12 shortcut, and a user who cancels the dialog with Escape:
// rappel logs a warning that names the fallback, keeps running, and
// `rappel toggle` still shows the band.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_running_when_the_user_refuses_the_hotkey() {
    logs();
    // Start a session in which GNOME has stored no shortcut for rappel.
    let mut session = Session::start(SessionOptions {
        apps: vec![App {
            id: APP_ID.to_owned(),
            exec: env!("CARGO_BIN_EXE_rappel").into(),
            shortcuts: Vec::new(),
        }],
        ..SessionOptions::default()
    })
    .unwrap();
    // Start rappel hidden; GNOME's dialog asks to add its shortcut, and
    // takes the focus.
    let mut rappel = session
        .spawn_with_env(
            "rappel",
            env!("CARGO_BIN_EXE_rappel"),
            ["--hidden"],
            [
                ("VK_DRIVER_FILES", lavapipe()),
                ("SHELL", sample()),
                ("RAPPEL_LOG", "info".into()),
            ],
        )
        .unwrap();
    session
        .wait_for("GNOME's dialog to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            focused(session, SHORTCUTS_DIALOG)
        })
        .unwrap();
    // Escape cancels the dialog, and rappel warns that only `rappel toggle`
    // is left.
    session.press_key(KEY_ESC).unwrap();
    session
        .wait_for("rappel to warn", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "refused the hotkey").then_some(()))
        })
        .unwrap();
    assert!(logged(session.dir(), "`rappel toggle`"));
    assert!(!logged(session.dir(), BOUND));
    // rappel still runs, and `rappel toggle` shows the band with the focus.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    session
        .wait_for("rappel to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            focused(session, APP_ID)
        })
        .unwrap();
}

// Exercises the hotkey after the desktop portal stops.
// Simulates a portal that stops while rappel runs hidden, as a crash
// would: rappel warns that only `rappel toggle` is left, keeps running,
// and `rappel toggle` still shows the band.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_running_when_the_portal_stops() {
    logs();
    let mut session = session(1);
    // Start rappel hidden, and wait until its hotkey is bound.
    let mut rappel = session
        .spawn_with_env(
            "rappel",
            env!("CARGO_BIN_EXE_rappel"),
            ["--hidden"],
            [
                ("VK_DRIVER_FILES", lavapipe()),
                ("SHELL", sample()),
                ("RAPPEL_LOG", "info".into()),
            ],
        )
        .unwrap();
    session
        .wait_for("the hotkey to be bound", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), BOUND).then_some(()))
        })
        .unwrap();
    // Stop the portal; rappel warns that only `rappel toggle` is left.
    session.stop_service(PORTAL).unwrap();
    session
        .wait_for("rappel to warn", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "the desktop portal stopped").then_some(()))
        })
        .unwrap();
    assert!(logged(session.dir(), "`rappel toggle`"));
    // rappel still runs, and `rappel toggle` shows the band with the focus.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    session
        .wait_for("rappel to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            focused(session, APP_ID)
        })
        .unwrap();
}

// Exercises a stop of the desktop portal before it answers.
// Simulates the first start of rappel, for which GNOME asks in a dialog
// to add the F12 shortcut, and a portal that stops while the dialog
// shows: rappel warns that only `rappel toggle` is left instead of
// waiting for an answer that never comes, keeps running, and
// `rappel toggle` still shows the band.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_running_when_the_portal_stops_before_it_answers() {
    logs();
    // Start a session in which GNOME has stored no shortcut for rappel.
    let mut session = Session::start(SessionOptions {
        apps: vec![App {
            id: APP_ID.to_owned(),
            exec: env!("CARGO_BIN_EXE_rappel").into(),
            shortcuts: Vec::new(),
        }],
        ..SessionOptions::default()
    })
    .unwrap();
    // Start rappel hidden; GNOME's dialog asks to add its shortcut.
    let mut rappel = session
        .spawn_with_env(
            "rappel",
            env!("CARGO_BIN_EXE_rappel"),
            ["--hidden"],
            [
                ("VK_DRIVER_FILES", lavapipe()),
                ("SHELL", sample()),
                ("RAPPEL_LOG", "info".into()),
            ],
        )
        .unwrap();
    session
        .wait_for("GNOME's dialog to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            focused(session, SHORTCUTS_DIALOG)
        })
        .unwrap();
    // Stop the portal while the dialog shows; rappel warns that only
    // `rappel toggle` is left.
    session.stop_service(PORTAL).unwrap();
    session
        .wait_for("rappel to warn", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "the desktop portal stopped").then_some(()))
        })
        .unwrap();
    assert!(logged(session.dir(), "`rappel toggle`"));
    assert!(!logged(session.dir(), BOUND));
    // rappel still runs, and `rappel toggle` shows the band with the focus.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    session
        .wait_for("rappel to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            focused(session, APP_ID)
        })
        .unwrap();
}
