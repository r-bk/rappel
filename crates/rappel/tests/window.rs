mod common;

use std::path::Path;

use common::{APP_ID, focused, lavapipe, logged, logs, session, start, start_with};
use rappel_harness::{Frame, Session, Window};
use rappel_text::Antialias;
use rappel_ui::{Fonts, Palette};

const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;
const STRIP_HEIGHT: i32 = 37;
const STRIP: [u8; 3] = [0x2e, 0x2e, 0x32];

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn foreground() -> [u8; 3] {
    let color = Palette::default().foreground;
    [color.r, color.g, color.b]
}

fn cell() -> (i32, i32) {
    let mut fonts = Fonts::new(FAMILY, POINTS, Antialias::Gray).unwrap();
    let cell = fonts.cell(1.0).unwrap();
    (cell.width as i32, cell.height as i32)
}

fn maximized(session: &Session, window: &Window) -> bool {
    session
        .eval(&format!(
            "global.get_window_actors().map(a => a.meta_window).find(w => w.get_id() == {}).is_maximized()",
            window.id
        ))
        .unwrap()
}

fn bright(frame: &Frame, [left, top, right, bottom]: [i32; 4]) -> bool {
    (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .any(|(x, y)| {
            rgb(frame.pixel(x as u32, y as u32))
                .iter()
                .all(|&c| c > 0xc0)
        })
}

// Exercises window mode of the rappel binary on GNOME Shell.
// Simulates rappel started with --window on a shell that prints the
// sample: a window of 80 by 24 cells and the strip above them opens,
// rather than a band over the work area, starts the shell on a grid of
// that size, shows the sample from the top left corner below the strip,
// and binds no hotkey.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_a_window_of_80_by_24_cells() {
    logs();
    let mut session = session(1);
    // Start rappel in window mode; it takes the focus.
    let mut rappel = start(&mut session, &["--window"]);
    let window = focused(&session, APP_ID).unwrap().unwrap();
    // The window holds 80 by 24 cells and the strip, and is not
    // maximized.
    let (width, height) = cell();
    assert_eq!(
        (window.width, window.height),
        (80 * width, 24 * height + STRIP_HEIGHT)
    );
    assert!(!maximized(&session, &window));
    // The full block in the top left corner of the sample shows in the
    // top left corner of the terminal, below the strip.
    let block = ((window.x + 3) as u32, (window.y + STRIP_HEIGHT + 3) as u32);
    session
        .wait_for("the sample in the window", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let pixel = rgb(session.frame()?.pixel(block.0, block.1));
            Ok((pixel == foreground()).then_some(()))
        })
        .unwrap();
    // The shell got a grid of 80 by 24 cells.
    assert!(logged(session.dir(), "cols=80 rows=24"));
    // rappel bound no hotkey.
    assert!(!logged(session.dir(), "the hotkey is bound"));
}

// Exercises the strip of window mode on GNOME Shell.
// Simulates a shell that sets its title with OSC 2 and prints a full
// block: the strip shows the title and the cross of the close button in
// white on its own background, the title of the window follows, and the
// terminal starts below the strip.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_title_in_a_strip_above_the_terminal() {
    logs();
    let mut session = session(1);
    // Start rappel in window mode on the script that sets the title.
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/titled.sh");
    let vars = [("VK_DRIVER_FILES", lavapipe()), ("SHELL", script.into())];
    let mut rappel = start_with(&mut session, &["--window"], vars);
    // The window takes the title that the shell set, and the block shows
    // below the strip.
    let window = session
        .wait_for("the title and the block", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let Some(window) = focused(session, APP_ID)? else {
                return Ok(None);
            };
            let block = (window.x + 3, window.y + STRIP_HEIGHT + 3);
            let pixel = rgb(session.frame()?.pixel(block.0 as u32, block.1 as u32));
            Ok((window.title == "Notes in vim" && pixel == foreground()).then_some(window))
        })
        .unwrap();
    // The strip has its own background, with the title in white in its
    // middle and the cross of the close button at its right end.
    let frame = session.frame().unwrap();
    let (x, y, width) = (window.x, window.y, window.width);
    assert_eq!(rgb(frame.pixel((x + 3) as u32, (y + 3) as u32)), STRIP);
    let middle = x + width / 2;
    assert!(bright(&frame, [middle - 60, y + 8, middle + 60, y + 29]));
    let button = x + width - 34;
    assert!(bright(&frame, [button + 8, y + 11, button + 22, y + 25]));
    assert!(!bright(&frame, [x + 3, y + 3, x + 40, y + 34]));
}
