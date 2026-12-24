mod common;

use std::{
    ffi::OsString,
    fs,
    ops::Range,
    path::Path,
    thread,
    time::{Duration, Instant},
};

use common::{
    BAND_LINE, Band, PADDING, PADDING_BOTTOM, changed, click_below_the_band, configure,
    default_band, lavapipe, logged, logs, rappel_window, reference_client, run, sample, session,
    start, start_with, striped_client, theme, wait_for_hotkey,
};
use rappel_harness::{Client, Error, Frame, Session};
use rappel_text::RasterKind;
use rappel_ui::{FontSpec, Fonts, TabBarView};

const KEY_ESC: u32 = 1;
const KEY_E: u32 = 18;
const KEY_P: u32 = 25;
const KEY_ENTER: u32 = 28;
const KEY_A: u32 = 30;
const KEY_S: u32 = 31;
const KEY_H: u32 = 35;
const KEY_L: u32 = 38;
const KEY_SEMICOLON: u32 = 39;
const KEY_B: u32 = 48;
const KEY_M: u32 = 50;
const KEY_DOT: u32 = 52;
const EDGE_WIDTH: i32 = 40;
const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const LETTERS: [u32; 26] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45,
    21, 44,
];
const KEY_SPACE: u32 = 57;
const KEY_LEFTCTRL: u32 = 29;
const KEY_LEFTSHIFT: u32 = 42;
const KEY_LEFTALT: u32 = 56;
const KEY_F4: u32 = 62;
const KEY_HOME: u32 = 102;
const KEY_END: u32 = 107;
const KEY_INSERT: u32 = 110;
const LEAVE_TIME: Duration = Duration::from_secs(1);
const QUICK_EXIT: Duration = Duration::from_secs(1);
const BTN_LEFT: u32 = 0x110;
const BTN_MIDDLE: u32 = 0x112;

struct Points {
    origin: (f64, f64),
    block: (u32, u32),
    background: (u32, u32),
    edge: [u32; 4],
}

fn points(session: &Session) -> Points {
    let [x, y, width, height] = default_band(session);
    Points {
        origin: (f64::from(x + BAND_LINE + PADDING), f64::from(y + PADDING)),
        block: ((x + 3) as u32, (y + 3) as u32),
        background: ((x + width - 20) as u32, (y + height / 2) as u32),
        edge: [
            x as u32,
            y as u32,
            (x + EDGE_WIDTH) as u32,
            (y + height) as u32,
        ],
    }
}

fn crop(frame: &Frame, [left, top, right, bottom]: [u32; 4]) -> Vec<[u8; 3]> {
    (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .map(|(x, y)| rgb(frame.pixel(x, y)))
        .collect()
}

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn foreground() -> [u8; 3] {
    let color = theme().palette.foreground;
    [color.r, color.g, color.b]
}

fn background() -> [u8; 3] {
    let color = theme().palette.background;
    [color.r, color.g, color.b]
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)
}

fn key(ch: char) -> u32 {
    match ch {
        'a'..='z' => LETTERS[usize::from(ch as u8 - b'a')],
        '1'..='9' => u32::from(ch as u8 - b'1') + 2,
        '0' => 11,
        ' ' => KEY_SPACE,
        '.' => KEY_DOT,
        ';' => KEY_SEMICOLON,
        '\n' => KEY_ENTER,
        _ => panic!("no key for {ch:?}"),
    }
}

fn type_text(session: &Session, text: &str) {
    for ch in text.chars() {
        session.press_key(key(ch)).unwrap();
    }
}

fn cell() -> (f64, f64) {
    let mut fonts = Fonts::new(&FontSpec::new(FAMILY, POINTS), RasterKind::default()).unwrap();
    let cell = fonts.cell(1.0).unwrap();
    (f64::from(cell.width), f64::from(cell.height))
}

fn middle_of(points: &Points, col: u16, row: u16) -> (f64, f64) {
    let (width, height) = cell();
    (
        points.origin.0 + (f64::from(col) + 0.5) * width,
        points.origin.1 + (f64::from(row) + 0.5) * height,
    )
}

fn start_shell(session: &mut Session, points: &Points) -> Client {
    let sample = sample();
    let mut path = OsString::from(Path::new(&sample).parent().unwrap());
    path.push(":");
    path.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures"));
    path.push(":/usr/bin:/bin");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", "/bin/sh".into()),
        ("PATH", path),
    ];
    let mut rappel = start_with(session, &[], vars);
    session
        .wait_for("the band on screen", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let shown = rgb(frame.pixel(points.background.0, points.background.1));
            Ok(close(shown, background()).then_some(()))
        })
        .unwrap();
    rappel
}

fn row_area(points: &Points, cols: Range<u16>, rows: Range<u16>) -> [u32; 4] {
    let (width, height) = cell();
    [
        (points.origin.0 + f64::from(cols.start) * width) as u32,
        (points.origin.1 + f64::from(rows.start) * height) as u32,
        (points.origin.0 + f64::from(cols.end) * width) as u32,
        (points.origin.1 + f64::from(rows.end) * height) as u32,
    ]
}

