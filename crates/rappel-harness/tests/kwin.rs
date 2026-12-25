mod common;

use std::fs;

use common::logs;
use rappel_harness::{
    Desktop, Session, SessionOptions, Window, errors::kind::UNSUPPORTED, reference::APP_ID,
};

const FIRST_COLOR: [u8; 4] = [0x20, 0x60, 0xc0, 0xff];
const SECOND_COLOR: [u8; 4] = [0xe0, 0xa0, 0x20, 0xff];
const KEY_A: u32 = 30;
const KEY_D: u32 = 32;
const PORTAL: &str = "org.freedesktop.portal.Desktop";

fn session(options: SessionOptions) -> Option<Session> {
    if !Desktop::Kwin.is_installed() {
        eprintln!("skipped: kwin_wayland is not on the PATH");
        return None;
    }
    let desktop = Desktop::Kwin;
    Some(Session::start(SessionOptions { desktop, ..options }).unwrap())
}

fn focused(session: &mut Session, before: Option<&Window>) -> Window {
    session
        .wait_for("the reference client to get the focus", |session| {
            Ok(session.windows()?.into_iter().find(|window| {
                window.app_id == APP_ID
                    && window.focused
                    && before.is_none_or(|before| window.id != before.id)
            }))
        })
        .unwrap()
}

// Exercises the start and the stop of an isolated headless KWin.
// Simulates a test that needs an empty desktop with two outputs of a known
// size.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn starts_and_stops_an_isolated_kwin() {
    logs();
    let Some(session) = session(SessionOptions {
        width: 1024,
        height: 768,
        monitors: 2,
        ..SessionOptions::default()
    }) else {
        return;
    };
    let dir = session.dir().to_owned();
    // KWin lays the outputs out side by side and shows no window.
    let outputs: Vec<[i32; 4]> = session
        .eval(
            "workspace.screens.map(screen => {
                const r = screen.geometry;
                return [r.x, r.y, r.width, r.height];
            })",
        )
        .unwrap();
    assert_eq!(outputs, [[0, 0, 1024, 768], [1024, 0, 1024, 768]]);
    assert_eq!(session.windows().unwrap(), []);
    // A frame shows the first output.
    let frame = session.frame().unwrap();
    assert_eq!((frame.width, frame.height), (1024, 768));
    // What only GNOME Shell offers says so.
    let error = session
        .set_flag("org.gnome.desktop.interface", "enable-animations", true)
        .unwrap_err();
    assert_eq!(error.kind(), UNSUPPORTED);
    assert_eq!(session.shell_version().unwrap_err().kind(), UNSUPPORTED);
    let token = session.activation_token(APP_ID);
    assert_eq!(token.unwrap_err().kind(), UNSUPPORTED);
    // Stopping the session removes its directory.
    drop(session);
    assert!(!dir.exists());
}

// Exercises the scripts that a test runs in KWin.
// Simulates a script with statements before its value, one that throws and
// one that no JavaScript engine can parse.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn evaluates_scripts_in_kwin() {
    logs();
    let Some(session) = session(SessionOptions::default()) else {
        return;
    };
    // The value of the last statement comes back, quotes included.
    let value: String = session.eval("const a = 'it\\'s'; a + ' \"1\"'").unwrap();
    assert_eq!(value, "it's \"1\"");
    // Errors come back as errors, at once.
    assert!(session.eval::<i32>("missing.field").is_err());
    assert!(session.eval::<i32>("(").is_err());
}

// Exercises more scripts than the bus allows calls without a reply, which
// is 128 for each connection.
// Simulates a test that polls KWin for long.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn evaluates_many_scripts_in_kwin() {
    logs();
    let Some(session) = session(SessionOptions::default()) else {
        return;
    };
    for i in 0..300 {
        assert_eq!(session.eval::<i32>(&format!("{i} + 1")).unwrap(), i + 1);
    }
}

// Exercises the windows, the input and the screenshots of a KWin session.
// Simulates a user who presses a key in the reference client, which changes
// its color, opens a second one, clicks the first, and ends it with the D
// key.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn drives_the_reference_client_on_kwin() {
    logs();
    let Some(mut session) = session(SessionOptions::default()) else {
        return;
    };
    let start = |session: &Session, name: &str| {
        session
            .spawn(name, env!("CARGO_BIN_EXE_reference"), [""; 0])
            .unwrap()
    };
    let mut client = start(&session, "first");
    // KWin gives the new window the focus, and it shows its first color.
    let first = focused(&mut session, None);
    let center = (first.x + first.width / 2, first.y + first.height / 2);
    let wait_color = |session: &mut Session, color: [u8; 4]| {
        session
            .wait_for("the reference client on screen", |session| {
                let frame = session.frame()?;
                let shown = frame.pixel(center.0 as u32, center.1 as u32);
                Ok((shown == color).then_some(()))
            })
            .unwrap();
    };
    wait_color(&mut session, FIRST_COLOR);
    // A key changes the color.
    session.press_key(KEY_A).unwrap();
    wait_color(&mut session, SECOND_COLOR);
    // A second client takes the focus, and moves off the first one.
    let _second = start(&session, "second");
    let second = focused(&mut session, Some(&first));
    session
        .eval::<()>(
            "workspace.activeWindow.frameGeometry = {x: 0, y: 0, width: 320, height: 240}; null",
        )
        .unwrap();
    wait_color(&mut session, SECOND_COLOR);
    // A click on the first one gives it the focus back.
    session
        .click(f64::from(center.0), f64::from(center.1))
        .unwrap();
    assert_eq!(focused(&mut session, Some(&second)).id, first.id);
    // The D key ends it.
    session.press_key(KEY_D).unwrap();
    session
        .wait_for("the reference client to end", |_| {
            Ok(client.has_exited().then_some(()))
        })
        .unwrap();
}

// Exercises the desktop portals of a KWin session.
// Simulates a client that reads the color scheme, which the backend of KDE
// provides, and which the session bus starts on demand.
#[test]
#[ignore = "starts KWin; cargo xtask harness runs it"]
fn starts_the_portals_of_kde() {
    logs();
    let Some(mut session) = session(SessionOptions::default()) else {
        return;
    };
    let mut client = session
        .spawn(
            "busctl",
            "busctl",
            [
                "--user",
                "call",
                PORTAL,
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.Settings",
                "ReadAll",
                "as",
                "1",
                "org.freedesktop.appearance",
            ],
        )
        .unwrap();
    let status = session
        .wait_for("busctl to read the portal", |_| Ok(client.exit_status()))
        .unwrap();
    // The portal answers with the settings of the appearance, with the
    // animations of the session off.
    let written = fs::read_to_string(session.dir().join("log/busctl")).unwrap();
    assert!(status.success(), "{written}");
    assert!(written.contains("\"color-scheme\" u "), "{written}");
    assert!(written.contains("\"reduced-motion\" u 1"), "{written}");
}
