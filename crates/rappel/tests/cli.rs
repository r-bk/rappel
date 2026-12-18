use std::{
    fs,
    os::unix::ffi::OsStrExt,
    path::Path,
    process::{Command, Output},
};

use jiff::Timestamp;
use rappel_config::Config;

const RAPPEL: &str = env!("CARGO_BIN_EXE_rappel");
const NO_BUS: &str = concat!(
    "unix:path=",
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/no-bus"
);

fn rappel() -> Command {
    let mut command = Command::new(RAPPEL);
    command
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("CLICOLOR_FORCE")
        .env("NO_COLOR", "1")
        .env("DBUS_SESSION_BUS_ADDRESS", NO_BUS);
    command
}

// Exercises `rappel config defaults` as a user runs it.
// Simulates a user who prints the defaults to start a config file: rappel
// prints KDL that parses without a problem, and exits with success,
// without a compositor.
#[test]
fn prints_the_defaults() {
    // Run the command without a Wayland display.
    let output = rappel().args(["config", "defaults"]).output().unwrap();
    // It succeeds, prints nothing on stderr, and starts with a comment
    // that names the version of rappel.
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    let header = format!(
        "// Every setting of rappel {} with its default.",
        env!("CARGO_PKG_VERSION")
    );
    assert!(text.starts_with(&header), "{text}");
    // Without its comment and blank lines it prints the placement, the
    // opacity, the blur, the color scheme, the themes and, commented out,
    // the font group, since the font follows the desktop, in the
    // appearance group, then hide-on-focus-loss, confirm-close,
    // notify-on-bell, notify-on-status-blocked, notify-on-status-done,
    // notify-on-status-error, notify-on-command-done, mark-claude-tabs,
    // restore-tabs, resume-claude-sessions-on-start,
    // resume-claude-sessions-prompt, commented out, since it has no
    // default, resume-programs-on-start, input-method, term,
    // damage-regions, the log level, the system-monitor group and the keys
    // group.
    let settings: String = text
        .lines()
        .filter(|line| !line.is_empty() && !line.trim_start().starts_with("//"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert!(
        settings.starts_with("appearance {\n    placement {\n"),
        "{settings}"
    );
    assert!(
        settings.contains(
            "    opacity 1.0\n    blur #false\n    color-scheme \"system\"\n    theme light=\"gnome-light\" dark=\"gnome-dark\"\n\
             \x20   /-font {\n        family \"Adwaita Mono\"\n        size 11\n    }\n}\n\
             hide-on-focus-loss #false\nconfirm-close #true\nnotify-on-bell #true\nnotify-on-status-blocked #true\nnotify-on-status-done #true\nnotify-on-status-error #true\nnotify-on-command-done #false\nmark-claude-tabs #true\nrestore-tabs #true\nresume-claude-sessions-on-start #false\n/-resume-claude-sessions-prompt \"continue\"\nresume-programs-on-start #false\ninput-method \"auto\"\nterm \"auto\"\ndamage-regions #true\nlog-level \"warn\"\nsystem-monitor {\n    enabled #true\n    show #false\n"
        ),
        "{settings}"
    );
    assert!(settings.ends_with(" }\n}\n"), "{settings}");
    // The text parses as KDL, and every node in it is a setting that the
    // file takes.
    let config = Config::parse(text.as_bytes());
    let root = config.root();
    let appearance = root.group("appearance");
    let placement = appearance.group("placement");
    for key in ["edge", "monitor", "width", "height", "align", "gap"] {
        assert!(placement.setting(key).is_some(), "{key}");
    }
    assert!(appearance.setting("opacity").is_some());
    assert!(appearance.setting("blur").is_some());
    assert!(appearance.setting("color-scheme").is_some());
    assert!(root.setting("hide-on-focus-loss").is_some());
    assert!(root.setting("confirm-close").is_some());
    assert!(root.setting("notify-on-bell").is_some());
    assert!(root.setting("notify-on-status-blocked").is_some());
    assert!(root.setting("notify-on-status-done").is_some());
    assert!(root.setting("notify-on-status-error").is_some());
    assert!(root.setting("notify-on-command-done").is_some());
    assert!(root.setting("mark-claude-tabs").is_some());
    assert!(root.setting("restore-tabs").is_some());
    assert!(root.setting("resume-claude-sessions-on-start").is_some());
    assert!(root.setting("resume-programs-on-start").is_some());
    assert!(root.setting("input-method").is_some());
    assert!(root.setting("term").is_some());
    assert!(root.setting("damage-regions").is_some());
    assert!(root.setting("log-level").is_some());
    let monitor = root.group("system-monitor");
    for key in [
        "enabled",
        "show",
        "per-core",
        "interval",
        "history",
        "sample-while-hidden",
        "compact",
        "theme",
        "warning",
        "critical",
        "side",
    ] {
        assert!(monitor.setting(key).is_some(), "{key}");
    }
    assert_eq!(monitor.nodes("cards").len(), 1);
    assert!(!root.group("keys").nodes("bind").is_empty());
    let theme = appearance.group("theme");
    for key in ["light", "dark"] {
        assert!(theme.setting(key).is_some(), "{key}");
    }
    assert_eq!(config.problems(), vec![]);
}

// Exercises `rappel version` as a user runs it.
// Simulates a script that compares the installed version with another:
// rappel prints the version alone and exits with success, without a
// compositor and without a running rappel.
#[test]
fn prints_the_version() {
    // Run the command without a Wayland display and without a bus.
    let output = rappel().arg("version").output().unwrap();
    // It succeeds, prints nothing on stderr, and prints one line.
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text, format!("{}\n", env!("CARGO_PKG_VERSION")));
}

// Exercises the options that print the version, as a user types them.
// Simulates a user who asks for the version as other programs take it:
// rappel prints its name and version and exits with success.
#[test]
fn prints_the_name_and_version() {
    for version in ["-V", "--version"] {
        // Run rappel with the option alone.
        let output = rappel().arg(version).output().unwrap();
        // It succeeds, prints nothing on stderr, and prints one line.
        assert!(output.status.success(), "{version} {output:?}");
        assert!(output.stderr.is_empty(), "{version} {output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text, format!("rappel {}\n", env!("CARGO_PKG_VERSION")));
    }
}

// Exercises the help and the version that clap prints, and a completion
// script, to an output that takes nothing.
// Simulates rappel --help, rappel --version, rappel version and rappel
// completions bash with stdout on /dev/full: rappel prints one line that
// names the failed write and its cause, and exits with failure.
#[test]
fn fails_when_it_cannot_print_the_help() {
    let commands: [&[&str]; 4] = [
        &["--help"],
        &["--version"],
        &["version"],
        &["completions", "bash"],
    ];
    for args in commands {
        // Run rappel with stdout on a device whose writes all fail.
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let output = rappel().args(args).stdout(full).output().unwrap();
        // It fails and names the write, with the error of the device after
        // it, on one line.
        assert_eq!(output.status.code(), Some(1), "{args:?} {output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(
            text.starts_with("rappel: rappel cannot write to its standard output: "),
            "{args:?} {text}"
        );
        assert_eq!(text.lines().count(), 1, "{args:?} {text}");
    }
}

// Exercises `rappel completions` as a user runs it.
// Simulates a user who saves the script of each shell, without a
// compositor and without a bus: rappel prints a script that completes the
// command rappel and exits with success.
#[test]
fn prints_the_completion_scripts() {
    let shells = [
        ("bash", "complete -F _rappel "),
        ("elvish", "edit:completion:arg-completer[rappel]"),
        ("fish", "complete -c rappel "),
        ("powershell", "-CommandName 'rappel'"),
        ("zsh", "#compdef rappel\n"),
    ];
    for (shell, line) in shells {
        // Run the command without a Wayland display and without a bus.
        let output = rappel().args(["completions", shell]).output().unwrap();
        // It succeeds, prints nothing on stderr, and prints a script that
        // registers rappel with the shell.
        assert!(output.status.success(), "{shell} {output:?}");
        assert!(output.stderr.is_empty(), "{shell} {output:?}");
        let script = String::from_utf8(output.stdout).unwrap();
        assert!(script.contains(line), "{shell}: {script}");
    }
}

// Exercises `rappel info` as a user runs it.
// Simulates a user who asks which build of rappel is installed: rappel
// prints its version, its commit and its build time as seconds and as a
// date, and exits with success, without a compositor and without a running
// rappel.
#[test]
fn prints_the_build_info() {
    // Run the command without a Wayland display and without a bus.
    let output = rappel().arg("info").output().unwrap();
    // It succeeds and prints nothing on stderr.
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.ends_with('\n'), "{text}");
    let lines: Vec<&str> = text.lines().collect();
    // The version comes first.
    assert_eq!(lines[0], format!("rappel {}", env!("CARGO_PKG_VERSION")));
    // The commit follows in rappel's git tree.
    let git = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.git");
    let rest = match git.exists() {
        true => {
            assert!(lines[1].starts_with("commit "), "{text}");
            &lines[2..]
        }
        false => &lines[1..],
    };
    // The build time ends the text, as seconds and as a date with the
    // offset of its zone, such as 2026-12-18 14:05:12 +02:00, which names
    // the same moment.
    let [built, date] = rest else {
        panic!("{text}");
    };
    let built = built.strip_prefix("built ").unwrap_or_default();
    let date = date.strip_prefix("date ").unwrap_or_default();
    let at = Timestamp::strptime("%Y-%m-%d %H:%M:%S %:z", date)
        .unwrap_or_else(|error| panic!("{error}: {text}"));
    assert_eq!(at.as_second().to_string(), built, "{text}");
}

// Exercises the log level of config.kdl.
// Simulates window mode without a compositor, started with a file that
// raises the level to info, with one that lowers it to error, and with the
// second one again while RAPPEL_LOG is set, and with the first one while
// RAPPEL_LOG does not parse: the line that names the file shows at info,
// the warning about the compositor hides at error, and RAPPEL_LOG wins over
// the file, falling back to warn when it does not parse, as before.
#[test]
fn follows_the_log_level_of_the_config_file() {
    let stderr = |name: &str, variable: Option<&str>| {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        let mut command = rappel();
        command
            .args(["run", "--window", "--config", &path])
            .env_remove("RAPPEL_LOG");
        if let Some(variable) = variable {
            command.env("RAPPEL_LOG", variable);
        }
        let output = command.output().unwrap();
        assert!(!output.status.success(), "{output:?}");
        String::from_utf8(output.stderr).unwrap()
    };
    let read = "rappel reads its settings from the file that --config names";
    let warned = |text: &str| {
        text.lines()
            .any(|line| line.contains(" WARN ") && line.contains("Wayland compositor"))
    };
    // At info, rappel names the file that it read, and warns that it finds
    // no compositor.
    let text = stderr("info.kdl", None);
    assert!(text.contains(read), "{text}");
    assert!(warned(&text), "{text}");
    // At error, neither line shows, and the error still ends rappel.
    let text = stderr("quiet.kdl", None);
    assert!(!text.contains(read), "{text}");
    assert!(!warned(&text), "{text}");
    assert!(text.starts_with("rappel: "), "{text}");
    // RAPPEL_LOG wins over the file.
    let text = stderr("quiet.kdl", Some("info"));
    assert!(text.contains(read), "{text}");
    // A RAPPEL_LOG that does not parse wins too, with warn.
    let text = stderr("info.kdl", Some("rappel=loud"));
    assert!(!text.contains(read), "{text}");
    assert!(warned(&text), "{text}");
}

// Exercises `rappel config` without its command.
// Simulates a user who leaves out defaults: rappel prints the help of
// config, which lists defaults, on stderr, and exits with the status of a
// mistake.
#[test]
fn rejects_config_without_a_command() {
    // Run the command without its subcommand.
    let output = rappel().arg("config").output().unwrap();
    // It fails with status 2 and prints the help of config.
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("Usage: rappel config <COMMAND>"), "{text}");
    assert!(text.contains("defaults"), "{text}");
}

