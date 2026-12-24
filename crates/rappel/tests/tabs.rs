mod common;

use std::{
    ffi::OsString,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::ExitStatus,
    thread,
    time::Duration,
};

use common::{
    APP_ID, BAND_LINE, close, configure, default_band, focused, lavapipe, logged, logged_line,
    logs, rappel_window, rgb, run, session, start_with,
};
use rappel_harness::{Client, Frame, Session, TransientUnit};
use rappel_store::{Resume, SavedDirection, SavedLayout, Store};

const KEY_ESC: u32 = 1;
const KEY_1: u32 = 2;
const KEY_2: u32 = 3;
const KEY_3: u32 = 4;
const KEY_MINUS: u32 = 12;
const KEY_BACKSPACE: u32 = 14;
const KEY_TAB: u32 = 15;
const KEY_W: u32 = 17;
const KEY_E: u32 = 18;
const KEY_R: u32 = 19;
const KEY_T: u32 = 20;
const KEY_U: u32 = 22;
const KEY_O: u32 = 24;
const KEY_ENTER: u32 = 28;
const KEY_LEFTCTRL: u32 = 29;
const KEY_D: u32 = 32;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_N: u32 = 49;
const KEY_DOT: u32 = 52;
const KEY_LEFTALT: u32 = 56;
const KEY_SPACE: u32 = 57;
const KEY_UP: u32 = 103;
const KEY_PAGEUP: u32 = 104;
const KEY_DOWN: u32 = 108;
const KEY_PAGEDOWN: u32 = 109;
const KEY_LEFTMETA: u32 = 125;
const LETTERS: [u32; 26] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45,
    21, 44,
];
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;
const CLAUDE_SESSION: &str = "0b6f3c1e-2d4a-4f8b-9c7d-5e1a2b3c4d5e";
const BAR: f64 = 41.0;
const MARGIN: f64 = 6.0;
const BUTTON: f64 = 28.0;
const OVERLAP: f64 = 18.0;
const STRIDE: f64 = 238.0;
const MIN_STRIDE: f64 = 118.0;
const TOOLTIP: [u8; 3] = [6, 6, 11];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shell {
    pid: u32,
    dir: PathBuf,
}

struct Tabs {
    rappel: Client,
    log: PathBuf,
}

