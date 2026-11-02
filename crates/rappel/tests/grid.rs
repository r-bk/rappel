use std::{ffi::OsString, fs, path::Path};

use rappel_harness::{Client, Error, Session, SessionOptions, Window};

const APP_ID: &str = "io.rbk.rappel";
const BAND_HEIGHT: f64 = 0.5;
const WHITE: [u8; 3] = [255, 255, 255];
const VULKAN_DRIVERS: &str = "/usr/share/vulkan/icd.d";

fn logs() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_test_writer()
        .try_init();
}

fn focused(session: &Session, app_id: &str) -> Result<Option<Window>, Error> {
    Ok(session
        .windows()?
        .into_iter()
        .find(|window| window.app_id == app_id && window.focused))
}

struct Points {
    block: (u32, u32),
    background: (u32, u32),
}

fn points(session: &Session) -> Points {
    let area: [i32; 4] = session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap();
    let band_height = (f64::from(area[3]) * BAND_HEIGHT).round() as i32;
    Points {
        block: ((area[0] + 3) as u32, (area[1] + 3) as u32),
        background: (
            (area[0] + area[2] - 20) as u32,
            (area[1] + band_height / 2) as u32,
        ),
    }
}

fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

fn lavapipe() -> OsString {
    fs::read_dir(VULKAN_DRIVERS)
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("lvp_icd"))
        .expect("lavapipe, from mesa-vulkan-drivers, is installed")
        .path()
        .into_os_string()
}

fn start(session: &mut Session, args: &[&str]) -> Client {
    let env = [
        ("VK_DRIVER_FILES", lavapipe()),
        ("RAPPEL_LOG", "info".into()),
    ];
    let mut rappel = session
        .spawn_with_env("rappel", env!("CARGO_BIN_EXE_rappel"), args, env)
        .unwrap();
    session
        .wait_for("rappel to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            focused(session, APP_ID)
        })
        .unwrap();
    rappel
}

fn wait_for_band(session: &mut Session, rappel: &mut Client, points: &Points, background: [u8; 3]) {
    session
        .wait_for("the sample on screen", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            let frame = session.frame()?;
            let block = rgb(frame.pixel(points.block.0, points.block.1));
            let shown = rgb(frame.pixel(points.background.0, points.background.1));
            let close = (0..3).all(|c| shown[c].abs_diff(background[c]) <= 2);
            Ok((block == WHITE && close).then_some(()))
        })
        .unwrap();
}

fn drew_with_lavapipe(dir: &Path) -> bool {
    fs::read_to_string(dir.join("log").join("rappel"))
        .is_ok_and(|log| log.contains("software=true"))
}

// Exercises the rappel binary at its default opacity on GNOME Shell.
// Simulates rappel started without options: the band shows the sample in
// white on an opaque black background at the top of the work area.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_sample_on_an_opaque_band() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    let points = points(&session);
    // Start rappel and wait until it has the focus.
    let mut rappel = start(&mut session, &[]);
    // The sample's top-left full block is white, and the band's background
    // right of the sample is black.
    wait_for_band(&mut session, &mut rappel, &points, [0, 0, 0]);
    // rappel drew with lavapipe, as the test asked.
    assert!(drew_with_lavapipe(session.dir()));
}

// Exercises the rappel binary with a translucent band on GNOME Shell.
// Simulates rappel started with --opacity 0.8: the sample stays opaque
// white, while the band's black background lets a fifth of the desktop
// through.
#[test]
#[ignore = "starts GNOME Shell; cargo xtask harness runs it"]
fn shows_the_sample_on_a_translucent_band() {
    logs();
    let mut session = Session::start(SessionOptions::default()).unwrap();
    let points = points(&session);
    // Note the desktop where the band's background will be, and check that
    // it is bright enough to tell a translucent band from an opaque one.
    let desktop = rgb(session
        .frame()
        .unwrap()
        .pixel(points.background.0, points.background.1));
    assert!(desktop.iter().any(|&c| c >= 32), "the desktop is too dark");
    // Start rappel at 80 percent opacity, which is an alpha of 204.
    let mut rappel = start(&mut session, &["--opacity", "0.8"]);
    // The sample's top-left full block is white, and the background shows
    // the desktop scaled by 1 - 204 / 255.
    let through = desktop.map(|c| (f64::from(c) * 51.0 / 255.0).round() as u8);
    wait_for_band(&mut session, &mut rappel, &points, through);
    // rappel drew with lavapipe, as the test asked.
    assert!(drew_with_lavapipe(session.dir()));
}
