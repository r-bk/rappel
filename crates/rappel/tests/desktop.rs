mod common;

use std::{fs, path::Path};

use common::{
    Band, changed, close, configure, default_band, lavapipe, logged_line, logs, rgb, session,
    shown_size, sizes, start_with, wait_for_hotkey,
};
use rappel_harness::{Area, Session};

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
            "Ubuntu Mono 14",
        )
        .unwrap();
    session
        .wait_for("rappel to follow the font", |session| {
            Ok(changed(session.dir(), "monospace-font-name", "\"Ubuntu Mono 14\"").then_some(()))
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
    reports(path, report) > 0
}

fn reports(path: &Path, report: &[u8]) -> usize {
    fs::read(path).map_or(0, |bytes| {
        bytes
            .windows(report.len())
            .filter(|part| *part == report)
            .count()
    })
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
    // Wait until rappel has bound its hotkey, before a setting changes.
    wait_for_hotkey(&mut session, &mut rappel);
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

// Exercises the built-in palettes of other projects and a theme of the
// user's own.
// Simulates a user whose config names Tokyo Night for the dark style and
// Solarized Light for the light one, who switches from the dark style to
// GNOME's Default style, then names Gruvbox Dark for both, then a light
// theme of their own, whose background they change, while the band shows a
// shell that asked for the reports of the color scheme.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_the_palettes_of_the_config() {
    logs();
    let mut session = session(1);
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    configure(
        &session,
        "appearance {\n    theme light=\"solarized-light\" dark=\"tokyo-night\"\n}\n",
    );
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
    let mut rappel = start_with(&mut session, &[], vars);
    // The dark style takes Tokyo Night's background, with the block
    // cursor in the standalone blue of the dark style, and the script's
    // query gets the dark reply.
    wait_for_colors(
        &mut session,
        "Tokyo Night",
        places,
        [[0x81, 0xd0, 0xff], [0x1a, 0x1b, 0x26]],
    );
    session
        .wait_for("the reply of the dark scheme", |_| {
            Ok(reported(&schemes, b"\x1b[?997;1n").then_some(()))
        })
        .unwrap();
    // Wait until rappel has bound its hotkey, before a setting changes.
    wait_for_hotkey(&mut session, &mut rappel);
    // GNOME's Default style takes Solarized Light, the cursor takes the
    // darker blue of the light style, and the script gets a report.
    session
        .set_setting("org.gnome.desktop.interface", "color-scheme", "default")
        .unwrap();
    wait_for_colors(
        &mut session,
        "Solarized Light",
        places,
        [[0x04, 0x61, 0xbe], [0xfd, 0xf6, 0xe3]],
    );
    session
        .wait_for("the report of the light scheme", |_| {
            Ok(reported(&schemes, b"\x1b[?997;2n").then_some(()))
        })
        .unwrap();
    // Gruvbox Dark named for both styles applies at once. It is a dark
    // palette, so the light style of the desktop gets the dark cursor, and
    // the script a second report of the dark scheme.
    configure(&session, "appearance {\n    theme \"gruvbox-dark\"\n}\n");
    wait_for_colors(
        &mut session,
        "Gruvbox Dark",
        places,
        [[0x81, 0xd0, 0xff], [0x28, 0x28, 0x28]],
    );
    session
        .wait_for("the second report of the dark scheme", |_| {
            Ok((reports(&schemes, b"\x1b[?997;1n") == 2).then_some(()))
        })
        .unwrap();
    // A theme of the user's own applies at once too. Its colors make it a
    // light one, so the cursor turns dark, and the script gets a second
    // report of the light scheme.
    let own = |background: &str| {
        format!(
            "appearance {{\n    themes {{ theme \"own\" background=\"{background}\" foreground=\"#302010\" }}\n    theme \"own\"\n}}\n"
        )
    };
    configure(&session, &own("#e0d0c0"));
    wait_for_colors(
        &mut session,
        "a theme of the user's own",
        places,
        [[0x04, 0x61, 0xbe], [0xe0, 0xd0, 0xc0]],
    );
    session
        .wait_for("the second report of the light scheme", |_| {
            Ok((reports(&schemes, b"\x1b[?997;2n") == 2).then_some(()))
        })
        .unwrap();
    // A change of its background alone shows at once.
    configure(&session, &own("#c0d0e0"));
    wait_for_colors(
        &mut session,
        "the changed theme",
        places,
        [[0x04, 0x61, 0xbe], [0xc0, 0xd0, 0xe0]],
    );
    assert!(!rappel.has_exited(), "rappel exited");
}

// Exercises the color scheme that the config pins.
// Simulates a user whose config pins the light scheme while the desktop is
// dark, who switches the desktop's style to Default and back to dark, then
// picks the teal accent, then lets the config follow the desktop again,
// while the band shows a shell that asked for the reports of the color
// scheme.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn takes_the_color_scheme_of_the_config() {
    logs();
    let mut session = session(1);
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "blue")
        .unwrap();
    configure(&session, "appearance {\n    color-scheme \"light\"\n}\n");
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
    let mut rappel = start_with(&mut session, &[], vars);
    // The light scheme of the config wins over the dark style of the
    // desktop: the band shows light, with the cursor in the darker blue of
    // the light style, and the script's query gets the light reply.
    wait_for_colors(
        &mut session,
        "the light theme",
        places,
        [[0x04, 0x61, 0xbe], [0xff, 0xff, 0xff]],
    );
    session
        .wait_for("the reply of the light scheme", |_| {
            Ok(reported(&schemes, b"\x1b[?997;2n").then_some(()))
        })
        .unwrap();
    // Wait until rappel has bound its hotkey, before a setting changes.
    wait_for_hotkey(&mut session, &mut rappel);
    // Switch the desktop's style to Default and back to dark, and wait
    // until rappel has read each switch.
    for (style, value) in [("default", "uint32 0"), ("prefer-dark", "uint32 1")] {
        session
            .set_setting("org.gnome.desktop.interface", "color-scheme", style)
            .unwrap();
        session
            .wait_for("rappel to read the style", |session| {
                Ok(changed(session.dir(), "color-scheme", value).then_some(()))
            })
            .unwrap();
    }
    // The teal accent reaches rappel after both switches. It colors the
    // cursor in the teal of the light style, and the band stays light.
    session
        .set_setting("org.gnome.desktop.interface", "accent-color", "teal")
        .unwrap();
    wait_for_colors(
        &mut session,
        "the teal cursor of the light theme",
        places,
        [[0x00, 0x71, 0x84], [0xff, 0xff, 0xff]],
    );
    // The system scheme applies at once and follows the dark style of the
    // desktop: the band turns dark, with the cursor in the teal of the
    // dark style, and the script gets the report of the dark scheme.
    configure(&session, "appearance {\n    color-scheme \"system\"\n}\n");
    wait_for_colors(
        &mut session,
        "the dark theme",
        places,
        [[0x7b, 0xdf, 0xf4], [0x1d, 0x1d, 0x20]],
    );
    session
        .wait_for("the report of the dark scheme", |_| {
            Ok(reported(&schemes, b"\x1b[?997;1n").then_some(()))
        })
        .unwrap();
    // The switches of the desktop's style sent no report: the only light
    // one is the reply to the query.
    assert_eq!(reports(&schemes, b"\x1b[?997;2n"), 1);
    assert!(!rappel.has_exited(), "rappel exited");
}

