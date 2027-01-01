use std::{
    fs,
    io::Read,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Output},
};

use flate2::read::GzDecoder;
use jiff::Timestamp;
use rappel_config::Config;
use tar::Archive;

const RAPPEL: &str = env!("CARGO_BIN_EXE_rappel");
const NO_BUS: &str = concat!(
    "unix:path=",
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/no-bus"
);

const UNIT: &str = "app-io.rbk.rappel.service";
// An install reloads the user manager before it writes a file, to see that
// it answers, and again after the last one.
const RELOADS: &str = "--user daemon-reload\n--user daemon-reload\n";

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
    // the user's own themes, since the user has none, and the font group,
    // since the font follows the desktop, in the appearance group, then hide-on-focus-loss, confirm-close,
    // notify-on-bell, notify-on-status-blocked, notify-on-status-done,
    // notify-on-status-error, notify-on-command-done, mark-claude-tabs,
    // restore-tabs, resume-claude-sessions-on-start,
    // resume-claude-sessions-prompt, commented out, since it has no
    // default, resume-programs-on-start, input-method, term,
    // shell-integration, damage-regions, the log level, the
    // system-monitor group and the keys group.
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
             \x20   /-themes {\n        theme \"my-nord\" {\n            based-on \"nord\"\n            bright-black \"#7b88a1\"\n        }\n    }\n\
             \x20   /-font {\n        family \"Ubuntu Sans Mono\"\n        size 13\n    }\n}\n\
             hide-on-focus-loss #false\nconfirm-close #true\nnotify-on-bell #true\nnotify-on-status-blocked #true\nnotify-on-status-done #true\nnotify-on-status-error #true\nnotify-on-command-done #false\nmark-claude-tabs #true\nrestore-tabs #true\nresume-claude-sessions-on-start #false\n/-resume-claude-sessions-prompt \"continue\"\nresume-programs-on-start #false\ninput-method \"auto\"\nterm \"auto\"\nshell-integration #true\ndamage-regions #true\nlog-level \"warn\"\nsystem-monitor {\n    enabled #false\n    show #true\n"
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
    assert!(root.setting("shell-integration").is_some());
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

// Exercises `rappel config theme` as a user runs it.
// Simulates a user without a config file who prints a built-in theme, one
// who prints a theme of their own over a built-in one, one who puts the
// text into the group themes of the file, and ones who name a theme that
// nobody has, whose file does not parse, and whose file is a directory.
#[test]
fn prints_a_theme() {
    let scratch = std::env::temp_dir().join(format!("rappel-cli-theme-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let file = scratch.join("rappel").join("config.kdl");
    let theme = |name: &str| {
        rappel()
            .env("XDG_CONFIG_HOME", &scratch)
            .args(["config", "theme", name])
            .output()
            .unwrap()
    };
    // Without a file the built-in theme is printed with its 18 colors and
    // without the groups around it, and nothing on stderr.
    let output = theme("nord");
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let nord = String::from_utf8(output.stdout).unwrap();
    assert!(
        nord.starts_with(
            "theme \"nord\" {\n    background \"#2e3440\"\n    foreground \"#d8dee9\"\n    black \"#3b4252\"\n"
        ),
        "{nord}"
    );
    assert!(
        nord.ends_with("    bright-white \"#eceff4\"\n}\n"),
        "{nord}"
    );
    assert_eq!(nord.matches('#').count(), 18, "{nord}");
    // A theme of the user's own is printed with the colors of its base
    // filled in.
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let own =
        "appearance {\n    themes { theme \"deep-sea\" based-on=\"nord\" red=\"#FF5C72\" }\n}\n";
    fs::write(&file, own).unwrap();
    let output = theme("deep-sea");
    assert!(output.status.success(), "{output:?}");
    let sea = nord
        .replace("theme \"nord\"", "theme \"deep-sea\"")
        .replace("    red \"#bf616a\"", "    red \"#ff5c72\"");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), sea);
    // With the text in the group themes and one color changed, rappel finds
    // the theme in the file.
    let changed = nord.replace("#2e3440", "#000000");
    let own = format!("appearance {{\n    themes {{\n{changed}    }}\n}}\n");
    fs::write(&file, own).unwrap();
    let output = theme("nord");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), changed);
    // A name that nobody has fails, and the message holds the name and the
    // command that lists the themes.
    let output = theme("sea");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        error,
        "rappel: rappel has no theme \"sea\"; run `rappel config themes` to list the ones it has\n"
    );
    // A file that does not parse fails, with the place of the mistake.
    fs::write(&file, "appearance {\n    opacity \n").unwrap();
    let output = theme("nord");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    let start = format!("rappel: {file:?} does not parse, at 1:");
    assert!(error.starts_with(&start), "{error}");
    // So does one that cannot be read, with the cause.
    fs::remove_file(&file).unwrap();
    fs::create_dir(&file).unwrap();
    let output = theme("nord");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    let start = format!("rappel: rappel cannot read {file:?}: ");
    assert!(error.starts_with(&start), "{error}");
    fs::remove_dir_all(&scratch).unwrap();
}

