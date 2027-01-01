use std::{
    env,
    fmt::Write,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use rappel_config::Config;
use rappel_linux::Survey;
use rappel_render::Adapter;

use super::{
    Part,
    process::{self, Running, heading},
    system::{self, Answer, Os, Tool},
};
use crate::{
    install::{self, UNIT_NAME},
    settings::Settings,
    version,
};

const LIMIT: Duration = Duration::from_secs(20);
const LATE: &str = "no answer in time";
const UNREADABLE: &str = "this user cannot read the log of the kernel";
const NVIDIA: &str = "/proc/driver/nvidia/version";
const LOG: Tool<'static> = Tool::new(
    "journalctl",
    &[
        "--user",
        "-u",
        UNIT_NAME,
        "--identifier=rappel",
        "--identifier=systemd",
        "--identifier=systemd-coredump",
        "--since=-7d",
        "-n",
        "5000",
        "-q",
        "--no-pager",
        "--no-hostname",
        "-o",
        "short-iso-precise",
    ],
);
const KERNEL: Tool<'static> = Tool::new(
    "journalctl",
    &[
        "-k",
        "-b",
        "-q",
        "--no-pager",
        "--no-hostname",
        "-o",
        "short-iso-precise",
    ],
);
const KERNEL_WORDS: [&str; 11] = [
    "rappel",
    "drm",
    "gpu",
    "i915",
    "nouveau",
    "nvidia",
    "nvrm",
    "radeon",
    "out of memory",
    "oom-kill",
    "blocked for more than",
];
const KERNEL_ARGUMENTS: &str = "command line:";
const UNIT: Tool<'static> = Tool::new(
    "systemctl",
    &[
        "--user",
        "show",
        UNIT_NAME,
        "--property=LoadState,UnitFileState,ActiveState,SubState,Result,ExecMainStatus,NRestarts,ActiveEnterTimestamp",
    ],
);
const PORTALS: Tool<'static> = Tool::new(
    "systemctl",
    &[
        "--user",
        "list-units",
        "--all",
        "--plain",
        "--no-legend",
        "--no-pager",
        "xdg-desktop-portal*",
    ],
);
const SESSION: [&str; 2] = ["XDG_CURRENT_DESKTOP", "XDG_SESSION_TYPE"];
const FONTS: [Tool<'static>; 2] = [
    Tool::new("fc-match", &["monospace"]),
    Tool::new("fc-match", &["emoji"]),
];

pub struct Collected {
    pub os: Os,
    pub parts: Vec<Part>,
    pub known: Vec<String>,
    pub needs_root: bool,
}

struct Basics {
    full: bool,
    os: Os,
    unit: String,
    running: Running,
    desktops: Vec<String>,
    packages: String,
    screen: Result<Survey, String>,
    gpus: Option<Vec<Adapter>>,
    config: String,
    known: Vec<String>,
}

struct Probe<T>(Receiver<T>);

#[derive(Debug, Default)]
struct Facts<'a> {
    unit: &'a str,
    running: usize,
    replaced: bool,
    mistakes: &'a [String],
    missing: &'a [String],
    gpus: Option<&'a [Adapter]>,
    driver: Option<&'a str>,
}

impl<T: Send + 'static> Probe<T> {
    fn start(work: impl FnOnce() -> T + Send + 'static) -> Probe<T> {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || sender.send(work()));
        Probe(receiver)
    }

    fn wait(self, until: Instant) -> Option<T> {
        let left = until.saturating_duration_since(Instant::now());
        self.0.recv_timeout(left).ok()
    }
}

