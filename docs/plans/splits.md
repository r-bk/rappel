# M11 Splits: panes inside a tab

Status: in progress.

## Why

A tab of rappel holds one terminal. To watch two programs at once, such
as a build beside an editor, or Claude Code beside the shell that runs
what it wrote, a user has to switch between tabs. Most terminals that
rappel is compared with split a tab into panes: Guake, Ghostty, WezTerm,
kitty, Windows Terminal, Konsole, Tilix and Terminator. The vision kept
splits in Later (21). The band is wide and short, so two panes side by
side fit it well.

## Sources

- Guake's keys for splits: `split-tab-vertical`, `split-tab-horizontal`,
  `close-terminal` and `focus-terminal-*`
  ([org.guake.gschema.xml][guake-keys]).
- Ghostty's default keys: `new_split` on Ctrl+Shift+O and Ctrl+Shift+E,
  `goto_split` on Ctrl+Alt with the arrows ([Config.zig][ghostty-keys]).
- Windows Terminal's panes: Ctrl+Shift+W closes the focused pane, and the
  tab with its last pane; Alt with the arrows moves the focus
  ([panes.md][wt-panes]).
- Terminator's keys: Ctrl+Shift+O and Ctrl+Shift+E split, Ctrl+Shift+W
  closes the current terminal, Alt with the arrows moves the focus
  ([terminator.1][terminator-keys]).
- WezTerm's title of a tab: the title set for the tab, otherwise the
  title of its active pane ([format-tab-title.md][wezterm-title]).
- The keys that GNOME takes with the arrows: Super, Super+Shift,
  Ctrl+Alt and Ctrl+Shift+Alt, and Super+Alt with the left and right
  ones ([org.gnome.desktop.wm.keybindings][gnome-wm-keys],
  [org.gnome.mutter][mutter-keys]), and Super for the Tiling Assistant
  extension ([its schema][tiling-keys]).

## How a split tab behaves

- A tab holds one pane or more. A pane is a terminal with a shell of its
  own, as a tab is today.
- `split-right` and `split-down` cut the focused pane in two halves. The
  new pane starts in the directory of the focused one, as a new tab does,
  and takes the focus. A split that would leave a pane narrower than 10
  columns or lower than 3 rows does nothing.
- A line of the color of the tab bar's line separates two panes. Dragging
  it moves the split, down to the same 10 columns and 3 rows.
- A smaller band or window, a move to another monitor, or a restore into
  a smaller area keeps the share of each split, so a pane can get smaller
  than 10 columns by 3 rows there, as a lone terminal does in a small
  window. The smallest size of the window still counts one terminal.
- `focus-pane-left`, `-right`, `-up` and `-down` move the focus to the
  pane on that side, and a click on a pane focuses it.
- The focused pane takes the keys, the pastes, the text of the input
  method and the search, and is the one that the focus reports of mode
  1004 call focused. The other panes show the hollow cursor of a terminal
  in a window without the focus.
- The pointer acts on the pane under it: selection, the reports of mouse
  modes, links, the wheel. A selection stays in the pane where it began.
- A pane closes when its shell exits, or with `close-pane`. The pane next
  to it takes its room. Closing the last pane closes the tab, as the exit
  of a tab's shell does today. `close-tab` closes the tab with all its
  panes.
- The title of a tab is its name, otherwise the title of its focused
  pane, as in WezTerm.
- The mark of a tab gathers those of its panes: it calls for attention
  when any pane does, shows the agent when any pane runs Claude Code, and
  shows the status that most needs the user, in the order error,
  blocked, done, working. Its progress is that of the focused pane, or of
  the first pane that reports one.
- Closing a pane, a tab, or rappel asks first when a program runs in a
  pane that would close, and the question names each such pane.
  `rappel restart` run in a pane leaves out only that pane, where today
  it leaves out its whole tab.
- A notification of a pane carries the title of its tab. A click on it
  shows the tab and focuses the pane.
- A restored tab comes back with its splits, their sizes and its focused
  pane, and each pane with its directory, its Claude Code session and its
  program to resume.
- The shell of each pane runs in a systemd scope of its own, as that of a
  tab does today (vision 12).

## What

One pull request, with each step a commit of its own.

1. **docs: plan splits.** This file, with vision 21.
2. **render: draw several terminals in one frame.** The scene holds a
   list of terminals in place of one. Each has the area that clips it,
   its scroll by pixels, its rows, its images, its cursor and a key, so
   that the rows the renderer keeps from frame to frame stay with their
   terminal. `TerminalView` builds one terminal of the scene. The binary
   passes the one terminal of the shown tab, so nothing changes on the
   screen. `docs/rendering.md` follows.
