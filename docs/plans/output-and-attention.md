# Command output, quick pick and the tabs that need you

Status: done. Step 11, opening a picked path in an editor, waits in
Later (vision 21).

## Why

Much of the time in rappel goes to the output of commands and to what
comes after it: copying an error into an agent, opening the file and the
line that a compiler names, finding the tab that waits for an answer.

- rappel marks where each prompt starts (OSC 133 A) and nothing more. It
  cannot tell where the output of a command starts and ends, whether the
  command failed, or when a long one ended while the user was elsewhere.
- Text is picked out of the output with the pointer only.
- The tab list shows the tabs in their order, wherever the one that needs
  the user is.

The maintainer chose three features from a comparison of rappel with
other terminals (2026-12-14):

1. **Command marks:** the output and the exit status of each command,
   from the shell, and what rappel does with them.
2. **Quick pick and copy mode:** links, paths and hashes picked from the
   screen by key, and the scrollback walked and selected with the
   keyboard.
3. **The tabs that need you:** the tab list shows them first, and a key
   goes to the next one.

The features that the comparison found and the maintainer left for
later are listed at the end, under [For later](#for-later).

The plan is done when:

- a pane whose shell sends the marks shows which commands failed, copies
  the output of the last command with one key, and notifies when a long
  command ends while the user is elsewhere
- bash and zsh send the marks through a script of rappel's own
- a key labels the links, paths and hashes on the screen, and a label
  copies, types or opens its text
- copy mode selects any text of the scrollback without the pointer
- the tab list shows the tabs that need the user first, and a key
  switches to the most urgent one

## Sources

- The semantic prompts proposal ([semantic-prompts]):
  - `A` does a fresh line, then starts a command and its prompt
    ([sp-a]).
  - `B` ends the prompt and starts the input, and `C` ends the input and
    starts the output ([sp-b], [sp-c]).
  - `D` ends the command, with an exit code, 0 for success, and an
    `err=` option that takes precedence: empty is success, any other
    value an error. A command cancelled while its line was edited sends
    no `C`, only a `D` ([sp-d], [sp-cancel]).
  - A terminal ignores an option whose name it does not know
    ([sp-options]).
- Shells:
  - fish sends the marks itself since 4.0 ([fish-4.0]).
  - Nushell sends them by default, through `shell_integration.osc133`
    ([nushell-config]).
  - bash shows `PS0` after it reads a command and before it runs it,
    since 4.4 ([bash-ps0]), and `PROMPT_COMMAND` can be an array since
    5.1 ([bash-prompt-command]).
  - zsh runs the functions of `precmd_functions` before each prompt and
    those of `preexec_functions` before each command ([zsh-hooks]).
  - bash gives a command that a signal ended the status 128 and the
    number of the signal ([bash-status]), so 130 after Ctrl+C, whose
    SIGINT is 2 ([signal]).
- VTE's `vte.sh`, which Ubuntu installs in `/etc/profile.d`
  ([libvte-common]), sends OSC 7 and the marks for bash and zsh. It does
  nothing unless `VTE_VERSION` is at least 3405 ([vte-gates]), and rappel
  removes `VTE_VERSION` from the environment of its shells
  (`crates/rappel-pty/src/env.rs`). For bash it puts `D` with the status
  and `A` before the prompt in `PS1`, `B` after it, and `C` in `PS0`
  ([vte-marks]).
- The OpenURI portal opens a file or a URI, with no line in its options
  ([openuri]), and a `file:` URI has no place for a line ([rfc8089]).
- Editors take a line in their own forms: `+LINE,COLUMN` in nano
  ([nano]), `+LINE:COLUMN` in Emacs ([emacs]), `+LINE` in Vim ([vim]).

## What rappel does today

- `OSC 133 ; A` sets `Row.prompt` on the cursor row of the shown grid
  (`crates/rappel-vt/src/terminal.rs`, `osc_dispatch`). The mark moves
  into the scrollback with its row, goes to the first row of a line on
  reflow, and leaves with the row on a trim or an erase of the display.
  `A` starts no fresh line, and `B`, `C` and `D` are dropped
  (`docs/sequences.md`).
- `scroll-to-previous-prompt` and `scroll-to-next-prompt` move the view
  between marked rows, on the primary screen only.
- `A` also ends the working and blocked statuses of OSC 7501
  (`Records::end_running`).
- rappel ships no script for shells. Stock bash in rappel sends neither
  OSC 7 nor the marks (vision 12).
- `rappel-vt` has no clock, and keeps only the newest event of each kind
  until the main loop takes them (`Event::supersedes`).
- Selections are of cells, words or lines, from the pointer only
  (`crates/rappel-vt/src/selection.rs`, `crates/rappel/src/pointer.rs`).
  A resize clears them, and so does a change of a line they cover or its
  leaving the scrollback (`check_selection`).
- URLs are found in the text by `URL` in `crates/rappel-vt/src/links.rs`,
  besides the links of OSC 8, and open on Ctrl and a click. The pointer
  over a link of OSC 8 shows its target first, and `links::target`
  refuses a web link with a user name before its host. A `file:` link
  opens through `OpenFile` of the portal. Bare paths are not found.
- Search, the tab list, renaming, the tab menu and the question before a
  close each take the keyboard as a mode of their own in the main loop
  (`crates/rappel/src/main.rs`), as `docs/keyboard.md` (7) describes:
  every key goes to the mode and none to the shell, and the key that
  closes it keeps its repeats and its release. They close when rappel
  hides, and search also when the focused pane changes.
- The tab list keeps the order of the tabs and filters them by a part of
  their titles (`crates/rappel-ui/src/tab_list.rs`).
- Each pane has marks (`crates/rappel/src/marks.rs`): the status of
  OSC 7501, progress, the sparkle of Claude Code, and an attention flag
  that a bell, output while rappel was hidden, or a turn of the status
  while unseen sets. They clear once the pane is seen. A tab shows the
  status that most needs the user, in the order error, blocked, done
  (`need` in `marks.rs`).

## Command marks

### What rappel takes from the shell

| Mark | rappel today  | Planned                                                                                                           |
| ---- | ------------- | ----------------------------------------------------------------------------------------------------------------- |
| `A`  | marks the row | marks the row and keeps the column where the prompt starts; ends a command that no `D` ended, with no status      |
| `B`  | dropped       | dropped                                                                                                           |
| `C`  | dropped       | marks the place of the cursor as the start of the output and starts a command, after ending one that no `D` ended |
| `D`  | dropped       | ends the command that `C` started, with its status                                                                |

- A `D` that follows no `C` ends nothing. `vte.sh` sends `D` before every
  prompt, the first one too, and a command cancelled while its line was
  edited sends no `C` ([sp-cancel]).
- A command fails when `err=` holds a value, or else when its exit code
  is a number other than 0 and 130. 130 is what bash reports after
  Ctrl+C ([bash-status], [signal]), which the user pressed while looking.
  A `D` without a code ends the command with no status: neither failed
  nor succeeded.
- `aid`, `k`, `cl` and the options that rappel does not know are
  ignored.
- The marks count on either screen, as `A` does today. The rows of the
  alternate screen lose them when it ends, but the command still ends,
  so that a program that left the alternate screen on does not keep its
  command open.
- Its output ends where the prompt that follows starts, at the column of
  `A`, so that output without a final newline, which bash leaves on the
  row of the next prompt, keeps its last row. Reflow moves that column
  with its cell.
- `rappel-vt` keeps the state of the last command: running, or ended with
  its status, and a count of the commands. The IO thread reads that state
  after each parse and reads its clock when it changed, so that the times
  are right while the main loop, as when the band hides, takes its
  events late. A command that starts and ends within one read lasts 0 s.

### A script for bash and zsh

- `rappel shell-integration bash` and `rappel shell-integration zsh`
  print a script that `~/.bashrc` or `~/.zshrc` sources:

  ```bash
  [ "$TERM_PROGRAM" = rappel ] && command -v rappel >/dev/null &&
      source <(rappel shell-integration bash)
  ```

  In zsh the second line is `eval "$(rappel shell-integration zsh)"`. zsh
  does not wait for the command of a `source <(command)`, and when that
  command ends while zsh draws its first prompt, the prompt can get lost.
  In a test it did in 43 of 29,616 starts, and with `eval` in none of
  16,560.

- In bash the script puts `D` with the status and `A` in `PS1` before
  the prompt and `B` after it, and `C` in `PS0`, as `vte.sh` does
  ([vte-marks]).
- In zsh a function of `precmd_functions` sends `D` with the status,
  which zsh gives every hook function ([zsh-hooks]), `PS1` holds `A` and
  `B`, and a function of `preexec_functions` sends `C`.
- The function that the script adds last to `PROMPT_COMMAND`, as an
  array, or to `precmd_functions` sends OSC 7 with `$PWD`, with `%`, `?`,
  `#` and the controls percent-encoded, and puts the marks back when a
  prompt theme wrote `PS1` or `PS0` again.
- It sends nothing in a shell that is not interactive, or whose `PS1`
  already holds `]133;`, nor in bash older than 5.1, where
  `PROMPT_COMMAND` cannot be an array ([bash-prompt-command]).
- rappel sets `TERM_PROGRAM=rappel` in the environment of its shells, so
  that the script runs in rappel alone. The name stays in the
  environment of every program in the pane.
- fish 4.0 and later and Nushell need no script ([fish-4.0],
  [nushell-config]). Other shells send no marks.

### What the marks give

- **Failed commands:** the prompt row of a failed command shows a bar of
  the palette's red, twice as thick as an underline, along its left edge,
  over the first cell, in the scrollback too. The maintainer judges the
  look by eye on the pull request.
- **The last output:** `copy-last-output` copies to the clipboard the
  output of the last command whose output holds text, from its first row
  of output to where the next prompt starts, or to the cursor, without
  the blank rows at its end. An empty command, as a blank Enter in
  Nushell sends, does not count.
- **A long command ended:** when a command that ran for at least
  `notify-on-command-done` seconds ends while the user is elsewhere,
  rappel posts a desktop notification and sets the attention flag of the
  pane, which marks its tab. Elsewhere means what it means for the
  statuses of OSC 7501: unless the tab shows while rappel has the focus
  and the band shows (`crates/rappel/AGENTS.md`). The title is the label
  of the tab, and the body says that the command succeeded, failed, or
  ended, with its exit code when it is a number, and how long it ran.

## Quick pick

- `pick` labels the texts on the shown rows of the focused pane that a
  user would want to take:
  - links of OSC 8, and URLs as `URL` finds them
  - paths: absolute, from `~`, `./` or `../`, or relative with a `/` or
    an extension, each with an optional `:LINE` and `:LINE:COLUMN`, and
    without a blank, a quote, a backslash, `$`, a backtick, a colon,
    `=`, `,`, `;`, `|`, a bracket of any kind or a control character, so
    that the punctuation of a message around a path stays out of it; a
    word after `$` is a variable
  - hashes: from 7 to 64 lowercase hexadecimal digits with at least one
    letter, as a commit or a checksum
- The texts do not overlap: a link or a URL takes the paths and hashes
  inside it.
- A path counts only when it exists, from the working directory of the
  shell as `/proc` gives it for a relative one, with `~` as the home
  directory. That leaves out most words that only look like paths. OSC 7
  does not count here, since any program in the pane can send it, and a
  label would then open another file than the one it names. The lookups
  run on a thread of their own, and a path not found within 100 ms gets
  no label, so that a directory that hangs, such as one of a network
  file system, does not hold up the pick. While the thread of an earlier
  pick still runs, a pick offers no path, so that such threads do not
  pile up.
- The pick reads the texts and takes the snapshot that it draws under
  one lock, so that output that arrived since the last frame does not
  put a label over another text.
- Ctrl and Shift still held from the key that opened the pick count for
  a label only once released and pressed again, so that a label typed
  with the chord still down copies its text rather than opening it.
- Each text gets a label of one or two letters, from the home row first
  and then from the rest of the alphabet, drawn over its start. The texts
  nearest to the bottom get the shortest labels, and no label starts
  another. With more texts than labels, those farthest from the bottom
  get none.
- The pick draws the rows it labeled as they were when it opened, so
  that each label stays on its text. Output still goes into the
  terminal, and shows when the pick closes.
- Typing a label takes its text and closes the pick:
  - the label alone copies the text to the clipboard
  - with Shift, the text is typed into the pane as a paste, so that it
    lands on the command line
  - with Ctrl, the text opens, as Ctrl and a click open a link, with the
    checks of `links::target`: a URL through the portal, a path with
    `editor` when it is set, and otherwise the file through the portal,
    without its line ([openuri]); a hash does not open, so Ctrl on its
    label only closes the pick
- A link of OSC 8 copies and types the text that shows, never its
  target, which any program in the pane writes. With Ctrl its target
  shows first, as when the pointer is over it, and opens on Enter.
- `editor` holds a command and its arguments, with `{file}`, `{line}`
  and `{column}` in them, since each editor takes the line in a form of
  its own ([nano], [emacs], [vim]). `{file}` is the absolute path, and a
  path without a line gives line 1 and column 1. rappel runs the command
  without a shell, in the working directory of the pane, so no text from
  the screen reaches a shell. With `tab=#true` it runs in a new tab in
  place of the shell, and the tab closes when it exits:

  ```kdl
  editor "nvim" "+{line}" "{file}" tab=#true
  ```

- While the pick shows, every key goes to it and none to the shell, as
  for the tab list (`docs/keyboard.md`, 7). Keys match as bindings do: a
  label by the key that types it, or by its base key on a layout whose
  letters are not ASCII. The text of an input method goes nowhere.
- Escape closes the pick, and so do a switch of tab, a change of the
  focused pane, the end of the pane, a resize, the question before a
  close and a hide, as for search, and a press of a button or the wheel,
  which would act on rows that the pick no longer shows as they are.

## Copy mode

- `copy-mode` puts a cursor of its own on the focused pane: at the
  terminal's cursor when it shows, otherwise on the last row of the
  view. Copy mode works on the alternate screen too, over the rows it
  shows.
- Keys move the cursor, and the view follows it:

  | Keys                              | Move                                     |
  | --------------------------------- | ---------------------------------------- |
  | the arrows, `h` `j` `k` `l`       | by a cell or a row                       |
  | Ctrl with Left and Right, `b` `w` | by a word, as a double click selects one |
  | Home and End, `0` `$`             | to the start or the end of the line      |
  | Page Up and Page Down             | by a page                                |
  | `g` and `G`                       | to the top or the bottom                 |
  | `[` and `]`                       | to the previous or next prompt           |

- `v` starts or ends a selection of cells and `V` one of lines. `o`
  selects the output of the command under the cursor, where the shell
  sends the marks.
- `y` or Enter copies the selection to the clipboard and leaves copy
  mode. Escape clears the selection, and a second Escape leaves.
- `/` opens the search field, which works as it does outside copy mode.
  When the field closes, the copy cursor goes to the start of the match
  that showed.
- Every key goes to copy mode and none to the shell, and keys match as
  for the pick. The text of an input method goes nowhere.
- Copy mode holds the view where it is, at the bottom too: output that
  arrives does not move it. Leaving copy mode puts the view back at the
  bottom if it was there when copy mode began.
- A line that leaves the scrollback takes the cursor to the oldest line,
  and a selection whose lines change or leave clears, as a selection of
  the pointer does.
- Starting copy mode clears a selection of the pointer, and a press of
  a button leaves copy mode, so that the two never mix.
- A switch of tab, a change of the focused pane, the end of the pane, a
  resize, the question before a close, a hide and a press of a button
  leave copy mode, and so do a switch of screens and a reset, which
  change the lines under the cursor. The wheel still scrolls the view.
- A label in the tab bar, "Copy mode" and "Esc", shows while copy mode
  lasts, since the keys that go nowhere otherwise look like a frozen
  terminal. It lies outside the terminal, so that it hides no text that
  the user may want to select, and the tabs make room for it, so that it
  hides no title either. A press on it leaves copy mode. The label hides
  while the search field shows, and the tabs stay in place.
- The snapshot gives the cursor of copy mode in place of that of the
  shell, as a block that does not blink, so the terminal view draws it
  as it draws the cursor, and step 13 needs no change of its own.

## The tabs that need you

- A pane needs the user when its program reports an error or is blocked
  (OSC 7501), when it carries the attention flag, or when its program is
  done and the user has not seen it yet. That is their order of urgency:
  error and blocked in the order of the mark of a tab (`need` in
  `marks.rs`), so that the list and the marks agree.
- The tab list shows the tabs that need the user first, the most urgent
  first and in the order of the tabs within the same urgency, then the
  other tabs in their order. A thin line parts the two groups. Filtering
  keeps that order.
- When a tab needs the user, the list opens with the most urgent one
  selected, so that Enter goes to it. Otherwise it selects the current
  tab, as today.
- `next-tab-that-needs-you` takes the tabs that need the user, ordered by
  urgency and then by their order, and switches to the first after the
  current tab in that list, from its start again past its end. It
  focuses the pane of that tab that needs the user most. With no such
  tab it does nothing. Pressed again, it goes on through the list.

## Settings and keys

| Setting                  | Default  | What                                                                                              |
| ------------------------ | -------- | ------------------------------------------------------------------------------------------------- |
| `notify-on-command-done` | `#false` | the seconds that a command runs before its end posts a notification, from 1 to 86400, or `#false` |
| `editor`                 | not set  | the command that opens a path at its line, with `tab=#true` to run it in a new tab                |

| Action                    | Key          |
| ------------------------- | ------------ |
| `copy-last-output`        | Ctrl+Shift+L |
| `pick`                    | Ctrl+Shift+P |
| `copy-mode`               | Ctrl+Shift+S |
| `next-tab-that-needs-you` | Ctrl+Shift+A |

The keys are free in rappel's defaults (`DEFAULTS` in
`crates/rappel/src/bindings.rs`), and no default of GNOME 51 or of IBus
takes them: GNOME binds Ctrl+Shift only with Alt or on volume keys
([gnome-wm-keys], [mutter-keys], [mutter-wayland-keys], [shell-keys],
[media-keys]), and IBus only Ctrl+Shift+U ([ibus-keys]).

