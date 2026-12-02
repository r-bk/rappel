# Program status

Status: done. Three dots that light one a second have since taken the
place of the turning ring (`docs/plans/busy-cpu.md`).

## Why

Claude Code reports through OSC 7501, the Program Status Protocol, whether
a session works, waits on the user, or is done, in every terminal that
answers the protocol's query
([terminal-config](https://code.claude.com/docs/en/terminal-config.md#see-session-status-in-your-terminal)).
The maintainer wants a tab to show when the session in it waits for an
answer or a permission, is done, or failed, also while the band is hidden.

The protocol is not tied to Claude Code. Any program may report through
it, and its author made proofs of concept for Codex, Terraform and Homebrew
([post](https://mitchellh.com/writing/program-status-osc7501)).

## The protocol

Revision 0.4 of 2026-10-10
([spec](https://www.superlogical.com/rex/docs/build/program-status),
[proposal](https://control-codes.page/proposals/osc-7501/)):

- A report is `OSC 7501 ; pairs ST`, the pairs `key=value` joined by `:`.
  A key is `[a-z]+`, a value `[A-Za-z0-9_.,+/=-]*`. A malformed pair is
  skipped, an unknown key ignored, and a repeated key takes the last value.
- `state` is required: `idle`, `working`, `done`, `blocked`, `error`, or
  `clear`, which removes the record and all below it, or every record
  without an id. A report without a known state is ignored.
- `id` is `segment(/segment)*`, each `[A-Za-z0-9_.+-]{1,32}`, at most 8
  deep and 128 bytes. Without it the report is about the root record. A
  bad id voids the report.
- `kind`, for `blocked` only: `permission`, `question` or `auth`.
  `progress`, for `working` and `blocked`: 0 to 100. `app`:
  `[A-Za-z0-9_.+-]{1,32}`, inherited from the nearest record above. `title`
  and `msg`: base64 of UTF-8 without controls, 192 and 2048 bytes decoded.
  An invalid optional value counts as absent; bad base64 or a control in
  the text voids the report.
- Each report replaces its record whole. A terminal keeps at least 64
  records, at most 256, and drops the one updated longest ago.
- The query `OSC 7501 ; ? ST` gets
  `OSC 7501 ; ? : states=idle,working,done,blocked,error : kinds=permission,question,auth ST`.
  A program sends DA1 after it and takes a DA1 reply that comes first as
  no support.
- `working` and `blocked` records go when the program exits or a prompt
  starts (OSC 133 A). `done` and `error` stay until the terminal decides,
  "for example when the user returns to the terminal and presses a key".
  RIS removes all records.
- A sequence holds at most 4096 bytes. The terminal shows no markup from
  the text, and should rate-limit the notifications that records cause.

Claude Code 2.1.334, started in a pty that answers as rappel would, sent
the query and DA1 at start, then `OSC 7501 ; state=idle:app=claude-code`,
left the status glyph out of its title, and sent `state=clear` on exit.
Without an answer it sent no report and kept the glyph. Inside tmux it asks
tmux instead, and `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` turns the reports
off with the title. Since 2.1.326 it also lists background commands,
monitors and MCP tasks
([CHANGELOG](https://raw.githubusercontent.com/anthropics/claude-code/main/CHANGELOG.md)).

A prompt that needed no tool then gave `state=working:app=claude-code`
when it was sent and `state=done:app=claude-code` when the answer was
complete, with no `msg`, no record below the root, no bell, no OSC 9;4 and
no OSC 9 or OSC 777. `/exit` sent `state=clear` twice. A permission prompt
was not tried; the docs call it waiting on the user, which the protocol
names `blocked` with `kind=permission`.

A prompt that read a file gave `state=working` again at each step of the
turn, 3.7 to 5.5 s apart, with a `msg` that names the step, such as
"Reading README.md".

## What

1. **vt: support the Program Status Protocol.** Parse the reports, keep the
   records of the terminal, answer the query, drop `working` and `blocked`
   at OSC 133 A and all at RIS. Give the binary the record that the tab
   shows through `Event::Status`, when it changes.
2. **text: draw icons for the states** that want the user.
3. **ui: show the status of a tab** in the tab bar and in the tab list.
4. **pty: expose whether the shell holds the foreground** of its PTY.
5. **app: keep the status of each tab.** Show `working` and `blocked`
   while they last, and `done` and `error` until the tab shows.
6. **app: drop the running status when the shell is back in front.**
   Drop `working` and `blocked` when the tab prints with its shell back
   in the foreground.
7. **app: notify on a status that wants the user**, when the tab does not
   show, the band is hidden or rappel lacks the focus.
   `notify-on-status-blocked`, `notify-on-status-done` and
   `notify-on-status-error` turn each off.
8. **text: draw the ring of an unknown share at a turn**, faint in one
   quarter.
9. **ui: turn the ring of an unknown share** in the tab bar and in the
   tab list.
10. **app: turn the ring while a program works**, once round in 4 s while
    the band shows.

`docs/sequences.md`, the vision (1.1, 5.5) and the `AGENTS.md` of each
crate change with the step that changes what they describe. The release
records the change in `CHANGELOG.md`.

## Decisions and their reasons

| Decision                                                                                                                                                                                                     | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `rappel-vt` keeps the records                                                                                                                                                                                | The protocol keeps records per terminal and resets them at OSC 133 A and RIS, which `rappel-vt` sees in order with the output. The binary sees only the events of a batch, of which it keeps the newest of each kind                                                                                                                                                                                                                                                                                                                                                                                           |
| The tab shows the root record, unless a part is `blocked` and the root is not, or else the most urgent other one: `blocked`, `error`, `working`, `done`, then `idle`                                         | A program reports itself in the root record, and the records below it are its parts, such as the background commands that Claude Code lists. A part that works or fails must not hide what the program says of itself, but a part that waits on the user needs the user whatever the root says                                                                                                                                                                                                                                                                                                                 |
| The status takes the place of the OSC 9;4 progress before the title, and the progress shows when no status does                                                                                              | One place keeps the width of the tab steady, and a status says more about a program than its share                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `working` shows as OSC 9;4 does: its share, or the ring of an unknown share                                                                                                                                  | The same meaning gets the same look                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| The ring of an unknown share turns on a clock of rappel's own, a 48th of a turn 12 times a second, while the band shows                                                                                      | Claude Code leaves its turning glyph out of the title once the query is answered, and reports `working` once per step, seconds apart, so a turn per report would stall. The maintainer found a turn in 1 s and then in 2 s too fast, and 12 steps a turn too coarse, and chose 4 s after seeing 2, 3 and 4 s side by side. Twelve steps a second keep the frames far below the refresh rate                                                                                                                                                                                                                    |
| The ring stands still while the desktop reduces or turns off animations                                                                                                                                      | As the tab moves do                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `blocked` shows a disc in the accent with an exclamation mark, `done` a check mark, `error` a disc in the color of errors with a cross; `blocked` and `error` also get the line of a tab that wants the user | Chosen by the maintainer. Each state that wants the user can be told apart at a glance                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `done` and `error` show until the tab shows, `working` and `blocked` while they last                                                                                                                         | `done` and `error` tell that something happened, which the user has seen once the tab shows, as the mark of output while hidden. The spec leaves it to the terminal                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `working` and `blocked` go when the tab prints with its shell back in the foreground                                                                                                                         | The spec drops them when the program exits. A shell prints its prompt after the program in front ends, and rappel's shells send no OSC 133 by default (vision 12). Claude Code clears its records when it quits, so this covers a crash. The IO thread checks, since a tab that does not show wakes no main loop when it prints. It asks the master, one call, only while such a record is left, or a program is known (`docs/plans/claude-tabs.md`). It checks before it reads the output, so that a report that the shell prints itself, as a function that wraps a command does, lives until the next print |
| No timeout, unlike the 15 s of OSC 9;4                                                                                                                                                                       | The spec asks for no heartbeat, and a program that waits on the user reports nothing for minutes                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| Notify when a record turns `blocked`, `done` or `error`, on the rules of OSC 9                                                                                                                               | The user wants to know while elsewhere. The notification of the tab that shows while rappel has the focus is dropped, as for OSC 9, and each tab posts at most one a second (`Notices`)                                                                                                                                                                                                                                                                                                                                                                                                                        |
| The notification is titled after the tab, and its body is `msg`, or else a sentence for the state and kind that names `app`                                                                                  | `msg` is what the program wants to say. The tab is how the user finds the program                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `notify-on-status-blocked`, `notify-on-status-done` and `notify-on-status-error`, each on by default                                                                                                         | Chosen by the maintainer: all three notify, and each can be turned off alone                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| Answer the query with both lists                                                                                                                                                                             | The spec allows leaving them out, but a full answer needs no reader to know the defaults                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| `title` is kept, not shown                                                                                                                                                                                   | Claude Code sets the title through OSC 0 too, and a tab shows one title                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `msg` shows only in the notification                                                                                                                                                                         | The tab has no room for it. The tab list may show it later                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| No status survives a restart                                                                                                                                                                                 | A status describes a process, which a restart ends                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |

## Hidden behaviour changes

- Step 1: rappel answers `OSC 7501 ; ?`, so Claude Code leaves the status
  glyph out of its titles, and the titles of its tabs change.
- Step 1: every program that asks gets an answer, and may report from then
  on.
- Step 6: while a tab has a `working` or `blocked` record, its IO thread
  asks the PTY for its foreground each time the tab prints.
- Step 7: a program that reports `done`, `blocked` or `error` while the
  user is elsewhere posts a desktop notification, on by default.
- Step 8: the ring of an OSC 9;4 progress without a share gets a faint
  quarter.
- Step 10: while the band shows the ring of an unknown share, rappel draws
  12 frames a second. The ring of an OSC 9;4 progress without a share
  turns too.

## Limits

- A tab whose own process is the program, as after `exec claude`, drops
  `working` and `blocked` at its next print, since that process then
  always holds the foreground.
- After a crash inside a nested shell, such as `sudo -i`, `working` and
  `blocked` stay until a new report replaces them or the shell of the tab
  is back in the foreground, since only the shell of the tab counts.
- A report that the shell prints itself goes at the next print of the
  tab while the shell holds the foreground, such as its own `echo`.

## Progress

- [x] Plan
- [x] The Program Status Protocol in `rappel-vt`
- [x] Icons for the states
- [x] The status on the tab bar and in the tab list
- [x] Whether the shell holds the foreground of its PTY
- [x] The status of each tab
- [x] The end of running statuses when the shell is back in front
- [x] Notifications
- [x] The turning ring
