mod common;

use common::{APP_ID, close, configure, default_band, focused, logged, logs, rgb, session, start};
use rappel_harness::{Session, Window};

const KEY_F12: u32 = 88;
const PLACED: &str = "the window is on a monitor";
const NO_MONITOR: &str = "rappel finds no monitor with this name";
const ELSEWHERE: &str = "the compositor put the window on another monitor";

fn placement(session: &Session, window: &Window) -> (i32, bool, bool) {
    session
        .eval(&format!(
            "const w = global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() == {});
            [w.get_monitor(), w.is_maximized(), w.is_fullscreen()]",
            window.id
        ))
        .unwrap()
}

// Exercises what shows around the band on a monitor that rappel names.
// Simulates a desktop with one monitor, which config.kdl names: a window
// that stayed fullscreen there would show black around the band.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_desktop_around_the_band_on_the_named_monitor() {
    logs();
    let mut session = session(1);
    // Take the color of the desktop below the band, which is not black.
    let [x, y, width, height] = default_band(&session);
    let below = ((x + width / 2) as u32, (y + height + 20) as u32);
    let desktop = rgb(session.frame().unwrap().pixel(below.0, below.1));
    assert!(!close(desktop, [0, 0, 0]), "the desktop is black");
    // Start rappel on that monitor, and wait until the band shows.
    configure(
        &session,
        "appearance {\n    placement monitor=\"Meta-0\"\n}\n",
    );
    let inside = ((x + width / 2) as u32, (y + height - 20) as u32);
    let before = rgb(session.frame().unwrap().pixel(inside.0, inside.1));
    let mut rappel = start(&mut session, &[]);
    session
        .wait_for("the band to show", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let shown = rgb(session.frame()?.pixel(inside.0, inside.1));
            Ok((!close(shown, before)).then_some(()))
        })
        .unwrap();
    // The desktop still shows below the band.
    let shown = rgb(session.frame().unwrap().pixel(below.0, below.1));
    assert!(
        close(shown, desktop),
        "{shown:?} shows in place of {desktop:?}"
    );
}

// Exercises placing the band on a monitor that rappel names.
// Simulates a desktop with two monitors and the pointer on the first one,
// where config.kdl names the second one.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_band_on_the_named_monitor() {
    logs();
    let mut session = session(2);
    // Start rappel on the second monitor.
    configure(
        &session,
        "appearance {\n    placement monitor=\"Meta-1\"\n}\n",
    );
    let mut rappel = start(&mut session, &[]);
    let window = focused(&session, APP_ID).unwrap().unwrap();
    // The window is maximized on that monitor, and not fullscreen.
    assert_eq!(placement(&session, &window), (1, true, false));
    // rappel sees which monitor its window is on, and warns of nothing.
    session
        .wait_for("rappel to see its monitor", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), PLACED).then_some(()))
        })
        .unwrap();
    assert!(!logged(session.dir(), NO_MONITOR));
    assert!(!logged(session.dir(), ELSEWHERE));
}

// Exercises the monitor that the compositor picks without a monitor
// setting.
// Simulates the same desktop and rappel started without a config file,
// which shows that the test above does not pass by chance.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_band_on_the_monitor_under_the_pointer() {
    logs();
    let mut session = session(2);
    // Start rappel without naming a monitor.
    let _rappel = start(&mut session, &[]);
    let window = focused(&session, APP_ID).unwrap().unwrap();
    // The window is maximized on the first monitor, under the pointer.
    assert_eq!(placement(&session, &window), (0, true, false));
}

// Exercises a monitor name that matches no monitor.
// Simulates a monitor that is unplugged, or mistyped in config.kdl.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn places_the_band_as_with_auto_without_the_named_monitor() {
    logs();
    let mut session = session(2);
    // Start rappel with a monitor that the desktop does not have.
    configure(
        &session,
        "appearance {\n    placement monitor=\"Meta-9\"\n}\n",
    );
    let mut rappel = start(&mut session, &[]);
    let window = focused(&session, APP_ID).unwrap().unwrap();
    // The window is maximized on the monitor under the pointer. Once rappel
    // sees which monitor that is, it has warned that it found no monitor
    // with the name, and of nothing else.
    assert_eq!(placement(&session, &window), (0, true, false));
    session
        .wait_for("rappel to see its monitor", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), PLACED).then_some(()))
        })
        .unwrap();
    assert!(logged(session.dir(), NO_MONITOR));
    assert!(!logged(session.dir(), ELSEWHERE));
}

// Exercises the named monitor when rappel recreates its window on a show.
// Simulates a user who hides and shows the band with F12: the new window
// goes to the named monitor again, and not to the one under the pointer.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn remaps_the_band_on_the_named_monitor() {
    logs();
    let mut session = session(2);
    // Start rappel on the second monitor, and wait until its hotkey is
    // bound and it knows the monitor of its window, which it learns with
    // the focus.
    configure(
        &session,
        "appearance {\n    placement {\n        monitor \"Meta-1\"\n    }\n}\n",
    );
    let mut rappel = start(&mut session, &[]);
    session
        .wait_for("the hotkey to be bound", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let bound = logged(session.dir(), "the hotkey is bound");
            let placed = logged(session.dir(), PLACED);
            Ok((bound && placed).then_some(()))
        })
        .unwrap();
    let first = focused(&session, APP_ID).unwrap().unwrap();
    // F12 hides the band and destroys the window.
    session.press_key(KEY_F12).unwrap();
    session
        .wait_for("the window to go", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let windows = session.windows()?;
            Ok((!windows.iter().any(|window| window.app_id == APP_ID)).then_some(()))
        })
        .unwrap();
    // F12 again shows the band in a new window, maximized on the second
    // monitor.
    session.press_key(KEY_F12).unwrap();
    let second = session
        .wait_for("the new window to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.filter(|window| window.id != first.id))
        })
        .unwrap();
    assert_eq!(placement(&session, &second), (1, true, false));
}
