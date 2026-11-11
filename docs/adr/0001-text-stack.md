# 0001. Text stack

- Status: accepted, its rasterizer superseded by 0004
- Date: 2026-11-01

## Context

M1 builds the text stack and settles it (vision 21). Text must look as it
does in VTE terminals on GNOME, and Guake's look is the target (vision
10.1). M1 compared two rasterizers behind one trait: FreeType through
`freetype-rs`, which is what GTK uses through cairo, and skrifa with zeno,
which is pure Rust. `rappel-textlab shot` drew Ubuntu Mono 13, Ubuntu Mono
Medium 13 and Ubuntu Sans Mono 11 with both, subpixel and grayscale, at
scale 1, and Ubuntu Sans Mono 11 grayscale at 1.25 and 2, all through the
wgpu blend path.

The desktop the shots were drawn and judged on, Ubuntu 26.10:

| Component  | Version |
| ---------- | ------- |
| GTK 3      | 3.24.52 |
| GTK 4      | 4.24.1  |
| VTE        | 0.84.1  |
| Pango      | 1.58.0  |
| cairo      | 1.18.4  |
| FreeType   | 2.14.3  |
| fontconfig | 2.17.1  |
| Mesa       | 26.2.4  |

The crates: `freetype-rs` 0.38.0, skrifa 0.49.0, zeno 0.3.3, harfrust
0.15.0, `fontconfig` 0.11.0 and wgpu 30.0.1.

What the shots showed:

- At scale 1, on every line of the sample but one, the largest difference
  between FreeType and skrifa is 2 to 12 of 255 per channel. At every scale
  they draw the same amount of ink. On the line of accented letters skrifa
  flattens the tilde of a, n and o into a bar and reshapes the cedilla: its
  autohinter lacks FreeType 2.14's changes for accents
  ([fontations#1465](https://github.com/googlefonts/fontations/issues/1465)).
- The maintainer looked at the shots and judged FreeType slightly better.
  This look by eye replaces the screenshots of Guake and Ptyxis that M1
  first planned to measure against: rappel's text was not measured against
  those terminals.
- Contrast and gamma correction with DirectWrite's defaults, gamma 1.8 and
  contrast 1 for grayscale or 0.5 for subpixel, as Windows Terminal states
  them
  ([dwrite_helpers.hlsl](https://github.com/microsoft/terminal/blob/703ef7f969d90d3f7e132b9a5f51a8815e77d586/src/renderer/atlas/dwrite_helpers.hlsl)),
  adds 15% to 16% ink to white text on black in Ubuntu Mono 13. Ubuntu Mono
  Medium instead of Regular adds 23%.
- `freetype-rs` has had no release since January 2025
  ([versions](https://crates.io/crates/freetype-rs/versions)).

Timings from `rappel-textlab bench`, release build, Ubuntu Mono 13, on a
laptop with Intel Arc graphics (Meteor Lake) and an NVIDIA RTX 500 Ada
driven by nouveau. A glyph takes 3 to 4.5 us with FreeType and 3.7 to 5 us
with skrifa in grayscale, and about 4.4 us against 5.8 us in subpixel.
Each run used one Vulkan driver, picked with the Vulkan loader's
`VK_DRIVER_FILES`: lavapipe with `--adapter software`, Intel and NVK with
`--adapter hardware`. Start-up covers the wgpu instance, adapter, device
and pipelines; a frame includes the readback. Cold runs disable Mesa's
shader cache (`MESA_SHADER_CACHE_DISABLE=true`); warm runs are the median
of three.

| Driver   | Start, cold | First frame, cold | Start, warm | First frame, warm | Next frame |
| -------- | ----------- | ----------------- | ----------- | ----------------- | ---------- |
| lavapipe | 54 ms       | 68 ms             | 24 ms       | 12 ms             | 1.4 ms     |
| Intel    | 1.93 s      | 10 ms             | 21 ms       | 8.7 ms            | 6.2 ms     |
| NVK      | 0.90 s      | 46 ms             | 0.86 s      | 41 ms             | 2.4 ms     |

NVK starts as slowly with a warm shader cache as with a cold one; the cause
was not investigated.

## Decision

- Rasterize with FreeType through `freetype-rs` on Linux. Use its safe API
  as it is, with no wrappers of our own in `rappel-unsafe`. If rappel needs
  a feature it lacks, fork `freetype-rs`.
- Keep skrifa with zeno behind the same trait. The golden images come from
  it, because it draws the same on every machine.
- Find fonts and fallbacks by calling fontconfig directly, through the
  `fontconfig` crate loaded at run time, with the steps Pango takes.
- Shape each cell alone with harfrust, as VTE does.
- Blend on sRGB values as GTK does, and draw subpixel text through
  dual-source blending, also over a translucent background.
- Keep contrast and gamma correction off by default (vision 10.3).

## Consequences

- rappel's text follows the system FreeType, as the desktop's does, and
  changes with it on upgrades. The golden images do not, because skrifa
  draws them.
- The gaps of `freetype-rs` stay until a feature needs closing one: no safe
  calls for variation coordinates or synthetic bold, and no
  `FREETYPE_PROPERTIES` (`docs/plans/text.md`). Closing one means a fork,
  published on crates.io, since crates come from there only (AGENTS.md).
  The fork lives outside the workspace, so its unsafe code is not under the
  rules of `rappel-unsafe` and not checked by `cargo xtask check`.
- Two rasterizers keep building, and `libfreetype-dev` stays a build
  dependency.

## Alternatives

- skrifa with zeno as the rasterizer: pure Rust, memory-safe font parsing,
  and Chrome's direction
  ([Chrome blog](https://developer.chrome.com/blog/memory-safety-fonts)).
  It lost on accented letters.
- Safe FreeType functions of our own in `rappel-unsafe`, the earlier plan
  if FreeType won: the maintainer chose to keep `freetype-rs` while it has
  what rappel uses.
- Contrast and gamma correction on by default: it makes white text on
  black 15% to 16% heavier than GTK draws it, away from the baseline
  (vision 10.1).
- fontique ([parley](https://github.com/linebender/parley)) for discovery,
  which also wraps CoreText and DirectWrite: not needed on Linux, where
  calling fontconfig directly takes Pango's steps.
