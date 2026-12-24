mod common;

use std::{thread, time::Duration};

use common::logs;
use rappel_harness::{Area, Session, SessionOptions, first_change, monotonic, reference::APP_ID};

const FIRST_COLOR: [u8; 4] = [0x20, 0x60, 0xc0, 0xff];
const SECOND_COLOR: [u8; 4] = [0xe0, 0xa0, 0x20, 0xff];
const KEY_A: u32 = 30;
const KEY_D: u32 = 32;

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

// Exercises keyboard input through RemoteDesktop.
// Simulates a key typed into the focused reference client.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn types_into_the_reference_client() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start the reference client and wait until it has the focus.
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
    let center = (
        (window.x + window.width / 2) as u32,
        (window.y + window.height / 2) as u32,
    );
    // Press the A key.
    session.press_key(KEY_A).unwrap();
    // The client switches to its second color.
    session
        .wait_for("the reference client to change its color", |session| {
            let frame = session.frame()?;
            Ok((frame.pixel(center.0, center.1) == SECOND_COLOR).then_some(()))
        })
        .unwrap();
}

// Exercises the end of the reference client.
// Simulates a press of D in the focused reference client, which ends it
// as Ctrl+D ends cat in a terminal.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn ends_the_reference_client_with_d() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start the reference client and wait until it has the focus.
    let mut client = session
        .spawn("reference", env!("CARGO_BIN_EXE_reference"), [""; 0])
        .unwrap();
    session
        .wait_for("the reference client to get the focus", |session| {
            Ok(session
                .windows()?
                .into_iter()
                .find(|window| window.app_id == APP_ID && window.focused))
        })
        .unwrap();
    // Press the D key.
    session.press_key(KEY_D).unwrap();
    // The client ends, and its window leaves the list of windows.
    session
        .wait_for("the reference client to end", |session| {
            let gone = !session
                .windows()?
                .iter()
                .any(|window| window.app_id == APP_ID);
            Ok((client.has_exited() && gone).then_some(()))
        })
        .unwrap();
}

// Exercises recording an area of the screen.
// Simulates recording the middle of the reference client's window while a
// key typed into it changes its color.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn records_the_reference_client() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start the reference client and wait until it shows its first color.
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
    let center = (
        (window.x + window.width / 2) as u32,
        (window.y + window.height / 2) as u32,
    );
    session
        .wait_for("the reference client on screen", |session| {
            let frame = session.frame()?;
            Ok((frame.pixel(center.0, center.1) == FIRST_COLOR).then_some(()))
        })
        .unwrap();
    // Record 16x16 pixels around the middle of the window.
    let area = Area {
        x: center.0 - 8,
        y: center.1 - 8,
        width: 16,
        height: 16,
    };
    let recording = session.record(area).unwrap();
    // Press the A key, and wait until the recording shows the client's
    // second color. No other screen cast starts meanwhile, because a new
    // one makes Mutter paint the whole screen again.
    session.press_key(KEY_A).unwrap();
    recording
        .wait_for("the reference client to change its color", |frame| {
            frame.pixel(8, 8) == SECOND_COLOR
        })
        .unwrap();
    // The recording holds frames of the area alone, in the order they were
    // shown, from the first color to the second.
    let frames = recording.stop().unwrap();
    assert!(
        frames
            .iter()
            .all(|frame| (frame.width, frame.height) == (16, 16))
    );
    assert!(frames.windows(2).all(|pair| pair[0].pts < pair[1].pts));
    assert_eq!(frames.first().unwrap().pixel(8, 8), FIRST_COLOR);
    assert_eq!(frames.last().unwrap().pixel(8, 8), SECOND_COLOR);
}

// Exercises the latency of a key, from RemoteDesktop to the screen.
// Simulates a key typed into the reference client while the harness
// records the middle of its window: Mutter copies the first frame that
// shows the key after the key was sent, on the same clock, within a second.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn measures_the_latency_of_a_key() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start the reference client and wait until it shows its first color.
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
    let center = (
        (window.x + window.width / 2) as u32,
        (window.y + window.height / 2) as u32,
    );
    session
        .wait_for("the reference client on screen", |session| {
            let frame = session.frame()?;
            Ok((frame.pixel(center.0, center.1) == FIRST_COLOR).then_some(()))
        })
        .unwrap();
    // Record 16x16 pixels around the middle of the window.
    let recording = session
        .record(Area {
            x: center.0 - 8,
            y: center.1 - 8,
            width: 16,
            height: 16,
        })
        .unwrap();
    // Stamp the A key and send it, and wait until the recording shows the
    // client's second color.
    let sent = monotonic();
    session.press_key(KEY_A).unwrap();
    recording
        .wait_for("the reference client to change its color", |frame| {
            frame.pixel(8, 8) == SECOND_COLOR
        })
        .unwrap();
    // The first frame that changed after the stamp shows the second color,
    // and Mutter copied it less than a second after the stamp.
    let frames = recording.stop().unwrap();
    let shown = first_change(&frames, sent).unwrap();
    assert_eq!(shown.pixel(8, 8), SECOND_COLOR);
    let latency = shown.pts - sent;
    assert!((0..1_000_000_000).contains(&latency), "{latency} ns");
}