impl Tabs {
    fn vars(session: &Session) -> [(&'static str, OsString); 4] {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let mut path = OsString::from(fixtures);
        path.push(":/usr/bin:/bin");
        [
            ("VK_DRIVER_FILES", lavapipe()),
            ("SHELL", "/bin/sh".into()),
            ("PATH", path),
            ("TABS_LOG", session.dir().join("tabs").into_os_string()),
        ]
    }

    fn start(session: &mut Session, extra: &[(&'static str, OsString)]) -> Tabs {
        Tabs::start_with(session, &[], extra)
    }

    fn start_with(
        session: &mut Session,
        args: &[&str],
        extra: &[(&'static str, OsString)],
    ) -> Tabs {
        let vars = Tabs::vars(session).into_iter().chain(extra.iter().cloned());
        let rappel = start_with(session, args, vars);
        let log = session.dir().join("tabs");
        let mut tabs = Tabs { rappel, log };
        tabs.wait_for_shells(session, 1);
        tabs
    }

    // Starts rappel hidden, as its user unit does, which starts the shell
    // of its first tab without showing the band.
    fn start_hidden(session: &mut Session, extra: &[(&'static str, OsString)]) -> Tabs {
        let vars = Tabs::vars(session)
            .into_iter()
            .chain(extra.iter().cloned())
            .chain([("RAPPEL_LOG", "info".into())]);
        let rappel = session
            .spawn_with_env("rappel", env!("CARGO_BIN_EXE_rappel"), ["run"], vars)
            .unwrap();
        let log = session.dir().join("tabs");
        let mut tabs = Tabs { rappel, log };
        tabs.wait_for_shells(session, 1);
        tabs
    }

    fn started(session: &Session) -> usize {
        fs::read_to_string(session.dir().join("log/rappel"))
            .unwrap_or_default()
            .matches("the shell started")
            .count()
    }

    fn shells(&self) -> Vec<Shell> {
        fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|line| {
                let (pid, dir) = line.split_once(' ').unwrap();
                Shell {
                    pid: pid.parse().unwrap(),
                    dir: PathBuf::from(dir),
                }
            })
            .collect()
    }

    // Asks the shell of the tab that shows for its pid and directory, by
    // typing the name of a script that appends both to a file.
    fn ask(&mut self, session: &mut Session) -> Shell {
        let before = self.shells().len();
        type_text(session, "tabs.sh\n");
        session
            .wait_for("the shell of the tab to answer", |_| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                Ok(self.shells().get(before).cloned())
            })
            .unwrap()
    }

    fn wait_for_shells(&mut self, session: &mut Session, count: usize) {
        session
            .wait_for("the shells to start", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                Ok((Tabs::started(session) >= count).then_some(()))
            })
            .unwrap();
    }
}

fn key(ch: char) -> u32 {
    match ch {
        'a'..='z' => LETTERS[usize::from(ch as u8 - b'a')],
        '1'..='9' => KEY_1 + u32::from(ch as u8 - b'1'),
        '0' => KEY_1 + 9,
        ' ' => KEY_SPACE,
        '.' => KEY_DOT,
        '-' => KEY_MINUS,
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

fn gone(pid: u32) -> bool {
    !Path::new(&format!("/proc/{pid}")).exists()
}

// Waits until a program that a shell runs leads the foreground group of
// its terminal, which the eighth field of the shell's stat names.
fn wait_busy(session: &mut Session, shell: u32) {
    let group = || {
        let stat = fs::read_to_string(format!("/proc/{shell}/stat")).ok()?;
        let (_, fields) = stat.rsplit_once(')')?;
        fields.split_whitespace().nth(5)?.parse::<i64>().ok()
    };
    session
        .wait_for("a program in the foreground", |_| {
            Ok(group()
                .filter(|&group| group != i64::from(shell))
                .map(|_| ()))
        })
        .unwrap();
}

// Waits until rappel has asked as many times as given, as its log counts,
// and has turned text input off for the question.
fn wait_asked(session: &mut Session, before: &str, times: usize) {
    let asked = format!("so rappel asks before it {before}");
    session
        .wait_for("rappel to ask", |session| {
            let log = fs::read_to_string(session.dir().join("log/rappel")).unwrap_or_default();
            Ok((log.matches(&asked).count() >= times).then_some(()))
        })
        .unwrap();
    wait_text_input_off(session);
}

// Waits until rappel has turned text input off, as GNOME Shell's input
// method shows. Until then keys pass through IBus, and a key that IBus
// still holds when text input turns off reaches rappel after the keys
// that follow it, which skip IBus.
fn wait_text_input_off(session: &mut Session) {
    session
        .wait_for("rappel to turn text input off", |session| {
            let off: bool = session.eval("Main.inputMethod._currentFocus === null")?;
            Ok(off.then_some(()))
        })
        .unwrap();
}

// Waits until rappel has asked for text input for a field, as GNOME
// Shell's input method shows, which tells that rappel took the keys that
// open the field. Until then a click can reach rappel before keys that
// IBus still holds. Without text input no key passes through IBus, so
// there is nothing to wait for.
fn wait_text_input_field(session: &mut Session) {
    session
        .wait_for("rappel to ask for text input for a field", |session| {
            let field: bool = session.eval(
                "Main.inputMethod._currentFocus === null
                    || Main.inputMethod._purpose === imports.gi.IBus.InputPurpose.FREE_FORM",
            )?;
            Ok(field.then_some(()))
        })
        .unwrap();
}

// The places of the tab bar of a band at the top of the screen, which puts
// the bar inside the line along its bottom edge, with the sizes of
// Chrome's tabs. `tab`, `stride` and `new_tab` hold for tabs whose titles
// are too long for the widest tab, which share one width.
struct Bar {
    left: f64,
    top: f64,
    width: f64,
}

impl Bar {
    fn of(session: &Session) -> Bar {
        let [x, y, width, height] = default_band(session).map(f64::from);
        let line = f64::from(BAND_LINE);
        Bar {
            left: x + line,
            top: y + height - line - BAR,
            width: width - 2.0 * line,
        }
    }

    fn stride(&self, count: usize) -> f64 {
        let end = self.width - 2.0 * (MARGIN + BUTTON);
        ((end - OVERLAP) / count as f64)
            .floor()
            .clamp(MIN_STRIDE, STRIDE)
    }

    fn tab(&self, index: usize, count: usize) -> (f64, f64) {
        let stride = self.stride(count);
        let left = self.left + index as f64 * stride;
        (left + (stride + OVERLAP) / 2.0, self.top + BAR / 2.0)
    }

    fn new_tab(&self, count: usize) -> (f64, f64) {
        let end = self.width - 2.0 * (MARGIN + BUTTON);
        let after = (count as f64 * self.stride(count) + OVERLAP).min(end);
        self.at(after + BUTTON / 2.0)
    }

    fn at(&self, x: f64) -> (f64, f64) {
        (self.left + x, self.top + BAR / 2.0)
    }
}

// Gives every shell a title too long for the widest tab, from the file that
// an interactive sh reads when it starts.
fn long_titles() -> (&'static str, OsString) {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/long-title.sh");
    ("ENV", file.into_os_string())
}

fn click(session: &Session, (x, y): (f64, f64), button: u32) {
    session.move_pointer(x, y).unwrap();
    session.hold_button(button).unwrap();
    session.release_button(button).unwrap();
}

// Counts the pixels of the band in the background of a tooltip, rgb(0, 0, 6)
// at 80% over the dark background of the terminal.
fn tooltip(session: &Session) -> usize {
    let frame = session.frame().unwrap();
    let [x, y, width, height] = default_band(session);
    (y..y + height)
        .flat_map(|row| (x..x + width).map(move |col| (col, row)))
        .filter(|&(col, row)| close(rgb(frame.pixel(col as u32, row as u32)), TOOLTIP))
        .count()
}

fn busctl(session: &mut Session, args: &[&str]) -> ExitStatus {
    let mut call = session
        .spawn(
            "busctl",
            "busctl",
            ["--user", "call", "io.rbk.rappel", "/io/rbk/rappel"]
                .iter()
                .chain(args),
        )
        .unwrap();
    session
        .wait_for("busctl", |_| Ok(call.exit_status()))
        .unwrap()
}

// Exercises the keys of the tabs on GNOME Shell.
// Simulates a user who opens a second tab, switches back and forth with
// Ctrl+Page Up and Down and with Alt and a digit, moves the second tab to
// the first place, closes a tab with Ctrl+Shift+W, and ends the shell of
// another with exit.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_switches_moves_and_closes_tabs_with_the_keys() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    // The first tab answers with its shell.
    let first = tabs.ask(&mut session);
    // Ctrl+Shift+T opens a second tab with a shell of its own, which then
    // shows.
    chord(&session, &ctrl_shift, KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    assert_ne!(second.pid, first.pid);
    // Ctrl+Page Up shows the first tab, and Alt+2 the second again.
    chord(&session, &[KEY_LEFTCTRL], KEY_PAGEUP);
    assert_eq!(tabs.ask(&mut session), first);
    chord(&session, &[KEY_LEFTALT], KEY_2);
    assert_eq!(tabs.ask(&mut session), second);
    // Ctrl+Shift+Page Up moves the second tab to the first place, where
    // Alt+1 finds it; Ctrl+Page Down then shows the other.
    chord(&session, &ctrl_shift, KEY_PAGEUP);
    chord(&session, &[KEY_LEFTALT], KEY_1);
    assert_eq!(tabs.ask(&mut session), second);
    chord(&session, &[KEY_LEFTCTRL], KEY_PAGEDOWN);
    assert_eq!(tabs.ask(&mut session), first);
    // Ctrl+Shift+W closes that tab: its shell ends, and the other shows.
    chord(&session, &ctrl_shift, KEY_W);
    session
        .wait_for("the shell of the closed tab to end", |_| {
            Ok(gone(first.pid).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), second);
    // A third tab whose shell exits closes, and the second shows again.
    chord(&session, &ctrl_shift, KEY_T);
    tabs.wait_for_shells(&mut session, 3);
    let third = tabs.ask(&mut session);
    type_text(&session, "exit\n");
    session
        .wait_for("the tab to close", |session| {
            Ok(logged(
                session.dir(),
                "the shell of a tab exited, so the tab closes",
            )
            .then_some(()))
        })
        .unwrap();
    assert!(gone(third.pid));
    assert_eq!(tabs.ask(&mut session), second);
}

// Exercises the key bindings of config.kdl, and their reload, on GNOME
// Shell.
// Simulates a user who binds Ctrl+Shift+N and Escape to a new tab and
// unbinds Ctrl+Shift+W, then takes the unbind out of the file while rappel
// runs: Escape still closes the tab list, Ctrl+Shift+N opens a tab, and
// Ctrl+Shift+W reaches the shell until the file is read again, when it
// closes the tab.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn follows_the_key_bindings_of_the_config_file() {
    logs();
    let mut session = session(1);
    let bind = "keys {\n    bind \"Ctrl+Shift+N\" { new-tab }\n    bind \"Escape\" { new-tab }\n";
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    // Start rappel with Ctrl+Shift+N bound and Ctrl+Shift+W unbound.
    configure(
        &session,
        &format!("{bind}    unbind \"Ctrl+Shift+W\"\n}}\n"),
    );
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    // Escape closes the tab list, which keeps its keys, and opens no tab.
    chord(&session, &ctrl_shift, KEY_O);
    session.press_key(KEY_ESC).unwrap();
    // Ctrl+Shift+N opens a second tab, which shows and answers, so the
    // list is closed; it is the only tab opened.
    chord(&session, &ctrl_shift, KEY_N);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    assert_ne!(second.pid, first.pid);
    assert_eq!(Tabs::started(&session), 2);
    // Ctrl+Shift+W goes to the shell, whose line Ctrl+U then empties, and
    // the tab stays.
    chord(&session, &ctrl_shift, KEY_W);
    chord(&session, &[KEY_LEFTCTRL], KEY_U);
    assert_eq!(tabs.ask(&mut session), second);
    // Take the unbind out, and wait for rappel to read the file again.
    configure(&session, &format!("{bind}}}\n"));
    session
        .wait_for("rappel to read the file again", |session| {
            Ok(logged(
                session.dir(),
                "rappel reads its settings again from this file",
            )
            .then_some(()))
        })
        .unwrap();
    // Ctrl+Shift+W now closes the second tab, and the first one shows.
    chord(&session, &ctrl_shift, KEY_W);
    session
        .wait_for("the shell of the closed tab to end", |_| {
            Ok(gone(second.pid).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), first);
}

// Exercises the question asked before busy tabs close, on GNOME Shell.
// Simulates a user who runs sleep in a second tab and closes it with
// Ctrl+Shift+W, keeps it with Escape, then closes it with Tab and Enter,
// and who then runs sleep in the first tab and runs `rappel quit`, keeps
// rappel with Escape, and runs it again and confirms.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn asks_before_closing_a_busy_tab() {
    logs();
    let mut session = session(1);
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    // Open a second tab and run sleep in it.
    chord(&session, &ctrl_shift, KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    type_text(&session, "sleep 100\n");
    wait_busy(&mut session, second.pid);
    // Ctrl+Shift+W asks rather than close the tab, and Escape keeps it.
    chord(&session, &ctrl_shift, KEY_W);
    wait_asked(&mut session, "closes the tab", 1);
    session.press_key(KEY_ESC).unwrap();
    // So Ctrl+Shift+W asks again. Tab moves the focus from Cancel to
    // Close, and Enter closes the tab, whose shell ends.
    chord(&session, &ctrl_shift, KEY_W);
    wait_asked(&mut session, "closes the tab", 2);
    assert!(!gone(second.pid));
    session.press_key(KEY_TAB).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    session
        .wait_for("the shell of the closed tab to end", |_| {
            Ok(gone(second.pid).then_some(()))
        })
        .unwrap();
    // The first tab shows, and Enter did not reach it.
    assert_eq!(tabs.ask(&mut session), first);
    // With sleep in the first tab, `rappel quit` returns while rappel asks
    // and runs on, and Escape keeps it.
    type_text(&session, "sleep 100\n");
    wait_busy(&mut session, first.pid);
    assert!(run(&mut session, "quit", &["quit"], None).success());
    wait_asked(&mut session, "quits", 1);
    assert!(!tabs.rappel.has_exited());
    session.press_key(KEY_ESC).unwrap();
    // A second quit asks again, and Close ends rappel.
    assert!(run(&mut session, "quit-again", &["quit"], None).success());
    wait_asked(&mut session, "quits", 2);
    assert!(!tabs.rappel.has_exited());
    session.press_key(KEY_TAB).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    session
        .wait_for("rappel to quit", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
}

// Exercises the tabs of the last run, restored on GNOME Shell.
// Simulates a user who opens a second tab, names it, changes its
// directory, which /bin/sh does not report, and quits with `rappel quit`,
// then a start of the user unit, hidden, a show, and another quit.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn restores_the_tabs_after_a_restart() {
    logs();
    let mut session = session(1);
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    let parent = first.dir.parent().unwrap().to_owned();
    // Open a second tab, name it and take its shell one directory up.
    chord(&session, &ctrl_shift, KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    chord(&session, &ctrl_shift, KEY_R);
    type_text(&session, "logs\n");
    type_text(&session, "cd ..\n");
    assert_eq!(tabs.ask(&mut session).dir, parent);
    // Quit: no tab is busy, so rappel quits at once, and the store keeps
    // both tabs, the name, the directory read from /proc and the active
    // tab.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("rappel to quit", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    let path = session.dir().join("state/rappel/rappel.db");
    let kept = Store::open(&path).unwrap().session().unwrap();
    assert_eq!(kept.tabs.len(), 2);
    assert_eq!(
        kept.tabs[0].panes[0].directory.as_deref(),
        Some(first.dir.as_path())
    );
    assert_eq!(kept.tabs[1].name.as_deref(), Some("logs"));
    assert_eq!(
        kept.tabs[1].panes[0].directory.as_deref(),
        Some(parent.as_path())
    );
    assert_eq!(kept.active, Some(kept.tabs[1].id));
    // A hidden start opens both tabs, and once the band shows, the second
    // one shows, in its directory.
    let mut tabs = Tabs::start_hidden(&mut session, &[]);
    tabs.wait_for_shells(&mut session, 2);
    assert!(logged(
        session.dir(),
        "rappel restores the tabs of its last run"
    ));
    assert!(busctl(&mut session, &["io.rbk.rappel", "Show", "a{sv}", "0"]).success());
    session
        .wait_for("the band to show", |session| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.map(|_| ()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session).dir, parent);
    // The tabs kept their ids: quitting again keeps the same session.
    assert!(run(&mut session, "quit-again", &["quit"], None).success());
    session
        .wait_for("rappel to quit again", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    assert_eq!(Store::open(&path).unwrap().session().unwrap(), kept);
}

// Exercises the splits of a tab restored on GNOME Shell.
// Simulates a user who splits the tab to the right, takes the new pane one
// directory up, splits it down, takes the newest pane one more directory
// up and moves the focus back to the pane above it, then quits with `rappel quit`, starts the user
// unit, hidden, shows the band and quits again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn restores_the_splits_of_a_tab_after_a_restart() {
    logs();
    let mut session = session(1);
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    let parent = first.dir.parent().unwrap().to_owned();
    // Split to the right, and take the shell of the new pane one directory
    // up.
    chord(&session, &ctrl_shift, KEY_E);
    tabs.wait_for_shells(&mut session, 2);
    type_text(&session, "cd ..\n");
    assert_eq!(tabs.ask(&mut session).dir, parent);
    // Split that pane down, take the shell of the newest pane one more
    // directory up, and move the focus back to the pane above it.
    let top = parent.parent().unwrap().to_owned();
    chord(&session, &ctrl_shift, KEY_D);
    tabs.wait_for_shells(&mut session, 3);
    type_text(&session, "cd ..\n");
    assert_eq!(tabs.ask(&mut session).dir, top);
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTMETA], KEY_UP);
    assert_eq!(tabs.ask(&mut session).dir, parent);
    // Quit: no pane is busy, so rappel quits at once, and the store keeps
    // the three panes with their directories, the splits and the focus.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("rappel to quit", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    let path = session.dir().join("state/rappel/rappel.db");
    let kept = Store::open(&path).unwrap().session().unwrap();
    let [tab] = kept.tabs.as_slice() else {
        panic!("the store keeps {} tabs", kept.tabs.len());
    };
    let dirs: Vec<_> = tab
        .panes
        .iter()
        .map(|pane| pane.directory.as_deref())
        .collect();
    assert_eq!(
        dirs,
        [
            Some(first.dir.as_path()),
            Some(parent.as_path()),
            Some(top.as_path())
        ]
    );
    let split = |direction, first, second| SavedLayout::Split {
        direction,
        share: 0.5,
        first: Box::new(first),
        second: Box::new(second),
    };
    let lower = split(
        SavedDirection::Down,
        SavedLayout::Pane(1),
        SavedLayout::Pane(2),
    );
    assert_eq!(
        tab.layout,
        split(SavedDirection::Right, SavedLayout::Pane(0), lower)
    );
    assert_eq!(tab.focused, 1);
    // A hidden start opens the three panes, and once the band shows, the
    // keys go to the pane that had the focus.
    let mut tabs = Tabs::start_hidden(&mut session, &[]);
    tabs.wait_for_shells(&mut session, 3);
    assert!(busctl(&mut session, &["io.rbk.rappel", "Show", "a{sv}", "0"]).success());
    session
        .wait_for("the band to show", |session| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.map(|_| ()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session).dir, parent);
    // The panes kept their places and the splits their shares: quitting
    // again keeps the same session.
    assert!(run(&mut session, "quit-again", &["quit"], None).success());
    session
        .wait_for("rappel to quit again", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    assert_eq!(Store::open(&path).unwrap().session().unwrap(), kept);
}

// Exercises the Claude Code session that rappel keeps at each status
// report, on GNOME Shell.
// Simulates a user who turns resume-claude-sessions-on-start on and runs
// Claude Code in a tab while the band shows, here a script that keeps a
// sessions file and reports its status as Claude Code does, then ends
// it: the store holds the session with no hide and no quit, as a crash
// leaves it, and holds none once the shell is back.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_the_claude_code_session_at_its_status_reports() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "confirm-close #false\nresume-claude-sessions-on-start #true\n",
    );
    let extra = [(
        "CLAUDE_CONFIG_DIR",
        session.dir().join("claude").into_os_string(),
    )];
    let mut tabs = Tabs::start(&mut session, &extra);
    let shell = tabs.ask(&mut session);
    let path = session.dir().join("state/rappel/rappel.db");
    let kept = || {
        let tab = Store::open(&path)
            .ok()?
            .session()
            .ok()?
            .tabs
            .into_iter()
            .next()?;
        Some(tab.panes.into_iter().next()?.claude_session)
    };
    // Run Claude Code, which reports that it is idle: the store keeps its
    // session while the band shows.
    type_text(&session, "claude\n");
    wait_busy(&mut session, shell.pid);
    session
        .wait_for("the session in the store", |_| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            let session = Some(Some(CLAUDE_SESSION.to_owned()));
            Ok((kept() == session).then_some(()))
        })
        .unwrap();
    // End Claude Code: once the shell is back, the store keeps no session.
    type_text(&session, "\n");
    session
        .wait_for("the session to go", |_| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            Ok((kept() == Some(None)).then_some(()))
        })
        .unwrap();
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("rappel to quit", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
}

// Exercises the resume of a Claude Code session after a restart, on
// GNOME Shell.
// Simulates a user who turns resume-claude-sessions-on-start on with a
// first prompt that holds a quote and a backslash, runs Claude Code in a
// tab, here a script that keeps a sessions file and the conversation of
// its session as Claude Code does, and quits, then a start of the user
// unit, hidden, whose restored tab resumes the session with the prompt
// as one argument once its shell turns bracketed paste on, as the line
// editor of bash does at its prompt, and logs the session with the name
// of its file.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn resumes_the_claude_code_session_of_a_restored_tab() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "confirm-close #false\nresume-claude-sessions-on-start #true\n\
         resume-claude-sessions-prompt \"go on, it's \\\\ done\"\n",
    );
    let config = session.dir().join("claude");
    let log = session.dir().join("claude.log");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let extra = [
        ("CLAUDE_CONFIG_DIR", config.clone().into_os_string()),
        ("CLAUDE_LOG", log.clone().into_os_string()),
        ("ENV", fixtures.join("bracketed.sh").into_os_string()),
    ];
    let mut tabs = Tabs::start(&mut session, &extra);
    let shell = tabs.ask(&mut session);
    // Run Claude Code, which leads the foreground of the tab and keeps the
    // file of its session.
    type_text(&session, "claude\n");
    wait_busy(&mut session, shell.pid);
    session
        .wait_for("the sessions file", |_| {
            let json = |file: &fs::DirEntry| file.path().extension() == Some("json".as_ref());
            Ok(fs::read_dir(config.join("sessions"))
                .ok()
                .and_then(|mut files| files.find(|file| file.as_ref().is_ok_and(json)))
                .map(|_| ()))
        })
        .unwrap();
    // Quit: the store keeps the session of the tab.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("rappel to quit", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    let path = session.dir().join("state/rappel/rappel.db");
    let kept = Store::open(&path).unwrap().session().unwrap();
    assert_eq!(
        kept.tabs[0].panes[0].claude_session.as_deref(),
        Some(CLAUDE_SESSION)
    );
    // A hidden start restores the tab, which types `claude --resume` with
    // the session once its shell turned bracketed paste on.
    let mut tabs = Tabs::start_hidden(&mut session, &extra);
    let resumed = format!("--resume\n{CLAUDE_SESSION}\n--\ngo on, it's \\ done\n");
    session
        .wait_for("the session to resume", |_| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            Ok(fs::read_to_string(&log)
                .ok()
                .filter(|text| *text == resumed)
                .map(|_| ()))
        })
        .unwrap();
    // The log tells which tab resumes the session, and the session with
    // its name once Claude Code reports it.
    let restored = format!("session={CLAUDE_SESSION}");
    assert!(logged_line(session.dir(), &["tab=1", &restored]));
    let named = [
        "resumed its Claude Code session",
        &restored,
        "name=\"tabs-1a\"",
    ];
    session
        .wait_for("the resumed session in the log", |session| {
            Ok(logged_line(session.dir(), &named).then_some(()))
        })
        .unwrap();
    assert!(run(&mut session, "quit-again", &["quit"], None).success());
    session
        .wait_for("rappel to quit again", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    // The later reads, as the quit keeps the tabs, log it no more.
    let log = fs::read_to_string(session.dir().join("log/rappel")).unwrap();
    assert_eq!(log.matches("resumed its Claude Code session").count(), 1);
}

// Exercises the warnings about the Claude Code sessions that rappel does
// not resume, on GNOME Shell.
// Simulates a user who turns resume-claude-sessions-on-start on and quits
// while Claude Code runs a background session, which rappel does not
// resume, then while it runs a session that rappel keeps, and starts
// rappel four times more: with a shell that turns no bracketed paste on,
// into which the user types, with the same shell left alone, with a Claude
// Code that fails to start, and after the conversation of the session is
// gone. The log tells the reason each time.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn warns_of_the_claude_code_sessions_that_it_does_not_resume() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "confirm-close #false\nresume-claude-sessions-on-start #true\n",
    );
    let config = session.dir().join("claude");
    let vars = [("CLAUDE_CONFIG_DIR", config.clone().into_os_string())];
    let background = [vars[0].clone(), ("CLAUDE_KIND", "bg".into())];
    let quit = |session: &mut Session, tabs: &mut Tabs, name: &str| {
        assert!(run(session, name, &["quit"], None).success());
        session
            .wait_for("rappel to quit", |_| {
                Ok(tabs.rappel.has_exited().then_some(()))
            })
            .unwrap();
    };
    let wait_warned = |session: &mut Session, parts: &[&str]| {
        let parts = [&["WARN"], parts].concat();
        session
            .wait_for("the warning", |session| {
                Ok(logged_line(session.dir(), &parts).then_some(()))
            })
            .unwrap();
    };
    // Run Claude Code with a background session, which its report makes
    // rappel read, and quit: rappel warns that the pane has none to resume.
    let mut tabs = Tabs::start(&mut session, &background);
    type_text(&session, "claude\n");
    session
        .wait_for("rappel to read the sessions file", |session| {
            let read = ["names no session that rappel can resume"];
            Ok(logged_line(session.dir(), &read).then_some(()))
        })
        .unwrap();
    quit(&mut session, &mut tabs, "quit-background");
    let unknown = ["finds no session to resume", "tab=1 pane=1"];
    wait_warned(&mut session, &unknown);
    // Run it with a session of the terminal, and quit once the store keeps
    // the session: this quit warns of nothing.
    let mut tabs = Tabs::start(&mut session, &vars);
    type_text(&session, "claude\n");
    let path = session.dir().join("state/rappel/rappel.db");
    session
        .wait_for("the session in the store", |_| {
            let kept = Store::open(&path)
                .ok()
                .and_then(|store| store.session().ok());
            let kept = kept.and_then(|kept| kept.tabs.into_iter().next());
            let kept = kept.and_then(|tab| tab.panes.into_iter().next()?.claude_session);
            Ok((kept.as_deref() == Some(CLAUDE_SESSION)).then_some(()))
        })
        .unwrap();
    quit(&mut session, &mut tabs, "quit-kept");
    assert!(!logged_line(session.dir(), &unknown[..1]));
    let kept = session.dir().join("kept.db");
    fs::copy(&path, &kept).unwrap();
    // Start rappel again and type into the restored tab, whose shell never
    // turns bracketed paste on: rappel names the session that it leaves.
    let id = format!("session={CLAUDE_SESSION}");
    let mut tabs = Tabs::start(&mut session, &vars);
    type_text(&session, "\n");
    wait_warned(&mut session, &["input came before", "tab=1 pane=1", &id]);
    quit(&mut session, &mut tabs, "quit-typed");
    // Start it hidden and leave the tab alone: the time runs out.
    let mut tabs = Tabs::start_hidden(&mut session, &vars);
    wait_warned(
        &mut session,
        &["did not wait for input in time", "tab=1 pane=1", &id],
    );
    quit(&mut session, &mut tabs, "quit-late");
    // Start it with a Claude Code that fails: rappel types the command, and
    // a quit after the 30 s in which it keeps the session finds none, so
    // the store loses the session.
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let failing = [
        vars[0].clone(),
        ("CLAUDE_FAILS", "1".into()),
        ("ENV", fixtures.join("bracketed.sh").into_os_string()),
    ];
    let mut tabs = Tabs::start_hidden(&mut session, &failing);
    std::thread::sleep(Duration::from_secs(31));
    quit(&mut session, &mut tabs, "quit-failed");
    wait_warned(&mut session, &["so rappel forgets it", &id]);
    assert!(!logged_line(session.dir(), &["resumes nothing"]));
    // Put the session back, remove its conversation and start it again.
    fs::copy(&kept, &path).unwrap();
    fs::remove_dir_all(config.join("projects")).unwrap();
    let mut tabs = Tabs::start_hidden(&mut session, &vars);
    wait_warned(&mut session, &["keeps no conversation", &id]);
    quit(&mut session, &mut tabs, "quit-gone");
}

