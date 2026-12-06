# rappel-pty

The PTY and the shell that runs on it (vision 12). The root `AGENTS.md`
applies; these invariants add to it.

- The only IO is the PTY, the process of the shell, the lookup of the
  passwd entry and the look for rappel's terminfo entry. No threads, and
  no workspace crate other than `rappel-config` and `rappel-unsafe`
  (vision 6.2).
- `auto_term` gives `xterm-rappel` only where the entry is in a directory
  that ncurses searches for every user, `/etc/terminfo`, `/lib/terminfo`
  or `/usr/share/terminfo`, and `xterm-256color` otherwise. `Shell::spawn`
  sets the TERM that it is given, whatever the TERM that rappel inherited.
- The shell never gets the `OSC7577_TOKEN` that rappel inherited, only
  the token of program resume that `Shell::spawn` is given, if any
  (`docs/plans/program-resume.md`).
- The master is non-blocking: `Shell::read` and `Shell::write` never wait.
  The caller polls `Shell::master` and writes again what the PTY did not
  take.
- `Shell::spawn` runs on the thread that spawns every child of rappel, and
  that thread blocks no signal (terminal plan): the shell inherits the
  signal mask of the spawning thread.
- In the child, `rappel_unsafe::inherit_stdio_only` marks every
  descriptor from 3 up close-on-exec, so the shell inherits none that
  rappel holds without it (vision 6.3): one that rappel inherited, one
  that a library opened, or a new master that a spawn on another thread
  has opened, since pty-process sets close-on-exec on it only after it
  opens it.
- `Shell::pidfd` turns readable when the shell exits, and
  `Shell::try_wait` then reaps it. The end of the output on the master is
  no sign of the exit: a job of the shell may keep the terminal open.
  Nothing in rappel reaps children with `waitpid(-1)` or ignores
  `SIGCHLD`: the shell could then be reaped before `Shell::spawn` opens its
  pidfd, whose pid may by then name another process (pidfd_open(2)), and
  `Shell::try_wait` would find no exit status.
- Dropping a `Shell` closes the master, and the kernel hangs up the shell.
- `Shell::hang_up` closes the master too, then waits as long as it is
  told for the shell to exit, kills it if it has not, and reaps it. It
  blocks its caller for that long, and then for the reaping, which follows
  a kill at once.
- Tests run `/bin/sh` with a small environment, never the user's shell,
  which reads their startup files and may write their history.
