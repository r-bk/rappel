use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use clap::{Args, Parser, Subcommand};
use rappel_text::RasterKind;

const TOKENS: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
const TERMINFO_DIR: &str = "/etc/terminfo";

#[derive(Clone, Debug, PartialEq, Parser)]
#[command(
    name = "rappel",
    version,
    about,
    args_conflicts_with_subcommands = true
)]
pub struct Cli {
    #[arg(long, conflicts_with = "window", help = "Start with the band hidden")]
    hidden: bool,
    #[arg(long, help = "Open a normal window instead of the band")]
    window: bool,
    #[command(flatten)]
    file: ConfigFile,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Clone, Debug, PartialEq, Subcommand)]
pub enum Command {
    #[command(about = "Show or hide the band of the running rappel")]
    Toggle(ConfigFile),
    #[command(about = "Quit the running rappel")]
    Quit,
    #[command(about = "Restart the running rappel")]
    Restart,
    #[command(about = "Print information about rappel")]
    About,
    #[command(about = "Print the version alone")]
    Version,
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
}

#[derive(Args, Clone, Debug, Default, PartialEq)]
pub struct ConfigFile {
    #[arg(long, value_name = "PATH", help = "Read the settings from this file")]
    config: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Show,
    Hidden,
    Toggle,
    Window,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub mode: Mode,
    pub config: Option<PathBuf>,
}

impl Cli {
    pub fn options(&self) -> Options {
        let mode = match (&self.command, self.hidden, self.window) {
            (Some(Command::Toggle(_)), ..) => Mode::Toggle,
            (_, true, _) => Mode::Hidden,
            (_, _, true) => Mode::Window,
            _ => Mode::Show,
        };
        let config = self.config().map(Path::to_path_buf);
        Options { mode, config }
    }

    pub fn config(&self) -> Option<&Path> {
        match &self.command {
            Some(Command::Toggle(file)) => file.config.as_deref(),
            Some(_) => None,
            None => self.file.config.as_deref(),
        }
    }
}