// Exercises `rappel --help` as a user types it.
// Simulates a user who asks how to call rappel: rappel prints the help on
// stdout, with a line for each command, and exits with success, without a
// compositor and without a running rappel.
#[test]
fn prints_the_help() {
    for help in ["-h", "--help"] {
        // Run rappel with the option alone.
        let output = rappel().arg(help).output().unwrap();
        // It succeeds, prints nothing on stderr, and prints the help.
        assert!(output.status.success(), "{help} {output:?}");
        assert!(output.stderr.is_empty(), "{help} {output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("Usage: rappel <COMMAND>\n"), "{text}");
        assert!(text.contains("\n  toggle "), "{text}");
    }
}

// Exercises rappel without a command.
// Simulates a user who types rappel alone: rappel prints the help on
// stderr, as for a mistake, exits with status 2, and talks to no running
// rappel.
#[test]
fn asks_for_a_command() {
    // Run rappel alone.
    let output = rappel().output().unwrap();
    // It fails with status 2, and prints the help on stderr.
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(text.contains("Usage: rappel <COMMAND>\n"), "{text}");
    assert!(text.contains("\n  run "), "{text}");
    assert!(!text.contains("session bus"), "{text}");
}

// Exercises a misspelled option as a user types it.
// Simulates rappel --tabs: rappel prints clap's error, which names the
// option, and the usage, without a log line, and exits with status 2.
#[test]
fn names_a_wrong_option() {
    // Run rappel with an option that it does not have.
    let output = rappel().arg("--tabs").output().unwrap();
    // It fails, and its first line names the option.
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(
        text.starts_with("error: unexpected argument '--tabs' found\n"),
        "{text}"
    );
    assert!(text.contains("Usage: rappel "), "{text}");
}

// Exercises --config naming a file that does not exist.
// Simulates a mistyped path in window mode, which reads its settings at
// once: rappel names the path as clap names a wrong value, prints the
// usage and exits with status 2, before it connects to a compositor.
#[test]
fn rejects_a_missing_config_file() {
    // Name a file that the fixtures do not have.
    let missing = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/missing.kdl");
    let output = rappel()
        .args(["run", "--window", "--config", missing])
        .output()
        .unwrap();
    // It fails, names the path in its first line, and prints the usage.
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let line = format!("error: invalid value '{missing}' for '--config <PATH>': no such file\n");
    assert!(text.starts_with(&line), "{text}");
    assert!(text.contains("Usage: rappel run "), "{text}");
}

// Exercises --config naming a file that exists but cannot be read.
// Simulates a directory given in place of a file in window mode: rappel
// names the error and exits with failure, without the usage, since the
// command line is right.
#[test]
fn rejects_a_config_file_that_cannot_be_read() {
    // Name the fixtures directory.
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");
    let output = rappel()
        .args(["run", "--window", "--config", dir])
        .output()
        .unwrap();
    // It fails with the error of rappel-config, and without the usage.
    assert!(!output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(
        text.contains("rappel: the config file cannot be read"),
        "{text}"
    );
    assert!(!text.contains("Usage:"), "{text}");
}

// Exercises the commands that reach the running rappel over the session
// bus.
// Simulates a session without a bus that rappel can reach: rappel run,
// with and without a config file, rappel show, rappel toggle, rappel quit
// and rappel restart each name the error and exit with failure, without
// the usage, and without reading the config file that does not exist. The
// commands other than run print that line alone, with the reason of the
// bus after the error.
#[test]
fn needs_the_session_bus() {
    let missing = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/missing.kdl");
    let commands: [&[&str]; 6] = [
        &["run", "--config", missing],
        &["run"],
        &["show"],
        &["toggle"],
        &["quit"],
        &["restart"],
    ];
    for args in commands {
        // Run the command with a bus address that leads nowhere.
        let output = rappel().args(args).output().unwrap();
        // It fails, names the error, and prints no usage.
        assert!(!output.status.success(), "{args:?} {output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(
            text.contains("rappel: rappel cannot connect to the session bus"),
            "{args:?} {text}"
        );
        assert!(!text.contains("Usage:"), "{args:?} {text}");
        // A command other than run logs nothing: it prints one line, which
        // carries the reason of the bus after the error.
        if args[0] != "run" {
            assert_eq!(text.lines().count(), 1, "{args:?} {text}");
            assert!(
                text.starts_with("rappel: rappel cannot connect to the session bus: "),
                "{args:?} {text}"
            );
        }
    }
}

// Exercises an activation token that is not UTF-8.
// Simulates a launcher that hands rappel show a token of invalid bytes, in
// a session without a bus: rappel names the variable, drops the token, and
// goes on to the call, which fails on the bus.
#[test]
fn drops_a_token_that_is_not_utf8() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    // Run rappel show with a token of bytes that are not UTF-8.
    let output = rappel()
        .arg("show")
        .env("XDG_ACTIVATION_TOKEN", OsString::from_vec(vec![b't', 0xff]))
        .env_remove("DESKTOP_STARTUP_ID")
        .output()
        .unwrap();
    assert!(!output.status.success(), "{output:?}");
    // The first line names the variable, and the second is the error of
    // the bus.
    let text = String::from_utf8(output.stderr).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("rappel: XDG_ACTIVATION_TOKEN is not UTF-8, so rappel drops the activation token")
    );
    assert!(
        lines.next().is_some_and(
            |line| line.starts_with("rappel: rappel cannot connect to the session bus: ")
        ),
        "{text}"
    );
    assert_eq!(lines.next(), None, "{text}");
}