## What

All the steps land in one pull request, a commit each, as the
maintainer chose (2026-12-15), and each commit keeps the check passing.
Each step updates the docs of what it changes, as `AGENTS.md` asks:
`docs/sequences.md` for the marks, `docs/keyboard.md` for the keys and
the modes, `docs/rendering.md` for what is drawn, and the printed
defaults for the settings.

### Command marks

1. **vt: support the command marks of OSC 133.** `C` and `D` as the
   table says, the column of `A`, and the state of the last command. The
   row's `prompt` flag becomes a set of marks that reflow, the
   scrollback and the erase of the display keep as they keep it now.
2. **pty: set TERM_PROGRAM to rappel.** The decision of
   `docs/plans/agent-sequences.md` to set none gets a note that this plan
   changes it.
3. **app: add scripts of shell integration for bash and zsh.** The
   scripts live in `crates/rappel/src/shell/`, are printed by
   `rappel shell-integration`, and are tested by running them in bash and
   zsh under a PTY when the shell is installed. Vision 12 follows.
4. **app: time the commands of each pane.** The IO thread reads the
   state of the last command and stamps its start and its end. It lands
   in step 7, the first that uses the times.
5. **ui: mark the prompts of failed commands.**
6. **app: add copy-last-output.** A commit before it,
   `vt: find the text of the last command output`, gives the text.
