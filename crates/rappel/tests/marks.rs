mod common;

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use common::{Band, close_to, configure, default_band, lavapipe, logs, rgb, run, session, theme};
use rappel_harness::Session;
use rappel_ui::Rgba;

const KEY_ESC: u32 = 1;
const KEY_T: u32 = 20;
const KEY_O: u32 = 24;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_PAGEUP: u32 = 104;

struct Mark {
    what: &'static str,
    color: [f64; 3],
    run: usize,
}

// The longest run of pixels along a row of the band in the wanted color,
// since the fringes of subpixel text bring colors that marks bring too,
// but never in a run.
fn longest_run(session: &Session, wanted: [f64; 3]) -> usize {
    let frame = session.frame().unwrap();
    let [x, y, width, height] = default_band(session);
    let mut longest = 0;
    for row in y..y + height {
        let mut run = 0;
        for column in x..x + width {
            let pixel = rgb(frame.pixel(column as u32, row as u32));
            run = if close_to(pixel, wanted, 6.0) {
                run + 1
            } else {
                0
            };
            longest = longest.max(run);
        }
    }
    longest
}

fn over(top: Rgba, bottom: Rgba) -> [f64; 3] {
    let alpha = f64::from(top.a) / 255.0;
    let mix = |top: u8, bottom: u8| f64::from(top) * alpha + f64::from(bottom) * (1.0 - alpha);
    [
        mix(top.r, bottom.r),
        mix(top.g, bottom.g),
        mix(top.b, bottom.b),
    ]
}

fn error_mark() -> Mark {
    let colors = theme().tab_bar;
    Mark {
        what: "the error",
        color: over(colors.error, colors.background),
        run: 5,
    }
}

fn attention_mark() -> Mark {
    let colors = theme().tab_bar;
    Mark {
        what: "the mark",
        color: over(colors.attention, colors.background),
        run: 20,
    }
}

fn dot_mark() -> Mark {
    Mark {
        what: "the dot",
        color: over(theme().tab_list.attention, theme().tab_list.background),
        run: 6,
    }
}

fn blocked_mark() -> Mark {
    let colors = theme().tab_bar;
    Mark {
        what: "the exclamation",
        color: over(colors.accent, colors.background),
        run: 8,
    }
}

fn band_pixels(session: &Session) -> Vec<[u8; 4]> {
    let frame = session.frame().unwrap();
    let [x, y, width, height] = default_band(session);
    (y..y + height)
        .flat_map(|row| (x..x + width).map(move |column| (column, row)))
        .map(|(column, row)| frame.pixel(column as u32, row as u32))
        .collect()
}

fn still(session: &mut Session) -> Vec<[u8; 4]> {
    session
        .wait_for("the band to stand still", |session| {
            let before = band_pixels(session);
            std::thread::sleep(Duration::from_millis(300));
            let after = band_pixels(session);
            Ok((after == before).then_some(after))
        })
        .unwrap()
}

fn wait_pixels(session: &mut Session, what: &str, pixels: &[[u8; 4]]) {
    session
        .wait_for(what, |session| {
            Ok((band_pixels(session) == pixels).then_some(()))
        })
        .unwrap();
}

fn shows(session: &Session, mark: &Mark) -> bool {
    longest_run(session, mark.color) >= mark.run
}

fn wait_marked(session: &mut Session, mark: &Mark, shown: bool) {
    session
        .wait_for(mark.what, |session| {
            Ok((shows(session, mark) == shown).then_some(()))
        })
        .unwrap();
}

