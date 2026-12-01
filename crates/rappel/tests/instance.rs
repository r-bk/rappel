mod common;

use std::{
    fs,
    process::ExitStatus,
    thread,
    time::{Duration, Instant},
};

use common::{
    APP_ID, Band, click_below_the_band, configure, default_band, focused, foreground, lavapipe,
    logged, logged_line, logs, rappel_window, reference_client, rgb, run, sample, session,
    start_with, wait_for_hotkey,
};
use rappel_harness::{Session, reference};

const KEY_A: u32 = 30;
const LAUNCH_ENDS: Duration = Duration::from_secs(10);

fn log(session: &Session, name: &str) -> String {
    fs::read_to_string(session.dir().join("log").join(name)).unwrap()
}

fn busctl(session: &mut Session, name: &str, args: &[&str]) -> ExitStatus {
    let mut call = session
        .spawn(
            name,
            "busctl",
            ["--user", "call", "io.rbk.rappel", "/io/rbk/rappel"]
                .iter()
                .chain(args),
        )
        .unwrap();
    session.wait_for(name, |_| Ok(call.exit_status())).unwrap()
}

fn rappel_windows(session: &Session) -> usize {
    session
        .windows()
        .unwrap()
        .iter()
        .filter(|window| window.app_id == APP_ID)
        .count()
}

// Exercises the commands of a second process while rappel runs.
// Simulates a user who hides the band with rappel toggle, shows it with
// rappel show, and runs rappel run again, once with --config: show shows
// the band of the running rappel and exits, and run finds it and exits,
// warning that it ignores the file, so the session keeps one band and one
// shell.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_band_of_the_running_rappel() {
    logs();
    let mut session = session(1);
    let mut band = Band::start(&mut session);
    // rappel toggle hides the band of the first rappel, and exits.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    // rappel show shows that band, with the focus, and exits.
    assert!(run(&mut session, "show", &["show"], None).success());
    band.wait_shown(&mut session);
    // The hidden start began its shell at a grid estimated from the whole
    // monitor, and the first show gave the tabs the grid of the work area,
    // below the top bar.
    assert!(logged(session.dir(), "the tabs take a new grid"));
    // A second rappel run finds the running rappel and exits.
    assert!(run(&mut session, "second", &["run"], None).success());
    assert!(log(&session, "second").contains("another rappel runs"));
    // One with --config exits too, and warns that it ignores the file.
    let other = session.dir().join("other.kdl");
    std::fs::write(&other, "").unwrap();
    let args = ["run", "--config", other.to_str().unwrap()];
    assert!(run(&mut session, "third", &args, None).success());
    assert!(log(&session, "third").contains("WARN"));
    assert!(log(&session, "third").contains("ignores --config"));
    // The first rappel still runs, with the only window of rappel.
    assert!(!band.rappel.has_exited());
    assert_eq!(rappel_windows(&session), 1);
    assert!(logged(session.dir(), "rappel got a command"));
}

// Exercises the calls that a launcher makes.
// Simulates GIO or GNOME Shell calling Activate of org.freedesktop.Application
// on a hidden rappel, and callers that use a method rappel lacks or pass
// the wrong arguments: rappel shows the band for the first, and answers
// the others with an error.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn answers_the_calls_of_a_launcher() {
    logs();
    let mut session = session(1);
    let mut band = Band::start(&mut session);
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    // Activate with empty platform data shows the band with the focus.
    let activate = ["org.freedesktop.Application", "Activate", "a{sv}", "0"];
    assert!(busctl(&mut session, "activate", &activate).success());
    band.wait_shown(&mut session);
    // A method that rappel lacks fails, and so does one called with the
    // wrong arguments.
    let lacking = ["io.rbk.rappel", "NewWindow", "a{sv}", "0"];
    assert!(!busctl(&mut session, "lacking", &lacking).success());
    assert!(log(&session, "lacking").contains("rappel has no method NewWindow"));
    let wrong = ["io.rbk.rappel", "Hide", "s", "now"];
    assert!(!busctl(&mut session, "wrong", &wrong).success());
    assert!(log(&session, "wrong").contains("the method takes a{sv}"));
    // Neither changed the band.
    thread::sleep(Duration::from_millis(500));
    band.wait_shown(&mut session);
}