fn shells(session: &Session) -> usize {
    fs::read_to_string(session.dir().join("log").join("rappel"))
        .unwrap()
        .matches("the shell started")
        .count()
}

fn wait_for_shells(session: &mut Session, rappel: &mut Client, count: usize) {
    session
        .wait_for("the shells to start", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok((shells(session) == count).then_some(()))
        })
        .unwrap();
}

fn cells(points: &Points, cols: Range<u16>, row: u16) -> [u32; 4] {
    let (width, height) = cell();
    let top = points.origin.1 + f64::from(row) * height;
    [
        (points.origin.0 + f64::from(cols.start) * width) as u32,
        top as u32,
        (points.origin.0 + f64::from(cols.end) * width) as u32,
        (top + height) as u32,
    ]
}

fn wait_for_text(
    session: &mut Session,
    rappel: &mut Client,
    points: &Points,
    cols: Range<u16>,
    row: u16,
) {
    let area = cells(points, cols, row);
    session
        .wait_for("text in the row", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let pixels = crop(&session.frame()?, area);
            Ok(pixels
                .iter()
                .any(|&pixel| !close(pixel, background()))
                .then_some(()))
        })
        .unwrap();
}

fn double_click(session: &Session, (x, y): (f64, f64)) {
    session.move_pointer(x, y).unwrap();
    for _ in 0..2 {
        session.hold_button(BTN_LEFT).unwrap();
        session.release_button(BTN_LEFT).unwrap();
    }
}

fn press_with_ctrl_shift(session: &Session, code: u32) {
    session.hold_key(KEY_LEFTCTRL).unwrap();
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(code).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
    session.release_key(KEY_LEFTCTRL).unwrap();
}

fn press_with_shift(session: &Session, code: u32) {
    session.hold_key(KEY_LEFTSHIFT).unwrap();
    session.press_key(code).unwrap();
    session.release_key(KEY_LEFTSHIFT).unwrap();
}

fn wait_for_band(session: &mut Session, rappel: &mut Client, points: &Points, background: [u8; 3]) {
    session
        .wait_for("the sample on screen", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let block = rgb(frame.pixel(points.block.0, points.block.1));
            let shown = rgb(frame.pixel(points.background.0, points.background.1));
            Ok((block == foreground() && close(shown, background)).then_some(()))
        })
        .unwrap();
}

// Exercises the rappel binary at its default opacity on GNOME Shell.
// Simulates rappel started without options on a shell that prints the
// sample: the band shows it in the foreground of the palette on its
// opaque background at the top of the work area.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_sample_on_an_opaque_band() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel and wait until it has the focus.
    let mut rappel = start(&mut session, &[]);
    // The sample's top-left full block has the foreground of the palette,
    // and the band's background right of the sample its background.
    wait_for_band(&mut session, &mut rappel, &points, background());
    // rappel drew with lavapipe, as the test asked.
    assert!(logged(session.dir(), "software=true"));
}

// Exercises the GPU that the rappel binary draws with on GNOME Shell.
// Simulates Mesa's device-select layer listing lavapipe first among all
// the Vulkan devices of the machine, as it lists first the GPU that GNOME
// Shell composites on. On a machine with a GPU, wgpu would rank that GPU
// above lavapipe if rappel asked it for a power preference.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_with_the_gpu_that_mesa_lists_first() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel with every Vulkan driver, and lavapipe listed first.
    let vars = [("MESA_VK_DEVICE_SELECT", "cpu".into()), ("SHELL", sample())];
    let mut rappel = start_with(&mut session, &[], vars);
    // The band shows the sample.
    wait_for_band(&mut session, &mut rappel, &points, background());
    // rappel drew with lavapipe.
    assert!(logged(session.dir(), "software=true"));
}

// Exercises the rappel binary with a translucent band on GNOME Shell.
// Simulates rappel started with an opacity of 0.8 in config.kdl: the
// sample stays opaque in the foreground of the palette, while the band's
// background lets a fifth of the desktop through.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_sample_on_a_translucent_band() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Note the desktop where the band's background will be, and check that
    // it is bright enough to tell a translucent band from an opaque one.
    let desktop = rgb(session
        .frame()
        .unwrap()
        .pixel(points.background.0, points.background.1));
    assert!(desktop.iter().any(|&c| c >= 32), "the desktop is too dark");
    // Start rappel at 80 percent opacity, which is an alpha of 204.
    configure(&session, "appearance opacity=0.8\n");
    let mut rappel = start(&mut session, &[]);
    // The sample's top-left full block has the foreground of the palette,
    // and the background shows its background at an alpha of 204 over the
    // desktop.
    let color = background();
    let through = std::array::from_fn(|c| {
        ((f64::from(color[c]) * 204.0 + f64::from(desktop[c]) * 51.0) / 255.0).round() as u8
    });
    wait_for_band(&mut session, &mut rappel, &points, through);
    // rappel drew with lavapipe, as the test asked.
    assert!(logged(session.dir(), "software=true"));
}

