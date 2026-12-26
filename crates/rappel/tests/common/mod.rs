#![allow(dead_code)]

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    os::unix::net::UnixStream,
    path::Path,
    process::{Command, ExitStatus},
    thread::{self, JoinHandle},
};

use rappel_harness::{
    App, Client, Desktop, Error, Frame, Session, SessionOptions, Window, reference,
};
use rappel_ui::Theme;
use rappel_vt::ColorScheme;
use wayland_client::Connection;

pub const APP_ID: &str = "io.rbk.rappel";
pub const BAND_LINE: i32 = 1;
pub const PADDING: i32 = 1;
pub const PADDING_BOTTOM: i32 = 2;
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

fn options(desktop: Desktop, monitors: u32) -> SessionOptions {
    SessionOptions {
        desktop,
        monitors,
        apps: vec![App {
            id: APP_ID.to_owned(),
            exec: env!("CARGO_BIN_EXE_rappel").into(),
            shortcuts: vec![("toggle".to_owned(), "F12".to_owned())],
        }],
        ..SessionOptions::default()
    }
}

// Starts a session of KWin with the given settings of rappel, which is dark
// as in the sessions of GNOME Shell, or none where KWin is not installed.
pub fn kwin_session(monitors: u32, placement: &str, root: &str) -> Option<Session> {
    dark_session(options(Desktop::Kwin, monitors), placement, root)
}

// Starts such a session of labwc, whose monitors have the one size that the
// harness offers there.
pub fn labwc_session(monitors: u32, placement: &str, root: &str) -> Option<Session> {
    let options = SessionOptions {
        height: 720,
        ..options(Desktop::Labwc, monitors)
    };
    dark_session(options, placement, root)
}

fn dark_session(options: SessionOptions, placement: &str, root: &str) -> Option<Session> {
    if !options.desktop.is_installed() {
        let compositor = options.desktop.compositor();
        eprintln!("skipped: {compositor} is not on the PATH");
        return None;
    }
    let session = Session::start(options).unwrap();
    configure(
        &session,
        &format!(
            "{root}\nappearance {{\n    color-scheme \"dark\"\n    placement {placement}\n}}\n"
        ),
    );
    Some(session)
}

pub fn session(monitors: u32) -> Session {
    let session = Session::start(options(Desktop::Gnome, monitors)).unwrap();
    for (key, value) in [
        ("color-scheme", "prefer-dark"),
        ("monospace-font-name", "Ubuntu Mono 13"),
        ("font-name", "Ubuntu Sans 11"),
        ("font-antialiasing", "rgba"),
    ] {
        session
            .set_setting("org.gnome.desktop.interface", key, value)
            .unwrap();
    }
    session
}

// KWin names a layer surface after the program that made it, since a layer
// surface has no app id.
fn belongs(window: &Window, app_id: &str) -> bool {
    window.app_id == app_id || app_id == APP_ID && window.app_id == "rappel"
}

pub fn focused(session: &Session, app_id: &str) -> Result<Option<Window>, Error> {
    Ok(session
        .windows()?
        .into_iter()
        .find(|window| belongs(window, app_id) && window.focused))
}

pub fn reference_client(session: &mut Session) -> (JoinHandle<Result<(), Error>>, Window) {
    client(session, reference::run)
}

pub fn striped_client(session: &mut Session) -> (JoinHandle<Result<(), Error>>, Window) {
    client(session, reference::stripes)
}

fn client(
    session: &mut Session,
    run: fn(&Connection) -> Result<(), Error>,
) -> (JoinHandle<Result<(), Error>>, Window) {
    let socket = session.wayland_socket();
    let client = thread::spawn(move || {
        let stream = UnixStream::connect(socket).unwrap();
        let connection = Connection::from_socket(stream).unwrap();
        run(&connection)
    });
    let window = session
        .wait_for("the reference client to get the focus", |session| {
            assert!(!client.is_finished(), "the reference client stopped");
            focused(session, reference::APP_ID)
        })
        .unwrap();
    (client, window)
}

