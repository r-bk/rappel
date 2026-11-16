use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

use rappel_text::RasterKind;

use crate::{Error, errors::kind::*};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Run(Options),
    Defaults,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub window: bool,
    pub config: Option<PathBuf>,
}

impl Command {
    pub fn parse(args: &[OsString]) -> Result<Command, Error> {
        match args {
            [config, rest @ ..] if config == "config" => Command::config(rest),
            _ => Options::parse(args).map(Command::Run),
        }
    }

    fn config(args: &[OsString]) -> Result<Command, Error> {
        match args {
            [] => {
                tracing::warn!("rappel config needs a command, such as defaults");
                NO_COMMAND.into()
            }
            [command, extra @ ..] if command == "defaults" => match extra {
                [] => Ok(Command::Defaults),
                [arg, ..] => {
                    tracing::warn!(?arg, "rappel config defaults takes no option");
                    NO_SUCH_OPTION.into()
                }
            },
            [command, ..] => {
                tracing::warn!(?command, "rappel config has no such command");
                NO_SUCH_COMMAND.into()
            }
        }
    }
}

impl Options {
    pub fn parse(args: &[OsString]) -> Result<Options, Error> {
        let mut options = Options {
            window: false,
            config: None,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if arg == "--window" {
                options.window = true;
                continue;
            }
            if arg != "--config" {
                tracing::warn!(?arg, "rappel has no such option");
                return NO_SUCH_OPTION.into();
            }
            let value = args.next();
            let Some(path) = value.filter(|path| !path.as_encoded_bytes().starts_with(b"--"))
            else {
                tracing::warn!("--config needs the path of a file");
                return NO_VALUE.into();
            };
            options.config = Some(PathBuf::from(path));
        }
        Ok(options)
    }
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
    use crate::errors::ErrorKind;

    fn command(args: &[&str]) -> Result<Command, Error> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        Command::parse(&args)
    }

    fn parse_error(args: &[&str]) -> ErrorKind {
        command(args).unwrap_err().kind()
    }

    fn parse(args: &[&str]) -> Result<Options, Error> {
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
            assert_eq!(parse(&[arg]).unwrap_err().kind(), NO_SUCH_OPTION);
        }
        assert_eq!(
            parse(&["--window", "--opacity", "0.8"]).unwrap_err().kind(),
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
        assert_eq!(Command::parse(&args).unwrap_err().kind(), NO_SUCH_OPTION);
    }

    // Exercises the choice of window mode.
    // Simulates rappel started without options and with --window.
    #[test]
    fn reads_the_window_flag() {
        // Without the flag rappel shows the band.
        assert!(!parse(&[]).unwrap().window);
        // The flag opens a window.
        assert!(parse(&["--window"]).unwrap().window);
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
            (options.window, options.config),
            (true, Some(PathBuf::from("b.kdl")))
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
                window: false,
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
        assert_eq!(command(&["config"]).unwrap_err().kind(), NO_COMMAND);
        // The option form and a misspelled command are unknown commands.
        for wrong in ["--defaults", "default"] {
            assert_eq!(
                command(&["config", wrong]).unwrap_err().kind(),
                NO_SUCH_COMMAND
            );
        }
        // An argument after the command, or config after an option, is an
        // unknown option.
        let extra: [&[&str]; 2] = [
            &["config", "defaults", "--window"],
            &["--window", "config", "defaults"],
        ];
        for args in extra {
            assert_eq!(command(args).unwrap_err().kind(), NO_SUCH_OPTION);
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