// Exercises `rappel resume-program <file>`, which a restored tab types to
// resume the program that ran in it.
// Simulates the file of a program whose directory came from its report:
// rappel removes the file, enters the directory, sets PWD to it and runs
// the command in its own place, each element one argument. Then files
// that are gone or cut short, and files that name a directory from the
// report or a program that is gone: rappel names the error in one line and
// exits with failure. A gone directory that came from the process is no
// reason to fail.
#[test]
fn resumes_a_program_from_its_file() {
    // A scratch directory holds the file and the directory of the program.
    let scratch = std::env::temp_dir().join(format!("rappel-cli-resume-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let dir = scratch.join("project");
    fs::create_dir_all(&dir).unwrap();
    let (dir, gone) = (dir.canonicalize().unwrap(), scratch.join("gone"));
    let file = scratch.join("resume-x");
    let write = |parts: &[&[u8]]| fs::write(&file, parts.join(&0)).unwrap();
    let resume = || {
        rappel()
            .arg("resume-program")
            .arg(&file)
            .env_remove("OSC7577_TOKEN")
            .env("PWD", "/")
            .output()
            .unwrap()
    };
    let printed = |output: Output| {
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let failed = |output: Output, start: &str| {
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        let text = String::from_utf8(output.stderr).unwrap();
        assert!(text.starts_with(start), "{text}");
        assert_eq!(text.lines().count(), 1, "{text}");
    };
    let at = dir.as_os_str().as_bytes();
    // Each element reaches the program as one argument, the empty one too,
    // and rappel removes the file.
    write(&[at, b"1", b"printf", b"[%s]", b"a b", b""]);
    assert_eq!(printed(resume()), "[a b][]");
    assert!(!file.exists());
    // The program runs in the directory, and PWD names it.
    let wanted = format!("{}\n", dir.display());
    write(&[at, b"1", b"pwd", b"-P"]);
    assert_eq!(printed(resume()), wanted);
    write(&[at, b"1", b"printenv", b"PWD"]);
    assert_eq!(printed(resume()), wanted);
    // A file that is gone.
    failed(resume(), "rappel: rappel cannot read ");
    // A file cut before its command, which rappel removes all the same.
    write(&[at, b"1"]);
    failed(resume(), &format!("rappel: {file:?} holds no command"));
    assert!(!file.exists());
    // A directory from the report that is gone.
    let missing = gone.as_os_str().as_bytes();
    write(&[missing, b"1", b"true"]);
    failed(resume(), "rappel: rappel cannot enter ");
    // A gone directory that came from the process.
    write(&[missing, b"0", b"true"]);
    assert_eq!(printed(resume()), "");
    // A program that is gone.
    write(&[at, b"0", b"rappel-no-such-program"]);
    failed(
        resume(),
        "rappel: rappel cannot run rappel-no-such-program: ",
    );
    fs::remove_dir_all(scratch).unwrap();
}