pub fn click_below_the_band(session: &mut Session, below: &Window) {
    let [_, top, _, height] = work_area(session);
    let band_bottom = top + (f64::from(height) * 0.5).round() as i32;
    let target = (below.x + below.width / 2, below.y + below.height - 10);
    assert!(target.1 > band_bottom);
    session
        .click(f64::from(target.0), f64::from(target.1))
        .unwrap();
    session
        .wait_for("the reference client to get the focus back", |session| {
            focused(session, reference::APP_ID)
        })
        .unwrap();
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
    let mut rappel = launch(session, args, vars);
    session
        .wait_for("rappel to get the focus", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            focused(session, APP_ID)
        })
        .unwrap();
    rappel
}

pub fn launch(
    session: &mut Session,
    args: &[&str],
    vars: impl IntoIterator<Item = (&'static str, OsString)>,
) -> Client {
    let env: Vec<(&'static str, OsString)> = vars
        .into_iter()
        .chain([("RAPPEL_LOG", "info".into())])
        .collect();
    let rappel_args = ["run"].iter().chain(args);
    let mut rappel = session
        .spawn_with_env(
            "rappel",
            env!("CARGO_BIN_EXE_rappel"),
            rappel_args,
            env.clone(),
        )
        .unwrap();
    if !args.contains(&"--window") {
        session
            .wait_for("rappel to own its name", |session| {
                assert!(!rappel.has_exited(), "rappel exited");
                Ok(logged(session.dir(), "rappel owns its name").then_some(()))
            })
            .unwrap();
        let mut show = session
            .spawn_with_env("start-show", env!("CARGO_BIN_EXE_rappel"), ["show"], env)
            .unwrap();
        let status = session
            .wait_for("rappel show", |_| Ok(show.exit_status()))
            .unwrap();
        assert!(status.success(), "rappel show failed");
    }
    rappel
}

pub fn configure(session: &Session, text: &str) {
    let dir = session.dir().join("config").join("rappel");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("config.kdl"), text).unwrap();
}

pub fn sizes(path: &Path) -> Vec<(u32, u32)> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (rows, cols) = line.split_once(' ')?;
            Some((rows.parse().ok()?, cols.parse().ok()?))
        })
        .collect()
}

pub fn shown_size(session: &mut Session, path: &Path) -> (u32, u32) {
    session
        .wait_for("the shell to take the grid of the shown band", |session| {
            let grid = shown_grid(session.dir());
            Ok(grid.filter(|grid| sizes(path).last() == Some(grid)))
        })
        .unwrap()
}

fn shown_grid(dir: &Path) -> Option<(u32, u32)> {
    let log = fs::read_to_string(dir.join("log/rappel")).ok()?;
    let line = log
        .lines()
        .find(|line| line.contains("the panes take the grids of their areas in a new grid"))?;
    let field = |name: &str| {
        line.split(' ')
            .find_map(|part| part.strip_prefix(name)?.parse().ok())
    };
    Some((field("rows=")?, field("cols=")?))
}

pub fn work_area(session: &Session) -> [i32; 4] {
    let area = match session.desktop() {
        Desktop::Gnome => "Main.layoutManager.getWorkAreaForMonitor(0)",
        Desktop::Kwin => {
            "workspace.clientArea(KWin.MaximizeArea, workspace.screens[0], workspace.currentDesktop)"
        }
        Desktop::Labwc => {
            let frame = session.frame().unwrap();
            return [0, 0, frame.width as i32, frame.height as i32];
        }
    };
    session
        .eval(&format!("const a = {area}; [a.x, a.y, a.width, a.height]"))
        .unwrap()
}

pub fn default_band(session: &Session) -> [i32; 4] {
    let [x, y, width, height] = work_area(session);
    let band_width = (f64::from(width) * DEFAULT_SIZE).round() as i32;
    let band_height = (f64::from(height) * DEFAULT_SIZE).round() as i32;
    [x + (width - band_width) / 2, y, band_width, band_height]
}

