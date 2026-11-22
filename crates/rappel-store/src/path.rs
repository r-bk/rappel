use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

const FILE: &str = "rappel/rappel.db";

pub fn path() -> Option<PathBuf> {
    path_from(env::var_os("XDG_STATE_HOME"), env::var_os("HOME"))
}

fn path_from(state: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    let absolute = |value: OsString| Some(PathBuf::from(value)).filter(|path| path.is_absolute());
    match state.and_then(absolute) {
        Some(state) => Some(state.join(FILE)),
        None => home
            .and_then(absolute)
            .map(|home| home.join(Path::new(".local/state")).join(FILE)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises where the store lies.
    // Simulates a session with XDG_STATE_HOME, one without it, one with it
    // empty or relative, which the XDG Base Directory spec counts as unset,
    // and one without HOME either.
    #[test]
    fn follows_xdg_state_home() {
        let some = |value: &str| Some(OsString::from(value));
        // XDG_STATE_HOME holds the store.
        assert_eq!(
            path_from(some("/state"), some("/home/me")),
            Some(PathBuf::from("/state/rappel/rappel.db"))
        );
        // Without it, or with it empty or relative, ~/.local/state does.
        let home = Some(PathBuf::from("/home/me/.local/state/rappel/rappel.db"));
        assert_eq!(path_from(None, some("/home/me")), home);
        assert_eq!(path_from(some(""), some("/home/me")), home);
        assert_eq!(path_from(some("state"), some("/home/me")), home);
        // Without an absolute HOME either, there is no store.
        assert_eq!(path_from(None, None), None);
        assert_eq!(path_from(None, some("me")), None);
    }
}