// Exercises a show with an activation token.
// Simulates a launch from the dock, which hands rappel show a token: the
// running rappel activates its window with it, which completes the startup
// sequence of the launch at once, rather than when Mutter gives up on it
// after 15 s.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn ends_the_launch_that_started_it() {
    logs();
    let mut session = session(1);
    // Start rappel with a token of GNOME Shell.
    let token = session.activation_token(APP_ID).unwrap();
    let made = Instant::now();
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", sample()),
        ("XDG_ACTIVATION_TOKEN", token.clone().into()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // The startup sequence of the token completes well before it would
    // expire.
    session
        .wait_for("the launch to end", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            assert!(made.elapsed() < LAUNCH_ENDS, "the launch did not end");
            let sequences: Vec<(String, bool)> = session.eval(
                "Shell.WindowTracker.get_default().get_startup_sequences()
                    .map(sequence => [sequence.get_id(), sequence.get_completed()])",
            )?;
            let ended = sequences
                .iter()
                .any(|(id, completed)| *id == token && *completed);
            Ok(ended.then_some(()))
        })
        .unwrap();
}

// Exercises rappel toggle with and without an activation token.
// Simulates a custom shortcut of GNOME, which starts rappel toggle without
// a token, and a launcher that passes one, while the band shows behind
// another window with hide-on-focus-loss off, while it has the focus, and
// while it is hidden. Each show gives the band the focus: without a token
// in a new window, with one in the window it has.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn toggles_the_band_with_and_without_a_token() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "appearance {\n    placement height=\"50%\"\n}\nhide-on-focus-loss #false\n",
    );
    // Start the reference client, which the band covers in part, then
    // rappel.
    let (client, below) = reference_client(&mut session);
    let mut band = Band::start(&mut session);
    // Without a token: a band behind the reference client comes back with
    // the focus in a new window.
    click_below_the_band(&mut session, &below);
    assert!(run(&mut session, "toggle-1", &["toggle"], None).success());
    band.wait_shown(&mut session);
    let remapped = rappel_window(&session).unwrap().unwrap();
    assert_ne!(remapped.id, band.window.id);
    // Without a token: a band with the focus hides, and a hidden band
    // shows with the focus.
    assert!(run(&mut session, "toggle-2", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    assert!(run(&mut session, "toggle-3", &["toggle"], None).success());
    band.wait_shown(&mut session);
    // With a token: a band behind the reference client takes the focus
    // back in the window it has.
    click_below_the_band(&mut session, &below);
    let shown = rappel_window(&session).unwrap().unwrap();
    let token = session.activation_token(APP_ID).unwrap();
    assert!(run(&mut session, "toggle-4", &["toggle"], Some(token)).success());
    band.wait_shown(&mut session);
    assert_eq!(rappel_window(&session).unwrap().unwrap().id, shown.id);
    // With a token: the band hides, and shows again with the focus.
    let token = session.activation_token(APP_ID).unwrap();
    assert!(run(&mut session, "toggle-5", &["toggle"], Some(token)).success());
    band.wait_hidden(&mut session);
    let token = session.activation_token(APP_ID).unwrap();
    assert!(run(&mut session, "toggle-6", &["toggle"], Some(token)).success());
    band.wait_shown(&mut session);
    assert!(!client.is_finished());
}

// Exercises a hidden start.
// Simulates the user unit that starts rappel with the session: rappel
// shows no window, starts its shell at once, and the first toggle shows
// the band with the text that the shell printed while hidden.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_hidden_with_its_shell() {
    logs();
    let mut session = session(1);
    // Start rappel hidden, and wait until its shell runs.
    let desktop = session.frame().unwrap();
    let mut rappel = session
        .spawn_with_env(
            "rappel",
            env!("CARGO_BIN_EXE_rappel"),
            ["run"],
            [
                ("VK_DRIVER_FILES", lavapipe()),
                ("SHELL", sample()),
                ("RAPPEL_LOG", "info".into()),
            ],
        )
        .unwrap();
    session
        .wait_for("the shell to start", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "the shell started").then_some(()))
        })
        .unwrap();
    // No window of rappel shows.
    thread::sleep(Duration::from_millis(500));
    assert_eq!(rappel_windows(&session), 0);
    // The first toggle shows the band, with the focus and the first cell
    // of the sample.
    let [x, y, ..] = default_band(&session);
    let block = ((x + 3) as u32, (y + 3) as u32);
    assert_ne!(rgb(desktop.pixel(block.0, block.1)), foreground());
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    session
        .wait_for("the band to show", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let focused = focused(session, APP_ID)?.is_some();
            let shown = rgb(session.frame()?.pixel(block.0, block.1));
            Ok((focused && shown == foreground()).then_some(()))
        })
        .unwrap();
}

