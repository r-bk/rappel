use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder},
    io::{self, ErrorKind},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

use clap_complete::Shell;
use rustix::process::{Uid, geteuid};

use crate::{
    args::{self, DesktopName},
    budgie::{self, Added},
    busy::SHELLS,
    claude,
    errors::CommandError,
    version::VERSION,
};

const DESKTOP: &str = include_str!("../data/io.rbk.rappel.desktop");
const SERVICE: &str = include_str!("../data/dbus-1/io.rbk.rappel.service");
const UNIT: &str = include_str!("../data/systemd/app-io.rbk.rappel.service");
const AUTOSTART: &str = include_str!("../data/autostart/io.rbk.rappel-budgie.desktop");
const APP_ICON: &str = include_str!("../data/icons/io.rbk.rappel.svg");
const SYMBOLIC_ICON: &str = include_str!("../data/icons/io.rbk.rappel-symbolic.svg");
pub const UNIT_NAME: &str = "app-io.rbk.rappel.service";
const ICON_THEME: &str = "icons/hicolor";
const SERVICES: &str = "dbus-1/services";
const DOC_DIR: &str = "doc/rappel";
const DOCS: [&str; 4] = [
    "LICENSE-MIT",
    "LICENSE-APACHE",
    "THIRD_PARTY_NOTICES.md",
    "THIRD_PARTY_LICENSES.md",
];
const LAUNCHERS: [&str; 5] = ["cargo", "rustup", "xtask", "sh", "dash"];
const PART: &str = ".install";
const CONFIG_MODE: u32 = 0o700;
const GNOME: Desktop = Desktop {
    session: "GNOME",
    title: "GNOME Shell",
    program: "gnome-shell",
    prefix: "GNOME Shell ",
    min: "50",
};
const PLASMA: Desktop = Desktop {
    session: "KDE",
    title: "KDE Plasma",
    program: "kwin_wayland",
    prefix: "kwin ",
    min: "6.6",
};
const BUDGIE: Desktop = Desktop {
    session: "Budgie",
    title: "Budgie",
    program: "budgie-desktop",
    prefix: "budgie-desktop ",
    min: "10.10",
};
const X11: &str = "x11";
const WAYLAND: &str = "wayland";

#[derive(Debug, PartialEq)]
struct Desktop {
    session: &'static str,
    title: &'static str,
    program: &'static str,
    prefix: &'static str,
    min: &'static str,
}

struct File {
    dest: PathBuf,
    text: &'static str,
    exec: Option<&'static str>,
}

#[derive(Debug, PartialEq)]
struct Places {
    data: PathBuf,
    config: PathBuf,
    bin: PathBuf,
    bash: PathBuf,
}

#[derive(Debug, Default, PartialEq)]
struct Found {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Survey {
    pub desktops: Vec<String>,
    pub missing: Vec<String>,
}

#[derive(Debug, Default, PartialEq)]
struct System {
    desktop: Option<OsString>,
    session: Option<OsString>,
    display: Option<OsString>,
    compositor: bool,
    wayland: bool,
    fonts: bool,
    gpu: bool,
}

pub fn install(
    allow_downgrade: bool,
    unattended: bool,
    desktop: Option<DesktopName>,
) -> Result<(), CommandError<'static>> {
    user(geteuid())?;
    let system = System::read();
    let supported = match supported(&system, desktop.map(Desktop::named), Desktop::read) {
        Ok(supported) => supported,
        Err(missing) => {
            return CommandError::Unsupported {
                missing: missing.join(", "),
            }
            .into();
        }
    };
    if let Some(error) = lacking(&system) {
        return error.into();
    }
    let outside = outside(&system);
    if !unattended && !outside.is_empty() {
        return CommandError::InstallOutside {
            found: outside.join(", "),
        }
        .into();
    }
    let [desktop] = supported[..] else {
        return CommandError::InstallAmbiguous {
            found: titles(&supported),
        }
        .into();
    };
    let places = Places::from_env()?;
    let own = env::current_exe().map_err(|error| CommandError::InstallUnplaced { error })?;
    let binary = places.binary();
    if !allow_downgrade && !same_file(&own, &binary) {
        let installed = installed_version(&binary).filter(|installed| newer(installed, VERSION));
        if let Some(installed) = installed {
            return CommandError::InstallNewer {
                installed,
                own: VERSION,
            }
            .into();
        }
    }
    let shell = completion_shell(command_shell(
        Path::new("/proc"),
        std::os::unix::process::parent_id(),
        env::var_os("SHELL"),
    ));
    let new_bin = !places.bin.is_dir();
    let services = places.data.join(SERVICES);
    let new_services = !services.is_dir();
    let budgie = *desktop == BUDGIE;
    systemctl(&["daemon-reload"])?;
    write(&places, &own, shell, budgie, |path| {
        let _ = crate::print(&format!("installed {}\n", path.display()));
    })?;
    if let Some(dir) = rappel_config::path().as_deref().and_then(Path::parent) {
        match make_config_dir(dir) {
            Ok(true) => {
                let _ = crate::print(&format!("created {}\n", dir.display()));
            }
            Ok(false) => {}
            Err(error) => eprintln!(
                "rappel: cannot create {} for config.kdl: {error}",
                dir.display()
            ),
        }
    }
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", UNIT_NAME])?;
    if systemctl(&["is-active", "--quiet", UNIT_NAME]).is_ok() {
        eprintln!(
            "rappel: the rappel that runs keeps its old binary until `rappel restart`, or \
             `systemctl --user restart {UNIT_NAME}` for one older than that command"
        );
    } else if let Err(error) = systemctl(&["start", UNIT_NAME]) {
        eprintln!(
            "rappel: {error}; the next graphical login starts the unit again, and \
             `systemctl --user status {UNIT_NAME}` says why it failed"
        );
    }
    if new_services {
        eprintln!(
            "rappel: {} is new, and a session bus that does not watch it starts rappel \
             only after the next login",
            services.display()
        );
    }
    if budgie {
        add_shortcut(&binary);
    }
    if let Some(note) = path_note(&places.bin, &binary, env::var_os("PATH"), new_bin) {
        eprintln!("rappel: {note}");
    }
    Ok(())
}

pub fn survey() -> Survey {
    let system = System {
        desktop: env::var_os("XDG_CURRENT_DESKTOP"),
        session: env::var_os("XDG_SESSION_TYPE"),
        ..System::default()
    };
    let found: Vec<(&Desktop, String)> = [&GNOME, &PLASMA, &BUDGIE]
        .into_iter()
        .filter_map(|desktop| Some((desktop, desktop.read()?)))
        .collect();
    let read = |wanted: &Desktop| {
        let (_, output) = found.iter().find(|(desktop, _)| *desktop == wanted)?;
        Some(output.clone())
    };
    Survey {
        desktops: found
            .iter()
            .filter_map(|(desktop, output)| desktop.line(output).map(str::to_owned))
            .collect(),
        missing: supported(&system, None, read).err().unwrap_or_default(),
    }
}

fn add_shortcut(binary: &Path) {
    let binary = binary.display();
    let why = match budgie::add_shortcut(budgie::gsettings, &binary.to_string()) {
        Ok(Added::New) => {
            let _ = crate::print("added F12 to the shortcuts of Budgie, to show and hide rappel\n");
            return;
        }
        Ok(Added::Kept) => return,
        Ok(Added::Taken) => "F12 has another use in Budgie".to_owned(),
        Err(cause) => format!("cannot add F12 to the shortcuts of Budgie: {cause}"),
    };
    eprintln!(
        "rappel: {why}; add a custom shortcut that runs `{binary} toggle` in the keyboard \
         settings of Budgie"
    );
}

fn path_note(bin: &Path, binary: &Path, path: Option<OsString>, new: bool) -> Option<String> {
    if path.is_some_and(|path| env::split_paths(&path).any(|dir| dir == bin)) {
        return None;
    }
    let (bin, binary) = (bin.display(), binary.display());
    Some(match new {
        true => format!(
            "{bin} is new and not in PATH, so run rappel as `{binary}` for now; a new login \
             adds it where ~/.profile adds the directory once it exists, as on Ubuntu, and \
             elsewhere add it to PATH in the startup file of your shell"
        ),
        false => format!(
            "{bin} is not in PATH, so run rappel as `{binary}`, or add {bin} to PATH in the \
             startup file of your shell"
        ),
    })
}

