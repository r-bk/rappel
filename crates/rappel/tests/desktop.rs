mod common;

use std::{fs, path::Path};

use common::{Band, close, default_band, lavapipe, logs, rgb, session, start_with};
use rappel_harness::{Area, Session};

fn logged_line(dir: &Path, parts: &[&str]) -> bool {
    fs::read_to_string(dir.join("log/rappel")).is_ok_and(|log| {
        log.lines()
            .any(|line| parts.iter().all(|part| line.contains(part)))
    })
}

fn changed(dir: &Path, key: &str, value: &str) -> bool {
    logged_line(
        dir,
        &[
            "a desktop setting changed",
            &format!("key=\"{key}\""),
            &format!("value={value}"),
        ],
    )
}

// Exercises reading the desktop's settings and following their changes.
// Simulates a user who, while rappel runs, switches from the dark style to
// the light one in Settings and picks another monospace font.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn follows_the_desktops_settings() {
    logs();
    let mut session = session(1);
    let _band = Band::start(&mut session);
    // rappel reads the settings from the portal as it starts.
    session
        .wait_for("rappel to read the desktop's settings", |session| {
            Ok(
                logged_line(session.dir(), &["the desktop's settings desktop=Desktop {"])
                    .then_some(()),
            )
        })
        .unwrap();
    // The light style reaches rappel as the portal's color scheme.
    session
        .set_setting(
            "org.gnome.desktop.interface",
            "color-scheme",
            "prefer-light",
        )
        .unwrap();
    session
        .wait_for("rappel to follow the style", |session| {
            Ok(changed(session.dir(), "color-scheme", "uint32 2").then_some(()))
        })
        .unwrap();
    // A new monospace font reaches rappel too.
    session
        .set_setting(
            "org.gnome.desktop.interface",
            "monospace-font-name",
            "Ubuntu Mono 13",
        )
        .unwrap();
    session
        .wait_for("rappel to follow the font", |session| {
            Ok(changed(session.dir(), "monospace-font-name", "\"Ubuntu Mono 13\"").then_some(()))
        })
        .unwrap();
}

fn wait_for_colors(
    session: &mut Session,
    what: &str,
    [cursor, empty]: [(u32, u32); 2],
    [color, background]: [[u8; 3]; 2],
) {
    session
        .wait_for(what, |session| {
            let frame = session.frame()?;
            let shown = close(rgb(frame.pixel(cursor.0, cursor.1)), color)
                && close(rgb(frame.pixel(empty.0, empty.1)), background);
            Ok(shown.then_some(()))
        })
        .unwrap();
}

fn reported(path: &Path, report: &[u8]) -> bool {
    fs::read(path).is_ok_and(|bytes| bytes.windows(report.len()).any(|part| part == report))
}

// Exercises the colors that follow the desktop's style and accent.
// Simulates a user who, while the band shows a shell that asked for the
// reports of the color scheme, switches from the dark style to GNOME's
// Default style, then picks the teal accent.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn follows_the_style_and_the_accent() {
    logs();
    let mut session = session(1);
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    // Start rappel on a script that records every report of the color
    // scheme in a file.
    let schemes = session.dir().join("schemes");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/scheme.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into()),
        ("SCHEMES", schemes.clone().into()),
    ];
    let [x, y, width, height] = default_band(&session);
    let places = [
        ((x + 3) as u32, (y + 3) as u32),
        ((x + width - 20) as u32, (y + height / 2) as u32),
    ];
    // Record a pixel of the band's background from before rappel starts.
    let recording = session
        .record(Area {
            x: places[1].0,
            y: places[1].1,
            width: 1,
            height: 1,
        })
        .unwrap();
    let mut rappel = start_with(&mut session, &[], vars);
    // The band shows dark, with the block cursor in the standalone blue of
    // the dark style, and the script's query got the dark reply.
    wait_for_colors(
        &mut session,
        "the dark theme",
        places,
        [[0x81, 0xd0, 0xff], [0x1d, 0x1d, 0x20]],
    );
    // No frame before showed the light background: the first frame
    // already followed the desktop.
    let frames = recording.stop().unwrap();
    let light = frames
        .iter()
        .filter(|frame| close(rgb(frame.pixel(0, 0)), [0xff, 0xff, 0xff]))
        .count();
    assert_eq!(
        light,
        0,
        "{light} of {} frames show the light theme",
        frames.len()
    );
    session
        .wait_for("the reply of the dark scheme", |_| {
            Ok(reported(&schemes, b"\x1b[?997;1n").then_some(()))
        })
        .unwrap();
    // GNOME's Default style turns the band light, the cursor takes the
    // darker blue of the light style, and the script gets a report.
    session
        .set_setting("org.gnome.desktop.interface", "color-scheme", "default")
        .unwrap();
    wait_for_colors(
        &mut session,
        "the light theme",
        places,
        [[0x04, 0x61, 0xbe], [0xff, 0xff, 0xff]],
    );
    session
        .wait_for("the report of the light scheme", |_| {
            Ok(reported(&schemes, b"\x1b[?997;2n").then_some(()))
        })
        .unwrap();
    // The teal accent colors the cursor.
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "teal")
        .unwrap();
    wait_for_colors(
        &mut session,
        "the teal cursor",
        places,
        [[0x00, 0x71, 0x84], [0xff, 0xff, 0xff]],
    );
    assert!(!rappel.has_exited(), "rappel exited");
}
