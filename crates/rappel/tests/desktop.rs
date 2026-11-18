mod common;

use std::{fs, path::Path};

use common::{Band, logs, session};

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
// Simulates a user who, while rappel runs, switches to the dark style in
// Settings and picks another monospace font.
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
    // The dark style reaches rappel as the portal's color scheme.
    session
        .set_setting("org.gnome.desktop.interface", "color-scheme", "prefer-dark")
        .unwrap();
    session
        .wait_for("rappel to follow the style", |session| {
            Ok(changed(session.dir(), "color-scheme", "uint32 1").then_some(()))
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
