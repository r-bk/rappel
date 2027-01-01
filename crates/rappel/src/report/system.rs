use std::{
    env,
    ffi::OsStr,
    fmt, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use jiff::Timestamp;
use rustix::process::getuid;

const OS_RELEASE: [&str; 2] = ["/etc/os-release", "/usr/lib/os-release"];
const CORE_PATTERN: &str = "/proc/sys/kernel/core_pattern";
const APPORT_DIR: &str = "/var/crash";
const APPORT_LOGS: [&str; 2] = ["/var/log/apport.log.1", "/var/log/apport.log"];
const APPORT_ID: &str = "apport (pid ";
const CALLED: &str = "called for ";
const EXECUTABLE: &str = "executable: ";
const ARGUMENTS: &str = " (command line ";
const HOMES: &str = "/home";
const PROGRAM: &str = "rappel";
const PLAIN: &str = "+,-./:=@_";
const COREDUMPCTL: &str = "coredumpctl";
const CRASHES: [&str; 6] = ["--no-pager", "-r", "-n", "5", "info", PROGRAM];
const CRASH_LIST: [&str; 7] = [
    "--no-pager",
    "--no-legend",
    "-r",
    "-n",
    "5",
    "list",
    PROGRAM,
];
const LAST_CRASHES: usize = 5;
const GETENFORCE: Tool<'static> = Tool::new("getenforce", &[]);
const UNKNOWN: &str = "(rappel does not know this collector)\n";
const MACHINE_IDS: [&str; 2] = ["Machine ID:", "Boot ID:"];
const INSTALLED: &str = "ii";
const ABSENT: [char; 2] = ['n', 'c'];
const ID_LENGTH: usize = 32;
const DPKG_QUERY: Tool<'static> = Tool::new(
    "dpkg-query",
    &[
        "-W",
        "-f",
        r"${db:Status-Abbrev} ${Package} ${Version}\n",
        "budgie-desktop",
        "gnome-shell",
        "gnome-shell-extension-*",
        "gnome-shell-ubuntu-extensions",
        "kwin-wayland",
        "labwc",
        "libfontconfig1",
        "libmutter-*",
        "libnvidia-gl-*",
        "libvulkan1",
        "libwayland-client0",
        "libxkbcommon0",
        "linux-image-generic*",
        "mesa-vulkan-drivers",
        "nvidia-driver-*",
        "plasma-desktop",
        "plasma-workspace",
        "systemd",
        "systemd-coredump",
        "apport",
        "xdg-desktop-portal",
        "xdg-desktop-portal-*",
    ],
);
const RPM: Tool<'static> = Tool::new(
    "rpm",
    &[
        "-qa",
        "--qf",
        r"%{NAME} %{VERSION}-%{RELEASE}\n",
        "budgie-desktop",
        "gnome-shell",
        "gnome-shell-extension-*",
        "mutter",
        "kwin",
        "kwin-wayland",
        "labwc",
        "fontconfig",
        "vulkan-loader",
        "libwayland-client",
        "libxkbcommon",
        "kernel-core",
        "mesa-vulkan-drivers",
        "akmod-nvidia*",
        "xorg-x11-drv-nvidia*",
        "plasma-desktop",
        "plasma-workspace",
        "systemd",
        "abrt",
        "xdg-desktop-portal*",
    ],
);

pub type Answer = Result<String, String>;

#[derive(Clone, Copy, Debug)]
pub struct Tool<'a> {
    pub program: &'a str,
    pub args: &'a [&'a str],
}

struct Entry<'a> {
    line: &'a str,
    id: &'a str,
    text: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Debian,
    Fedora,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Os {
    release: String,
    family: Option<Family>,
}

#[derive(Debug, PartialEq, Eq)]
enum Collector {
    Systemd,
    Apport,
    Unknown,
}