// Waits until rappel has bound its hotkey. GNOME stores the shortcut in
// the settings file of the session, so a setting that a test changes
// before then can go back to its old value.
pub fn wait_for_hotkey(session: &mut Session, rappel: &mut Client) {
    session
        .wait_for("the hotkey to be bound", |session| {
            assert!(!rappel.has_exited(), "rappel exited");
            Ok(logged(session.dir(), "the hotkey is bound").then_some(()))
        })
        .unwrap();
}

pub fn logged(dir: &Path, text: &str) -> bool {
    fs::read_to_string(dir.join("log").join("rappel")).is_ok_and(|log| log.contains(text))
}

pub fn logged_line(dir: &Path, parts: &[&str]) -> bool {
    fs::read_to_string(dir.join("log/rappel")).is_ok_and(|log| {
        log.lines()
            .any(|line| parts.iter().all(|part| line.contains(part)))
    })
}

pub fn changed(dir: &Path, key: &str, value: &str) -> bool {
    logged_line(
        dir,
        &[
            "a desktop setting changed",
            &format!("key=\"{key}\""),
            &format!("value={value}"),
        ],
    )
}

pub fn rgb(pixel: [u8; 4]) -> [u8; 3] {
    [pixel[0], pixel[1], pixel[2]]
}

pub fn theme() -> Theme {
    Theme::gnome(ColorScheme::Dark, None, false)
}

pub fn foreground() -> [u8; 3] {
    let color = theme().palette.foreground;
    [color.r, color.g, color.b]
}

pub fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)
}

pub struct Cell {
    pub left: i32,
    pub width: i32,
    pub height: i32,
}

pub fn lit(frame: &Frame, x: i32, y: i32) -> bool {
    close(rgb(frame.pixel(x as u32, y as u32)), foreground())
}

pub fn block(frame: &Frame, (left, top): (i32, i32), right: i32) -> Option<Cell> {
    let y = top + 2;
    let end = (left..right).rev().find(|&x| lit(frame, x, y))?;
    let start = (left..end).rev().find(|&x| !lit(frame, x, y))? + 1;
    let height = (top..top + 100).find(|&y| !lit(frame, start, y))? - top;
    (height > 0).then_some(Cell {
        left: start,
        width: end + 1 - start,
        height,
    })
}

pub fn install_fixture_fonts(session: &Session, names: &[&str]) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rappel-text/fixtures/fonts");
    let fonts = session.dir().join("data").join("fonts");
    fs::create_dir_all(&fonts).unwrap();
    for name in names {
        fs::copy(fixtures.join(name), fonts.join(name)).unwrap();
    }
    let config = session.dir().join("config").join("fontconfig");
    fs::create_dir_all(&config).unwrap();
    let rule = format!(
        "<?xml version=\"1.0\"?>\n\
         <!DOCTYPE fontconfig SYSTEM \"urn:fontconfig:fonts.dtd\">\n\
         <fontconfig>\n  <selectfont>\n    \
         <rejectfont><glob>*</glob></rejectfont>\n    \
         <acceptfont><glob>{}/*</glob></acceptfont>\n  \
         </selectfont>\n</fontconfig>\n",
        fonts.display()
    );
    fs::write(config.join("fonts.conf"), rule).unwrap();
    // fontconfig, with the directories of the session, lists the fixture
    // fonts and no other.
    let listed = Command::new("fc-list")
        .args(["-f", "%{file}\n"])
        .env("HOME", session.dir().join("home"))
        .env("XDG_CONFIG_HOME", session.dir().join("config"))
        .env("XDG_DATA_HOME", session.dir().join("data"))
        .env("XDG_CACHE_HOME", session.dir().join("cache"))
        .output()
        .unwrap();
    let listed: BTreeSet<String> = String::from_utf8_lossy(&listed.stdout)
        .lines()
        .filter_map(|file| Some(Path::new(file).file_name()?.to_string_lossy().into_owned()))
        .collect();
    let wanted: BTreeSet<String> = names.iter().map(|&name| name.to_owned()).collect();
    assert_eq!(listed, wanted);
}

