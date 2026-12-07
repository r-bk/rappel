# rappel terminfo, XTGETTCAP and XTVERSION

Status: done.

## Why

Programs can ask a terminal what it is (XTVERSION) and what it supports
(XTGETTCAP). rappel answers neither, because no plan scoped them
(`docs/plans/terminal.md`, step 5). foot and Ghostty answer both.

The maintainer asked that rappel print its whole terminfo entry itself,
with `rappel terminfo`, and install it, with `rappel terminfo install`, in
place of `crates/rappel/data/xterm-rappel.terminfo`, so that installing the
entry needs no clone of rappel. One table then gives both the entry and
the XTGETTCAP replies, which cannot drift apart.

## What

1. **`rappel-vt`: the whole entry as a table.** `terminfo.rs` holds the
   names and every capability, 279 of them: 11 flags, 5 numbers and 263
   strings, 28 with parameters. It started as the entry of 0.3.1 merged
   with the `xterm-256color` of ncurses snapshot 20260608, without what
   that entry cancelled, and with `kbs` set to `^?`.
2. **`rappel terminfo`** prints the entry, and the data file goes.
   `rappel terminfo | ssh host -- tic -x -` copies it to another host.
3. **`rappel terminfo install [<dir>]`** pipes the entry to
   `tic -x -o <dir> -`, in `/etc/terminfo` unless a directory is given,
   through `sudo` when the user cannot write there.
4. **`rappel-vt`: XTGETTCAP**, `DCS + q Pt ST`, answered from the table:
   `DCS 1 + r name=value ST` for a string or a number, `DCS 1 + r name ST`
   for a flag, `DCS 0 + r name ST` for an unknown name, names and values
   in hex. `TN` and `name` answer `xterm-rappel`, and `Co` answers 256.
   A string with parameters or a delay goes out in source form. A query
   keeps up to 4 KiB, and a longer one, or one that `CAN` or `SUB`
   cancels, gets no answer.
5. **`rappel-vt`: XTVERSION**, `CSI > q` and `CSI > 0 q`, answered with
   `DCS > | rappel X.Y.Z ST`. The entry gets `XR`, the query, and an `xr`
   that matches the answer.
6. **The entry: the title line, `Rmol`, `RV` and `rv`.** rappel handles
   OSC 2, SGR 55 and DA2, and the entries of Ghostty and WezTerm declare
   all three.

Steps 1 to 3 are one pull request, steps 4 and 5 the next. Step 6 goes
with the pull request of iTerm2's inline images, as the maintainer
asked.

## Decisions and their reasons

