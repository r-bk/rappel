# M1 text: draw text the way the desktop does

Status: in progress.

## Why

Text quality is rappel's first principle (vision 2). Before any terminal
code, M1 builds the text stack and proves that it reproduces what VTE
terminals on GNOME draw with the same settings (vision 10.1): Guake, which
follows the desktop's antialiasing and hinting settings, and Ptyxis, which
always draws grayscale. M1 also compares two rasterizers and measures the
cost of glyph rasterization and of starting wgpu, so that an ADR can settle
the stack.

## What

Eight stacked pull requests:

1. **Plan.** This file; the vision change that takes Guake as the text
   baseline; `rappel-textlab` in the architecture; the AGENTS.md rule that
   allows reading Ptyxis and Guake to learn their behaviour.
2. **`rappel-text`: fonts.** Discovery and fallback through fontconfig with
   the steps Pango takes
   ([pangofc-fontmap.c](https://gitlab.gnome.org/GNOME/pango/-/blob/1.58.0/pango/pangofc-fontmap.c)):
   pattern, substitute, sort, per-font hint style and LCD filter, and
   per-character fallback by cmap. Font loading.
3. **`rappel-text`: shaping, the FreeType rasterizer and cell metrics.**
   - Per-cell shaping with harfrust, as VTE shapes each cell's text alone
     ([fonts-pangocairo.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/fonts-pangocairo.cc)).
   - A rasterizer trait with gray and LCD bitmaps.
   - The FreeType backend loads glyphs as cairo does for the hint style and
     the antialiasing, renders `NORMAL` or `LCD` with the LCD filter
     fontconfig names, and offers four horizontal phases for the
     quarter-pixel positions GTK 4 uses at fractional scales.
   - Cell metrics as VTE computes them: the widest hinted advance of
     printable ASCII, and the hinted ascent and descent, or Pango's line
     metrics when they are taller. Hinted metrics come from the rasterizer,
     which is why they live here.
   - Tests check the metrics against the numbers Pango gives for the same
     fonts.
4. **`rappel-text`: the skrifa rasterizer.** skrifa's autohinter in light
   mode plus zeno, behind the same trait. zeno has no LCD filter, so this
   backend renders three times wider and applies FreeType's five-tap filter
   itself. The golden images come from this backend; the FreeType backend
   is checked against it within a tolerance.
5. **`rappel-render`: offscreen glyph pass.** Headless wgpu, glyph atlases,
   premultiplied blending on sRGB values, subpixel text through dual-source
   blending, also over a translucent background.
6. **`rappel-textlab`: a developer tool.** `shot` renders a sample to PNG,
   `compare` measures it against a screenshot cell by cell, `bench` times
   rasterization and wgpu start-up. A sample script and a capture checklist
   for the maintainer.
7. **`rappel-render`: contrast and gamma correction.** The correction that
   vision 10.3 describes, off by default: the shader passes the coverage
   through DirectWrite's contrast and gamma formulas, as Windows Terminal
   writes them
   ([dwrite_helpers.hlsl](https://github.com/microsoft/terminal/blob/703ef7f969d90d3f7e132b9a5f51a8815e77d586/src/renderer/atlas/dwrite_helpers.hlsl)),
   before blending. `textlab shot --gamma --contrast` draws with it, so that
   the ADR can measure it against the baseline.
8. **ADR.** The results, the versions compared, the timings and the chosen
   rasterizer; vision 10.2 updated; this plan marked done.

Between 6 and 8 the maintainer captures Guake at scale 1, opaque and
translucent, and Ptyxis at scales 1, 1.25 and 2.

The sample holds ASCII, punctuation, accented letters, bold and italic
lines, and the Powerline separators and Nerd Font icons that a starship
prompt prints. In Guake those symbols come from a fallback font, a Nerd
Font, at that font's own size, since VTE draws no Powerline glyphs itself
([minifont.cc](https://gitlab.gnome.org/GNOME/vte/-/blob/0.84.1/src/minifont.cc)).
Vision 10.4 draws them in code instead; the comparison shows both.

## Decisions and their reasons

| Decision                                                                                           | Reason                                                                                                                                                                                                                                                    |
| -------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Follow `font-antialiasing`, `font-rgba-order` and `font-hinting` as Guake does                     | The maintainer prefers Guake's text. Ptyxis cannot draw subpixel text: GTK 4's renderer keeps only the alpha of its glyph atlas (vision 10.1)                                                                                                             |
| Keep subpixel text over a translucent background                                                   | Guake does, and its look is the target                                                                                                                                                                                                                    |
| fontconfig through the `fontconfig` crate, loaded at run time                                      | The same steps as Pango, so every system and user rule applies. The crate's safe API reads integer settings, such as the hint style and the LCD filter, but not boolean ones such as `autohint`; M1 does without those                                    |
| harfrust, one cell at a time                                                                       | The HarfBuzz project's own port; VTE shapes each cell alone, so the baseline has no ligatures                                                                                                                                                             |
| Two rasterizers: FreeType through `freetype-rs`, and skrifa with zeno                              | FreeType is what the desktop uses; skrifa is pure Rust and Chrome's direction ([Chrome blog](https://developer.chrome.com/blog/memory-safety-fonts)). The ADR picks one from measurements                                                                 |
| `freetype-rs` stays for M1, although it has had no release since January 2025                      | It is the one widely used safe wrapper of FreeType ([versions](https://crates.io/crates/freetype-rs/versions)), and M1 needs FreeType only as the reference for skrifa. If the ADR picks FreeType, safe functions in `rappel-unsafe` replace it           |
| No new unsafe code                                                                                 | Named instances (`index >> 16`) replace variation coordinates, which `freetype-rs` offers only as unsafe calls; synthetic bold waits                                                                                                                      |
| A separate `rappel-textlab` crate rather than more xtask commands                                  | xtask stays std-only, so `cargo xtask` still runs when a render crate does not build                                                                                                                                                                      |
| The maintainer captures reference screenshots by hand                                              | The headless GNOME harness belongs to M2; the real desktop is what the maintainer sees                                                                                                                                                                    |
| Guake is a reference at scale 1 only                                                               | It is an X11 client, and X11 clients draw at a whole-number scale ([mutter schema](https://gitlab.gnome.org/GNOME/mutter/-/blob/51.0/data/org.gnome.mutter.wayland.gschema.xml.in)), so at 1.25 mutter stretches Guake's text instead of Guake drawing it |
| Subpixel text at scales 1.25 and 2 is compared between the two rasterizers only                    | No terminal on this desktop draws subpixel text natively at those scales                                                                                                                                                                                  |
| Only OFL fonts are committed (Adwaita Mono); Ubuntu Mono and Ubuntu Sans Mono come from the system | Chosen by the maintainer. Tests that need the system fonts skip when they are missing                                                                                                                                                                     |
| References are not committed; the ADR records the numbers                                          | Screenshots depend on the machine's library versions                                                                                                                                                                                                      |
| `FREETYPE_PROPERTIES` is not read                                                                  | freetype-rs starts FreeType without it, and reading it would take unsafe code                                                                                                                                                                             |
| Shaping builds its plan for every cell                                                             | M1 judges the look, not the speed; a shaper that keeps its plans per face comes with the terminal core (M3)                                                                                                                                               |
| Golden images come from the skrifa rasterizer only                                                 | Its output is pure Rust and the same on every machine, while the FreeType rasterizer follows the system FreeType                                                                                                                                          |
| The scene types live in `rappel-render` for now                                                    | `rappel-ui`, which vision 6.2 gives them to, does not exist yet; they move there with it                                                                                                                                                                  |
| The glyph atlas is a shelf packer emptied every frame                                              | M1 draws single offscreen frames; a lasting atlas with eviction of the least recently used glyphs comes with the window in M2                                                                                                                             |
| GPU tests compare with the same blend computed on the CPU, not with images                         | It checks the blend exactly, whatever rasterized the glyphs; image comparisons belong to `rappel-textlab`                                                                                                                                                 |
| Contrast and gamma correction takes Windows Terminal's formulas and gamma table                    | They reproduce DirectWrite's blending in a shader, as vision 10.3 names it; with gamma 1.0 and contrast 0 they change nothing, so the baseline stays exact                                                                                                |
| A gamma between two rows of the table is interpolated                                              | The table holds every tenth from 1.0 to 2.2, and Windows Terminal rounds to the nearest row; interpolating gives each gamma in range its own curve                                                                                                        |
| textlab applies the correction on the GPU only                                                     | The correction lives in the shader; textlab's CPU path always draws the baseline                                                                                                                                                                          |

## Hidden behaviour changes

None in code: every crate is new. The vision changes direction: subpixel
text stays on over a translucent background (5.6.1, 10.1, 10.3).

## Progress

- [ ] Plan
- [ ] Fonts
- [ ] Shaping, the FreeType rasterizer and cell metrics
- [ ] The skrifa rasterizer
- [ ] Offscreen glyph pass
- [ ] textlab
- [ ] Contrast and gamma correction
- [ ] Reference captures
- [ ] ADR