7. **app: notify when a long command ends.** A commit before it,
   `config: support a number that #false turns off`, reads the setting.

### Quick pick and copy mode

8. **vt: find the texts that quick pick offers.** Paths and hashes join
   `URL` in `crates/rappel-vt/src/links.rs`, over the shown rows, with
   wrapped lines joined as `url_at` joins them.
9. **ui: draw the labels of quick pick.**
10. **app: add quick pick.** Copy, type and open through the portal.
11. **app: open picked paths with an editor.** The `editor` setting, and
    a tab that runs a program in place of a shell. Left for later
    (2026-12-16), with a choice for the maintainer. rappel starts no
    program outside a PTY, and closing the descriptors that such a
    program would inherit takes a new item in `rappel-unsafe`, for
    `std::process::Command`. The other way runs the editor only in a tab
    of its own, which needs no new item but suits only editors that run
    in a terminal: the launcher of a graphical one returns at once, and
    its tab would only flash.
12. **vt: move a cursor of copy mode.** Moves by cell, word, line, page
    and prompt over absolute lines, and selections that follow it.
13. **ui: draw the cursor of copy mode.** Nothing to change: the
    snapshot gives the cursor of copy mode in place of that of the shell.
14. **app: add copy mode.**

### The tabs that need you

15. **ui: order the tab list by urgency.** The thin line between the two
    groups, and the selection of the most urgent tab.
