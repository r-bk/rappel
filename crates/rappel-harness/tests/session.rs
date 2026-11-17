mod common;

use std::{fs, path::Path};

use common::logs;
use rappel_harness::{App, Session, SessionOptions};

const PORTAL: &str = "org.freedesktop.portal.Desktop";

fn processes_of(dir: &Path) -> usize {
    let marker = format!("XDG_RUNTIME_DIR={}", dir.join("run").display()).into_bytes();
    fs::read_dir("/proc")
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            fs::read(entry.path().join("environ"))
                .is_ok_and(|environ| environ.split(|&byte| byte == 0).any(|var| var == marker))
        })
        .count()
}

// Exercises the start and the stop of an isolated headless GNOME Shell.
// Simulates a test that needs an empty desktop of a known size.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_and_stops_an_isolated_shell() {
    logs();
    // Start a session with one 1024x768 monitor.
    let session = Session::start(SessionOptions {
        width: 1024,
        height: 768,
        ..SessionOptions::default()
    })
    .unwrap();
    let dir = session.dir().to_owned();
    // The work area already leaves out the top bar, whose strut GNOME Shell
    // applies only at a redraw after its start-up.
    let [top, bar]: [i32; 2] = session
        .eval(
            "const p = Main.layoutManager.panelBox;
            [Main.layoutManager.getWorkAreaForMonitor(0).y, p.y + p.height]",
        )
        .unwrap();
    assert!(bar > 0);
    assert_eq!(top, bar);
    // The shell has that monitor, has left the overview and shows no window.
    let monitors: Vec<[i32; 4]> = session
        .eval(
            "[...Array(global.display.get_n_monitors()).keys()].map(i => {
                const r = global.display.get_monitor_geometry(i);
                return [r.x, r.y, r.width, r.height];
            })",
        )
        .unwrap();
    assert_eq!(monitors, [[0, 0, 1024, 768]]);
    assert!(!session.eval::<bool>("Main.overview.visible").unwrap());
    assert!(session.windows().unwrap().is_empty());
    // Stopping the session ends every process of the session and removes
    // its directory.
    assert!(processes_of(&dir) > 0);
    drop(session);
    assert_eq!(processes_of(&dir), 0);
    assert!(!dir.exists());
}

// Exercises a session with more than one monitor.
// Simulates a desktop with two monitors side by side, on which a test
// places a window on a monitor that it names.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_a_shell_with_two_monitors() {
    logs();
    // Start a session with two 1024x768 monitors.
    let session = Session::start(SessionOptions {
        width: 1024,
        height: 768,
        monitors: 2,
        ..SessionOptions::default()
    })
    .unwrap();
    // The shell lays them out side by side, the first one primary.
    let monitors: Vec<[i32; 4]> = session
        .eval(
            "[...Array(global.display.get_n_monitors()).keys()].map(i => {
                const r = global.display.get_monitor_geometry(i);
                return [r.x, r.y, r.width, r.height];
            })",
        )
        .unwrap();
    assert_eq!(monitors, [[0, 0, 1024, 768], [1024, 0, 1024, 768]]);
    assert_eq!(
        session
            .eval::<i32>("global.display.get_primary_monitor()")
            .unwrap(),
        0
    );
    // Their connectors are named Meta-0 and Meta-1, in that order.
    let connectors: Vec<i32> = session
        .eval(
            "const m = global.backend.get_monitor_manager();
            ['Meta-0', 'Meta-1'].map(c => m.get_monitor_for_connector(c))",
        )
        .unwrap();
    assert_eq!(connectors, [0, 1]);
}

// Exercises the environment of a client.
// Simulates a test that runs a client with a variable of its own, next to
// the variables of the session, as a test picks a GPU driver.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn passes_environment_variables_to_clients() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    let out = session.dir().join("env");
    // Run a shell that writes the given variable and the session's Wayland
    // display to a file.
    let mut client = session
        .spawn_with_env(
            "env",
            "/bin/sh",
            [
                "-c".as_ref(),
                "printf '%s %s' \"$RAPPEL_TEST\" \"$WAYLAND_DISPLAY\" > \"$1\"".as_ref(),
                "sh".as_ref(),
                out.as_os_str(),
            ],
            [("RAPPEL_TEST", "given".into())],
        )
        .unwrap();
    // The file holds both.
    let written = session
        .wait_for("the client to write the file", |_| {
            Ok(client
                .has_exited()
                .then(|| fs::read_to_string(&out).ok())
                .flatten())
        })
        .unwrap();
    assert_eq!(written, "given wayland-harness");
}

