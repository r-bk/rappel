mod common;

use common::{APP_ID, focused, logged, logs, session, start};
use rappel_harness::{Session, Window};
use rappel_text::Antialias;
use rappel_ui::{Fonts, Palette};

const FAMILY: &str = "Ubuntu Mono";
const POINTS: f64 = 13.0;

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

// Exercises window mode of the rappel binary on GNOME Shell.
// Simulates rappel started with --window on a shell that prints the
// sample: a window of 80 by 24 cells opens, rather than a band over the
// work area, starts the shell on a grid of that size, shows the sample
// from its top left corner, and binds no hotkey.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn opens_a_window_of_80_by_24_cells() {
    logs();
    let mut session = session(1);
    // Start rappel in window mode; it takes the focus.
    let mut rappel = start(&mut session, &["--window"]);
    let window = focused(&session, APP_ID).unwrap().unwrap();
    // The window holds 80 by 24 cells, and is not maximized.
    let (width, height) = cell();
    assert_eq!((window.width, window.height), (80 * width, 24 * height));
    assert!(!maximized(&session, &window));
    // The full block in the top left corner of the sample shows in the
    // top left corner of the window.
    let block = ((window.x + 3) as u32, (window.y + 3) as u32);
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
