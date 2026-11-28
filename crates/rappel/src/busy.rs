use std::{ffi::OsStr, fs, io::ErrorKind, os::unix::ffi::OsStrExt, path::Path};

const SHELLS: [&str; 8] = ["bash", "csh", "dash", "fish", "sh", "tcsh", "tmux", "zsh"];
const ETC_SHELLS: &str = "/etc/shells";
const COMMAND_LIMIT: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Busy {
    pub pid: i32,
    pub command: String,
}

pub fn foreground(shell: u32) -> Option<Busy> {
    let stat = match fs::read(format!("/proc/{shell}/stat")) {
        Ok(stat) => stat,
        Err(error) if error.kind() == ErrorKind::NotFound => return None,
        Err(error) => {
            tracing::info!(%error, shell, "cannot read the stat of a shell, so rappel takes its tab as idle");
            return None;
        }
    };
    let group = terminal_group(&String::from_utf8_lossy(&stat))?;
    if group <= 0 || i64::from(group) == i64::from(shell) {
        return None;
    }
    let cmdline = fs::read(format!("/proc/{group}/cmdline")).unwrap_or_default();
    let shells = fs::read_to_string(ETC_SHELLS).unwrap_or_default();
    if is_shell(program(&cmdline), &shells) {
        return None;
    }
    Some(Busy {
        pid: group,
        command: command_line(&cmdline),
    })
}

pub fn terminal(pid: u32) -> Option<i64> {
    let stat = fs::read(format!("/proc/{pid}/stat")).ok()?;
    controlling_terminal(&String::from_utf8_lossy(&stat)).filter(|&terminal| terminal != 0)
}

fn controlling_terminal(stat: &str) -> Option<i64> {
    let (_, fields) = stat.rsplit_once(')')?;
    fields.split_whitespace().nth(4)?.parse().ok()
}

fn terminal_group(stat: &str) -> Option<i32> {
    let (_, fields) = stat.rsplit_once(')')?;
    fields.split_whitespace().nth(5)?.parse().ok()
}

fn program(cmdline: &[u8]) -> &[u8] {
    cmdline.split(|&byte| byte == 0).next().unwrap_or_default()
}

fn is_shell(program: &[u8], shells: &str) -> bool {
    if program.is_empty() {
        return false;
    }
    let path = Path::new(OsStr::from_bytes(program));
    let named = path
        .file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| SHELLS.contains(&name));
    named || shells.lines().any(|line| Path::new(line.trim()) == path)
}

