use std::{
    ffi::OsString,
    fs::{self, File},
    os::{
        fd::{AsFd, BorrowedFd},
        unix::{fs::MetadataExt, process::ExitStatusExt},
    },
    path::Path,
    time::{Duration, Instant},
};

use rappel_pty::{Error, Output, Shell, Size, errors::kind::SPAWN_FAILED};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    pipe::{PipeFlags, pipe_with},
    process::{Pid, PidfdFlags, pidfd_open},
    termios::tcgetwinsize,
};

const SIZE: Size = Size {
    cols: 80,
    rows: 24,
    width: 800,
    height: 480,
};
const TIMEOUT: Duration = Duration::from_secs(10);
const KILL: i32 = 9;

// Starts a program as the shell, with PATH and the given variables only.
fn try_spawn(program: &str, vars: &[(&str, &str)]) -> Result<Shell, Error> {
    try_spawn_in(program, vars, None)
}

fn try_spawn_in(program: &str, vars: &[(&str, &str)], dir: Option<&Path>) -> Result<Shell, Error> {
    let mut env: Vec<(OsString, OsString)> = vec![("SHELL".into(), program.into())];
    env.extend(std::env::var_os("PATH").map(|path| ("PATH".into(), path)));
    env.extend(
        vars.iter()
            .map(|&(name, value)| (name.into(), value.into())),
    );
    Shell::spawn(env, SIZE, dir, "xterm-256color", None, &[])
}

fn spawn_program(program: &str, vars: &[(&str, &str)]) -> Shell {
    try_spawn(program, vars).unwrap()
}

fn spawn() -> Shell {
    spawn_program("/bin/sh", &[])
}

fn ready(fd: BorrowedFd<'_>, flags: PollFlags, deadline: Instant) -> bool {
    let timeout = Timespec::try_from(deadline.saturating_duration_since(Instant::now())).unwrap();
    let mut fds = [PollFd::new(&fd, flags)];
    poll(&mut fds, Some(&timeout)).unwrap() > 0
}

fn type_line(shell: &Shell, line: &str) {
    let line = format!("{line}\n");
    let mut rest = line.as_bytes();
    let deadline = Instant::now() + TIMEOUT;
    while !rest.is_empty() {
        assert!(
            ready(shell.master(), PollFlags::OUT, deadline),
            "the PTY takes no input"
        );
        let n = shell.write(rest).unwrap();
        rest = &rest[n..];
    }
}

// Waits until the process of the shell runs the given program, as its name
// in /proc shows.
fn wait_for_program(shell: &Shell, name: &str) {
    let deadline = Instant::now() + TIMEOUT;
    let comm = format!("/proc/{}/comm", shell.pid());
    while fs::read_to_string(&comm).unwrap_or_default().trim_end() != name {
        assert!(Instant::now() < deadline, "{name} did not start");
        std::thread::sleep(Duration::from_millis(1));
    }
}

// Reads the output of the shell until it holds `needle`. A command that
// prints `<$(...)>` makes the needle `<result>`, which the echo of the
// command itself does not hold.
fn expect(shell: &Shell, needle: &str) {
    let deadline = Instant::now() + TIMEOUT;
    let mut seen = Vec::new();
    let mut buf = [0; 4096];
    while !String::from_utf8_lossy(&seen).contains(needle) {
        let text = String::from_utf8_lossy(&seen);
        assert!(
            ready(shell.master(), PollFlags::IN, deadline),
            "no {needle:?} in {text:?}"
        );
        match shell.read(&mut buf).unwrap() {
            Output::Bytes(n) => seen.extend_from_slice(&buf[..n]),
            Output::Empty => {}
            Output::Closed => panic!("the PTY closed before {needle:?} came in {text:?}"),
        }
    }
}