pub fn uninstall(purge: bool, dry_run: bool) -> Result<(), CommandError<'static>> {
    let places = Places::from_env()?;
    let purged = if purge { purged() } else { Vec::new() };
    let found = places.found();
    let enabled = places.unit().is_file();
    let shortcut = budgie::has_shortcut(budgie::gsettings);
    if dry_run {
        let purged = purged.iter().flat_map(Found::paths);
        return preview(enabled, shortcut, found.paths().chain(purged));
    }
    if enabled {
        systemctl(&["disable", UNIT_NAME])?;
    }
    if shortcut {
        match budgie::remove_shortcut(budgie::gsettings) {
            Ok(()) => {
                let _ = crate::print("removed the shortcut of rappel from Budgie\n");
            }
            Err(cause) => eprintln!(
                "rappel: cannot remove the shortcut of rappel from Budgie: {cause}; remove it \
                 in the keyboard settings of Budgie"
            ),
        }
    }
    if let Err(error) = claude::settings::uninstall() {
        keeps_claude_settings(&error);
    }
    let named = |path: &Path| {
        let _ = crate::print(&format!("removed {}\n", path.display()));
    };
    remove(&places, found, named)?;
    let mut result = Ok(());
    for found in purged {
        if let Err(error) = found.remove(named)
            && let Err(earlier) = std::mem::replace(&mut result, Err(error))
        {
            eprintln!("rappel: {earlier}");
        }
    }
    systemctl(&["daemon-reload"])?;
    let saves = if purge {
        ", and may save its tabs again"
    } else {
        ""
    };
    eprintln!(
        "rappel: a rappel that runs keeps running until it quits or \
         `systemctl --user stop {UNIT_NAME}`{saves}"
    );
    result
}

fn purged() -> Vec<Found> {
    let config = rappel_config::path();
    let state = rappel_store::path();
    let shared =
        config.as_deref().and_then(Path::parent) == state.as_deref().and_then(Path::parent);
    let mut config: Vec<PathBuf> = config.into_iter().collect();
    let mut state: Vec<PathBuf> = state
        .iter()
        .flat_map(|file| rappel_store::files(file))
        .collect();
    if shared {
        config.append(&mut state);
    }
    [config, state].map(|files| Found::owned(&files)).into()
}

fn preview<'a>(
    enabled: bool,
    shortcut: bool,
    paths: impl Iterator<Item = &'a PathBuf>,
) -> Result<(), CommandError<'static>> {
    let mut steps = Vec::new();
    if enabled {
        steps.push(format!("disable {UNIT_NAME}"));
    }
    if shortcut {
        steps.push("remove the shortcut of rappel from Budgie".to_owned());
    }
    match claude::settings::found() {
        Ok(found) => {
            steps.extend(found.settings.map(|path| {
                format!(
                    "remove the hooks and the status line of rappel from {}",
                    path.display()
                )
            }));
            steps.extend(found.store.map(|path| format!("remove {}", path.display())));
        }
        Err(error) => keeps_claude_settings(&error),
    }
    steps.extend(paths.map(|path| format!("remove {}", path.display())));
    let text: String = steps.iter().map(|step| format!("would {step}\n")).collect();
    crate::print(&text)
}

fn keeps_claude_settings(error: &CommandError<'static>) {
    eprintln!("rappel: {error}, so the settings of Claude Code may still name rappel");
}

impl Places {
    fn from_env() -> Result<Places, CommandError<'static>> {
        Places::new(
            env::var_os("XDG_DATA_HOME"),
            env::var_os("XDG_CONFIG_HOME"),
            env::var_os("HOME"),
            env::var_os("BASH_COMPLETION_USER_DIR"),
        )
    }

    fn new(
        xdg_data_home: Option<OsString>,
        xdg_config_home: Option<OsString>,
        home: Option<OsString>,
        bash_dirs: Option<OsString>,
    ) -> Result<Places, CommandError<'static>> {
        let Some(home) = home.map(PathBuf::from).filter(|home| home.is_absolute()) else {
            return CommandError::NoHome.into();
        };
        let base = |dir: Option<OsString>, default| {
            dir.map(PathBuf::from)
                .filter(|dir| dir.is_absolute())
                .unwrap_or_else(|| home.join(default))
        };
        let data = base(xdg_data_home, ".local/share");
        let bash = bash_dirs
            .and_then(|dirs| env::split_paths(&dirs).next())
            .filter(|dir| dir.is_absolute())
            .unwrap_or_else(|| data.join("bash-completion"));
        Ok(Places {
            config: base(xdg_config_home, ".config"),
            bin: home.join(".local/bin"),
            data,
            bash,
        })
    }

    fn binary(&self) -> PathBuf {
        self.bin.join("rappel")
    }

    fn unit(&self) -> PathBuf {
        self.data.join("systemd/user").join(UNIT_NAME)
    }

    fn autostart(&self) -> PathBuf {
        self.config.join("autostart/io.rbk.rappel-budgie.desktop")
    }

    fn icons(&self) -> PathBuf {
        self.data.join(ICON_THEME)
    }

    fn docs(&self) -> PathBuf {
        self.data.join(DOC_DIR)
    }

    fn files(&self) -> [File; 5] {
        [
            File {
                dest: self.data.join("applications/io.rbk.rappel.desktop"),
                text: DESKTOP,
                exec: Some("Exec"),
            },
            File {
                dest: self.data.join(SERVICES).join("io.rbk.rappel.service"),
                text: SERVICE,
                exec: Some("Exec"),
            },
            File {
                dest: self.unit(),
                text: UNIT,
                exec: Some("ExecStart"),
            },
            File {
                dest: self.icons().join("scalable/apps/io.rbk.rappel.svg"),
                text: APP_ICON,
                exec: None,
            },
            File {
                dest: self
                    .icons()
                    .join("symbolic/apps/io.rbk.rappel-symbolic.svg"),
                text: SYMBOLIC_ICON,
                exec: None,
            },
        ]
    }

    fn scripts(&self) -> [(Shell, PathBuf); 2] {
        [
            (Shell::Bash, self.bash.join("completions/rappel.bash")),
            (
                Shell::Fish,
                self.data.join("fish/vendor_completions.d/rappel.fish"),
            ),
        ]
    }

    fn installed(&self) -> Vec<PathBuf> {
        let mut paths = vec![self.binary()];
        paths.extend(self.files().into_iter().map(|file| file.dest));
        paths.push(self.autostart());
        paths.extend(self.scripts().into_iter().map(|(_, dest)| dest));
        paths.extend(DOCS.iter().map(|name| self.docs().join(name)));
        paths
    }

    fn found(&self) -> Found {
        let installed = self.installed();
        let docs = self.docs();
        let emptied = holds_only(&docs, |path| {
            installed
                .iter()
                .any(|file| path == file || path == part(file))
        });
        Found {
            files: installed.into_iter().filter(|path| exists(path)).collect(),
            dirs: emptied.then_some(docs).into_iter().collect(),
        }
    }
}

impl Found {
    fn owned(files: &[PathBuf]) -> Found {
        let mut found = Found::default();
        let Some(dir) = files.first().and_then(|file| file.parent()) else {
            return found;
        };
        if dir.is_symlink() {
            found.files.push(dir.to_path_buf());
        } else if dir.is_dir() {
            found
                .files
                .extend(files.iter().filter(|file| exists(file)).cloned());
            if holds_only(dir, |path| files.iter().any(|file| path == file)) {
                found.dirs.push(dir.to_path_buf());
            } else {
                eprintln!("rappel: {} holds other files, so it stays", dir.display());
            }
        }
        found
    }

    fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.files.iter().chain(&self.dirs)
    }

    fn remove(self, mut done: impl FnMut(&Path)) -> Result<Vec<PathBuf>, CommandError<'static>> {
        let mut removed = Vec::new();
        for path in self.files {
            match fs::remove_file(&path) {
                Ok(()) => {
                    done(&path);
                    removed.push(path);
                }
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return CommandError::UninstallUnremoved { path, error }.into(),
            }
        }
        for dir in self.dirs {
            if fs::remove_dir(&dir).is_ok() {
                done(&dir);
                removed.push(dir);
            }
        }
        Ok(removed)
    }
}

impl Desktop {
    fn named(name: DesktopName) -> &'static Desktop {
        match name {
            DesktopName::Gnome => &GNOME,
            DesktopName::Plasma => &PLASMA,
            DesktopName::Budgie => &BUDGIE,
        }
    }

    fn running(sessions: &OsStr) -> Option<&'static Desktop> {
        [&BUDGIE, &GNOME, &PLASMA]
            .into_iter()
            .find(|desktop| desktop.serves(sessions))
    }

    fn read(&self) -> Option<String> {
        Command::new(self.program)
            .arg("--version")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn serves(&self, sessions: &OsStr) -> bool {
        sessions
            .to_string_lossy()
            .split(':')
            .any(|session| session == self.session)
    }

    fn lacking(&self, output: Option<&str>) -> Option<String> {
        let found = match output.map(|output| self.version(output)) {
            Some(Some(version)) if release(version) >= release(self.min) => return None,
            Some(Some(version)) => version.to_owned(),
            Some(None) => format!("no version in {} --version", self.program),
            None => format!("no {}", self.program),
        };
        Some(format!(
            "{} {} or newer (found {found})",
            self.title, self.min
        ))
    }

    fn line<'a>(&self, output: &'a str) -> Option<&'a str> {
        let mut lines = output.lines().map(str::trim);
        let named = lines.clone().find(|line| line.starts_with(self.prefix));
        named.or_else(|| lines.next())
    }

    fn version<'a>(&self, output: &'a str) -> Option<&'a str> {
        output
            .lines()
            .find_map(|line| line.trim().strip_prefix(self.prefix))
            .filter(|version| release(version).is_some())
    }
}

impl System {
    fn read() -> System {
        let display = env::var_os("WAYLAND_DISPLAY").filter(|display| !display.is_empty());
        let runtime = env::var_os("XDG_RUNTIME_DIR");
        let compositor = display.as_deref().is_some_and(|display| {
            rappel_linux::has_wayland_compositor(
                Path::new(display),
                runtime.as_deref().map(Path::new),
            )
        });
        System {
            desktop: env::var_os("XDG_CURRENT_DESKTOP"),
            session: env::var_os("XDG_SESSION_TYPE"),
            display,
            compositor,
            wayland: rappel_linux::has_wayland_library(),
            fonts: rappel_text::Discovery::new().is_ok(),
            gpu: rappel_render::has_adapter(),
        }
    }
}

fn user(euid: Uid) -> Result<(), CommandError<'static>> {
    match euid.is_root() {
        true => CommandError::InstallAsRoot.into(),
        false => Ok(()),
    }
}

fn installed_version(binary: &Path) -> Option<String> {
    let output = Command::new(binary)
        .arg("version")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn newer(installed: &str, own: &str) -> bool {
    match (numbers(installed), numbers(own)) {
        (Some(installed), Some(own)) => installed > own,
        _ => false,
    }
}

fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| part.parse::<u64>().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(numbers)
}

fn supported(
    system: &System,
    wanted: Option<&'static Desktop>,
    read: impl Fn(&Desktop) -> Option<String>,
) -> Result<Vec<&'static Desktop>, Vec<String>> {
    let sessions = system.desktop.as_deref().unwrap_or_default();
    let mut missing = Vec::new();
    let candidates = match wanted.or_else(|| Desktop::running(sessions)) {
        Some(desktop) => vec![desktop],
        None if sessions.is_empty() => vec![&GNOME, &PLASMA, &BUDGIE],
        None => {
            missing.push(format!(
                "a GNOME, KDE Plasma or Budgie session (found {})",
                sessions.to_string_lossy()
            ));
            Vec::new()
        }
    };
    let mut supported = Vec::new();
    let mut lacking = Vec::new();
    for desktop in candidates {
        match desktop.lacking(read(desktop).as_deref()) {
            None => supported.push(desktop),
            Some(text) => lacking.push(text),
        }
    }
    if supported.is_empty() && !lacking.is_empty() {
        missing.push(lacking.join(" or "));
    }
    if system.session.as_deref() == Some(OsStr::new(X11)) {
        missing.push(format!("a Wayland session (found {X11})"));
    }
    match missing.is_empty() {
        true => Ok(supported),
        false => Err(missing),
    }
}

fn titles(desktops: &[&Desktop]) -> String {
    let titles: Vec<&str> = desktops.iter().map(|desktop| desktop.title).collect();
    match &titles[..] {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => titles.concat(),
    }
}

fn lacking(system: &System) -> Option<CommandError<'static>> {
    let (libraries, apt, dnf): (Vec<&str>, Vec<&str>, Vec<&str>) = [
        (
            system.wayland,
            "libwayland-client",
            "libwayland-client0",
            "libwayland-client",
        ),
        (system.fonts, "fontconfig", "libfontconfig1", "fontconfig"),
        (
            system.gpu,
            "a Vulkan driver",
            "mesa-vulkan-drivers libvulkan1",
            "mesa-vulkan-drivers vulkan-loader",
        ),
    ]
    .into_iter()
    .filter(|(found, ..)| !found)
    .map(|(_, library, apt, dnf)| (library, apt, dnf))
    .collect();
    (!libraries.is_empty()).then(|| CommandError::InstallLacking {
        libraries: libraries.join(" and "),
        apt: apt.join(" "),
        dnf: dnf.join(" "),
    })
}

fn release(version: &str) -> Option<(u32, u32)> {
    let mut parts = version.split('.').map(|part| part.parse().ok());
    let major = parts.next()??;
    Some((major, parts.next().flatten().unwrap_or(0)))
}

fn outside(system: &System) -> Vec<String> {
    let mut found = Vec::new();
    if system.desktop.as_deref().is_none_or(OsStr::is_empty) {
        found.push("no XDG_CURRENT_DESKTOP".to_owned());
    }
    match system
        .session
        .as_deref()
        .filter(|session| !session.is_empty())
    {
        None => found.push("no XDG_SESSION_TYPE".to_owned()),
        Some(session) if session != WAYLAND => {
            found.push(format!("XDG_SESSION_TYPE {}", session.to_string_lossy()))
        }
        Some(_) => {}
    }
    match &system.display {
        None => found.push("no WAYLAND_DISPLAY".to_owned()),
        Some(display) if !system.compositor => found.push(format!(
            "no compositor at WAYLAND_DISPLAY {}",
            display.to_string_lossy()
        )),
        Some(_) => {}
    }
    found
}

fn command_shell(proc: &Path, parent: u32, login: Option<OsString>) -> Option<String> {
    match first_above(proc, parent) {
        Some(name) if SHELLS.contains(&name.as_str()) => Some(name),
        _ => login
            .as_deref()
            .map(Path::new)
            .and_then(Path::file_name)
            .and_then(OsStr::to_str)
            .map(str::to_owned),
    }
}

fn first_above(proc: &Path, parent: u32) -> Option<String> {
    let mut pid = parent;
    loop {
        let dir = proc.join(pid.to_string());
        let comm = fs::read_to_string(dir.join("comm")).ok()?;
        let name = comm.trim_end_matches('\n');
        if !LAUNCHERS.contains(&name) {
            return Some(name.to_owned());
        }
        let stat = fs::read_to_string(dir.join("stat")).ok()?;
        let (_, fields) = stat.rsplit_once(')')?;
        pid = fields.split_whitespace().nth(1)?.parse().ok()?;
    }
}

fn completion_shell(name: Option<String>) -> Option<Shell> {
    match name.as_deref() {
        Some("bash") => Some(Shell::Bash),
        Some("fish") => Some(Shell::Fish),
        _ => None,
    }
}

