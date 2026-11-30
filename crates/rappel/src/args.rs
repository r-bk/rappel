use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

use rappel_text::RasterKind;

use crate::errors::ArgsError;

const TOKENS: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
const HELP: [&str; 2] = ["-h", "--help"];
const TERMINFO_DIR: &str = "/etc/terminfo";

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Run(Options),
    Quit,
    Restart,
    Defaults,
    Help,
    About,
    Version,
    Terminfo,
    InstallTerminfo(PathBuf),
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

impl Command {
    pub fn parse(args: &[OsString]) -> Result<Command, ArgsError<'_>> {
        if args.iter().any(|arg| HELP.iter().any(|help| arg == help)) {
            return Ok(Command::Help);
        }
        match args {
            [config, rest @ ..] if config == "config" => Command::config(rest),
            [toggle, rest @ ..] if toggle == "toggle" => {
                Options::parse(rest, Mode::Toggle).map(Command::Run)
            }
            [quit, rest @ ..] if quit == "quit" => alone(Command::Quit, rest),
            [restart, rest @ ..] if restart == "restart" => alone(Command::Restart, rest),
            [about, rest @ ..] if about == "about" => alone(Command::About, rest),
            [version, rest @ ..] if version == "version" => alone(Command::Version, rest),
            [terminfo, rest @ ..] if terminfo == "terminfo" => Command::terminfo(rest),
            _ => Options::parse(args, Mode::Show).map(Command::Run),
        }
    }

    fn config(args: &[OsString]) -> Result<Command, ArgsError<'_>> {
        match args {
            [] => ArgsError::NoCommand.into(),
            [command, extra @ ..] if command == "defaults" => match extra {
                [] => Ok(Command::Defaults),
                [arg, ..] => ArgsError::NoSuchOption { arg }.into(),
            },
            [command, ..] => ArgsError::NoSuchCommand { command }.into(),
        }
    }

    fn terminfo(args: &[OsString]) -> Result<Command, ArgsError<'_>> {
        match args {
            [] => Ok(Command::Terminfo),
            [command, rest @ ..] if command == "install" => match rest {
                [] => Ok(Command::InstallTerminfo(PathBuf::from(TERMINFO_DIR))),
                [dir, extra @ ..] if !dir.as_encoded_bytes().starts_with(b"-") => match extra {
                    [] => Ok(Command::InstallTerminfo(PathBuf::from(dir))),
                    [arg, ..] => ArgsError::NoSuchOption { arg }.into(),
                },
                [arg, ..] => ArgsError::NoSuchOption { arg }.into(),
            },
            [command, ..] => ArgsError::NoSuchCommand { command }.into(),
        }
    }
}

fn alone(command: Command, rest: &[OsString]) -> Result<Command, ArgsError<'_>> {
    match rest {
        [] => Ok(command),
        [arg, ..] => ArgsError::NoSuchOption { arg }.into(),
    }
}

impl Options {
    fn parse(args: &[OsString], command: Mode) -> Result<Options, ArgsError<'_>> {
        let mut options = Options {
            mode: command,
            config: None,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let mode = match arg.to_str() {
                Some("--hidden") => Some(Mode::Hidden),
                Some("--window") => Some(Mode::Window),
                _ => None,
            };
            if let (Some(mode), true) = (mode, command == Mode::Show) {
                if options.mode != Mode::Show && options.mode != mode {
                    return ArgsError::ConflictingOptions.into();
                }
                options.mode = mode;
                continue;
            }
            if arg != "--config" {
                return ArgsError::NoSuchOption { arg }.into();
            }
            let value = args.next();
            let Some(path) = value.filter(|path| !path.as_encoded_bytes().starts_with(b"--"))
            else {
                return ArgsError::NoValue.into();
            };
            options.config = Some(PathBuf::from(path));
        }
        Ok(options)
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

    use super::*;
    use crate::errors::{ErrorKind, kind::*};

