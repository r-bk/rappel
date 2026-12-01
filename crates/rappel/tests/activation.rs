mod common;

use std::{ffi::OsString, fs, path::Path, process::ExitStatus};

use common::{
    APP_ID, default_band, focused, foreground, lavapipe, logs, rappel_window, rgb, run, sample,
    session,
};
use rappel_harness::Session;

const SERVICE_FILE: &str = "data/dbus-1/io.rbk.rappel.service";

fn install_service(session: &Session) {
    let text =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(SERVICE_FILE)).unwrap();
    let binary = env!("CARGO_BIN_EXE_rappel");
    let text: String = text
        .lines()
        .map(|line| match line.strip_prefix("Exec=") {
            Some(command) => {
                let args = command.find(' ').map_or("", |at| &command[at..]);
                format!("Exec={binary}{args}\n")
            }
            None => format!("{line}\n"),
        })
        .collect();
    let dir = session.dir().join("data/dbus-1/services");
    fs::write(dir.join("io.rbk.rappel.service"), text).unwrap();
}

fn pass_env(session: &mut Session) {
    let mut args: Vec<OsString> = [
        "--user",
        "call",
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "UpdateActivationEnvironment",
        "a{ss}",
        "3",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    args.extend([
        "VK_DRIVER_FILES".into(),
        lavapipe(),
        "SHELL".into(),
        sample(),
        "RAPPEL_LOG".into(),
        "info".into(),
    ]);
    let mut call = session.spawn("environment", "busctl", args).unwrap();
    let status = session
        .wait_for("the activation environment", |_| Ok(call.exit_status()))
        .unwrap();
    assert!(status.success());
}

fn call(session: &mut Session, name: &str, args: &[&str]) -> ExitStatus {
    let mut call = session
        .spawn(
            name,
            "busctl",
            [
                "--user",
                "call",
                APP_ID,
                "/io/rbk/rappel",
                "org.freedesktop.Application",
            ]
            .iter()
            .chain(args),
        )
        .unwrap();
    session.wait_for(name, |_| Ok(call.exit_status())).unwrap()
}

fn log(session: &Session, name: &str) -> String {
    fs::read_to_string(session.dir().join("log").join(name)).unwrap()
}

fn wait_shown(session: &mut Session) {
    let [x, y, ..] = default_band(session);
    let block = ((x + 3) as u32, (y + 3) as u32);
    session
        .wait_for("the band to show", |session| {
            let focused = focused(session, APP_ID)?.is_some();
            let shown = rgb(session.frame()?.pixel(block.0, block.1));
            Ok((focused && shown == foreground()).then_some(()))
        })
        .unwrap();
}

fn wait_hidden(session: &mut Session) {
    session
        .wait_for("the band to hide", |session| {
            Ok(rappel_window(session)?.is_none().then_some(()))
        })
        .unwrap();
}

// Exercises D-Bus activation through rappel's service file.
// Simulates a session in which no rappel runs yet, and in which rappel quit
// and then rappel toggle call the name: quit starts nothing, and toggle has
// the bus start rappel, which shows the band with the focus. Then rappel
// quit ends it, and rappel show, which the desktop file runs, has the bus
// start rappel again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_through_the_bus_when_none_runs() {
    logs();
    let mut session = session(1);
    install_service(&session);
    pass_env(&mut session);
    // rappel quit finds no rappel, and the bus starts none.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    assert!(log(&session, "quit").contains("no rappel runs"));
    assert!(!log(&session, "session-bus").contains("rappel owns its name"));
    // rappel toggle has the bus start rappel, which shows the band.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    wait_shown(&mut session);
    // The rappel that the bus started runs the band; the toggle only
    // forwarded its command.
    assert!(log(&session, "session-bus").contains("rappel owns its name"));
    assert!(!log(&session, "toggle").contains("rappel owns its name"));
    // rappel quit ends that rappel, and rappel show has the bus start
    // another, which shows the band.
    assert!(run(&mut session, "quit-2", &["quit"], None).success());
    session
        .wait_for("rappel to give up its name", |session| {
            Ok(log(session, "session-bus")
                .contains("rappel gave up its name")
                .then_some(()))
        })
        .unwrap();
    wait_hidden(&mut session);
    assert!(run(&mut session, "show", &["show"], None).success());
    wait_shown(&mut session);
}

// Exercises Activate of org.freedesktop.Application while no rappel runs.
// Simulates GIO launching rappel from the app grid through its
// DBusActivatable desktop file, with the token of the launch.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_with_the_focus_when_a_launcher_activates_it() {
    logs();
    let mut session = session(1);
    install_service(&session);
    pass_env(&mut session);
    // Activate with the token starts rappel, which shows the band with the
    // focus.
    let token = session.activation_token(APP_ID).unwrap();
    let args = ["Activate", "a{sv}", "1", "activation-token", "s", &token];
    assert!(call(&mut session, "activate", &args).success());
    wait_shown(&mut session);
}

// Exercises the actions of the desktop file.
// Simulates GNOME Shell or Ubuntu Dock running the toggle and quit actions
// through ActivateAction, the first while no rappel runs, and a caller
// asking for an action that rappel lacks.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn runs_the_actions_of_the_desktop_file() {
    logs();
    let mut session = session(1);
    install_service(&session);
    pass_env(&mut session);
    let action = |name| ["ActivateAction", "sava{sv}", name, "0", "0"];
    // toggle has the bus start rappel, which shows the band.
    assert!(call(&mut session, "toggle-1", &action("toggle")).success());
    wait_shown(&mut session);
    // toggle again hides the band, which has the focus.
    assert!(call(&mut session, "toggle-2", &action("toggle")).success());
    wait_hidden(&mut session);
    // An action that rappel lacks fails.
    assert!(!call(&mut session, "lacking", &action("new-window")).success());
    assert!(log(&session, "lacking").contains("rappel has no action new-window"));
    // quit ends rappel, so that rappel quit then finds none.
    assert!(call(&mut session, "quit", &action("quit")).success());
    session
        .wait_for("rappel to give up its name", |session| {
            Ok(log(session, "session-bus")
                .contains("rappel gave up its name")
                .then_some(()))
        })
        .unwrap();
    assert!(run(&mut session, "after", &["quit"], None).success());
    assert!(log(&session, "after").contains("no rappel runs"));
}