16. **app: show the tabs that need you first in the tab list.** It lands
    in step 15, since the list takes the marks when it opens.
17. **app: add next-tab-that-needs-you.**

### Records

18. **changelog: record** each feature when it lands.

## Decisions and their reasons

| Decision                                                    | Reason                                                                                                                                                                                           |
| ----------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| These three features first                                  | The maintainer's choice (2026-12-14)                                                                                                                                                             |
| One pull request, a commit for each step                    | The maintainer's choice (2026-12-15)                                                                                                                                                             |
| The plan names features, not other terminals                | The maintainer's choice (2026-12-14)                                                                                                                                                             |
| A script that the user sources, not one that rappel injects | rappel starts the shell as the user set it up (vision 12), and a line in `~/.bashrc` shows where the marks come from. `docs/plans/shell-integration.md` changes this: rappel loads it on its own |
| `TERM_PROGRAM=rappel`                                       | The script needs to know that it runs in rappel, and `TERM` is `xterm-256color` when the terminfo entry of rappel is not installed                                                               |
| `vte.sh` left alone                                         | It checks `VTE_VERSION` ([vte-gates]), and setting that would tell programs that rappel is VTE                                                                                                   |
| OSC 7 with `$PWD`                                           | The directory as the prompt shows it, with its links, as `vte.sh` sends it                                                                                                                       |
| `D` without `C` ends nothing                                | Scripts send `D` before every prompt, and a cancelled command sends no `C` ([sp-cancel])                                                                                                         |
| `A` and `C` end a command that no `D` ended                 | Nushell sends no `D` after a blank Enter, and a program can end on the alternate screen                                                                                                          |
| `err=` before the exit code                                 | The proposal gives it precedence ([sp-d])                                                                                                                                                        |
| 130 is no failure                                           | The user pressed Ctrl+C while looking                                                                                                                                                            |
| The column of `A` kept                                      | bash leaves output without a final newline on the row of the prompt, and `A` starts no fresh line                                                                                                |
| The IO thread times commands                                | The marks carry no times, `rappel-vt` has no clock, and the main loop takes events late while the band hides                                                                                     |
| No notification by default                                  | The maintainer's choice (2026-12-16)                                                                                                                                                             |
| The failure mark over the first cell                        | The grid has no margin to draw in                                                                                                                                                                |
| Paths only when they exist                                  | Prose holds many words with a `/`, and the shown rows are few, so the lookups are few                                                                                                            |
| No blanks, quotes or `$` in a path                          | Such words are prose far more often than paths                                                                                                                                                   |
| Hashes with a letter                                        | Digits alone are numbers far more often than hashes                                                                                                                                              |
| The labeled rows kept as they were                          | Output scrolls the rows, and a label would then sit on another text than the one it takes                                                                                                        |
| The text of a link of OSC 8, not its target                 | The target is hidden and any program writes it; opening it shows it first, as the pointer does                                                                                                   |
| An `editor` setting with placeholders                       | The portal takes no line ([openuri]), and editors take it in different forms ([nano], [emacs], [vim])                                                                                            |
| The editor run without a shell                              | The path and the line come from the screen, which any program writes, and each shell quotes in its own way                                                                                       |
| Ctrl opens a picked text                                    | Ctrl with a click opens a link already                                                                                                                                                           |
| The urgency of the tab mark                                 | The list and the marks of the tabs agree                                                                                                                                                         |
| Steps that follow the crates                                | A crate's part lands with its tests before the crate that uses it, so each commit passes the check                                                                                               |