fn vars(session: &Session) -> [(&'static str, OsString); 3] {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/marks.sh");
    [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("MARKS_LOG", session.dir().join("marks").into_os_string()),
    ]
}

fn ctrl_shift(session: &mut Session, key: u32) {
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(key).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
}

fn open_tab(session: &mut Session) {
    ctrl_shift(session, KEY_T);
}

fn wait_file(session: &mut Session, path: &Path) {
    session
        .wait_for(&path.display().to_string(), |_| {
            Ok(path.exists().then_some(()))
        })
        .unwrap();
}

fn start(session: &mut Session) -> (Band, impl Fn(&str) -> PathBuf + use<>) {
    // The accent of the desktop is the one of the theme the marks are
    // checked against.
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    let dir = session.dir().to_owned();
    let band = Band::start_with(session, vars(session));
    let file = move |suffix: &str| dir.join(format!("marks.{suffix}"));
    let ready = file("ready");
    session
        .wait_for("the program", |_| Ok(ready.exists().then_some(())))
        .unwrap();
    (band, file)
}

// Exercises the progress of a tab on GNOME Shell: an error shows in the
// color of errors until the program removes it, long before a stale
// progress would go.
// Simulates a build that fails and clears its progress.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_progress_on_the_tab() {
    logs();
    let mut session = session(1);
    let error = error_mark();
    let (_band, file) = start(&mut session);
    // The failed build shows its progress in red.
    wait_marked(&mut session, &error, true);
    let shown = Instant::now();
    // The build removes its progress, long before a stale one would go.
    fs::write(file("clear"), "").unwrap();
    wait_marked(&mut session, &error, false);
    assert!(shown.elapsed() < Duration::from_secs(10));
}

// Exercises the marks of the tabs that want the user on GNOME Shell: the
// bell of a tab that does not show marks it in the accent, on the bar and
// in the tab list, until it shows, and a tab that printed while the band
// was hidden is marked as the band shows.
// Simulates a program that rings the bell while a second tab shows, the
// user who looks at the tab list and switches to the tab, and a second
// tab that prints while the band is hidden.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn marks_the_tabs_that_want_the_user() {
    logs();
    let mut session = session(1);
    let (attention, dot) = (attention_mark(), dot_mark());
    let (mut band, file) = start(&mut session);
    // Nothing wants the user yet; the first tab clears its progress.
    assert!(!shows(&session, &attention));
    fs::write(file("clear"), "").unwrap();
    // A second tab opens and shows, then the first rings the bell.
    open_tab(&mut session);
    wait_file(&mut session, &file("second"));
    fs::write(file("bell"), "").unwrap();
    wait_marked(&mut session, &attention, true);
    // The tab list shows the dot on the row of the first tab, until it
    // closes.
    ctrl_shift(&mut session, KEY_O);
    wait_marked(&mut session, &dot, true);
    session.press_key(KEY_ESC).unwrap();
    wait_marked(&mut session, &dot, false);
    // Showing the first tab clears its mark.
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.press_key(KEY_PAGEUP).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
    wait_marked(&mut session, &attention, false);
    // The second tab prints while the band is hidden, and is marked as
    // the band shows.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_hidden(&mut session);
    fs::write(file("print"), "").unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_shown(&mut session);
    wait_marked(&mut session, &attention, true);
}

// Exercises the status of a program on GNOME Shell: a program that waits
// for a permission in a tab that does not show marks it with the
// exclamation in the accent and with the line of a tab that wants the
// user, and the exclamation goes once the program ends and the shell
// prints its prompt.
// Simulates Claude Code that asks for a permission in a tab behind
// another one, gets it and exits.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn marks_the_tab_of_a_program_that_waits_for_the_user() {
    logs();
    let mut session = session(1);
    let (attention, blocked) = (attention_mark(), blocked_mark());
    let (_band, file) = start(&mut session);
    // The first tab clears its progress and goes on to the status.
    fs::write(file("status"), "").unwrap();
    fs::write(file("clear"), "").unwrap();
    // A second tab opens and shows, then the program in the first one
    // waits for a permission.
    open_tab(&mut session);
    wait_file(&mut session, &file("second"));
    assert!(!shows(&session, &blocked));
    fs::write(file("block"), "").unwrap();
    wait_marked(&mut session, &blocked, true);
    wait_marked(&mut session, &attention, true);
    // The program gets its answer and ends, and the exclamation goes.
    fs::write(file("answer"), "").unwrap();
    wait_marked(&mut session, &blocked, false);
}

