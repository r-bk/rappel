use std::{env, ffi::OsString, path::PathBuf};

pub fn path() -> Option<PathBuf> {
    path_from(env::var_os("XDG_CONFIG_HOME"), env::var_os("HOME"))
}

fn path_from(config_home: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |dir: Option<OsString>| dir.map(PathBuf::from).filter(|dir| dir.is_absolute());
    let dir = absolute(config_home).or_else(|| Some(absolute(home)?.join(".config")))?;
    Some(dir.join("rappel").join("config.kdl"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(value: &str) -> Option<OsString> {
        Some(value.into())
    }

    // Exercises the path under XDG_CONFIG_HOME.
    // Simulates a session that sets the variable, as the harness does.
    #[test]
    fn takes_the_config_home_first() {
        // Set both variables and check that the config home wins.
        let path = path_from(var("/xdg/config"), var("/home/user"));
        assert_eq!(path, Some("/xdg/config/rappel/config.kdl".into()));
    }

    // Exercises the fallback to HOME.
    // Simulates a session without XDG_CONFIG_HOME, or with it empty, as the
    // XDG Base Directory spec allows.
    #[test]
    fn falls_back_to_the_home_directory() {
        // Leave the config home unset, then empty.
        let expected = Some("/home/user/.config/rappel/config.kdl".into());
        assert_eq!(path_from(None, var("/home/user")), expected);
        assert_eq!(path_from(var(""), var("/home/user")), expected);
    }

    // Exercises the rejection of relative directories.
    // Simulates variables that the user set to relative paths, which the XDG
    // Base Directory spec says to ignore.
    #[test]
    fn ignores_relative_directories() {
        // A relative config home falls back to HOME.
        let path = path_from(var("config"), var("/home/user"));
        assert_eq!(path, Some("/home/user/.config/rappel/config.kdl".into()));
        // A relative HOME leaves no path.
        assert_eq!(path_from(None, var("home")), None);
    }

    // Exercises the case without any directory.
    // Simulates a process started with an empty environment.
    #[test]
    fn finds_no_path_without_directories() {
        // Leave both variables unset.
        assert_eq!(path_from(None, None), None);
    }
}
