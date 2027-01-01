use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use rappel_text::RasterKind;

use crate::shell::IntegratedShell;

const TOKENS: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
const TERMINFO_DIR: &str = "/etc/terminfo";

#[derive(Clone, Debug, PartialEq, Parser)]
#[command(name = "rappel", version, about, arg_required_else_help = true)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Clone, Debug, PartialEq, Subcommand)]
pub enum Command {
    #[command(about = "Run rappel with the band hidden")]
    Run(Options),
    #[command(about = "Show the band of the running rappel")]
    Show,
    #[command(about = "Show or hide the band of the running rappel")]
    Toggle,
    #[command(about = "Quit the running rappel")]
    Quit,
    #[command(about = "Restart the running rappel")]
    Restart,
    #[command(about = "Print information about rappel")]
    Info,
    #[command(about = "Print the version alone")]
    Version,
    #[command(about = "Write a report about a problem")]
    Report {
        #[arg(value_name = "FILE", help = "The file to write")]
        file: Option<PathBuf>,
        #[arg(
            short,
            long,
            value_name = "TEXT",
            help = "Describe the problem with this text"
        )]
        message: Option<String>,
        #[arg(
            long,
            conflicts_with_all = ["file", "message"],
            help = "Print a short report to paste into an issue"
        )]
        short: bool,
    },
    #[command(about = "Print the terminfo entry of rappel")]
    Terminfo {
        #[command(subcommand)]
        command: Option<TerminfoCommand>,
    },
    #[command(about = "Commands for the config file")]
    Config {
        #[command(subcommand)]
        command: ConfigCommand,
    },
    #[command(about = "Print the settings that rappel adds to Claude Code")]
    Claude {
        #[command(subcommand)]
        command: Option<ClaudeCommand>,
    },
    #[command(about = "Print the completion script of a shell")]
    Completions {
        #[arg(value_name = "SHELL", help = "The shell to print the script for")]
        shell: Shell,
    },
    #[command(about = "Print the integration script of a shell")]
    ShellIntegration {
        #[arg(value_name = "SHELL", help = "The shell to print the script for")]
        shell: IntegratedShell,
    },
    #[command(about = "Install rappel for this user")]
    Install {
        #[arg(long, help = "Replace a newer installed rappel")]
        allow_downgrade: bool,
        #[arg(long, help = "Install from outside the desktop session")]
        unattended: bool,
        #[arg(
            long,
            value_name = "DESKTOP",
            requires = "unattended",
            help = "Install for this desktop"
        )]
        desktop: Option<DesktopName>,
    },
    #[command(about = "Uninstall rappel")]
    Uninstall {
        #[arg(long, help = "Remove config.kdl and the saved tabs too")]
        purge: bool,
        #[arg(long, help = "Print what the uninstall removes and change nothing")]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, ValueEnum)]
pub enum DesktopName {
    Gnome,
    Plasma,
    Budgie,
}

#[derive(Clone, Debug, PartialEq, Subcommand)]
pub enum TerminfoCommand {
    #[command(about = "Install the terminfo entry of rappel")]
    Install {
        #[arg(
            value_name = "DIR",
            default_value = TERMINFO_DIR,
            help = "The directory to install the entry in"
        )]
        dir: PathBuf,
    },
}

#[derive(Clone, Debug, PartialEq, Subcommand)]
pub enum ConfigCommand {
    #[command(about = "Print every setting with its default")]
    Defaults,
    #[command(about = "Print a theme as config.kdl takes it")]
    Theme {
        #[arg(value_name = "NAME", help = "The theme to print")]
        name: String,
    },
    #[command(about = "List the names of the themes")]
    Themes,
}

#[derive(Clone, Debug, PartialEq, Subcommand)]
pub enum ClaudeCommand {
    #[command(about = "Add the hooks and the status line of rappel to the settings of Claude Code")]
    Install,
    #[command(
        about = "Remove the hooks and the status line of rappel from the settings of Claude Code"
    )]
    Uninstall,
    #[command(
        about = "Keep a report of a hook or of the status line of Claude Code, read from stdin"
    )]
    Report,
}

