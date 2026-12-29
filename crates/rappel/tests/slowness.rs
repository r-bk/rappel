mod common;

use std::{fs, thread, time::Duration};

use common::{logs, session, start, wait_for_hotkey};
use rappel_harness::{Client, Session};
use rustix::process::{Pid, Signal, kill_process};

const KEY_A: u32 = 30;
const SLOW: &str = "rappel was slow";

// Quits rappel, which logs what is left to say, and reads its log.
fn quit(session: &mut Session, mut rappel: Client) -> String {
    let command = env!("CARGO_BIN_EXE_rappel");
    let _quit = session.spawn("quit", command, ["quit"]).unwrap();
    session
        .wait_for("rappel to exit", |_| Ok(rappel.has_exited().then_some(())))
        .unwrap();
    fs::read_to_string(session.dir().join("log/rappel")).unwrap()
}

// Reads a number that the line about the slow time holds.
fn field(log: &str, name: &str) -> u64 {
    let line = log.lines().find(|line| line.contains(SLOW)).expect(log);
    let start = line.find(&format!(" {name}=")).unwrap() + name.len() + 2;
    let digits = line[start..].split(' ').next().unwrap();
    digits.parse().unwrap()
}

// Exercises the line in the log about a key that rappel read late, and its
// absence when the keys come in time. rappel logs both on its exit, before
// the 10 s that a line covers are over.
// Simulates a rappel that the system gives no time for 800 ms, by stopping
// its process while a key is pressed.
#[test]
#[ignore = "starts a headless GNOME Shell"]
fn logs_what_was_slow() {
    logs();
    let mut session = session(1);
    // A key in time logs nothing, and neither does the start of rappel.
    let mut rappel = start(&mut session, &[]);
    wait_for_hotkey(&mut session, &mut rappel);
    session.press_key(KEY_A).unwrap();
    thread::sleep(Duration::from_millis(500));
    let log = quit(&mut session, rappel);
    assert!(!log.contains(SLOW), "{log}");
    // A key waits until the process goes on.
    let mut rappel = start(&mut session, &[]);
    wait_for_hotkey(&mut session, &mut rappel);
    let process = Pid::from_raw(rappel.id() as i32).unwrap();
    kill_process(process, Signal::STOP).unwrap();
    session.press_key(KEY_A).unwrap();
    thread::sleep(Duration::from_millis(800));
    kill_process(process, Signal::CONT).unwrap();
    thread::sleep(Duration::from_millis(500));
    let log = quit(&mut session, rappel);
    // Neither an image nor the GPU kept rappel.
    assert!(field(&log, "input_late_ms") >= 700, "{log}");
    assert!(field(&log, "waited_for_images_ms") < 200, "{log}");
    assert!(field(&log, "waited_for_gpu_ms") < 200, "{log}");
}