impl<'a> Tool<'a> {
    pub const fn new(program: &'a str, args: &'a [&'a str]) -> Tool<'a> {
        Tool { program, args }
    }

    pub fn run(self) -> Answer {
        run(self.program, self.args)
    }

    pub fn above(self, text: &str) -> String {
        format!("$ {self}\n{text}")
    }
}

impl fmt::Display for Tool<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plain = |c: char| c.is_ascii_alphanumeric() || PLAIN.contains(c);
        f.write_str(self.program)?;
        self.args.iter().try_for_each(|arg| {
            let quote = if arg.chars().all(plain) { "" } else { "'" };
            write!(f, " {quote}{arg}{quote}")
        })
    }
}

impl Os {
    pub fn read() -> Os {
        Os::new(
            OS_RELEASE
                .iter()
                .find_map(|path| fs::read_to_string(path).ok())
                .unwrap_or_default(),
        )
    }

    fn new(release: String) -> Os {
        let family = ["ID", "ID_LIKE"]
            .iter()
            .filter_map(|key| field(&release, key))
            .flat_map(str::split_whitespace)
            .find_map(|id| match id {
                "ubuntu" | "debian" => Some(Family::Debian),
                "fedora" => Some(Family::Fedora),
                _ => None,
            });
        Os { release, family }
    }

    pub fn title(&self) -> &str {
        field(&self.release, "PRETTY_NAME").unwrap_or("an unknown distribution")
    }

    pub fn release(&self) -> &str {
        &self.release
    }

    pub fn names(&self) -> Vec<&str> {
        ["ID", "ID_LIKE", "DEFAULT_HOSTNAME"]
            .iter()
            .filter_map(|key| field(&self.release, key))
            .flat_map(str::split_whitespace)
            .collect()
    }

    pub fn packages(&self) -> Answer {
        match self.family {
            Some(Family::Debian) => DPKG_QUERY.run().map(|text| installed(&text)),
            Some(Family::Fedora) => RPM.run().map(|text| sorted(text.lines())),
            None => Err("rappel does not know the package manager of this system".to_owned()),
        }
    }

    pub fn package_tool(&self) -> Option<Tool<'static>> {
        self.family.map(|family| match family {
            Family::Debian => DPKG_QUERY,
            Family::Fedora => RPM,
        })
    }

    pub fn security_tool(&self) -> Option<Tool<'static>> {
        (self.family == Some(Family::Fedora)).then_some(GETENFORCE)
    }

    pub fn vulkan_install(&self) -> Option<&'static str> {
        self.family.map(|family| match family {
            Family::Debian => "sudo apt install mesa-vulkan-drivers libvulkan1",
            Family::Fedora => "sudo dnf install mesa-vulkan-drivers vulkan-loader",
        })
    }
}

fn run(program: &str, args: &[&str]) -> Answer {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => format!("this system has no {program}"),
            _ => format!("cannot run {program}: {error}"),
        })?;
    let text = String::from_utf8_lossy(&output.stdout);
    if !text.trim().is_empty() {
        return Ok(text.into_owned());
    }
    Err(match String::from_utf8_lossy(&output.stderr).trim() {
        "" if output.status.success() => format!("{program} prints nothing"),
        "" => format!("{program} fails: {}", output.status),
        said => format!("{program} says: {said}"),
    })
}

pub fn crashes() -> String {
    let pattern = fs::read_to_string(CORE_PATTERN).unwrap_or_default();
    let found = match collector(&pattern) {
        Collector::Systemd => {
            let own = own_crashes();
            let args = [&CRASHES[..], &[&own]].concat();
            let tool = Tool::new(COREDUMPCTL, &args);
            tool.above(&match tool.run() {
                Ok(text) => without_ids(&text),
                Err(why) => format!("({why})\n"),
            })
        }
        Collector::Apport => apport(
            Path::new(APPORT_DIR),
            &APPORT_LOGS,
            getuid().as_raw(),
            &home(),
        ),
        Collector::Unknown => UNKNOWN.to_owned(),
    };
    format!("crashes go to: {}\n\n{found}", pattern.trim())
}

