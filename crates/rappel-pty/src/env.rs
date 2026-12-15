use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

use nix::unistd::{Uid, User};

const SET: [(&str, &str); 2] = [("COLORTERM", "truecolor"), ("TERM_PROGRAM", "rappel")];
const SYSTEM_TERMINFO: [&str; 3] = ["/etc/terminfo", "/lib/terminfo", "/usr/share/terminfo"];

const TOKEN: &str = "OSC7577_TOKEN";

const REMOVED: [&str; 32] = [
    "XDG_ACTIVATION_TOKEN",
    "DESKTOP_STARTUP_ID",
    "TERM_PROGRAM_VERSION",
    "TERMINAL_NAME",
    "TERMINAL_VERSION_STRING",
    "TERMINAL_VERSION_TRIPLE",
    "XTERM_SHELL",
    "XTERM_VERSION",
    "XTERM_LOCALE",
    "MLTERM",
    "ZUTTY_VERSION",
    "GHOSTTY_BIN_DIR",
    "GHOSTTY_SHELL_INTEGRATION_NO_SUDO",
    "GHOSTTY_RESOURCES_DIR",
    "KITTY_WINDOW_ID",
    "KITTY_PID",
    "KITTY_PUBLIC_KEY",
    "KITTY_INSTALLATION_DIR",
    "CONTOUR_PROFILE",
    "WEZTERM_PANE",
    "WEZTERM_EXECUTABLE",
    "WEZTERM_CONFIG_FILE",
    "WEZTERM_EXECUTABLE_DIR",
    "WEZTERM_UNIX_SOCKET",
    "WEZTERM_CONFIG_DIR",
    "ALACRITTY_LOG",
    "ALACRITTY_WINDOW_ID",
    "ALACRITTY_SOCKET",
    "VTE_VERSION",
    "GNOME_TERMINAL_SERVICE",
    "GNOME_TERMINAL_SCREEN",
    TOKEN,
];

pub fn auto_term() -> &'static str {
    installed(&SYSTEM_TERMINFO.map(Path::new))
}

fn installed(dirs: &[&Path]) -> &'static str {
    match dirs.iter().any(|dir| dir.join("x/xterm-rappel").is_file()) {
        true => "xterm-rappel",
        false => "xterm-256color",
    }
}

pub(crate) fn child_env(
    env: Vec<(OsString, OsString)>,
    program: &Path,
    term: &str,
    token: Option<&str>,
) -> Vec<(OsString, OsString)> {
    env.into_iter()
        .filter(|(name, _)| kept(name))
        .chain([("TERM".into(), term.into())])
        .chain(SET.map(|(name, value)| (name.into(), value.into())))
        .chain([("SHELL".into(), program.as_os_str().to_owned())])
        .chain(token.map(|token| (TOKEN.into(), token.into())))
        .collect()
}

fn kept(name: &OsStr) -> bool {
    let set = SET.iter().map(|&(set, _)| set);
    !REMOVED
        .iter()
        .copied()
        .chain(set)
        .chain(["TERM", "SHELL"])
        .any(|other| name == OsStr::new(other))
}

pub(crate) fn program(env: &[(OsString, OsString)]) -> PathBuf {
    let shell = env
        .iter()
        .find(|(name, _)| name == "SHELL")
        .map(|(_, shell)| shell.as_os_str());
    pick(shell, passwd_shell)
}

fn pick(shell: Option<&OsStr>, passwd_shell: impl FnOnce() -> Option<PathBuf>) -> PathBuf {
    match shell {
        Some(shell) if !shell.is_empty() => PathBuf::from(shell),
        _ => passwd_shell().unwrap_or_else(|| PathBuf::from("/bin/sh")),
    }
}

