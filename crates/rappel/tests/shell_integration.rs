use std::{
    ffi::OsString,
    fs,
    os::{fd::BorrowedFd, unix::fs::PermissionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use rappel_pty::{Output, Shell, Size};
use rappel_vt::{CommandEnd, CommandOutcome, CommandState, Event, Snapshot, Terminal};
use rustix::event::{PollFd, PollFlags, Timespec, poll};

const RAPPEL: &str = env!("CARGO_BIN_EXE_rappel");
const SIZE: Size = Size {
    cols: 80,
    rows: 24,
    width: 800,
    height: 480,
};
const TIMEOUT: Duration = Duration::from_secs(10);
const PROMPT_END: &str = "\x1b]133;B\x07";
const DIRECTORY: &str = "\x1b]7;";
const ODD_DIR: &str = "a b%c#d?e";
const SSH: &str = "#!/bin/sh\nprintf '%s' \"$TERM\" >\"$HOME/ssh.log\"\nprintf '|%s' \"$@\" >>\"$HOME/ssh.log\"\nexit 3\n";

struct Session {
    shell: Shell,
    term: Terminal,
    events: Vec<Event>,
}

impl Session {
    fn start(program: &Path, home: &Path, term: &str, vars: &[(&str, &Path)]) -> Session {
        let bin = Path::new(RAPPEL).parent().unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let path = std::env::join_paths(
            std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&path)),
        )
        .unwrap();
        let mut env: Vec<(OsString, OsString)> = vec![
            ("SHELL".into(), program.into()),
            ("HOME".into(), home.into()),
            ("PATH".into(), path),
        ];
        env.extend(
            vars.iter()
                .map(|&(name, value)| (name.into(), value.into())),
        );
        let shell = Shell::spawn(env, SIZE, Some(home), term, None, &[]).unwrap();
        let mut session = Session {
            shell,
            term: Terminal::new(SIZE.cols, SIZE.rows),
            events: Vec::new(),
        };
        session.prompt();
        session
    }

    fn run(&mut self, line: &str) -> String {
        let line = format!("{line}\r");
        let mut rest = line.as_bytes();
        let deadline = Instant::now() + TIMEOUT;
        while !rest.is_empty() {
            assert!(ready(self.shell.master(), PollFlags::OUT, deadline));
            let n = self.shell.write(rest).unwrap();
            rest = &rest[n..];
        }
        self.prompt()
    }

    fn prompt(&mut self) -> String {
        let deadline = Instant::now() + TIMEOUT;
        let mut seen = Vec::new();
        let mut buf = [0; 4096];
        let mut replies = Vec::new();
        while !String::from_utf8_lossy(&seen).contains(PROMPT_END) {
            let text = String::from_utf8_lossy(&seen).into_owned();
            assert!(
                ready(self.shell.master(), PollFlags::IN, deadline),
                "no prompt in {text:?}"
            );
            match self.shell.read(&mut buf).unwrap() {
                Output::Bytes(n) => {
                    seen.extend_from_slice(&buf[..n]);
                    self.term.advance(&buf[..n]);
                    self.term.take_replies(&mut replies);
                    if !replies.is_empty() {
                        self.shell.write(&replies).unwrap();
                        replies.clear();
                    }
                }
                Output::Empty => {}
                Output::Closed => panic!("the shell ended in {text:?}"),
            }
        }
        self.term.take_events(&mut self.events);
        String::from_utf8_lossy(&seen).into_owned()
    }

    fn directory(&mut self) -> Option<PathBuf> {
        let last = self.events.iter().rev().find_map(|event| match event {
            Event::WorkingDirectory { path, .. } => Some(path.clone()),
            _ => None,
        });
        self.events.clear();
        last
    }

    fn failed_rows(&mut self) -> Vec<String> {
        let mut snap = Snapshot::default();
        self.term.snapshot(&mut snap);
        let rows = snap.rows().iter().filter(|row| row.failed());
        rows.map(|row| {
            let mut text = String::new();
            for col in 0..row.cells().len() {
                row.push_text(col, &mut text);
            }
            text.trim_end().to_owned()
        })
        .collect()
    }
}

