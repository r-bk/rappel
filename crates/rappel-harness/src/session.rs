use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder, File, Permissions},
    future::{Future, poll_fn},
    io::{BufRead, BufReader, ErrorKind, Read, Write},
    mem::DropGuard,
    os::{
        fd::OwnedFd,
        unix::{
            fs::{DirBuilderExt, PermissionsExt},
            net::UnixStream,
        },
    },
    path::{Path, PathBuf},
    pin::{Pin, pin},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    task::Poll,
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, getuid, kill_process};
use serde::{Deserialize, de::DeserializeOwned};
use zbus::export::futures_core::Stream;

use crate::{
    Area, Error, Frame,
    capture::{self, Recorder},
    errors::kind::*,
    kwin::{self, Kwin},
    labwc::{self, Labwc, Toplevel},
    status::Watcher,
};

pub(crate) const READY_TIMEOUT: Duration = Duration::from_secs(30);
const STOP_TIMEOUT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);
const WAYLAND_DISPLAY: &str = "wayland-harness";
const SCREEN_CAST: &str = "org.gnome.Mutter.ScreenCast";
const CAST_SESSION: &str = "org.gnome.Mutter.ScreenCast.Session";
const REMOTE_DESKTOP: &str = "org.gnome.Mutter.RemoteDesktop";
const REMOTE_SESSION: &str = "org.gnome.Mutter.RemoteDesktop.Session";
const BUTTON_LEFT: u32 = 0x110;
const VERTICAL: u32 = 0;
const SOURCE_FINGER: u32 = 4;
const TEXT_UTF8: &str = "text/plain;charset=utf-8";
const KEY_LEFTSHIFT: u32 = 42;
const SESSION_ID: &str = "1";
const SYSTEMD: &str = "org.freedesktop.systemd1";
const SYSTEMD_PATH: &str = "/org/freedesktop/systemd1";
const SYSTEMD_MANAGER: &str = "org.freedesktop.systemd1.Manager";
const MOCK: &str = "org.freedesktop.DBus.Mock";
const START_UNIT: &str = "StartTransientUnit";
const START_UNIT_ARGS: &str = "ssa(sv)a(sa(sv))";
const UNIT_STARTED: &str = "ret = dbus.ObjectPath('/org/freedesktop/systemd1/job/1')";
const UNIT_REFUSED: &str =
    "raise dbus.exceptions.DBusException('refused', name='org.freedesktop.systemd1.UnitExists')";
const KEYFILE: &str = "\
[org/gnome/desktop/interface]
enable-animations=false
enable-hot-corners=false
cursor-blink=false

[org/gnome/desktop/notifications]
show-banners=false

[org/gnome/shell]
welcome-dialog-last-shown-version='999'
";
const GNOME_SHELL: &str = "gnome-shell";
const KWIN: &str = "kwin_wayland";
const LABWC: &str = "labwc";
const SYSTEM_SERVICES: &str = "/usr/share/dbus-1/services";
const PORTAL_SERVICES: [&str; 3] = [
    "org.freedesktop.portal.Desktop",
    "org.freedesktop.impl.portal.desktop.gnome",
    "org.gnome.Settings.GlobalShortcutsProvider",
];
const WINDOWS_SCRIPT: &str = "\
global.get_window_actors().map(actor => {
    const window = actor.meta_window;
    const rect = window.get_frame_rect();
    return {
        id: window.get_id(),
        app_id: window.get_wm_class() ?? '',
        title: window.get_title() ?? '',
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        focused: window.has_focus(),
        minimized: window.minimized,
    };
})";

static SESSIONS: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Desktop {
    #[default]
    Gnome,
    Kwin,
    Labwc,
}