fn passwd_shell() -> Option<PathBuf> {
    let uid = Uid::current();
    match User::from_uid(uid) {
        Ok(Some(user)) => Some(user.shell).filter(|shell| !shell.as_os_str().is_empty()),
        Ok(None) => {
            tracing::warn!(%uid, "the user has no passwd entry");
            None
        }
        Err(error) => {
            tracing::warn!(%uid, %error, "cannot read the passwd entry");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, process::Command};

    use super::*;

    fn env(vars: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        vars.iter()
            .map(|&(name, value)| (name.into(), value.into()))
            .collect()
    }

    fn passwd(shell: &str) -> impl FnOnce() -> Option<PathBuf> {
        move || Some(PathBuf::from(shell))
    }

    // Exercises the choice of the program to run. Simulates an environment
    // that names a shell other than the one of the passwd entry.
    #[test]
    fn the_program_is_the_shell_in_the_environment() {
        // Pass zsh in SHELL while the passwd entry names bash.
        let shell = OsStr::new("/usr/bin/zsh");
        assert_eq!(
            pick(Some(shell), passwd("/bin/bash")),
            PathBuf::from("/usr/bin/zsh")
        );
    }

    // Exercises the fallback to the passwd entry. Simulates environments
    // without a usable SHELL.
    #[test]
    fn the_program_is_the_passwd_shell_without_a_shell_in_the_environment() {
        // Leave SHELL out.
        assert_eq!(pick(None, passwd("/bin/bash")), PathBuf::from("/bin/bash"));
        // Set SHELL to an empty value, which names no program.
        let empty = OsStr::new("");
        assert_eq!(
            pick(Some(empty), passwd("/bin/bash")),
            PathBuf::from("/bin/bash")
        );
    }

    // Exercises the last fallback. Simulates a user without a passwd entry,
    // or with an empty shell in it, which passwd(5) runs as /bin/sh.
    #[test]
    fn the_program_is_sh_without_a_passwd_shell() {
        // Leave SHELL out and give no shell from the passwd entry.
        assert_eq!(pick(None, || None), PathBuf::from("/bin/sh"));
    }

    // Exercises the lookup of the passwd entry. Simulates the user who runs
    // the tests, whose entry getent reads through NSS too.
    #[test]
    fn the_passwd_shell_is_the_one_of_the_current_user() {
        // Read the seventh field of the entry with getent.
        let uid = Uid::current().to_string();
        let entry = Command::new("getent")
            .args(["passwd", &uid])
            .output()
            .unwrap();
        let entry = String::from_utf8(entry.stdout).unwrap();
        let shell = entry.trim_end().rsplit(':').next().unwrap();
        // Compare it with the shell of the lookup, empty when it has none.
        let found = passwd_shell().unwrap_or_default();
        assert_eq!(found, PathBuf::from(shell));
    }

    // Exercises the variables that the shell gets from rappel. Simulates
    // rappel started from another terminal, whose TERM, COLORTERM and
    // TERM_PROGRAM it inherited.
    #[test]
    fn the_shell_gets_the_term_and_colorterm_of_rappel() {
        // Pass the TERM, COLORTERM and TERM_PROGRAM of another terminal and
        // a variable of the user.
        let inherited = env(&[
            ("TERM", "foot"),
            ("HOME", "/home/user"),
            ("COLORTERM", "24bit"),
            ("TERM_PROGRAM", "other"),
            ("SHELL", "/bin/sh"),
        ]);
        let child = child_env(inherited, Path::new("/bin/sh"), "xterm-rappel", None);
        // Check that the variables of rappel replace the inherited ones,
        // and that the others stay.
        let expected = env(&[
            ("HOME", "/home/user"),
            ("TERM", "xterm-rappel"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "rappel"),
            ("SHELL", "/bin/sh"),
        ]);
        assert_eq!(child, expected);
    }

    // Exercises the variables that the shell loses. Simulates rappel started
    // from another terminal, and through an activation by GNOME Shell.
    #[test]
    fn the_shell_loses_the_variables_of_other_terminals() {
        // Pass every removed variable, a variable to keep, and the
        // activation variables and VTE_VERSION by name too.
        let mut vars: Vec<(&str, &str)> = REMOVED.iter().map(|&name| (name, "1")).collect();
        vars.extend([
            ("XDG_ACTIVATION_TOKEN", "token"),
            ("DESKTOP_STARTUP_ID", "id"),
            ("VTE_VERSION", "8401"),
            ("LANG", "C.UTF-8"),
        ]);
        let child = child_env(env(&vars), Path::new("/bin/sh"), "xterm-256color", None);
        // Check that only the kept variable and those of rappel are left.
        let expected = env(&[
            ("LANG", "C.UTF-8"),
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "rappel"),
            ("SHELL", "/bin/sh"),
        ]);
        assert_eq!(child, expected);
    }

    // Exercises the token of program resume. Simulates rappel started from
    // a terminal that sets OSC7577_TOKEN, with a token of its own for the
    // tab and without one.
    #[test]
    fn the_shell_gets_the_token_of_its_tab_alone() {
        // Pass the token of the other terminal with a token of rappel.
        let vars = env(&[("OSC7577_TOKEN", "other"), ("LANG", "C.UTF-8")]);
        let child = child_env(
            vars.clone(),
            Path::new("/bin/sh"),
            "xterm-256color",
            Some("own"),
        );
        // Check that the shell gets rappel's token alone.
        let expected = env(&[
            ("LANG", "C.UTF-8"),
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "rappel"),
            ("SHELL", "/bin/sh"),
            ("OSC7577_TOKEN", "own"),
        ]);
        assert_eq!(child, expected);
        // Without a token of rappel the shell gets none.
        let child = child_env(vars, Path::new("/bin/sh"), "xterm-256color", None);
        assert!(child.iter().all(|(name, _)| name != "OSC7577_TOKEN"));
    }

    // Exercises the SHELL of the shell. Simulates environments in which
    // rappel took the shell from the passwd entry.
    #[test]
    fn the_shell_gets_the_program_as_its_shell() {
        // Leave SHELL out, and check that the shell gets the program.
        let child = child_env(
            env(&[("HOME", "/home/user")]),
            Path::new("/bin/bash"),
            "xterm-256color",
            None,
        );
        let expected = env(&[
            ("HOME", "/home/user"),
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "rappel"),
            ("SHELL", "/bin/bash"),
        ]);
        assert_eq!(child, expected);
        // Pass an empty SHELL, and check that the program replaces it.
        let child = child_env(
            env(&[("SHELL", "")]),
            Path::new("/bin/bash"),
            "xterm-256color",
            None,
        );
        let expected = env(&[
            ("TERM", "xterm-256color"),
            ("COLORTERM", "truecolor"),
            ("TERM_PROGRAM", "rappel"),
            ("SHELL", "/bin/bash"),
        ]);
        assert_eq!(child, expected);
    }

    // Exercises the TERM that rappel picks by itself. Simulates a system
    // without rappel's terminfo entry, one with the entry of another
    // terminal, and one with rappel's in the second directory that ncurses
    // searches.
    #[test]
    fn the_term_is_xterm_rappel_where_its_entry_is_installed() {
        let root = std::env::temp_dir().join(format!("rappel-pty-terminfo-{}", std::process::id()));
        let dirs = [root.join("etc"), root.join("share")];
        let dirs = dirs.each_ref().map(PathBuf::as_path);
        // Without the entry the shell gets xterm's TERM.
        assert_eq!(installed(&dirs), "xterm-256color");
        // The entry of another terminal does not count.
        fs::create_dir_all(dirs[1].join("x")).unwrap();
        fs::write(dirs[1].join("x/xterm-kitty"), b"").unwrap();
        assert_eq!(installed(&dirs), "xterm-256color");
        // rappel's entry in the second directory gives rappel's TERM.
        fs::write(dirs[1].join("x/xterm-rappel"), b"").unwrap();
        assert_eq!(installed(&dirs), "xterm-rappel");
        fs::remove_dir_all(&root).unwrap();
    }

    // Exercises the program of a whole environment. Simulates the
    // environment of rappel, in which SHELL may be missing.
    #[test]
    fn the_program_comes_from_the_environment_first() {
        // Pass SHELL among other variables, which wins over the passwd
        // entry.
        let named = env(&[("HOME", "/home/user"), ("SHELL", "/usr/bin/fish")]);
        assert_eq!(program(&named), PathBuf::from("/usr/bin/fish"));
        // Leave it out, which falls back to the passwd entry.
        let fallback = passwd_shell().unwrap_or_else(|| PathBuf::from("/bin/sh"));
        assert_eq!(program(&env(&[("HOME", "/home/user")])), fallback);
    }
}