fn write(
    places: &Places,
    own: &Path,
    shell: Option<Shell>,
    budgie: bool,
    mut done: impl FnMut(&Path),
) -> Result<Vec<PathBuf>, CommandError<'static>> {
    let binary = places.binary();
    let program = program(&binary)?;
    let mut texts: Vec<(PathBuf, String)> = places
        .files()
        .into_iter()
        .map(|file| {
            let text = match file.exec {
                Some(key) => with_program(file.text, key, program),
                None => file.text.to_owned(),
            };
            (file.dest, text)
        })
        .collect();
    let autostart = places.autostart();
    if budgie || autostart.is_file() {
        texts.push((autostart, AUTOSTART.to_owned()));
    }
    texts.extend(
        places
            .scripts()
            .into_iter()
            .filter(|(of, dest)| Some(*of) == shell || dest.is_file())
            .map(|(of, dest)| (dest, args::completions(of))),
    );
    let mut installed = Vec::new();
    if !same_file(own, &binary) {
        replace(&binary, |part| fs::copy(own, part).map(drop))?;
        done(&binary);
        installed.push(binary.clone());
    }
    for (dest, text) in texts {
        replace(&dest, |part| fs::write(part, text))?;
        done(&dest);
        installed.push(dest);
    }
    let beside = own.parent().unwrap_or(Path::new("/"));
    for name in DOCS {
        let from = beside.join(name);
        if from.is_file() {
            let dest = places.docs().join(name);
            replace(&dest, |part| fs::copy(&from, part).map(drop))?;
            done(&dest);
            installed.push(dest);
        }
    }
    touch(&places.icons());
    Ok(installed)
}

fn exists(path: &Path) -> bool {
    !matches!(fs::symlink_metadata(path), Err(error) if error.kind() == ErrorKind::NotFound)
}

fn holds_only(dir: &Path, wanted: impl Fn(&Path) -> bool) -> bool {
    !dir.is_symlink()
        && fs::read_dir(dir).is_ok_and(|mut entries| {
            entries.all(|entry| entry.is_ok_and(|entry| wanted(&entry.path())))
        })
}

fn remove(
    places: &Places,
    found: Found,
    done: impl FnMut(&Path),
) -> Result<Vec<PathBuf>, CommandError<'static>> {
    for path in places.installed() {
        let _ = fs::remove_file(part(&path));
    }
    let removed = found.remove(done)?;
    let icons = places.icons();
    if removed.iter().any(|path| path.starts_with(&icons)) {
        touch(&icons);
    }
    Ok(removed)
}

fn program(binary: &Path) -> Result<&str, CommandError<'static>> {
    binary
        .to_str()
        .filter(|path| {
            path.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._+-".contains(&b))
        })
        .ok_or_else(|| CommandError::InstallUnquoted {
            path: binary.to_path_buf(),
        })
}

fn with_program(text: &str, key: &str, program: &str) -> String {
    let prefix = format!("{key}=");
    let lines: Vec<String> = text
        .lines()
        .map(|line| match line.strip_prefix(&prefix) {
            Some(command) => {
                let args = command.split_once(' ').map_or("", |(_, args)| args);
                let space = if args.is_empty() { "" } else { " " };
                format!("{prefix}{program}{space}{args}")
            }
            None => line.to_owned(),
        })
        .collect();
    lines.join("\n") + "\n"
}

fn same_file(own: &Path, installed: &Path) -> bool {
    match (fs::metadata(own), fs::symlink_metadata(installed)) {
        (Ok(own), Ok(installed)) => (own.dev(), own.ino()) == (installed.dev(), installed.ino()),
        _ => false,
    }
}

fn replace(
    dest: &Path,
    fill: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<(), CommandError<'static>> {
    make_parent(dest)?;
    let part = part(dest);
    if let Err(error) = fill(&part).and_then(|()| fs::rename(&part, dest)) {
        let _ = fs::remove_file(&part);
        return CommandError::InstallUnwritten {
            path: dest.to_path_buf(),
            error,
        }
        .into();
    }
    Ok(())
}

fn part(dest: &Path) -> PathBuf {
    let mut name = OsString::from(".");
    name.push(dest.file_name().unwrap_or_default());
    name.push(PART);
    dest.with_file_name(name)
}

fn make_parent(path: &Path) -> Result<(), CommandError<'static>> {
    match path.parent() {
        Some(dir) => fs::create_dir_all(dir).map_err(|error| CommandError::InstallUnwritten {
            path: dir.to_path_buf(),
            error,
        }),
        None => Ok(()),
    }
}

fn make_config_dir(dir: &Path) -> io::Result<bool> {
    let new = !dir.is_dir();
    if new {
        DirBuilder::new()
            .recursive(true)
            .mode(CONFIG_MODE)
            .create(dir)?;
    }
    Ok(new)
}

fn touch(theme: &Path) {
    let touched = fs::File::open(theme).and_then(|dir| dir.set_modified(SystemTime::now()));
    if let Err(error) = touched {
        eprintln!(
            "rappel: {}: {error}, so the desktop may miss the change of icons",
            theme.display()
        );
    }
}