## Hidden behaviour changes

- `OSC 133 ; C` and `OSC 133 ; D`, dropped until now, mark rows and end
  commands. Under fish 4.0 and later and Nushell this starts without any
  change by the user: failed commands get the mark.
- Every program in a pane sees `TERM_PROGRAM=rappel`. Until now rappel
  removed an inherited `TERM_PROGRAM` and set none.
- With the script, bash and zsh send OSC 7, so a new tab or pane opens
  in `$PWD`, with its links, where it opened in the resolved directory of
  `/proc/<pid>/cwd` until now (vision 12).
- The tab list changes its order and its first selection when a tab
  needs the user.
- Ctrl+Shift+L, Ctrl+Shift+P, Ctrl+Shift+S and Ctrl+Shift+A no longer
  reach the programs in the panes.
- A path that quick pick opens with `editor` runs the command that the
  user set; nothing runs without it.

## Limits

- bash and zsh send the marks only with the script. Sourcing it starts
  `rappel` once in every interactive shell of a pane.
- A prompt theme that writes `PS1` again after the script's function has
  run drops the marks until the next prompt.
- A shell inside a shell, as `bash`, `sudo -i` or `ssh` run from the
  prompt, ends the outer command with its own marks, so that command ends
  with no status and posts no notification.
- Every exit code other than 0 and 130 counts as failed, the one of
  `grep` without a match too.