// Exercises the resume of a Claude Code session in a split pane after a
// restart, on GNOME Shell.
// Simulates a user who turns resume-claude-sessions-on-start on, splits
// the tab to the right and runs Claude Code in the new pane, here a
// script that keeps a sessions file and the conversation of its session
// as Claude Code does, and quits, then a start of the user unit, hidden,
// whose restored tab resumes the session in the second pane alone and
// keeps it there.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn resumes_the_claude_code_session_of_a_restored_split_pane() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "confirm-close #false\nresume-claude-sessions-on-start #true\n",
    );
    let config = session.dir().join("claude");
    let log = session.dir().join("claude.log");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let extra = [
        ("CLAUDE_CONFIG_DIR", config.clone().into_os_string()),
        ("CLAUDE_LOG", log.clone().into_os_string()),
        ("ENV", fixtures.join("bracketed.sh").into_os_string()),
    ];
    let mut tabs = Tabs::start(&mut session, &extra);
    tabs.ask(&mut session);
    // Split to the right, and run Claude Code in the new pane, where it
    // leads the foreground and keeps the file of its session.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_E);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    type_text(&session, "claude\n");
    wait_busy(&mut session, second.pid);
    session
        .wait_for("the sessions file", |_| {
            let json = |file: &fs::DirEntry| file.path().extension() == Some("json".as_ref());
            Ok(fs::read_dir(config.join("sessions"))
                .ok()
                .and_then(|mut files| files.find(|file| file.as_ref().is_ok_and(json)))
                .map(|_| ()))
        })
        .unwrap();
    // Quit: the store keeps the session in the second pane, and none in
    // the first.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("rappel to quit", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    let path = session.dir().join("state/rappel/rappel.db");
    let sessions = || {
        let kept = Store::open(&path).unwrap().session().unwrap();
        let [tab] = kept.tabs.as_slice() else {
            panic!("the store keeps {} tabs", kept.tabs.len());
        };
        tab.panes
            .iter()
            .map(|pane| pane.claude_session.clone())
            .collect::<Vec<_>>()
    };
    let kept = [None, Some(CLAUDE_SESSION.to_owned())];
    assert_eq!(sessions(), kept);
    // A hidden start restores both panes, and the second one types
    // `claude --resume` with the session once its shell turned bracketed
    // paste on.
    let mut tabs = Tabs::start_hidden(&mut session, &extra);
    tabs.wait_for_shells(&mut session, 2);
    let resumed = format!("--resume\n{CLAUDE_SESSION}\n");
    session
        .wait_for("the session to resume", |_| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            Ok(fs::read_to_string(&log)
                .ok()
                .filter(|text| *text == resumed)
                .map(|_| ()))
        })
        .unwrap();
    // The log tells that the second pane of the first tab resumes the
    // session, and that the restored pane resumed it once Claude Code
    // reports it.
    let restored = format!("session={CLAUDE_SESSION}");
    assert!(logged_line(session.dir(), &["tab=1", "pane=2", &restored]));
    let named = [
        "a restored pane resumed its Claude Code session",
        &restored,
        "name=\"tabs-1a\"",
    ];
    session
        .wait_for("the resumed session in the log", |session| {
            Ok(logged_line(session.dir(), &named).then_some(()))
        })
        .unwrap();
    // Quit again: the first pane typed nothing, and the store keeps the
    // session in the second pane alone.
    assert!(run(&mut session, "quit-again", &["quit"], None).success());
    session
        .wait_for("rappel to quit again", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    assert_eq!(fs::read_to_string(&log).unwrap(), resumed);
    assert_eq!(sessions(), kept);
}