// Exercises the font that follows the desktop's monospace font and text
// size.
// Simulates a user who, while the band shows a shell that records each
// size of its terminal, picks the monospace font at twice its size, then
// halves the text size, as Settings scales it for accessibility.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn follows_the_font_and_the_text_size() {
    logs();
    let mut session = session(1);
    let path = session.dir().join("sizes");
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sizes.sh");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into()),
        ("SIZES", path.clone().into()),
    ];
    let mut rappel = start_with(&mut session, &[], vars);
    // The hidden start begins the shell at a grid estimated from the whole
    // monitor, and the first show gives it the grid of the band in Ubuntu
    // Mono 13.
    let first = shown_size(&mut session, &path);
    // Wait until rappel has bound its hotkey, before a setting changes.
    wait_for_hotkey(&mut session, &mut rappel);
    // The font at twice its size gives the grid fewer than 60% of its rows
    // and columns.
    session
        .set_setting(
            "org.gnome.desktop.interface",
            "monospace-font-name",
            "Ubuntu Mono 26",
        )
        .unwrap();
    let larger = session
        .wait_for("the grid of the larger font", |_| {
            Ok(sizes(&path).last().copied().filter(|&size| size != first))
        })
        .unwrap();
    assert!(
        larger.0 * 5 < first.0 * 3 && larger.1 * 5 < first.1 * 3,
        "{first:?} then {larger:?}"
    );
    // Half the text size gives Ubuntu Mono 26 the size of Ubuntu Mono 13
    // again, and so the first grid.
    session
        .set_number("org.gnome.desktop.interface", "text-scaling-factor", 0.5)
        .unwrap();
    session
        .wait_for("the grid at half the text size", |_| {
            Ok((sizes(&path).last() == Some(&first)).then_some(()))
        })
        .unwrap();
    assert!(!rappel.has_exited(), "rappel exited");
}