3. **app: coding: extract the terminal of a tab into a pane.** `Pane`
   takes what belongs to one shell: its IO, view, snapshot, pid, title,
   directories, Claude Code session, resume records and marks. A tab
   keeps its id and its name, and holds one pane.
4. **app: stop laying out every row of a tab that shows again.** Until
   step 2 the rows of a tab that showed again met what the renderer kept
   of another tab under the same ids. They now stay under the key of
   their own terminal.
5. **app: split a tab into panes.** A tab holds a binary tree of splits,
   each with a direction and the share of its first side, and a focused
   pane. The bindings `split-right`, `split-down` and `close-pane`. The
   grid of each pane comes from its area. All the panes of the shown tab
   are visible and drawn, with the lines between them. A pane under
   synchronized output (mode 2026) holds back only its own rows. A pane
   whose background differs from the band's, such as one in reverse
   video, fills its own area. The title of a tab follows its focused
   pane. Until step 6 the pointer acts on the focused pane, and a press
   or a scroll outside it does nothing. Vision 1.1, 5.3, 5.5, 7 and 12,
   `docs/rendering.md`, `docs/keyboard.md` and the keys in the printed
   defaults follow.
6. **app: move the focus between panes.** The bindings
   `focus-pane-left`, `-right`, `-up` and `-down`, and a click on a pane.
   The pointer acts on the pane under it. Moving the focus closes the
   search, as switching tabs does.
7. **app: resize panes by dragging the line between them.**
8. **app: ask before closing panes that run a program.** For
   `close-pane`, `close-tab`, quitting and restarting, and a restart run
   in a pane leaves out only that pane.
9. **app: mark a tab by the marks of all its panes.** With the
   notifications of every pane, and a click on one that focuses its
   pane.
10. **store: keep the panes of each tab.** A new version of the store
    adds the focused pane to the tabs, a table of the splits and a table
    of the panes past the first. A tab with one pane is kept as it is
    today.
    The binary keeps writing the first pane of each tab only.
11. **app: restore the panes of a tab.** Each pane starts in its
    directory with the grid of its area, and resumes its program or its
    Claude Code session. A pane that cannot start leaves the splits, as
    a closed one does. Vision 5.3 and 16, the printed defaults and
    `docs/claude.md` follow.
12. **app: test grid changes against the grid of the shown band.** The
    tests that follow the grid of the shell took the first size that it
    recorded, which could still be the grid estimated at a hidden start.
13. **changelog: record splits.**

## Decisions and their reasons

| Decision                                                        | Reason                                                                                                                                                                                                                                                                          |
| --------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| One pull request, with each step a commit of its own            | The maintainer chose it                                                                                                                                                                                                                                                         |
| A binary tree of splits                                         | Each split has two sides, so closing a pane gives its room to its neighbor and every layout of Guake, Ghostty, Windows Terminal and Terminator can be built                                                                                                                     |
| The title of a tab is its name, otherwise its focused pane's    | WezTerm's rule ([format-tab-title.md][wezterm-title]). A renamed tab keeps its name whatever pane has the focus                                                                                                                                                                 |
| `split-right` on Ctrl+Shift+E, `split-down` on Ctrl+Shift+D     | Ctrl+Shift+O, Ghostty's key to split right, opens rappel's tab list, so the pair cannot be Ghostty's, whose Ctrl+Shift+E splits down. D stands for down, and E, free above it, takes right. Ctrl+Shift with a letter is what rappel's other bindings use                        |
| `close-pane` on Ctrl+Shift+X, `close-tab` stays on Ctrl+Shift+W | Windows Terminal and Terminator close the pane with Ctrl+Shift+W, but keeping it on the tab changes no key that users already have. Every action has a default key, as the printed defaults say                                                                                 |
| `focus-pane-*` on Ctrl+Super with the arrows                    | GNOME takes Ctrl+Alt with the arrows, which Ghostty uses, and Super, Super+Shift and Ctrl+Shift+Alt with them. Alt with the arrows, which Windows Terminal and Terminator use, reaches the programs in the terminal today. rappel takes Ctrl+Shift with them for the scrollback |
| A press that focuses a pane reaches its program too             | WezTerm's default ([swallow_mouse_click_on_pane_focus.md][wezterm-click]), so that one press both focuses a pane and starts a selection or reaches its program                                                                                                                  |
| The grip of a line reaches 3 px on each side of it              | A line of 1 px is hard to catch, and 3 px take less than half a column of the pane beside it                                                                                                                                                                                    |
| No resizing with keys, no zoom of a pane, no dimming            | Dragging covers resizing, and the hollow cursor shows the focus. They stay in Later                                                                                                                                                                                             |
| The smallest pane is 10 columns by 3 rows                       | A prompt and two lines of output fit, so a split never leaves a pane too small to use                                                                                                                                                                                           |
| A key for each terminal in the scene                            | The renderer keeps the rows it placed and copies only damaged ones. Rows of two panes share ids, since every primary grid counts its rows from 0                                                                                                                                |
| A tab with one pane keeps the rows of the store it has today    | An older store needs no rewrite, and a tab without splits costs nothing more                                                                                                                                                                                                    |
| Each split a row of a table of its own                          | The maintainer chose it over a text in the row of the tab. SQLite checks the direction, the share and the sides of each split, and keeps the share as an 8-byte float that reads back as it was written ([datatypes][sqlite-types])                                             |

