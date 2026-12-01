use std::{
    fs,
    io::{ErrorKind, Write},
    path::Path,
    process::{Command, Stdio},
};

use rustix::fs::{Access, access};

use crate::errors::CommandError;

pub fn install(dir: &Path) -> Result<(), CommandError<'_>> {
    let place = place(dir)?;
    let mut command = tic(dir, access(place, Access::WRITE_OK).is_ok());
    let mut child = command
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|error| CommandError::NoTic {
            program: command.get_program().to_string_lossy().into_owned(),
            error,
        })?;
    let written = child
        .stdin
        .take()
        .map(|mut stdin| stdin.write_all(rappel_vt::terminfo().as_bytes()));
    let status = child.wait();
    if let Some(Err(error)) = written {
        return CommandError::TicInputFailed { error }.into();
    }
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => CommandError::TicFailed { status }.into(),
        Err(error) => CommandError::TicLost { error }.into(),
    }
}

fn place(dir: &Path) -> Result<&Path, CommandError<'_>> {
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => Ok(dir),
        Ok(_) => CommandError::NotADirectory { dir }.into(),
        Err(error) if error.kind() == ErrorKind::NotFound => dir
            .parent()
            .map(|parent| match parent.as_os_str().is_empty() {
                true => Path::new("."),
                false => parent,
            })
            .filter(|parent| parent.is_dir())
            .ok_or(CommandError::NoParent { dir }),
        Err(error) => CommandError::NoDirectory { dir, error }.into(),
    }
}

fn tic(dir: &Path, writable: bool) -> Command {
    let mut command = match writable {
        true => Command::new("tic"),
        false => {
            let mut sudo = Command::new("sudo");
            sudo.args(["--", "tic"]);
            sudo
        }
    };
    command.args(["-x", "-o"]).arg(dir).arg("-");
    command
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    fn parts(command: &Command) -> Vec<&OsStr> {
        let mut parts = vec![command.get_program()];
        parts.extend(command.get_args());
        parts
    }

    // Exercises the command that compiles the entry.
    // Simulates a directory that the user can write, such as
    // ~/.terminfo, and one that only root can, such as /etc/terminfo.
    #[test]
    fn runs_tic_through_sudo_only_where_needed() {
        // A directory that the user can write takes tic alone.
        let own = tic(Path::new("/home/u/.terminfo"), true);
        assert_eq!(
            parts(&own),
            ["tic", "-x", "-o", "/home/u/.terminfo", "-"].map(OsStr::new)
        );
        // Any other takes tic through sudo, which runs nothing else as
        // root.
        let system = tic(Path::new("/etc/terminfo"), false);
        assert_eq!(
            parts(&system),
            ["sudo", "--", "tic", "-x", "-o", "/etc/terminfo", "-"].map(OsStr::new)
        );
    }
}
