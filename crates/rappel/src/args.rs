use std::ffi::OsStr;

use rappel_text::RasterKind;

use crate::{Error, errors::kind::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub window: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Options, Error> {
        let mut options = Options { window: false };
        for arg in args {
            if arg != "--window" {
                tracing::warn!(arg, "rappel has no such option");
                return NO_SUCH_OPTION.into();
            }
            options.window = true;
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

    // Exercises the choice of window mode.
    // Simulates rappel started without options and with --window.
    #[test]
    fn reads_the_window_flag() {
        // Without the flag rappel shows the band.
        assert!(!parse(&[]).unwrap().window);
        // The flag opens a window.
        assert!(parse(&["--window"]).unwrap().window);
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