// Exercises the shell-integration setting, on GNOME Shell.
// Simulates a user of bash with a ~/.bashrc of their own, who turns the
// setting off while rappel runs and opens another tab.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn loads_the_shell_integration_until_it_is_off() {
    logs();
    let mut session = session(1);
    let home = session.dir().join("home");
    let log = home.join("loaded");
    // The ~/.bashrc holds a command that tells whether ssh is the function
    // of the integration.
    let bashrc = "loaded() { [[ $(type -t ssh) == function ]]; echo $? >>~/loaded; }\n";
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join(".bashrc"), bashrc).unwrap();
    let mut tabs = Tabs::start(&mut session, &[("SHELL", "/bin/bash".into())]);
    let ask = |session: &mut Session, answers: &str| {
        type_text(session, "loaded\n");
        session
            .wait_for("the shell to answer", |_| {
                let text = fs::read_to_string(&log).unwrap_or_default();
                Ok((text.len() >= answers.len()).then_some(text))
            })
            .unwrap()
    };
    // The first tab has it, after the ~/.bashrc.
    assert_eq!(ask(&mut session, "0\n"), "0\n");
    // Turn it off, and wait for rappel to read the file.
    configure(&session, "shell-integration #false\n");
    session
        .wait_for("rappel to read the file", |session| {
            Ok(logged(
                session.dir(),
                "rappel reads its settings again from this file",
            )
            .then_some(()))
        })
        .unwrap();
    // A new tab starts bash as it is.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    assert_eq!(ask(&mut session, "0\n1\n"), "0\n1\n");
}

