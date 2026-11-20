# rappel-pty

The PTY and the shell that runs on it (vision 12). The root `AGENTS.md`
applies; these invariants add to it.

- The only IO is the PTY, the process of the shell and the lookup of the
  passwd entry. No threads, and no workspace crate other than
  `rappel-config` (vision 6.2).
- The master is non-blocking: `Shell::read` and `Shell::write` never wait.
  The caller polls `Shell::master` and writes again what the PTY did not
  take.
- `Shell::spawn` runs on the thread that spawns every child of rappel, and
  that thread blocks no signal (terminal plan). The shell inherits the
  signal mask of the spawning thread, and pty-process sets close-on-exec
  on a new master only after it opens it, so a fork on another thread in
  between keeps that master open in the child. The descriptors that rappel
  inherited without close-on-exec stay open in the shell too: no safe call
  closes them (terminal plan).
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
- Tests spawn shells one at a time under a lock, so that no fork in
  another test keeps a new master open. They run `/bin/sh` with a small
  environment, never the user's shell, which reads their startup files and
  may write their history.
