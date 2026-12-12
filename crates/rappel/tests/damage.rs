mod common;

use std::{ffi::OsString, fs, path::Path, thread, time::Duration};

use common::{
    APP_ID, configure, default_band, focused, lavapipe, logged, logs, rappel_window, run, sample,
    session, start_with,
};
use rappel_harness::{Client, Frame, Session};

const KEY_E: u32 = 18;
const KEY_ENTER: u32 = 28;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_SPACE: u32 = 57;
const KEY_LEFT: u32 = 105;
const KEY_LEFTMETA: u32 = 125;
const LETTERS: [u32; 26] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45,
    21, 44,
];
const STILL: Duration = Duration::from_millis(300);
const WHOLE: &str = "2147483647";

fn key(ch: char) -> u32 {
    match ch {
        'a'..='z' => LETTERS[usize::from(ch as u8 - b'a')],
        '1'..='9' => u32::from(ch as u8 - b'1') + 2,
        '0' => 11,
        ' ' => KEY_SPACE,
        '\n' => KEY_ENTER,
        _ => panic!("no key for {ch:?}"),
    }
}

fn type_text(session: &Session, text: &str) {
    for ch in text.chars() {
        session.press_key(key(ch)).unwrap();
    }
}

fn chord(session: &Session, mods: &[u32], key: u32) {
    for &held in mods {
        session.hold_key(held).unwrap();
    }
    session.press_key(key).unwrap();
    for &held in mods.iter().rev() {
        session.release_key(held).unwrap();
    }
}

fn band(session: &Session, frame: &Frame) -> Vec<[u8; 4]> {
    let [x, y, width, height] = default_band(session);
    let mut pixels = Vec::new();
    for row in y..y + height {
        for col in x..x + width {
            pixels.push(frame.pixel(col as u32, row as u32));
        }
    }
    pixels
}

fn still(session: &mut Session, rappel: &mut Client) -> Vec<[u8; 4]> {
    session
        .wait_for("the band to hold still", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let before = band(session, &session.frame()?);
            thread::sleep(STILL);
            let after = band(session, &session.frame()?);
            Ok((before == after).then_some(after))
        })
        .unwrap()
}

fn redrawn(session: &mut Session, rappel: &mut Client) -> Vec<[u8; 4]> {
    assert!(run(session, "hide", &["toggle"], None).success());
    session
        .wait_for("the band to hide", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(rappel_window(session)?.is_none().then_some(()))
        })
        .unwrap();
    assert!(run(session, "show", &["toggle"], None).success());
    session
        .wait_for("the band to show with the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.map(|_| ()))
        })
        .unwrap();
    still(session, rappel)
}

fn check(session: &mut Session, rappel: &mut Client, step: &str) {
    let shown = still(session, rappel);
    let whole = redrawn(session, rappel);
    let wrong = shown.iter().zip(&whole).filter(|(a, b)| a != b).count();
    assert_eq!(
        wrong, 0,
        "{step}: {wrong} pixels differ from a whole redraw"
    );
}

fn damages(dir: &Path) -> Vec<Vec<String>> {
    let log = fs::read_to_string(dir.join("log/rappel")).unwrap();
    let band = log
        .lines()
        .find_map(|line| line.split_once(".get_subsurface(")?.1.split(", ").nth(1))
        .expect("no subsurface in the log");
    let request = format!("{band}.damage_buffer(");
    log.lines()
        .filter_map(|line| line.split_once(&request)?.1.split_once(')'))
        .map(|(args, _)| args.split(", ").map(str::to_owned).collect())
        .collect()
}

fn partly_damaged(dir: &Path) -> bool {
    damages(dir).iter().any(|args| {
        let size = |at: usize| args.get(at).and_then(|value| value.parse::<i64>().ok());
        args.len() == 4
            && !args.iter().any(|arg| arg == WHOLE)
            && size(2).is_some_and(|width| width > 1)
            && size(3).is_some_and(|height| height > 1)
    })
}