// Exercises the resume of a program through OSC 7577 after a restart, on
// GNOME Shell.
// Simulates a user who turns resume-programs-on-start on and runs a
// program in a tab, here a script that reports, as Copilot CLI does, a
// command that resumes it with arguments and a directory of its choice,
// and quits, then a start of the user unit, hidden, whose restored tab
// runs the command in that directory, each element one argument, once its
// shell turns bracketed paste on, and keeps it again once the resumed
// program reports it.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn resumes_the_program_of_a_restored_tab() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "confirm-close #false\nresume-programs-on-start #true\n",
    );
    let log = session.dir().join("resumable.log");
    let dir = session.dir().join("project");
    fs::create_dir_all(&dir).unwrap();
    let dir = dir.canonicalize().unwrap();
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let extra = [
        ("RESUMABLE_LOG", log.clone().into_os_string()),
        ("RESUMABLE_DIR", dir.clone().into_os_string()),
        ("ENV", fixtures.join("bracketed.sh").into_os_string()),
    ];
    let reported = "a program in a pane tells rappel how to resume it";
    let mut tabs = Tabs::start(&mut session, &extra);
    let shell = tabs.ask(&mut session);
    // Run the program, which reports how to resume it and waits for input.
    type_text(&session, "resumable\n");
    wait_busy(&mut session, shell.pid);
    session
        .wait_for("the report of the program", |session| {
            Ok(logged(session.dir(), reported).then_some(()))
        })
        .unwrap();
    // Quit: the store keeps the command of the tab.
    let quit = |session: &mut Session, tabs: &mut Tabs, name: &str| {
        assert!(run(session, name, &["quit"], None).success());
        session
            .wait_for("rappel to quit", |_| {
                Ok(tabs.rappel.has_exited().then_some(()))
            })
            .unwrap();
        let path = session.dir().join("state/rappel/rappel.db");
        Store::open(&path).unwrap().session().unwrap().tabs[0].panes[0]
            .resume
            .clone()
    };
    let wanted = Resume {
        command: ["resumable", "--resume", "two words", ""]
            .map(String::from)
            .to_vec(),
        directory: Some(dir.clone()),
        reported: true,
        user: fs::metadata(&dir).unwrap().uid(),
    };
    assert_eq!(quit(&mut session, &mut tabs, "quit"), Some(wanted.clone()));
    // A hidden start restores the tab, which runs the command in its
    // directory once its shell turned bracketed paste on.
    let mut tabs = Tabs::start_hidden(&mut session, &extra);
    let resumed = format!("{} [--resume][two words][]", dir.display());
    session
        .wait_for("the program to resume", |_| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            let text = fs::read_to_string(&log).unwrap_or_default();
            Ok((text.lines().count() == 2).then_some(()))
        })
        .unwrap();
    let text = fs::read_to_string(&log).unwrap();
    assert_eq!(text.lines().last(), Some(resumed.as_str()), "{text}");
    assert!(logged(
        session.dir(),
        "rappel resumes the program of a restored pane once its shell waits for input"
    ));
    // The resumed program reports again, so the store keeps its command
    // through the next quit.
    session
        .wait_for("the report of the resumed program", |session| {
            let log = fs::read_to_string(session.dir().join("log/rappel")).unwrap_or_default();
            Ok((log.matches(reported).count() >= 2).then_some(()))
        })
        .unwrap();
    assert_eq!(quit(&mut session, &mut tabs, "quit-again"), Some(wanted));
}

// Exercises a confirmed rappel restart on GNOME Shell.
// Simulates a user who takes the shell of the first tab one directory up,
// which /bin/sh does not report, runs sleep in a second tab, runs `rappel
// restart` from outside rappel, which asks, and confirms: rappel keeps its
// name and exits with the status that has systemd start it again, and the
// store keeps both tabs, the directory read from /proc and the active tab.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_the_tabs_through_a_confirmed_restart() {
    logs();
    let mut session = session(1);
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    let parent = first.dir.parent().unwrap().to_owned();
    // Take the shell of the first tab one directory up.
    type_text(&session, "cd ..\n");
    assert_eq!(tabs.ask(&mut session).dir, parent);
    // Open a second tab and run sleep in it.
    chord(&session, &ctrl_shift, KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    type_text(&session, "sleep 100\n");
    wait_busy(&mut session, second.pid);
    // rappel restart from outside rappel finds the second tab busy, so
    // rappel asks and runs on. Tab moves the focus from Cancel to Close,
    // and Enter restarts rappel.
    assert!(run(&mut session, "restart", &["restart"], None).success());
    wait_asked(&mut session, "restarts", 1);
    assert!(!tabs.rappel.has_exited());
    session.press_key(KEY_TAB).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    let status = session
        .wait_for("rappel to restart", |_| Ok(tabs.rappel.exit_status()))
        .unwrap();
    assert_eq!(status.code(), Some(75));
    assert!(logged(
        session.dir(),
        "rappel keeps its name until it exits"
    ));
    assert!(!logged(session.dir(), "rappel gave up its name"));
    // The store keeps both tabs, the directory of the first one read from
    // /proc, and the second tab as the active one.
    let path = session.dir().join("state/rappel/rappel.db");
    let kept = Store::open(&path).unwrap().session().unwrap();
    assert_eq!(kept.tabs.len(), 2);
    assert_eq!(
        kept.tabs[0].panes[0].directory.as_deref(),
        Some(parent.as_path())
    );
    assert_eq!(
        kept.tabs[1].panes[0].directory.as_deref(),
        Some(second.dir.as_path())
    );
    assert_eq!(kept.active, Some(kept.tabs[1].id));
}

// Exercises the starts that keep no tabs, on GNOME Shell.
// Simulates window mode, which ends with its shell, and the band with
// `restore-tabs #false`, which quits with `rappel quit`.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn keeps_no_tabs_in_window_mode_or_with_restore_tabs_off() {
    logs();
    let mut session = session(1);
    let state = session.dir().join("state/rappel");
    // Window mode runs and ends without making the store.
    let mut tabs = Tabs::start_with(&mut session, &["--window"], &[]);
    tabs.ask(&mut session);
    type_text(&session, "exit\n");
    session
        .wait_for("window mode to end", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    assert!(!state.exists());
    // So does the band with restore-tabs off.
    configure(&session, "restore-tabs #false\n");
    let mut tabs = Tabs::start(&mut session, &[]);
    tabs.ask(&mut session);
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("rappel to quit", |_| {
            Ok(tabs.rappel.has_exited().then_some(()))
        })
        .unwrap();
    assert!(!state.exists());
}

// Exercises the directory of a new tab on GNOME Shell.
// Simulates a user who changes the directory of the shell, which sends no
// OSC 7, and opens a tab.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_a_tab_in_the_directory_of_the_current_one() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    // Go up one directory, and wait until the shell answers from there.
    type_text(&session, "cd ..\n");
    let moved = tabs.ask(&mut session);
    assert_eq!(moved.dir, first.dir.parent().unwrap());
    // Open a tab: its shell starts there too, as /proc gives it for the
    // shell of the first tab.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    assert_ne!(second.pid, first.pid);
    assert_eq!(second.dir, first.dir.parent().unwrap());
}

