use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

use nix::unistd::{Uid, User};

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
    use std::process::Command;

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
