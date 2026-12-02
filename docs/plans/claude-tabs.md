# Claude Code tabs

Status: in progress.

## Why

The maintainer runs Claude Code in several tabs and wants to tell them
from the other tabs at a glance, whatever state each session is in. The
status of a program (`docs/plans/program-status.md`) shows only what a
session does, and shows nothing while it is idle.

## How rappel knows

Claude Code names itself in its reports of the Program Status Protocol:
it sends `state=idle:app=claude-code` at start, `working` and `done`
with the same `app` during a turn, and `state=clear` on exit (seen with
Claude Code 2.1.334, `docs/plans/program-status.md`). The `app` of the
root record therefore names the program that runs in the terminal. The
spec drops `working` and `blocked` when the program exits and lets the
terminal drop `idle` too, but keeps `done` and `error` until the user
saw them
([spec](https://www.superlogical.com/rex/docs/build/program-status)), so
the program that runs is kept apart from the records.

## What

1. **docs: add the plan.**
2. **vt: pass the program that reports its status.** The `app` of the
   root record names the program, until a clear leaves no record, a
   prompt starts (OSC 133 A), RIS, or the binary ends it. The binary gets
   it as `Event::Program` when it changes, and `has_running_status` holds
   while it lasts.
3. **text: add a sparkle icon**, a star of four points with curved sides.
4. **ui: mark the tabs of an agent** with the sparkle before the status,
   in the tab bar and in the tab list.
5. **app: mark the tabs that run Claude Code**, whose program is
   `claude-code`, unless `mark-claude-tabs` is `#false`.

`docs/sequences.md`, the vision (5.5) and the `AGENTS.md` of each crate
change with the step that changes what they describe. The release
records the change in `CHANGELOG.md`.

## Decisions and their reasons

| Decision                                                                                                                        | Reason                                                                                                                                                      |
| ------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Know Claude Code by the `app` of its reports, not by its process                                                                | The protocol is documented, needs no polling, and works for a session over ssh too. The maintainer chose it                                                 |
| Only the root record names the program                                                                                          | The parts of a program, such as the background commands of Claude Code, may name apps of their own                                                          |
| The program ends at a clear that leaves no record, OSC 133 A, RIS, or when the tab prints with its shell back in the foreground | Claude Code clears its records on exit; the rest are the ends of a program that the spec names, and the last one covers a session that was killed           |
| The sparkle shows whatever the status, before the status icon                                                                   | The maintainer wants the tabs of Claude Code told apart in every state, and the status keeps its meaning                                                    |
| A star of four points with curved sides, drawn by rappel                                                                        | Reads at 16 px. The maintainer chose it over a star with a small one and over the six-spoke asterisk, which looks like the glyph Claude Code puts in titles |
| `mark-claude-tabs`, on by default                                                                                               | The maintainer wants the mark, and configurable                                                                                                             |

## Hidden behaviour changes

- Step 2: while a terminal knows the program that runs, even with only a
  `done` record left, its IO thread asks the PTY for its foreground each
  time the tab prints.
- Step 5: a tab that runs Claude Code is wider by the sparkle and its
  gap, 22 px.

## Limits

- A Claude Code that runs inside tmux checks tmux for support, not
  rappel, and reports nothing, so its tab has no sparkle.
- A tab whose own process is Claude Code, as after `exec claude`, loses
  the sparkle at its next print, since that process then always holds
  the foreground, as it loses `working` and `blocked`.
- A Claude Code stopped with Ctrl+Z loses the sparkle once the shell
  prints, until it reports again.
- `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` turns the reports of Claude Code
  off (`docs/plans/program-status.md`), and the sparkle with them.

## Progress

- [x] Plan
- [x] The program that reports its status in `rappel-vt`
- [x] The sparkle icon
- [ ] The sparkle on the tab bar and in the tab list
- [ ] The tabs that run Claude Code