// Exercises the mark of a program at work on GNOME Shell: the band shows
// it stepping while the program works, and stands still once the program
// ends.
// Simulates Claude Code at work in the shown tab, which then exits.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn steps_the_mark_while_a_program_works() {
    logs();
    let mut session = session(1);
    // The harness turns animations off, and the mark steps only with
    // them.
    session
        .set_flag("org.gnome.desktop.interface", "enable-animations", true)
        .unwrap();
    let (_band, file) = start(&mut session);
    // The first tab clears its progress and starts a program that works.
    fs::write(file("spin"), "").unwrap();
    fs::write(file("clear"), "").unwrap();
    // The band changes again and again: the progress goes and the mark
    // comes, at most two changes, and the mark steps.
    let mut last = band_pixels(&session);
    for _ in 0..4 {
        last = session
            .wait_for("the band to change", |session| {
                let pixels = band_pixels(session);
                Ok((pixels != last).then_some(pixels))
            })
            .unwrap();
    }
    // The program ends, and the band then stays the same for longer than
    // a step of the mark takes.
    fs::write(file("rest"), "").unwrap();
    wait_file(&mut session, &file("rested"));
    session
        .wait_for("the band to stand still", |session| {
            let before = band_pixels(session);
            std::thread::sleep(Duration::from_millis(1500));
            Ok((band_pixels(session) == before).then_some(()))
        })
        .unwrap();
}

// Exercises the sparkle of a tab that runs Claude Code on GNOME Shell:
// the band shows it while Claude Code runs, hides it while the config
// turns it off, and drops it once Claude Code exits and the shell prints
// again.
// Simulates Claude Code that starts in the shown tab and waits for a
// prompt, a user who turns the mark off and on in the config, and the
// exit of Claude Code.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn marks_the_tab_that_runs_claude_code() {
    logs();
    let mut session = session(1);
    let (_band, file) = start(&mut session);
    // The first tab clears its progress and waits to start Claude Code.
    fs::write(file("agent"), "").unwrap();
    fs::write(file("clear"), "").unwrap();
    wait_file(&mut session, &file("cleared"));
    let plain = still(&mut session);
    // Claude Code starts and reports that it waits for a prompt, and the
    // sparkle comes.
    fs::write(file("claude"), "").unwrap();
    session
        .wait_for("the sparkle", |session| {
            Ok((band_pixels(session) != plain).then_some(()))
        })
        .unwrap();
    let marked = still(&mut session);
    // The config turns the mark off, and the band looks as before, until
    // the config turns it on again.
    configure(&session, "mark-claude-tabs #false\n");
    wait_pixels(&mut session, "the sparkle to hide", &plain);
    configure(&session, "mark-claude-tabs #true\n");
    wait_pixels(&mut session, "the sparkle to come back", &marked);
    // Claude Code exits, the shell prints, and the sparkle goes.
    fs::write(file("quit"), "").unwrap();
    wait_file(&mut session, &file("quitted"));
    wait_pixels(&mut session, "the sparkle to go", &plain);
}

// Exercises a start of the band hidden on GNOME Shell: the tabs it
// restores print while it is hidden, before the user ever saw the band,
// and none is marked as it first shows.
// Simulates a user who opens a second tab and quits, then a start of the
// user unit, hidden, whose two restored tabs print, and a show.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn leaves_the_tabs_of_a_hidden_start_unmarked() {
    logs();
    let mut session = session(1);
    let attention = attention_mark();
    let (mut band, file) = start(&mut session);
    // A second tab opens, and both programs end their work and wait, so
    // that no tab is busy.
    open_tab(&mut session);
    wait_file(&mut session, &file("second"));
    for step in ["clear", "bell", "print"] {
        fs::write(file(step), "").unwrap();
    }
    wait_file(&mut session, &file("rang"));
    wait_file(&mut session, &file("printed"));
    // Quit, which keeps both tabs.
    assert!(run(&mut session, "quit", &["quit"], None).success());
    session
        .wait_for("rappel to quit", |_| {
            Ok(band.rappel.has_exited().then_some(()))
        })
        .unwrap();
    // A hidden start restores both tabs, which print while it is hidden.
    let env = vars(&session)
        .into_iter()
        .chain([("RAPPEL_LOG", "info".into())]);
    band.rappel = session
        .spawn_with_env("rappel", env!("CARGO_BIN_EXE_rappel"), ["run"], env)
        .unwrap();
    let dir = session.dir().to_owned();
    session
        .wait_for("the restored tabs to print", |_| {
            let restored = fs::read_dir(&dir)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("marks.restored.")
                })
                .count();
            Ok((restored == 2).then_some(()))
        })
        .unwrap();
    // The band shows, and no tab is marked.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_shown(&mut session);
    std::thread::sleep(Duration::from_millis(500));
    assert!(!shows(&session, &attention));
}