## Hidden behaviour changes

- After step 4 a tab that shows again lays out only the rows that
  changed while it was hidden.
- Steps 5 and 6 add keys: Ctrl+Shift+E, Ctrl+Shift+D, Ctrl+Shift+X and
  Ctrl+Super with the arrows no longer reach the programs in the
  terminal, unless they are unbound.
- After step 8 `rappel restart` run in a pane asks about the other panes
  of its tab.
- After step 9 a notification of a restored tab no longer replaces the
  one that the tab posted before the restart, since its id holds the pid
  of the shell of its pane.
- After step 10 an older rappel leaves the store alone, as it does with
  every newer version of the store, and starts without restoring tabs.
- After step 11 a drag of the line between panes hands the store thread
  a session at each move, and the thread writes only the last one it
  holds.

## Limits

- A pane cannot move to another tab, or become a tab, and panes cannot
  swap places.
- The screen reader support of M10 (`docs/plans/accessibility.md`) plans
  one terminal for each tab. Whichever of the two lands second covers
  the panes.

## To verify by hand

- Split right and down, nest the splits, and close panes in any order:
  the room goes to the neighbor, and the last pane closes the tab.
- Drag a line between panes, and resize the band and the window: each
  pane reflows to its own size.
- Run `vim` and `htop` side by side, click in each and scroll in each.
- A kitty image in a pane stays inside it.
- Quit with a program running in a pane of a hidden tab: the question
  names it.
- Restart rappel: the splits, their sizes and the focused pane come
  back.

## Progress

- [x] Plan
- [x] Several terminals in one frame
- [x] Panes
- [x] A shown tab laid out as it is
- [x] Splits
- [x] Focus
- [x] Resizing
- [x] Asking before closing
- [x] Marks and notifications
- [x] Kept in the store
- [x] Restored
- [ ] Changelog
- [ ] Checked by hand

[guake-keys]: https://github.com/Guake/guake/blob/0911ddfe25a0c4019d2516b90982854d192e91cd/guake/data/org.guake.gschema.xml#L616-L669
[ghostty-keys]: https://github.com/ghostty-org/ghostty/blob/2f1c682bc2443198540ddf5eca5e863b65489fb5/src/config/Config.zig#L6961-L7004
[wt-panes]: https://github.com/MicrosoftDocs/terminal/blob/886e4d1083adcf5d0ea6bd80a33d499a87b01da0/TerminalDocs/panes.md
[terminator-keys]: https://github.com/gnome-terminator/terminator/blob/9f2d0b6ccc2c0f9be10ba18f85df90acb413fc39/doc/terminator.1#L194-L252
[wezterm-click]: https://github.com/wezterm/wezterm/blob/ad44b159c21e321b9a5854ee680fb6a9415f3b9b/docs/config/lua/config/swallow_mouse_click_on_pane_focus.md
[wezterm-title]: https://github.com/wezterm/wezterm/blob/ad44b159c21e321b9a5854ee680fb6a9415f3b9b/docs/config/lua/window-events/format-tab-title.md
[sqlite-types]: https://www.sqlite.org/datatype3.html
[gnome-wm-keys]: https://gitlab.gnome.org/GNOME/gsettings-desktop-schemas/-/blob/51.0/schemas/org.gnome.desktop.wm.keybindings.gschema.xml.in#L54-L272
[mutter-keys]: https://gitlab.gnome.org/GNOME/mutter/-/blob/51.2/data/org.gnome.mutter.gschema.xml.in#L139-L147
[tiling-keys]: https://github.com/Leleat/Tiling-Assistant/blob/62b43228a8780bd435ec7a94892434e4950dcd41/tiling-assistant%40leleat-on-github/schemas/org.gnome.shell.extensions.tiling-assistant.gschema.xml#L78-L115
