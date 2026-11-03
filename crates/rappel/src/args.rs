use crate::{Error, errors::kind::*};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub opacity: f64,
    pub remap: bool,
}

impl Options {
    pub fn parse(args: &[String]) -> Result<Options, Error> {
        let mut options = Options {
            opacity: 1.0,
            remap: false,
        };
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            if arg == "--remap" {
                options.remap = true;
                continue;
            }
            if arg != "--opacity" {
                tracing::warn!(arg, "rappel has no such option");
                return NO_SUCH_OPTION.into();
            }
            let Some(value) = args.next() else {
                tracing::warn!("--opacity needs a value");
                return NO_VALUE.into();
            };
            options.opacity = match value.parse::<f64>() {
                Ok(opacity) if (0.0..=1.0).contains(&opacity) => opacity,
                _ => {
                    tracing::warn!(value, "--opacity takes a number from 0 to 1");
                    return BAD_VALUE.into();
                }
            };
        }
        Ok(options)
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

    // Exercises the rejection of a wrong command line.
    // Simulates a missing value, values out of range or not numbers, and an
    // unknown option.
    #[test]
    fn rejects_wrong_options() {
        // An option without its value.
        assert_eq!(parse(&["--opacity"]).unwrap_err().kind(), NO_VALUE);
        // Values outside 0 to 1, and values that are not numbers.
        for value in ["1.5", "-0.1", "NaN", "half"] {
            assert_eq!(parse(&["--opacity", value]).unwrap_err().kind(), BAD_VALUE);
        }
        // An option rappel does not have.
        assert_eq!(parse(&["--window"]).unwrap_err().kind(), NO_SUCH_OPTION);
    }
}
