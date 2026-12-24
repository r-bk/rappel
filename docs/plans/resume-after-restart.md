# Resume Claude Code sessions after a restart

Status: done.

## Why

A crash or `rappel restart` ends every process in the tabs (vision 12).
The tabs come back with their names and directories, but a Claude Code
session that ran in one does not: the user has to find it again with
`claude --resume`. The maintainer wants rappel to resume it, behind a
setting, only when Claude Code ran in the tab when rappel ended, and
without a Claude Code plugin.

## What Claude Code offers

Checked against Claude Code 2.1.334 and 2.1.335, its docs and this
machine:

- Every running Claude Code process keeps a file
  `<config>/sessions/<pid>.json`, `<config>` being `CLAUDE_CONFIG_DIR` or
  `~/.claude`. Seen fields include `pid`, `sessionId`, `cwd`, `kind`
  (`interactive`), `procStart`, a string, and `version`. `procStart`
  equals field 22 of `/proc/<pid>/stat`, the start time, so it tells a
  reused pid apart. The docs say only that "Session state is stored under
  your Claude Code config directory"
  ([agent-view](https://code.claude.com/docs/en/agent-view.md)); the
  format is not documented.
- The file follows the session: a session started with `claude -r` holds
  the id it resumed, and `/clear` and `/resume` inside a session write
  the new id to it.
- Claude Code writes the file before its first OSC 7501 report,
  `state=idle:app=claude-code`, reports at each turn, and sends
  `state=clear` before it exits and removes the file. `/clear` sends no
  report.
- Claude Code names a session in the file at its start, but keeps its
  conversation, `<config>/projects/<project>/<id>.jsonl`, only once the
  user typed into it. `claude --resume` of a session without one prints
  `No conversation found with session ID: <id>` and exits
  ([sessions](https://code.claude.com/docs/en/sessions.md#where-transcripts-are-stored)).
- Compaction keeps the session id: a session that went through 31
  compactions has one `sessionId` in its transcript.
- `claude` started from a shell with job control leads the foreground
  process group of the tab: pid = pgid = the shell's `tpgid`, which is
  the foreground process group of the shell's terminal
  ([proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html)).
- `claude --resume <id>` works from any directory: it looks in the
  current project, then in all of them
  ([sessions](https://code.claude.com/docs/en/sessions.md)). A resume costs
  nothing until the first prompt, which re-sends the context
  ([hooks, SessionStart input](https://code.claude.com/docs/en/hooks.md)).
- Neither the title nor OSC 7501 carries the session id, and hooks, the
  documented way, need a plugin or the user's settings.

## What

1. **docs: add the plan.**
2. **store: keep the Claude Code session of each tab.** A column with the
   session id, in schema version 2, which a store of version 1 gets with
   `ALTER TABLE`.
3. **vt: expose whether bracketed paste is on.**
4. **app: support remembering the Claude Code session of each tab.** With
   `resume-claude-sessions-on-start #true`, when rappel quits or
   restarts and when the band hides, the moments it reads the directory
   of each tab, and at each status report of a program in the tab, rappel
   reads the foreground group of the tab's shell from
   `/proc/<shell>/stat`. If its leader has a sessions file whose `pid`
   and `procStart` match and whose `kind` is `interactive`, rappel keeps
   its `sessionId`, which must be a UUID. Otherwise, and with the setting
   off, it keeps none. When the program in the tab ends, the tab keeps
   none either. A restored tab comes back with its session.
5. **app: support resuming the Claude Code session of a restored tab.**
   With the setting on, the IO thread of a restored tab with a session
   whose conversation Claude Code keeps, in any project directory,
   types `claude --resume <id>` and Enter once its shell waits for input:
   the shell holds the foreground and turned bracketed paste on. It types
   nothing when the user sends input to the tab first, or when the shell
   is not ready within 10 s of its start. A read that finds no session in
   the first 30 s of the tab keeps the restored one.
6. **app: log the Claude Code session that each restored tab resumes.**
   rappel logs the tab and the session when it queues the command, and
   the session with the `name` of its sessions file, when the file has
   one, at the first read that finds the restored session in the tab.
   That read ends the 30 s of step 5. The tab does not keep the name.
7. **app: warn about a Claude Code session that is not resumed.** rappel
   logs a warning with the reason when a restored pane types nothing,
   since the user typed first, the time ran out, the shell ended or the
   conversation is gone, and when a read after the 30 s of step 5 finds
   no Claude Code, as when `claude` failed to start. It names the
   session, so that the user can resume it by hand. When rappel quits or
   restarts as asked, it also warns of each pane whose program reports as
   Claude Code and has no session that rappel can resume, such as a
   background session, unless the pane has a command of OSC 7577 to
   resume. The IO thread wakes when the 10 s of step 5 end, since the
   shell may print nothing more.

The vision (5.3, 6.1, 12, 16) and the `AGENTS.md` of each crate change
with the step that changes what they describe. `CHANGELOG.md` records the change.

## Decisions and their reasons

| Decision                                                         | Reason                                                                                                                                                                    |
| ---------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Read the sessions file, not hooks or `claude agents --json`      | No plugin and no settings to install. Reading a small file is cheap; `claude agents` starts a process and its JSON is not documented either                               |
| Read at each status report too                                   | Claude Code reports at its start and at each turn, and writes its file before its first report, so after a crash rappel knows the session of the last report              |
| Read at the moments the directory is read                        | The session in the tab when rappel ends is exact on restart and quit, and the hide covers a Claude Code that sends no reports                                             |
| Keep no session once the program ends                            | Claude Code sends `state=clear` while its file is still there, so a read at that report would keep the session of a Claude Code that is exiting                           |
| Read nothing with the setting off                                | rappel reads the files of another program only for a user who asked for the resume                                                                                        |
| Keep a session id, not a command line                            | rappel types only `claude --resume` and a checked UUID, so nothing in the file can put other text into a shell                                                            |
| Only the foreground group leader of `kind` `interactive`         | That is the program the user ran in the tab; a claude in the background or under another program is not the tab's session                                                 |
| Type once the shell holds the foreground with bracketed paste on | Readline, zle and fish turn bracketed paste on when they wait for a line, so the command goes to the line editor, not to a program that the start-up files run            |
| Type from the IO thread                                          | It sees the mode change as the output arrives and owns the PTY, while the main loop is not woken by the output of a hidden tab, and the tabs start hidden after a restart |
| No OSC 133 A and no wait for quiet output                        | A shell that marks its prompts turns bracketed paste on as well, and typing after a pause could reach a question of a start-up file                                       |
| Type nothing after 10 s or after the user's input                | A command typed later could reach a program that turns bracketed paste on too, such as an editor, or mix with what the user typed                                         |
| Resume only a session whose conversation file exists             | A session that nobody typed into has no conversation, and `claude --resume` of it prints an error. The check runs once per restored tab and also skips a deleted one      |
| Keep the restored session for 30 s when a read finds none        | A hide, a quit or another restart before the resumed Claude Code wrote its file would lose the session; 30 s covers the 10 s of the wait and the start of Claude Code     |
| `resume-claude-sessions-on-start`, off by default                | The maintainer chose it: a restored tab then runs a command without a keypress                                                                                            |
| Log the name of the resumed session, and keep it nowhere         | The maintainer asked for it in the log, to tell the resumed sessions apart, and not in the store. The name may be one the user typed with `/rename`                       |
| End the 30 s at the first read that finds the restored session   | Claude Code then wrote its file, so nothing is left to cover, and the session is logged once                                                                              |
| `CLAUDE_CONFIG_DIR` of rappel's own environment, when absolute   | The typed `claude --resume` sees the same directory only if the shell has the same variable; a session of another directory cannot resume this way anyway                 |

## Hidden behaviour changes

- Step 2: the store moves to schema version 2. An older rappel leaves
  such a store alone and starts with one tab, keeping nothing, until a
  newer rappel runs again (`migrate` in `crates/rappel-store`).
- Step 4: with the setting on, rappel reads `/proc/<pid>/stat` of the
  tab's foreground program and a file of Claude Code under its config
  directory, when the band hides, when rappel quits or restarts, and at
  each status report of a program in the tab.
- Step 5: with the setting on, rappel lists the project directories of
  Claude Code at start, once for each restored tab with a session, and
  such a tab runs a command without a keypress.
- Step 6: a read that finds no session after the first read that found
  the restored one drops it, even within the 30 s. The log names the
  session, which the user may have named.
- Step 7: the warnings also come for a program that rappel resumes
  through OSC 7577 (`program-resume.md`), without a session.
- Step 7: a logout, a reboot or a crash ends rappel without the warning
  of a pane that has no session to resume.

## Limits

- The sessions file is not documented: a Claude Code release can change
  it, and then rappel resumes nothing.
- After a crash, and when the desktop session ends, which stops rappel
  without a write, the session of the last read comes back: the last
  status report or hide. A session that `/clear` started is read only at
  the next report or hide, since `/clear` sends no report.
- A Claude Code that sends no reports, as with
  `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1`, is read only when the band
  hides, so after a crash the session of the last hide comes back, even
  if it ended since.
- Whether Claude Code writes its sessions file whole at once is not
  known. A read in the middle of a write finds no session.
- The typed command goes to the shell's history.
- The flags that Claude Code ran with, such as a model, are not typed
  again.
- A claude run through a wrapper that stays in front, inside tmux, or
  with another `CLAUDE_CONFIG_DIR` than rappel's is not resumed. rappel
  warns only when the reports of Claude Code reach it, which tmux may
  keep to itself. Not checked.
- A shell without bracketed paste, such as dash, or bash with
  `enable-bracketed-paste off`, is not resumed.
- The typed `claude` is the one on the shell's `PATH`.

## To verify by hand

- What `claude --resume <id>` does while the old process still exits.
  rappel restarts fast, and the hangup of the shell should end it first.
  Checked by the maintainer: after a restart the sessions resumed.

## Progress

- [x] Plan
- [x] The session column in the store
- [x] Bracketed paste exposed by `rappel-vt`
- [x] The session of each tab remembered
- [x] The session resumed in a restored tab
- [x] The resumed session logged
- [x] Checked by hand after a restart
- [x] The warnings