pub fn rappel_window(session: &Session) -> Result<Option<Window>, Error> {
    Ok(session
        .windows()?
        .into_iter()
        .find(|window| belongs(window, APP_ID)))
}

pub struct Band {
    pub rappel: Client,
    pub window: Window,
    pub block: (u32, u32),
    pub desktop: [u8; 3],
}

impl Band {
    pub fn start(session: &mut Session) -> Band {
        Band::start_with(
            session,
            [("VK_DRIVER_FILES", lavapipe()), ("SHELL", sample())],
        )
    }

    pub fn start_with(
        session: &mut Session,
        vars: impl IntoIterator<Item = (&'static str, OsString)>,
    ) -> Band {
        let desktop = session.frame().unwrap();
        let mut rappel = start_with(session, &[], vars);
        wait_for_hotkey(session, &mut rappel);
        let window = rappel_window(session).unwrap().unwrap();
        let [x, y, ..] = default_band(session);
        let block = ((x + 3) as u32, (y + 3) as u32);
        let desktop = rgb(desktop.pixel(block.0, block.1));
        assert_ne!(
            desktop,
            foreground(),
            "the desktop has the color of the sample under the block"
        );
        let mut band = Band {
            rappel,
            window,
            block,
            desktop,
        };
        band.wait_shown(session);
        band
    }

    pub fn wait_shown(&mut self, session: &mut Session) {
        session
            .wait_for("the band to show", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let focused = focused(session, APP_ID)?.is_some();
                let shown = rgb(session.frame()?.pixel(self.block.0, self.block.1));
                Ok((focused && shown == foreground()).then_some(()))
            })
            .unwrap();
    }

    pub fn wait_hidden(&mut self, session: &mut Session) {
        session
            .wait_for("the band to hide", |session| {
                assert!(!self.rappel.has_exited(), "rappel exited");
                let gone = rappel_window(session)?.is_none();
                let shown = rgb(session.frame()?.pixel(self.block.0, self.block.1));
                Ok((gone && close(shown, self.desktop)).then_some(()))
            })
            .unwrap();
    }
}

pub fn run(session: &mut Session, name: &str, args: &[&str], token: Option<String>) -> ExitStatus {
    let env = token
        .map(|token| ("XDG_ACTIVATION_TOKEN", OsString::from(token)))
        .into_iter()
        .chain([("RAPPEL_LOG", "info".into())]);
    let mut command = session
        .spawn_with_env(name, env!("CARGO_BIN_EXE_rappel"), args, env)
        .unwrap();
    session
        .wait_for(name, |_| Ok(command.exit_status()))
        .unwrap()
}

fn erf(x: f64) -> f64 {
    let a = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * a);
    let poly = ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736)
        * t
        + 0.254_829_592)
        * t;
    x.signum() * (1.0 - poly * (-a * a).exp())
}

// The share of the desktop that libadwaita's shadows of a window with the
// focus cover a pixel out from the straight edge of the window.
pub fn shadow(out: f64) -> f64 {
    let cast = |blur: f64, spread: f64, alpha: f64| {
        let sigma = blur / 2.0;
        alpha * (0.5 - 0.5 * erf((out - spread) / (sigma * 2f64.sqrt())))
    };
    let line = if out < 1.0 { 0.05 } else { 0.0 };
    1.0 - (1.0 - cast(14.0, 5.0, 0.15)) * (1.0 - cast(5.0, 2.0, 0.1)) * (1.0 - line)
}

pub fn close_to(pixel: [u8; 3], wanted: [f64; 3], tolerance: f64) -> bool {
    pixel
        .iter()
        .zip(wanted)
        .all(|(&got, want)| (f64::from(got) - want).abs() <= tolerance)
}