#[derive(Args, Clone, Debug, Default, PartialEq)]
pub struct Options {
    #[arg(long, help = "Open a normal window instead of the band")]
    pub window: bool,
    #[arg(long, value_name = "PATH", help = "Read the settings from this file")]
    pub config: Option<PathBuf>,
}

pub fn completions(shell: Shell) -> String {
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "rappel", &mut script);
    String::from_utf8_lossy(&script).into_owned()
}

pub fn token(var: impl Fn(&str) -> Option<OsString>) -> Option<String> {
    TOKENS.into_iter().find_map(|name| {
        let value = var(name)?;
        match value.into_string() {
            Ok(token) => Some(token).filter(|token| !token.is_empty()),
            Err(_) => {
                eprintln!("rappel: {name} is not UTF-8, so rappel drops the activation token");
                None
            }
        }
    })
}

pub fn raster(value: Option<&OsStr>) -> RasterKind {
    let Some(value) = value else {
        return RasterKind::default();
    };
    match value.to_str() {
        Some("skrifa") => RasterKind::Skrifa,
        #[cfg(feature = "freetype")]
        Some("freetype") => RasterKind::FreeType,
        #[cfg(not(feature = "freetype"))]
        Some("freetype") => {
            tracing::warn!("rappel is built without FreeType, so skrifa draws the text");
            RasterKind::Skrifa
        }
        _ => {
            tracing::warn!(?value, "RAPPEL_RASTER takes skrifa or freetype");
            RasterKind::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStringExt;

    use clap::{
        ValueEnum,
        error::{ContextKind, ContextValue, ErrorKind},
    };

    use super::*;

    fn cli(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("rappel").chain(args.iter().copied()))
    }

    fn kind(args: &[&str]) -> ErrorKind {
        cli(args).unwrap_err().kind()
    }

    fn options(args: &[&str]) -> Options {
        match cli(args).unwrap().command {
            Command::Run(options) => options,
            command => panic!("{command:?} is not a run"),
        }
    }

    fn command(args: &[&str]) -> Command {
        cli(args).unwrap().command
    }

    fn invalid(args: &[&str]) -> String {
        let error = cli(args).unwrap_err();
        let value = error
            .get(ContextKind::InvalidArg)
            .or_else(|| error.get(ContextKind::InvalidSubcommand));
        match value {
            Some(ContextValue::String(value)) => value.clone(),
            value => panic!("{args:?} names no argument: {value:?}"),
        }
    }

    // Exercises the definition of the command line, which clap checks
    // only when it builds it.
    // Simulates what a call of rappel builds: every command, option and
    // argument with its names, values and conflicts.
    #[test]
    fn defines_a_valid_command_line() {
        Cli::command().debug_assert();
    }

    // Exercises the rejection of a wrong command line.
    // Simulates unknown options, among them --opacity and --monitor, whose
    // settings moved to config.kdl, --remap, which rappel no longer has,
    // and --hidden and --window, which moved to rappel run, and a word
    // that is no command.
    #[test]
    fn rejects_wrong_options() {
        // An option that rappel does not have is unknown.
        let unknown = [
            "--tabs",
            "--opacity",
            "--monitor",
            "--remap",
            "--hidden",
            "--window",
        ];
        for arg in unknown {
            assert_eq!(kind(&[arg]), ErrorKind::UnknownArgument, "{arg}");
            assert_eq!(invalid(&[arg]), arg);
        }
        let args = ["run", "--window", "--opacity", "0.8"];
        assert_eq!(kind(&args), ErrorKind::UnknownArgument);
        // A word that is no command is an unknown command, and so is
        // about, which info replaced.
        for arg in ["0.8", "tabs", "about"] {
            assert_eq!(kind(&[arg]), ErrorKind::InvalidSubcommand, "{arg}");
            assert_eq!(invalid(&[arg]), arg);
        }
    }

    // Exercises an argument that is not UTF-8.
    // Simulates a byte of a legacy encoding on the command line, which
    // rappel reads as the system gives it.
    #[test]
    fn rejects_an_argument_that_is_not_utf8() {
        // The argument is an option that rappel does not have.
        let args = [
            OsString::from("rappel"),
            OsString::from_vec(b"--\xff".to_vec()),
        ];
        let error = Cli::try_parse_from(args).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnknownArgument);
        // The error names it with the replacement character for the byte.
        assert!(error.to_string().contains("'--\u{fffd}'"), "{error}");
    }

    // Exercises the argument that each mistake names.
    // Simulates a misspelled command of config and of terminfo, an
    // argument given to quit, and a second directory for terminfo install.
    #[test]
    fn names_the_wrong_argument() {
        assert_eq!(invalid(&["config", "default"]), "default");
        assert_eq!(invalid(&["terminfo", "now"]), "now");
        assert_eq!(invalid(&["quit", "now"]), "now");
        // Of two directories, the second is the wrong one.
        assert_eq!(invalid(&["terminfo", "install", "a", "b"]), "b");
    }

    // Exercises rappel without a command.
    // Simulates a user who types rappel alone: rappel prints the help on
    // stderr, as a mistake, and talks to no running rappel.
    #[test]
    fn asks_for_a_command() {
        assert_eq!(
            kind(&[]),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }

    // Exercises rappel run and its window mode.
    // Simulates the user unit, which runs rappel with the band hidden, a
    // user who opens a window, and --window given twice.
    #[test]
    fn reads_the_run_command() {
        // run runs the band, and --window a window.
        assert_eq!(options(&["run"]), Options::default());
        assert!(options(&["run", "--window"]).window);
        // An option given twice is a mistake.
        let twice = ["run", "--window", "--window"];
        assert_eq!(kind(&twice), ErrorKind::ArgumentConflict);
    }

    // Exercises the commands that rappel forwards to the running rappel.
    // Simulates rappel show, as the desktop file runs it, rappel toggle, as
    // a custom shortcut runs it, and rappel quit and restart.
    #[test]
    fn reads_the_commands_of_the_running_rappel() {
        let commands = [
            ("show", Command::Show),
            ("toggle", Command::Toggle),
            ("quit", Command::Quit),
            ("restart", Command::Restart),
        ];
        for (arg, expected) in commands {
            assert_eq!(command(&[arg]), expected, "{arg}");
        }
    }

    // Exercises the options that ask for the help and the version.
    // Simulates a user who asks for the help alone, after a command, after
    // a mistake, and for the help of a command, one who asks for the
    // version, and the help option in place of the path of --config.
    #[test]
    fn reads_the_help_and_version_options() {
        // Either form asks for the help, also of a command.
        let asks: [&[&str]; 6] = [
            &["-h"],
            &["--help"],
            &["run", "--help"],
            &["terminfo", "install", "-h"],
            &["help"],
            &["help", "toggle"],
        ];
        for args in asks {
            assert_eq!(kind(args), ErrorKind::DisplayHelp, "{args:?}");
        }
        // Either form asks for the version.
        for args in [["-V"], ["--version"]] {
            assert_eq!(kind(&args), ErrorKind::DisplayVersion, "{args:?}");
        }
        // Another word that starts like the help option is a mistake, and
        // a mistake before the help option comes first.
        assert_eq!(kind(&["--helps"]), ErrorKind::UnknownArgument);
        assert_eq!(kind(&["--tabs", "--help"]), ErrorKind::UnknownArgument);
        // In place of the path of --config, the help option leaves it
        // without a path.
        assert_eq!(kind(&["run", "--config", "-h"]), ErrorKind::InvalidValue);
    }

    // Exercises the commands that install rappel and remove it.
    // Simulates the command of a release, whose script runs rappel
    // install, one that installs an older release over a newer one, one
    // that runs over ssh, alone and with the desktop to install for, and
    // users who remove rappel, without their settings and with them, or who
    // first look at what goes.
    #[test]
    fn reads_the_install_commands() {
        let install = |allow_downgrade, unattended| Command::Install {
            allow_downgrade,
            unattended,
            desktop: None,
        };
        assert_eq!(command(&["install"]), install(false, false));
        assert_eq!(
            command(&["install", "--allow-downgrade"]),
            install(true, false)
        );
        assert_eq!(command(&["install", "--unattended"]), install(false, true));
        // Each desktop that rappel supports has a name.
        for (name, desktop) in [
            ("gnome", DesktopName::Gnome),
            ("plasma", DesktopName::Plasma),
            ("budgie", DesktopName::Budgie),
        ] {
            assert_eq!(
                command(&["install", "--unattended", "--desktop", name]),
                Command::Install {
                    allow_downgrade: false,
                    unattended: true,
                    desktop: Some(desktop),
                }
            );
        }
        // In a session its desktop counts, so --desktop needs --unattended.
        assert_eq!(
            kind(&["install", "--desktop", "gnome"]),
            ErrorKind::MissingRequiredArgument
        );
        let uninstall = |purge, dry_run| Command::Uninstall { purge, dry_run };
        assert_eq!(command(&["uninstall"]), uninstall(false, false));
        assert_eq!(command(&["uninstall", "--purge"]), uninstall(true, false));
        assert_eq!(command(&["uninstall", "--dry-run"]), uninstall(false, true));
        assert_eq!(
            command(&["uninstall", "--dry-run", "--purge"]),
            uninstall(true, true)
        );
    }

    // Exercises the commands that print the version and the information
    // about the build.
    // Simulates a script that compares versions, and a user who asks which
    // build of rappel the command runs.
    #[test]
    fn reads_the_version_and_info_commands() {
        assert_eq!(command(&["version"]), Command::Version);
        assert_eq!(command(&["info"]), Command::Info);
    }

    // Exercises the rejection of options that a command does not take.
    // Simulates the options of run given to show and toggle, an option or
    // an argument given to quit, restart, info, version, install or
    // uninstall, and the options of run before a command.
    #[test]
    fn rejects_options_of_other_commands() {
        let wrong: [&[&str]; 15] = [
            &["show", "--window"],
            &["show", "--config", "a.kdl"],
            &["toggle", "--window"],
            &["toggle", "--config", "a.kdl"],
            &["quit", "--config", "a.kdl"],
            &["quit", "now"],
            &["restart", "now"],
            &["info", "now"],
            &["version", "--config", "a.kdl"],
            &["version", "now"],
            &["install", "--window"],
            &["uninstall", "now"],
            &["--window", "run"],
            &["--config", "a.kdl", "run"],
            &["run", "now"],
        ];
        for args in wrong {
            assert!(cli(args).is_err(), "{args:?}");
        }
    }

    // Exercises the activation token that a command passes on.
    // Simulates the environment of a program that GIO starts, which has
    // both variables, of one that an older launcher starts, with the second
    // alone, and of one without a token, with an empty one, or with one
    // that is not UTF-8.
    #[test]
    fn reads_the_token_from_the_environment() {
        let env = |vars: &'static [(&'static str, &'static [u8])]| {
            move |name: &str| {
                vars.iter()
                    .find(|(var, _)| *var == name)
                    .map(|(_, value)| OsString::from_vec(value.to_vec()))
            }
        };
        // XDG_ACTIVATION_TOKEN comes first.
        let both = env(&[
            ("DESKTOP_STARTUP_ID", b"old"),
            ("XDG_ACTIVATION_TOKEN", b"new"),
        ]);
        assert_eq!(token(both).as_deref(), Some("new"));
        // DESKTOP_STARTUP_ID alone.
        let old = env(&[("DESKTOP_STARTUP_ID", b"old")]);
        assert_eq!(token(old).as_deref(), Some("old"));
        // No token, an empty one, and one that is not UTF-8.
        assert_eq!(token(env(&[])), None);
        assert_eq!(token(env(&[("XDG_ACTIVATION_TOKEN", b"")])), None);
        assert_eq!(token(env(&[("XDG_ACTIVATION_TOKEN", b"\xff")])), None);
    }

    // Exercises the option that names the config file.
    // Simulates a file named for the band and for a window, in either form
    // of the option, named twice, and named by a path that is not UTF-8,
    // which reaches the file system as it is.
    #[test]
    fn reads_the_config_option() {
        // The option names the file, before or after --window, with the
        // path as the next argument or after `=`.
        assert_eq!(
            options(&["run", "--config", "/a/b.kdl"]).config,
            Some(PathBuf::from("/a/b.kdl"))
        );
        assert_eq!(
            options(&["run", "--config=b.kdl", "--window"]),
            Options {
                window: true,
                config: Some(PathBuf::from("b.kdl")),
            }
        );
        // A file named twice is a mistake.
        let twice = ["run", "--config", "a.kdl", "--config", "b.kdl"];
        assert_eq!(kind(&twice), ErrorKind::ArgumentConflict);
        // A path with a byte that is not UTF-8 is kept as it is.
        let path = OsString::from_vec(b"/tmp/\xff.kdl".to_vec());
        let args = ["rappel", "run", "--config"].map(OsString::from);
        let args = args.into_iter().chain([path.clone()]);
        let Command::Run(options) = Cli::try_parse_from(args).unwrap().command else {
            panic!("rappel run is not a run");
        };
        assert_eq!(options.config, Some(PathBuf::from(path)));
    }

    // Exercises the option without its path.
    // Simulates the path left out at the end, and an option in its place.
    #[test]
    fn rejects_the_config_option_without_a_path() {
        // The option at the end has no path.
        assert_eq!(kind(&["run", "--config"]), ErrorKind::InvalidValue);
        // An option where the path should be is not one.
        let args = ["run", "--config", "--window"];
        assert_eq!(kind(&args), ErrorKind::InvalidValue);
    }

    // Exercises the commands of rappel config.
    // Simulates a user who asks for the defaults, one who asks for the
    // names of the themes, and ones who ask for a theme of a plain name,
    // and of one with capital letters, a digit and an underscore.
    #[test]
    fn reads_the_config_commands() {
        assert_eq!(
            command(&["config", "defaults"]),
            Command::Config {
                command: ConfigCommand::Defaults,
            }
        );
        assert_eq!(
            command(&["config", "themes"]),
            Command::Config {
                command: ConfigCommand::Themes,
            }
        );
        for name in ["nord", "Deep_Sea-2"] {
            assert_eq!(
                command(&["config", "theme", name]),
                Command::Config {
                    command: ConfigCommand::Theme { name: name.into() },
                }
            );
        }
    }

    // Exercises the rejection of a wrong config command.
    // Simulates a missing command, the option form of vision 15 before it
    // became a command, a misspelled command, a missing name of a theme,
    // and arguments after the command or before config.
    #[test]
    fn rejects_wrong_config_commands() {
        // config alone asks for its command with the help of config.
        assert_eq!(
            kind(&["config"]),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        // The option form is an unknown option, and a misspelled command an
        // unknown command.
        assert_eq!(kind(&["config", "--defaults"]), ErrorKind::UnknownArgument);
        assert_eq!(kind(&["config", "default"]), ErrorKind::InvalidSubcommand);
        // theme needs a name.
        assert_eq!(
            kind(&["config", "theme"]),
            ErrorKind::MissingRequiredArgument
        );
        // An argument after the command, a second theme, a theme for the
        // list, or config after an option, is a mistake.
        let extra: [&[&str]; 4] = [
            &["config", "defaults", "--window"],
            &["config", "theme", "nord", "dracula"],
            &["config", "themes", "nord"],
            &["--window", "config", "defaults"],
        ];
        for args in extra {
            assert!(cli(args).is_err(), "{args:?}");
        }
    }

    // Exercises the commands of rappel claude.
    // Simulates the hooks and the status line of Claude Code, which run
    // rappel claude report, a user who prints the settings, installs and
    // uninstalls them, a misspelled command, an argument after a command,
    // and claude after an option.
    #[test]
    fn reads_the_claude_commands() {
        let claude = |command| Command::Claude { command };
        // claude alone prints the settings.
        assert_eq!(command(&["claude"]), claude(None));
        // install and uninstall change them, and report keeps a report.
        assert_eq!(
            command(&["claude", "install"]),
            claude(Some(ClaudeCommand::Install))
        );
        assert_eq!(
            command(&["claude", "uninstall"]),
            claude(Some(ClaudeCommand::Uninstall))
        );
        assert_eq!(
            command(&["claude", "report"]),
            claude(Some(ClaudeCommand::Report))
        );
        // A misspelled command is unknown, and an argument after a command
        // or claude after an option is a mistake.
        assert_eq!(kind(&["claude", "reports"]), ErrorKind::InvalidSubcommand);
        assert_eq!(invalid(&["claude", "report", "now"]), "now");
        assert_eq!(invalid(&["claude", "install", "now"]), "now");
        assert!(cli(&["--window", "claude", "report"]).is_err());
    }

    // Exercises the commands of rappel terminfo.
    // Simulates a user who prints the entry, one who installs it where
    // ncurses looks first and one who names another directory, even -, a
    // misspelled command, wrong arguments to install, and terminfo after
    // an option.
    #[test]
    fn reads_the_terminfo_commands() {
        // terminfo alone prints the entry.
        assert_eq!(command(&["terminfo"]), Command::Terminfo { command: None });
        // install installs it in /etc/terminfo, or in the directory that
        // follows.
        let install = |dir: &str| Command::Terminfo {
            command: Some(TerminfoCommand::Install {
                dir: PathBuf::from(dir),
            }),
        };
        assert_eq!(command(&["terminfo", "install"]), install("/etc/terminfo"));
        assert_eq!(
            command(&["terminfo", "install", "/usr/share/terminfo"]),
            install("/usr/share/terminfo")
        );
        // A lone - names a directory, as clap takes it for a value.
        assert_eq!(command(&["terminfo", "install", "-"]), install("-"));
        // A misspelled command is unknown.
        assert_eq!(kind(&["terminfo", "now"]), ErrorKind::InvalidSubcommand);
        assert_eq!(kind(&["terminfo", "--install"]), ErrorKind::UnknownArgument);
        // An option in place of the directory, a second directory, and
        // terminfo after an option are mistakes.
        let wrong: [&[&str]; 3] = [
            &["terminfo", "install", "--dir"],
            &["terminfo", "install", "a", "b"],
            &["--window", "terminfo"],
        ];
        for args in wrong {
            assert!(cli(args).is_err(), "{args:?}");
        }
    }

    // Exercises the command that prints a completion script.
    // Simulates a user who asks for the script of each shell, and one who
    // names no shell, a shell that clap_complete does not know, or two.
    #[test]
    fn reads_the_completions_command() {
        // Each shell is a value of the command.
        let shells = [
            ("bash", Shell::Bash),
            ("elvish", Shell::Elvish),
            ("fish", Shell::Fish),
            ("powershell", Shell::PowerShell),
            ("zsh", Shell::Zsh),
        ];
        for (arg, shell) in shells {
            let expected = Command::Completions { shell };
            assert_eq!(command(&["completions", arg]), expected, "{arg}");
        }
        // No shell, an unknown one, and a second one are mistakes.
        assert_eq!(kind(&["completions"]), ErrorKind::MissingRequiredArgument);
        assert_eq!(kind(&["completions", "tcsh"]), ErrorKind::InvalidValue);
        assert_eq!(invalid(&["completions", "bash", "zsh"]), "zsh");
    }

    // Exercises the command that writes a report.
    // Simulates a user who names nothing, a file, a text in both spellings,
    // and both, and one who names two files or no text.
    #[test]
    fn reads_the_report_command() {
        let report = |file: Option<&str>, message: Option<&str>| Command::Report {
            file: file.map(PathBuf::from),
            message: message.map(str::to_owned),
            short: false,
        };
        // The file and the text are both free to leave out.
        assert_eq!(command(&["report"]), report(None, None));
        assert_eq!(
            command(&["report", "/tmp/a.tar.gz"]),
            report(Some("/tmp/a.tar.gz"), None)
        );
        for option in ["-m", "--message"] {
            assert_eq!(
                command(&["report", option, "It hangs"]),
                report(None, Some("It hangs"))
            );
        }
        assert_eq!(
            command(&["report", "a.tar.gz", "-m", "It hangs"]),
            report(Some("a.tar.gz"), Some("It hangs"))
        );
        // A second file and an option without its text are mistakes.
        assert_eq!(invalid(&["report", "a", "b"]), "b");
        assert_eq!(kind(&["report", "-m"]), ErrorKind::InvalidValue);
        // The short report is printed, so it takes neither.
        let short = Command::Report {
            file: None,
            message: None,
            short: true,
        };
        assert_eq!(command(&["report", "--short"]), short);
        for other in [&["a.tar.gz"][..], &["-m", "It hangs"]] {
            let args = [&["report", "--short"], other].concat();
            assert_eq!(kind(&args), ErrorKind::ArgumentConflict, "{other:?}");
        }
    }

    // Exercises the command that prints a script of shell integration.
    // Simulates a user who asks for the script of bash and of zsh, and one
    // who names no shell, a shell that has no script, or two.
    #[test]
    fn reads_the_shell_integration_command() {
        // bash and zsh are the values of the command.
        let shells = [
            ("bash", IntegratedShell::Bash),
            ("zsh", IntegratedShell::Zsh),
        ];
        for (arg, shell) in shells {
            let expected = Command::ShellIntegration { shell };
            assert_eq!(command(&["shell-integration", arg]), expected, "{arg}");
        }
        // No shell, one without a script, and a second one are mistakes.
        let missing = kind(&["shell-integration"]);
        assert_eq!(missing, ErrorKind::MissingRequiredArgument);
        let fish = kind(&["shell-integration", "fish"]);
        assert_eq!(fish, ErrorKind::InvalidValue);
        assert_eq!(invalid(&["shell-integration", "bash", "zsh"]), "zsh");
    }

    // Exercises the completion scripts.
    // Simulates a user who installs the script of each shell that
    // clap_complete knows: every script offers every command of rappel and
    // every long option, as a word of its own outside the help texts.
    #[test]
    fn completes_every_command_in_every_shell() {
        // Gather the names of the commands and of the long options, and
        // the help texts, in every level of commands.
        let mut words = Vec::new();
        let mut texts = Vec::new();
        let mut levels = vec![Cli::command()];
        while let Some(level) = levels.pop() {
            texts.extend(level.get_about().map(ToString::to_string));
            for arg in level.get_arguments() {
                words.extend(arg.get_long().map(str::to_owned));
                texts.extend(arg.get_help().map(ToString::to_string));
            }
            for command in level.get_subcommands() {
                words.push(command.get_name().to_owned());
                levels.push(command.clone());
            }
        }
        assert!(words.len() > 10, "{words:?}");
        // A word stands alone when no letter or digit touches it.
        let alone = |script: &str, word: &str| {
            script.match_indices(word).any(|(at, _)| {
                let before = script[..at].chars().next_back();
                let after = script[at + word.len()..].chars().next();
                !before.is_some_and(char::is_alphanumeric)
                    && !after.is_some_and(char::is_alphanumeric)
            })
        };
        // Each script, without its help texts, names all of them.
        for shell in Shell::value_variants() {
            let mut script = completions(*shell);
            for text in &texts {
                script = script.replace(text.as_str(), "");
            }
            for word in &words {
                assert!(alone(&script, word), "{shell}: {word}");
            }
        }
    }

    // Exercises the choice of the rasterizer.
    // Simulates rappel started without RAPPEL_RASTER, with each of its
    // values, and with a value it does not know, in a build with or without
    // the freetype feature.
    #[test]
    fn reads_the_rasterizer() {
        // Without the variable skrifa draws the text.
        assert_eq!(raster(None), RasterKind::Skrifa);
        // Each value picks its rasterizer, and FreeType only in a build
        // with the freetype feature.
        assert_eq!(raster(Some(OsStr::new("skrifa"))), RasterKind::Skrifa);
        #[cfg(feature = "freetype")]
        assert_eq!(raster(Some(OsStr::new("freetype"))), RasterKind::FreeType);
        #[cfg(not(feature = "freetype"))]
        assert_eq!(raster(Some(OsStr::new("freetype"))), RasterKind::Skrifa);
        // Any other value leaves skrifa.
        assert_eq!(raster(Some(OsStr::new("FreeType"))), RasterKind::Skrifa);
        assert_eq!(raster(Some(OsStr::new(""))), RasterKind::Skrifa);
    }
}