// Exercises the pointer on the tab bar on GNOME Shell.
// Simulates tabs whose shells set titles too long for the widest tab,
// clicks on the new-tab button and on a tab, steps of the wheel over the
// bar, and clicks with the middle button on the active tab and on another
// one.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn switches_and_closes_tabs_with_the_pointer() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[long_titles()]);
    let bar = Bar::of(&session);
    let first = tabs.ask(&mut session);
    // The new-tab button after the only tab opens a second and a third.
    click(&session, bar.new_tab(1), BTN_LEFT);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    click(&session, bar.new_tab(2), BTN_LEFT);
    tabs.wait_for_shells(&mut session, 3);
    let third = tabs.ask(&mut session);
    // A click on the first tab shows it.
    click(&session, bar.tab(0, 3), BTN_LEFT);
    assert_eq!(tabs.ask(&mut session), first);
    // A step of the wheel down over the bar shows the next tab, and one up
    // the previous; up at the first tab stays there.
    session.scroll(1).unwrap();
    assert_eq!(tabs.ask(&mut session), second);
    session.scroll(-1).unwrap();
    assert_eq!(tabs.ask(&mut session), first);
    session.scroll(-1).unwrap();
    assert_eq!(tabs.ask(&mut session), first);
    // The middle button closes it, and the second tab takes its place.
    click(&session, bar.tab(0, 3), BTN_MIDDLE);
    session
        .wait_for("the first shell to end", |_| {
            Ok(gone(first.pid).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), second);
    // The middle button closes the third tab, which does not show.
    click(&session, bar.tab(1, 2), BTN_MIDDLE);
    session
        .wait_for("the third shell to end", |_| {
            Ok(gone(third.pid).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), second);
}

// Exercises dragging a tab on GNOME Shell.
// Simulates three tabs whose shells set titles too long for the widest
// tab, the first pressed with the left button, dragged right past the
// middle of the second in steps, and released: the two swap, and the
// dragged tab still shows.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn reorders_the_tabs_with_a_drag() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[long_titles()]);
    let bar = Bar::of(&session);
    let first = tabs.ask(&mut session);
    // Open a second and a third tab.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 3);
    let third = tabs.ask(&mut session);
    // Press the first tab, which shows it, drag it 1.2 tabs to the right
    // and release it.
    let (x, y) = bar.tab(0, 3);
    session.move_pointer(x, y).unwrap();
    session.hold_button(BTN_LEFT).unwrap();
    for step in 1..=12 {
        let moved = bar.stride(3) * f64::from(step) / 10.0;
        session.move_pointer(x + moved, y).unwrap();
    }
    session.release_button(BTN_LEFT).unwrap();
    // The dragged tab shows, and is the second now.
    assert_eq!(tabs.ask(&mut session), first);
    chord(&session, &[KEY_LEFTALT], KEY_1);
    assert_eq!(tabs.ask(&mut session), second);
    chord(&session, &[KEY_LEFTALT], KEY_2);
    assert_eq!(tabs.ask(&mut session), first);
    chord(&session, &[KEY_LEFTALT], KEY_3);
    assert_eq!(tabs.ask(&mut session), third);
}

// Exercises tabs that fit their titles on GNOME Shell.
// Simulates three tabs whose programs set a title of one letter, a title
// too long for the widest tab and another letter, and clicks on each tab
// and on the new-tab button where those widths put them.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn clicks_tabs_where_their_titles_put_them() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let bar = Bar::of(&session);
    // Title the first tab with a letter, which gives it the narrowest
    // tab, 64 px, open a second with a title too long for the widest tab,
    // 256 px, and a third with a letter.
    type_text(&session, "title.sh a\n");
    let first = tabs.ask(&mut session);
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    type_text(
        &session,
        "title.sh a-title-too-long-for-the-widest-tab-of-the-bar\n",
    );
    let second = tabs.ask(&mut session);
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 3);
    type_text(&session, "title.sh b\n");
    let third = tabs.ask(&mut session);
    // The tabs overlap by 18 px, so they start at 0, 46 and 284 px; a
    // click in the middle of each shows it.
    click(&session, bar.at(32.0), BTN_LEFT);
    assert_eq!(tabs.ask(&mut session), first);
    click(&session, bar.at(46.0 + 128.0), BTN_LEFT);
    assert_eq!(tabs.ask(&mut session), second);
    click(&session, bar.at(284.0 + 32.0), BTN_LEFT);
    assert_eq!(tabs.ask(&mut session), third);
    // The new-tab button follows the last tab, which ends at 348 px, and
    // opens a fourth tab.
    click(&session, bar.at(348.0 + BUTTON / 2.0), BTN_LEFT);
    tabs.wait_for_shells(&mut session, 4);
}

// Exercises the tooltip of a tab on GNOME Shell: the whole title of a tab
// that cuts it shows while the pointer rests on the tab, a key press hides
// it until the pointer moves again, and it goes when the pointer leaves
// the tab.
// Simulates a tab titled with a letter, which fits, a second one titled
// too long for the widest tab, the pointer resting on each, a key typed
// while the tooltip shows, a motion on the tab, and then a move into the
// terminal.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_whole_title_of_a_cut_tab_in_a_tooltip() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let bar = Bar::of(&session);
    // Title the first tab with a letter, which gives it the narrowest tab,
    // and open a second with a title too long for the widest tab, which
    // starts at 46 px.
    type_text(&session, "title.sh a\n");
    tabs.ask(&mut session);
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    type_text(
        &session,
        "title.sh a-title-too-long-for-the-widest-tab-of-the-bar\n",
    );
    tabs.ask(&mut session);
    // The pointer resting on the first tab shows no tooltip.
    let (x, y) = bar.at(32.0);
    session.move_pointer(x, y).unwrap();
    thread::sleep(Duration::from_secs(1));
    assert_eq!(tooltip(&session), 0);
    // Resting on the second tab, it shows the whole title in a tooltip.
    let (x, y) = bar.at(46.0 + 128.0);
    session.move_pointer(x, y).unwrap();
    session
        .wait_for("the tooltip", |session| {
            Ok((tooltip(session) > 50).then_some(()))
        })
        .unwrap();
    // A key typed while it shows hides it, and it stays hidden while the
    // pointer rests.
    type_text(&session, "x");
    session
        .wait_for("no tooltip after a key", |session| {
            Ok((tooltip(session) == 0).then_some(()))
        })
        .unwrap();
    thread::sleep(Duration::from_secs(1));
    assert_eq!(tooltip(&session), 0);
    // A motion on the tab brings it back.
    session.move_pointer(x + 4.0, y).unwrap();
    session
        .wait_for("the tooltip again", |session| {
            Ok((tooltip(session) > 50).then_some(()))
        })
        .unwrap();
    // Into the terminal the tooltip goes.
    session.move_pointer(x, y - 100.0).unwrap();
    session
        .wait_for("no tooltip", |session| {
            Ok((tooltip(session) == 0).then_some(()))
        })
        .unwrap();
}

// Exercises the tab list and the turn of the descender on its button on
// GNOME Shell.
// Simulates two tabs whose programs set the titles alpha-one and beta-two,
// the list opened with Ctrl+Shift+O and closed with Escape, then opened
// again with a click on the tab-list button, filtered by typing alp, and
// chosen with Enter.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn switches_through_the_tab_list_with_a_filter() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    // Title the first tab, open a second one and title it too.
    type_text(&session, "title.sh alpha-one\n");
    let first = tabs.ask(&mut session);
    chord(&session, &ctrl_shift, KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    type_text(&session, "title.sh beta-two\n");
    let second = tabs.ask(&mut session);
    // While the list shows, typed keys go to it and not to the shell:
    // Escape closes it, and the second tab still shows.
    chord(&session, &ctrl_shift, KEY_O);
    type_text(&session, "xyz");
    session.press_key(KEY_ESC).unwrap();
    assert_eq!(tabs.ask(&mut session), second);
    // A click on the tab-list button opens the list and turns the
    // descender on the button half a turn, at once, since the harness
    // turns the animations off. A pixel at the lower right of the rope
    // ring, 9 px into the icon of 16 px and 13 px down, changes from the
    // ink to the fill of the button as the plate turns off it. Captures
    // leave the pointer out.
    let bar = Bar::of(&session);
    let button = bar.at(bar.width - MARGIN - BUTTON / 2.0);
    let ring = ((button.0 + 1.0) as u32, (button.1 + 5.5) as u32);
    let rest = rgb(session.frame().unwrap().pixel(ring.0, ring.1));
    let turned = |pixel: [u8; 3]| pixel.iter().zip(rest).any(|(a, b)| a.abs_diff(b) > 100);
    click(&session, button, BTN_LEFT);
    session
        .wait_for("the descender to turn", |session| {
            let pixel = rgb(session.frame()?.pixel(ring.0, ring.1));
            Ok(turned(pixel).then_some(()))
        })
        .unwrap();
    // Typing alp leaves the first tab alone in the list, and Enter shows
    // it, closes the list and turns the descender back.
    type_text(&session, "alp\n");
    assert_eq!(tabs.ask(&mut session), first);
    session
        .wait_for("the descender to turn back", |session| {
            let pixel = rgb(session.frame()?.pixel(ring.0, ring.1));
            Ok((!turned(pixel)).then_some(()))
        })
        .unwrap();
}