- Over ssh, the marks come only from a remote shell that sends them, and
  quick pick looks up the paths that it prints on this machine.
- A tool that prints paths from another directory than that of the
  shell, such as the root of a project, gets no label for them.
- A hash of digits alone, about one in 27 of the abbreviations of 7 digits,
  gets no label.
- Quick pick sees the shown rows only, and has no patterns of the user's
  own.
- Copy mode has no rectangular selection, since rappel has none.
- Without `editor`, a path opens at its start.
- rappel finds the editor on its own `PATH`, that of the session, not on
  one that `~/.bashrc` sets. A full path in `editor` avoids that.
- A tab of the editor comes back after a restart with a shell, as every
  restored tab does.

## To verify by hand

- bash and zsh with the script, fish 4, Nushell: the marks of failed
  commands, `copy-last-output` after a command with and without output,
  after `printf foo` and after a blank Enter, and with
  `notify-on-command-done 10.0`, a notification after `sleep 15` while
  another tab shows, none after `sleep 15` while the tab shows, none
  after Ctrl+C.
- The time that sourcing the script adds to the start of a shell.
- Quick pick on the output of `cargo build` with errors, `git log`, and
  a page of URLs: the labels, copy, type into the prompt, open in an
  editor on the desktop and in Neovim in a new tab. The labels while
  Claude Code prints, and with a Hebrew layout.