fn vars() -> [(&'static str, OsString); 4] {
    let sample = sample();
    let mut path = OsString::from(Path::new(&sample).parent().unwrap());
    path.push(":/usr/bin:/bin");
    [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", "/bin/sh".into()),
        ("PATH", path),
        ("WAYLAND_DEBUG", "client".into()),
    ]
}

// Exercises the regions of the band that rappel tells GNOME Shell changed,
// which GNOME Shell redraws alone.
// Simulates a user who types a command, runs one whose output scrolls the
// screen, splits the tab and types in the new pane, then moves the focus
// back. After each step a hide and a show redraw the whole band, and GNOME
// Shell must show the same pixels before and after.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_every_change_of_a_partly_damaged_band() {
    logs();
    let mut session = session(1);
    // Keep the cursor from blinking, so that two pictures of the same band
    // match.
    session
        .set_flag("org.gnome.desktop.interface", "cursor-blink", false)
        .unwrap();
    // Start rappel with /bin/sh and with the Wayland requests in its log.
    let mut rappel = start_with(&mut session, &[], vars());
    still(&mut session, &mut rappel);
    // Typed characters change one row.
    type_text(&session, "echo one two");
    check(&mut session, &mut rappel, "typing");
    // Output that scrolls changes every row.
    type_text(&session, "\nseq 1 200\n");
    check(&mut session, &mut rappel, "scrolling");
    // A split moves the pane, and text typed in the new one changes a row
    // of it.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_E);
    still(&mut session, &mut rappel);
    type_text(&session, "echo right");
    check(&mut session, &mut rappel, "the new pane");
    // The focus going back to the left pane changes both cursors.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTMETA], KEY_LEFT);
    check(&mut session, &mut rappel, "the focus");
    // rappel told GNOME Shell of changes to parts of the band.
    assert!(partly_damaged(session.dir()), "no damage short of the band");
}

// Exercises the damage-regions setting, which rappel reads again when the
// file changes.
// Simulates a user who starts rappel with damage-regions #false, types,
// removes the setting, which turns the regions on, and types again, then
// turns them off again without typing.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn damages_the_whole_band_without_damage_regions() {
    logs();
    let mut session = session(1);
    // Keep the cursor from blinking, so that only a change draws a frame.
    session
        .set_flag("org.gnome.desktop.interface", "cursor-blink", false)
        .unwrap();
    // Start rappel with the regions off, and type a command once the band
    // shows the prompt.
    configure(&session, "damage-regions #false\n");
    let mut rappel = start_with(&mut session, &[], vars());
    still(&mut session, &mut rappel);
    let before = damages(session.dir()).len();
    type_text(&session, "echo off");
    still(&mut session, &mut rappel);
    // The typed characters drew frames, and every frame of the band
    // damaged all of it.
    let whole = damages(session.dir());
    assert!(whole.len() > before, "{whole:?}");
    assert!(
        whole.iter().all(|args| args.iter().any(|arg| arg == WHOLE)),
        "{whole:?}"
    );
    // Remove the setting, and wait until rappel reads the file again.
    configure(&session, "");
    session
        .wait_for("rappel to read its settings again", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "rappel reads its settings again").then_some(()))
        })
        .unwrap();
    // Typed characters now damage a part of the band.
    type_text(&session, " on");
    session
        .wait_for("a damage short of the band", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(partly_damaged(session.dir()).then_some(()))
        })
        .unwrap();
    still(&mut session, &mut rappel);
    // Turning the regions off again draws a frame at once, which damages
    // the whole band.
    let before = damages(session.dir()).len();
    configure(&session, "damage-regions #false\n");
    session
        .wait_for("a damage of the whole band", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let after = damages(session.dir());
            let whole = after[before..]
                .iter()
                .any(|args| args.iter().any(|arg| arg == WHOLE));
            Ok(whole.then_some(()))
        })
        .unwrap();
}
