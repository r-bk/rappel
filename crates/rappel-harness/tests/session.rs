use std::fs;
use std::path::Path;

use rappel_harness::{Session, SessionOptions};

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

fn logs() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_test_writer()
        .try_init();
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
    })
    .unwrap();
    let dir = session.dir().to_owned();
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