impl Basics {
    fn start(full: bool) -> impl FnOnce(Instant) -> Basics {
        let os = Os::read();
        let running = Probe::start(move || process::running(full));
        let screen = Probe::start(rappel_linux::survey);
        let gpus = Probe::start(rappel_render::adapters);
        let desktop = Probe::start(install::survey);
        let unit = Probe::start(|| UNIT.run());
        let packages = Probe::start({
            let os = os.clone();
            move || os.packages()
        });
        move |until| {
            let running = running.wait(until).unwrap_or(Running {
                text: late(),
                ..Running::default()
            });
            let gpus = gpus.wait(until);
            let desktop = desktop.wait(until).unwrap_or_default();
            let unit = told(unit.wait(until));
            let (config, mistakes) = config();
            let known = known(&Facts {
                unit: &unit,
                running: running.count,
                replaced: running.replaced,
                mistakes: &mistakes,
                missing: &desktop.missing,
                gpus: gpus.as_deref(),
                driver: os.vulkan_install(),
            });
            Basics {
                full,
                packages: told(packages.wait(until)),
                screen: screen.wait(until).map_or_else(
                    || Err(late()),
                    |found| found.map_err(|why| format!("({why})\n")),
                ),
                os,
                unit,
                running,
                desktops: desktop.desktops,
                gpus,
                config,
                known,
            }
        }
    }

    fn printed(&self, tool: Tool<'_>, text: &str) -> String {
        match self.full {
            true => tool.above(text),
            false => text.to_owned(),
        }
    }

    fn rappel(&self) -> String {
        let mut text = format!("{}\n\n", self.os.title());
        for line in version::info("rappel") {
            let _ = writeln!(text, "{}", version::text(&line));
        }
        if let Ok(file) = env::current_exe() {
            let _ = writeln!(text, "file {}", file.display());
        }
        text += &section(UNIT_NAME, &self.printed(UNIT, &self.unit));
        text + &section("known problems", &lines(&self.known))
    }

    fn system(&self) -> String {
        let mut text = section("kernel", &kernel_version());
        text += &section("desktops", &lines(&self.desktops));
        let packages = match self.os.package_tool() {
            Some(tool) => self.printed(tool, &self.packages),
            None => self.packages.clone(),
        };
        text += &section("packages", &packages);
        if let Some(tool) = self.os.security_tool() {
            text += &section("SELinux", &self.printed(tool, &told(Some(tool.run()))));
        }
        text
    }

    fn screen(&self, text: impl FnOnce(&Survey) -> String) -> String {
        self.screen.as_ref().map_or_else(Clone::clone, text)
    }

    fn gpus(&self) -> String {
        self.gpus.as_deref().map_or_else(late, adapters)
    }
}

pub fn collect(title: &str) -> Collected {
    let load = process::load();
    let until = Instant::now() + LIMIT;
    let basics = Basics::start(true);
    let portals = Probe::start(|| PORTALS.run());
    let log = Probe::start(|| LOG.run());
    let kernel = Probe::start(|| KERNEL.run());
    let crashes = Probe::start(system::crashes);
    let fonts = Probe::start(fonts);
    let basics = basics(until);
    let kernel = kernel.wait(until);

    let os = &basics.os;
    let mut system = format!("{}\n{}", os.title(), heading("os-release"));
    system += os.release();
    system += &basics.system();
    system += &section("portals", &PORTALS.above(&told(portals.wait(until))));
    system += &section("fonts", &fonts.wait(until).unwrap_or_else(late));
    system += &section(
        "environment of this command",
        &process::environment(env::vars_os().filter_map(|(name, value)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        })),
    );

    let rappel = format!("{title}\non {}", basics.rappel());
    let screen = basics.screen(|found| monitors(found) + &protocols(found));
    let gpus = basics.gpus();

    let parts = vec![
        Part::new(
            "rappel.txt",
            "the version, the service and what rappel found",
            rappel,
        ),
        Part::new("config.kdl", "your settings", basics.config),
        Part::new("system.txt", "the system, its packages and fonts", system),
        Part::new(
            "screen.txt",
            "the monitors and the protocols of the desktop",
            screen,
        ),
        Part::new("gpu.txt", "the GPUs and their drivers", gpus),
        Part::new(
            "process.txt",
            "the rappel that runs and the load of the computer",
            basics.running.text + &load,
        ),
        Part::new(
            "log.txt",
            "the log of rappel, of 7 days at most",
            told(log.wait(until)),
        )
        .printed_by(LOG.to_string()),
        Part::new(
            "crashes.txt",
            "the crashes of rappel",
            crashes.wait(until).unwrap_or_else(late),
        ),
        kernel_part(match &kernel {
            Some(Ok(log)) => Ok(log),
            Some(Err(why)) => Err(format!("{UNREADABLE}: {why}")),
            None => Err(LATE.to_owned()),
        })
        .printed_by(KERNEL.to_string()),
    ];
    Collected {
        os: basics.os,
        parts,
        known: basics.known,
        needs_root: matches!(kernel, Some(Err(_))),
    }
}