// Exercises the menu of a tab on GNOME Shell.
// Simulates a right click on the only tab of a band at the top, letters
// typed while the menu shows and a click on New Tab; then right clicks on
// the first tab while the second shows, followed by Escape, by a click
// beside the menu, and by Down three times and Enter, which choose Close;
// then a right click and Escape; then a right click on a tab whose shell
// ends while its menu shows.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_and_closes_tabs_from_the_menu_of_a_tab() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let bar = Bar::of(&session);
    let first = tabs.ask(&mut session);
    // The bar is under the terminal, so the menu grows up from the
    // pointer: 1 px of border, 6 px of padding and three rows of 32 px,
    // New Tab, Rename and Close, 110 px in all.
    let (x, y) = bar.at(32.0);
    let new_tab = (x + 47.0, y - 110.0 + 7.0 + 16.0);
    let close = (new_tab.0, new_tab.1 + 64.0);
    // A right click on the tab opens its menu, which turns text input off
    // and takes the letters typed, and a click on New Tab opens a second
    // tab, which shows.
    click(&session, (x, y), BTN_RIGHT);
    wait_text_input_off(&mut session);
    type_text(&session, "xyz");
    click(&session, new_tab, BTN_LEFT);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    assert_ne!(second, first);
    // The shell of the first tab got none of the letters, so it answers.
    chord(&session, &[KEY_LEFTALT], KEY_1);
    assert_eq!(tabs.ask(&mut session), first);
    // With the second tab shown, a right click on the first opens its
    // menu without showing it, so the second tab still shows after
    // Escape.
    chord(&session, &[KEY_LEFTALT], KEY_2);
    assert_eq!(tabs.ask(&mut session), second);
    click(&session, (x, y), BTN_RIGHT);
    wait_text_input_off(&mut session);
    session.press_key(KEY_ESC).unwrap();
    assert_eq!(tabs.ask(&mut session), second);
    // A left click on the first tab beside the menu, which starts at the
    // pointer, closes the menu and goes nowhere else: the second tab
    // still shows.
    click(&session, (x, y), BTN_RIGHT);
    click(&session, (x - 10.0, y), BTN_LEFT);
    assert_eq!(tabs.ask(&mut session), second);
    // Down three times and Enter in the menu of the first tab close it;
    // the second tab still shows.
    click(&session, (x, y), BTN_RIGHT);
    wait_text_input_off(&mut session);
    for _ in 0..3 {
        session.press_key(KEY_DOWN).unwrap();
    }
    session.press_key(KEY_ENTER).unwrap();
    session
        .wait_for("the first shell to end", |_| {
            Ok(gone(first.pid).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), second);
    // Escape closes the menu without choosing, and keys reach the shell
    // again; the pointer over Close only selects it.
    click(&session, (x, y), BTN_RIGHT);
    wait_text_input_off(&mut session);
    session.move_pointer(close.0, close.1).unwrap();
    session.press_key(KEY_ESC).unwrap();
    assert_eq!(tabs.ask(&mut session), second);
    // The shell of the second tab, now the first in the bar, becomes a
    // script that ends when a file appears, and a third tab opens and
    // shows.
    type_text(&session, "exec hold.sh\n");
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 3);
    let third = tabs.ask(&mut session);
    // The pointer over Close in the menu of the second tab lights the
    // row, which shows that the menu is open before the script ends.
    let lit = ((x + 100.0) as u32, close.1 as u32);
    let unlit = rgb(session.frame().unwrap().pixel(lit.0, lit.1));
    click(&session, (x, y), BTN_RIGHT);
    session
        .move_pointer(f64::from(lit.0), f64::from(lit.1))
        .unwrap();
    session
        .wait_for("the menu to show", |session| {
            let pixel = rgb(session.frame()?.pixel(lit.0, lit.1));
            Ok((pixel != unlit).then_some(()))
        })
        .unwrap();
    // The menu closes when the script ends, so the keys reach the shell
    // of the third tab again.
    fs::write(session.dir().join("tabs.go"), "").unwrap();
    session
        .wait_for("the second shell to end", |_| {
            Ok(gone(second.pid).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), third);
}

// Exercises renaming a tab on GNOME Shell.
// Simulates window mode, whose title follows the tab that shows, a tab
// whose program sets titles, Ctrl+Shift+R and Enter on the name as it
// is, a name typed over the selected one, a later title, an empty name,
// Escape, and a double click on the tab; then, with a second tab, Rename
// in the menu of the first tab, a click outside the field, and a tab
// whose shell ends while its field shows.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn renames_a_tab_over_the_titles_of_its_programs() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start_with(&mut session, &["--window"], &[]);
    let ctrl_shift = [KEY_LEFTCTRL, KEY_LEFTSHIFT];
    let title = |session: &Session| -> Option<String> {
        focused(session, APP_ID)
            .ok()
            .flatten()
            .map(|window| window.title)
    };
    let wait_for_title = |session: &mut Session, wanted: &str| {
        session
            .wait_for(wanted, |session| {
                Ok((title(session).as_deref() == Some(wanted)).then_some(()))
            })
            .unwrap();
    };
    type_text(&session, "title.sh alpha-one\n");
    wait_for_title(&mut session, "alpha-one");
    // Enter on the name as it opened leaves the tab to its programs.
    chord(&session, &ctrl_shift, KEY_R);
    session.press_key(KEY_ENTER).unwrap();
    type_text(&session, "title.sh beta-two\n");
    wait_for_title(&mut session, "beta-two");
    // Typing replaces the selected name, Enter keeps it, and the window
    // takes it.
    chord(&session, &ctrl_shift, KEY_R);
    type_text(&session, "my logs\n");
    wait_for_title(&mut session, "my logs");
    // A later title from the program does not replace the name.
    type_text(&session, "title.sh gamma-three\n");
    tabs.ask(&mut session);
    assert_eq!(title(&session).as_deref(), Some("my logs"));
    // Escape leaves the name as it was.
    chord(&session, &ctrl_shift, KEY_R);
    type_text(&session, "other");
    session.press_key(KEY_ESC).unwrap();
    tabs.ask(&mut session);
    assert_eq!(title(&session).as_deref(), Some("my logs"));
    // Backspace erases the selected name, and Enter on the empty name
    // gives the tab back the title of its program.
    chord(&session, &ctrl_shift, KEY_R);
    session.press_key(KEY_BACKSPACE).unwrap();
    session.press_key(KEY_ENTER).unwrap();
    wait_for_title(&mut session, "gamma-three");
    // A double click on the tab opens the field too.
    let window = focused(&session, APP_ID).unwrap().unwrap();
    let on_tab = (f64::from(window.x + 32), f64::from(window.y + 20));
    click(&session, on_tab, BTN_LEFT);
    click(&session, on_tab, BTN_LEFT);
    type_text(&session, "named\n");
    wait_for_title(&mut session, "named");
    // A second tab opens, shows and takes a title of its own.
    chord(&session, &ctrl_shift, KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    type_text(&session, "title.sh delta-four\n");
    wait_for_title(&mut session, "delta-four");
    let second = tabs.ask(&mut session);
    // The bar is above the terminal, so the menu of the first tab grows
    // down from the pointer, and a click on Rename, its second row, opens
    // the field of the first tab without showing it. The name typed goes
    // to the first tab, so the window keeps the title of the second until
    // the first shows.
    let rename = (on_tab.0 + 47.0, on_tab.1 + 7.0 + 32.0 + 16.0);
    click(&session, on_tab, BTN_RIGHT);
    click(&session, rename, BTN_LEFT);
    type_text(&session, "from menu\n");
    assert_eq!(tabs.ask(&mut session), second);
    assert_eq!(title(&session).as_deref(), Some("delta-four"));
    chord(&session, &[KEY_LEFTALT], KEY_1);
    wait_for_title(&mut session, "from menu");
    let first = tabs.ask(&mut session);
    // With the second tab shown, Ctrl+Shift+R opens its field, which
    // takes text input, and a click on the first tab, outside the field,
    // closes the field and goes nowhere else: the second tab still shows.
    chord(&session, &[KEY_LEFTALT], KEY_2);
    assert_eq!(tabs.ask(&mut session), second);
    chord(&session, &ctrl_shift, KEY_R);
    wait_text_input_field(&mut session);
    click(&session, on_tab, BTN_LEFT);
    assert_eq!(tabs.ask(&mut session), second);
    // The shell of the first tab becomes a script that ends when a file
    // appears.
    chord(&session, &[KEY_LEFTALT], KEY_1);
    assert_eq!(tabs.ask(&mut session), first);
    type_text(&session, "exec hold.sh\n");
    // With the second tab shown, Rename in the menu of the first tab opens
    // its field before the script ends. The selected name lies on the
    // accent at 30% under the bar, a row of 20 colored pixels or more,
    // where the colored fringes of the text in the terminal make rows of
    // a few pixels.
    chord(&session, &[KEY_LEFTALT], KEY_2);
    assert_eq!(tabs.ask(&mut session), second);
    let selected = |frame: &Frame| {
        (window.y + 40..window.y + 130).any(|y| {
            let mut run = 0;
            (window.x + 8..window.x + 200).any(|x| {
                let [r, g, b] = rgb(frame.pixel(x as u32, y as u32));
                let colored = r.max(g).max(b) - r.min(g).min(b) > 40;
                run = if colored { run + 1 } else { 0 };
                run >= 20
            })
        })
    };
    assert!(!selected(&session.frame().unwrap()));
    click(&session, on_tab, BTN_RIGHT);
    click(&session, rename, BTN_LEFT);
    session
        .wait_for("the field to show", |session| {
            Ok(selected(&session.frame()?).then_some(()))
        })
        .unwrap();
    // The field closes when the script ends, so the keys reach the shell
    // of the second tab again.
    fs::write(session.dir().join("tabs.go"), "").unwrap();
    session
        .wait_for("the first shell to end", |_| {
            Ok(gone(first.pid).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), second);
}

// Exercises a panic of the IO thread of a tab on GNOME Shell.
// Simulates a bug that panics on the output of a program in the second
// tab, through the debug-only RAPPEL_IO_PANIC: that tab closes with its
// shell, a notification says why, and the first tab and rappel run on.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn closes_only_the_tab_whose_io_thread_panics() {
    logs();
    let mut session = session(1);
    let extra = [("RAPPEL_IO_PANIC", OsString::from("boom-42"))];
    let mut tabs = Tabs::start(&mut session, &extra);
    let first = tabs.ask(&mut session);
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    let second = tabs.ask(&mut session);
    // The script prints the value of the variable, which its name does
    // not hold.
    type_text(&session, "boom.sh\n");
    session
        .wait_for("the tab to close", |session| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            let failed = "the IO thread of a tab failed, so the tab closes";
            Ok(logged(session.dir(), failed).then_some(()))
        })
        .unwrap();
    session
        .wait_for("the shell of the tab to end", |_| {
            Ok(gone(second.pid).then_some(()))
        })
        .unwrap();
    // GNOME Shell holds a notification of rappel that says why the tab
    // closed.
    session
        .wait_for("the notification", |session| {
            let bodies: Vec<String> = session.eval(
                "Main.messageTray.getSources()
                    .filter(source => source.title === 'io.rbk.rappel')
                    .flatMap(source => source.notifications)
                    .map(notification => notification.body ?? '')",
            )?;
            let failed = "rappel closed this tab after an error in it";
            Ok(bodies.iter().any(|body| body == failed).then_some(()))
        })
        .unwrap();
    assert_eq!(tabs.ask(&mut session), first);
}