fn ready(fd: BorrowedFd<'_>, flags: PollFlags, deadline: Instant) -> bool {
    let left = deadline.saturating_duration_since(Instant::now());
    let timeout = Timespec::try_from(left).unwrap();
    let mut fds = [PollFd::new(&fd, flags)];
    poll(&mut fds, Some(&timeout)).unwrap() > 0
}

fn find(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

fn home(name: &str) -> PathBuf {
    let home = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join(ODD_DIR)).unwrap();
    home.canonicalize().unwrap()
}

fn ended(outcome: CommandOutcome, code: i32) -> Option<CommandEnd> {
    Some(CommandEnd {
        outcome,
        code: Some(code),
    })
}

// Runs a session of the shell with the script and checks what rappel reads
// from it: the working directory, the start and the end of each command
// with its status, the mark of a failed command, and marks that come back
// after a prompt theme writes the prompt again.
fn check_session(session: &mut Session, home: &Path) {
    // The first prompt sends the working directory and starts no command.
    assert_eq!(session.directory().as_deref(), Some(home));
    assert_eq!(session.term.command(), CommandState::default());
    // A command that fails ends with its code, and its prompt is marked.
    session.run("false");
    let failed = ended(CommandOutcome::Failed, 1);
    assert_eq!(
        session.term.command(),
        CommandState {
            started: 1,
            end: failed
        }
    );
    assert_eq!(session.failed_rows(), ["$ false"]);
    // Output without a final newline, then a blank line, which starts no
    // command.
    session.run("printf x");
    let succeeded = ended(CommandOutcome::Succeeded, 0);
    assert_eq!(
        session.term.command(),
        CommandState {
            started: 2,
            end: succeeded
        }
    );
    session.run("");
    assert_eq!(session.term.command().started, 2);
    // A directory whose name holds a blank, %, # and ? comes whole.
    session.run(&format!("cd '{ODD_DIR}'"));
    assert_eq!(session.directory(), Some(home.join(ODD_DIR)));
    // A prompt written again, as a prompt theme does, gets the marks back.
    session.run("PS1='> '");
    session.run("false");
    assert_eq!(
        session.term.command(),
        CommandState {
            started: 5,
            end: failed
        }
    );
    assert_eq!(session.failed_rows(), ["$ false", "> false"]);
    // Startup files read again, which write the prompt and load the script
    // once more, still send the directory once for each prompt.
    session.run(". \"$RC\"");
    let seen = session.run("");
    assert_eq!(seen.matches(DIRECTORY).count(), 1, "{seen:?}");
}

// Exercises the script of shell integration for bash, sourced as the plan
// shows from ~/.bashrc.
// Simulates a user of bash in rappel who runs commands that fail and
// succeed, changes to a directory with an odd name, and uses a prompt
// theme, then one whose ~/.bashrc rejects unset variables too.
#[test]
fn bash_sends_the_marks_with_the_script() {
    let Some(bash) = find("bash") else {
        return;
    };
    let home = home("shell-integration-bash");
    let rc = "PS1='$ '\n[ \"$TERM_PROGRAM\" = rappel ] && command -v rappel >/dev/null &&\n    source <(rappel shell-integration bash)\n";
    for before in ["", "set -u\n"] {
        fs::write(home.join(".bashrc"), format!("{before}{rc}")).unwrap();
        let mut session = Session::start(
            &bash,
            &home,
            "xterm-256color",
            &[("RC", &home.join(".bashrc"))],
        );
        check_session(&mut session, &home);
    }
}

// Exercises the script of shell integration for zsh, run from ~/.zshrc.
// Runs only where zsh is installed.
// Simulates the same session as for bash.
#[test]
fn zsh_sends_the_marks_with_the_script() {
    let Some(zsh) = find("zsh") else {
        return;
    };
    let home = home("shell-integration-zsh");
    // Skip the compinit of Ubuntu's global zshrc, which stops to ask about
    // insecure directories on some machines, as that zshrc says to.
    fs::write(home.join(".zshenv"), "skip_global_compinit=1\n").unwrap();
    // Take the script through eval, since zsh now and then does not draw
    // its first prompt after a source <(command).
    let rc = "PS1='$ '\n[ \"$TERM_PROGRAM\" = rappel ] && command -v rappel >/dev/null &&\n    eval \"$(rappel shell-integration zsh)\"\n";
    fs::write(home.join(".zshrc"), rc).unwrap();
    let mut session = Session::start(
        &zsh,
        &home,
        "xterm-256color",
        &[("ZDOTDIR", &home), ("RC", &home.join(".zshrc"))],
    );
    check_session(&mut session, &home);
}

