use std::{ffi::OsString, path::PathBuf};

pub(crate) fn program(env: &[(OsString, OsString)]) -> PathBuf {
    match env.iter().find(|(name, _)| name == "SHELL") {
        Some((_, shell)) if !shell.is_empty() => PathBuf::from(shell),
        _ => PathBuf::from("/bin/sh"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(vars: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        vars.iter()
            .map(|&(name, value)| (name.into(), value.into()))
            .collect()
    }

    // Exercises the choice of the program to run. Simulates an environment
    // that names a shell.
    #[test]
    fn the_program_is_the_shell_in_the_environment() {
        // Pass SHELL among other variables and check that it is chosen.
        let env = env(&[("HOME", "/home/user"), ("SHELL", "/usr/bin/zsh")]);
        assert_eq!(program(&env), PathBuf::from("/usr/bin/zsh"));
    }

    // Exercises the fallback to /bin/sh. Simulates environments without a
    // usable SHELL.
    #[test]
    fn the_program_is_sh_without_a_shell_in_the_environment() {
        // Leave SHELL out.
        assert_eq!(
            program(&env(&[("HOME", "/home/user")])),
            PathBuf::from("/bin/sh")
        );
        // Set SHELL to an empty value, which names no program.
        assert_eq!(program(&env(&[("SHELL", "")])), PathBuf::from("/bin/sh"));
    }
}