// Exercises a change of the opacity in config.kdl while the band shows.
// Simulates a user who makes an opaque band translucent: the background
// lets a fifth of the desktop through as soon as the file is saved, and the
// sample stays opaque.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn follows_a_change_of_the_opacity() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Note the desktop where the band's background will be, and check that
    // it is bright enough to tell a translucent band from an opaque one.
    let desktop = rgb(session
        .frame()
        .unwrap()
        .pixel(points.background.0, points.background.1));
    assert!(desktop.iter().any(|&c| c >= 32), "the desktop is too dark");
    // Start rappel without a config file: the band is opaque.
    let mut rappel = start(&mut session, &[]);
    wait_for_band(&mut session, &mut rappel, &points, background());
    // Write an opacity of 80 percent: the background shows at an alpha of
    // 204 over the desktop.
    configure(&session, "appearance opacity=0.8\n");
    let color = background();
    let through = std::array::from_fn(|c| {
        ((f64::from(color[c]) * 204.0 + f64::from(desktop[c]) * 51.0) / 255.0).round() as u8
    });
    wait_for_band(&mut session, &mut rappel, &points, through);
}

// Exercises the blur of what shows through a translucent band on GNOME
// Shell 51, which offers ext-background-effect.
// Simulates a window of black and white stripes 2 px wide behind a band
// at 80 percent opacity: the stripes show through sharp, since the blur is
// off by default; once blur is turned on in config.kdl, while the band
// shows, they blur into an even gray, and once it is turned off again they
// come back sharp. Skipped on an older GNOME Shell.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn blurs_what_shows_through_a_translucent_band() {
    logs();
    let mut session = session(1);
    if session.shell_version().unwrap() < 51 {
        eprintln!("skipped: this GNOME Shell has no ext-background-effect");
        return;
    }
    // Start the striped window, which the band will cover below its
    // sample.
    let (client, below) = striped_client(&mut session);
    configure(&session, "appearance opacity=0.8\n");
    let mut rappel = start(&mut session, &[]);
    // A stretch of 40 px near the bottom of the striped window, under the
    // empty background of the band.
    let y = below.y + below.height - 20;
    let spread = |frame: &Frame| {
        let lumas = (below.x + 20..below.x + 60).map(|x| {
            let [r, g, b] = rgb(frame.pixel(x as u32, y as u32));
            (u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b)) / 10
        });
        let (low, high) = lumas.fold((u32::MAX, 0), |(low, high), luma| {
            (low.min(luma), high.max(luma))
        });
        high - low
    };
    let mut wait_for = |session: &mut Session, what, check: &dyn Fn(u32) -> bool| {
        session
            .wait_for(what, |session| {
                assert!(!rappel.has_exited(), "rappel exited");
                assert!(!client.is_finished(), "the striped client stopped");
                Ok(check(spread(&session.frame()?)).then_some(()))
            })
            .unwrap();
    };
    // Through the band a fifth of the contrast of the stripes shows,
    // sharp. Without the band all of it would show.
    let sharp = |spread: u32| (32..128).contains(&spread);
    wait_for(&mut session, "the stripes to show sharp", &sharp);
    // Turn the blur on: through the band the stripes blur into gray.
    configure(&session, "appearance opacity=0.8 blur=#true\n");
    wait_for(&mut session, "the stripes to blur", &|spread| spread < 16);
    // Turn the blur off again: the stripes show through the band sharp.
    configure(&session, "appearance opacity=0.8\n");
    wait_for(&mut session, "the stripes to show sharp again", &sharp);
}

// Exercises keys typed into the shell of the band on GNOME Shell.
// Simulates a user who types a key while rappel has the focus, and then
// another one, while the sample script waits for a line: the terminal
// echoes each key at the band's left edge below the sample, after the
// one before.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn echoes_the_typed_keys() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel and wait until the band shows the sample.
    let mut rappel = start(&mut session, &[]);
    wait_for_band(&mut session, &mut rappel, &points, background());
    let mut edge = |session: &Session| -> Result<Vec<[u8; 3]>, Error> {
        assert!(!rappel.has_exited(), "rappel exited");
        Ok(crop(&session.frame()?, points.edge))
    };
    let before = edge(&session).unwrap();
    // Typing a changes the band's left edge.
    session.press_key(KEY_A).unwrap();
    let typed = session
        .wait_for("the a on screen", |session| {
            let now = edge(session)?;
            Ok((now != before).then_some(now))
        })
        .unwrap();
    // Typing b changes it again.
    session.press_key(KEY_B).unwrap();
    session
        .wait_for("the b on screen", |session| {
            let now = edge(session)?;
            Ok((now != typed && now != before).then_some(()))
        })
        .unwrap();
}

