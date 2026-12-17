use std::{
    ffi::OsString,
    fs,
    os::fd::BorrowedFd,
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
const ODD_DIR: &str = "a b%c#d?e";

struct Session {
    shell: Shell,
    term: Terminal,
    events: Vec<Event>,
}

impl Session {
    fn start(program: &Path, home: &Path, vars: &[(&str, &Path)]) -> Session {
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
        let shell = Shell::spawn(env, SIZE, Some(home), "xterm-256color", None).unwrap();
        let mut session = Session {
            shell,
            term: Terminal::new(SIZE.cols, SIZE.rows),
            events: Vec::new(),
        };
        session.prompt();
        session
    }

    fn run(&mut self, line: &str) {
        let line = format!("{line}\r");
        let mut rest = line.as_bytes();
        let deadline = Instant::now() + TIMEOUT;
        while !rest.is_empty() {
            assert!(ready(self.shell.master(), PollFlags::OUT, deadline));
            let n = self.shell.write(rest).unwrap();
            rest = &rest[n..];
        }
        self.prompt();
    }

    fn prompt(&mut self) {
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
}

// Exercises the script of shell integration for bash, sourced as the plan
// shows from ~/.bashrc.
// Simulates a user of bash in rappel who runs commands that fail and
// succeed, changes to a directory with an odd name, and uses a prompt
// theme.
#[test]
fn bash_sends_the_marks_with_the_script() {
    let Some(bash) = find("bash") else {
        return;
    };
    let home = home("shell-integration-bash");
    let rc = "PS1='$ '\n[ \"$TERM_PROGRAM\" = rappel ] && command -v rappel >/dev/null &&\n    source <(rappel shell-integration bash)\n";
    fs::write(home.join(".bashrc"), rc).unwrap();
    let mut session = Session::start(&bash, &home, &[]);
    check_session(&mut session, &home);
}

// Exercises the script of shell integration for zsh, sourced from
// ~/.zshrc. Runs only where zsh is installed.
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
    let rc = "PS1='$ '\n[ \"$TERM_PROGRAM\" = rappel ] && command -v rappel >/dev/null &&\n    source <(rappel shell-integration zsh)\n";
    fs::write(home.join(".zshrc"), rc).unwrap();
    let mut session = Session::start(&zsh, &home, &[("ZDOTDIR", &home)]);
    check_session(&mut session, &home);
}
