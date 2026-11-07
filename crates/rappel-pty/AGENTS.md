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
  between keeps that master open in the child.
- Dropping a `Shell` closes the master, and the kernel hangs up the shell.
- Tests spawn shells one at a time under a lock, so that no fork in
  another test keeps a new master open. They run `/bin/sh` with a small
  environment, never the user's shell, which reads their startup files and
  may write their history.