// Exercises two starts at once.
// Simulates two rappel runs that race for the name: one takes it and runs
// the band, the other exits, so one band shows on the next rappel show.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn leaves_one_band_after_two_starts_at_once() {
    logs();
    let mut session = session(1);
    // Start two rappels without waiting between them.
    let vars = || {
        [
            ("VK_DRIVER_FILES", lavapipe()),
            ("SHELL", sample()),
            ("RAPPEL_LOG", "info".into()),
        ]
    };
    let rappel = env!("CARGO_BIN_EXE_rappel");
    let mut first = session
        .spawn_with_env("first", rappel, ["run"], vars())
        .unwrap();
    let mut second = session
        .spawn_with_env("second", rappel, ["run"], vars())
        .unwrap();
    // One of them exits with success, and rappel show shows the band of
    // the other with the focus.
    let status = session
        .wait_for("one rappel to exit", |_| {
            Ok(first.exit_status().or_else(|| second.exit_status()))
        })
        .unwrap();
    assert!(status.success());
    assert!(run(&mut session, "show", &["show"], None).success());
    session
        .wait_for("the band to show", |session| focused(session, APP_ID))
        .unwrap();
    // A moment later, one rappel still runs with one window.
    thread::sleep(Duration::from_millis(500));
    assert!(first.has_exited() != second.has_exited());
    assert_eq!(rappel_windows(&session), 1);
}

// Exercises a start right after rappel quit.
// Simulates a user who restarts rappel by hand: the quitting rappel gives
// up its name before it answers, so the new rappel run finds none
// running and takes the name, and rappel show shows its band, while the
// old one ends.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_again_right_after_a_quit() {
    logs();
    let mut session = session(1);
    let mut band = Band::start(&mut session);
    // Quit, and start rappel again at once.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    let mut next = session
        .spawn_with_env(
            "next",
            env!("CARGO_BIN_EXE_rappel"),
            ["run"],
            [
                ("VK_DRIVER_FILES", lavapipe()),
                ("SHELL", sample()),
                ("RAPPEL_LOG", "info".into()),
            ],
        )
        .unwrap();
    // The old rappel exits, and the new one takes the name, shows a band
    // of its own with the focus, and keeps running.
    let status = session
        .wait_for("the old rappel to exit", |_| Ok(band.rappel.exit_status()))
        .unwrap();
    assert!(status.success());
    session
        .wait_for("the new rappel to own its name", |session| {
            assert!(!next.has_exited(), "the new rappel exited");
            Ok(log(session, "next")
                .contains("rappel owns its name")
                .then_some(()))
        })
        .unwrap();
    assert!(run(&mut session, "show", &["show"], None).success());
    session
        .wait_for("the new band to show", |session| {
            assert!(!next.has_exited(), "the new rappel exited");
            focused(session, APP_ID)
        })
        .unwrap();
    assert!(log(&session, "next").contains("rappel owns its name"));
    thread::sleep(Duration::from_millis(500));
    assert!(!next.has_exited());
    assert_eq!(rappel_windows(&session), 1);
}

