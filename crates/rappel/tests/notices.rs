mod common;

use std::{fs, path::Path, thread, time::Duration};

use common::{Band, configure, lavapipe, logged, logs, run, session};
use rappel_harness::Session;

const KEY_T: u32 = 20;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const POSTED: &str = "the desktop portal took a notification";
const SHOWS: &str = "a click on a notification shows its tab";
const DROPPED: &str =
    "the shown tab posted a notification while rappel has the focus, so rappel drops it";

fn count(session: &Session, text: &str) -> usize {
    fs::read_to_string(session.dir().join("log/rappel"))
        .unwrap_or_default()
        .matches(text)
        .count()
}

// Reads the title and the body of every notification that GNOME Shell
// holds for rappel, whose source is named after its desktop file.
fn notifications(session: &Session) -> Vec<(String, String)> {
    session
        .eval(
            "Main.messageTray.getSources()
                .filter(source => source.title === 'io.rbk.rappel')
                .flatMap(source => source.notifications)
                .map(notification => [notification.title ?? '', notification.body ?? ''])",
        )
        .unwrap()
}

fn wait_notifications(session: &mut Session, wanted: &[(&str, &str)]) {
    let wanted: Vec<(String, String)> = wanted
        .iter()
        .map(|(title, body)| (title.to_string(), body.to_string()))
        .collect();
    session
        .wait_for("the notifications", |session| {
            Ok((notifications(session) == wanted).then_some(()))
        })
        .unwrap();
}

// Exercises notifications on GNOME Shell: a notification of the shown tab
// while rappel has the focus is dropped; while rappel is hidden, the bell
// of a tab that does not show posts a notification titled after the tab,
// and a notification that the same tab posts within a second replaces it
// once the second ends; a click on it shows the band at that tab.
// Simulates a program that posts through OSC 9 once the band shows, then rings the
// bell and posts through OSC 777 while a second tab shows and the band is
// hidden, and a user who clicks the notification.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn posts_notifications_through_the_portal() {
    logs();
    let mut session = session(1);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/notify.sh");
    let marker = session.dir().join("notify");
    let file = |suffix: &str| session.dir().join(format!("notify.{suffix}"));
    let (ready, second, bell, post) = (file("ready"), file("second"), file("bell"), file("post"));
    let shown = file("shown");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("NOTIFY_LOG", marker.into_os_string()),
    ];
    let mut band = Band::start_with(&mut session, vars);
    // The program posts once the band shows with the focus.
    fs::write(&shown, "").unwrap();
    session
        .wait_for("the program to post", |session| {
            Ok((ready.exists() && logged(session.dir(), DROPPED)).then_some(()))
        })
        .unwrap();
    // The notification of the shown tab, posted while rappel had the focus,
    // reached no one.
    assert!(notifications(&session).is_empty());
    // A second tab opens and shows, then the band hides.
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(KEY_T).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
    session
        .wait_for("the second tab", |_| Ok(second.exists().then_some(())))
        .unwrap();
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    // The bell of the first tab posts a notification titled after the tab,
    // which names its program: the script that stands in for the shell.
    fs::write(&bell, "").unwrap();
    wait_notifications(&mut session, &[("Terminal", "notify.sh rang the bell")]);
    // A notification right after it replaces it once the second ends.
    fs::write(&post, "").unwrap();
    wait_notifications(&mut session, &[("Build", "done; all green")]);
    assert_eq!(count(&session, POSTED), 2);
    // A click on it shows the band at the first tab.
    let clicked: bool = session
        .eval(
            "const notification = Main.messageTray.getSources()
                .flatMap(source => source.notifications)
                .find(notification => notification.title === 'Build');
            notification.activate();
            true",
        )
        .unwrap();
    assert!(clicked);
    band.wait_shown(&mut session);
    session
        .wait_for("the tab to show", |session| {
            Ok(logged(session.dir(), SHOWS).then_some(()))
        })
        .unwrap();
    assert!(common::logged_line(session.dir(), &[SHOWS, "tab=0"]));
}

// Exercises notify-on-bell #false on GNOME Shell: the bell of a tab while
// the band is hidden posts no notification, and the notifications of
// programs still go out.
// Simulates a user who turns the notification of the bell off, and a
// program that rings the bell and then posts through OSC 777 while a
// second tab shows and the band is hidden.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn posts_nothing_for_the_bell_when_told() {
    logs();
    let mut session = session(1);
    configure(&session, "notify-on-bell #false\n");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/notify.sh");
    let marker = session.dir().join("notify");
    let file = |suffix: &str| session.dir().join(format!("notify.{suffix}"));
    let (ready, second, bell, post) = (file("ready"), file("second"), file("bell"), file("post"));
    let shown = file("shown");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("NOTIFY_LOG", marker.into_os_string()),
    ];
    let mut band = Band::start_with(&mut session, vars);
    fs::write(&shown, "").unwrap();
    session
        .wait_for("the program to start", |_| Ok(ready.exists().then_some(())))
        .unwrap();
    // A second tab opens and shows, then the band hides.
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(KEY_T).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
    session
        .wait_for("the second tab", |_| Ok(second.exists().then_some(())))
        .unwrap();
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    // The first tab rings the bell, then posts: only the notification it
    // posts goes out, while the bell would have gone out first.
    fs::write(&bell, "").unwrap();
    fs::write(&post, "").unwrap();
    wait_notifications(&mut session, &[("Build", "done; all green")]);
    assert_eq!(count(&session, POSTED), 1);
}

// Exercises the notifications of the status of a program on GNOME Shell:
// while the band is hidden, a program that waits for a permission posts a
// notification titled after the tab that says so, a failure with a
// message replaces it with the message, and notify-on-status-done #false
// keeps a done from posting.
// Simulates a user who turns the notification of done off, Claude Code
// that asks for a permission, fails with a message and is done, and a
// program that posts through OSC 777 right after the done.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn posts_notifications_for_the_status_of_a_program() {
    logs();
    let mut session = session(1);
    configure(&session, "notify-on-status-done #false\n");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/status.sh");
    let marker = session.dir().join("status");
    let dir = session.dir().to_owned();
    let file = |suffix: &str| dir.join(format!("status.{suffix}"));
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("STATUS_LOG", marker.into_os_string()),
    ];
    let mut band = Band::start_with(&mut session, vars);
    let ready = file("ready");
    session
        .wait_for("the program to start", |_| Ok(ready.exists().then_some(())))
        .unwrap();
    // The band hides.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    // The program waits for a permission.
    fs::write(file("block"), "").unwrap();
    wait_notifications(
        &mut session,
        &[("Terminal", "claude-code asks for a permission")],
    );
    // It fails with a message, which replaces the notification.
    fs::write(file("fail"), "").unwrap();
    wait_notifications(&mut session, &[("Terminal", "The tests failed")]);
    assert_eq!(count(&session, POSTED), 2);
    // Once the second of the tab has passed, the program is done and
    // another posts at once: only the post goes out, while the done would
    // have gone out first.
    thread::sleep(Duration::from_millis(1100));
    fs::write(file("done"), "").unwrap();
    wait_notifications(&mut session, &[("Build", "all green")]);
    assert_eq!(count(&session, POSTED), 3);
}
