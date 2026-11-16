use rappel_config::{Config, Group};
use rappel_linux::Placement;

const OPACITY: f64 = 1.0;

pub const DEFAULTS: &str = r#"placement {
    edge "top"
    monitor "auto"
    width "80%"
    height "80%"
    align "center"
    gap 0
}
opacity 1.0
"#;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub opacity: f64,
    pub placement: Placement,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            opacity: OPACITY,
            placement: Placement::default(),
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let Some(path) = rappel_config::path() else {
            tracing::warn!(
                "neither XDG_CONFIG_HOME nor HOME is an absolute path, so rappel reads no config file"
            );
            return Settings::default();
        };
        tracing::info!(path = %path.display(), "rappel reads its settings from this file, if it exists");
        let Ok(Some(config)) = Config::load(&path) else {
            return Settings::default();
        };
        let settings = Settings::read(&config.root());
        for problem in config.problems() {
            tracing::warn!("{}:{problem}", path.display());
        }
        settings
    }

    pub fn read(root: &Group<'_>) -> Settings {
        Settings {
            opacity: root
                .setting("opacity")
                .and_then(|value| value.number(0.0..=1.0))
                .unwrap_or(OPACITY),
            placement: Placement::read(root),
        }
    }
}

#[cfg(test)]
mod tests {
    use rappel_linux::{Align, Anchor};

    use super::*;

    fn read(text: &str) -> (Settings, Vec<String>) {
        let config = Config::parse(text.as_bytes());
        let settings = Settings::read(&config.root());
        let problems = config.problems().iter().map(ToString::to_string).collect();
        (settings, problems)
    }

    // Exercises the settings of a file without any.
    // Simulates a user who never wrote a config file.
    #[test]
    fn keeps_the_defaults_without_settings() {
        // An empty file leaves every default, without a problem.
        assert_eq!(read(""), (Settings::default(), vec![]));
    }

    // Exercises the text that `rappel config defaults` prints.
    // Simulates a user who copies it into config.kdl: it reads back as the
    // defaults that rappel takes, without a problem.
    #[test]
    fn prints_the_defaults_that_rappel_takes() {
        // The text reads as the defaults, without a problem.
        assert_eq!(read(DEFAULTS), (Settings::default(), vec![]));
    }

    // Exercises every setting that rappel reads.
    // Simulates a translucent band that rises from the bottom.
    #[test]
    fn reads_the_opacity_and_the_placement() {
        // Read an opacity and two settings of the placement.
        let (settings, problems) = read("opacity 0.8\nplacement edge=\"bottom\" align=\"left\"");
        // Each one is taken, without a problem.
        assert_eq!(settings.opacity, 0.8);
        assert_eq!(settings.placement.edge, Anchor::Bottom);
        assert_eq!(settings.placement.align, Align::Left);
        assert_eq!(problems, Vec::<String>::new());
    }

    // Exercises wrong and unknown settings.
    // Simulates an opacity out of range and a misspelled setting, which
    // keep the defaults and are reported.
    #[test]
    fn reports_wrong_and_unknown_settings() {
        // Read an opacity out of range and two misspelled settings.
        let (settings, problems) = read("opacity 2\nopactiy 0.5\nplacement heigth=\"50%\"");
        // Every setting keeps its default, and each mistake is reported at
        // its place.
        assert_eq!(settings, Settings::default());
        assert_eq!(
            problems,
            [
                "1:9: opacity takes a number from 0 to 1",
                "2:1: opactiy is not a setting",
                "3:11: heigth is not a setting of placement",
            ]
        );
    }
}