// Exercises rappel quit.
// Simulates a user who quits the running rappel, and runs rappel quit
// again: the first ends rappel, the second finds none and starts none.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn quits_the_running_rappel() {
    logs();
    let mut session = session(1);
    let mut band = Band::start(&mut session);
    // rappel quit ends the running rappel, which exits with success.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    let status = session
        .wait_for("rappel to exit", |_| Ok(band.rappel.exit_status()))
        .unwrap();
    assert!(status.success());
    // A second rappel quit finds no rappel, succeeds and starts none.
    assert!(run(&mut session, "quit-again", &["quit"], None).success());
    assert_eq!(log(&session, "quit-again"), "");
    thread::sleep(Duration::from_millis(500));
    assert_eq!(rappel_windows(&session), 0);
}

fn restart_script() -> std::ffi::OsString {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/restart.sh")
        .into()
}

// Exercises rappel restart from a tab of the rappel that it restarts.
// Simulates a user who installs a new build and restarts rappel from its
// own tab, whose shell runs the command as a job in the foreground, so
// that the tab counts as busy.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn restarts_from_its_own_busy_tab() {
    logs();
    let mut session = session(1);
    let log = session.dir().join("restart");
    let mut rappel = start_with(
        &mut session,
        &[],
        [
            ("VK_DRIVER_FILES", lavapipe()),
            ("SHELL", restart_script()),
            ("RESTART_LOG", log.clone().into()),
            ("RAPPEL", env!("CARGO_BIN_EXE_rappel").into()),
        ],
    );
    wait_for_hotkey(&mut session, &mut rappel);
    // Let the tab run rappel restart.
    fs::write(log.with_extension("go"), "").unwrap();
    // rappel leaves out the tab that asked, so it asks nothing, keeps the
    // tabs and exits with the status that has systemd start it again,
    // with its name kept until then.
    let status = session
        .wait_for("rappel to exit", |_| Ok(rappel.exit_status()))
        .unwrap();
    assert_eq!(status.code(), Some(75));
    assert!(logged_line(
        session.dir(),
        &["rappel restarts, as asked", "own=true"]
    ));
    assert!(logged(
        session.dir(),
        "rappel keeps its name until it exits"
    ));
    assert!(!logged(session.dir(), "rappel gave up its name"));
}

// Exercises rappel restart while another tab is busy.
// Simulates a user who restarts rappel from outside it while its tab
// runs a program in the foreground: rappel asks first, as it does before
// it quits.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn asks_before_it_restarts_over_a_busy_tab() {
    logs();
    let mut session = session(1);
    let log = session.dir().join("restart");
    let mut rappel = start_with(
        &mut session,
        &[],
        [
            ("VK_DRIVER_FILES", lavapipe()),
            ("SHELL", restart_script()),
            ("RESTART_LOG", log.clone().into()),
        ],
    );
    wait_for_hotkey(&mut session, &mut rappel);
    // Let the tab run sleep in the foreground, and wait until it does.
    fs::write(log.with_extension("go"), "").unwrap();
    session
        .wait_for("the tab to be busy", |_| {
            Ok(log.with_extension("busy").exists().then_some(()))
        })
        .unwrap();
    // rappel restart from outside rappel finds the tab busy, so rappel asks
    // and keeps running.
    assert!(run(&mut session, "restart", &["restart"], None).success());
    session
        .wait_for("rappel to ask", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "so rappel asks before it restarts").then_some(()))
        })
        .unwrap();
    thread::sleep(Duration::from_millis(500));
    assert!(!rappel.has_exited(), "rappel exited");
}