- Copy mode on a long output, across a wrapped line, on the alternate
  screen of `less`, and while output arrives.
- The tab list and `next-tab-that-needs-you` with a Claude Code tab
  waiting for a permission, a tab that rang the bell, and a done one.

## For later

The comparison found more that rappel could do. The maintainer left
these for later (2026-12-14):

- **A command palette:** a list of every action with its key, filtered
  by typing, grown from the tab list.
- **Control by agents:** an interface over D-Bus and the CLI, off by
  default, through which a coding agent opens a tab or a split that runs
  a command, sends text to a pane, reads its screen and waits for
  output. It goes against the non-goal of plugins and scripting (vision
  3), which would have to change first, and it needs a review of its
  security.
- **The scrollback restored after a restart**, kept in the encrypted
  history planned for the store of the tabs.
- **The band:** kept shown when it loses the focus, by a key at
  runtime, and resized by dragging its free edge.
- **Ligatures**, off by default: shaping runs of cells, where rappel
  shapes each cell alone (vision 10).
- Rectangular selection, patterns of the user's own for quick pick, a
  click that moves the cursor in the prompt (`cl=` of the proposal), and
  the fresh line of `A` and `L` ([sp-a]).

## Progress

| Step                                                       | State       |
| ---------------------------------------------------------- | ----------- |
| 1. vt: support the command marks of OSC 133                | done        |
| 2. pty: set TERM_PROGRAM to rappel                         | done        |
| 3. app: add scripts of shell integration for bash and zsh  | done        |
| 4. app: time the commands of each pane                     | in step 7   |
| 5. ui: mark the prompts of failed commands                 | done        |
| 6. app: add copy-last-output                               | done        |
| 7. app: notify when a long command ends                    | done        |
| 8. vt: find the texts that quick pick offers               | done        |
| 9. ui: draw the labels of quick pick                       | done        |
| 10. app: add quick pick                                    | done        |
| 11. app: open picked paths with an editor                  | later       |
| 12. vt: move a cursor of copy mode                         | done        |
| 13. ui: draw the cursor of copy mode                       | no change   |
| 14. app: add copy mode                                     | done        |
| 15. ui: order the tab list by urgency                      | done        |
| 16. app: show the tabs that need you first in the tab list | in step 15  |
| 17. app: add next-tab-that-needs-you                       | done        |
| 18. changelog: record each feature                         | done        |