// Exercises a command typed into the shell of the band on GNOME Shell.
// Simulates a user who types the name of the sample script at the prompt
// of /bin/sh, with the script's directory in PATH, and presses Enter: the
// script clears the screen and prints the sample.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn runs_a_typed_command() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel on /bin/sh, which finds the sample script in PATH.
    let sample = sample();
    let dir = Path::new(&sample).parent().unwrap();
    let mut path = OsString::from(dir);
    path.push(":/usr/bin:/bin");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", "/bin/sh".into()),
        ("PATH", path),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // The band shows the prompt and no block yet.
    session
        .wait_for("the band on screen", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let shown = rgb(frame.pixel(points.background.0, points.background.1));
            Ok(close(shown, background()).then_some(()))
        })
        .unwrap();
    let frame = session.frame().unwrap();
    assert_ne!(
        rgb(frame.pixel(points.block.0, points.block.1)),
        foreground()
    );
    // Type the name of the script and press Enter.
    let keys = [
        KEY_S, KEY_A, KEY_M, KEY_P, KEY_L, KEY_E, KEY_DOT, KEY_S, KEY_H, KEY_ENTER,
    ];
    for key in keys {
        session.press_key(key).unwrap();
    }
    // The band shows the sample.
    wait_for_band(&mut session, &mut rappel, &points, background());
}

// Exercises the exit of the band's shell on GNOME Shell.
// Simulates a user who runs the sample script, ends it, and types exit:
// the band leaves the screen at once, rappel keeps running with a new
// shell, and the next show has a new prompt without the sample.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn hides_and_starts_a_new_shell_when_the_shell_exits() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Run the sample script, and end it with Enter.
    type_text(&session, "sample.sh\n");
    wait_for_band(&mut session, &mut rappel, &points, background());
    type_text(&session, "\n");
    // Let the shell run past its first second, within which an exit would
    // end rappel.
    thread::sleep(QUICK_EXIT);
    // Type exit: the band leaves the list of windows within a second.
    type_text(&session, "exit");
    let pressed = Instant::now();
    session.press_key(KEY_ENTER).unwrap();
    session
        .wait_for("the band to leave", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(rappel_window(session)?.is_none().then_some(()))
        })
        .unwrap();
    let elapsed = pressed.elapsed();
    assert!(elapsed < LEAVE_TIME, "the band left after {elapsed:?}");
    // A new shell starts while the band is hidden.
    wait_for_shells(&mut session, &mut rappel, 2);
    // rappel toggle shows the band with a prompt in the first row, and
    // nothing of the sample in the rows below it.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    let (first, below) = (
        row_area(&points, 0..2, 0..1),
        row_area(&points, 0..20, 1..5),
    );
    session
        .wait_for("a new prompt", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let prompt = crop(&frame, first)
                .iter()
                .any(|&pixel| !close(pixel, background()));
            let blank = crop(&frame, below)
                .iter()
                .all(|&pixel| close(pixel, background()));
            Ok((prompt && blank).then_some(()))
        })
        .unwrap();
}

// Exercises the exit of the shell of a band that shows behind another
// window on GNOME Shell.
// Simulates a command that ends the shell a few seconds after the user
// clicked into another window, with hide-on-focus-loss off: the band hides
// and a new shell starts at once, although no event of the band's window
// follows the hide.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn starts_a_new_shell_behind_another_window() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // End the shell in 3 s, and let another window take the focus.
    type_text(&session, "sleep 3; exit\n");
    let _reference = reference_client(&mut session);
    // The band leaves, and the second shell starts.
    session
        .wait_for("the band to leave", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(rappel_window(session)?.is_none().then_some(()))
        })
        .unwrap();
    wait_for_shells(&mut session, &mut rappel, 2);
}

// Exercises a close request on the band's window on GNOME Shell.
// Simulates a user who runs the sample script and presses Alt+F4 on the
// band: the band hides, rappel keeps running, and the next show brings
// back the band with its shell as it was.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn hides_on_a_close_request() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Run the sample script, which waits for a line.
    type_text(&session, "sample.sh\n");
    wait_for_band(&mut session, &mut rappel, &points, background());
    // Alt+F4 asks the band's window to close, and the band leaves.
    session.hold_key(KEY_LEFTALT).unwrap();
    session.press_key(KEY_F4).unwrap();
    session.release_key(KEY_LEFTALT).unwrap();
    session
        .wait_for("the band to leave", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(rappel_window(session)?.is_none().then_some(()))
        })
        .unwrap();
    // rappel toggle shows the band with the sample of the same shell.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    wait_for_band(&mut session, &mut rappel, &points, background());
    assert_eq!(shells(&session), 1);
}

// Exercises hide-on-focus-loss on GNOME Shell.
// Simulates a user who turns it on and clicks a window that the band does
// not cover: the band hides, and the next toggle shows it again with the
// focus.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn hides_when_another_window_takes_the_focus() {
    logs();
    let mut session = session(1);
    configure(
        &session,
        "appearance {\n    placement height=\"50%\"\n}\nhide-on-focus-loss #true\n",
    );
    // Start the reference client, which the band covers in part, then
    // rappel, whose band takes the focus.
    let (client, below) = reference_client(&mut session);
    let mut band = Band::start(&mut session);
    // A click on the reference client below the band gives it the focus,
    // and the band hides.
    click_below_the_band(&mut session, &below);
    band.wait_hidden(&mut session);
    assert!(logged(
        session.dir(),
        "the band lost the focus, so it hides"
    ));
    // rappel toggle shows the band again, with the focus.
    assert!(run(&mut session, "toggle", &["toggle"], None).success());
    band.wait_shown(&mut session);
    assert!(!client.is_finished(), "the reference client stopped");
}