// Exercises `rappel config themes` as a user runs it.
// Simulates a user without a config file, one with three themes of their
// own, of which one has the name of a built-in theme and one a line break
// in its name, and one whose file does not parse.
#[test]
fn lists_the_themes() {
    let scratch = std::env::temp_dir().join(format!("rappel-cli-themes-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let file = scratch.join("rappel").join("config.kdl");
    let themes = || {
        rappel()
            .env("XDG_CONFIG_HOME", &scratch)
            .args(["config", "themes"])
            .output()
            .unwrap()
    };
    // Without a file the built-in themes are listed in the order of their
    // names, and nothing on stderr.
    let output = themes();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.ends_with('\n'), "{text}");
    let built_in: Vec<&str> = text.lines().collect();
    assert!(built_in.is_sorted(), "{text}");
    for name in ["gnome-dark", "gnome-light", "nord"] {
        assert!(built_in.contains(&name), "{name}");
    }
    // The user's own themes are listed among them. The one with the name
    // of a built-in theme comes once, and the one with a line break in its
    // name is left out.
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let own = "appearance {\n    themes {\n        theme \"my-nord\" based-on=\"nord\"\n        theme \"two\\nlines\" based-on=\"nord\"\n        theme \"nord\" red=\"#ff5c72\"\n    }\n}\n";
    fs::write(&file, own).unwrap();
    let output = themes();
    assert!(output.status.success(), "{output:?}");
    let mut wanted = built_in.clone();
    wanted.push("my-nord");
    wanted.sort_unstable();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(text.lines().collect::<Vec<_>>(), wanted);
    // A file that does not parse fails, with the place of the mistake.
    fs::write(&file, "appearance {\n    opacity \n").unwrap();
    let output = themes();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let error = String::from_utf8(output.stderr).unwrap();
    let start = format!("rappel: {file:?} does not parse, at 1:");
    assert!(error.starts_with(&start), "{error}");
    fs::remove_dir_all(&scratch).unwrap();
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

// The home of a scratch user, with stubs of gnome-shell and systemctl as
// the only programs in PATH. The stub of systemctl appends its arguments
// to a log, answers that the unit is not active, and fails the command
// that STUB_FAIL names.
struct Scratch {
    dir: PathBuf,
    home: PathBuf,
    log: PathBuf,
}

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}"));
        let _ = fs::remove_dir_all(&dir);
        let stubs = dir.join("stubs");
        fs::create_dir_all(&stubs).unwrap();
        let stub = |name: &str, text: &str| {
            let path = stubs.join(name);
            fs::write(&path, text).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        stub("gnome-shell", "#!/bin/sh\necho 'GNOME Shell 51.0'\n");
        stub(
            "systemctl",
            "#!/bin/sh\n\
             echo \"$*\" >> \"$STUB_LOG\"\n\
             case \" $* \" in\n\
             *\" $STUB_FAIL \"*) exit 1 ;;\n\
             *\" is-active \"*) [ -e \"$STUB_ACTIVE\" ] || exit 3 ;;\n\
             esac\n",
        );
        stub("claude", "#!/bin/sh\n");
        Scratch {
            home: dir.join("home"),
            log: dir.join("systemctl.log"),
            dir,
        }
    }

    fn run(&self, program: &Path, args: &[&str], fail: &str) -> Output {
        self.command(program, args, fail).output().unwrap()
    }

    fn command(&self, program: &Path, args: &[&str], fail: &str) -> Command {
        let mut command = Command::new(program);
        command
            .args(args)
            .env_clear()
            .env("PATH", self.dir.join("stubs"))
            .env("HOME", &self.home)
            .env("XDG_RUNTIME_DIR", self.dir.join("run"))
            .env("XDG_CACHE_HOME", self.dir.join("cache"))
            .env("DBUS_SESSION_BUS_ADDRESS", NO_BUS)
            .env("STUB_LOG", &self.log)
            .env("STUB_FAIL", fail)
            .env("STUB_ACTIVE", self.dir.join("active"));
        command
    }

    fn data(&self) -> PathBuf {
        self.home.join(".local/share")
    }

    fn binary(&self) -> PathBuf {
        self.home.join(".local/bin/rappel")
    }

    fn config(&self) -> PathBuf {
        self.home.join(".config/rappel")
    }

    fn settings(&self) -> PathBuf {
        self.home.join(".claude/settings.json")
    }

    fn calls(&self) -> String {
        let log = fs::read_to_string(&self.log).unwrap_or_default();
        let _ = fs::remove_file(&self.log);
        log
    }
}

fn files_of(report: &Path) -> Vec<(String, String)> {
    let mut archive = Archive::new(GzDecoder::new(fs::File::open(report).unwrap()));
    let entries = archive.entries().unwrap();
    entries
        .map(|entry| {
            let mut entry = entry.unwrap();
            let path = entry.path().unwrap().into_owned();
            let mut text = String::new();
            entry.read_to_string(&mut text).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            (name.to_owned(), text)
        })
        .collect()
}