pub fn recent_crashes() -> String {
    let pattern = fs::read_to_string(CORE_PATTERN).unwrap_or_default();
    match collector(&pattern) {
        Collector::Systemd => {
            let own = own_crashes();
            let args = [&CRASH_LIST[..], &[&own]].concat();
            let list = Tool::new(COREDUMPCTL, &args).run();
            list.unwrap_or_else(|why| format!("({why})\n"))
        }
        Collector::Apport => in_short(&apport(
            Path::new(APPORT_DIR),
            &APPORT_LOGS,
            getuid().as_raw(),
            &home(),
        )),
        Collector::Unknown => UNKNOWN.to_owned(),
    }
}

fn own_crashes() -> String {
    format!("COREDUMP_UID={}", getuid().as_raw())
}

fn home() -> PathBuf {
    env::var_os("HOME").unwrap_or_default().into()
}

fn field<'a>(release: &'a str, key: &str) -> Option<&'a str> {
    release
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(|value| value.trim_matches(['"', '\'']))
}

fn installed(text: &str) -> String {
    sorted(text.lines().filter_map(|line| {
        let (state, package) = line.split_once(' ')?;
        let package = package.trim();
        match state {
            INSTALLED => Some(package.to_owned()),
            _ if state.chars().nth(1).is_none_or(|now| ABSENT.contains(&now)) => None,
            _ => Some(format!("{package} ({state})")),
        }
    }))
}

fn sorted(lines: impl Iterator<Item = impl Into<String>>) -> String {
    let mut lines: Vec<String> = lines.map(Into::into).collect();
    lines.sort_unstable();
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn collector(pattern: &str) -> Collector {
    if pattern.contains("systemd") {
        Collector::Systemd
    } else if pattern.contains("apport") {
        Collector::Apport
    } else {
        Collector::Unknown
    }
}

fn without_ids(text: &str) -> String {
    text.lines()
        .filter(|line| {
            !MACHINE_IDS
                .iter()
                .any(|id| line.trim_start().starts_with(id))
        })
        .map(|line| {
            let parts: Vec<&str> = line.split('.').map(nameless).collect();
            parts.join(".") + "\n"
        })
        .collect()
}

fn nameless(part: &str) -> &str {
    match part.len() == ID_LENGTH && part.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        true => "<id>",
        false => part,
    }
}

fn apport(dir: &Path, logs: &[impl AsRef<Path>], user: u32, home: &Path) -> String {
    let own = format!("_{PROGRAM}.{user}.crash");
    let mut found: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(&own))
        .filter_map(|entry| {
            let changed = entry.metadata().and_then(|meta| meta.modified()).ok()?;
            let changed = Timestamp::try_from(changed).ok()?;
            Some(format!(
                "a crash file of {changed:.0} in {}\n",
                dir.display()
            ))
        })
        .collect();
    found.sort();
    for log in logs {
        match fs::read_to_string(log) {
            Ok(text) => found.extend(logged(&text, home)),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => found.push(format!(
                "(rappel cannot read {}: {error})\n",
                log.as_ref().display()
            )),
        }
    }
    match found.is_empty() {
        true => "(apport knows no crash of rappel)\n".to_owned(),
        false => found.concat(),
    }
}

fn in_short(crashes: &str) -> String {
    let (logged, others): (Vec<&str>, Vec<&str>) =
        crashes.lines().partition(|line| line.contains(APPORT_ID));
    let called: Vec<&str> = logged
        .into_iter()
        .filter(|line| entry(line).is_some_and(|entry| entry.text.starts_with(CALLED)))
        .collect();
    let last = &called[called.len().saturating_sub(LAST_CRASHES)..];
    others
        .iter()
        .chain(last)
        .map(|line| format!("{line}\n"))
        .collect()
}