// Exercises a shell that cannot run on GNOME Shell.
// Simulates a SHELL that exits as soon as it starts: rappel does not
// start it again, and exits with an error.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn exits_when_the_shell_exits_at_once() {
    logs();
    let mut session = session(1);
    // Start rappel hidden, which starts the shell at once.
    let env = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", "/bin/true".into()),
        ("RAPPEL_LOG", "info".into()),
    ];
    let mut rappel = session
        .spawn_with_env("rappel", env!("CARGO_BIN_EXE_rappel"), ["run"], env)
        .unwrap();
    // rappel exits with an error after one shell, and says why.
    let status = session
        .wait_for("rappel to exit", |_| Ok(rappel.exit_status()))
        .unwrap();
    assert!(!status.success(), "rappel ended with {status}");
    assert!(logged(session.dir(), "within a second of its start"));
    assert_eq!(shells(&session), 1);
}

// Exercises the wheel over the band on GNOME Shell.
// Simulates a user who runs the sample script, then a command whose output
// pushes the sample into the scrollback, and turns the wheel up until the
// sample shows again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn scrolls_back_with_the_wheel() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Run the sample script, let it end, and print a hundred lines.
    type_text(&session, "sample.sh\n");
    wait_for_band(&mut session, &mut rappel, &points, background());
    type_text(&session, "\nseq 100\n");
    session
        .wait_for("the sample to leave the band", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            Ok((rgb(frame.pixel(points.block.0, points.block.1)) != foreground()).then_some(()))
        })
        .unwrap();
    // Turning the wheel up over the band brings the sample back.
    let (x, y) = (points.background.0, points.background.1);
    session.move_pointer(f64::from(x), f64::from(y)).unwrap();
    session.scroll(-50).unwrap();
    wait_for_band(&mut session, &mut rappel, &points, background());
}

// Exercises the keys that scroll the view on GNOME Shell.
// Simulates a user who runs the sample script, then a command whose output
// pushes the sample into the scrollback, and presses Shift+Home, which
// brings the sample back, then Shift+End, which takes it away again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn scrolls_back_with_the_keys() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    let wait_for_bottom = |session: &mut Session, rappel: &mut Client| {
        session
            .wait_for("the sample to leave the band", |session| {
                assert!(!rappel.has_exited(), "rappel exited");
                let frame = session.frame()?;
                let block = rgb(frame.pixel(points.block.0, points.block.1));
                Ok((block != foreground()).then_some(()))
            })
            .unwrap();
    };
    // Run the sample script, let it end, and print a hundred lines.
    type_text(&session, "sample.sh\n");
    wait_for_band(&mut session, &mut rappel, &points, background());
    type_text(&session, "\nseq 100\n");
    wait_for_bottom(&mut session, &mut rappel);
    // Shift+Home goes to the oldest row, which brings the sample back.
    press_with_shift(&session, KEY_HOME);
    wait_for_band(&mut session, &mut rappel, &points, background());
    // Shift+End goes back to the bottom, without the sample.
    press_with_shift(&session, KEY_END);
    wait_for_bottom(&mut session, &mut rappel);
}

// Exercises copying and pasting through the clipboard on GNOME Shell.
// Simulates a user who echoes the name of the sample script, double-clicks
// it, copies it with Ctrl+Shift+C, which another client then reads from
// the clipboard, and pastes it with Ctrl+Shift+V as a command.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn copies_a_word_and_pastes_it() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Print the name of the script in the second row, and select it.
    type_text(&session, "echo sample.sh\n");
    wait_for_text(&mut session, &mut rappel, &points, 0..9, 1);
    double_click(&session, middle_of(&points, 1, 1));
    // Ctrl+Shift+C copies it to the clipboard.
    press_with_ctrl_shift(&session, LETTERS[2]);
    session
        .wait_for("the copied name", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(session.clipboard().ok().filter(|text| text == "sample.sh"))
        })
        .unwrap();
    // Ctrl+Shift+V pastes it after the prompt of the third row, and Enter
    // runs it once its last letter shows in the eleventh cell. A key
    // pressed right after a paste can reach the shell before the text.
    press_with_ctrl_shift(&session, LETTERS[21]);
    wait_for_text(&mut session, &mut rappel, &points, 10..11, 2);
    session.press_key(KEY_ENTER).unwrap();
    wait_for_band(&mut session, &mut rappel, &points, background());
}

