# A terminfo entry of rappel's own

Status: done. `docs/plans/terminfo-command.md` moved the entry into rappel.

## Why

rappel sets `TERM=xterm-256color`, which does not declare what rappel
supports beyond xterm, such as true color, styled and colored underlines
and synchronized output, and declares features that rappel lacks, such as
changes of the palette and left and right margins. Programs that read only
terminfo cannot tell. The maintainer asked for an entry of rappel's own,
installed where every user of the system finds it.

## What

1. `crates/rappel/data/xterm-rappel.terminfo`, built on `xterm-256color`,
   with a test that compiles it with `tic` and reads it with `tput`.
2. `rappel-pty` gives new shells `TERM=xterm-rappel` where the entry is
   installed for every user, and `xterm-256color` otherwise.
3. A `term` setting in `config.kdl`: `"auto"`, the default, for that
   choice, or the name of an entry.

`sudo tic -x -o /etc/terminfo crates/rappel/data/xterm-rappel.terminfo`
installs the entry (vision 11).

## Decisions and their reasons

| Decision                                                                                                                | Reason                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| ----------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Name it `xterm-rappel`                                                                                                  | Chosen by the maintainer. Debian's default `~/.bashrc` sets the window title, which names rappel's tabs, only for a TERM that starts with `xterm` ([skel.bashrc](https://salsa.debian.org/debian/bash/-/blob/db283bfd177f12da96dcb251e74d8d9a059336da/debian/skel.bashrc#L67-70)), and Emacs loads its xterm support for such a name ([Terminal-Specific](https://www.gnu.org/software/emacs/manual/html_node/elisp/Terminal_002dSpecific.html)) |
| Build on `xterm-256color` with `use=`                                                                                   | The `xterm-256color` of ncurses 6.6 already declares the clipboard, the cursor shapes, bracketed paste, focus events and SGR mouse, so the entry holds only what differs                                                                                                                                                                                                                                                                         |
| Add `Tc`, `Smulx`, `Setulc`, `Smol` and `Sync`                                                                          | The names that tmux reads ([tmux.1](https://github.com/tmux/tmux/blob/c9f5d7a202012065e59004beca8e2390f76fd6c1/tmux.1#L9130), TERMINFO EXTENSIONS); neovim needs `Smulx` and `Tc` alone ([tui.c](https://github.com/neovim/neovim/blob/e11dbdab243be2c958a9e9341b8c657332c29d0b/src/nvim/tui/tui.c#L2580-L2589), [terminfo.c](https://github.com/neovim/neovim/blob/e11dbdab243be2c958a9e9341b8c657332c29d0b/src/nvim/tui/terminfo.c#L147-L150)) |
| `Tc` rather than `RGB`                                                                                                  | `RGB` makes `setaf` and `setab` take direct colors ([user_caps(5)](https://invisible-island.net/ncurses/man/user_caps.5.html)), which a 256-color entry does not                                                                                                                                                                                                                                                                                 |
| F3 with modifiers as `CSI 13 ; m ~`                                                                                     | The form that rappel sends (`docs/sequences.md`, Keys), where xterm's `CSI 1 ; m R` reads as a cursor position report                                                                                                                                                                                                                                                                                                                            |
| Cancel the colors and the cursor color, left and right margins, the printer, memory lock, meta mode and xterm's version | rappel handles none of them                                                                                                                                                                                                                                                                                                                                                                                                                      |
| Install in `/etc/terminfo`                                                                                              | ncurses on Debian, Ubuntu and Fedora looks there first, and their packages install no entry there (vision 11)                                                                                                                                                                                                                                                                                                                                    |
| `xterm-rappel` only where the entry is in `/etc/terminfo`, `/lib/terminfo` or `/usr/share/terminfo`                     | A TERM that the system cannot look up breaks every program that reads terminfo, and root and other users do not read the user's `~/.terminfo`                                                                                                                                                                                                                                                                                                    |
| A `term` setting                                                                                                        | Chosen by the maintainer, as kitty ([term](https://sw.kovidgoyal.net/kitty/conf/#opt-kitty.term)), Ghostty ([term](https://ghostty.org/docs/config/reference#term)), foot ([foot.ini(5)](https://codeberg.org/dnkl/foot/src/branch/master/doc/foot.ini.5.scd)) and WezTerm ([term](https://wezterm.org/config/lua/config/term.html)) offer one, and Alacritty its `[env]` table ([config](https://alacritty.org/config-alacritty.html))          |
| No `cargo xtask` command to install it                                                                                  | `/etc/terminfo` needs root                                                                                                                                                                                                                                                                                                                                                                                                                       |

## Hidden behaviour changes

- From step 2, once the entry is installed, a host reached with ssh that
  lacks it cannot look up the TERM that ssh passes on. Vision 11 gives the
  ways around it.
- From step 2, once the entry is installed, Debian's default `~/.bashrc`
  no longer colors the prompt, which it does only for `xterm-color` and
  `*-256color`.
- From step 3, `rappel config defaults` prints `term "auto"`.

## Progress

- Steps 1 to 3: merged (#248).
