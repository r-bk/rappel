#![allow(dead_code)]

use std::{ffi::OsString, fs, path::Path};

use rappel_harness::{App, Client, Error, Session, SessionOptions, Window};

pub const APP_ID: &str = "io.rbk.rappel";
const VULKAN_DRIVERS: &str = "/usr/share/vulkan/icd.d";
const DEFAULT_SIZE: f64 = 0.8;

pub fn logs() {
    let filter = tracing_subscriber::EnvFilter::try_from_env("RAPPEL_LOG")
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_test_writer()
        .try_init();
}

pub fn session(monitors: u32) -> Session {
    Session::start(SessionOptions {
        monitors,
        apps: vec![App {
            id: APP_ID.to_owned(),
            exec: env!("CARGO_BIN_EXE_rappel").into(),
            shortcuts: vec![("toggle".to_owned(), "F11".to_owned())],
        }],
        ..SessionOptions::default()
    })
    .unwrap()
}

pub fn focused(session: &Session, app_id: &str) -> Result<Option<Window>, Error> {
    Ok(session
        .windows()?
        .into_iter()
        .find(|window| window.app_id == app_id && window.focused))
}

pub fn sample() -> OsString {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rappel-textlab/fixtures/sample.sh")
        .into_os_string()
}

pub fn lavapipe() -> OsString {
    fs::read_dir(VULKAN_DRIVERS)
        .unwrap()
        .filter_map(Result::ok)
        .find(|entry| entry.file_name().to_string_lossy().starts_with("lvp_icd"))
        .expect("lavapipe, from mesa-vulkan-drivers, is installed")
        .path()
        .into_os_string()
}

pub fn start(session: &mut Session, args: &[&str]) -> Client {
    start_with(
        session,
        args,
        [("VK_DRIVER_FILES", lavapipe()), ("SHELL", sample())],
    )
}

pub fn start_with(
    session: &mut Session,
    args: &[&str],
    vars: impl IntoIterator<Item = (&'static str, OsString)>,
) -> Client {
    let env = vars.into_iter().chain([("RAPPEL_LOG", "info".into())]);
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

pub fn configure(session: &Session, text: &str) {
    let dir = session.dir().join("config").join("rappel");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.kdl"), text).unwrap();
}

pub fn work_area(session: &Session) -> [i32; 4] {
    session
        .eval(
            "const a = Main.layoutManager.getWorkAreaForMonitor(0);
            [a.x, a.y, a.width, a.height]",
        )
        .unwrap()
}

pub fn default_band(session: &Session) -> [i32; 4] {
    let [x, y, width, height] = work_area(session);
    let band_width = (f64::from(width) * DEFAULT_SIZE).round() as i32;
    let band_height = (f64::from(height) * DEFAULT_SIZE).round() as i32;
    [x + (width - band_width) / 2, y, band_width, band_height]
}

pub fn logged(dir: &Path, text: &str) -> bool {
    fs::read_to_string(dir.join("log").join("rappel")).is_ok_and(|log| log.contains(text))
}