// Exercises pasting text that another client copied, on GNOME Shell.
// Simulates a user who copies the name of the sample script in another
// program and pastes it into the shell with Ctrl+Shift+V as a command.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn pastes_text_from_another_client() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Another client copies the name of the script.
    session.set_clipboard("sample.sh").unwrap();
    // Ctrl+Shift+V pastes it after the prompt, and Enter runs it once its
    // last letter shows in the eleventh cell. A key pressed right after a
    // paste can reach the shell before the text.
    press_with_ctrl_shift(&session, LETTERS[21]);
    wait_for_text(&mut session, &mut rappel, &points, 10..11, 0);
    session.press_key(KEY_ENTER).unwrap();
    wait_for_band(&mut session, &mut rappel, &points, background());
}

// Exercises the primary selection on GNOME Shell.
// Simulates a user who echoes the name of the sample script, double-clicks
// it, and middle-clicks while `gtk-enable-primary-paste` is off, as GNOME
// has it, which leaves the row after the prompt blank; then turns it on
// and pastes the name with a middle click as a command.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn pastes_the_selection_with_a_middle_click() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Print the name of the script in the second row, and select it.
    type_text(&session, "echo sample.sh\n");
    wait_for_text(&mut session, &mut rappel, &points, 0..9, 1);
    double_click(&session, middle_of(&points, 1, 1));
    // A middle click pastes nothing: half a second later the cells right
    // of the cursor, after the prompt of the third row, are still blank.
    session.hold_button(BTN_MIDDLE).unwrap();
    session.release_button(BTN_MIDDLE).unwrap();
    thread::sleep(Duration::from_millis(500));
    let pixels = crop(&session.frame().unwrap(), cells(&points, 3..11, 2));
    assert!(
        pixels.iter().all(|&pixel| close(pixel, background())),
        "the middle click pasted"
    );
    // Wait until rappel has bound its hotkey, before a setting changes.
    wait_for_hotkey(&mut session, &mut rappel);
    // Turn primary paste on, and wait until rappel follows.
    session
        .set_flag(
            "org.gnome.desktop.interface",
            "gtk-enable-primary-paste",
            true,
        )
        .unwrap();
    session
        .wait_for("rappel to follow primary paste", |session| {
            Ok(changed(session.dir(), "gtk-enable-primary-paste", "true").then_some(()))
        })
        .unwrap();
    // A middle click pastes the name after the prompt of the third row, and
    // Enter runs it once its last letter shows in the eleventh cell. A key
    // pressed right after a paste can reach the shell before the text.
    session.hold_button(BTN_MIDDLE).unwrap();
    session.release_button(BTN_MIDDLE).unwrap();
    wait_for_text(&mut session, &mut rappel, &points, 10..11, 2);
    session.press_key(KEY_ENTER).unwrap();
    wait_for_band(&mut session, &mut rappel, &points, background());
}

// Exercises the key that pastes the primary selection on GNOME Shell,
// where `gtk-enable-primary-paste` is off, into the search field and into
// the shell.
// Simulates a user who copies a text in another program, echoes the name
// of the sample script and double-clicks it, which leaves the copied text
// on the clipboard; then finds the name with Shift+Insert in the search
// field, and pastes it with Shift+Insert as a command.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn pastes_the_selection_with_shift_insert() {
    logs();
    let mut session = session(1);
    // Pick the blue accent, whose cursor color the theme of the test
    // takes.
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Another client copies a text that the screen does not show.
    session.set_clipboard("other").unwrap();
    // Print the name of the script in the second row, and select it.
    type_text(&session, "echo sample.sh\n");
    wait_for_text(&mut session, &mut rappel, &points, 0..9, 1);
    double_click(&session, middle_of(&points, 1, 1));
    // Shift+Insert pastes the name into the search field, which marks it in
    // the second row with the color of the cursor.
    press_with_ctrl_shift(&session, key('f'));
    press_with_shift(&session, KEY_INSERT);
    let cursor = theme().cursor;
    let marked = [cursor.r, cursor.g, cursor.b];
    let name = cells(&points, 0..9, 1);
    session
        .wait_for("the name marked", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let pixels = crop(&session.frame()?, name);
            Ok(pixels
                .iter()
                .any(|&pixel| close(pixel, marked))
                .then_some(()))
        })
        .unwrap();
    // Escape closes the field. Shift+Insert pastes the name after the
    // prompt of the third row, and Enter runs it once its last letter shows
    // in the eleventh cell. A key pressed right after a paste can reach the
    // shell before the text.
    session.press_key(KEY_ESC).unwrap();
    press_with_shift(&session, KEY_INSERT);
    wait_for_text(&mut session, &mut rappel, &points, 10..11, 2);
    session.press_key(KEY_ENTER).unwrap();
    wait_for_band(&mut session, &mut rappel, &points, background());
}

// Exercises a program that copies through OSC 52 on GNOME Shell.
// Simulates a script that writes text to the clipboard with OSC 52 while
// rappel has the focus: another client reads that text.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn writes_the_clipboard_for_a_program() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    let mut rappel = start_shell(&mut session, &points);
    // Run the script that copies.
    type_text(&session, "copy.sh\n");
    // Another client reads the text from the clipboard.
    session
        .wait_for("the copied text", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(session
                .clipboard()
                .ok()
                .filter(|text| text == "copied by a program"))
        })
        .unwrap();
}