// Exercises NewTab on rappel's D-Bus object on GNOME Shell.
// Simulates a script that asks the running rappel for a tab.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_a_tab_on_a_call_of_new_tab() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    let call = busctl(&mut session, &["io.rbk.rappel", "NewTab", "a{sv}", "0"]);
    assert!(call.success());
    tabs.wait_for_shells(&mut session, 2);
    assert_ne!(tabs.ask(&mut session).pid, first.pid);
}

// Exercises closing the last tab on GNOME Shell.
// Simulates Ctrl+Shift+W in the only tab: the band hides, its shell ends
// and a new tab starts, as when the shell exits.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn hides_and_starts_a_new_tab_when_the_last_one_closes() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_W);
    session
        .wait_for("the band to hide", |session| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            Ok(rappel_window(session)?.is_none().then_some(()))
        })
        .unwrap();
    tabs.wait_for_shells(&mut session, 2);
    session
        .wait_for("the shell of the closed tab to end", |_| {
            Ok(gone(first.pid).then_some(()))
        })
        .unwrap();
}

// Exercises NewTab on a rappel that has not shown its band yet on GNOME
// Shell.
// Simulates the user unit starting rappel hidden, with the shell of its
// first tab, and a script asking for a tab: the band shows that tab, and
// no second one starts.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_first_tab_on_a_call_of_new_tab_before_the_first_show() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start_hidden(&mut session, &[]);
    let call = busctl(&mut session, &["io.rbk.rappel", "NewTab", "a{sv}", "0"]);
    assert!(call.success());
    session
        .wait_for("the band to show", |session| {
            assert!(!tabs.rappel.has_exited(), "rappel exited");
            Ok(focused(session, APP_ID)?.map(|_| ()))
        })
        .unwrap();
    // The tab that shows answers, and it is the only one that started.
    tabs.ask(&mut session);
    assert_eq!(Tabs::started(&session), 1);
}

// Exercises the title of window mode with tabs on GNOME Shell.
// Simulates a program that titles the first tab, a second tab without a
// title, and a switch back to the first.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn titles_the_window_after_the_tab_that_shows() {
    logs();
    let mut session = session(1);
    let mut tabs = Tabs::start_with(&mut session, &["--window"], &[]);
    let title = |session: &Session| -> Option<String> {
        focused(session, APP_ID)
            .ok()
            .flatten()
            .map(|window| window.title)
    };
    let wait_for_title = |session: &mut Session, wanted: &str| {
        session
            .wait_for(wanted, |session| {
                Ok((title(session).as_deref() == Some(wanted)).then_some(()))
            })
            .unwrap();
    };
    // The window takes the title that the first tab set.
    type_text(&session, "title.sh alpha-one\n");
    wait_for_title(&mut session, "alpha-one");
    // A second tab without a title gives the window rappel's name, and
    // the first one its title again.
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    wait_for_title(&mut session, "rappel");
    chord(&session, &[KEY_LEFTCTRL], KEY_PAGEUP);
    wait_for_title(&mut session, "alpha-one");
}

// Tells whether this test runs in a unit of the systemd user manager, as
// its cgroup shows, which rappel inherits.
fn in_user_unit() -> bool {
    let cgroup = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let Some(path) = cgroup.lines().find_map(|line| line.strip_prefix("0::")) else {
        return false;
    };
    let mut parts = path
        .split('/')
        .filter(|part| !part.is_empty() && !part.ends_with(".slice"));
    let manager = parts.next().unwrap_or_default();
    manager.starts_with("user@") && manager.ends_with(".service") && parts.next().is_some()
}

fn wait_for_units(session: &mut Session, count: usize) -> Vec<TransientUnit> {
    session
        .wait_for("rappel to ask systemd for scopes", |session| {
            let units = session.transient_units()?;
            Ok((units.len() >= count).then_some(units))
        })
        .unwrap()
}

// Exercises the systemd scope of the shell of each tab on GNOME Shell.
// Simulates the systemd user manager with a mock on the session bus, which
// starts the scope of the first tab and refuses that of the second, as it
// refuses a unit that exists. rappel asks only when it runs in a unit of
// the user manager, as this test does when started from a terminal of
// GNOME, and not when started from a login over ssh.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn asks_systemd_for_a_scope_for_the_shell_of_each_tab() {
    logs();
    let mut session = session(1);
    // Serve the manager before rappel starts the shell of its first tab.
    session.serve_systemd().unwrap();
    let mut tabs = Tabs::start(&mut session, &[]);
    let first = tabs.ask(&mut session);
    if !in_user_unit() {
        // Outside a unit of the user manager, rappel asks for no scope.
        eprintln!("skipped the scopes: the test runs in no unit of the systemd user manager");
        chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
        tabs.wait_for_shells(&mut session, 2);
        tabs.ask(&mut session);
        assert!(session.transient_units().unwrap().is_empty());
        return;
    }
    // The first shell gets a scope named after it with a random part, in
    // app.slice, with its PID alone, that fails if the unit exists.
    let units = wait_for_units(&mut session, 1);
    let unit = &units[0];
    let random = unit
        .name
        .strip_prefix("app-rappel-sh-")
        .and_then(|rest| rest.strip_suffix(".scope"))
        .unwrap();
    assert_eq!(random.len(), 32);
    assert!(random.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(unit.mode, "fail");
    assert_eq!(unit.pids, [first.pid]);
    assert_eq!(unit.slice.as_deref(), Some("app.slice"));
    assert_eq!(unit.description.as_deref(), Some("sh in a tab of rappel"));
    // Have systemd refuse the next scope, and open a second tab: rappel
    // asks for a scope of another name for its shell, logs the refusal,
    // and the tab runs on.
    session.answer_units(false).unwrap();
    chord(&session, &[KEY_LEFTCTRL, KEY_LEFTSHIFT], KEY_T);
    tabs.wait_for_shells(&mut session, 2);
    let units = wait_for_units(&mut session, 2);
    let second = tabs.ask(&mut session);
    assert_eq!(units[1].pids, [second.pid]);
    assert_ne!(units[1].name, units[0].name);
    session
        .wait_for("the refusal to be logged", |session| {
            let refused = "systemd made no scope for the shell of a pane";
            Ok(logged(session.dir(), refused).then_some(()))
        })
        .unwrap();
}