    fn command(args: &[&str]) -> Result<Command, ErrorKind> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        Command::parse(&args).map_err(|e| e.kind())
    }

    fn parse_error(args: &[&str]) -> ErrorKind {
        command(args).unwrap_err()
    }

    fn text(args: &[&str]) -> String {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        Command::parse(&args).unwrap_err().to_string()
    }

    fn parse(args: &[&str]) -> Result<Options, ErrorKind> {
        match command(args)? {
            Command::Run(options) => Ok(options),
            command => panic!("{command:?} is not a run"),
        }
    }

    // Exercises the rejection of a wrong command line.
    // Simulates unknown options, among them --opacity and --monitor, whose
    // settings moved to config.kdl, and --remap, which rappel no longer
    // has.
    #[test]
    fn rejects_wrong_options() {
        for arg in ["--tabs", "--opacity", "--monitor", "--remap", "0.8"] {
            assert_eq!(parse(&[arg]).unwrap_err(), NO_SUCH_OPTION);
        }
        assert_eq!(
            parse(&["--window", "--opacity", "0.8"]).unwrap_err(),
            NO_SUCH_OPTION
        );
    }

    // Exercises an argument that is not UTF-8.
    // Simulates a byte of a legacy encoding on the command line, which
    // rappel reads as the system gives it.
    #[test]
    fn rejects_an_argument_that_is_not_utf8() {
        // The argument is an option that rappel does not have.
        let args = [OsString::from_vec(b"--\xff".to_vec())];
        let error = Command::parse(&args).unwrap_err();
        assert_eq!(error.kind(), NO_SUCH_OPTION);
        // The text names it with an escape for the byte.
        assert_eq!(error.to_string(), r#"no such option: "--\xFF""#);
    }

    // Exercises the text of each mistake, which rappel prints after
    // `rappel: `.
    // Simulates a misspelled option and command, a second directory for
    // terminfo install, config without its command, --config without its
    // path, and both flags of a start.
    #[test]
    fn names_the_wrong_argument() {
        // An argument that rappel does not know is quoted.
        assert_eq!(text(&["--tabs"]), r#"no such option: "--tabs""#);
        assert_eq!(
            text(&["config", "default"]),
            r#"no such command: "default""#
        );
        assert_eq!(text(&["terminfo", "now"]), r#"no such command: "now""#);
        assert_eq!(text(&["quit", "now"]), r#"no such option: "now""#);
        // Of two directories, the second is the wrong one.
        let two = ["terminfo", "install", "a", "b"];
        assert_eq!(text(&two), r#"no such option: "b""#);
        // The other mistakes have a text of their own.
        let other = [
            (&["config"][..], "config needs a command, such as defaults"),
            (&["--config"], "--config needs the path of a file"),
            (
                &["--hidden", "--window"],
                "--hidden and --window do not go together",
            ),
        ];
        for (args, expected) in other {
            assert_eq!(text(args), expected, "{args:?}");
        }
    }

    // Exercises the choice of window mode and of a hidden start.
    // Simulates rappel started without options, with --window, with
    // --hidden as its user unit starts it, with a flag given twice, and
    // with both flags.
    #[test]
    fn reads_the_window_and_hidden_flags() {
        // Without a flag rappel shows the band.
        assert_eq!(parse(&[]).unwrap().mode, Mode::Show);
        // Each flag picks its mode, also when given twice.
        assert_eq!(parse(&["--window"]).unwrap().mode, Mode::Window);
        assert_eq!(parse(&["--hidden"]).unwrap().mode, Mode::Hidden);
        assert_eq!(parse(&["--hidden", "--hidden"]).unwrap().mode, Mode::Hidden);
        // A window cannot start hidden, in either order.
        for args in [["--window", "--hidden"], ["--hidden", "--window"]] {
            assert_eq!(parse_error(&args), CONFLICTING_OPTIONS);
        }
    }

    // Exercises the commands that rappel forwards to the running rappel.
    // Simulates rappel toggle, as a custom shortcut runs it, with and
    // without a config file, and rappel quit.
    #[test]
    fn reads_toggle_and_quit() {
        // toggle is a run that toggles the band.
        assert_eq!(
            command(&["toggle"]).unwrap(),
            Command::Run(Options {
                mode: Mode::Toggle,
                config: None,
            })
        );
        // It takes the file that a rappel that it starts reads.
        let options = parse(&["toggle", "--config", "a.kdl"]).unwrap();
        assert_eq!(
            (options.mode, options.config),
            (Mode::Toggle, Some(PathBuf::from("a.kdl")))
        );
        // quit and restart take nothing.
        assert_eq!(command(&["quit"]).unwrap(), Command::Quit);
        assert_eq!(command(&["restart"]).unwrap(), Command::Restart);
    }

    // Exercises the option that asks for the usage.
    // Simulates a user who asks for it alone, after a command, after a
    // mistake, and in place of the path of --config.
    #[test]
    fn reads_the_help_option() {
        // Either form asks for the usage, wherever it stands.
        let asks: [&[&str]; 6] = [
            &["-h"],
            &["--help"],
            &["toggle", "--help"],
            &["terminfo", "install", "-h"],
            &["--tabs", "--help"],
            &["--config", "-h"],
        ];
        for args in asks {
            assert_eq!(command(args).unwrap(), Command::Help, "{args:?}");
        }
        // Another word that starts like it is a mistake.
        assert_eq!(parse_error(&["--helps"]), NO_SUCH_OPTION);
    }

    // Exercises the commands that print the version and the lines of
    // About.
    // Simulates a script that compares versions, and a user who asks which
    // build of rappel the command runs.
    #[test]
    fn reads_the_version_and_about_commands() {
        assert_eq!(command(&["version"]).unwrap(), Command::Version);
        assert_eq!(command(&["about"]).unwrap(), Command::About);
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
            assert_eq!(parse_error(args), NO_SUCH_OPTION, "{args:?}");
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
    // Simulates a file named in either mode, named twice, and named by a
    // path that is not UTF-8, which reaches the file system as it is.
    #[test]
    fn reads_the_config_option() {
        // The option names the file, before or after --window.
        let options = parse(&["--config", "/a/b.kdl"]).unwrap();
        assert_eq!(options.config, Some(PathBuf::from("/a/b.kdl")));
        let options = parse(&["--window", "--config", "b.kdl"]).unwrap();
        assert_eq!(
            (options.mode, options.config),
            (Mode::Window, Some(PathBuf::from("b.kdl")))
        );
        // The later of two names wins.
        let options = parse(&["--config", "a.kdl", "--config", "b.kdl"]).unwrap();
        assert_eq!(options.config, Some(PathBuf::from("b.kdl")));
        // A path with a byte that is not UTF-8 is kept as it is.
        let path = OsString::from_vec(b"/tmp/\xff.kdl".to_vec());
        let args = [OsString::from("--config"), path.clone()];
        let Command::Run(options) = Command::parse(&args).unwrap() else {
            panic!("--config is not a run");
        };
        assert_eq!(options.config, Some(PathBuf::from(path)));
    }

    // Exercises the option without its path.
    // Simulates the path left out at the end, and an option in its place.
    #[test]
    fn rejects_the_config_option_without_a_path() {
        // The option at the end has no path.
        assert_eq!(parse_error(&["--config"]), NO_VALUE);
        // An option where the path should be is not one.
        assert_eq!(parse_error(&["--config", "--window"]), NO_VALUE);
    }

    // Exercises the commands of rappel config.
    // Simulates a user who asks for the defaults, and one who runs rappel
    // without a command.
    #[test]
    fn reads_the_config_commands() {
        // config defaults asks for the defaults.
        assert_eq!(command(&["config", "defaults"]).unwrap(), Command::Defaults);
        // No command runs rappel.
        assert_eq!(
            command(&[]).unwrap(),
            Command::Run(Options {
                mode: Mode::Show,
                config: None,
            })
        );
    }

    // Exercises the rejection of a wrong config command.
    // Simulates a missing command, the option form of vision 15 before it
    // became a command, a misspelled command, and arguments after the
    // command or before config.
    #[test]
    fn rejects_wrong_config_commands() {
        // config alone lacks its command.
        assert_eq!(command(&["config"]).unwrap_err(), NO_COMMAND);
        // The option form and a misspelled command are unknown commands.
        for wrong in ["--defaults", "default"] {
            assert_eq!(command(&["config", wrong]).unwrap_err(), NO_SUCH_COMMAND);
        }
        // An argument after the command, or config after an option, is an
        // unknown option.
        let extra: [&[&str]; 2] = [
            &["config", "defaults", "--window"],
            &["--window", "config", "defaults"],
        ];
        for args in extra {
            assert_eq!(command(args).unwrap_err(), NO_SUCH_OPTION);
        }
    }

    // Exercises the commands of rappel terminfo.
    // Simulates a user who prints the entry, one who installs it where
    // ncurses looks first and one who names another directory, a
    // misspelled command, wrong arguments to install, and terminfo after
    // an option.
    #[test]
    fn reads_the_terminfo_commands() {
        // terminfo alone prints the entry.
        assert_eq!(command(&["terminfo"]).unwrap(), Command::Terminfo);
        // install installs it in /etc/terminfo, or in the directory that
        // follows.
        assert_eq!(
            command(&["terminfo", "install"]).unwrap(),
            Command::InstallTerminfo(PathBuf::from("/etc/terminfo"))
        );
        assert_eq!(
            command(&["terminfo", "install", "/usr/share/terminfo"]).unwrap(),
            Command::InstallTerminfo(PathBuf::from("/usr/share/terminfo"))
        );
        // A misspelled command is unknown.
        for wrong in ["--install", "now"] {
            assert_eq!(command(&["terminfo", wrong]).unwrap_err(), NO_SUCH_COMMAND);
        }
        // An option in place of the directory, a second directory, and
        // terminfo after an option are unknown options.
        let wrong: [&[&str]; 4] = [
            &["terminfo", "install", "--dir"],
            &["terminfo", "install", "-"],
            &["terminfo", "install", "a", "b"],
            &["--window", "terminfo"],
        ];
        for args in wrong {
            assert_eq!(command(args).unwrap_err(), NO_SUCH_OPTION, "{args:?}");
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