fn logged(log: &str, home: &Path) -> Vec<String> {
    let entries: Vec<Entry<'_>> = log.lines().filter_map(entry).collect();
    entries
        .chunk_by(|one, next| one.id == next.id)
        .filter(|crash| crash.iter().any(|entry| is_of_rappel(entry.text, home)))
        .flatten()
        .filter(|entry| {
            [CALLED, EXECUTABLE]
                .iter()
                .any(|start| entry.text.starts_with(start))
        })
        .map(|entry| format!("{}\n", entry.line))
        .collect()
}

fn entry(line: &str) -> Option<Entry<'_>> {
    let (_, rest) = line.split_once(APPORT_ID)?;
    let (id, rest) = rest.split_once(") ")?;
    let (_, text) = rest.split_once(": ")?;
    Some(Entry { line, id, text })
}

fn is_of_rappel(text: &str, home: &Path) -> bool {
    let program = text
        .strip_prefix(EXECUTABLE)
        .and_then(|program| program.split(ARGUMENTS).next())
        .map(Path::new);
    program.is_some_and(|program| {
        program.file_name() == Some(OsStr::new(PROGRAM))
            && (program.starts_with(home) || !program.starts_with(HOMES))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const UBUNTU: &str = "PRETTY_NAME=\"Ubuntu 26.04.1 LTS\"\nID=ubuntu\nID_LIKE=debian\n";
    const FEDORA: &str =
        "PRETTY_NAME=\"Fedora Linux 45 (Workstation Edition)\"\nID=fedora\nVERSION_ID=45\n";

    // Exercises how rappel report tells the distributions apart.
    // Simulates the os-release files of Ubuntu and Fedora, of a distribution
    // made from Ubuntu, of one that rappel does not know, and no file.
    #[test]
    fn knows_the_distribution() {
        let os = |text: &str| Os::new(text.to_owned());
        // Ubuntu and Fedora go by their own id.
        assert_eq!(os(UBUNTU).family, Some(Family::Debian));
        assert_eq!(os(UBUNTU).title(), "Ubuntu 26.04.1 LTS");
        assert_eq!(os(FEDORA).family, Some(Family::Fedora));
        assert_eq!(os(FEDORA).title(), "Fedora Linux 45 (Workstation Edition)");
        // One made from Ubuntu goes by the id that it is like.
        let mint = "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
        assert_eq!(os(mint).family, Some(Family::Debian));
        assert_eq!(os(mint).names(), ["linuxmint", "ubuntu", "debian"]);
        // Any other has no packages that rappel can list, and no command
        // that installs a driver.
        let arch = os("NAME=\"Arch Linux\"\nID=arch\n");
        assert_eq!(arch.family, None);
        assert_eq!(arch.title(), "an unknown distribution");
        assert!(arch.packages().unwrap_err().contains("package manager"));
        assert_eq!(arch.vulkan_install(), None);
        assert_eq!(os("").family, None);
    }

    // Exercises the command that rappel report names when the computer has
    // no Vulkan driver, and the state of SELinux.
    // Simulates Ubuntu, which installs with apt and has no SELinux, and
    // Fedora, which installs with dnf.
    #[test]
    fn names_the_tools_of_the_distribution() {
        let ubuntu = Os::new(UBUNTU.to_owned());
        let fedora = Os::new(FEDORA.to_owned());
        // Each installs a driver with its own command.
        assert!(ubuntu.vulkan_install().unwrap().starts_with("sudo apt "));
        assert!(fedora.vulkan_install().unwrap().starts_with("sudo dnf "));
        // Each has the package manager of its distribution.
        let shown = |tool: Option<Tool<'_>>| tool.map(|tool| tool.to_string());
        assert!(
            shown(ubuntu.package_tool())
                .unwrap()
                .starts_with("dpkg-query ")
        );
        assert!(shown(fedora.package_tool()).unwrap().starts_with("rpm "));
        // Only Fedora is asked for the state of SELinux.
        assert_eq!(shown(ubuntu.security_tool()), None);
        assert_eq!(shown(fedora.security_tool()).unwrap(), "getenforce");
    }

    // Exercises the command that the report shows above what it printed.
    // Simulates a user who runs such a command again in sh, with patterns,
    // spaces, dollar signs and backslashes in its words.
    #[test]
    fn shows_commands_that_a_shell_reads_alike() {
        let crashes = Tool::new(COREDUMPCTL, &CRASHES);
        for tool in [DPKG_QUERY, RPM, crashes] {
            // sh prints each word that it makes of the command on a line.
            let script = format!("printf '%s\\n' {tool}");
            let words = run("/bin/sh", &["-c", &script]).unwrap();
            let words: Vec<&str> = words.lines().collect();
            let args = tool.args.iter().copied();
            assert!(words.into_iter().eq([tool.program].into_iter().chain(args)));
        }
        // A plain word needs no quotes, and the text follows on a new line.
        assert_eq!(
            crashes.above("none\n"),
            "$ coredumpctl --no-pager -r -n 5 info rappel\nnone\n"
        );
    }

    // Exercises the list of packages on Ubuntu.
    // Simulates what dpkg-query prints for an installed package, for one that
    // the user holds back, for one whose setup failed, for a removed one that
    // left its settings, and for one that is not there.
    #[test]
    fn lists_installed_packages_alone() {
        let text = "ii  systemd 259.9-0ubuntu0.1\nrc  labwc 0.9.3-1\nun  apport \n\
                    hi  mesa-vulkan-drivers 26.0.8-1\niF  nvidia-driver-595 595.1\n\
                    ii  gnome-shell 50.1-0ubuntu1.5\n";
        // The state of a package shows when it is not simply installed.
        assert_eq!(
            installed(text),
            "gnome-shell 50.1-0ubuntu1.5\nmesa-vulkan-drivers 26.0.8-1 (hi)\n\
             nvidia-driver-595 595.1 (iF)\nsystemd 259.9-0ubuntu0.1\n"
        );
    }

    // Exercises which program rappel report asks for crashes.
    // Simulates the kernel of Kubuntu and Fedora, one that hands the crashes
    // to the socket of systemd, the one of Ubuntu, and one that writes core
    // files.
    #[test]
    fn asks_the_collector_of_the_kernel() {
        // systemd-coredump gets them through a pipe or through its socket.
        let systemd = "|/usr/lib/systemd/systemd-coredump %P %u %g %s %t %c %h %d %F\n";
        assert_eq!(collector(systemd), Collector::Systemd);
        let socket = "@@/run/systemd/coredumpd/kernel\n";
        assert_eq!(collector(socket), Collector::Systemd);
        // apport gets them through a pipe too, and a name of a file is none.
        let apport = "|/usr/share/apport/apport -p%p -s%s -c%c -d%d -P%P -u%u -g%g -F%F -- %E\n";
        assert_eq!(collector(apport), Collector::Apport);
        assert_eq!(collector("core\n"), Collector::Unknown);
    }

    // Exercises the crashes that systemd-coredump keeps.
    // Simulates the output of coredumpctl, whose ids name the computer.
    #[test]
    fn leaves_out_the_ids_of_the_computer() {
        let boot = "0123456789abcdef".repeat(2);
        let text = format!(
            "  PID: 42 (rappel)\n  Boot ID: {boot}\n  Machine ID: feedface\n  \
             Storage: /var/core.rappel.1000.{boot}.42.17.zst (present)\n"
        );
        // The lines of the ids go, and so does the id in the name of the file.
        assert_eq!(
            without_ids(&text),
            "  PID: 42 (rappel)\n  \
             Storage: /var/core.rappel.1000.<id>.42.17.zst (present)\n"
        );
    }

    // Exercises the crashes that apport keeps.
    // Simulates a directory with a crash of rappel, one of another user and
    // two of other programs, and a log of five crashes: of the rappel in the
    // home, of bash with a script of two lines that names rappel, of an
    // editor of its settings, of the rappel of another user, and of a rappel
    // that the system installs. Then a log that cannot be read, and a system
    // without either.
    #[test]
    fn names_the_crashes_that_apport_has() {
        let dir = std::env::temp_dir().join(format!("rappel-apport-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for name in [
            "_home_ann_.local_bin_rappel.1000.crash",
            "_home_bob_.local_bin_rappel.1001.crash",
            "_usr_bin_xrappel.1000.crash",
            "_usr_bin_x.1000.crash",
        ] {
            fs::write(dir.join(name), "").unwrap();
        }
        let log = dir.join("apport.log");
        let crash = |id: u32, program: &str, rest: &str| {
            let start = format!("INFO: apport (pid {id}) 2027-01-01 12:00:00,123: ");
            format!(
                "{start}called for pid 4{id}, signal 6, core limit 0, dump mode 1\n\
                 {start}executable: {program} (command line \"{rest}\")\n\
                 {start}executable does not belong to a package, ignoring\n\
                 {start}wrote report /var/crash/_home_ann_.local_bin_rappel.1000.crash\n"
            )
        };
        let text = [
            crash(1, "/home/ann/.local/bin/rappel", "rappel run"),
            crash(2, "/usr/bin/bash", "bash -c rappel\\ hide\nTOKEN=x rappel"),
            crash(3, "/usr/bin/vim", "vim /home/ann/.config/rappel/config.kdl"),
            crash(4, "/home/bob/.local/bin/rappel", "rappel run"),
            crash(5, "/usr/bin/rappel", "rappel run"),
        ];
        fs::write(&log, text.concat()).unwrap();
        // The crash of rappel comes by its time alone, since the name of its
        // file holds the home.
        let ann = Path::new("/home/ann");
        let text = apport(&dir, &[&log], 1000, ann);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 5, "{text}");
        assert!(lines[0].starts_with("a crash file of 20"), "{text}");
        // Then come two lines of the log for each crash of a rappel that the
        // user may have run, and nothing of any other program.
        assert!(lines[1].contains(": called for pid 41, signal 6"), "{text}");
        assert!(lines[2].contains(": executable: /home/ann/"), "{text}");
        assert!(lines[3].contains(": called for pid 45, signal 6"), "{text}");
        assert!(
            lines[4].contains(": executable: /usr/bin/rappel "),
            "{text}"
        );
        // The short report has the file and the signals of the last five
        // crashes, without the lines that name the program.
        let short = in_short(&text);
        assert_eq!(short, format!("{}\n{}\n{}\n", lines[0], lines[1], lines[3]));
        let many: String = (1..=7).map(|id| crash(id, "/usr/bin/rappel", "")).collect();
        let short = in_short(&many);
        assert_eq!(short.lines().count(), 5, "{short}");
        assert!(short.starts_with("INFO: apport (pid 3) "), "{short}");
        // A log that cannot be read says so. A directory stands in for it,
        // since root may read every file.
        let text = apport(&dir, &[&dir], 1002, ann);
        assert!(text.starts_with("(rappel cannot read "), "{text}");
        fs::remove_dir_all(&dir).unwrap();
        // Without the directory and the log there is no crash.
        assert_eq!(
            apport(&dir, &[&log], 1000, ann),
            "(apport knows no crash of rappel)\n"
        );
    }

    // Exercises the programs that rappel report runs.
    // Simulates one that prints, one that only complains, one that fails
    // without a word, and one that the system lacks.
    #[test]
    fn says_why_a_program_gives_nothing() {
        // What a program prints counts, even when it fails.
        let sh = |script| run("/bin/sh", &["-c", script]);
        assert_eq!(sh("echo yes; exit 1"), Ok("yes\n".to_owned()));
        // Without that its complaint is the reason, or else its status.
        assert_eq!(
            sh("echo no >&2; exit 1"),
            Err("/bin/sh says: no".to_owned())
        );
        assert!(sh("exit 3").unwrap_err().contains("3"));
        // A program that is not there is named.
        assert_eq!(
            run("rappel-no-such-program", &[]),
            Err("this system has no rappel-no-such-program".to_owned())
        );
    }
}