[semantic-prompts]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md
[sp-a]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L46-L64
[sp-b]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L85-L87
[sp-c]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L93-L95
[sp-d]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L97-L116
[sp-cancel]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L265-L270
[sp-options]: https://gitlab.freedesktop.org/Per_Bothner/specifications/-/blob/6b555699e41ab47ce210610d1a17cfc1662ec8d7/proposals/semantic-prompts.md#L118-L128
[fish-4.0]: https://fishshell.com/blog/new-in-40/
[nushell-config]: https://www.nushell.sh/book/config_reference.html
[bash-ps0]: https://cgit.git.savannah.gnu.org/cgit/bash.git/tree/CHANGES?h=bash-5.3#n3256
[bash-prompt-command]: https://cgit.git.savannah.gnu.org/cgit/bash.git/tree/CHANGES?h=bash-5.3#n2047
[bash-status]: https://www.gnu.org/software/bash/manual/html_node/Exit-Status.html
[signal]: https://man7.org/linux/man-pages/man7/signal.7.html
[zsh-hooks]: https://zsh.sourceforge.io/Doc/Release/Functions.html#Hook-Functions
[libvte-common]: https://packages.ubuntu.com/resolute/amd64/libvte-2.91-common/filelist
[vte-gates]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.3/src/vte.sh.in#L16-L29
[vte-marks]: https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.3/src/vte.sh.in#L113-L167
[openuri]: https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.OpenURI.html
[rfc8089]: https://www.rfc-editor.org/rfc/rfc8089
[nano]: https://www.nano-editor.org/dist/latest/nano.html
[emacs]: https://www.gnu.org/software/emacs/manual/html_node/emacs/Action-Arguments.html
[vim]: https://vimhelp.org/starting.txt.html
[gnome-wm-keys]: https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.wm.keybindings.gschema.xml.in
[mutter-keys]: https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/data/org.gnome.mutter.gschema.xml.in
[mutter-wayland-keys]: https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/data/org.gnome.mutter.wayland.gschema.xml.in
[shell-keys]: https://gitlab.gnome.org/GNOME/gnome-shell/-/blob/51.0/data/org.gnome.shell.gschema.xml.in
[media-keys]: https://gitlab.gnome.org/GNOME/gnome-settings-daemon/-/blob/51.0/data/org.gnome.settings-daemon.plugins.media-keys.gschema.xml.in
[ibus-keys]: https://github.com/ibus/ibus/blob/1.5.34/data/dconf/org.freedesktop.ibus.gschema.xml
