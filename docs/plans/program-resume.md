# Program resume through OSC 7577

Status: done. `docs/plans/security-fixes.md` has since required the owner
of a record to run in the foreground of the tab.

Step 5 of M9 (`docs/plans/agent-sequences.md`).

## Why

A crash or `rappel restart` ends every program in the tabs (vision 12).
The tabs come back with their names and directories, but the programs
in them do not. The Program Resume Protocol, revision 0.6
([spec][spec]), lets a program tell the terminal the command that brings
it back, and the terminal may run that command after it restarts.

Copilot CLI resumes its sessions in a terminal that supports it
([changelog][copilot]). The resume of Claude Code sessions
(`docs/plans/resume-after-restart.md`) stays, since Claude Code does not
send OSC 7577.

[spec]: https://www.superlogical.com/rex/docs/build/program-resume
[copilot]: https://github.com/github/copilot-cli/blob/cacfc26a2e3196a4ac29c713859a020c8b9de518/changelog.md?plain=1#L111

## The protocol

- The terminal puts a random token in `OSC7577_TOKEN` in the
  environment of the first process of each PTY. Its presence is how a
  program learns that the terminal supports the protocol.
- A program reports `OSC 7577 ; pid=..:time=..:argv=..:mac=.. ST`:
  the owning pid, the time, the command as base64 elements, an optional
  `cwd`, and the SHA-256 of the rest of the body and the token. `clear=1`
  in place of `argv` removes the record.
- The terminal ignores a report whose mac or time does not check out,
  rejects one that breaks the syntax, which removes the records of its
  owner, and keeps a record of one it accepts.
- After a restart, the terminal runs the command in the environment of
  the user's shell, each element as one argument, and never as shell
  text.

## What

1. **docs: plan program resume.** This file.
2. **vt: pass up the reports of OSC 7577.** `rappel-vt` passes the body
   of each OSC 7577 sequence up as an event, as it arrived, once the
   binary asks for them. The parser drops a sequence longer than 64 KiB
   already, and the binary checks the rest, since it holds the token. A
   commit of its own exports the base64 decoder of `rappel-vt`, which
   the binary uses for the elements.
3. **pty: replace the inherited OSC 7577 token.** The shell never gets
   the `OSC7577_TOKEN` of rappel's own environment, and gets the token
   of its tab when the tab has one.
4. **store: keep the resume command of each tab.** Columns for the
   command, its directory, whether the directory came from the report,
   and the user it ran as, in schema version 3, which a store of
   version 2 gets with `ALTER TABLE`.
5. **app: support keeping the resume commands of programs.** With
   `resume-programs-on-start #true`, each tab makes a token of 32
   characters from the random source of the kernel at its start, and
   rappel checks the reports in the tab against it, as the spec says:
   - the mac, then the time, within 60 s of rappel's clock and not
     before the last report accepted for the same pid, else the report
     is ignored
   - the keys, else the report is rejected
   - for a command, the owner: alive and in the session of the tab's
     shell, read from `/proc/<pid>/stat` ([proc_pid_stat(5)][stat]), and
     of rappel's user, the effective one of `/proc/<pid>/status`
     ([proc_pid_status(5)][status]), else the report is rejected. A
     `clear` needs no owner, since it only drops a record.

   A tab keeps one record, the last one accepted, with the start time
   of its owner. Its directory is the `cwd` of the report, else the one
   of the owner when the report arrives. The IO thread watches the owner
   with a pidfd ([pidfd_open(2)][pidfd]) and drops the record 2 s after
   it exits, or after the pidfd opens on a process with another start
   time. Records are saved with the tabs, whenever they change.
6. **app: support resuming the programs of restored tabs.** With the
   setting on, a restored tab with a record of rappel's user, whose
   directory still exists when it came from the report, resumes it in
   place of a Claude Code session. rappel writes the command to a file
   of its own in `$XDG_RUNTIME_DIR/rappel`, readable by the user alone,
   and the IO thread types ` <rappel> resume-program <file>` and Enter
   once the shell waits for input, as the Claude Code resume does, or
   removes the file when it types nothing. `rappel resume-program`,
   which `main` reads before clap, reads the file and removes it,
   enters the directory and sets `PWD` to it, reports the command again
   for its own pid, and runs the command in place of itself. The record
   then belongs to the resumed program, whose pid it keeps.
7. **changelog: record program resume.**

The vision (5.3, 6.1, 11, 12, 16), `docs/sequences.md` and the
`AGENTS.md` of each crate change with the step that changes what they
describe.

## Decisions and their reasons