// Exercises rappel report as a script runs it, without a terminal.
// Simulates a user with a mistake in config.kdl, whose log names the home,
// and whose kernel log is not for them: rappel writes the report into the
// current directory and asks nothing.
// Then the same user names a file, twice.
#[test]
fn writes_a_report_about_a_problem() {
    let scratch = Scratch::new("report");
    let here = scratch.dir.join("here");
    fs::create_dir_all(&here).unwrap();
    fs::create_dir_all(scratch.config()).unwrap();
    fs::write(scratch.config().join("config.kdl"), "opactiy 1\n").unwrap();
    // The log of the unit holds a path in the home and an escape sequence,
    // and the log of the kernel comes empty, as for a user who may not read
    // it.
    let journalctl = scratch.dir.join("stubs/journalctl");
    fs::write(
        &journalctl,
        "#!/bin/sh\n\
         case \" $* \" in\n\
         *\" --user \"*) printf 'reads %s/x \\033[2J\\n' \"$HOME\" ;;\n\
         esac\n",
    )
    .unwrap();
    fs::set_permissions(&journalctl, fs::Permissions::from_mode(0o755)).unwrap();
    let report = |args: &[&str]| {
        let args: Vec<&str> = ["report"].iter().chain(args).copied().collect();
        scratch
            .command(Path::new(RAPPEL), &args, "")
            .current_dir(&here)
            .env("XDG_CONFIG_HOME", scratch.home.join(".config"))
            .env("SECRET_TOKEN", "hunter2")
            .output()
            .unwrap()
    };
    let output = report(&["-m", "It hangs."]);
    assert!(output.status.success(), "{output:?}");
    let said = String::from_utf8(output.stdout).unwrap();
    // It names the mistake, and the one file that it wrote.
    assert!(said.contains("config.kdl:1:1: "), "{said}");
    let written: Vec<PathBuf> = fs::read_dir(&here)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    let [written] = written.as_slice() else {
        panic!("{written:?}");
    };
    assert!(said.contains(written.to_str().unwrap()), "{said}");
    let name = written.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("rappel-report-2"), "{name}");
    assert!(name.ends_with(".tar.gz"), "{name}");
    // The description comes first, then every other file.
    let files = files_of(written);
    let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "description.txt",
            "rappel.txt",
            "config.kdl",
            "system.txt",
            "screen.txt",
            "gpu.txt",
            "process.txt",
            "log.txt",
            "crashes.txt",
            "kernel.txt"
        ]
    );
    let text = |name: &str| {
        let found = files.iter().find(|(file, _)| file == name);
        found.unwrap().1.as_str()
    };
    assert_eq!(text("description.txt"), "It hangs.\n");
    assert_eq!(text("config.kdl"), "opactiy 1\n");
    assert!(text("rappel.txt").contains(env!("CARGO_PKG_VERSION")));
    // The home reads as a tilde, and the escape sequence as text. Each log
    // has the command above it that printed it.
    let (command, log) = text("log.txt").split_once('\n').unwrap();
    assert!(
        command.starts_with("$ journalctl --user -u app-io.rbk.rappel.service "),
        "{command}"
    );
    assert_eq!(log, "reads ~/x \\u{1b}[2J\n");
    let (command, log) = text("kernel.txt").split_once('\n').unwrap();
    assert!(command.starts_with("$ journalctl -k "), "{command}");
    assert_eq!(
        log,
        "(this user cannot read the log of the kernel: journalctl prints nothing)\n"
    );
    // So has each section of another program.
    for (name, section) in [
        (
            "rappel.txt",
            "== app-io.rbk.rappel.service\n$ systemctl --user show app-io.rbk.rappel.service ",
        ),
        ("system.txt", "== portals\n$ systemctl --user list-units "),
        ("system.txt", " 'xdg-desktop-portal*'\n"),
        ("system.txt", "== fonts\n$ fc-match monospace\n"),
    ] {
        assert!(text(name).contains(section), "{section}: {}", text(name));
    }
    assert!(text("screen.txt").contains("Wayland compositor"));
    // No file holds the home or a variable that rappel does not know.
    for (name, text) in &files {
        assert!(!text.contains(scratch.home.to_str().unwrap()), "{name}");
        assert!(!text.contains("hunter2"), "{name}: {text}");
    }
    // A file that the user names goes exactly there, and a second report
    // leaves it alone and fails before it collects anything.
    let output = report(&["mine.tar.gz"]);
    assert!(output.status.success(), "{output:?}");
    let mine = here.join("mine.tar.gz");
    let before = fs::read(&mine).unwrap();
    let output = report(&["mine.tar.gz"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("\"mine.tar.gz\" exists, and rappel replaces no file"),
        "{stderr}"
    );
    assert_eq!(fs::read(&mine).unwrap(), before);
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel report --short, whose text goes into a public issue.
// Simulates a user with a setting of their own and a mistake in
// config.kdl, and with a log that says more than an issue needs.
#[test]
fn prints_a_short_report_for_an_issue() {
    let scratch = Scratch::new("short-report");
    let here = scratch.dir.join("here");
    fs::create_dir_all(&here).unwrap();
    fs::create_dir_all(scratch.config()).unwrap();
    let config = "opactiy 1\n// my note\n";
    fs::write(scratch.config().join("config.kdl"), config).unwrap();
    // Both logs, of rappel and of the kernel, hold a line about the GPU.
    let journalctl = scratch.dir.join("stubs/journalctl");
    fs::write(&journalctl, "#!/bin/sh\necho 'gpu: a line of the log'\n").unwrap();
    fs::set_permissions(&journalctl, fs::Permissions::from_mode(0o755)).unwrap();
    let output = scratch
        .command(Path::new(RAPPEL), &["report", "--short"], "")
        .current_dir(&here)
        .env("XDG_CONFIG_HOME", scratch.home.join(".config"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let said = String::from_utf8(output.stdout).unwrap();
    // It names the version, the mistake and every section, in order.
    assert!(said.contains(env!("CARGO_PKG_VERSION")), "{said}");
    assert!(said.contains("config.kdl:1:1: "), "{said}");
    let sections: Vec<&str> = said
        .lines()
        .filter_map(|line| line.strip_prefix("== "))
        .filter(|section| !["SELinux", "/proc/driver/nvidia/version"].contains(section))
        .collect();
    assert_eq!(
        sections,
        [
            "app-io.rbk.rappel.service",
            "known problems",
            "session",
            "kernel",
            "desktops",
            "packages",
            "GPUs",
            "monitors",
            "crashes"
        ]
    );
    // It names no command that rappel ran, holds no log, no setting and no
    // home, and leaves no file.
    assert!(!said.lines().any(|line| line.starts_with("$ ")), "{said}");
    for private in [
        "a line of the log",
        "my note",
        scratch.home.to_str().unwrap(),
    ] {
        assert!(!said.contains(private), "{private}: {said}");
    }
    assert_eq!(fs::read_dir(&here).unwrap().count(), 0);
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel install over the copy of a newer rappel.
// Simulates an older release installed unattended over a newer one:
// without --allow-downgrade rappel names both versions, exits with
// failure, and leaves the copy and the rest of the home as they were;
// with --allow-downgrade it replaces the copy.
#[test]
fn refuses_to_replace_a_newer_rappel_unless_allowed() {
    let scratch = Scratch::new("install-newer");
    // Put a newer rappel where rappel install puts its copy.
    let newer = "#!/bin/sh\n[ \"$1\" = version ] && echo 999.0.0\n";
    fs::create_dir_all(scratch.binary().parent().unwrap()).unwrap();
    fs::write(scratch.binary(), newer).unwrap();
    fs::set_permissions(scratch.binary(), fs::Permissions::from_mode(0o755)).unwrap();
    // Without --allow-downgrade the install stops before it writes or runs
    // anything.
    let output = scratch.run(Path::new(RAPPEL), &["install", "--unattended"], "");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    let wanted = format!(
        "rappel: the installed rappel 999.0.0 is newer than this rappel {}; \
         run `rappel install --allow-downgrade` to replace it",
        env!("CARGO_PKG_VERSION")
    );
    assert!(stderr.lines().any(|line| line == wanted), "{stderr}");
    assert_eq!(fs::read_to_string(scratch.binary()).unwrap(), newer);
    assert!(!scratch.data().exists());
    assert_eq!(scratch.calls(), "");
    // With --allow-downgrade the install replaces the copy.
    let output = scratch.run(
        Path::new(RAPPEL),
        &["install", "--allow-downgrade", "--unattended"],
        "start",
    );
    assert!(output.status.success(), "{output:?}");
    assert_ne!(fs::read(scratch.binary()).unwrap(), newer.as_bytes());
    assert!(scratch.data().join("systemd/user").join(UNIT).is_file());
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel install on a system that rappel does not support.
// Simulates a system without gnome-shell, kwin_wayland and budgie-desktop,
// as a PATH without them gives: rappel names what is missing and exits with
// failure, and it writes no file and runs no systemctl.
#[test]
fn refuses_an_unsupported_system_and_writes_nothing() {
    let scratch = Scratch::new("install-refused");
    fs::remove_file(scratch.dir.join("stubs/gnome-shell")).unwrap();
    let output = scratch.run(Path::new(RAPPEL), &["install"], "");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let wanted = "rappel: rappel does not support this system, which lacks \
                  GNOME Shell 50 or newer (found no gnome-shell) or \
                  KDE Plasma 6.6 or newer (found no kwin_wayland) or \
                  Budgie 10.10 or newer (found no budgie-desktop)";
    assert!(text.lines().any(|line| line == wanted), "{text}");
    assert!(!scratch.home.join(".local").exists());
    assert_eq!(scratch.calls(), "");
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel install on KDE Plasma.
// Simulates a system with Plasma alone, whose kwin_wayland prints its
// version as KWin does: an older one is refused in a session of Plasma,
// and one that rappel supports installs unattended.
#[test]
fn installs_on_plasma() {
    let scratch = Scratch::new("install-plasma");
    let stubs = scratch.dir.join("stubs");
    // Turn the stub of gnome-shell into one of kwin_wayland.
    fs::rename(stubs.join("gnome-shell"), stubs.join("kwin_wayland")).unwrap();
    let kwin = |version: &str| {
        let text = format!("#!/bin/sh\necho 'kwin {version}'\n");
        fs::write(stubs.join("kwin_wayland"), text).unwrap();
    };
    // An older Plasma is named with its version, and nothing is written.
    kwin("6.5.5");
    let output = scratch
        .command(Path::new(RAPPEL), &["install"], "")
        .env("XDG_CURRENT_DESKTOP", "KDE")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let wanted = "rappel: rappel does not support this system, which lacks \
                  KDE Plasma 6.6 or newer (found 6.5.5)";
    assert!(text.lines().any(|line| line == wanted), "{text}");
    assert!(!scratch.home.join(".local").exists());
    // The Plasma of Kubuntu 26.04 gets the binary and its unit.
    kwin("6.6.7");
    let output = scratch.run(Path::new(RAPPEL), &["install", "--unattended"], "");
    assert!(output.status.success(), "{output:?}");
    assert!(scratch.binary().is_file());
    assert!(scratch.data().join("systemd/user").join(UNIT).is_file());
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises the shortcut that rappel install adds to Budgie and rappel
// uninstall removes.
// Simulates a system with GNOME and Budgie, whose gsettings keeps the list
// of custom shortcuts in a file: an install from a session of GNOME and one
// from a session of Budgie, an uninstall that only lists what it would do,
// one whose change of the settings fails, and one that works; then an
// install where the user has F12 on a shortcut of their own.
#[test]
fn adds_and_removes_the_shortcut_of_budgie() {
    let scratch = Scratch::new("install-shortcut");
    let list = scratch.dir.join("shortcuts");
    let stub = |name: &str, text: &str| {
        let path = scratch.dir.join("stubs").join(name);
        fs::write(&path, text).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    };
    stub(
        "budgie-desktop",
        "#!/bin/sh\necho 'budgie-desktop 10.10.2'\n",
    );
    let gsettings = |set: &str, binding: &str| {
        let text = format!(
            "#!/bin/sh\n\
             case \"$1 $3\" in\n\
             'get custom-keybindings') read -r line < {0} && echo \"$line\" ;;\n\
             'set custom-keybindings') {set} ;;\n\
             'get binding') echo \"{binding}\" ;;\n\
             esac\n",
            list.display()
        );
        stub("gsettings", &text);
    };
    let keep = format!("echo \"$4\" > {}", list.display());
    gsettings(&keep, "''");
    fs::write(&list, "@as []\n").unwrap();
    let run_in = |desktop: &str, args: &[&str]| {
        let output = scratch
            .command(Path::new(RAPPEL), args, "")
            .env("XDG_CURRENT_DESKTOP", desktop)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (text(output.stdout), text(output.stderr))
    };
    let run = |args: &[&str]| run_in("Budgie", args);
    let has = |text: &str, wanted: &str| {
        assert!(text.lines().any(|line| line == wanted), "{wanted}: {text}");
    };
    let own = "['/org/buddiesofbudgie/settings-daemon/plugins/media-keys/\
               custom-keybindings/custom-rappel/']\n";
    // From GNOME the install leaves Budgie alone, although it is there.
    let entry = scratch
        .home
        .join(".config/autostart/io.rbk.rappel-budgie.desktop");
    let (stdout, _) = run_in("ubuntu:GNOME", &["install", "--unattended"]);
    assert!(!stdout.contains("Budgie"), "{stdout}");
    assert_eq!(fs::read_to_string(&list).unwrap(), "@as []\n");
    assert!(!entry.exists());
    // From Budgie it adds the shortcut and says so, and writes the entry
    // that starts rappel with the session.
    let (stdout, _) = run(&["install", "--unattended"]);
    has(
        &stdout,
        "added F12 to the shortcuts of Budgie, to show and hide rappel",
    );
    assert_eq!(fs::read_to_string(&list).unwrap(), own);
    assert!(entry.is_file());
    // A dry run names the shortcut and leaves it.
    let (stdout, _) = run(&["uninstall", "--dry-run"]);
    has(&stdout, "would remove the shortcut of rappel from Budgie");
    assert_eq!(fs::read_to_string(&list).unwrap(), own);
    // Where gsettings fails, the uninstall gives its error, says what to do
    // by hand, and removes the rest.
    gsettings("echo 'no bus' >&2; exit 1", "''");
    let (_, stderr) = run(&["uninstall"]);
    has(
        &stderr,
        "rappel: cannot remove the shortcut of rappel from Budgie: gsettings set \
         org.buddiesofbudgie.settings-daemon.plugins.media-keys custom-keybindings [] \
         failed: no bus; remove it in the keyboard settings of Budgie",
    );
    assert!(!scratch.binary().exists());
    // The next uninstall removes the shortcut that was left.
    gsettings(&keep, "''");
    let (stdout, _) = run(&["uninstall"]);
    has(&stdout, "removed the shortcut of rappel from Budgie");
    assert_eq!(fs::read_to_string(&list).unwrap(), "[]\n");
    // F12 on a shortcut of the user stays theirs, and the install says how
    // to add one on another key.
    fs::write(&list, "['/custom0/']\n").unwrap();
    gsettings(&keep, "'F12'");
    let (_, stderr) = run(&["install", "--unattended"]);
    let wanted = format!(
        "rappel: F12 has another use in Budgie; add a custom shortcut that runs \
         `{} toggle` in the keyboard settings of Budgie",
        scratch.binary().display()
    );
    has(&stderr, &wanted);
    assert_eq!(fs::read_to_string(&list).unwrap(), "['/custom0/']\n");
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel install on Budgie.
// Simulates a system with Budgie alone, whose budgie-desktop prints its
// version as Budgie does, and without gsettings: a Budgie older than its
// move to Wayland is refused in its session, which names GNOME too, and one
// that rappel supports installs unattended from its session.
#[test]
fn installs_on_budgie() {
    let scratch = Scratch::new("install-budgie");
    let stubs = scratch.dir.join("stubs");
    // Turn the stub of gnome-shell into one of budgie-desktop.
    fs::rename(stubs.join("gnome-shell"), stubs.join("budgie-desktop")).unwrap();
    let budgie = |version: &str| {
        let text = format!("#!/bin/sh\necho 'budgie-desktop {version}'\n");
        fs::write(stubs.join("budgie-desktop"), text).unwrap();
    };
    // An older Budgie is named with its version, and nothing is written.
    budgie("10.9.2");
    let output = scratch
        .command(Path::new(RAPPEL), &["install"], "")
        .env("XDG_CURRENT_DESKTOP", "Budgie:GNOME")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let wanted = "rappel: rappel does not support this system, which lacks \
                  Budgie 10.10 or newer (found 10.9.2)";
    assert!(text.lines().any(|line| line == wanted), "{text}");
    assert!(!scratch.home.join(".local").exists());
    assert!(!scratch.home.join(".config").exists());
    // The Budgie of Ubuntu Budgie 26.04 gets the binary, its unit and the
    // entry that starts the unit with the session.
    budgie("10.10.2");
    let output = scratch
        .command(Path::new(RAPPEL), &["install", "--unattended"], "")
        .env("XDG_CURRENT_DESKTOP", "Budgie")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(scratch.binary().is_file());
    assert!(scratch.data().join("systemd/user").join(UNIT).is_file());
    let entry = ".config/autostart/io.rbk.rappel-budgie.desktop";
    assert!(scratch.home.join(entry).is_file());
    // Without gsettings the install says how to add the shortcut by hand.
    let text = String::from_utf8(output.stderr).unwrap();
    let wanted = format!(
        "rappel: cannot add F12 to the shortcuts of Budgie: cannot run gsettings: \
         No such file or directory (os error 2); add a custom shortcut that runs \
         `{} toggle` in the keyboard settings of Budgie",
        scratch.binary().display()
    );
    assert!(text.lines().any(|line| line == wanted), "{text}");
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel install on a system with more than one desktop.
// Simulates a shell over ssh on a system with GNOME and Budgie, without
// gsettings: without --desktop rappel names both, exits with failure and
// writes nothing; for GNOME it leaves Budgie alone, and for Budgie it
// writes the entry that starts rappel there.
#[test]
fn installs_for_the_desktop_that_the_user_names() {
    let scratch = Scratch::new("install-desktop");
    let budgie = scratch.dir.join("stubs/budgie-desktop");
    fs::write(&budgie, "#!/bin/sh\necho 'budgie-desktop 10.10.2'\n").unwrap();
    fs::set_permissions(&budgie, fs::Permissions::from_mode(0o755)).unwrap();
    let install = |more: &[&str]| {
        let args = [&["install", "--unattended"], more].concat();
        scratch.run(Path::new(RAPPEL), &args, "")
    };
    // Without a name the install does not choose.
    let output = install(&[]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let wanted = "rappel: rappel supports more than one desktop of this system \
                  (GNOME Shell and Budgie); name the one to install for with \
                  --desktop gnome, plasma or budgie";
    assert!(text.lines().any(|line| line == wanted), "{text}");
    assert!(!scratch.home.join(".local").exists());
    assert_eq!(scratch.calls(), "");
    // For GNOME it changes nothing of Budgie.
    let entry = scratch
        .home
        .join(".config/autostart/io.rbk.rappel-budgie.desktop");
    let output = install(&["--desktop", "gnome"]);
    assert!(output.status.success(), "{output:?}");
    assert!(scratch.binary().is_file() && !entry.exists());
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(!text.contains("Budgie"), "{text}");
    // For Budgie it sets Budgie up.
    let output = install(&["--desktop", "budgie"]);
    assert!(output.status.success(), "{output:?}");
    assert!(entry.is_file());
    let text = String::from_utf8(output.stderr).unwrap();
    assert!(
        text.contains("cannot add F12 to the shortcuts of Budgie"),
        "{text}"
    );
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel install outside the session of the desktop.
// Simulates a shell over ssh, without XDG_CURRENT_DESKTOP,
// XDG_SESSION_TYPE and WAYLAND_DISPLAY: rappel names what it found, and
// --unattended, exits with failure, and writes no file and runs no
// systemctl.
#[test]
fn refuses_to_install_outside_a_session_unless_unattended() {
    let scratch = Scratch::new("install-outside");
    let output = scratch.run(Path::new(RAPPEL), &["install"], "");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let text = String::from_utf8(output.stderr).unwrap();
    let wanted = "rappel: this shell is not in a GNOME, KDE Plasma or Budgie session on Wayland \
                  (no XDG_CURRENT_DESKTOP, no XDG_SESSION_TYPE, no WAYLAND_DISPLAY); \
                  run `rappel install` in a terminal of that session, or give it \
                  `--unattended` to install for the next login";
    assert!(text.lines().any(|line| line == wanted), "{text}");
    assert!(!scratch.home.join(".local").exists());
    assert_eq!(scratch.calls(), "");
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises the calls of systemctl by rappel install and rappel uninstall,
// and what each does when one fails.
// Simulates an unattended install with GNOME Shell 51 and the libraries of
// the system, first without a user manager, as from cron, then outside a
// graphical session, where the start of the unit fails; then the installed
// copy run again while the unit is active, and under a user manager that
// fails the enable; then the hooks of Claude Code added, an uninstall
// whose disable fails, and one that works.
#[test]
fn installs_and_uninstalls_through_systemctl() {
    let scratch = Scratch::new("install-systemctl");
    let unit = scratch.data().join("systemd/user").join(UNIT);
    // Without a user manager the install stops before it writes a file.
    let output = scratch.run(
        Path::new(RAPPEL),
        &["install", "--unattended"],
        "daemon-reload",
    );
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(!scratch.home.join(".local").exists());
    assert_eq!(scratch.calls(), "--user daemon-reload\n");
    // A failed start only warns, after the files are in place.
    let output = scratch.run(Path::new(RAPPEL), &["install", "--unattended"], "start");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    let first = format!("installed {}", scratch.binary().display());
    assert_eq!(stdout.lines().next(), Some(first.as_str()), "{stdout}");
    assert_eq!(stdout.lines().count(), 7, "{stdout}");
    assert!(scratch.binary().is_file() && unit.is_file());
    // The install created the directory of config.kdl for the user alone,
    // and named it last.
    let created = format!("created {}", scratch.config().display());
    assert_eq!(stdout.lines().last(), Some(created.as_str()), "{stdout}");
    let mode = fs::metadata(scratch.config()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("the next graphical login starts the unit again"),
        "{stderr}"
    );
    // PATH lacks the directory of the binary, which the install created.
    let wanted = format!(
        "rappel: {} is new and not in PATH",
        scratch.binary().parent().unwrap().display()
    );
    assert!(
        stderr.lines().any(|line| line.starts_with(&wanted)),
        "{stderr}"
    );
    assert_eq!(
        scratch.calls(),
        format!(
            "{RELOADS}--user enable {UNIT}\n\
             --user is-active --quiet {UNIT}\n--user start {UNIT}\n"
        )
    );
    // With the unit active, the install starts nothing and says that the
    // running rappel keeps its old binary.
    fs::write(scratch.dir.join("active"), "").unwrap();
    let output = scratch.run(&scratch.binary(), &["install", "--unattended"], "");
    assert!(output.status.success(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("keeps its old binary until `rappel restart`"),
        "{stderr}"
    );
    // The directory was there before this install, so the next login does
    // not add it to PATH either.
    let wanted = format!(
        "rappel: {} is not in PATH",
        scratch.binary().parent().unwrap().display()
    );
    assert!(
        stderr.lines().any(|line| line.starts_with(&wanted)),
        "{stderr}"
    );
    assert_eq!(
        scratch.calls(),
        format!("{RELOADS}--user enable {UNIT}\n--user is-active --quiet {UNIT}\n")
    );
    fs::remove_file(scratch.dir.join("active")).unwrap();
    // A failed enable fails the install, and nothing is started.
    let output = scratch.run(&scratch.binary(), &["install", "--unattended"], "enable");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    let wanted = format!("rappel: `systemctl --user enable {UNIT}` failed");
    assert!(stderr.contains(&wanted), "{stderr}");
    assert_eq!(scratch.calls(), format!("{RELOADS}--user enable {UNIT}\n"));
    // The installed copy adds its hooks to the settings of Claude Code.
    let output = scratch.run(&scratch.binary(), &["claude", "install"], "");
    assert!(output.status.success(), "{output:?}");
    let settings = fs::read_to_string(scratch.settings()).unwrap();
    assert!(settings.contains("claude report"), "{settings}");
    // A failed disable fails the uninstall before any file goes.
    let output = scratch.run(Path::new(RAPPEL), &["uninstall"], "disable");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(scratch.binary().is_file() && unit.is_file());
    assert_eq!(scratch.calls(), format!("--user disable {UNIT}\n"));
    // An uninstall that works removes the files and reloads the manager.
    let output = scratch.run(Path::new(RAPPEL), &["uninstall"], "");
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 6, "{stdout}");
    assert!(!scratch.binary().exists() && !unit.exists());
    assert_eq!(
        scratch.calls(),
        format!("--user disable {UNIT}\n--user daemon-reload\n")
    );
    // The uninstall removed the hooks of rappel from the settings.
    let settings = fs::read_to_string(scratch.settings()).unwrap();
    assert!(!settings.contains("claude report"), "{settings}");
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises the directory of config.kdl that rappel install creates.
// Simulates an install under a session with XDG_CONFIG_HOME, a user who
// writes config.kdl, installs again, and uninstalls without --purge and
// with it, also where the directory is read-only, and an install where a
// file lies in the place of the directory.
#[test]
fn creates_the_directory_of_the_config_file() {
    let scratch = Scratch::new("install-config");
    let config_home = scratch.dir.join("config");
    let run = |args: &[&str]| {
        let output = scratch
            .command(Path::new(RAPPEL), args, "")
            .env("XDG_CONFIG_HOME", &config_home)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        (
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    // The directory lies under XDG_CONFIG_HOME, not in the home.
    run(&["install", "--unattended"]);
    let dir = config_home.join("rappel");
    assert!(dir.is_dir() && !scratch.config().exists());
    // An install over it leaves the file of the user and names no directory.
    let file = dir.join("config.kdl");
    fs::write(&file, "log-level \"info\"\n").unwrap();
    let (stdout, _) = run(&["install", "--unattended"]);
    assert!(!stdout.contains("created "), "{stdout}");
    // The uninstall leaves the file too, and with --purge it removes and
    // names the file and its directory. No tab was saved, so it names no
    // other.
    run(&["uninstall"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "log-level \"info\"\n");
    let (stdout, _) = run(&["uninstall", "--purge"]);
    let wanted = format!("removed {}\nremoved {}\n", file.display(), dir.display());
    assert_eq!(stdout, wanted);
    assert!(!dir.exists());
    // With a config.kdl that it cannot remove, it still uninstalls the rest
    // and removes the saved tabs, and then fails.
    run(&["install", "--unattended"]);
    fs::write(&file, "").unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let state = scratch.home.join(".local/state/rappel");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("rappel.db"), "").unwrap();
    scratch.calls();
    let output = scratch
        .command(Path::new(RAPPEL), &["uninstall", "--purge"], "")
        .env("XDG_CONFIG_HOME", &config_home)
        .output()
        .unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    let wanted = format!("rappel: rappel cannot remove {file:?}");
    assert!(stderr.contains(&wanted), "{stderr}");
    assert!(file.is_file() && !scratch.binary().exists() && !state.exists());
    assert!(scratch.calls().ends_with("--user daemon-reload\n"));
    fs::remove_dir_all(&dir).unwrap();
    // An install that cannot create the directory says so and goes on.
    fs::write(&dir, "").unwrap();
    let (_, stderr) = run(&["install", "--unattended"]);
    let wanted = format!("rappel: cannot create {} for config.kdl", dir.display());
    assert!(stderr.contains(&wanted), "{stderr}");
    assert!(scratch.binary().is_file());
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel uninstall --dry-run.
// Simulates a user with rappel installed, a config.kdl, saved tabs, the
// hooks of Claude Code and a store of its reports, who looks at what an
// uninstall removes, without --purge, with it, and with settings of Claude
// Code that do not parse, and then uninstalls: the dry runs change nothing,
// and name what the uninstall then removes.
#[test]
fn previews_an_uninstall_and_changes_nothing() {
    let scratch = Scratch::new("uninstall-dry-run");
    let run = |args: &[&str]| {
        let output = scratch.run(&scratch.binary(), args, "");
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let output = scratch.run(Path::new(RAPPEL), &["install", "--unattended"], "");
    assert!(output.status.success(), "{output:?}");
    run(&["claude", "install"]);
    let config = scratch.config().join("config.kdl");
    fs::write(&config, "").unwrap();
    let state = scratch.home.join(".local/state/rappel");
    fs::create_dir_all(&state).unwrap();
    let tabs = [
        "rappel.db",
        "rappel.db-wal",
        "rappel.db-shm",
        "rappel.db.bak",
    ];
    let tabs = tabs.map(|name| state.join(name));
    tabs.iter().for_each(|path| fs::write(path, "").unwrap());
    let store = scratch.dir.join("run/rappel/claude.db");
    fs::create_dir_all(store.parent().unwrap()).unwrap();
    fs::write(&store, "").unwrap();
    let settings = fs::read_to_string(scratch.settings()).unwrap();
    scratch.calls();
    // The dry run names the unit, the settings of Claude Code, the store and
    // the files, and not the settings and the tabs of the user.
    let preview = run(&["uninstall", "--dry-run"]);
    let head = format!(
        "would disable {UNIT}\n\
         would remove the hooks and the status line of rappel from {}\n\
         would remove {}\n\
         would remove {}\n",
        scratch.settings().canonicalize().unwrap().display(),
        store.display(),
        scratch.binary().display()
    );
    assert!(preview.starts_with(&head), "{preview}");
    assert!(!preview.contains(".config"), "{preview}");
    assert!(!preview.contains(".local/state"), "{preview}");
    // With --purge it names them too, last.
    let purge = run(&["uninstall", "--dry-run", "--purge"]);
    let config_dir = scratch.config();
    let added = [&config, &config_dir]
        .into_iter()
        .chain(&tabs)
        .chain([&state]);
    let added = added.map(|path| format!("would remove {}\n", path.display()));
    assert_eq!(purge, format!("{preview}{}", added.collect::<String>()));
    // Settings of Claude Code that do not parse keep the store too, so
    // the dry run names neither, and says why.
    fs::write(scratch.settings(), "{").unwrap();
    let output = scratch.run(&scratch.binary(), &["uninstall", "--dry-run"], "");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(!stdout.contains("claude"), "{stdout}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("the settings of Claude Code may still name rappel"),
        "{stderr}"
    );
    fs::write(scratch.settings(), &settings).unwrap();
    // No dry run ran systemctl or changed a file.
    assert_eq!(scratch.calls(), "");
    let kept = fs::read_to_string(scratch.settings()).unwrap();
    assert_eq!(kept, settings);
    assert!(store.is_file() && config.is_file());
    assert!(tabs.iter().all(|path| path.is_file()));
    // The uninstall removes the files that the dry run named, in its order.
    let removed = run(&["uninstall", "--purge"]).replace("removed ", "would remove ");
    let files = purge.lines().skip(3).map(|line| format!("{line}\n"));
    assert_eq!(removed, files.collect::<String>());
    assert!(!store.exists() && !config_dir.exists() && !state.exists());
    assert!(!scratch.binary().exists());
    // Without a rappel, there is nothing left to name.
    let output = scratch.run(
        Path::new(RAPPEL),
        &["uninstall", "--dry-run", "--purge"],
        "",
    );
    assert!(
        output.status.success() && output.stdout.is_empty(),
        "{output:?}"
    );
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel uninstall --purge where the settings and the saved tabs
// share a directory.
// Simulates a user whose XDG_CONFIG_HOME and XDG_STATE_HOME name the same
// directory, with both, and then with nothing in it.
#[test]
fn purges_a_directory_of_the_settings_and_the_tabs() {
    let scratch = Scratch::new("purge-shared");
    let home = scratch.dir.join("shared");
    let dir = home.join("rappel");
    let run = |args: &[&str]| {
        let mut command = scratch.command(Path::new(RAPPEL), args, "");
        let command = command
            .env("XDG_CONFIG_HOME", &home)
            .env("XDG_STATE_HOME", &home);
        let output = command.output().unwrap();
        assert!(output.status.success(), "{output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(!stderr.contains("holds other files"), "{stderr}");
        String::from_utf8(output.stdout).unwrap()
    };
    // The purge removes the files of both and then their directory.
    let files = ["config.kdl", "rappel.db"].map(|name| dir.join(name));
    fs::create_dir_all(&dir).unwrap();
    files.iter().for_each(|path| fs::write(path, "").unwrap());
    let removed = files.iter().chain([&dir]);
    let removed = removed.map(|path| format!("removed {}\n", path.display()));
    let removed: String = removed.collect();
    assert_eq!(run(&["uninstall", "--purge"]), removed);
    assert!(!dir.exists());
    // An empty directory is named once.
    fs::create_dir_all(&dir).unwrap();
    let preview = run(&["uninstall", "--dry-run", "--purge"]);
    assert_eq!(preview, format!("would remove {}\n", dir.display()));
    fs::remove_dir_all(&scratch.dir).unwrap();
}

// Exercises rappel install and rappel uninstall when their output cannot be
// written.
// Simulates a log on a full disk, as /dev/full gives: every write to
// stdout fails, and both commands still do all of their work.
#[test]
fn installs_and_uninstalls_without_an_output() {
    let scratch = Scratch::new("install-full");
    let unit = scratch.data().join("systemd/user").join(UNIT);
    let full = || {
        fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap()
    };
    // The install writes every file and enables and starts the unit.
    let output = scratch
        .command(Path::new(RAPPEL), &["install", "--unattended"], "")
        .stdout(full())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(scratch.binary().is_file() && unit.is_file());
    assert!(scratch.calls().ends_with(&format!("--user start {UNIT}\n")));
    // The uninstall removes them all.
    let output = scratch
        .command(Path::new(RAPPEL), &["uninstall"], "")
        .stdout(full())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(!scratch.binary().exists() && !unit.exists());
    fs::remove_dir_all(&scratch.dir).unwrap();
}