// Starts a session of the shell as rappel does with its terminfo entry
// installed, with a fake ssh first in PATH, and with a startup file that
// runs a line of the user before the script.
fn start_with_ssh(program: &Path, shell: &str, before: &str) -> (Session, PathBuf) {
    let name = format!("shell-integration-ssh-{shell}-{}", before.len());
    let home = home(&name);
    // Write an ssh that records its TERM and its arguments, and fails.
    let ssh = home.join("bin/ssh");
    fs::create_dir(home.join("bin")).unwrap();
    fs::write(&ssh, SSH).unwrap();
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o755)).unwrap();
    // Skip the compinit of Ubuntu's global zshrc, as for the marks.
    fs::write(home.join(".zshenv"), "skip_global_compinit=1\n").unwrap();
    // Take the script through eval in zsh, as in its session for the marks.
    let load = match shell {
        "zsh" => "eval \"$(rappel shell-integration zsh)\"",
        _ => "source <(rappel shell-integration bash)",
    };
    let rc = format!("PS1='$ '\nPATH=\"$HOME/bin:$PATH\"\n{before}\n{load}\n");
    fs::write(home.join(format!(".{shell}rc")), rc).unwrap();
    let session = Session::start(program, &home, "xterm-rappel", &[("ZDOTDIR", &home)]);
    (session, home)
}

// Runs a line and gives what the fake ssh recorded: its TERM, then its
// arguments, with a bar before each.
fn ssh_log(session: &mut Session, home: &Path, line: &str) -> String {
    let log = home.join("ssh.log");
    let _ = fs::remove_file(&log);
    session.run(line);
    fs::read_to_string(&log).unwrap_or_default()
}

// Runs ssh in sessions of the shell with the script and checks the TERM
// that ssh gets, which it passes on to the host.
fn check_ssh(program: &Path, shell: &str) {
    let (mut session, home) = start_with_ssh(program, shell, "");
    // ssh gets the TERM that other hosts know, and its arguments whole.
    assert_eq!(
        ssh_log(&mut session, &home, "ssh -t 'a host' ''"),
        "xterm-256color|-t|a host|"
    );
    // Its status comes back.
    assert_eq!(session.term.command().end, ended(CommandOutcome::Failed, 3));
    // The shell keeps the TERM of rappel.
    session.run("[ \"$TERM\" = xterm-rappel ]");
    assert_eq!(
        session.term.command().end,
        ended(CommandOutcome::Succeeded, 0)
    );
    // A TERM that is not rappel's goes to ssh as it is.
    session.run("TERM=vt220");
    assert_eq!(ssh_log(&mut session, &home, "ssh host"), "vt220|host");
    // An alias of the user adds its options and still gets the TERM.
    let (mut session, home) = start_with_ssh(program, shell, "alias ssh='ssh -A'");
    assert_eq!(
        ssh_log(&mut session, &home, "ssh host"),
        "xterm-256color|-A|host"
    );
    // A function of the user stays in place of the script's.
    let own = "ssh() { command ssh own \"$@\"; }";
    let (mut session, home) = start_with_ssh(program, shell, own);
    assert_eq!(
        ssh_log(&mut session, &home, "ssh host"),
        "xterm-rappel|own|host"
    );
}

// Exercises the ssh of the script of shell integration for bash.
// Simulates a user of rappel's terminfo entry who connects to a host that
// lacks it, one who changed TERM, and users with an alias or a function
// named ssh in ~/.bashrc.
#[test]
fn bash_gives_ssh_a_term_that_other_hosts_know() {
    let Some(bash) = find("bash") else {
        return;
    };
    check_ssh(&bash, "bash");
}

// Exercises the ssh of the script of shell integration for zsh. Runs only
// where zsh is installed.
// Simulates the same users as for bash.
#[test]
fn zsh_gives_ssh_a_term_that_other_hosts_know() {
    let Some(zsh) = find("zsh") else {
        return;
    };
    check_ssh(&zsh, "zsh");
}