// Exercises box drawing, which rappel draws itself, on GNOME Shell.
// Simulates a program that prints a light vertical line in the first
// column of eight rows, as the frame of a table does: the line runs from
// the top of the first row to the bottom of the last without a gap.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_a_vertical_line_without_gaps() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel on a script that prints the line and waits.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lines.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    session
        .wait_for("the band on screen", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let shown = rgb(frame.pixel(points.background.0, points.background.1));
            Ok(close(shown, background()).then_some(()))
        })
        .unwrap();
    let (width, height) = cell();
    let (left, top) = (points.origin.0 as u32, points.origin.1 as u32);
    let (right, bottom) = (left + width as u32, top + (8.0 * height) as u32);
    // Wait until the last row shows its part of the line.
    let last = [left, bottom - height as u32, right, bottom];
    session
        .wait_for("the line in the last row", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let pixels = crop(&session.frame()?, last);
            Ok(pixels
                .iter()
                .any(|&pixel| close(pixel, foreground()))
                .then_some(()))
        })
        .unwrap();
    // The columns that the line covers in the middle of the first row
    // show the foreground from the top of the first row to the bottom of
    // the last.
    let frame = session.frame().unwrap();
    let lit = |x: u32, y: u32| close(rgb(frame.pixel(x, y)), foreground());
    let middle = top + (height / 2.0) as u32;
    let columns: Vec<u32> = (left..right).filter(|&x| lit(x, middle)).collect();
    assert!(!columns.is_empty(), "no line in the first row");
    for x in columns {
        let gaps: Vec<u32> = (top..bottom).filter(|&y| !lit(x, y)).collect();
        assert!(gaps.is_empty(), "gaps in column {x} at rows {gaps:?}");
    }
}

// Exercises the touchpad over the band on GNOME Shell.
// Simulates a program that prints a hundred rows, a full block on every
// other one, and two fingers that scroll up 5 px: the stripes move down
// 5 px, also in the row below the view that comes in at the bottom, and
// nothing shows under the last row, down to the tab bar.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn scrolls_back_by_pixels_with_the_touchpad() {
    logs();
    let mut session = session(1);
    let points = points(&session);
    // Start rappel on a script that prints the stripes and waits.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stripes.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    let height = cell().1 as u32;
    let (x, top, bottom) = (
        points.origin.0 as u32 + 1,
        points.origin.1 as u32,
        points.edge[3] - BAND_LINE as u32 - TabBarView::height(1.0),
    );
    let rows = (bottom - PADDING_BOTTOM as u32 - top) / height;
    let lit = |frame: &Frame, y: u32| close(rgb(frame.pixel(x, y)), foreground());
    let edges = |frame: &Frame| -> Vec<u32> {
        (top + 1..top + rows * height)
            .filter(|&y| lit(frame, y) != lit(frame, y - 1))
            .map(|y| y - top)
            .collect()
    };
    // Wait until the stripes show, with their edges between the rows.
    session
        .wait_for("the stripes", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            Ok((edges(&frame).len() > 1).then_some(()))
        })
        .unwrap();
    let frame = session.frame().unwrap();
    assert!(edges(&frame).iter().all(|edge| edge % height == 0));
    // Scroll up 5 px over the band, and wait until the stripes move.
    let (px, py) = (points.background.0, points.background.1);
    session.move_pointer(f64::from(px), f64::from(py)).unwrap();
    session.scroll_by(-5.0).unwrap();
    let frame = session
        .wait_for("the stripes to move", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let moved = edges(&frame).first().is_some_and(|edge| edge % height != 0);
            Ok(moved.then_some(frame))
        })
        .unwrap();
    // Every edge lies 5 px below a border between rows, the last one in
    // the row below the view, and the strip under the last row shows the
    // background.
    let shown = edges(&frame);
    assert!(
        shown.iter().all(|edge| edge % height == 5),
        "edges {shown:?}"
    );
    assert!(shown.last().is_some_and(|edge| edge / height == rows - 1));
    let strip: Vec<u32> = (top + rows * height..bottom)
        .filter(|&y| !close(rgb(frame.pixel(x, y)), background()))
        .collect();
    assert!(strip.is_empty(), "the strip shows rows at {strip:?}");
}

fn shows_the_cursor(session: &Session, at: (u32, u32)) -> Result<bool, Error> {
    Ok(!close(
        rgb(session.frame()?.pixel(at.0, at.1)),
        background(),
    ))
}

fn wait_for_cursor(session: &mut Session, band: &mut Band, at: (u32, u32), shown: bool) {
    let what = if shown {
        "the cursor to show"
    } else {
        "the cursor to go"
    };
    session
        .wait_for(what, |session| {
            assert!(!band.rappel.has_exited(), "rappel exited");
            Ok((shows_the_cursor(session, at)? == shown).then_some(()))
        })
        .unwrap();
}