| Decision                                                        | Reason                                                                                                                                                                                                                                                                                                                                                                                  |
| --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Keep the entry as a table in `rappel-vt`                        | XTGETTCAP is answered there, from the same table. Ghostty keeps its entry as a table in code and builds its terminfo source and its XTGETTCAP replies from it ([Source.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminfo/Source.zig#L75-L120))                                                                                                                       |
| Keep the values in terminfo source notation                     | `rappel terminfo` prints them as they are, and only XTGETTCAP decodes them                                                                                                                                                                                                                                                                                                              |
| Take `xterm-256color` from ncurses snapshot 20260608            | The version of the maintainer's tic. Against it, the old entry and the table differ only in `kbs`, which Debian and Ubuntu build as the table has it ([debian/rules](https://salsa.debian.org/debian/ncurses/-/blob/759ec4a183d0c560c638816787fc048a8f4b92f9/debian/rules#L149))                                                                                                        |
| Change no capability in the move but `kbs`                      | `kbs` is `^?`, the DEL that rappel sends for Backspace (`crates/rappel-vt/tests/keys.rs`), where upstream has `^H`. A check of each capability against what rappel handles, such as `flash` and the title stack in `smcup`, is a step of its own, as the maintainer chose                                                                                                               |
| Record ncurses in `THIRD_PARTY_NOTICES.md`                      | The header of `terminfo.src` puts its changes since 1996 under the ncurses license, and parts of its data derive from xterm ([terminfo.src](https://github.com/ThomasDickey/ncurses-snapshots/blob/v6_6_20260608/misc/terminfo.src))                                                                                                                                                    |
| Install with tic rather than write the compiled format          | tic writes what the system's ncurses reads, and it comes with ncurses-bin, which Debian marks essential ([debian/control](https://salsa.debian.org/debian/ncurses/-/blob/759ec4a183d0c560c638816787fc048a8f4b92f9/debian/control#L273-276))                                                                                                                                             |
| Install in `/etc/terminfo` unless told otherwise                | ncurses looks there first and packages install nothing there (`docs/plans/terminfo.md`). Debian's ncurses-base creates the directory ([ncurses-base.install](https://salsa.debian.org/debian/ncurses/-/blob/759ec4a183d0c560c638816787fc048a8f4b92f9/debian/ncurses-base.install))                                                                                                      |
| Run tic through `sudo` when the user cannot write the directory | Chosen by the maintainer. Only tic runs as root, and `sudo rappel` would not find rappel in `~/.local/bin` ([sudoers](https://salsa.debian.org/sudo-team/sudo/-/blob/5d5c5fcc76e9901815bc7e0400fabb862cad3a1c/debian/etc/sudoers#L58))                                                                                                                                                  |
| Judge a directory that does not exist yet by its parent         | tic makes the directory but not its parent, and a missing `~/.terminfo` judged by itself would go through `sudo` and belong to root                                                                                                                                                                                                                                                     |
| Answer every capability of the table to XTGETTCAP               | As foot and Ghostty do. xterm answers key names and `Co`, `TN` and `RGB` alone ([ctlseqs](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)), so this goes to the conflicts of `docs/sequences.md`                                                                                                                                                                               |
| Answer `TN` and `name` with `xterm-rappel` whatever TERM is     | `rappel-vt` does not know the TERM that the `term` setting gives the shell. Ghostty answers its own name too ([Source.zig](https://github.com/ghostty-org/ghostty/blob/v1.4.0/src/terminfo/Source.zig#L84))                                                                                                                                                                             |
| Answer a string with parameters or a delay in source form       | As Ghostty does with parameters, for programs written against kitty (Source.zig, lines 95-102). A delay needs tputs as parameters need tparm, so neither string decoded is what a program would send                                                                                                                                                                                    |
| Answer an unknown name with `DCS 0 + r name ST`                 | As foot does ([dcs.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/dcs.c#L112-L176))                                                                                                                                                                                                                                                                                                   |
| Reply to each name of a query on its own                        | As foot does ([dcs.c](https://codeberg.org/dnkl/foot/src/tag/1.28.0/dcs.c#L196-L227)). xterm puts all names in one reply and stops at the first unknown one ([ctlseqs](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)). Neovim reads both forms ([tty.lua](https://github.com/neovim/neovim/blob/ca379703e51ce2f4386c142bdded84657bc45ee8/runtime/lua/vim/tty.lua#L130-L161)) |
| Give no reply to a name that is not hex                         | As foot does (dcs.c, lines 114-118): a reply could not repeat a name that cannot be read                                                                                                                                                                                                                                                                                                |
| Keep up to 4 KiB of a query                                     | A query of every name of the entry takes about 2.4 KiB, and `crates/rappel-vt/tests/replies.rs` asks it                                                                                                                                                                                                                                                                                 |
| Answer no more names while 32 KiB of replies wait               | A name of a few bytes can answer two hundred, such as `sgr`, so a flood of queries would build megabytes under the lock of the terminal. A query of every name answers about 8.5 KB                                                                                                                                                                                                     |
| Give no answer to a query that `CAN` or `SUB` cancels           | They cancel the sequence being parsed, and rappel already drops an OSC string that they end (`docs/sequences.md`, conflicts)                                                                                                                                                                                                                                                            |
| Answer XTVERSION with `rappel X.Y.Z`                            | Chosen by the maintainer: the first line of `rappel version`, as Ghostty answers `ghostty X.Y.Z`. `rappel-vt` takes its version from the workspace, as every crate does                                                                                                                                                                                                                 |
| Add `XR` and an `xr` for rappel to the entry                    | Asked by the maintainer once rappel answers XTVERSION: 0.3.1 cancelled both, since it did not. ncurses gives `XR` as the query of the version and `xr` as a regular expression for the answer ([terminfo.src](https://github.com/ThomasDickey/ncurses-snapshots/blob/v6_6_20260608/misc/terminfo.src#L25915-L25916))                                                                    |
| Take the title line from `xterm+sl-twm` of ncurses              | As kitty and Ghostty do: OSC 2 ended by BEL, with `TS` for programs that pass no column ([terminfo.src](https://github.com/ThomasDickey/ncurses-snapshots/blob/v6_6_20261205/misc/terminfo.src#L6004-L6005), lines 8228, 8933 and 26133)                                                                                                                                                |
| Add back `RV`, with an `rv` that matches rappel's answer        | 0.3.1 cancelled both, though rappel answered DA2: the `rv` of `xterm-256color` matches only xterm's `CSI > 41 ; ...` (terminfo.src, line 5273). ncurses gives `RV` as the request of DA2 and `rv` as a regular expression for the answer ([terminfo.src](https://github.com/ThomasDickey/ncurses-snapshots/blob/v6_6_20261205/misc/terminfo.src#L26127-L26128))                         |

## Hidden behaviour changes

- Step 1: on a system whose ncurses keeps upstream's `kbs`, `^H`, the
  entry gives `^?`, which is what rappel sends.
- Step 2: on a system whose ncurses has another `xterm-256color`, the
  entry keeps the values of snapshot 20260608 rather than taking the
  system's. The install command of the 0.3.0 changelog names the data
  file, so it fails on a newer clone.
- Step 3: `rappel terminfo install` asks for a password through `sudo` for
  `/etc/terminfo`.
- Step 5: the entry gets back `XR`, which 0.3.1 cancelled, and an `xr`
  that names rappel where the one of `xterm-256color` names XTerm.
- Steps 4 and 5: a program that asks gets an answer where it waited
  before. Neovim asks XTGETTCAP only when `COLORTERM` is empty
  ([defaults.lua](https://github.com/neovim/neovim/blob/ca379703e51ce2f4386c142bdded84657bc45ee8/runtime/lua/vim/_core/defaults.lua#L1007-L1036)).
  In the shells that rappel starts, which get `COLORTERM=truecolor`, it
  does not change. Where the variable does not reach it, such as on
  another host over ssh, it now finds `Tc` and turns on `termguicolors`.
  It enables OSC 52 from the 52 in DA1 before it tries XTGETTCAP
  ([osc52.lua](https://github.com/neovim/neovim/blob/ca379703e51ce2f4386c142bdded84657bc45ee8/runtime/plugin/osc52.lua#L35-L60)),
  so that does not change.
- Step 6: a program that finds the title line in the entry can now set
  the title through it, and `dsl` empties the title, which a tab without
  a name of its own shows as `Terminal`. vim 9.2 asks for DA2 and sets
  the title with or without them (`vim --clean`), so it does not change.
  An installed entry changes only when `rappel terminfo install` runs
  again.

## Progress

- Steps 1 to 3: #255.
- Steps 4 and 5: #256, stacked on #255.
- Step 6: #328.