impl Desktop {
    pub fn is_installed(self) -> bool {
        std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|dir| dir.join(self.compositor()).is_file())
        })
    }

    pub fn compositor(self) -> &'static str {
        match self {
            Desktop::Gnome => GNOME_SHELL,
            Desktop::Kwin => KWIN,
            Desktop::Labwc => LABWC,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Desktop::Gnome => "GNOME",
            Desktop::Kwin => "KDE",
            Desktop::Labwc => "labwc:wlroots",
        }
    }

    fn portal_services(self) -> &'static [&'static str] {
        match self {
            Desktop::Gnome => &PORTAL_SERVICES,
            Desktop::Kwin => &kwin::PORTAL_SERVICES,
            Desktop::Labwc => &[],
        }
    }

    fn display(self) -> &'static str {
        match self {
            Desktop::Gnome | Desktop::Kwin => WAYLAND_DISPLAY,
            Desktop::Labwc => labwc::DISPLAY,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionOptions {
    pub desktop: Desktop,
    pub width: u32,
    pub height: u32,
    pub monitors: u32,
    pub apps: Vec<App>,
    pub settings: Vec<Setting>,
}

impl Default for SessionOptions {
    fn default() -> Self {
        SessionOptions {
            desktop: Desktop::default(),
            width: 1280,
            height: 800,
            monitors: 1,
            apps: Vec::new(),
            settings: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub exec: PathBuf,
    pub shortcuts: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub path: String,
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Window {
    pub id: u64,
    pub app_id: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub focused: bool,
    pub minimized: bool,
}

pub struct Session {
    desktop: Desktop,
    dir: PathBuf,
    processes: Vec<(&'static str, Child)>,
    session_bus: String,
    system_bus: String,
    bus: Option<zbus::Connection>,
    remote: Option<Remote>,
    kwin: Option<Kwin>,
    labwc: Option<Labwc>,
    keep: bool,
}

struct Remote {
    session: zbus::OwnedObjectPath,
    stream: zbus::OwnedObjectPath,
    offered: Arc<Mutex<String>>,
}

impl Session {
    pub fn start(options: SessionOptions) -> Result<Session, Error> {
        let size = (options.width, options.height);
        if options.desktop == Desktop::Labwc && size != labwc::MONITOR {
            tracing::info!(
                options.width,
                options.height,
                "labwc has monitors of one size"
            );
            return unsupported("another size of the monitors");
        }
        let dir = make_dir().map_err(|error| {
            tracing::warn!(%error, "cannot make the session directory");
            DIR_FAILED
        })?;
        let mut session = Session {
            desktop: options.desktop,
            dir,
            processes: Vec::new(),
            session_bus: String::new(),
            system_bus: String::new(),
            bus: None,
            remote: None,
            kwin: None,
            labwc: None,
            keep: false,
        };
        session.prepare(&options.apps, &options.settings).map_err(|error| {
            tracing::warn!(%error, dir = %session.dir.display(), "cannot prepare the session directory");
            DIR_FAILED
        })?;
        if let Err(error) = session.launch(options) {
            session.keep = true;
            return Err(error);
        }
        Ok(session)
    }

    pub fn keep(&mut self) {
        self.keep = true;
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn desktop(&self) -> Desktop {
        self.desktop
    }

    pub fn wayland_socket(&self) -> PathBuf {
        self.dir.join("run").join(self.desktop.display())
    }

    pub fn spawn<I, S>(
        &self,
        name: &str,
        program: impl AsRef<OsStr>,
        args: I,
    ) -> Result<Client, Error>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.spawn_with_env(name, program, args, std::iter::empty())
    }

    pub fn spawn_with_env<I, S>(
        &self,
        name: &str,
        program: impl AsRef<OsStr>,
        args: I,
        env: impl IntoIterator<Item = (&'static str, OsString)>,
    ) -> Result<Client, Error>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut command = Command::new(program);
        command.args(args);
        let mut vars = self.client_env();
        vars.extend(env);
        let child = self.run(name, command, vars, false)?;
        Ok(Client { child })
    }

    pub fn eval<T: DeserializeOwned>(&self, script: &str) -> Result<T, Error> {
        if self.desktop == Desktop::Labwc {
            return unsupported("a script");
        }
        let result = match &self.kwin {
            Some(kwin) => kwin.eval(self.bus.as_ref().ok_or(NOT_READY)?, script)?,
            None => self.eval_in_shell(script)?,
        };
        serde_json::from_str(&result).map_err(|error| {
            tracing::info!(%error, result, "the result of the script is not the expected JSON");
            BAD_REPLY.into()
        })
    }

    fn eval_in_shell(&self, script: &str) -> Result<String, Error> {
        let reply = self.call(
            "org.gnome.Shell",
            "/org/gnome/Shell",
            "org.gnome.Shell",
            "Eval",
            &(script,),
        )?;
        let (done, result): (bool, String) = reply.body().deserialize().map_err(bad_reply)?;
        if !done {
            tracing::info!(script, result, "GNOME Shell cannot evaluate the script");
            return EVAL_FAILED.into();
        }
        Ok(result)
    }

    pub fn shell_version(&self) -> Result<u32, Error> {
        self.expect_gnome("the version of GNOME Shell")?;
        self.eval("parseInt(Config.PACKAGE_VERSION)")
    }

    pub fn windows(&self) -> Result<Vec<Window>, Error> {
        self.eval(match self.desktop {
            Desktop::Gnome => WINDOWS_SCRIPT,
            Desktop::Kwin => kwin::WINDOWS_SCRIPT,
            Desktop::Labwc => return unsupported("the places of the windows"),
        })
    }

    pub fn toplevels(&self) -> Result<Vec<Toplevel>, Error> {
        match &self.labwc {
            Some(labwc) => labwc.toplevels(),
            None => unsupported("the list of toplevels"),
        }
    }

    pub fn set_fullscreen(&self, app_id: &str, fullscreen: bool) -> Result<(), Error> {
        match &self.labwc {
            Some(labwc) => labwc.set_fullscreen(app_id, fullscreen),
            None => unsupported("a change to fullscreen"),
        }
    }

    pub fn activation_token(&self, app_id: &str) -> Result<String, Error> {
        self.expect_gnome("an activation token")?;
        let file = serde_json::to_string(&format!("{app_id}.desktop")).map_err(|error| {
            tracing::info!(%error, app_id, "cannot quote the name of the desktop file");
            BAD_REPLY
        })?;
        self.eval(&format!(
            "global.create_app_launch_context(global.display.get_current_time_roundtrip(), -1)
                .get_startup_notify_id(Gio.DesktopAppInfo.new({file}), [])"
        ))
    }

    pub fn set_setting(&self, schema: &str, key: &str, value: &str) -> Result<(), Error> {
        let text = quote(value, schema, key)?;
        self.change_setting(schema, key, "set_string", &text)
    }

    pub fn set_flag(&self, schema: &str, key: &str, value: bool) -> Result<(), Error> {
        self.change_setting(schema, key, "set_boolean", &value.to_string())
    }

    pub fn set_integer(&self, schema: &str, key: &str, value: i32) -> Result<(), Error> {
        self.change_setting(schema, key, "set_int", &value.to_string())
    }

    pub fn set_number(&self, schema: &str, key: &str, value: f64) -> Result<(), Error> {
        if !value.is_finite() {
            tracing::info!(
                schema,
                key,
                value,
                "a setting cannot take a number that is not finite"
            );
            return EVAL_FAILED.into();
        }
        self.change_setting(schema, key, "set_double", &value.to_string())
    }

    fn change_setting(
        &self,
        schema: &str,
        key: &str,
        setter: &str,
        value: &str,
    ) -> Result<(), Error> {
        self.expect_gnome("a change of a setting")?;
        let (schema_id, name) = (quote(schema, schema, key)?, quote(key, schema, key)?);
        let set: bool = self.eval(&format!(
            "(() => {{
                const settings = new Gio.Settings({{ schema_id: {schema_id} }});
                const set = settings.{setter}({name}, {value});
                Gio.Settings.sync();
                return set;
            }})()"
        ))?;
        if !set {
            tracing::info!(schema, key, value, "GNOME Shell did not change the setting");
            return EVAL_FAILED.into();
        }
        Ok(())
    }

    pub fn frame(&self) -> Result<Frame, Error> {
        if self.desktop == Desktop::Labwc {
            return self.frame_of(0);
        }
        let bus = self.bus.as_ref().ok_or(NOT_READY)?;
        if self.desktop == Desktop::Kwin {
            let screen: String = self.eval("workspace.screens[0].name")?;
            return kwin::frame(bus, &screen);
        }
        let cast = DropGuard::new(create_cast(bus)?, |cast| stop_cast(bus, &cast));
        let node = start_cast(bus, &cast)?;
        capture::capture(&self.pipewire(), node, READY_TIMEOUT)
    }

    pub fn frame_of(&self, monitor: usize) -> Result<Frame, Error> {
        match &self.labwc {
            Some(labwc) => labwc.frame(monitor),
            None => unsupported("a frame of a chosen monitor"),
        }
    }

    pub fn record(&self, area: Area) -> Result<Recording, Error> {
        self.expect_gnome("a recording")?;
        let bus = self.bus.as_ref().ok_or(NOT_READY)?;
        let cast = DropGuard::new(create_cast(bus)?, |cast| stop_cast(bus, &cast));
        let node = start_cast(bus, &cast)?;
        let recorder = Recorder::start(self.pipewire(), node, area, READY_TIMEOUT)?;
        Ok(Recording {
            recorder,
            bus: bus.clone(),
            cast: Some(DropGuard::dismiss(cast)),
        })
    }

    fn pipewire(&self) -> PathBuf {
        self.dir.join("run/pipewire-0")
    }

    pub fn press_key(&self, keycode: u32) -> Result<(), Error> {
        self.hold_key(keycode)?;
        self.release_key(keycode)
    }

    pub fn hold_key(&self, keycode: u32) -> Result<(), Error> {
        self.key(keycode, true)
    }

    pub fn release_key(&self, keycode: u32) -> Result<(), Error> {
        self.key(keycode, false)
    }

    fn key(&self, keycode: u32, pressed: bool) -> Result<(), Error> {
        if let Some(labwc) = &self.labwc {
            return labwc.key(keycode, pressed);
        }
        match &self.kwin {
            Some(kwin) => kwin.input.key(keycode, pressed),
            None => self.input("NotifyKeyboardKeycode", &(keycode, pressed)),
        }
    }

    pub fn click(&self, x: f64, y: f64) -> Result<(), Error> {
        self.move_pointer(x, y)?;
        self.hold_button(BUTTON_LEFT)?;
        self.release_button(BUTTON_LEFT)
    }

    pub fn move_pointer(&self, x: f64, y: f64) -> Result<(), Error> {
        if let Some(kwin) = &self.kwin {
            return kwin.input.move_pointer(x, y);
        }
        if let Some(labwc) = &self.labwc {
            return labwc.move_pointer(x, y);
        }
        let stream = self.remote()?.stream.to_string();
        self.input("NotifyPointerMotionAbsolute", &(stream.as_str(), x, y))
    }

    pub fn hold_button(&self, code: u32) -> Result<(), Error> {
        self.button(code, true)
    }

    pub fn release_button(&self, code: u32) -> Result<(), Error> {
        self.button(code, false)
    }

    pub fn scroll(&self, steps: i32) -> Result<(), Error> {
        match &self.kwin {
            Some(kwin) => kwin.input.scroll(steps),
            None => self.input("NotifyPointerAxisDiscrete", &(VERTICAL, steps)),
        }
    }

    pub fn scroll_by(&self, distance: f64) -> Result<(), Error> {
        match &self.kwin {
            Some(kwin) => kwin.input.scroll_by(distance),
            None => self.input("NotifyPointerAxis", &(0.0, distance, SOURCE_FINGER)),
        }
    }

    pub fn set_clipboard(&self, text: &str) -> Result<(), Error> {
        let remote = self.remote()?;
        *remote
            .offered
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = text.to_owned();
        let options = HashMap::from([("mime-types", zbus::Variant::from(vec![TEXT_UTF8]))]);
        let session = remote.session.to_string();
        self.call(
            REMOTE_DESKTOP,
            &session,
            REMOTE_SESSION,
            "SetSelection",
            &(options,),
        )?;
        Ok(())
    }

    pub fn clipboard(&self) -> Result<String, Error> {
        let session = self.remote()?.session.to_string();
        let reply = self.call(
            REMOTE_DESKTOP,
            &session,
            REMOTE_SESSION,
            "SelectionRead",
            &(TEXT_UTF8,),
        )?;
        let fd: zbus::OwnedFd = reply.body().deserialize().map_err(bad_reply)?;
        let bytes = read_to_end(OwnedFd::from(fd), READY_TIMEOUT)?;
        String::from_utf8(bytes).map_err(|error| {
            tracing::info!(%error, "the clipboard holds no UTF-8 text");
            BAD_REPLY.into()
        })
    }

    pub fn start_watcher(&self) -> Result<Watcher, Error> {
        Watcher::start(&self.session_bus)
    }

    pub fn stop_service(&mut self, name: &str) -> Result<(), Error> {
        let reply = self.call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetConnectionUnixProcessID",
            &(name,),
        )?;
        let pid: u32 = reply.body().deserialize().map_err(bad_reply)?;
        let pid = i32::try_from(pid)
            .ok()
            .and_then(Pid::from_raw)
            .ok_or_else(|| {
                tracing::info!(pid, name, "the bus named no process for the service");
                BAD_REPLY
            })?;
        kill_process(pid, Signal::TERM).map_err(|error| {
            tracing::warn!(%error, name, "cannot stop the service");
            STOP_FAILED
        })?;
        self.wait_for(&format!("{name} to stop"), |session| {
            Ok((!session.has_owner(name)?).then_some(()))
        })
    }

    pub fn serve_systemd(&mut self) -> Result<(), Error> {
        let mut command = Command::new("python3");
        command.args([
            "-m",
            "dbusmock",
            "--session",
            SYSTEMD,
            SYSTEMD_PATH,
            SYSTEMD_MANAGER,
        ]);
        self.start_process("systemd", command)?;
        self.wait_for("the systemd mock", |session| {
            Ok(session.has_owner(SYSTEMD)?.then_some(()))
        })?;
        self.answer_units(true)
    }

    pub fn answer_units(&self, start: bool) -> Result<(), Error> {
        let code = if start { UNIT_STARTED } else { UNIT_REFUSED };
        self.call(
            SYSTEMD,
            SYSTEMD_PATH,
            MOCK,
            "AddMethod",
            &(SYSTEMD_MANAGER, START_UNIT, START_UNIT_ARGS, "o", code),
        )?;
        Ok(())
    }

    pub fn transient_units(&self) -> Result<Vec<TransientUnit>, Error> {
        let reply = self.call(
            SYSTEMD,
            SYSTEMD_PATH,
            MOCK,
            "GetMethodCalls",
            &(START_UNIT,),
        )?;
        let calls: Vec<(u64, Vec<zbus::OwnedVariant>)> =
            reply.body().deserialize().map_err(bad_reply)?;
        calls
            .iter()
            .map(|(_, args)| TransientUnit::read(args))
            .collect()
    }

    fn button(&self, code: u32, pressed: bool) -> Result<(), Error> {
        if let Some(kwin) = &self.kwin {
            return kwin.input.button(code, pressed);
        }
        if let Some(labwc) = &self.labwc {
            return labwc.button(code, pressed);
        }
        let code = i32::try_from(code).map_err(|_| {
            tracing::info!(code, "the button code does not fit the D-Bus call");
            BAD_REPLY
        })?;
        self.input("NotifyPointerButton", &(code, pressed))
    }

    fn input<B>(&self, method: &str, body: &B) -> Result<(), Error>
    where
        B: serde::Serialize + zbus::DynamicType,
    {
        let session = self.remote()?.session.to_string();
        self.call(REMOTE_DESKTOP, &session, REMOTE_SESSION, method, body)?;
        Ok(())
    }

    fn expect_gnome(&self, what: &str) -> Result<(), Error> {
        if self.desktop == Desktop::Gnome {
            return Ok(());
        }
        unsupported(what)
    }

    fn remote(&self) -> Result<&Remote, Error> {
        self.expect_gnome("a remote desktop session")?;
        self.remote.as_ref().ok_or(NOT_READY.into())
    }

    fn start_remote(&self) -> Result<Remote, Error> {
        let reply = self.call(
            REMOTE_DESKTOP,
            "/org/gnome/Mutter/RemoteDesktop",
            REMOTE_DESKTOP,
            "CreateSession",
            &(),
        )?;
        let session: zbus::OwnedObjectPath = reply.body().deserialize().map_err(bad_reply)?;
        let reply = self.call(
            REMOTE_DESKTOP,
            session.as_str(),
            "org.freedesktop.DBus.Properties",
            "Get",
            &(REMOTE_SESSION, "SessionId"),
        )?;
        let body = reply.body();
        let id = match body.deserialize::<zbus::Variant>().map_err(bad_reply)? {
            zbus::Variant::Str(id) => id.to_string(),
            other => {
                tracing::info!(%other, "the remote desktop session has no string id");
                return BAD_REPLY.into();
            }
        };
        let properties = HashMap::from([(
            "remote-desktop-session-id",
            zbus::Variant::from(id.as_str()),
        )]);
        let reply = self.call(
            SCREEN_CAST,
            "/org/gnome/Mutter/ScreenCast",
            SCREEN_CAST,
            "CreateSession",
            &(properties,),
        )?;
        let cast: zbus::OwnedObjectPath = reply.body().deserialize().map_err(bad_reply)?;
        let properties = HashMap::from([("cursor-mode", zbus::Variant::U32(0))]);
        let reply = self.call(
            SCREEN_CAST,
            cast.as_str(),
            CAST_SESSION,
            "RecordMonitor",
            &("", properties),
        )?;
        let stream: zbus::OwnedObjectPath = reply.body().deserialize().map_err(bad_reply)?;
        self.call(
            REMOTE_DESKTOP,
            session.as_str(),
            REMOTE_SESSION,
            "Start",
            &(),
        )?;
        let options: HashMap<&str, zbus::Variant> = HashMap::new();
        self.call(
            REMOTE_DESKTOP,
            session.as_str(),
            REMOTE_SESSION,
            "EnableClipboard",
            &(options,),
        )?;
        let bus = self.bus.clone().ok_or(NOT_READY)?;
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .interface(REMOTE_SESSION)
            .member("SelectionTransfer")
            .path(session.as_str())
            .build()
            .map_err(bus_failed)?;
        let transfers = zbus::block_on(zbus::MessageStream::for_match_rule(rule, &bus, None))
            .map_err(bus_failed)?;
        let offered = Arc::new(Mutex::new(String::new()));
        let serving = (session.clone(), offered.clone());
        thread::spawn(move || serve_clipboard(&bus, transfers, &serving.0, &serving.1));
        Ok(Remote {
            session,
            stream,
            offered,
        })
    }

    pub fn wait_for<T>(
        &mut self,
        what: &str,
        mut check: impl FnMut(&Session) -> Result<Option<T>, Error>,
    ) -> Result<T, Error> {
        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            self.check_alive()?;
            if let Some(value) = check(self)? {
                return Ok(value);
            }
            if Instant::now() > deadline {
                tracing::warn!(what, dir = %self.dir.display(), "timed out waiting");
                return NOT_READY.into();
            }
            thread::sleep(POLL);
        }
    }

    fn prepare(&self, apps: &[App], settings: &[Setting]) -> std::io::Result<()> {
        for sub in [
            "home",
            "config/glib-2.0/settings",
            "data/applications",
            "data/dbus-1/services",
            "cache",
            "state",
            "run",
            "log",
            "scripts",
        ] {
            fs::create_dir_all(self.dir.join(sub))?;
        }
        fs::set_permissions(self.dir.join("run"), Permissions::from_mode(0o700))?;
        fs::write(
            self.dir.join("config/glib-2.0/settings/keyfile"),
            keyfile(apps, settings),
        )?;
        if self.desktop == Desktop::Kwin {
            let config = self.dir.join("config");
            fs::create_dir_all(config.join("xdg-desktop-portal"))?;
            fs::write(
                config.join("xdg-desktop-portal/portals.conf"),
                kwin::PORTALS,
            )?;
            fs::write(config.join("kdeglobals"), kwin::SETTINGS)?;
            fs::write(config.join("kglobalshortcutsrc"), kwin::shortcuts(apps))?;
        }
        if self.desktop == Desktop::Labwc {
            let config = self.dir.join("config/labwc");
            fs::create_dir_all(&config)?;
            fs::write(config.join("rc.xml"), labwc::config(apps))?;
        }
        for app in apps {
            fs::write(
                self.dir
                    .join("data/applications")
                    .join(format!("{}.desktop", app.id)),
                desktop_entry(app).ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        format!("{} needs quoting in a desktop file", app.exec.display()),
                    )
                })?,
            )?;
        }
        let services = self.dir.join("data/dbus-1/services");
        for name in self.desktop.portal_services() {
            let file = format!("{name}.service");
            let installed = Path::new(SYSTEM_SERVICES).join(&file);
            if let Err(error) = fs::copy(&installed, services.join(&file)) {
                tracing::info!(%error, file = %installed.display(), "a portal service is missing, so the portals may not start");
            }
        }
        fs::write(
            self.dir.join("session.conf"),
            bus_config("session", &self.dir.join("session_bus"), Some(&services)),
        )?;
        fs::write(
            self.dir.join("system.conf"),
            bus_config("system", &self.dir.join("system_bus"), None),
        )?;
        Ok(())
    }

    fn launch(&mut self, options: SessionOptions) -> Result<(), Error> {
        self.session_bus = self.start_bus("session-bus", "session.conf")?;
        self.system_bus = self.start_bus("system-bus", "system.conf")?;
        if self.desktop == Desktop::Kwin {
            return self.launch_kwin(&options);
        }
        if self.desktop == Desktop::Labwc {
            return self.launch_labwc(&options);
        }
        self.start_logind()?;
        self.start_process("pipewire", Command::new("pipewire"))?;
        let socket = self.dir.join("run/pipewire-0");
        self.wait_for("PipeWire", |_| Ok(socket.exists().then_some(())))?;
        let mut wireplumber = Command::new("wireplumber");
        wireplumber.arg("--profile=policy");
        self.start_process("wireplumber", wireplumber)?;
        let mut shell = Command::new(GNOME_SHELL);
        shell.args([
            "--headless",
            "--force-animations",
            "--no-x11",
            "--unsafe-mode",
            "--mode=user",
            &format!("--wayland-display={WAYLAND_DISPLAY}"),
        ]);
        for _ in 0..options.monitors {
            shell.arg(format!(
                "--virtual-monitor={}x{}",
                options.width, options.height
            ));
        }
        self.start_process(GNOME_SHELL, shell)?;
        let address = self.session_bus.clone();
        let bus = connect(&address)?;
        self.bus = Some(bus);
        self.wait_for("GNOME Shell on the bus", |session| {
            session
                .has_owner("org.gnome.Shell")
                .map(|owned| owned.then_some(()))
        })?;
        self.wait_for("GNOME Shell to start", |session| {
            let bus = session.bus.as_ref().ok_or(NOT_READY)?;
            let started = zbus::block_on(bus.call_method(
                Some("org.gnome.Shell"),
                "/org/gnome/Shell",
                Some("org.gnome.Shell"),
                "Eval",
                &("Main.layoutManager._startingUp",),
            ))
            .ok()
            .and_then(|reply| reply.body().deserialize::<(bool, String)>().ok())
            .is_some_and(|reply| reply == (true, "false".to_owned()));
            Ok(started.then_some(()))
        })?;
        self.wait_for("the overview to hide", |session| {
            let visible: bool = session.eval("Main.overview.hide(); Main.overview.visible")?;
            Ok((!visible).then_some(()))
        })?;
        self.remote = Some(self.start_remote()?);
        self.press_key(KEY_LEFTSHIFT)?;
        let stream = self.remote()?.stream.to_string();
        self.input(
            "NotifyPointerMotionAbsolute",
            &(
                stream.as_str(),
                f64::from(options.width) / 2.0,
                f64::from(options.height) / 2.0,
            ),
        )?;
        self.wait_for("GNOME Shell to apply its struts", |session| {
            let applied: bool =
                session.eval("Main.layoutManager._updateRegionIdle === undefined")?;
            Ok(applied.then_some(()))
        })
    }

    fn launch_kwin(&mut self, options: &SessionOptions) -> Result<(), Error> {
        let mut command = Command::new(KWIN);
        command.args([
            "--virtual",
            "--no-lockscreen",
            &format!("--socket={WAYLAND_DISPLAY}"),
            &format!("--width={}", options.width),
            &format!("--height={}", options.height),
            &format!("--output-count={}", options.monitors),
        ]);
        self.start_process(KWIN, command)?;
        self.bus = Some(connect(&self.session_bus)?);
        let socket = self.wayland_socket();
        self.wait_for("KWin", |session| {
            Ok((socket.exists() && session.has_owner(kwin::NAME)?).then_some(()))
        })?;
        let bus = self.bus.as_ref().ok_or(NOT_READY)?;
        self.kwin = Some(Kwin::connect(bus, self.dir.join("scripts"))?);
        self.press_key(KEY_LEFTSHIFT)?;
        self.move_pointer(
            f64::from(options.width) / 2.0,
            f64::from(options.height) / 2.0,
        )
    }

    fn launch_labwc(&mut self, options: &SessionOptions) -> Result<(), Error> {
        let mut command = Command::new(LABWC);
        command.arg("-C").arg(self.dir.join("config/labwc"));
        let mut env = self.env();
        env.push(("WLR_HEADLESS_OUTPUTS", options.monitors.to_string().into()));
        let child = self.run(LABWC, command, env, false)?;
        self.processes.push((LABWC, child));
        self.bus = Some(connect(&self.session_bus)?);
        let socket = self.wayland_socket();
        let stream = self.wait_for("labwc", |_| Ok(UnixStream::connect(&socket).ok()))?;
        self.labwc = Some(Labwc::connect(stream, options.monitors)?);
        self.press_key(KEY_LEFTSHIFT)?;
        self.move_pointer(
            f64::from(options.width) / 2.0,
            f64::from(options.height) / 2.0,
        )
    }

    fn start_bus(&mut self, name: &'static str, config: &str) -> Result<String, Error> {
        let mut command = Command::new("dbus-daemon");
        command.args([
            "--nofork".into(),
            "--nopidfile".into(),
            "--print-address=1".into(),
            flag("--config-file=", &self.dir.join(config)),
        ]);
        let env = match self.desktop {
            Desktop::Gnome => self.env(),
            Desktop::Kwin | Desktop::Labwc => self.client_env(),
        };
        let mut child = self.run(name, command, env, true)?;
        let stdout = child.stdout.take();
        self.processes.push((name, child));
        let mut address = String::new();
        if let Some(stdout) = stdout {
            BufReader::new(stdout)
                .read_line(&mut address)
                .map_err(|error| {
                    tracing::warn!(%error, name, "cannot read the bus address");
                    NOT_READY
                })?;
        }
        let address = address.trim().to_owned();
        if address.is_empty() {
            self.check_alive()?;
            tracing::warn!(name, "the bus printed no address");
            return NOT_READY.into();
        }
        Ok(address)
    }

    fn start_logind(&mut self) -> Result<(), Error> {
        let mut command = Command::new("python3");
        command.args(["-m", "dbusmock", "--system", "--template", "logind"]);
        self.start_process("logind", command)?;
        let system = connect(&self.system_bus)?;
        self.wait_for("the logind mock", |_| {
            has_owner(&system, "org.freedesktop.login1").map(|owned| owned.then_some(()))
        })?;
        let uid = getuid().as_raw();
        call(
            &system,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.DBus.Mock",
            "AddSession",
            &(SESSION_ID, "seat0", uid, "rappel", true),
        )?;
        call(
            &system,
            "org.freedesktop.login1",
            "/org/freedesktop/login1",
            "org.freedesktop.DBus.Mock",
            "AddMethod",
            &(
                "org.freedesktop.login1.Manager",
                "GetUser",
                "u",
                "o",
                "ret = dbus.ObjectPath('/org/freedesktop/login1/user/%u' % args[0])",
            ),
        )?;
        Ok(())
    }

    fn start_process(&mut self, name: &'static str, command: Command) -> Result<(), Error> {
        let child = self.run(name, command, self.env(), false)?;
        self.processes.push((name, child));
        Ok(())
    }

    fn run(
        &self,
        name: &str,
        mut command: Command,
        env: Vec<(&'static str, OsString)>,
        pipe: bool,
    ) -> Result<Child, Error> {
        let log = |error: std::io::Error| {
            tracing::warn!(%error, name, "cannot create the log file");
            DIR_FAILED
        };
        let stderr = File::create(self.dir.join("log").join(name)).map_err(log)?;
        let stdout = if pipe {
            Stdio::piped()
        } else {
            stderr.try_clone().map_err(log)?.into()
        };
        command
            .env_clear()
            .envs(env)
            .stdin(Stdio::null())
            .stdout(stdout)
            .stderr(stderr);
        command.spawn().map_err(|error| {
            tracing::warn!(%error, name, "cannot start a session process");
            SPAWN_FAILED.into()
        })
    }

    fn check_alive(&mut self) -> Result<(), Error> {
        for (name, child) in &mut self.processes {
            if let Ok(Some(status)) = child.try_wait() {
                tracing::warn!(name, %status, dir = %self.dir.display(), "a session process exited");
                return EXITED.into();
            }
        }
        Ok(())
    }

    fn has_owner(&self, name: &str) -> Result<bool, Error> {
        let bus = self.bus.as_ref().ok_or(NOT_READY)?;
        has_owner(bus, name)
    }

    pub(crate) fn call<B>(
        &self,
        destination: &str,
        path: &str,
        interface: &str,
        method: &str,
        body: &B,
    ) -> Result<zbus::Message, Error>
    where
        B: serde::Serialize + zbus::DynamicType,
    {
        let bus = self.bus.as_ref().ok_or(NOT_READY)?;
        call(bus, destination, path, interface, method, body)
    }

    fn env(&self) -> Vec<(&'static str, OsString)> {
        let dir = |sub: &str| self.dir.join(sub).into_os_string();
        let mut data_dirs = dir("data");
        data_dirs.push(":/usr/local/share:/usr/share");
        let mut env = vec![
            (
                "PATH",
                std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into()),
            ),
            ("LANG", "C.UTF-8".into()),
            ("HOME", dir("home")),
            ("XDG_CONFIG_HOME", dir("config")),
            ("XDG_DATA_HOME", dir("data")),
            ("XDG_CACHE_HOME", dir("cache")),
            ("XDG_STATE_HOME", dir("state")),
            ("XDG_RUNTIME_DIR", dir("run")),
            ("XDG_DATA_DIRS", data_dirs),
            ("XDG_SESSION_TYPE", "wayland".into()),
            ("XDG_SESSION_ID", SESSION_ID.into()),
            ("XDG_CURRENT_DESKTOP", self.desktop.name().into()),
            ("GSETTINGS_BACKEND", "keyfile".into()),
            ("NO_AT_BRIDGE", "1".into()),
            ("GTK_A11Y", "none".into()),
            ("DBUS_SESSION_BUS_ADDRESS", self.session_bus.clone().into()),
            ("DBUS_SYSTEM_BUS_ADDRESS", self.system_bus.clone().into()),
        ];
        if self.desktop == Desktop::Kwin {
            env.extend(kwin::ENV.map(|name| (name, "1".into())));
        }
        if self.desktop == Desktop::Labwc {
            env.extend(labwc::ENV.map(|(name, value)| (name, value.into())));
        }
        env
    }

    fn client_env(&self) -> Vec<(&'static str, OsString)> {
        let mut env = self.env();
        env.push(("WAYLAND_DISPLAY", self.desktop.display().into()));
        env
    }

    fn stop(&mut self) {
        self.bus = None;
        self.kwin = None;
        self.labwc = None;
        for (_, child) in self.processes.iter().rev() {
            let _ = kill_process(Pid::from_child(child), Signal::TERM);
        }
        let strays = self.strays();
        for &pid in &strays {
            let _ = kill_process(pid, Signal::TERM);
        }
        let deadline = Instant::now() + STOP_TIMEOUT;
        while Instant::now() < deadline {
            let running = self
                .processes
                .iter_mut()
                .any(|(_, child)| matches!(child.try_wait(), Ok(None)));
            if !running && self.strays().is_empty() {
                break;
            }
            thread::sleep(POLL);
        }
        for pid in self.strays() {
            let _ = kill_process(pid, Signal::KILL);
        }
        for (_, child) in &mut self.processes {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn strays(&self) -> Vec<Pid> {
        let mut marker = OsString::from("XDG_RUNTIME_DIR=");
        marker.push(self.dir.join("run"));
        let marker = marker.into_encoded_bytes();
        let Ok(entries) = fs::read_dir("/proc") else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let pid = Pid::from_raw(entry.file_name().to_str()?.parse().ok()?)?;
                let environ = fs::read(entry.path().join("environ")).ok()?;
                let ours = environ.split(|&byte| byte == 0).any(|var| var == marker);
                let child = self
                    .processes
                    .iter()
                    .any(|(_, child)| Pid::from_child(child) == pid);
                (ours && !child).then_some(pid)
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransientUnit {
    pub name: String,
    pub mode: String,
    pub description: Option<String>,
    pub pids: Vec<u32>,
    pub slice: Option<String>,
}

impl TransientUnit {
    fn read(args: &[zbus::OwnedVariant]) -> Result<TransientUnit, Error> {
        let bad = |what: &str| -> Error {
            tracing::info!(what, "a call of StartTransientUnit cannot be read");
            BAD_REPLY.into()
        };
        let [name, mode, properties, ..] = args else {
            return Err(bad("the arguments"));
        };
        let text = |value: &zbus::Variant<'_>| String::try_from(innermost(value)).ok();
        let mut unit = TransientUnit {
            name: text(name).ok_or_else(|| bad("the name"))?,
            mode: text(mode).ok_or_else(|| bad("the mode"))?,
            ..TransientUnit::default()
        };
        let zbus::Variant::Array(properties) = innermost(properties) else {
            return Err(bad("the properties"));
        };
        for property in properties.iter() {
            let zbus::Variant::Structure(property) = property else {
                return Err(bad("a property"));
            };
            let [key, value] = property.fields() else {
                return Err(bad("a property"));
            };
            let value = innermost(value);
            match text(key).as_deref() {
                Some("Description") => unit.description = text(value),
                Some("Slice") => unit.slice = text(value),
                Some("PIDs") => {
                    let zbus::Variant::Array(pids) = value else {
                        return Err(bad("the PIDs"));
                    };
                    unit.pids = pids
                        .iter()
                        .map(|pid| u32::try_from(innermost(pid)).map_err(|_| bad("a PID")))
                        .collect::<Result<_, _>>()?;
                }
                _ => {}
            }
        }
        Ok(unit)
    }
}

fn innermost<'a, 'b>(mut value: &'a zbus::Variant<'b>) -> &'a zbus::Variant<'b> {
    while let zbus::Variant::Variant(inner) = value {
        value = inner;
    }
    value
}

pub struct Recording {
    recorder: Recorder,
    bus: zbus::Connection,
    cast: Option<zbus::OwnedObjectPath>,
}

impl Recording {
    pub fn wait_for(&self, what: &str, mut check: impl FnMut(&Frame) -> bool) -> Result<(), Error> {
        if self.recorder.wait(READY_TIMEOUT, |frames| {
            frames.last().is_some_and(&mut check)
        }) {
            return Ok(());
        }
        tracing::warn!(what, "timed out waiting in the recording");
        NOT_READY.into()
    }

    pub fn stop(mut self) -> Result<Vec<Frame>, Error> {
        let frames = self.recorder.stop();
        self.end();
        frames
    }

    fn end(&mut self) {
        if let Some(cast) = self.cast.take() {
            stop_cast(&self.bus, &cast);
        }
    }
}

impl Drop for Recording {
    fn drop(&mut self) {
        let _ = self.recorder.stop();
        self.end();
    }
}

pub struct Client {
    child: Child,
}

impl Client {
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    pub fn has_exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    pub fn exit_status(&mut self) -> Option<ExitStatus> {
        self.child.try_wait().ok().flatten()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop();
        if self.keep || thread::panicking() {
            eprintln!(
                "rappel-harness: the session is kept in {}",
                self.dir.display()
            );
        } else {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }
}

fn make_dir() -> std::io::Result<PathBuf> {
    loop {
        let dir = std::env::temp_dir().join(format!(
            "rappel-harness-{}-{}",
            std::process::id(),
            SESSIONS.fetch_add(1, Ordering::Relaxed)
        ));
        match DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
}

pub(crate) fn connect(address: &str) -> Result<zbus::Connection, Error> {
    zbus::block_on(async {
        zbus::connection::Builder::address(address)
            .method_timeout(READY_TIMEOUT)
            .build()
            .await
    })
    .map_err(|error| {
        tracing::warn!(%error, address, "cannot connect to the bus");
        BUS_FAILED.into()
    })
}

fn has_owner(bus: &zbus::Connection, name: &str) -> Result<bool, Error> {
    let reply = call(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        &(name,),
    )?;
    reply.body().deserialize().map_err(bad_reply)
}

fn create_cast(bus: &zbus::Connection) -> Result<zbus::OwnedObjectPath, Error> {
    let reply = call(
        bus,
        SCREEN_CAST,
        "/org/gnome/Mutter/ScreenCast",
        SCREEN_CAST,
        "CreateSession",
        &(HashMap::<&str, zbus::Variant>::new(),),
    )?;
    reply.body().deserialize().map_err(bad_reply)
}

fn stop_cast(bus: &zbus::Connection, cast: &zbus::OwnedObjectPath) {
    let _ = call(bus, SCREEN_CAST, cast.as_str(), CAST_SESSION, "Stop", &());
}

fn start_cast(bus: &zbus::Connection, cast: &zbus::OwnedObjectPath) -> Result<u32, Error> {
    let properties = HashMap::from([("cursor-mode", zbus::Variant::U32(0))]);
    let reply = call(
        bus,
        SCREEN_CAST,
        cast.as_str(),
        CAST_SESSION,
        "RecordMonitor",
        &("", properties),
    )?;
    let stream: zbus::OwnedObjectPath = reply.body().deserialize().map_err(bad_reply)?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(SCREEN_CAST)
        .path(stream.as_str())
        .interface("org.gnome.Mutter.ScreenCast.Stream")
        .member("PipeWireStreamAdded")
        .build()
        .map_err(bus_failed)?;
    let mut signals =
        zbus::block_on(zbus::MessageStream::for_match_rule(rule, bus, None)).map_err(bus_failed)?;
    call(bus, SCREEN_CAST, cast.as_str(), CAST_SESSION, "Start", &())?;
    let signal = block_on_timeout(
        poll_fn(|cx| {
            zbus::export::futures_core::Stream::poll_next(std::pin::Pin::new(&mut signals), cx)
        }),
        READY_TIMEOUT,
    );
    let Some(Some(Ok(signal))) = signal else {
        tracing::warn!("the screen cast stream did not start");
        return NOT_READY.into();
    };
    signal.body().deserialize().map_err(bad_reply)
}

pub(crate) fn call<B>(
    bus: &zbus::Connection,
    destination: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> Result<zbus::Message, Error>
where
    B: serde::Serialize + zbus::DynamicType,
{
    zbus::block_on(bus.call_method(Some(destination), path, Some(interface), method, body)).map_err(
        |error| {
            tracing::info!(%error, destination, method, "a D-Bus call failed");
            BUS_FAILED.into()
        },
    )
}

fn serve_clipboard(
    bus: &zbus::Connection,
    mut transfers: zbus::MessageStream,
    session: &zbus::OwnedObjectPath,
    offered: &Mutex<String>,
) {
    let path = session.as_str();
    zbus::block_on(async {
        while let Some(Ok(message)) = poll_fn(|cx| Pin::new(&mut transfers).poll_next(cx)).await {
            let Ok((_, serial)) = message.body().deserialize::<(String, u32)>() else {
                continue;
            };
            let text = offered
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let reply = bus
                .call_method(
                    Some(REMOTE_DESKTOP),
                    path,
                    Some(REMOTE_SESSION),
                    "SelectionWrite",
                    &(serial,),
                )
                .await;
            let written = match reply {
                Ok(reply) => reply.body().deserialize::<zbus::OwnedFd>().is_ok_and(|fd| {
                    File::from(OwnedFd::from(fd))
                        .write_all(text.as_bytes())
                        .is_ok()
                }),
                Err(error) => {
                    tracing::info!(%error, "the clipboard cannot be written");
                    false
                }
            };
            let _ = bus
                .call_method(
                    Some(REMOTE_DESKTOP),
                    path,
                    Some(REMOTE_SESSION),
                    "SelectionWriteDone",
                    &(serial, written),
                )
                .await;
        }
    });
}

pub(crate) fn read_to_end(fd: OwnedFd, timeout: Duration) -> Result<Vec<u8>, Error> {
    let failed = |error: std::io::Error| {
        tracing::info!(%error, "a pipe of the desktop cannot be read");
        BAD_REPLY
    };
    let flags = rustix::fs::fcntl_getfl(&fd).map_err(|e| failed(e.into()))?;
    rustix::fs::fcntl_setfl(&fd, flags | rustix::fs::OFlags::NONBLOCK)
        .map_err(|e| failed(e.into()))?;
    let mut file = File::from(fd);
    let mut bytes = Vec::new();
    let deadline = Instant::now() + timeout;
    loop {
        match file.read_to_end(&mut bytes) {
            Ok(_) => break,
            Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(POLL);
            }
            Err(error) => return Err(failed(error).into()),
        }
    }
    Ok(bytes)
}

pub(crate) fn bus_failed(error: zbus::Error) -> Error {
    tracing::info!(%error, "a D-Bus call failed");
    BUS_FAILED.into()
}

pub(crate) fn block_on_timeout<F: Future>(future: F, timeout: Duration) -> Option<F::Output> {
    let fired = Arc::new(AtomicBool::new(false));
    let (done, wait) = mpsc::channel::<()>();
    let mut wait = Some(wait);
    let mut future = pin!(future);
    let output = zbus::block_on(poll_fn(|cx| {
        if let Poll::Ready(output) = future.as_mut().poll(cx) {
            return Poll::Ready(Some(output));
        }
        if fired.load(Ordering::Acquire) {
            return Poll::Ready(None);
        }
        if let Some(wait) = wait.take() {
            let fired = fired.clone();
            let waker = cx.waker().clone();
            thread::spawn(move || {
                if wait.recv_timeout(timeout) == Err(RecvTimeoutError::Timeout) {
                    fired.store(true, Ordering::Release);
                    waker.wake();
                }
            });
        }
        Poll::Pending
    }));
    drop(done);
    output
}

pub(crate) fn bad_reply(error: zbus::Error) -> Error {
    tracing::info!(%error, "a D-Bus reply cannot be read");
    BAD_REPLY.into()
}

fn flag(name: &str, path: &Path) -> OsString {
    let mut flag = OsString::from(name);
    flag.push(path);
    flag
}

fn keyfile(apps: &[App], settings: &[Setting]) -> String {
    let mut text = KEYFILE.to_owned();
    let granted: Vec<&App> = apps
        .iter()
        .filter(|app| !app.shortcuts.is_empty())
        .collect();
    if !granted.is_empty() {
        let ids: Vec<String> = granted.iter().map(|app| format!("'{}'", app.id)).collect();
        text.push_str(&format!(
            "\n[org/gnome/settings-daemon/global-shortcuts]\napplications=[{}]\n",
            ids.join(", ")
        ));
    }
    for app in granted {
        let shortcuts: Vec<String> = app
            .shortcuts
            .iter()
            .map(|(id, trigger)| {
                format!("('{id}', {{'shortcuts': <['{trigger}']>, 'description': <'{id}'>}})")
            })
            .collect();
        text.push_str(&format!(
            "\n[org/gnome/settings-daemon/global-shortcuts/{}]\nshortcuts=[{}]\n",
            app.id,
            shortcuts.join(", ")
        ));
    }
    let mut paths: Vec<&str> = Vec::new();
    for setting in settings {
        if !paths.contains(&setting.path.as_str()) {
            paths.push(&setting.path);
        }
    }
    for path in paths {
        text.push_str(&format!("\n[{path}]\n"));
        for setting in settings.iter().filter(|setting| setting.path == path) {
            text.push_str(&format!("{}={}\n", setting.key, setting.value));
        }
    }
    text
}

fn desktop_entry(app: &App) -> Option<String> {
    let exec = app.exec.to_str().filter(|path| {
        path.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._+-".contains(&b))
    })?;
    Some(format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={exec}\n",
        app.id
    ))
}

fn bus_config(kind: &str, socket: &Path, services: Option<&Path>) -> String {
    let services = services
        .map(|dir| format!("  <servicedir>{}</servicedir>\n", dir.display()))
        .unwrap_or_default();
    format!(
        r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>{kind}</type>
  <listen>unix:path={socket}</listen>
  <auth>EXTERNAL</auth>
{services}  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#,
        socket = socket.display(),
    )
}

fn unsupported<T>(what: &str) -> Result<T, Error> {
    tracing::info!(
        what,
        "the harness does not offer this on the desktop of the session"
    );
    UNSUPPORTED.into()
}

fn quote(text: &str, schema: &str, key: &str) -> Result<String, Error> {
    serde_json::to_string(text).map_err(|error| {
        tracing::info!(%error, schema, key, "cannot quote a setting");
        BAD_REPLY.into()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the GSettings keyfile of a session.
    // Simulates a session without apps, and one with an app whose shortcut
    // GNOME already approved, so that no dialog asks for it.
    #[test]
    fn grants_the_shortcuts_of_apps() {
        // Without apps the keyfile holds the harness's own settings only.
        assert_eq!(keyfile(&[], &[]), KEYFILE);
        // An app with a shortcut is listed, and its shortcut is stored at
        // the app's path, in GNOME's accelerator format.
        let app = App {
            id: "io.rbk.rappel".to_owned(),
            exec: PathBuf::from("/bin/rappel"),
            shortcuts: vec![("toggle".to_owned(), "F12".to_owned())],
        };
        let text = keyfile(std::slice::from_ref(&app), &[]);
        assert!(text.starts_with(KEYFILE));
        assert!(text.contains(
            "[org/gnome/settings-daemon/global-shortcuts]\napplications=['io.rbk.rappel']\n"
        ));
        assert!(text.contains(
            "[org/gnome/settings-daemon/global-shortcuts/io.rbk.rappel]\n\
             shortcuts=[('toggle', {'shortcuts': <['F12']>, 'description': <'toggle'>})]\n"
        ));
        // The app's desktop file runs the given program.
        assert_eq!(
            desktop_entry(&app).unwrap(),
            "[Desktop Entry]\nType=Application\nName=io.rbk.rappel\nExec=/bin/rappel\n"
        );
        // A program whose path would need quoting there is refused.
        let spaced = App {
            exec: PathBuf::from("/my work/rappel"),
            ..app
        };
        assert!(desktop_entry(&spaced).is_none());
    }

    // Exercises the settings that a session gives its clients.
    // Simulates two keys of one client and a key of another, given out of
    // the order of their paths.
    #[test]
    fn writes_the_settings_of_clients_by_path() {
        let setting = |path: &str, key: &str, value: &str| Setting {
            path: path.to_owned(),
            key: key.to_owned(),
            value: value.to_owned(),
        };
        let settings = [
            setting("org/gnome/Ptyxis", "default-columns", "142"),
            setting("org/foot", "size", "1"),
            setting("org/gnome/Ptyxis", "default-rows", "18"),
        ];
        // Each path gets one group after the harness's own settings, with
        // its keys in the order given.
        assert_eq!(
            keyfile(&[], &settings),
            format!(
                "{KEYFILE}\n[org/gnome/Ptyxis]\ndefault-columns=142\ndefault-rows=18\n\
                 \n[org/foot]\nsize=1\n"
            )
        );
    }
}