// Exercises pointer input through RemoteDesktop.
// Simulates a click on a window that does not have the focus.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn focuses_a_window_on_click() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start two reference clients, one after the other, so that the second
    // one has the focus.
    let _first = session
        .spawn("reference-1", env!("CARGO_BIN_EXE_reference"), [""; 0])
        .unwrap();
    let first = session
        .wait_for("the first client to get the focus", |session| {
            Ok(session.windows()?.into_iter().find(|window| window.focused))
        })
        .unwrap();
    let _second = session
        .spawn("reference-2", env!("CARGO_BIN_EXE_reference"), [""; 0])
        .unwrap();
    let second = session
        .wait_for("the second client to get the focus", |session| {
            Ok(session
                .windows()?
                .into_iter()
                .find(|window| window.id != first.id && window.focused))
        })
        .unwrap();
    // Click on a point of the first window that the second one does not
    // cover.
    let point = [(10, 10), (310, 10), (10, 230), (310, 230)]
        .into_iter()
        .map(|(x, y)| (first.x + x, first.y + y))
        .find(|&(x, y)| {
            x < second.x
                || x >= second.x + second.width
                || y < second.y
                || y >= second.y + second.height
        })
        .expect("the second window covers the first");
    session
        .click(f64::from(point.0), f64::from(point.1))
        .unwrap();
    // The first window gets the focus.
    session
        .wait_for("the first client to get the focus back", |session| {
            let windows = session.windows()?;
            Ok(windows
                .iter()
                .any(|window| window.id == first.id && window.focused)
                .then_some(()))
        })
        .unwrap();
}

// Exercises the state of windows that the session reports.
// Simulates a window that the shell minimizes, as a user does from the
// window menu.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn reports_minimized_windows() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Start the reference client; while shown, it is not minimized.
    let mut client = session
        .spawn("reference", env!("CARGO_BIN_EXE_reference"), [""; 0])
        .unwrap();
    let window = session
        .wait_for("the reference client to get the focus", |session| {
            assert!(!client.has_exited(), "the reference client exited");
            let windows = session.windows()?;
            Ok(windows
                .into_iter()
                .find(|window| window.app_id == APP_ID && window.focused))
        })
        .unwrap();
    assert!(!window.minimized);
    // Minimize it through the shell; the session reports it minimized.
    session
        .eval::<bool>(&format!(
            "global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() == {}).minimize(); true",
            window.id
        ))
        .unwrap();
    session
        .wait_for("the window to be minimized", |session| {
            Ok(session
                .windows()?
                .into_iter()
                .find(|found| found.id == window.id && found.minimized))
        })
        .unwrap();
}

// Exercises the animation of the reference client.
// Simulates the reference client started with --animate, which draws its
// other color whenever the compositor asks for a frame, recorded for half a
// second. Skipped before GNOME Shell 51, since an older one leaves frames
// out of its recordings.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn animates_the_reference_client() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    if session.shell_version().unwrap() < 51 {
        eprintln!("skipped: the recordings of this GNOME Shell leave frames out");
        return;
    }
    // Start the reference client with --animate and wait until it has the
    // focus.
    let _client = session
        .spawn("reference", env!("CARGO_BIN_EXE_reference"), ["--animate"])
        .unwrap();
    let window = session
        .wait_for("the reference client to get the focus", |session| {
            Ok(session
                .windows()?
                .into_iter()
                .find(|window| window.app_id == APP_ID && window.focused))
        })
        .unwrap();
    // Record 16x16 pixels around the middle of the window for half a
    // second.
    let area = Area {
        x: (window.x + window.width / 2) as u32 - 8,
        y: (window.y + window.height / 2) as u32 - 8,
        width: 16,
        height: 16,
    };
    let recording = session.record(area).unwrap();
    thread::sleep(Duration::from_millis(500));
    let frames = recording.stop().unwrap();
    // The recording holds every frame of the 60 Hz monitor, each within
    // 25 ms of the one before, and the colors alternate from one frame to
    // the next, so the client drew one for every refresh.
    let colors: Vec<_> = frames.iter().map(|frame| frame.pixel(8, 8)).collect();
    assert!(frames.len() >= 25, "{} frames", frames.len());
    assert!(
        frames
            .windows(2)
            .all(|pair| pair[1].pts - pair[0].pts < 25_000_000)
    );
    assert!(
        colors.windows(2).all(|pair| pair[0] != pair[1]),
        "{colors:?}"
    );
    assert!(
        colors
            .iter()
            .all(|&color| color == FIRST_COLOR || color == SECOND_COLOR)
    );
}