fn command_line(cmdline: &[u8]) -> String {
    let kept = &cmdline[..cmdline.len().min(COMMAND_LIMIT)];
    let spaced: Vec<u8> = kept
        .iter()
        .map(|&byte| if byte.is_ascii_control() { b' ' } else { byte })
        .collect();
    String::from_utf8_lossy(&spaced).trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString,
        thread,
        time::{Duration, Instant},
    };

    use rappel_pty::{Shell, Size};

    use super::*;

    const WAIT: Duration = Duration::from_secs(10);

    // Exercises the foreground process group read from the stat of a
    // process.
    // Simulates the stat of a shell at its prompt, of one whose name holds
    // spaces and a parenthesis, and of a process without a terminal.
    #[test]
    fn reads_the_foreground_group_of_the_terminal() {
        // The eighth field is the foreground group of the terminal.
        let stat = "4242 (bash) S 4000 4242 4242 34816 4242 4194560 1 2 3";
        assert_eq!(terminal_group(stat), Some(4242));
        // The name of the process may hold spaces and parentheses, so the
        // fields count from the last parenthesis.
        let stat = "77 (my (odd) prog) R 1 77 77 34817 80 0";
        assert_eq!(terminal_group(stat), Some(80));
        // A process without a terminal has -1 there.
        let stat = "9 (daemon) S 1 9 9 0 -1 0";
        assert_eq!(terminal_group(stat), Some(-1));
        // A stat that is cut short reads as none.
        assert_eq!(terminal_group("9 (daemon) S 1"), None);
    }

    // Exercises the controlling terminal read from the stat of a process.
    // Simulates the stat of a shell on a terminal, of one whose name holds
    // spaces and a parenthesis, and of a process without a terminal.
    #[test]
    fn reads_the_controlling_terminal() {
        // The seventh field is the device number of the terminal.
        let stat = "4242 (bash) S 4000 4242 4242 34816 4242 4194560 1 2 3";
        assert_eq!(controlling_terminal(stat), Some(34816));
        let stat = "77 (my (odd) prog) R 1 77 77 34817 80 0";
        assert_eq!(controlling_terminal(stat), Some(34817));
        // A process without a terminal has 0 there.
        let stat = "9 (daemon) S 1 9 9 0 -1 0";
        assert_eq!(controlling_terminal(stat), Some(0));
        assert_eq!(controlling_terminal("9 (daemon) S 1"), None);
    }

    // Exercises which programs count as shells.
    // Simulates the shells that Ptyxis knows by name, by path and from
    // /etc/shells, a program that is not one, and a group whose leader has
    // no command line, as one that exited.
    #[test]
    fn tells_shells_from_other_programs() {
        let shells = "# /etc/shells\n/bin/sh\n/usr/bin/nu\n";
        assert!(is_shell(b"bash", shells));
        assert!(is_shell(b"/usr/bin/zsh", shells));
        assert!(is_shell(b"tmux", shells));
        assert!(is_shell(b"/usr/bin/nu", shells));
        assert!(!is_shell(b"nu", shells));
        assert!(!is_shell(b"vim", shells));
        assert!(!is_shell(b"", shells));
        // The program is the first word of the command line.
        assert_eq!(program(b"/usr/bin/vim\0notes.txt\0"), b"/usr/bin/vim");
        assert_eq!(program(b""), b"");
    }

    // Exercises the command line shown for a busy tab.
    // Simulates the command line of a program with arguments, one with a
    // control character, one that is not UTF-8 and one longer than the
    // limit.
    #[test]
    fn shows_the_command_line_with_spaces() {
        assert_eq!(command_line(b"sleep\x00100\x00"), "sleep 100");
        assert_eq!(command_line(b"echo\0a\tb\0"), "echo a b");
        assert_eq!(command_line(b"cat\0\xff\0"), "cat \u{fffd}");
        let long = vec![b'a'; COMMAND_LIMIT + 10];
        assert_eq!(command_line(&long).len(), COMMAND_LIMIT);
    }

    // Exercises the busy check against a real shell.
    // Simulates /bin/sh in a PTY at its prompt, then running sleep in the
    // foreground, then back at its prompt after an interrupt.
    #[test]
    fn finds_the_program_that_runs_in_the_foreground() {
        let env: [(OsString, OsString); 3] = [
            ("SHELL".into(), "/bin/sh".into()),
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("LANG".into(), "C.UTF-8".into()),
        ];
        let shell = Shell::spawn(env, Size { cols: 80, rows: 24 }, None, "xterm-256color").unwrap();
        let pid = shell.pid();
        let wait = |what: &str, done: &dyn Fn(Option<Busy>) -> bool| {
            let deadline = Instant::now() + WAIT;
            while !done(foreground(pid)) {
                assert!(Instant::now() < deadline, "timed out waiting for {what}");
                let _ = shell.read(&mut [0; 4096]);
                thread::sleep(Duration::from_millis(20));
            }
        };
        // At its prompt the shell leads the foreground group.
        wait("the prompt", &|busy| busy.is_none());
        // A program that it runs in the foreground makes it busy, with the
        // command line and the group of that program.
        shell.write(b"sleep 30\n").unwrap();
        wait("sleep", &|busy| {
            busy.is_some_and(|busy| busy.command == "sleep 30" && busy.pid > 0)
        });
        // An interrupt ends it, and the shell is back in the foreground.
        shell.write(b"\x03").unwrap();
        wait("the prompt again", &|busy| busy.is_none());
    }

    // Exercises the terminal that tells the tabs apart.
    // Simulates two tabs, whose shells run on PTYs of their own, and a
    // process that no longer exists.
    #[test]
    fn gives_each_shell_its_own_terminal() {
        let env = || -> [(OsString, OsString); 2] {
            [
                ("SHELL".into(), "/bin/sh".into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
            ]
        };
        let size = Size { cols: 80, rows: 24 };
        let first = Shell::spawn(env(), size, None, "xterm-256color").unwrap();
        let second = Shell::spawn(env(), size, None, "xterm-256color").unwrap();
        // Each shell has a terminal, and not the same one.
        let (one, two) = (terminal(first.pid()), terminal(second.pid()));
        assert!(one.is_some() && two.is_some(), "{one:?} {two:?}");
        assert_ne!(one, two);
        // A process that does not exist has none.
        assert_eq!(terminal(u32::MAX), None);
    }
}