pub fn short() -> (Os, String) {
    let until = Instant::now() + LIMIT;
    let basics = Basics::start(false);
    let crashes = Probe::start(system::recent_crashes);
    let basics = basics(until);
    let session = SESSION.map(|name| {
        let value = env::var(name).unwrap_or_else(|_| "(not set)".to_owned());
        format!("{name}={value}")
    });
    let text = basics.rappel()
        + &section("session", &lines(&session))
        + &basics.system()
        + &section("GPUs", &basics.gpus())
        + &section("monitors", &basics.screen(monitors))
        + &section("crashes", &crashes.wait(until).unwrap_or_else(late));
    (basics.os, text)
}

pub fn kernel_command() -> String {
    format!("sudo {KERNEL}")
}

pub fn kernel_as_root() -> Part {
    let output = Command::new("sudo")
        .arg(KERNEL.program)
        .args(KERNEL.args)
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output();
    let part = match output {
        Ok(output) if output.status.success() => {
            kernel_part(Ok(&String::from_utf8_lossy(&output.stdout)))
        }
        Ok(output) => kernel_part(Err(format!("sudo fails: {}", output.status))),
        Err(error) => kernel_part(Err(format!("cannot run sudo: {error}"))),
    };
    part.printed_by(kernel_command())
}

fn kernel_part(log: Result<&str, String>) -> Part {
    let text = match log {
        Ok(log) => picked(log),
        Err(why) => format!("({why})\n"),
    };
    Part::new(
        "kernel.txt",
        "lines of the kernel about the GPU, memory and rappel",
        text,
    )
}

fn picked(log: &str) -> String {
    log.lines()
        .filter(|line| {
            let line = line.to_lowercase();
            !line.contains(KERNEL_ARGUMENTS) && KERNEL_WORDS.iter().any(|word| line.contains(word))
        })
        .map(|line| format!("{line}\n"))
        .collect()
}

fn known(facts: &Facts<'_>) -> Vec<String> {
    let mut known = Vec::new();
    let unit = |state: &str| facts.unit.lines().any(|line| line == state);
    if !facts.missing.is_empty() {
        known.push(format!(
            "rappel does not support this system, which lacks {}",
            facts.missing.join(", ")
        ));
    }
    if unit("LoadState=not-found") {
        known.push("rappel is not installed; `rappel install` installs it".to_owned());
    } else if unit("ActiveState=failed") {
        known.push("rappel stopped with an error, which its log names".to_owned());
    } else if facts.running == 0 && unit("ActiveState=inactive") {
        known.push("rappel does not run; `rappel show` starts it".to_owned());
    }
    if facts.replaced {
        known.push(
            "the rappel that runs is not the installed one, as after an update; \
             `rappel restart` starts the installed one"
                .to_owned(),
        );
    }
    match facts.gpus {
        Some([]) => known.push(match facts.driver {
            Some(command) => format!("rappel finds no Vulkan driver; `{command}` installs one"),
            None => "rappel finds no Vulkan driver".to_owned(),
        }),
        Some(gpus) => known.extend(
            gpus.iter()
                .find(|gpu| gpu.picked && gpu.software)
                .map(|gpu| {
                    format!(
                        "rappel draws on the CPU with {}, which is slow, since it finds no driver \
                         for a GPU",
                        gpu.name
                    )
                }),
        ),
        None => known.push("the GPU driver does not answer".to_owned()),
    }
    known.extend(facts.mistakes.iter().cloned());
    known
}

