# Drag and drop

Status: done.

## Why

Until now a drop on rappel did nothing, since rappel accepted no drag. The
user had to type the path of a file that a file
manager shows. Most terminals paste what is dropped on them, among them
[foot](https://codeberg.org/dnkl/foot/src/branch/master/CHANGELOG.md),
[Ghostty](https://github.com/ghostty-org/ghostty/blob/main/src/apprt/gtk/class/surface.zig),
[WezTerm](https://github.com/wezterm/wezterm/blob/main/docs/config/lua/config/quote_dropped_files.md)
and [Guake](https://github.com/Guake/guake/blob/master/guake/terminal.py).

## What

One pull request:

1. **harness: add a drag source to the reference client.** `reference::drag` runs the
   reference client with a source of a drag. Its color tells whether the
   drag started, was accepted or was cancelled.
2. **harness: show the windows of the test in the frames of KWin.** A
   client that runs in a thread of the test was missing there.
3. **app: support dropping files and text.**
   - `rappel-linux` accepts a drag over the band, or over the window of
     window mode, that offers `text/uri-list` or text, always as a copy
     ([wl_data_offer](https://wayland.app/protocols/wayland#wl_data_offer)).
     It reads the drop from its event loop, as a paste, and passes it on
     with its place as `Event::Drop`.
   - The binary pastes it into the pane under the pointer, and gives that
     pane the focus of the tab.
4. **changelog: record drag and drop.**

A second one, before the first release with it:

1. **app: quote dropped files alike for sh and Nushell.** The review of the
   release found that the name of a file could run a command in Nushell.

## Decisions

| Decision                                                    | Why                                                                                                                                                      |
| ----------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A drop is a paste                                           | It then gets the same bracketed paste and the same cleaning of control characters, and a program sees nothing new. rappel adds no Enter                  |
| URIs win over text                                          | A file manager offers both, and the text of a file may be its URI                                                                                        |
| A path is quoted for a shell, unless it needs no quotes     | A name may hold spaces, or characters that a shell expands or runs. A plain path stays easy to read, as in Guake                                         |
| A space follows each path                                   | Several files, or the next argument, can follow at once                                                                                                  |
| A name with a control character, or not in UTF-8, stays out | A paste turns some of these characters into spaces, so the path could name another file. In a program without bracketed paste a line break ends the line |
| One quoting that sh, bash, zsh, fish and Nushell read alike | rappel cannot tell which shell reads the text: it may be behind ssh or tmux, or wait for a command to end. Nushell runs what follows the `'\''` of sh    |
| A name of three dots or more is split between quotes        | Nushell reads `...` as two directories up, between quotes too, so a drop could name another file                                                         |
| A space before a `!` has quotes of its own                  | The prompt of Nushell puts an earlier command in place of `!!` or `!$` after a space, between quotes too, and could then run a part of the name          |
| A URI that is no file of this machine stays a URI, quoted   | A link or a file on a server has no path here, and its `&` and `?` mean something to a shell                                                             |
| Always a copy                                               | A move would let the source delete a file whose path was only typed                                                                                      |
| The pane under the pointer takes the drop and the focus     | It is where the user aims, as with a click, and what is typed next goes there. Outside every pane the focused one takes it                               |
| No setting                                                  | A drop does nothing until the user makes one                                                                                                             |

## Behaviour changes

- A drag over rappel shows that it can be dropped.
- A drop closes quick pick and copy mode, as a click does. While search is
  open it goes into the search field, without the space at its end. While a
  question, a menu, the tab list, a list of the system monitor or the
  rename of a tab is open, rappel ignores it.

## Limits

- The commands of Nushell itself, such as `ls` and `open`, do not find a file
  whose name holds a `'` or a `\` together with a `$`, a backtick or a `!`,
  a space before a `!`, or a directory named with three dots or more. They
  take the quotes for a part of the name, and run nothing.
- rappel starts no drag of its own, so selected text cannot be dragged out.
- Programs in the terminal do not learn of a drop. kitty has a protocol
  for that ([dnd-protocol](https://sw.kovidgoyal.net/kitty/dnd-protocol/)).
- With `hide-on-focus-loss #true` the band hides when the drag starts in
  another window, so nothing is left to drop on.
- The pane is the one under the place of the drop when its data arrives, so
  a tab switch in between moves the drop to the other tab, as with a paste.
- A drop does not give rappel the focus of the keyboard: that stays with
  the window that the drag started in until the user clicks.

## Checks

`crates/rappel/tests/drops.rs` drags files, text and an image onto a tab
with two panes, on GNOME Shell, KWin and labwc.

The quoting was checked by hand with about 1400 random names, made of quotes,
backslashes, commands, variables, wildcards and dots. sh, bash, zsh, fish and
the external commands of Nushell 0.111.0 got each name back as it was, and no
shell ran anything. The same holds at the prompts of bash, zsh, fish and
Nushell for names with a `!`, which stands for an earlier command there. `rm`
of Nushell removed the dropped file or none.
