use std::ffi::OsStr;

use rappel_text::RasterKind;

use crate::{Error, errors::kind::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub opacity: f64,
    pub remap: bool,
    pub monitor: Option<String>,
    pub window: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Options, Error> {
        let mut options = Options {
            opacity: 1.0,
            remap: false,
            monitor: None,
            window: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if arg == "--remap" {
                options.remap = true;
                continue;
            }
            if arg == "--window" {
                options.window = true;
                continue;
            }
            if arg != "--opacity" && arg != "--monitor" {
                tracing::warn!(arg, "rappel has no such option");
                return NO_SUCH_OPTION.into();
            }
            let Some(value) = args.next().filter(|value| !value.starts_with("--")) else {
                tracing::warn!(arg, "the option needs a value");
                return NO_VALUE.into();
            };
            if arg == "--monitor" {
                options.monitor = Some(value.clone());
                continue;
            }
            options.opacity = match value.parse::<f64>() {
                Ok(opacity) if (0.0..=1.0).contains(&opacity) => opacity,
                _ => {
                    tracing::warn!(value, "--opacity takes a number from 0 to 1");
                    return BAD_VALUE.into();
                }
            };
        }
        if options.window && (options.remap || options.monitor.is_some()) {
            tracing::warn!(
                "--window opens a window of its own, so it takes no --remap or --monitor"
            );
            return CONFLICTING_OPTIONS.into();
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
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, Error> {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        Options::parse(&args)
    }

    // Exercises the options of the command line.
    // Simulates rappel started without options, and with an opacity.
    #[test]
    fn reads_the_opacity() {
        // Without options the band is opaque.
        assert_eq!(parse(&[]).unwrap().opacity, 1.0);
        // An opacity in range is taken as it is, the bounds included.
        assert_eq!(parse(&["--opacity", "0.8"]).unwrap().opacity, 0.8);
        assert_eq!(parse(&["--opacity", "0"]).unwrap().opacity, 0.0);
        assert_eq!(parse(&["--opacity", "1"]).unwrap().opacity, 1.0);
    }

    // Exercises the choice of how rappel hides and shows the band.
    // Simulates rappel started without options, and with --remap alone and
    // beside an opacity.
    #[test]
    fn reads_the_remap_flag() {
        // Without the flag rappel minimizes its window.
        assert!(!parse(&[]).unwrap().remap);
        // The flag makes rappel recreate its window, before or after an
        // opacity.
        assert!(parse(&["--remap"]).unwrap().remap);
        let options = parse(&["--opacity", "0.5", "--remap"]).unwrap();
        assert_eq!((options.opacity, options.remap), (0.5, true));
        let options = parse(&["--remap", "--opacity", "0.5"]).unwrap();
        assert_eq!((options.opacity, options.remap), (0.5, true));
    }

    // Exercises the choice of the monitor that shows the band.
    // Simulates rappel started without options, and with a monitor named
    // beside other options.
    #[test]
    fn reads_the_monitor() {
        // Without the option the compositor picks the monitor.
        assert_eq!(parse(&[]).unwrap().monitor, None);
        // The option names the monitor by its connector, before or after
        // other options.
        let options = parse(&["--monitor", "DP-1", "--remap"]).unwrap();
        assert_eq!(options.monitor.as_deref(), Some("DP-1"));
        assert!(options.remap);
        let options = parse(&["--opacity", "0.5", "--monitor", "HDMI-1"]).unwrap();
        assert_eq!(options.monitor.as_deref(), Some("HDMI-1"));
        assert_eq!(options.opacity, 0.5);
    }

    // Exercises the rejection of a wrong command line.
    // Simulates a missing value, an option in place of a value, values out
    // of range or not numbers, and an unknown option.
    #[test]
    fn rejects_wrong_options() {
        // An option without its value.
        assert_eq!(parse(&["--opacity"]).unwrap_err().kind(), NO_VALUE);
        assert_eq!(parse(&["--monitor"]).unwrap_err().kind(), NO_VALUE);
        // An option where a value should be, which a value cannot start
        // with.
        assert_eq!(
            parse(&["--monitor", "--remap"]).unwrap_err().kind(),
            NO_VALUE
        );
        assert_eq!(
            parse(&["--opacity", "--remap"]).unwrap_err().kind(),
            NO_VALUE
        );
        // Values outside 0 to 1, and values that are not numbers.
        for value in ["1.5", "-0.1", "NaN", "half"] {
            assert_eq!(parse(&["--opacity", value]).unwrap_err().kind(), BAD_VALUE);
        }
        // An option rappel does not have.
        assert_eq!(parse(&["--tabs"]).unwrap_err().kind(), NO_SUCH_OPTION);
    }

    // Exercises the choice of window mode.
    // Simulates rappel started without options, with --window beside an
    // opacity, and with --window beside the options of the band.
    #[test]
    fn reads_the_window_flag() {
        // Without the flag rappel shows the band.
        assert!(!parse(&[]).unwrap().window);
        // The flag opens a window, before or after an opacity.
        assert!(parse(&["--window"]).unwrap().window);
        let options = parse(&["--opacity", "0.5", "--window"]).unwrap();
        assert_eq!((options.opacity, options.window), (0.5, true));
        // The options that place and hide the band do not go with it.
        let conflicts: [&[&str]; 3] = [
            &["--window", "--remap"],
            &["--remap", "--window"],
            &["--window", "--monitor", "DP-1"],
        ];
        for args in conflicts {
            assert_eq!(parse(args).unwrap_err().kind(), CONFLICTING_OPTIONS);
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