// Exercises the activation tokens of a session.
// Simulates a launch from the dock, which hands the program a token of
// GNOME Shell: Mutter keeps each token as a startup sequence, and every
// launch gets a new one.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn makes_activation_tokens() {
    logs();
    let session = Session::start(SessionOptions {
        apps: vec![App {
            id: "io.rbk.harness".to_owned(),
            exec: "/bin/true".into(),
            shortcuts: Vec::new(),
        }],
        ..SessionOptions::default()
    })
    .unwrap();
    // Make two tokens for the app.
    let first = session.activation_token("io.rbk.harness").unwrap();
    let second = session.activation_token("io.rbk.harness").unwrap();
    assert!(!first.is_empty());
    assert_ne!(first, second);
    // Mutter lists both among its startup sequences.
    let sequences: Vec<String> = session
        .eval(
            "Shell.WindowTracker.get_default().get_startup_sequences()
                .map(sequence => sequence.get_id())",
        )
        .unwrap();
    assert!(sequences.contains(&first), "{sequences:?}");
    assert!(sequences.contains(&second), "{sequences:?}");
}

// Exercises the desktop portals of a session.
// Simulates a client that reads the GlobalShortcuts portal, which the
// session bus starts on demand, and which GNOME's backend provides only
// when it reaches the shell.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_the_desktop_portals() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Read the version of the GlobalShortcuts portal with busctl.
    let written = portal_version(&mut session, "busctl");
    // The portal answers with its version, an unsigned integer.
    assert!(written.starts_with("u "), "{written}");
}

// Exercises stopping a service of the session bus.
// Simulates a desktop portal that stops while the session runs, and a
// client that calls it afterwards, which has the session bus start it
// again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_a_stopped_portal_again() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // A call starts the portal.
    let written = portal_version(&mut session, "busctl");
    assert!(written.starts_with("u "), "{written}");
    // Stop the portal, which leaves its name without an owner.
    session.stop_service(PORTAL).unwrap();
    // The next call starts a new portal, which answers.
    let written = portal_version(&mut session, "busctl-again");
    assert!(written.starts_with("u "), "{written}");
}

fn portal_version(session: &mut Session, name: &str) -> String {
    let mut client = session
        .spawn(
            name,
            "busctl",
            [
                "--user",
                "get-property",
                PORTAL,
                "/org/freedesktop/portal/desktop",
                "org.freedesktop.portal.GlobalShortcuts",
                "version",
            ],
        )
        .unwrap();
    let out = session.dir().join("log").join(name);
    session
        .wait_for("busctl to read the portal", |_| {
            Ok(client
                .has_exited()
                .then(|| fs::read_to_string(&out).ok())
                .flatten())
        })
        .unwrap()
}

// Exercises the StatusNotifierWatcher that a session offers to tests.
// Simulates the AppIndicator extension of Ubuntu, which owns the watcher's
// name, and a client that registers an item by its object path, as
// libappindicator does.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn acts_as_the_status_notifier_watcher() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    let watcher = session.start_watcher().unwrap();
    assert!(watcher.items().is_empty());
    // busctl registers an item by its path, which the watcher takes with
    // the bus name of the caller.
    let mut client = session
        .spawn(
            "register",
            "busctl",
            [
                "--user",
                "call",
                "org.kde.StatusNotifierWatcher",
                "/StatusNotifierWatcher",
                "org.kde.StatusNotifierWatcher",
                "RegisterStatusNotifierItem",
                "s",
                "/StatusNotifierItem",
            ],
        )
        .unwrap();
    let status = session
        .wait_for("busctl to register", |_| Ok(client.exit_status()))
        .unwrap();
    assert!(status.success());
    let items = watcher.items();
    assert_eq!(items.len(), 1);
    assert!(items[0].name.starts_with(':'), "{items:?}");
    assert_eq!(items[0].path, "/StatusNotifierItem");
    // A second watcher cannot start while the first owns the name, and can
    // once the first is dropped.
    assert!(session.start_watcher().is_err());
    drop(watcher);
    assert!(session.start_watcher().unwrap().items().is_empty());
}
