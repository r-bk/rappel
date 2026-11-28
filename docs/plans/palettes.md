# Built-in palettes

Status: step 2 in progress.

## Why

The maintainer moves from Guake to rappel for daily use. Before that they
want a choice of well-known palettes beside `gnome-light` and
`gnome-dark` (vision 14.1), and a setting that pins the light or the dark
theme, so that only `system` follows the desktop's style.

## What

1. Built-in palettes.
   - `rappel-ui` builds the colors of Adwaita around any palette, for that
     palette's own dark or light scheme, in `Theme::named`.
   - `rappel-ui` holds the 17 palettes as data in `themes.rs`, each with
     its scheme, and `THIRD_PARTY_NOTICES.md` names their sources.
   - The About window takes Adwaita's view colors of its own, so that a
     palette colors the terminal only.
   - `theme` in `config.kdl` accepts the new names.
2. A `color-scheme` setting in `appearance`, `system` by default, or
   `light` or `dark`, which take that slot of `theme light=... dark=...`
   and ignore the desktop's style. The accent and high contrast keep
   following the desktop. A change of the setting in `config.kdl` applies
   at once, as a change of `theme` does.

## The palettes

| Name                   | Scheme | Source                                                                                                                                                                                                                                                            | License            |
| ---------------------- | ------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------ |
| `solarized-dark`       | dark   | [altercation/solarized](https://github.com/altercation/solarized/blob/62f656a02f93c5190a8753159e34b385588d5ff3/README.md) README table                                                                                                                            | MIT                |
| `solarized-light`      | light  | same table, base3 and base00 for the light mode                                                                                                                                                                                                                   | MIT                |
| `tango-dark`           | dark   | Windows Terminal [defaults.json](https://github.com/microsoft/terminal/blob/f88b209f1e57e1d8ca35977260c3cddacccaeb31/src/cascadia/TerminalSettingsModel/defaults.json#L286-L330)                                                                                  | MIT                |
| `tango-light`          | light  | same file                                                                                                                                                                                                                                                         | MIT                |
| `ubuntu`               | dark   | Tango with Windows Terminal's cyans, Ubuntu's Dark aubergine                                                                                                                                                                                                      | public domain, MIT |
| `dracula`              | dark   | [dracula/ghostty](https://github.com/dracula/ghostty/blob/b0e64590232331d9837c82cc1c5138e11ea39f76/dracula)                                                                                                                                                       | MIT                |
| `nord`                 | dark   | [nordtheme/alacritty](https://github.com/nordtheme/alacritty/blob/9949642f3903e8fcb62bfc03f09410e3d78440c2/src/nord.yaml)                                                                                                                                         | MIT                |
| `gruvbox-dark`         | dark   | [gruvbox-community/gruvbox](https://github.com/gruvbox-community/gruvbox/blob/180ad85971343df68be3422a5630fa84e45a9ab2/colors/gruvbox.vim)                                                                                                                        | MIT                |
| `gruvbox-light`        | light  | same file                                                                                                                                                                                                                                                         | MIT                |
| `catppuccin-mocha`     | dark   | [catppuccin/palette](https://github.com/catppuccin/palette/blob/07d02aa110ef9eb7e7427afca5c73ba9cf7f8ebd/palette.json) v1.8.0                                                                                                                                     | MIT                |
| `catppuccin-latte`     | light  | same file                                                                                                                                                                                                                                                         | MIT                |
| `tokyo-night`          | dark   | [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim/tree/cdc07ac78467a233fd62c493de29a17e0cf2b2b6/extras/iterm) iTerm2 files                                                                                                                         | Apache-2.0         |
| `tokyo-night-day`      | light  | same directory                                                                                                                                                                                                                                                    | Apache-2.0         |
| `one-dark`             | dark   | [nathanbuchar/atom-one-dark-terminal](https://github.com/nathanbuchar/atom-one-dark-terminal/blob/5e83e6ea0643ea57b44fedad76fd63bcf00d4aaf/COLORS)                                                                                                                | ISC                |
| `one-light`            | light  | same file                                                                                                                                                                                                                                                         | ISC                |
| `github-dark-default`  | dark   | [primer/github-vscode-theme](https://github.com/primer/github-vscode-theme/blob/cd78e5e4e7bcf132a6f428ae0f32264bb1b729cf/src/theme.js#L283-L299), [primer/primitives](https://github.com/primer/primitives/tree/f82864eb33c37f8624704bd996bc21b97d3c311b) v7.10.0 | MIT                |
| `github-light-default` | light  | same files                                                                                                                                                                                                                                                        | MIT                |

Tango's own palette is in the public domain
([Tango](https://web.archive.org/web/2021/http://tango.freedesktop.org/Tango_Desktop_Project)).
Windows Terminal adds its two cyans, which the Tango palette lacks.
`ubuntu` takes its text color `#eeeeec` and its color 0 `#2e3436` from
Tango, where they are Aluminium 1 and 6
([Tango-Palette.gpl](https://web.archive.org/web/20211230155704/http://tango.freedesktop.org/static/cvs/tango-art-tools/palettes/Tango-Palette.gpl)).

## Decisions and their reasons

| Decision                                                                                                                               | Reason                                                                                                                                                                                                                                                                                                                                                                                                         |
| -------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Ship 17 palettes of other projects beside `gnome-light` and `gnome-dark`                                                               | Chosen by the maintainer from a preview of 22, before moving from Guake to rappel for daily use. Google Dark and Light were shown and left out                                                                                                                                                                                                                                                                 |
| Take every value from a source whose license permits copying, also where it differs from what other terminals ship                     | Chosen by the maintainer. The popular collections carry values whose origin is not found, such as the bright colors of Catppuccin and most of One Light in [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes)                                                                                                                                                                           |
| Leave Monokai out                                                                                                                      | Its values are Monokai Pro's, whose [license](https://monokai.pro/license) forbids redistribution                                                                                                                                                                                                                                                                                                              |
| Give Ubuntu the brand's Dark aubergine `#2c001e` as its background                                                                     | Chosen by the maintainer. No source with a license was found for the `#300a24` of Ubuntu's terminal profile, and the [brand page](https://design.ubuntu.com/brand/colour-palette) lists `#2c001e`                                                                                                                                                                                                              |
| Solarized: one table of 16 colors for both modes, with base3 on base00 for light                                                       | The README gives the terminal colors once and inverts only the background and the body text for a light background ([README](https://github.com/altercation/solarized/blob/62f656a02f93c5190a8753159e34b385588d5ff3/README.md#L354-L395))                                                                                                                                                                      |
| Gruvbox from gruvbox-community                                                                                                         | morhetz/gruvbox has no license file, though its [README](https://github.com/morhetz/gruvbox/blob/ef8864bb42bf244f0295d1c5a403b27e3d139695/README.md#L115-L119) names MIT/X11. Its fork gruvbox-community has the MIT text in `LICENSE.md` and its own terminal colors ([gruvbox.vim](https://github.com/gruvbox-community/gruvbox/blob/180ad85971343df68be3422a5630fa84e45a9ab2/colors/gruvbox.vim#L357-L381)) |
| Catppuccin from its palette package                                                                                                    | `palette.json` defines the 16 terminal colors itself, as `ansiColors`, and its ports disagree on the bright ones                                                                                                                                                                                                                                                                                               |
| One Dark and One Light from Atom One Dark Terminal                                                                                     | The one licensed terminal port found for One Light. Its One Dark keeps the white of Atom's text, where joshdick/onedark.vim's white `#5c6370` has a contrast of 2.3 with its background                                                                                                                                                                                                                        |
| The tab bar, the header bar, the tab list, the About window and the close question keep Adwaita's colors, for the palette's own scheme | Chosen by the maintainer from the preview, over a tab bar tinted by the palette                                                                                                                                                                                                                                                                                                                                |
| The cursor and the selection keep the accent                                                                                           | Chosen by the maintainer from the preview, over the cursor and selection colors of each project                                                                                                                                                                                                                                                                                                                |
| Config names in lowercase with dashes, as `gnome-dark`, and `github-dark-default` and `github-light-default` for GitHub's pair         | Chosen by the maintainer, after GitHub's own names, GitHub Dark Default and GitHub Light Default                                                                                                                                                                                                                                                                                                               |

## Hidden behaviour changes

- From step 1 a palette's own scheme decides the reply to mode 2031 and
  the colors of Adwaita around it, also when the palette is named for the
  other style of the desktop, as in `theme dark="solarized-light"`.
- From step 1 a theme that rappel lacks is reported with all 19 names.
- Some palettes have colors equal to their own background, as their
  sources define them: color 0 of `tango-dark`, `gruvbox-dark`,
  `gruvbox-light` and `one-dark`, color 8 of `solarized-dark` and color 15
  of `solarized-light`. Others have a contrast below 1.3 with it
  ([contrast ratio](https://www.w3.org/TR/WCAG21/#dfn-contrast-ratio)):
  color 0 of `solarized-dark`, `dracula`, `nord` and `tokyo-night`, color
  7 of `solarized-light`, colors 11 and 15 of `tango-light` and color 15
  of `one-light`.
- From step 2, with `color-scheme "light"` or `"dark"`, a change of the
  desktop's style no longer changes the palette or the colors around it,
  nor sends a report of mode 2031. The accent and high contrast still
  follow the desktop.

## Progress

- Step 1: merged (#246).
- Step 2: draft pull request.