fn systemctl(args: &[&str]) -> Result<(), CommandError<'static>> {
    let status = Command::new("systemctl")
        .arg("--user")
        .args(args)
        .status()
        .map_err(|error| CommandError::NoSystemctl { error })?;
    match status.success() {
        true => Ok(()),
        false => CommandError::SystemctlFailed {
            command: args.join(" "),
            status,
        }
        .into(),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("rappel-install-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn places(home: &Path) -> Places {
        Places::new(None, None, Some(home.into()), None).unwrap()
    }

    fn set_old_time(dir: &Path) {
        let file = fs::File::open(dir).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH).unwrap();
    }

    fn modified(dir: &Path) -> SystemTime {
        fs::metadata(dir).unwrap().modified().unwrap()
    }

    fn system() -> System {
        System {
            desktop: Some("ubuntu:GNOME".into()),
            session: Some("wayland".into()),
            display: Some("wayland-0".into()),
            compositor: true,
            wayland: true,
            fonts: true,
            gpu: true,
        }
    }

    // Exercises the directories that rappel install writes to.
    // Simulates the XDG base directory rules: XDG_DATA_HOME when it is an
    // absolute path and ~/.local/share otherwise, XDG_CONFIG_HOME and
    // ~/.config in the same way, ~/.local/bin for the binary, and the
    // defaults of bash-completion with a
    // BASH_COMPLETION_USER_DIR of one directory, of two, empty and
    // relative.
    #[test]
    fn finds_the_places() {
        let found = |data: Option<&str>, home: Option<&str>, bash: Option<&str>| {
            Places::new(
                data.map(OsString::from),
                None,
                home.map(OsString::from),
                bash.map(OsString::from),
            )
        };
        // An absolute XDG_DATA_HOME wins, and the binary goes to HOME.
        let places = found(Some("/data"), Some("/home/u"), None).unwrap();
        assert_eq!(
            places,
            Places {
                data: PathBuf::from("/data"),
                config: PathBuf::from("/home/u/.config"),
                bin: PathBuf::from("/home/u/.local/bin"),
                bash: PathBuf::from("/data/bash-completion"),
            }
        );
        // A relative or missing one falls back to HOME.
        for data in [Some("data"), None] {
            let places = found(data, Some("/home/u"), None).unwrap();
            assert_eq!(places.data, Path::new("/home/u/.local/share"));
        }
        // XDG_CONFIG_HOME follows the same rule.
        let config = |dir: &str| {
            let home = Some("/home/u".into());
            Places::new(None, Some(dir.into()), home, None)
                .unwrap()
                .config
        };
        assert_eq!(config("/c"), Path::new("/c"));
        assert_eq!(config("c"), Path::new("/home/u/.config"));
        // The first directory of BASH_COMPLETION_USER_DIR takes the place
        // of the default, and an empty or a relative one keeps it.
        let bash = |dirs| found(None, Some("/home/u"), Some(dirs)).unwrap().bash;
        assert_eq!(bash("/b"), Path::new("/b"));
        assert_eq!(bash("/b:/c"), Path::new("/b"));
        let default = Path::new("/home/u/.local/share/bash-completion");
        assert_eq!(bash(""), default);
        assert_eq!(bash("b"), default);
        // Without an absolute HOME there is nowhere for the binary.
        assert!(found(Some("/data"), Some("u"), None).is_err());
        assert!(found(Some("/data"), None, None).is_err());
    }

    // Exercises finding the shell that runs rappel install, whose
    // completion script it installs.
    // Simulates the processes above rappel in a temporary /proc: xtask,
    // cargo and the cargo proxy of rustup, run by fish, which a login bash
    // started; sh, which runs the script of a release that wget pipes to
    // it, run by bash; zsh; a launcher whose parent is gone; and the
    // sshd of a command over ssh, with and without SHELL.
    #[test]
    fn finds_the_shell_of_the_command() {
        let dir = scratch("proc");
        let process = |pid: u32, name: &str, parent: u32| {
            let entry = dir.join(pid.to_string());
            fs::create_dir_all(&entry).unwrap();
            fs::write(entry.join("comm"), format!("{name}\n")).unwrap();
            let stat = format!("{pid} ({name}) S {parent} {pid} {pid} 0 -1");
            fs::write(entry.join("stat"), stat).unwrap();
        };
        let login = Some(OsString::from("/usr/bin/bash"));
        let shell = |parent| command_shell(&dir, parent, login.clone());
        // The launchers of cargo xtask install-dev lead to fish.
        process(50, "xtask", 40);
        process(40, "cargo", 30);
        process(30, "cargo", 20);
        process(20, "fish", 10);
        process(10, "bash", 1);
        assert_eq!(shell(50).as_deref(), Some("fish"));
        // The sh of the script leads to the bash that runs the line.
        process(70, "sh", 60);
        process(60, "bash", 1);
        assert_eq!(shell(70).as_deref(), Some("bash"));
        // zsh is a shell, so SHELL does not take its place.
        process(80, "zsh", 1);
        assert_eq!(shell(80).as_deref(), Some("zsh"));
        // Without a shell above, SHELL names it.
        process(90, "cargo", 999);
        assert_eq!(shell(90).as_deref(), Some("bash"));
        process(100, "sshd-session", 1);
        assert_eq!(shell(100).as_deref(), Some("bash"));
        assert_eq!(command_shell(&dir, 100, None), None);
        // Only bash and fish get a script.
        assert_eq!(completion_shell(Some("bash".into())), Some(Shell::Bash));
        assert_eq!(completion_shell(Some("fish".into())), Some(Shell::Fish));
        assert_eq!(completion_shell(Some("zsh".into())), None);
        assert_eq!(completion_shell(None), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    type Programs<'a> = &'a [(&'a str, &'a str)];

    const GNOME_51: (&str, &str) = ("gnome-shell", "GNOME Shell 51.0");
    const GNOME_49: (&str, &str) = ("gnome-shell", "GNOME Shell 49.2");
    const PLASMA_6: (&str, &str) = ("kwin_wayland", "kwin 6.6.7");
    const BUDGIE_10: (&str, &str) = ("budgie-desktop", "budgie-desktop 10.10.2");

    fn found(
        system: &System,
        wanted: Option<DesktopName>,
        programs: Programs<'_>,
    ) -> Result<String, Vec<String>> {
        supported(system, wanted.map(Desktop::named), |desktop| {
            programs
                .iter()
                .find(|(program, _)| *program == desktop.program)
                .map(|(_, output)| format!("{output}\n"))
        })
        .map(|desktops| titles(&desktops))
    }

    fn missing(system: &System, programs: Programs<'_>) -> Vec<String> {
        found(system, None, programs).unwrap_err()
    }

    fn session(desktop: &str) -> System {
        System {
            desktop: Some(desktop.into()),
            ..system()
        }
    }

    fn ssh() -> System {
        System {
            desktop: None,
            session: Some("tty".into()),
            display: None,
            compositor: false,
            ..system()
        }
    }

    // Exercises the check of the system in a session of GNOME.
    // Simulates Ubuntu 26.04 with GNOME, the session of another desktop
    // that GNOME Shell also serves, a GNOME session on X11 with an older
    // GNOME Shell, a system without gnome-shell, and a gnome-shell that
    // prints no version.
    #[test]
    fn names_what_the_system_does_not_support() {
        // Ubuntu 26.04 with GNOME is supported.
        assert_eq!(found(&system(), None, &[GNOME_51]).unwrap(), "GNOME Shell");
        // GNOME Shell 50 is the oldest that rappel supports, and the
        // session of a desktop that names GNOME too is one of GNOME.
        let oldest = [("gnome-shell", "GNOME Shell 50.alpha")];
        let classic = found(&session("GNOME-Classic:GNOME"), None, &oldest);
        assert_eq!(classic.unwrap(), "GNOME Shell");
        // An older GNOME Shell and X11 are both named, in this order.
        let x11 = System {
            session: Some("x11".into()),
            ..system()
        };
        assert_eq!(
            missing(&x11, &[GNOME_49]),
            [
                "GNOME Shell 50 or newer (found 49.2)",
                "a Wayland session (found x11)",
            ]
        );
        // A GNOME session on X11 lacks only Wayland, which rappel needs.
        assert_eq!(
            missing(&x11, &[GNOME_51]),
            ["a Wayland session (found x11)"]
        );
        // No gnome-shell is named as such, and one that prints something
        // else as one without a version.
        assert_eq!(
            missing(&system(), &[]),
            ["GNOME Shell 50 or newer (found no gnome-shell)"]
        );
        assert_eq!(
            missing(&system(), &[("gnome-shell", "gnome-shell 51")]),
            ["GNOME Shell 50 or newer (found no version in gnome-shell --version)"]
        );
    }

    // Exercises the check of the system in a session of KDE Plasma.
    // Simulates Kubuntu 26.04, the oldest Plasma that rappel supports, a
    // Plasma of the next major version, older ones, one that lacks
    // kwin_wayland, and a system that has GNOME Shell too.
    #[test]
    fn names_what_a_plasma_session_does_not_support() {
        let plasma = session("KDE");
        // Kubuntu 26.04, the oldest Plasma and a newer one are supported.
        for output in ["kwin 6.6.7", "kwin 6.6.0", "kwin 6.10.0", "kwin 7.0.0"] {
            let found = found(&plasma, None, &[("kwin_wayland", output)]);
            assert_eq!(found.unwrap(), "KDE Plasma", "{output}");
        }
        // An older one is not, nor is the beta of the oldest, which counts
        // as a release of the version before it.
        for version in ["6.5.90", "5.27.12"] {
            assert_eq!(
                missing(&plasma, &[("kwin_wayland", &format!("kwin {version}"))]),
                [format!("KDE Plasma 6.6 or newer (found {version})")]
            );
        }
        // The GNOME Shell of the same system does not make up for a Plasma
        // that is missing or too old, since the session is Plasma's.
        assert_eq!(
            missing(&plasma, &[GNOME_51]),
            ["KDE Plasma 6.6 or newer (found no kwin_wayland)"]
        );
        // Nor does Plasma make up for an old GNOME Shell in its session.
        assert_eq!(
            missing(&system(), &[GNOME_49, PLASMA_6]),
            ["GNOME Shell 50 or newer (found 49.2)"]
        );
    }

    // Exercises the check of the system in a session of Budgie.
    // Simulates Ubuntu Budgie 26.04, the oldest Budgie that rappel supports
    // and a newer one; then a Budgie older than its move to Wayland, whose
    // session names GNOME too, on a system that has GNOME Shell; and a
    // session of Budgie without budgie-desktop.
    #[test]
    fn names_what_a_budgie_session_does_not_support() {
        // Ubuntu Budgie 26.04, the oldest Budgie and a newer one are
        // supported.
        for version in ["10.10.2", "10.10.0", "10.11.0", "11.0.0"] {
            let output = format!("budgie-desktop {version}");
            let found = found(&session("Budgie"), None, &[("budgie-desktop", &output)]);
            assert_eq!(found.unwrap(), "Budgie", "{version}");
        }
        // The GNOME Shell of the same system does not make up for an older
        // Budgie, although the session names GNOME as well. Such a session
        // runs on X11, which is named too.
        let old = System {
            session: Some("x11".into()),
            ..session("Budgie:GNOME")
        };
        assert_eq!(
            missing(
                &old,
                &[GNOME_51, ("budgie-desktop", "budgie-desktop 10.9.2")]
            ),
            [
                "Budgie 10.10 or newer (found 10.9.2)",
                "a Wayland session (found x11)",
            ]
        );
        // Without budgie-desktop the program is named.
        assert_eq!(
            missing(&session("Budgie"), &[]),
            ["Budgie 10.10 or newer (found no budgie-desktop)"]
        );
    }

    // Exercises the choice of the desktop outside a session of GNOME, of
    // KDE Plasma and of Budgie.
    // Simulates a shell over ssh, without a desktop, on a system with one
    // of the three, with an old one next to another, with several and with
    // none; and a Sway session on a system with GNOME.
    #[test]
    fn takes_the_one_desktop_that_it_supports_outside_a_session() {
        // Over ssh the one that rappel supports is taken, also next to an
        // old other one.
        let over_ssh = |programs: Programs<'_>| found(&ssh(), None, programs);
        assert_eq!(over_ssh(&[GNOME_51]).unwrap(), "GNOME Shell");
        assert_eq!(over_ssh(&[PLASMA_6]).unwrap(), "KDE Plasma");
        assert_eq!(over_ssh(&[BUDGIE_10]).unwrap(), "Budgie");
        assert_eq!(over_ssh(&[GNOME_49, PLASMA_6]).unwrap(), "KDE Plasma");
        // Of several none is taken, and the install names them.
        assert_eq!(
            over_ssh(&[BUDGIE_10, GNOME_51]).unwrap(),
            "GNOME Shell and Budgie"
        );
        assert_eq!(
            over_ssh(&[GNOME_51, PLASMA_6, BUDGIE_10]).unwrap(),
            "GNOME Shell, KDE Plasma and Budgie"
        );
        // Without any, all three are named.
        let none = "GNOME Shell 50 or newer (found no gnome-shell) or \
                    KDE Plasma 6.6 or newer (found no kwin_wayland) or \
                    Budgie 10.10 or newer (found no budgie-desktop)";
        assert_eq!(over_ssh(&[]).unwrap_err(), [none]);
        // An empty XDG_CURRENT_DESKTOP counts as none.
        let empty = System {
            desktop: Some("".into()),
            ..ssh()
        };
        assert_eq!(found(&empty, None, &[PLASMA_6]).unwrap(), "KDE Plasma");
        // The session of another desktop is refused, whatever the system
        // has.
        assert_eq!(
            missing(&session("sway"), &[GNOME_51]),
            ["a GNOME, KDE Plasma or Budgie session (found sway)"]
        );
    }

    // Exercises the desktop that the user names.
    // Simulates a system with GNOME and Plasma over ssh, in a session of
    // GNOME and in one of Sway, a desktop that is not installed or too old,
    // and a session on X11.
    #[test]
    fn takes_the_desktop_that_the_user_names() {
        let plasma = Some(DesktopName::Plasma);
        // The name counts over every session, also over one of another
        // desktop.
        for system in [ssh(), system(), session("sway")] {
            let found = found(&system, plasma, &[GNOME_51, PLASMA_6]);
            assert_eq!(found.unwrap(), "KDE Plasma", "{system:?}");
        }
        // The desktop still has to be there and to be new enough, and
        // another one does not make up for it.
        let budgie = found(&ssh(), Some(DesktopName::Budgie), &[GNOME_51]);
        assert_eq!(
            budgie.unwrap_err(),
            ["Budgie 10.10 or newer (found no budgie-desktop)"]
        );
        let gnome = found(&ssh(), Some(DesktopName::Gnome), &[GNOME_49, PLASMA_6]);
        assert_eq!(gnome.unwrap_err(), ["GNOME Shell 50 or newer (found 49.2)"]);
        // X11 is refused all the same.
        let x11 = System {
            session: Some("x11".into()),
            ..system()
        };
        assert_eq!(
            found(&x11, plasma, &[PLASMA_6]).unwrap_err(),
            ["a Wayland session (found x11)"]
        );
    }

    // Exercises the message that names the packages of the libraries that
    // the system lacks, on Ubuntu and on Fedora.
    // Simulates a system with every library, one without a Vulkan driver,
    // and one without any of them.
    #[test]
    fn names_the_packages_that_the_system_lacks() {
        let text = |system: &System| lacking(system).map(|error| error.to_string());
        // With every library there is nothing to install.
        assert_eq!(text(&system()), None);
        // Only the packages of the missing driver are named.
        let driver = System {
            gpu: false,
            ..system()
        };
        assert_eq!(
            text(&driver).unwrap(),
            "rappel needs a Vulkan driver; run \
             `sudo apt install mesa-vulkan-drivers libvulkan1` on Ubuntu or \
             `sudo dnf install mesa-vulkan-drivers vulkan-loader` on Fedora, \
             then install again"
        );
        // One command of each distribution installs the packages of all of
        // them.
        let bare = System {
            wayland: false,
            fonts: false,
            gpu: false,
            ..system()
        };
        assert_eq!(
            text(&bare).unwrap(),
            "rappel needs libwayland-client and fontconfig and a Vulkan driver; run \
             `sudo apt install libwayland-client0 libfontconfig1 mesa-vulkan-drivers libvulkan1` \
             on Ubuntu or \
             `sudo dnf install libwayland-client fontconfig mesa-vulkan-drivers vulkan-loader` \
             on Fedora, then install again"
        );
    }

    // Exercises the copy of the binary and the files that rappel install
    // writes.
    // Simulates the unpacked archive of a release, with its binary and two
    // of its documents, installed from bash into a temporary home that
    // has none of the directories; then the installed binary run again from
    // zsh, after an older release left its script of bash; then a build
    // installed over a link to it.
    #[test]
    fn installs_a_copy_and_points_the_files_at_it() {
        let dir = scratch("write");
        let places = places(&dir.join("home"));
        let binary = places.binary();
        // The unpacked archive.
        let unpacked = dir.join("rappel-0.20.0-x86_64-linux");
        let own = unpacked.join("rappel");
        fs::create_dir_all(&unpacked).unwrap();
        fs::write(&own, "release").unwrap();
        fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(unpacked.join("LICENSE-MIT"), "mit").unwrap();
        fs::write(unpacked.join("THIRD_PARTY_LICENSES.md"), "crates").unwrap();
        // The copy comes first, then the files of the data directory, the
        // script of bash, and the documents.
        let mut printed = Vec::new();
        let installed = write(&places, &own, Some(Shell::Bash), false, |path| {
            printed.push(path.to_path_buf())
        })
        .unwrap();
        // Each file is named as soon as it is in place.
        assert_eq!(printed, installed);
        let data = &places.data;
        assert_eq!(
            installed,
            [
                binary.clone(),
                data.join("applications/io.rbk.rappel.desktop"),
                data.join("dbus-1/services/io.rbk.rappel.service"),
                data.join("systemd/user/app-io.rbk.rappel.service"),
                data.join("icons/hicolor/scalable/apps/io.rbk.rappel.svg"),
                data.join("icons/hicolor/symbolic/apps/io.rbk.rappel-symbolic.svg"),
                data.join("bash-completion/completions/rappel.bash"),
                data.join("doc/rappel/LICENSE-MIT"),
                data.join("doc/rappel/THIRD_PARTY_LICENSES.md"),
            ]
        );
        // No part of a file stays beside it.
        assert!(installed.iter().all(|path| !part(path).exists()));
        // The copy holds the binary and stays executable.
        assert_eq!(fs::read(&binary).unwrap(), b"release");
        let mode = fs::metadata(&binary).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        // Every command line of every file starts the copy.
        let program = binary.to_str().unwrap();
        for file in places.files() {
            let text = fs::read_to_string(&file.dest).unwrap();
            let Some(key) = file.exec else {
                assert_eq!(text, file.text, "{}", file.dest.display());
                continue;
            };
            let prefix = format!("{key}=");
            let commands: Vec<&str> = text
                .lines()
                .filter_map(|line| line.strip_prefix(&prefix))
                .collect();
            assert!(!commands.is_empty(), "{}", file.dest.display());
            for command in commands {
                let args = command.strip_prefix(program).unwrap();
                assert!(args.is_empty() || args.starts_with(' '), "{command}");
            }
        }
        // The script of bash is the one that rappel completions prints,
        // and fish gets none.
        let script = fs::read_to_string(&installed[6]).unwrap();
        assert_eq!(script, args::completions(Shell::Bash));
        assert!(!places.scripts()[1].1.exists());
        // The documents are copies.
        assert_eq!(fs::read(&installed[7]).unwrap(), b"mit");
        // The installed binary, run again from a shell without a script,
        // rewrites the files and the script of bash, which is there, and
        // copies nothing, also when its directory holds no documents; it
        // updates the time of the icon theme's directory, which GNOME
        // Shell read long ago.
        set_old_time(&places.icons());
        fs::write(&installed[6], "old").unwrap();
        let again = write(&places, &binary, None, false, |_| {}).unwrap();
        assert_eq!(again, installed[1..7]);
        assert_eq!(fs::read_to_string(&installed[6]).unwrap(), script);
        assert_eq!(fs::read_dir(&places.bin).unwrap().count(), 1);
        assert!(modified(&places.icons()) > SystemTime::UNIX_EPOCH);
        // A link to the build in the place of the binary becomes a copy.
        fs::remove_file(&binary).unwrap();
        std::os::unix::fs::symlink(&own, &binary).unwrap();
        write(&places, &own, None, false, |_| {}).unwrap();
        assert!(fs::symlink_metadata(&binary).unwrap().is_file());
        assert_eq!(fs::read(&binary).unwrap(), b"release");
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the command lines of the installed files.
    // Simulates the tracked desktop file, whose Exec lines name the binary
    // with its arguments, and the tracked unit, whose ExecStart names it
    // by the path of a package, installed for the copy in ~/.local/bin;
    // then homes whose paths the files would need quoted.
    #[test]
    fn points_the_commands_at_the_installed_binary() {
        let program = "/home/u/.local/bin/rappel";
        let entry = "[Desktop Entry]\nExec=rappel show\nTerminal=false\n\n\
                     [Desktop Action quit]\nExec=rappel quit\n";
        // Each Exec line gets the absolute path and keeps its arguments;
        // the other lines stay.
        assert_eq!(
            with_program(entry, "Exec", program),
            "[Desktop Entry]\nExec=/home/u/.local/bin/rappel show\nTerminal=false\n\n\
             [Desktop Action quit]\nExec=/home/u/.local/bin/rappel quit\n"
        );
        // The unit's ExecStart line changes, and no line of another key.
        let unit = "[Service]\nExecStart=/usr/bin/rappel run\nExecStop=/usr/bin/true\n";
        assert_eq!(
            with_program(unit, "ExecStart", program),
            "[Service]\nExecStart=/home/u/.local/bin/rappel run\n\
             ExecStop=/usr/bin/true\n"
        );
        // A plain path is taken, and one that the files would need quoted
        // is refused.
        assert_eq!(program_of(program), Some(program));
        assert_eq!(program_of("/home/my user/.local/bin/rappel"), None);
        assert_eq!(program_of("/home/u%f/.local/bin/rappel"), None);
    }

    // Exercises the entry that starts rappel in a session of Budgie.
    // Simulates a user who added rappel to the programs that start with the
    // session, for which Budgie copies the desktop file of rappel; then an
    // install from another desktop, one from Budgie, an upgrade from the
    // other desktop, and an uninstall.
    #[test]
    fn starts_with_the_session_of_budgie() {
        let dir = scratch("autostart");
        let places = places(&dir.join("home"));
        let own = dir.join("rappel");
        fs::write(&own, "release").unwrap();
        let autostart = dir.join("home/.config/autostart");
        let entry = autostart.join("io.rbk.rappel-budgie.desktop");
        let copied = autostart.join("io.rbk.rappel.desktop");
        fs::create_dir_all(&autostart).unwrap();
        fs::write(&copied, "copied").unwrap();
        // From another desktop there is no entry.
        write(&places, &own, None, false, |_| {}).unwrap();
        assert!(!entry.exists());
        // From Budgie the entry starts the unit that the install wrote, and
        // no other desktop takes it.
        let installed = write(&places, &own, None, true, |_| {}).unwrap();
        assert!(installed.contains(&entry));
        let text = fs::read_to_string(&entry).unwrap();
        let start = format!("Exec=systemctl --user start {UNIT_NAME}");
        assert!(text.lines().any(|line| line == start), "{text}");
        assert!(text.lines().any(|line| line == "OnlyShowIn=Budgie;"));
        // An entry that is there is brought up to date.
        fs::write(&entry, "old").unwrap();
        write(&places, &own, None, false, |_| {}).unwrap();
        assert_eq!(fs::read_to_string(&entry).unwrap(), text);
        // The entry goes with the uninstall, and the one of the user stays
        // as it was.
        let removed = remove(&places, places.found(), |_| {}).unwrap();
        assert!(removed.contains(&entry) && !entry.exists());
        assert_eq!(fs::read(&copied).unwrap(), b"copied");
        fs::remove_dir_all(&dir).unwrap();
    }

    fn program_of(path: &str) -> Option<&str> {
        program(Path::new(path)).ok()
    }

    // Exercises the files that rappel uninstall removes.
    // Simulates an install from fish on Budgie into a temporary home that
    // holds a file of another app, removed twice, as a second uninstall
    // does; then a desktop file alone, as an older install left it, and the
    // script of bash alone, as an install from bash left it. Removing the
    // icons updates the modification time of the theme's directory, and
    // removing other files leaves it alone.
    #[test]
    fn removes_every_installed_file_and_nothing_else() {
        let dir = scratch("remove");
        let places = places(&dir.join("home"));
        let unpacked = dir.join("unpacked");
        let own = unpacked.join("rappel");
        fs::create_dir_all(&unpacked).unwrap();
        fs::write(&own, "release").unwrap();
        fs::write(unpacked.join("LICENSE-APACHE"), "apache").unwrap();
        // An install, next to the desktop file of another app.
        let installed = write(&places, &own, Some(Shell::Fish), true, |_| {}).unwrap();
        let other = places.data.join("applications/other.desktop");
        fs::write(&other, "").unwrap();
        set_old_time(&places.icons());
        // Every installed file goes, with the directory of the documents,
        // and the other app's file stays.
        let mut expected = installed.clone();
        expected.push(places.docs());
        assert_eq!(remove(&places, places.found(), |_| {}).unwrap(), expected);
        assert!(expected.iter().all(|path| !path.exists()));
        assert!(other.is_file());
        // Removing the icons updated the time of the theme's directory.
        assert!(modified(&places.icons()) > SystemTime::UNIX_EPOCH);
        // A second run finds nothing to remove. It removes the part of a
        // file that an interrupted install left, unnamed.
        set_old_time(&places.icons());
        let left = part(&places.data.join("applications/io.rbk.rappel.desktop"));
        fs::write(&left, "").unwrap();
        assert!(remove(&places, places.found(), |_| {}).unwrap().is_empty());
        assert!(!left.exists());
        // The desktop file of an older install goes alone, and the theme's
        // directory keeps its time.
        let desktop = places.data.join("applications/io.rbk.rappel.desktop");
        fs::write(&desktop, "").unwrap();
        assert_eq!(remove(&places, places.found(), |_| {}).unwrap(), [desktop]);
        assert_eq!(modified(&places.icons()), SystemTime::UNIX_EPOCH);
        // The script of bash goes too, whichever shell runs the uninstall.
        let bash = places.scripts()[0].1.clone();
        fs::create_dir_all(bash.parent().unwrap()).unwrap();
        fs::write(&bash, "").unwrap();
        assert_eq!(remove(&places, places.found(), |_| {}).unwrap(), [bash]);
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the settings that rappel uninstall --purge removes.
    // Simulates a config.kdl alone in its directory, the directory empty
    // and missing, one that also holds a file of the user, a link to a
    // directory of dotfiles in its place, and a file in its place.
    #[test]
    fn purges_the_settings_of_the_user() {
        let scratch = scratch("purge");
        let dir = scratch.join("config/rappel");
        let file = dir.join("config.kdl");
        let purge = || {
            Found::owned(std::slice::from_ref(&file))
                .remove(|_| {})
                .unwrap()
        };
        // The file goes, and its directory after it.
        fs::create_dir_all(&dir).unwrap();
        fs::write(&file, "").unwrap();
        assert_eq!(purge(), [file.clone(), dir.clone()]);
        assert!(!dir.exists());
        // An empty directory goes too, and a missing one is nothing to
        // remove.
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(purge(), std::slice::from_ref(&dir));
        assert!(purge().is_empty());
        // Another file of the user stays, and so does the directory.
        fs::create_dir_all(&dir).unwrap();
        fs::write(&file, "").unwrap();
        let other = dir.join("config.kdl.old");
        fs::write(&other, "").unwrap();
        assert_eq!(purge(), std::slice::from_ref(&file));
        assert!(other.is_file());
        fs::remove_dir_all(&dir).unwrap();
        // Of a link in the place of the directory only the link goes.
        let dotfiles = scratch.join("dotfiles");
        fs::create_dir_all(&dotfiles).unwrap();
        fs::write(dotfiles.join("config.kdl"), "").unwrap();
        std::os::unix::fs::symlink(&dotfiles, &dir).unwrap();
        assert_eq!(purge(), std::slice::from_ref(&dir));
        assert!(!dir.is_symlink() && dotfiles.join("config.kdl").is_file());
        // A file in the place of the directory is not rappel's, and stays.
        fs::write(&dir, "").unwrap();
        assert!(purge().is_empty());
        assert!(dir.is_file());
        fs::remove_dir_all(&scratch).unwrap();
    }

    // Exercises the replacement of an installed file.
    // Simulates an install that fails while it writes a file, which keeps
    // its old text and leaves no part beside it, then one that succeeds and
    // replaces it whole.
    #[test]
    fn replaces_a_file_whole_or_not_at_all() {
        let dir = scratch("replace");
        let dest = dir.join("applications/io.rbk.rappel.desktop");
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(&dest, "old").unwrap();
        // A write that fails halfway leaves the old file.
        let failed = replace(&dest, |part| {
            fs::write(part, "ne")?;
            Err(io::Error::other("the disk is full"))
        });
        assert!(failed.is_err());
        assert_eq!(fs::read_to_string(&dest).unwrap(), "old");
        assert!(!part(&dest).exists());
        // A write that succeeds replaces the file, and only it stays.
        replace(&dest, |part| fs::write(part, "new")).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), "new");
        assert_eq!(fs::read_dir(dest.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    // Exercises the refusal of root, into whose home rappel install would
    // install.
    // Simulates sudo rappel install, and a user who runs it.
    #[test]
    fn refuses_root() {
        assert!(user(Uid::ROOT).is_err());
        assert!(user(Uid::from_raw(1000)).is_ok());
    }

    // Exercises what a shell outside the session of the desktop lacks,
    // which an unattended install does not check.
    // Simulates a terminal of a GNOME session on Wayland, a shell over ssh,
    // a shell without a session type, and a shell whose WAYLAND_DISPLAY
    // names a socket without a compositor.
    #[test]
    fn names_what_a_shell_outside_the_session_lacks() {
        // A terminal of the session lacks nothing.
        assert!(outside(&system()).is_empty());
        // Over ssh the session is a tty, without a desktop or a display.
        let ssh = System {
            desktop: None,
            session: Some("tty".into()),
            display: None,
            compositor: false,
            ..system()
        };
        assert_eq!(
            outside(&ssh),
            [
                "no XDG_CURRENT_DESKTOP",
                "XDG_SESSION_TYPE tty",
                "no WAYLAND_DISPLAY"
            ]
        );
        // A session that logind does not know has no type.
        let untyped = System {
            session: None,
            ..system()
        };
        assert_eq!(outside(&untyped), ["no XDG_SESSION_TYPE"]);
        // A WAYLAND_DISPLAY with no compositor behind it is named.
        let gone = System {
            compositor: false,
            ..system()
        };
        assert_eq!(
            outside(&gone),
            ["no compositor at WAYLAND_DISPLAY wayland-0"]
        );
    }

    // Exercises the note on a directory of the binary that is not in PATH.
    // Simulates a PATH that holds the directory, with a trailing slash too;
    // then one without it, after an install that created the directory and
    // after one that found it, and no PATH at all.
    #[test]
    fn notes_a_directory_that_is_not_in_path() {
        let bin = Path::new("/home/u/.local/bin");
        let binary = bin.join("rappel");
        let path = |text: &str| Some(OsString::from(text));
        // The directory in PATH needs no note.
        assert_eq!(
            path_note(bin, &binary, path("/usr/bin:/home/u/.local/bin"), true),
            None
        );
        assert_eq!(
            path_note(bin, &binary, path("/home/u/.local/bin/:/usr/bin"), false),
            None
        );
        // A new directory may come with the next login.
        let new = path_note(bin, &binary, path("/usr/bin"), true).unwrap();
        assert!(
            new.starts_with("/home/u/.local/bin is new and not in PATH"),
            "{new}"
        );
        assert!(new.contains("a new login adds it"), "{new}");
        // An old one does not, so the note says to add it.
        let old = path_note(bin, &binary, path("/usr/bin"), false).unwrap();
        assert!(
            old.starts_with("/home/u/.local/bin is not in PATH"),
            "{old}"
        );
        assert!(old.contains("add /home/u/.local/bin to PATH"), "{old}");
        assert!(!old.contains("login"), "{old}");
        assert!(path_note(bin, &binary, None, false).is_some());
    }

    // Exercises the comparison of the version of the installed rappel
    // with the version of this one.
    // Simulates a newer, an equal and an older copy, and copies whose
    // rappel version prints no version of three numbers.
    #[test]
    fn finds_a_newer_installed_version() {
        assert!(newer("0.21.0", "0.20.0"));
        assert!(newer("1.0.0", "0.99.0"));
        assert!(newer("0.20.10", "0.20.9"));
        assert!(!newer("0.20.0", "0.20.0"));
        assert!(!newer("0.19.1", "0.20.0"));
        assert!(!newer("rappel 0.21.0", "0.20.0"));
        assert!(!newer("0.21", "0.20.0"));
        assert!(!newer("0.21.0.1", "0.20.0"));
        assert!(!newer("0.21.0-rc.1", "0.20.0"));
        assert!(!newer("", "0.20.0"));
    }

    // Exercises reading the version of a desktop.
    // Simulates what gnome-shell, kwin_wayland and budgie-desktop print for
    // a release, for a prerelease of GNOME Shell, and after a warning of Qt,
    // and output without a version.
    #[test]
    fn reads_the_version_of_the_desktop() {
        // The version is read whole, and its first two numbers count.
        assert_eq!(GNOME.version("GNOME Shell 51.0\n"), Some("51.0"));
        assert_eq!(GNOME.version("GNOME Shell 50.alpha\n"), Some("50.alpha"));
        assert_eq!(PLASMA.version("warning\nkwin 6.6.7\n"), Some("6.6.7"));
        assert_eq!(BUDGIE.version("budgie-desktop 10.10.2\n"), Some("10.10.2"));
        assert_eq!(release("51.0"), Some((51, 0)));
        assert_eq!(release("50.alpha"), Some((50, 0)));
        assert_eq!(release("6.6.7"), Some((6, 6)));
        // Without a number there is no version.
        assert_eq!(GNOME.version("GNOME Shell\n"), None);
        assert_eq!(GNOME.version("GNOME Shell x.1\n"), None);
        assert_eq!(GNOME.version(""), None);
        assert_eq!(PLASMA.version("GNOME Shell 51.0\n"), None);
        // A problem report shows the line of the version, or else the first.
        assert_eq!(PLASMA.line("warning\nkwin 6.6.7\n"), Some("kwin 6.6.7"));
        assert_eq!(PLASMA.line("KWin 7\nmore\n"), Some("KWin 7"));
    }
}