pub fn token(var: impl Fn(&str) -> Option<OsString>) -> Option<String> {
    TOKENS.into_iter().find_map(|name| {
        let value = var(name)?;
        match value.into_string() {
            Ok(token) => Some(token).filter(|token| !token.is_empty()),
            Err(value) => {
                tracing::warn!(
                    name,
                    bytes = value.len(),
                    "the activation token is not UTF-8, so rappel drops it"
                );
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
        CommandFactory,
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
        cli(args).unwrap().options()
    }

    fn command(args: &[&str]) -> Option<Command> {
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
    // settings moved to config.kdl, and --remap, which rappel no longer
    // has, and a word that is no command.
    #[test]
    fn rejects_wrong_options() {
        // An option that rappel does not have is unknown.
        for arg in ["--tabs", "--opacity", "--monitor", "--remap"] {
            assert_eq!(kind(&[arg]), ErrorKind::UnknownArgument, "{arg}");
            assert_eq!(invalid(&[arg]), arg);
        }
        let args = ["--window", "--opacity", "0.8"];
        assert_eq!(kind(&args), ErrorKind::UnknownArgument);
        // A word that is no command is an unknown command.
        for arg in ["0.8", "tabs"] {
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

    // Exercises the choice of window mode and of a hidden start.
    // Simulates rappel started without options, with --window, with
    // --hidden as its user unit starts it, with a flag given twice, and
    // with both flags.
    #[test]
    fn reads_the_window_and_hidden_flags() {
        // Without a flag rappel shows the band.
        assert_eq!(options(&[]).mode, Mode::Show);
        // Each flag picks its mode.
        assert_eq!(options(&["--window"]).mode, Mode::Window);
        assert_eq!(options(&["--hidden"]).mode, Mode::Hidden);
        // A flag given twice is a mistake.
        assert_eq!(kind(&["--hidden", "--hidden"]), ErrorKind::ArgumentConflict);
        // A window cannot start hidden, in either order.
        for args in [["--window", "--hidden"], ["--hidden", "--window"]] {
            assert_eq!(kind(&args), ErrorKind::ArgumentConflict, "{args:?}");
        }
    }

    // Exercises the commands that rappel forwards to the running rappel.
    // Simulates rappel toggle, as a custom shortcut runs it, with and
    // without a config file, and rappel quit and restart.
    #[test]
    fn reads_toggle_and_quit() {
        // toggle is a run that toggles the band.
        assert_eq!(
            options(&["toggle"]),
            Options {
                mode: Mode::Toggle,
                config: None,
            }
        );
        // It takes the file that a rappel that it starts reads.
        assert_eq!(
            options(&["toggle", "--config", "a.kdl"]),
            Options {
                mode: Mode::Toggle,
                config: Some(PathBuf::from("a.kdl")),
            }
        );
        // quit and restart take nothing.
        assert_eq!(command(&["quit"]), Some(Command::Quit));
        assert_eq!(command(&["restart"]), Some(Command::Restart));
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
            &["toggle", "--help"],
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
        assert_eq!(kind(&["--config", "-h"]), ErrorKind::InvalidValue);
    }

    // Exercises the commands that print the version and the lines of
    // About.
    // Simulates a script that compares versions, and a user who asks which
    // build of rappel the command runs.
    #[test]
    fn reads_the_version_and_about_commands() {
        assert_eq!(command(&["version"]), Some(Command::Version));
        assert_eq!(command(&["about"]), Some(Command::About));
    }

    // Exercises the rejection of options that a command does not take.
    // Simulates the flags of a start given to toggle, an option or an
    // argument given to quit, restart, about or version, and a command
    // after an option.
    #[test]
    fn rejects_options_of_other_commands() {
        let wrong: [&[&str]; 13] = [
            &["toggle", "--window"],
            &["toggle", "--hidden"],
            &["quit", "--config", "a.kdl"],
            &["quit", "now"],
            &["restart", "now"],
            &["about", "now"],
            &["version", "--config", "a.kdl"],
            &["version", "now"],
            &["--hidden", "toggle"],
            &["--window", "quit"],
            &["--window", "restart"],
            &["--window", "about"],
            &["--window", "version"],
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
    // Simulates a file named in either mode, in either form of the option,
    // named twice, and named by a path that is not UTF-8, which reaches
    // the file system as it is.
    #[test]
    fn reads_the_config_option() {
        // The option names the file, before or after --window, with the
        // path as the next argument or after `=`.
        assert_eq!(
            options(&["--config", "/a/b.kdl"]).config,
            Some(PathBuf::from("/a/b.kdl"))
        );
        assert_eq!(
            options(&["--window", "--config=b.kdl"]),
            Options {
                mode: Mode::Window,
                config: Some(PathBuf::from("b.kdl")),
            }
        );
        // A file named twice is a mistake.
        let twice = ["--config", "a.kdl", "--config", "b.kdl"];
        assert_eq!(kind(&twice), ErrorKind::ArgumentConflict);
        // A path with a byte that is not UTF-8 is kept as it is.
        let path = OsString::from_vec(b"/tmp/\xff.kdl".to_vec());
        let args = [
            OsString::from("rappel"),
            OsString::from("--config"),
            path.clone(),
        ];
        let cli = Cli::try_parse_from(args).unwrap();
        assert_eq!(cli.config(), Some(Path::new(&path)));
    }

    // Exercises the option without its path.
    // Simulates the path left out at the end, and an option in its place.
    #[test]
    fn rejects_the_config_option_without_a_path() {
        // The option at the end has no path.
        assert_eq!(kind(&["--config"]), ErrorKind::InvalidValue);
        // An option where the path should be is not one.
        assert_eq!(kind(&["--config", "--window"]), ErrorKind::InvalidValue);
    }

    // Exercises the commands of rappel config.
    // Simulates a user who asks for the defaults, and one who runs rappel
    // without a command.
    #[test]
    fn reads_the_config_commands() {
        // config defaults asks for the defaults.
        assert_eq!(
            command(&["config", "defaults"]),
            Some(Command::Config {
                command: ConfigCommand::Defaults,
            })
        );
        // No command runs rappel.
        assert_eq!(command(&[]), None);
    }

    // Exercises the rejection of a wrong config command.
    // Simulates a missing command, the option form of vision 15 before it
    // became a command, a misspelled command, and arguments after the
    // command or before config.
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
        // An argument after the command, or config after an option, is a
        // mistake.
        let extra: [&[&str]; 2] = [
            &["config", "defaults", "--window"],
            &["--window", "config", "defaults"],
        ];
        for args in extra {
            assert!(cli(args).is_err(), "{args:?}");
        }
    }

    // Exercises the commands of rappel terminfo.
    // Simulates a user who prints the entry, one who installs it where
    // ncurses looks first and one who names another directory, even -, a
    // misspelled command, wrong arguments to install, and terminfo after
    // an option.
    #[test]
    fn reads_the_terminfo_commands() {
        // terminfo alone prints the entry.
        assert_eq!(
            command(&["terminfo"]),
            Some(Command::Terminfo { command: None })
        );
        // install installs it in /etc/terminfo, or in the directory that
        // follows.
        let install = |dir: &str| {
            Some(Command::Terminfo {
                command: Some(TerminfoCommand::Install {
                    dir: PathBuf::from(dir),
                }),
            })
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