fn config() -> (String, Vec<String>) {
    let Some(path) = rappel_config::path() else {
        return ("(no place for config.kdl)\n".to_owned(), Vec::new());
    };
    let text = std::fs::read(&path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
    match text {
        Ok(text) => {
            let mistakes = mistakes(&path, &text);
            (text, mistakes)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (format!("(no {})\n", path.display()), Vec::new())
        }
        Err(error) => {
            let why = format!("rappel cannot read {}: {error}", path.display());
            (format!("({why})\n"), vec![why])
        }
    }
}

fn mistakes(path: &Path, text: &str) -> Vec<String> {
    let config = Config::parse(text.as_bytes());
    Settings::read(&config.root());
    config
        .problems()
        .iter()
        .map(|problem| format!("{}:{problem}", path.display()))
        .collect()
}

fn kernel_version() -> String {
    let name = rustix::system::uname();
    format!(
        "{} {} {}\n",
        name.sysname().to_string_lossy(),
        name.release().to_string_lossy(),
        name.machine().to_string_lossy()
    )
}

fn monitors(survey: &Survey) -> String {
    let mut text = String::new();
    for monitor in &survey.monitors {
        let (width, height) = monitor.size;
        let _ = write!(
            text,
            "{} {}: {width}x{height} at {:.3} Hz, scale {}",
            monitor.name, monitor.model, monitor.refresh, monitor.scale
        );
        if let Some((width, height)) = monitor.logical_size {
            let _ = write!(text, ", {width}x{height} on the desktop");
        }
        text.push('\n');
    }
    text
}

fn protocols(survey: &Survey) -> String {
    let mut text = heading("protocols");
    for (name, version) in &survey.globals {
        let _ = writeln!(text, "{name} {version}");
    }
    text
}

fn adapters(gpus: &[Adapter]) -> String {
    let mut text = String::new();
    for gpu in gpus {
        let picked = if gpu.picked {
            ", which a rappel started here picks"
        } else {
            ""
        };
        let software = if gpu.software { ", on the CPU" } else { "" };
        let _ = writeln!(text, "{}: {}{software}{picked}", gpu.name, gpu.driver);
    }
    if gpus.is_empty() {
        text += "(no Vulkan driver)\n";
    }
    if let Ok(version) = std::fs::read_to_string(NVIDIA) {
        text += &section(NVIDIA, &version);
    }
    text
}

fn fonts() -> String {
    FONTS
        .iter()
        .map(|tool| tool.above(&told(Some(tool.run()))))
        .collect()
}

fn told(answer: Option<Answer>) -> String {
    match answer {
        Some(Ok(text)) => text,
        Some(Err(why)) => format!("({why})\n"),
        None => late(),
    }
}

fn late() -> String {
    format!("({LATE})\n")
}

fn section(title: &str, text: &str) -> String {
    heading(title) + text
}

fn lines(items: &[String]) -> String {
    match items.is_empty() {
        true => "(none)\n".to_owned(),
        false => items.iter().map(|item| format!("{item}\n")).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVE: &str = "LoadState=loaded\nActiveState=active\n";

    fn gpu(name: &str, software: bool, picked: bool) -> Adapter {
        Adapter {
            name: name.to_owned(),
            driver: "driver".to_owned(),
            software,
            picked,
        }
    }

    // Exercises the problems that rappel report knows an answer to.
    // Simulates a rappel without any, then one problem at a time: a system
    // that rappel does not support, a rappel that is not installed, failed,
    // or does not run, one that an update replaced, a mistake in the
    // settings, and a computer without a driver, with one on the CPU and
    // with one that hangs.
    #[test]
    fn knows_the_answer_to_common_problems() {
        let gpus = [gpu("llvmpipe", true, false), gpu("Arc", false, true)];
        let fine = || Facts {
            unit: ACTIVE,
            running: 1,
            gpus: Some(&gpus),
            ..Facts::default()
        };
        let one = |facts: Facts<'_>, words: &str| {
            let known = known(&facts);
            assert_eq!(known.len(), 1, "{known:?}");
            assert!(known[0].contains(words), "{known:?}");
        };
        // A rappel that runs on a GPU has none.
        assert_eq!(known(&fine()), Vec::<String>::new());
        // The system lacks what rappel needs.
        let missing = ["GNOME Shell 50 or newer".to_owned()];
        let facts = Facts {
            missing: &missing,
            ..fine()
        };
        one(facts, "lacks GNOME Shell 50 or newer");
        // The unit tells whether rappel is installed and runs, and a rappel
        // that runs without the unit is no problem.
        let unit = |unit, running| Facts {
            unit,
            running,
            ..fine()
        };
        let absent = "LoadState=not-found\nActiveState=inactive\n";
        one(unit(absent, 0), "`rappel install`");
        one(unit("ActiveState=failed\n", 0), "its log");
        one(unit("ActiveState=inactive\n", 0), "`rappel show`");
        assert_eq!(known(&unit("ActiveState=inactive\n", 1)).len(), 0);
        // An update waits for a restart.
        let facts = Facts {
            replaced: true,
            ..fine()
        };
        one(facts, "`rappel restart`");
        // A mistake in the settings comes as it is.
        let mistakes = ["config.kdl:1:1: no setting".to_owned()];
        let facts = Facts {
            mistakes: &mistakes,
            ..fine()
        };
        one(facts, "config.kdl:1:1");
        // Without a driver the command of the distribution installs one,
        // where rappel knows it.
        let drivers = |gpus, driver| Facts {
            gpus,
            driver,
            ..fine()
        };
        let dnf = Some("sudo dnf install x");
        one(drivers(Some(&[]), dnf), "`sudo dnf install x`");
        one(drivers(Some(&[]), None), "no Vulkan driver");
        let cpu = [gpu("llvmpipe", true, true)];
        one(drivers(Some(&cpu), dnf), "on the CPU with llvmpipe");
        one(drivers(None, dnf), "does not answer");
    }

    // Exercises the lines that rappel report takes from the kernel log.
    // Simulates a log with a hang of the GPU, a program that ran out of
    // memory, the arguments of the kernel, which name the disk, and a
    // network card with its address.
    #[test]
    fn picks_the_lines_of_the_kernel_that_matter() {
        // The lines about the GPU and the memory stay, as they are.
        let log = "1 kernel: Command line: root=UUID=12-34 nvidia-drm.modeset=1\n\
                   2 kernel: i915 0000:00:02.0: [drm] GPU HANG: ecode 12\n\
                   3 kernel: e1000e: eth0 NIC 00:11:22:33:44:55\n\
                   4 kernel: Out of memory: Killed process 7\n";
        assert_eq!(
            picked(log),
            "2 kernel: i915 0000:00:02.0: [drm] GPU HANG: ecode 12\n\
             4 kernel: Out of memory: Killed process 7\n"
        );
    }

    // Exercises the mistakes of config.kdl in the report.
    // Simulates a file with a setting that rappel does not have, one that
    // does not parse, and one without a mistake.
    #[test]
    fn names_the_mistakes_in_the_settings() {
        let of = |text| mistakes(Path::new("/c/config.kdl"), text);
        // A mistake comes with its place.
        let unknown = of("opactiy 1\n");
        assert_eq!(unknown.len(), 1, "{unknown:?}");
        assert!(unknown[0].starts_with("/c/config.kdl:1:1: "), "{unknown:?}");
        // A file that does not parse has one too, and a good one has none.
        assert!(!of("appearance {\n").is_empty());
        assert_eq!(of("hide-on-focus-loss #true\n"), Vec::<String>::new());
    }

    // Exercises a part of the report that does not come.
    // Simulates a GPU driver that hangs, as it may when rappel does.
    #[test]
    fn goes_on_without_a_probe_that_hangs() {
        let hangs = Probe::start(|| thread::sleep(Duration::from_secs(60)));
        let soon = Instant::now() + Duration::from_millis(20);
        assert_eq!(hangs.wait(soon), None);
        // One that answers still counts after the time is over.
        let answers = Probe::start(|| 7);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(answers.wait(soon), Some(7));
    }
}
