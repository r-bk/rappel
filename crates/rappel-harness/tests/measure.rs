mod common;

use std::time::Duration;

use common::logs;
use rappel_harness::{
    Runs, Session, SessionOptions, Subject, Typed, Workload, errors::kind::*, measure,
    reference::APP_ID, run_to_end,
};

// Exercises measuring a client in the session.
// Simulates two starts of the reference client, six keys typed into it,
// half a second of its animation and two ends of it, the measurement that
// step 9 of the window plan runs for rappel, foot and Alacritty, and step
// 18 of the terminal plan for Ptyxis too, with frame pacing.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn measures_the_reference_client() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    // Measure the reference client, whose middle changes color on a key.
    let subject = Subject {
        name: "reference".to_owned(),
        program: env!("CARGO_BIN_EXE_reference").into(),
        cat: Workload::default(),
        flood: Workload {
            args: vec!["--animate".into()],
            ..Workload::default()
        },
        app_id: APP_ID.to_owned(),
        typed: Typed::Middle,
    };
    let runs = Runs {
        starts: 2,
        keys: 6,
        exits: 2,
        gap: Duration::from_millis(157),
        pause: Duration::from_millis(300),
        flood: Duration::from_millis(500),
    };
    let report = measure(&mut session, &subject, &runs).unwrap();
    // Every start, key and end took between nothing and a second, no key
    // was missed, and nothing changed before the first key.
    assert_eq!(report.starts.len(), 2);
    assert_eq!(report.latencies.len(), 6);
    assert_eq!(report.exits.len(), 2);
    assert_eq!((report.missed, report.idle), (0, 0));
    let second = 1_000_000_000;
    assert!(report.starts.iter().all(|&time| 0 < time && time < second));
    assert!(
        report
            .latencies
            .iter()
            .all(|&time| 0 < time && time < second)
    );
    assert!(report.exits.iter().all(|&time| 0 < time && time < second));
    // The recordings of an older GNOME Shell leave frames out, so the rest
    // holds from GNOME Shell 51 on.
    if session.shell_version().unwrap() < 51 {
        return;
    }
    // The animation changed on every refresh of the 60 Hz monitor, so
    // half a second holds about 30 frames, each within 25 ms of the one
    // before.
    assert!(report.intervals.len() >= 25, "{:?}", report.intervals);
    assert!(
        report
            .intervals
            .iter()
            .all(|&time| 0 < time && time < 25_000_000)
    );
}

// Exercises running a client until it ends.
// Simulates the reference client given an option it does not know, which
// ends it at once, and the reference client without options, which runs
// on until the time given runs out.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn runs_a_client_until_it_ends() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    let subject = Subject {
        name: "reference".to_owned(),
        program: env!("CARGO_BIN_EXE_reference").into(),
        cat: Workload::default(),
        flood: Workload::default(),
        app_id: APP_ID.to_owned(),
        typed: Typed::Middle,
    };
    // A client that ends by itself is waited for.
    let unknown = Workload {
        args: vec!["--unknown".into()],
        ..Workload::default()
    };
    run_to_end(&mut session, &subject, &unknown, Duration::from_secs(10)).unwrap();
    // A client that runs on past the time given is ended, and its window
    // is gone.
    let error = run_to_end(
        &mut session,
        &subject,
        &Workload::default(),
        Duration::from_secs(1),
    )
    .unwrap_err();
    assert_eq!(error.kind(), NOT_ENDED);
    assert!(
        session
            .windows()
            .unwrap()
            .iter()
            .all(|window| window.app_id != APP_ID)
    );
}