// Exercises rappel restart, show and toggle while no rappel runs.
// Simulates a session bus that cannot start rappel, then one with a
// service file for rappel's name, as cargo xtask install-dev installs.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_a_hidden_rappel_on_restart_when_none_runs() {
    logs();
    let mut session = session(1);
    // Without a service file the bus starts no rappel, and rappel restart,
    // show and toggle fail with a word on why, and start no band.
    for command in ["restart", "show", "toggle"] {
        let name = format!("unknown-{command}");
        assert!(!run(&mut session, &name, &[command], None).success());
        assert!(log(&session, &name).contains("the session bus started none"));
    }
    assert_eq!(rappel_windows(&session), 0);
    // With one, the bus starts rappel hidden for the call.
    let service = format!(
        "[D-BUS Service]\nName={APP_ID}\nExec=/usr/bin/env VK_DRIVER_FILES={} RAPPEL_LOG=info {} run\n",
        lavapipe().to_string_lossy(),
        env!("CARGO_BIN_EXE_rappel"),
    );
    let services = session.dir().join("data/dbus-1/services");
    fs::write(services.join(format!("{APP_ID}.service")), service).unwrap();
    assert!(run(&mut session, "restart", &["restart"], None).success());
    assert_eq!(log(&session, "restart"), "");
    assert!(log(&session, "session-bus").contains("rappel owns its name"));
    thread::sleep(Duration::from_millis(500));
    assert_eq!(rappel_windows(&session), 0);
    // That rappel runs: rappel quit ends it.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("the rappel of the bus to quit", |session| {
            Ok(log(session, "session-bus")
                .contains("rappel gave up its name")
                .then_some(()))
        })
        .unwrap();
}

// Exercises the focus of a band that maps after the user typed into
// another window.
// Simulates a user who presses the hotkey, or runs rappel toggle, and
// types into the window that has the focus before the band maps: once
// with a token made before the key press, which Mutter then no longer
// honours, and once without a token. The band's new window takes the
// focus either way, because Mutter gives it to a new window that brings
// no time of its own (vision 8.4).
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_the_focus_after_a_key_in_another_window() {
    logs();
    let mut session = session(1);
    configure(&session, "appearance {\n    placement height=\"50%\"\n}\n");
    let (client, below) = reference_client(&mut session);
    let mut band = Band::start(&mut session);
    for (round, with_token) in [false, true].into_iter().enumerate() {
        // Hide the band, so that the next show maps a new window, and give
        // the reference client the focus.
        assert!(run(&mut session, &format!("hide-{round}"), &["toggle"], None).success());
        band.wait_hidden(&mut session);
        click_below_the_band(&mut session, &below);
        // Make the token, then type into the reference client.
        let token = with_token.then(|| session.activation_token(APP_ID).unwrap());
        session.press_key(KEY_A).unwrap();
        // The band shows with the focus.
        let name = format!("show-{round}");
        assert!(run(&mut session, &name, &["toggle"], token).success());
        band.wait_shown(&mut session);
    }
    assert!(!client.is_finished());
}

// Exercises the focus of a band that already shows, activated with a token
// made before a key press in another window.
// Simulates a band left behind another window with hide-on-focus-loss
// off, a token made, and a key typed into that window before the token
// reaches rappel: Mutter does not move the focus for the token, and only
// marks the band as demanding attention, while a new window would take the
// focus (vision 8.4).
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_the_focus_away_from_a_shown_band_with_a_stale_token() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "appearance {\n    placement height=\"50%\"\n}\nhide-on-focus-loss #false\n",
    );
    let (client, below) = reference_client(&mut session);
    let band = Band::start(&mut session);
    // Leave the band shown behind the reference client, make a token, and
    // type into the reference client.
    click_below_the_band(&mut session, &below);
    let token = session.activation_token(APP_ID).unwrap();
    session.press_key(KEY_A).unwrap();
    // The toggle activates the band with the token, which marks it as
    // demanding attention and leaves the focus where it is.
    assert!(run(&mut session, "stale", &["toggle"], Some(token)).success());
    session
        .wait_for("the band to demand attention", |session| {
            let demands: bool = session.eval(
                "global.get_window_actors().map(actor => actor.meta_window)
                    .some(window => window.get_wm_class() === 'io.rbk.rappel'
                        && window.demands_attention)",
            )?;
            Ok(demands.then_some(()))
        })
        .unwrap();
    assert!(focused(&session, reference::APP_ID).unwrap().is_some());
    assert_eq!(rappel_window(&session).unwrap().unwrap().id, band.window.id);
    assert!(!client.is_finished());
}