| Decision                                                  | Reason                                                                                                                                                     |
| --------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Plan and code in one pull request                         | The maintainer asked for it                                                                                                                                |
| `resume-programs-on-start`, off by default                | A restored tab then runs a command without a keypress, as with `resume-claude-sessions-on-start`, which is off by default too                              |
| No token with the setting off                             | Without the token a program sees no support and reports nothing, so rappel keeps nothing                                                                   |
| No token when rappel runs as root                         | The spec says a terminal with elevated rights should not resume programs                                                                                   |
| No question before a resume                               | The setting is the opt-in, whose comment warns of programs in a sandbox, and the token keeps displayed text and remote hosts from making a record          |
| The binary checks the reports, not `rappel-vt`            | The binary holds the token, the clock and the processes, and `rappel-vt` stays a parser                                                                    |
| The `sha2` crate                                          | The mac is SHA-256, which the standard library lacks; `sha2` is the hash crate of RustCrypto, MIT or Apache-2.0 ([crate](https://crates.io/crates/sha2))   |
| `rappel-vt` passes the reports up only when asked         | A tab without a token then spends no memory and no wake on them                                                                                            |
| The base64 decoder of `rappel-vt`, and an own encoder     | `rappel-vt` decodes base64 for OSC 52 already, and encoding takes a few lines, so neither needs a dependency                                               |
| The owner must be in the session of the tab's shell       | The shell leads a session of its own, so every job of the tab is in it, and a program in another session, such as one behind ssh, is not the tab's         |
| The user of the owner from `/proc/<pid>/status`           | The files of `/proc/<pid>` belong to root when the process is not dumpable ([proc_pid(5)][pid])                                                            |
| One record per tab, the last one accepted                 | The spec allows it, and a program that runs another one that reports is told to report again when it gets the terminal back                                |
| The record drops 2 s after its owner exits                | A program can exit just before rappel at a logout, and the spec suggests a second or two                                                                   |
| The start time checked once the pidfd opens               | The spec asks to treat a pid with another start time as gone, and the pidfd covers a reuse of the pid after it opens                                       |
| Type a command of rappel's own, not the program's command | The spec forbids building shell text from the command, while a command typed at the first prompt runs as a job of the shell after its start-up files       |
| The command in a file used once                           | The spec suggests it: an environment variable would reach whatever the start-up files start                                                                |
| The file goes when rappel types nothing                   | The arguments may hold secrets, as the spec warns                                                                                                          |
| `rappel resume-program` reports the command again         | The record then belongs to the resumed program, as the spec says, and its exit drops it                                                                    |
| `resume-program` read before clap                         | clap_complete puts even hidden commands in its completion scripts, so `rappel <Tab>` would offer it                                                        |
| A space before the typed command                          | bash with `ignorespace` ([bash][histcontrol]), zsh with `HIST_IGNORE_SPACE` ([zsh][histignorespace]) and fish ([fish][fishhistory]) keep it out of history |
| The record leaves the tab when rappel resumes it          | A resume that rappel never sees start is not tried again, as the spec asks for one that failed                                                             |
| A record of OSC 7577 wins over a Claude Code session      | The program states its own command                                                                                                                         |
| Limits of 4 KiB per report and 64 elements                | Twice the least length that the spec allows, and its least count of elements                                                                               |
| Log no part of a command                                  | The spec warns that arguments may hold secrets, and `AGENTS.md` keeps what programs print out of the log                                                   |

[stat]: https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html
[status]: https://man7.org/linux/man-pages/man5/proc_pid_status.5.html
[pid]: https://man7.org/linux/man-pages/man5/proc_pid.5.html
[pidfd]: https://man7.org/linux/man-pages/man2/pidfd_open.2.html
[histcontrol]: https://www.gnu.org/software/bash/manual/html_node/Bash-Variables.html#index-HISTCONTROL
[histignorespace]: https://zsh.sourceforge.io/Doc/Release/Options.html#index-HISTIGNORESPACE
[fishhistory]: https://fishshell.com/docs/current/interactive.html#searchable-command-history

## Hidden behaviour changes

- Step 3: a shell never gets the `OSC7577_TOKEN` of rappel's
  environment, also with the setting off, such as when rappel was
  started from a terminal that sets it.
- Step 4: the store moves to schema version 3. An older rappel leaves
  such a store alone and starts with one tab, keeping nothing, until a
  newer rappel runs again.
- Step 5: with the setting on, every shell gets `OSC7577_TOKEN`, so
  programs that support the protocol, such as Copilot CLI, start to
  report, and rappel reads `/proc/<pid>/stat`, `/proc/<pid>/status` and
  `/proc/<pid>/cwd` of the processes that report.
- Step 6: with the setting on, a restored tab runs a command without a
  keypress, and rappel removes the files it left in
  `$XDG_RUNTIME_DIR/rappel` when it starts.

## Limits

- Every program in a tab gets the token, so one that runs with fewer
  rights than the user, such as in a sandbox, can make a record that
  rappel later runs with all of them, as the threat model of the spec
  says. The comment of the setting and the changelog warn of it.
- More than 16 reports in one read push the oldest out, so output right
  after a `clear` can push it out, and the record then stays until its
  owner exits.
- A program that took the place of the shell, such as through `exec`,
  comes back as a job of a new shell, not as the first process of the
  tab.
- A program behind another one that reports and keeps the token, or in
  another session, such as tmux or ssh, is not resumed.
- A shell without bracketed paste, such as dash, is not resumed, as for
  Claude Code sessions.
- A restart before the resumed program started loses its record.
- rappel shows no list of its records.

## To verify by hand

Vision 21 leaves this check for later.

- Copilot CLI comes back after `rappel restart`.

## Progress

- [x] Plan
- [x] The reports passed up by `rappel-vt`
- [x] The token of each tab in the environment of its shell
- [x] The resume command in the store
- [x] The resume commands kept
- [x] The programs resumed