// Exercises the blinking of the cursor.
// Simulates a user who turns cursor blinking on, with the longest cycle
// that GNOME allows, 2.5 s, and a timeout of a second, while the band
// shows a script that prints a block and leaves the cursor right of it:
// the cursor goes and comes back, then stays once the timeout has passed,
// and a typed space, which the terminal echoes and so moves the cursor,
// starts the blinking again.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn blinks_the_cursor_until_the_timeout() {
    logs();
    let mut session = session(1);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/blink.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
    ];
    let mut band = Band::start_with(&mut session, vars);
    // The middle of the second and the third cell of the first row.
    let (width, height) = cell();
    let (left, top) = (f64::from(band.block.0 - 3), f64::from(band.block.1 - 3));
    let middle = |col: f64| ((left + col * width) as u32, (top + height / 2.0) as u32);
    let (second, third) = (middle(1.5), middle(2.5));
    // The cursor shows and stays, as the session has blinking off.
    wait_for_cursor(&mut session, &mut band, second, true);
    // A cycle of 2.5 s, which leaves the cursor gone for 1.25 s, a timeout
    // of a second, then blinking on, which starts it at once.
    let interface = "org.gnome.desktop.interface";
    session
        .set_integer(interface, "cursor-blink-time", 2500)
        .unwrap();
    session
        .set_integer(interface, "cursor-blink-timeout", 1)
        .unwrap();
    session.set_flag(interface, "cursor-blink", true).unwrap();
    session
        .wait_for("rappel to follow cursor blinking", |session| {
            Ok(changed(session.dir(), "cursor-blink", "true").then_some(()))
        })
        .unwrap();
    // The cursor goes, then comes back.
    wait_for_cursor(&mut session, &mut band, second, false);
    wait_for_cursor(&mut session, &mut band, second, true);
    // Once the timeout has passed, it stays for longer than a phase.
    thread::sleep(Duration::from_millis(500));
    let end = Instant::now() + Duration::from_millis(2000);
    while Instant::now() < end {
        assert!(
            shows_the_cursor(&session, second).unwrap(),
            "the cursor went"
        );
        thread::sleep(Duration::from_millis(50));
    }
    // A typed space moves the cursor to the third cell, where it blinks
    // again.
    session.press_key(KEY_SPACE).unwrap();
    wait_for_cursor(&mut session, &mut band, third, true);
    wait_for_cursor(&mut session, &mut band, third, false);
}

fn over(top: rappel_ui::Rgba, bottom: [u8; 3]) -> [u8; 3] {
    let a = u32::from(top.a);
    let mix = |t: u8, b: u8| ((u32::from(t) * a + u32::from(b) * (255 - a) + 127) / 255) as u8;
    [
        mix(top.r, bottom[0]),
        mix(top.g, bottom[1]),
        mix(top.b, bottom[2]),
    ]
}

// Exercises the line along the edges of the band on GNOME Shell.
// Simulates the band dropping from the top of the screen: a line in the
// border color marks its left, right and bottom edges, around the terminal
// and the tab bar, and none its top edge, which the edge of the screen
// marks; then the same band 20 px below the top of the screen, whose top
// edge has its line too.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn draws_a_line_along_the_edges_of_the_band() {
    logs();
    let border = theme().tab_bar.line;
    for gap in [0, 20] {
        let mut session = session(1);
        configure(
            &session,
            &format!("appearance {{\n    placement {{\n        gap {gap}\n    }}\n}}\n"),
        );
        let mut rappel = start(&mut session, &[]);
        let [x, y, width, height] = default_band(&session);
        let y = y + gap;
        let block = ((x + 3) as u32, (y + 3) as u32);
        session
            .wait_for("the sample in the band", |session| {
                assert!(!rappel.has_exited(), "rappel exited");
                let pixel = rgb(session.frame()?.pixel(block.0, block.1));
                Ok((pixel == foreground()).then_some(()))
            })
            .unwrap();
        let frame = session.frame().unwrap();
        let at = |x: i32, y: i32| rgb(frame.pixel(x as u32, y as u32));
        let middle = x + width / 2;
        let row = y + height / 2;
        // The left, right and bottom edges take the line, 1 px thick, in
        // the border color over the background, and the terminal and the
        // tab bar lie inside it.
        for got in [
            at(x, row),
            at(x + width - 1, row),
            at(middle, y + height - 1),
        ] {
            assert!(close(got, over(border, background())), "{gap}: {got:?}");
        }
        assert_eq!(at(x + 1, row), background(), "{gap}");
        assert_ne!(at(middle, y + height - 2), at(middle, y + height - 1));
        // The top edge has the line only away from the edge of the screen.
        let top = at(middle, y);
        match gap {
            0 => assert_eq!(top, background()),
            _ => assert!(close(top, over(border, background())), "{top:?}"),
        }
        assert!(!rappel.has_exited(), "rappel exited");
    }
}
