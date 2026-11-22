mod common;

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use common::{Band, close_to, default_band, lavapipe, logs, rgb, session, theme};
use rappel_harness::Session;
use rappel_ui::Rgba;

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

fn start(session: &mut Session) -> (Band, impl Fn(&str) -> PathBuf + use<>) {
    // The accent of the desktop is the one of the theme the marks are
    // checked against.
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/marks.sh");
    let dir = session.dir().to_owned();
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("MARKS_LOG", dir.join("marks").into_os_string()),
    ];
    let band = Band::start_with(session, vars);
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
