# Themes of the user's own and more built-in ones

Status: steps 1 and 2 done.

## Why

Until now rappel shipped 19 themes and took no other, not even one with a
single color changed, where
[Ghostty](https://ghostty.org/docs/features/theme),
[kitty](https://sw.kovidgoyal.net/kitty/conf/) and
[iTerm2](https://iterm2.com/documentation-preferences-profiles-colors.html)
all do. The maintainer asked for themes with a custom name in `config.kdl`
that `theme` can then pick, for a command that prints a theme by its name in
the same KDL, and for more built-in ones where the license allows it.

## What

### 1. Themes of the user's own

```kdl
appearance {
    themes {
        theme "ocean" {
            background "#0d1926"
            foreground "#b4e1fd"
            black "#1b2b3a"
            red "#ff5c72"
            // ... to bright-white
        }
        theme "my-nord" {
            based-on "nord"
            bright-black "#7b88a1"
        }
    }
    theme light="solarized-light" dark="my-nord"
}
```

- `themes` holds one `theme` node for each theme, and the name of the theme
  is its value. The maintainer chose this over a node named after the theme,
  as Zellij has it ([themes](https://zellij.dev/documentation/themes)):
  - The name of a node stays one that rappel knows, as in
    `bind "Ctrl+Shift+T"`, so that rappel can report a misplaced setting.
  - The name looks the same where it is given and where `theme` picks it.
  - niri names its outputs in the same way
    ([outputs](https://github.com/YaLTeR/niri/blob/main/docs/wiki/Configuration:-Outputs.md)).
- A name takes ASCII letters, digits, `-` and `_`, as the maintainer asked
  for an alphabet. So rappel can print a name as it is, with no line break
  or escape sequence in it, and a shell needs no quotes for it.
- The group `themes` is needed, since `theme "nord"` in `appearance` itself
  picks a theme.
- `theme` takes the names of `themes` beside the built-in ones, in each of
  its forms: one for both styles, or `light=` and `dark=`.
- A theme named as a built-in one takes its place, also where it is the
  default, such as `gnome-dark` without a `theme` setting. So the output of
  the command below works as it is, and a built-in theme that a later
  release adds never takes the name of a theme that the user already has.
- The colors are `background`, `foreground`, `black`, `red`, `green`,
  `yellow`, `blue`, `magenta`, `cyan`, `white` and the same eight with
  `bright-` before them. Each takes `"#rrggbb"`, in either case.
- `based-on` names a built-in theme, which gives the colors that the theme
  leaves out, also in a theme of the same name. Without it they come from
  `gnome-dark` or `gnome-light`, whichever suits the background, or the
  foreground when the theme gives no background. So a theme is never half
  made, and one color is enough to change one.
- A theme counts as dark when its foreground is lighter than its
  background. That picks the colors of the tab bar around it and the answer
  to mode 2031, as `scheme` does for a built-in theme.
- The cursor and the selection keep the accent color, as with the built-in
  themes (`docs/plans/palettes.md`, decisions).
- A save of the file applies at once, also when only a color of the theme in
  use changed.

What is wrong is reported at its place, as for every setting:

| In the file                                | rappel                                           |
| ------------------------------------------ | ------------------------------------------------ |
| a value that is no `"#rrggbb"`             | reports it, and takes the color from the base    |
| a color name that rappel lacks             | reports it as a name that is not a setting       |
| `based-on` with no built-in theme          | reports it, and takes the GNOME base             |
| two themes of one name                     | reports the earlier one, and keeps the later one |
| a theme without a name                     | reports it, and leaves it out                    |
| a theme with another character in its name | reports it, and leaves it out                    |
| `theme` with a name that is in neither set | reports it, and keeps the default                |

### 2. Commands that print a theme and list the names

`rappel config theme <name>` prints one theme with all of its 18 colors, as
the group `themes` of `config.kdl` takes it:

```console
$ rappel config theme nord
theme "nord" {
    background "#2e3440"
    foreground "#d8dee9"
    black "#3b4252"
    ...
    bright-white "#eceff4"
}
```

- It prints the theme alone, without `appearance` and `themes` around it, as
  the maintainer chose. To start from a theme and edit it, the user puts the
  text into `themes`, under its own name or another.
- It finds a name as `theme` does: the themes of `config.kdl` first, then the
  built-in ones. A theme of the user's own comes with the colors of its
  `based-on` filled in, so that it can be given to others.
- An unknown name fails, and the error names the command that lists them.
- It fails when `config.kdl` cannot be read or does not parse, because the
  file may hold a theme of that name.
- It takes part in no session and logs nothing, as `config defaults`.

`rappel config themes` lists the names, one on a line, so that the output
goes into `grep` or a loop as it is:

- The themes of `config.kdl` stand among the built-in ones in the order of
  their names, since `theme` takes both. A theme with the name of a built-in
  one comes once.
- It fails on the same files as `rappel config theme`, because the list would
  lack the themes of the file.

### 3. More built-in themes

The values come from the projects themselves, at a pinned commit, under a
license that permits copying. `THIRD_PARTY_NOTICES.md` names each one.

| Group                                                 | Themes                                                                                                                                                                                                                                                                                             |
| ----------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Families we have, 5                                   | `catppuccin-frappe`, `catppuccin-macchiato`, `tokyo-night-storm`, `tokyo-night-moon`, `github-dark-dimmed`                                                                                                                                                                                         |
| New families, 19                                      | `rose-pine`, `rose-pine-moon`, `rose-pine-dawn`, `kanagawa-wave`, `kanagawa-dragon`, `kanagawa-lotus`, `everforest-dark`, `everforest-light`, `night-owl`, `light-owl`, `nightfox`, `carbonfox`, `dayfox`, `flexoki-dark`, `flexoki-light`, `iceberg-dark`, `iceberg-light`, `palenight`, `snazzy` |
| Smaller following, or a gray that is hard to read, 11 | `selenized-dark`, `selenized-black`, `selenized-light`, `selenized-white`, `solarized-osaka`, `cobalt2`, `cyberdream`, `moonfly`, `nightfly`, `melange-dark`, `melange-light`                                                                                                                      |

The maintainer chose all three groups from a preview: 35 themes, 54 with the
19 of before.

Left out:

| Theme                                                                 | Why                                                                                 |
| --------------------------------------------------------------------- | ----------------------------------------------------------------------------------- |
| Monokai                                                               | Its [license](https://monokai.pro/license) forbids redistribution                   |
| [Modus](https://github.com/protesilaos/modus-themes)                  | GPL-3.0                                                                             |
| [Material for Neovim](https://github.com/marko-cerovac/material.nvim) | GPL-2.0                                                                             |
| [Bluloco](https://github.com/uloco/bluloco.nvim)                      | LGPL-3.0                                                                            |
| [Zenburn](https://github.com/jnurmine/Zenburn)                        | GPL, as its README says                                                             |
| Breeze and the schemes of Konsole                                     | No permissive license found, and the code of Konsole is off limits                  |
| [Ayu](https://github.com/ayu-theme/ayu-colors)                        | MIT, but its bright black is `#0a0000`, which cannot be read on its dark background |
| [Oxocarbon](https://github.com/nyoom-engineering/oxocarbon.nvim)      | MIT, but its color 1, red, is the blue `#33b1ff`, so errors show in blue            |
| [SynthWave '84](https://github.com/robb0wen/synthwave-vscode)         | MIT, but it gives no black and no white                                             |

A user can still write any of them into `themes`.

## Steps

Three draft pull requests, each stacked on the one before.

1. Themes of the user's own.
   - `rappel-config`: `Group::named_groups` gives the groups of one kind
     with the names that the user gives them, so that a theme takes
     properties and child nodes as other groups do.
   - `rappel-ui`: a `Theme` built from any `Palette`, which holds the 18
     colors, with the scheme worked out from the two main ones.
   - `rappel`: `Themes::read` reads `themes` before `theme`.
   - The printed defaults, vision 14.1 and 15, and the changelog.
2. `rappel config theme` and `rappel config themes`, which the printed
   defaults and the warnings then name, with the changelog.
3. The 35 built-in themes: `themes.rs` of `rappel-ui`, the names in
   `settings.rs`, `THIRD_PARTY_NOTICES.md`, vision 14.1 and the changelog.

Tests: each row of the table of wrong values, a theme with one color over
each kind of base, dark and light worked out, a color changed on save, a
theme that takes the name of a built-in one, every built-in theme printed
and read back to the same colors, and the test that every built-in name has
a palette of its own.

## Hidden behaviour changes

- Until now an unknown name in `theme` was reported with all the names that
  rappel has. With 54 that is a wall of text, so the message now says that
  `theme` takes a built-in theme, which `rappel config themes` lists, or one
  of the group `themes`.
- Until now the comment of `theme` in `rappel config defaults` named every
  built-in theme. With 54 that takes 16 lines, so it now names
  `rappel config themes`.
- An older rappel reports `themes` as a name that is not a setting, and takes
  its default theme where `theme` names one of them.

## Not in this plan

- `cursor` and `selection` colors in a theme.
- Colors 16 to 255, which stay those of xterm.
- Reading the theme files of Ghostty, iTerm2 or Gogh.
- A minimum contrast.
- `based-on` with a theme of the user's own.
