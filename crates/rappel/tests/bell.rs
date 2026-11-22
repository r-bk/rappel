mod common;

use std::{fs, path::Path};

use common::{Band, lavapipe, logs, rgb, session, work_area};
use rappel_harness::Area;

const PREFERENCES: &str = "org.gnome.desktop.wm.preferences";

// Exercises the bell on GNOME Shell: BEL of the shown tab rings the
// system bell through xdg-system-bell, which flashes the screen when the
// desktop's settings ask for a visual bell.
// Simulates a desktop with a visual bell that flashes the whole screen,
// and a program that rings the bell once.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn rings_the_system_bell() {
    logs();
    let mut session = session(1);
    session
        .set_flag(PREFERENCES, "audible-bell", false)
        .unwrap();
    session.set_flag(PREFERENCES, "visual-bell", true).unwrap();
    session
        .set_setting(PREFERENCES, "visual-bell-type", "fullscreen-flash")
        .unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bell.sh");
    let marker = session.dir().join("bell");
    let vars = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("SHELL", script.into_os_string()),
        ("BELL_LOG", marker.into_os_string()),
    ];
    let _band = Band::start_with(&mut session, vars);
    let ready = session.dir().join("bell.ready");
    session
        .wait_for("the program to start", |_| Ok(ready.exists().then_some(())))
        .unwrap();
    // Record a corner of the desktop below the band, then ring the bell
    // until the flash changes the color of the corner.
    let [x, y, width, height] = work_area(&session);
    let corner = Area {
        x: (x + width - 4) as u32,
        y: (y + height - 4) as u32,
        width: 2,
        height: 2,
    };
    let desktop = rgb(session.frame().unwrap().pixel(corner.x, corner.y));
    let flashed = |pixel: [u8; 3]| {
        pixel
            .iter()
            .zip(desktop)
            .any(|(&shown, under)| shown.abs_diff(under) > 40)
    };
    let recording = session.record(corner).unwrap();
    recording.wait_for("a frame", |_| true).unwrap();
    fs::write(session.dir().join("bell.ring"), "").unwrap();
    recording
        .wait_for("the flash", |frame| flashed(rgb(frame.pixel(0, 0))))
        .unwrap();
    // The frame recorded before the bell showed no flash.
    let frames = recording.stop().unwrap();
    assert!(!flashed(rgb(frames[0].pixel(0, 0))));
}