// Exercises the start of a shell. Simulates a shell that asks its terminal
// for its size, and a program that reads the size in pixels.
#[test]
fn the_shell_starts_on_a_pty_of_the_given_size() {
    // Start /bin/sh on a PTY of 80 columns and 24 rows, 800 by 480 pixels.
    let shell = spawn();
    // Print the size of the terminal, rows first.
    type_line(&shell, r#"echo "<$(stty size)>""#);
    expect(&shell, "<24 80>");
    // Read the size in pixels from the window size of the PTY.
    let size = tcgetwinsize(shell.master()).unwrap();
    assert_eq!((size.ws_xpixel, size.ws_ypixel), (800, 480));
}

// Exercises the foreground of the PTY: the shell holds it at its prompt,
// a job it runs takes it, and the shell has it back once the job ends. The
// foreground process group is the shell's, then the job's.
// Simulates an interactive shell with job control that runs a program.
#[test]
fn tells_whether_the_shell_holds_the_foreground() {
    let shell = spawn();
    // The shell waits at its prompt, in the group that its pid names.
    type_line(&shell, r#"echo "<$((1 + 1))>""#);
    expect(&shell, "<2>");
    assert!(shell.in_foreground());
    assert_eq!(shell.foreground_group(), Some(shell.pid()));
    // A job of the shell reads a line, holding the foreground.
    type_line(&shell, r#"echo "<$((2 + 2))>"; head -n 1 >/dev/null"#);
    expect(&shell, "<4>");
    let deadline = Instant::now() + TIMEOUT;
    while shell.in_foreground() {
        assert!(
            Instant::now() < deadline,
            "the job never took the foreground"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    // The group of the job is in front.
    let group = shell.foreground_group().unwrap();
    assert_ne!(group, shell.pid());
    // The job gets its line and ends, and the shell is back in front.
    type_line(&shell, "");
    type_line(&shell, r#"echo "<$((3 + 3))>""#);
    expect(&shell, "<6>");
    assert!(shell.in_foreground());
    assert_eq!(shell.foreground_group(), Some(shell.pid()));
}

// Exercises a resize. Simulates a window that grows while its shell runs.
#[test]
fn a_resize_reaches_the_shell() {
    let shell = spawn();
    // Give the PTY 100 columns and 30 rows, 1000 by 600 pixels.
    shell
        .resize(Size {
            cols: 100,
            rows: 30,
            width: 1000,
            height: 600,
        })
        .unwrap();
    // Check that the shell sees the new size.
    type_line(&shell, r#"echo "<$(stty size)>""#);
    expect(&shell, "<30 100>");
    // Check the new size in pixels too.
    let size = tcgetwinsize(shell.master()).unwrap();
    assert_eq!((size.ws_xpixel, size.ws_ypixel), (1000, 600));
}

// Exercises the modes of a new PTY. Simulates a shell that reads them, as
// the kernel does when it erases a character in canonical mode.
#[test]
fn the_pty_has_iutf8_set() {
    let shell = spawn();
    // Count the words of `stty -a` that are `iutf8`: stty prints `-iutf8`
    // when the mode is off.
    type_line(
        &shell,
        r#"echo "<$(stty -a | tr ' ' '\n' | grep -cx iutf8)>""#,
    );
    expect(&shell, "<1>");
}

// Exercises the signal mask that the shell inherits. Simulates a spawn from
// a thread that blocks no signal, as the binary's main thread.
#[test]
fn the_shell_blocks_no_signal() {
    let shell = spawn();
    // Print the blocked signals of a child of the shell.
    type_line(&shell, r#"echo "<$(grep SigBlk /proc/self/status)>""#);
    expect(&shell, "<SigBlk:\t0000000000000000>");
}

// Exercises the descriptors that the shell inherits. Simulates a descriptor
// that rappel inherited, or that a library opened, without close-on-exec.
#[test]
fn the_shell_inherits_no_descriptor_without_close_on_exec() {
    // Open a pipe whose ends lack close-on-exec, and read its inode.
    let (read, write) = pipe_with(PipeFlags::empty()).unwrap();
    let read = File::from(read);
    let inode = read.metadata().unwrap().ino();
    let shell = spawn();
    // Count the descriptors of the shell that are its standard input, which
    // shows that ls lists them, and those that point at the pipe.
    let fd = "ls -l /proc/$$/fd";
    type_line(
        &shell,
        &format!(r#"echo "<$({fd} | grep -c ' 0 ->')|$({fd} | grep -c 'pipe:\[{inode}\]')>""#),
    );
    expect(&shell, "<1|0>");
    // Close the pipe only now, so that it stays open while the shell runs.
    drop((read, write));
}

// Exercises the environment of the shell. Simulates rappel started from
// another terminal and activated by GNOME Shell.
#[test]
fn the_shell_gets_the_environment_of_rappel() {
    // Pass the variables of another terminal, an activation token and a
    // variable of the user.
    let shell = spawn_program(
        "/bin/sh",
        &[
            ("TERM", "foot"),
            ("COLORTERM", "24bit"),
            ("VTE_VERSION", "8401"),
            ("XDG_ACTIVATION_TOKEN", "token"),
            ("EDITOR", "vi"),
        ],
    );
    // Print them as the shell sees them.
    type_line(
        &shell,
        r#"echo "<$TERM|$COLORTERM|${VTE_VERSION-unset}|${XDG_ACTIVATION_TOKEN-unset}|$EDITOR>""#,
    );
    expect(&shell, "<xterm-256color|truecolor|unset|unset|vi>");
}

// Exercises the program that the shell runs. Simulates a user whose SHELL
// names a program in PATH rather than its path.
#[test]
fn tells_the_program_it_runs() {
    // The program is SHELL as it is set.
    let shell = spawn_program("sh", &[]);
    assert_eq!(shell.program(), Path::new("sh"));
}

// Exercises the arguments of the shell. Simulates a shell that rappel
// starts with an option of its own.
#[test]
fn starts_the_shell_with_arguments() {
    let env: [(OsString, OsString); 1] = [("SHELL".into(), "/bin/sh".into())];
    // Pass a command, whose text and result show that each argument
    // reaches the shell whole.
    let args = ["-c", "echo \"<$0>\"", "two words"].map(OsString::from);
    let shell = Shell::spawn(env, SIZE, None, "xterm-256color", None, &args).unwrap();
    expect(&shell, "<two words>");
}

// Exercises a read with nothing waiting. Simulates a program that prints
// nothing until it gets input.
#[test]
fn a_read_with_nothing_waiting_returns_at_once() {
    // Run cat, which prints nothing before it reads a line.
    let shell = spawn_program("/bin/cat", &[]);
    // Read from the PTY: a blocking master would hang here.
    let mut buf = [0; 64];
    assert_eq!(shell.read(&mut buf).unwrap(), Output::Empty);
}

// Exercises a write to a PTY whose buffers are full. Simulates a large
// paste into a program that stopped reading its input.
#[test]
fn a_write_to_a_full_pty_takes_nothing() {
    let shell = spawn();
    // Turn off the line buffering and the echo of the terminal, say so, and
    // sleep without reading.
    type_line(&shell, r#"stty raw -echo; echo "<$((6 * 7))>"; sleep 5"#);
    expect(&shell, "<42>");
    // Write until the PTY takes nothing, giving up after 1 MiB.
    let chunk = [b'x'; 1024];
    assert!((0..1024).any(|_| shell.write(&chunk).unwrap() == 0));
}

// Exercises the end of the output, and a write after it. Simulates a
// shell that exits while nothing else holds its terminal open, and a reply
// to a query that it sent before.
#[test]
fn a_read_after_the_shell_exits_reports_closed() {
    let shell = spawn();
    // Leave the shell, the only process on the terminal.
    type_line(&shell, "exit");
    // Read until the PTY reports that every fd of its terminal is closed.
    let deadline = Instant::now() + TIMEOUT;
    let mut buf = [0; 4096];
    loop {
        assert!(
            ready(shell.master(), PollFlags::IN, deadline),
            "the PTY did not close"
        );
        if shell.read(&mut buf).unwrap() == Output::Closed {
            break;
        }
    }
    // Write a late reply: the master takes it, since the kernel counts the
    // open master as a user of the terminal.
    assert_eq!(shell.write(b"x").unwrap(), 1);
}

// Exercises the exit of the shell. Simulates a user who leaves the shell
// with a status.
#[test]
fn the_pidfd_turns_readable_when_the_shell_exits() {
    let mut shell = spawn();
    // Check that the running shell has not exited.
    assert!(!ready(shell.pidfd(), PollFlags::IN, Instant::now()));
    assert_eq!(shell.try_wait().unwrap(), None);
    // Exit with status 3, and wait for the pidfd.
    type_line(&shell, "exit 3");
    assert!(ready(
        shell.pidfd(),
        PollFlags::IN,
        Instant::now() + TIMEOUT
    ));
    // Reap the shell and check its status.
    let status = shell.try_wait().unwrap().unwrap();
    assert_eq!(status.code(), Some(3));
}

// Exercises the exit of a shell whose job keeps the terminal open.
// Simulates a background job that outlives its shell.
#[test]
fn the_pidfd_reports_the_exit_while_a_job_keeps_the_pty_open() {
    let mut shell = spawn();
    // Start a job that ignores the hangup and keeps the terminal as its
    // stdio, then exit.
    type_line(&shell, "(trap '' HUP; sleep 5) &");
    type_line(&shell, "exit");
    // Wait for the pidfd and reap the shell.
    assert!(ready(
        shell.pidfd(),
        PollFlags::IN,
        Instant::now() + TIMEOUT
    ));
    assert!(shell.try_wait().unwrap().is_some());
    // Read what is left: the PTY stays open while the job runs.
    let mut buf = [0; 4096];
    let mut output = shell.read(&mut buf).unwrap();
    while let Output::Bytes(_) = output {
        output = shell.read(&mut buf).unwrap();
    }
    assert_eq!(output, Output::Empty);
}

// Exercises dropping a shell. Simulates closing the window of a shell that
// still runs.
#[test]
fn dropping_the_shell_hangs_it_up() {
    let shell = spawn();
    // Watch the process of the shell with a pidfd of the test's own.
    let pid = Pid::from_raw(i32::try_from(shell.pid()).unwrap()).unwrap();
    let pidfd = pidfd_open(pid, PidfdFlags::empty()).unwrap();
    // Drop the shell, which closes the master, and wait for the process to
    // exit.
    drop(shell);
    assert!(ready(
        pidfd.as_fd(),
        PollFlags::IN,
        Instant::now() + TIMEOUT
    ));
}

// Exercises hanging up a shell. Simulates closing a tab whose shell waits
// at its prompt.
#[test]
fn hanging_up_the_shell_reaps_it() {
    // Start /bin/sh and hang it up with a second to exit.
    let shell = spawn();
    let pid = Pid::from_raw(i32::try_from(shell.pid()).unwrap()).unwrap();
    let status = shell.hang_up(Duration::from_secs(1)).unwrap();
    // The shell ended without a kill, and is reaped: the kernel no longer
    // knows its pid.
    assert_ne!(status.signal(), Some(KILL));
    assert!(pidfd_open(pid, PidfdFlags::empty()).is_err());
}

// Exercises hanging up a shell that ignores the hangup. Simulates closing a
// tab whose program ignores SIGHUP and reads nothing.
#[test]
fn hanging_up_kills_a_shell_that_ignores_it() {
    // Start /bin/sh, make it ignore SIGHUP and replace it with a sleep,
    // which inherits that, then wait until the sleep runs.
    let shell = spawn();
    type_line(&shell, "trap '' HUP; echo \"<$((1 + 1))>\"; exec sleep 100");
    expect(&shell, "<2>");
    // The echo comes before the exec, and a shell hung up before it ends by
    // itself, so wait until the process runs the sleep.
    wait_for_program(&shell, "sleep");
    // Hang it up with 200 ms to exit: the sleep stays, so it is killed and
    // reaped.
    let started = Instant::now();
    let status = shell.hang_up(Duration::from_millis(200)).unwrap();
    assert_eq!(status.signal(), Some(KILL), "{status:?}");
    assert!(started.elapsed() >= Duration::from_millis(200));
}

// Exercises the directory of a new shell. Simulates a new tab that opens
// in the working directory of the current one.
#[test]
fn the_shell_starts_in_the_given_directory() {
    // Start /bin/sh in the directory of the test's sources.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let shell = try_spawn_in("/bin/sh", &[], Some(dir)).unwrap();
    // Print the working directory of the shell, with its links resolved,
    // as the directory of the sources may lie under one.
    type_line(&shell, r#"echo "<$(pwd -P)>""#);
    expect(
        &shell,
        &format!("<{}>", dir.canonicalize().unwrap().display()),
    );
}

// Exercises a shell that cannot start. Simulates a SHELL that names a
// program that is not installed.
#[test]
fn a_missing_shell_fails_to_spawn() {
    // Spawn a program that does not exist and check the kind of the error.
    let error = try_spawn("/nonexistent/rappel/shell", &[]).err().unwrap();
    assert_eq!(error.kind(), SPAWN_FAILED);
}
