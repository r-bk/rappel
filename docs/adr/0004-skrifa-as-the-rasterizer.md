# 0004. skrifa as the rasterizer

- Status: accepted
- Date: 2026-11-11

## Context

ADR 0001 chose FreeType through `freetype-rs` to draw text, and kept skrifa
with zeno behind the same trait for the golden images. The maintainer had
judged FreeType slightly better by eye: on the line of accented letters
skrifa flattens the tilde of a, n and o into a bar and reshapes the
cedilla, because its autohinter lacks FreeType 2.14's changes for accents
([fontations#1465](https://github.com/googlefonts/fontations/issues/1465)).
The two drew the same amount of ink, and at scale 1 their pixels differed
by 2 to 12 of 255 per channel on every other line.

The maintainer would rather rappel did not link FreeType at all, if skrifa
is good enough. After drawing the terminal with skrifa, the maintainer
found it not as good as FreeType, but good enough to drop the shared
library from rappel's dependencies.

- fontconfig cannot be built without FreeType
  ([meson.build](https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.17.1/meson.build#L38-L43))
  and opens with it a font that its cache does not hold yet
  ([fcfreetype.c](https://gitlab.freedesktop.org/fontconfig/fontconfig/-/blob/2.17.1/src/fcfreetype.c#L2123-L2135)).
  rappel loads fontconfig at run time (ADR 0001), so libfreetype stays in
  its process even when rappel itself no longer calls it.
- FreeType 2.14.3 refuses the legacy LCD filter
  ([ftlcdfil.c](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/src/base/ftlcdfil.c#L103-L104))
  and keeps the default filter that its smooth renderer sets when it starts
  ([ftsmooth.c](https://gitlab.freedesktop.org/freetype/freetype/-/blob/VER-2-14-3/src/smooth/ftsmooth.c#L270)).
  rappel ignored the refusal, so FreeType drew a font set to the legacy
  filter with the default one. skrifa refused such a font.
- skrifa draws outlines only. It set a face without outlines up and then
  failed on each of its glyphs, with nothing in the log at `info`. FreeType
  draws the bitmaps that a font holds for some sizes, unless hinting is
  off.

## Decision

- The terminal draws its text with skrifa and zeno. This replaces the
  rasterizer of ADR 0001.
- FreeType is built only with the `freetype` feature, off by default. In
  such a build `RAPPEL_RASTER=freetype` draws with FreeType, and the log at
  `info` names the rasterizer in use.
- skrifa draws the legacy LCD filter as the default one, as FreeType 2.14
  does, and refuses a face without outlines, so that its failure is logged
  once.
- `rappel-text` picks the rasterizer through an enum, so every call stays
  direct.
- `cargo xtask check` runs clippy and the tests with every feature too, so
  that the FreeType code keeps building.

## Consequences

- The text no longer follows the system FreeType. Accented letters differ
  from GTK's until skrifa's autohinter catches up, and skrifa draws the
  same pixels from the same font on every machine, as for the golden
  images.
- The default build does not link libfreetype, and only a build with the
  feature, which `cargo xtask check` makes, needs `libfreetype-dev`.
  libfreetype still loads into rappel through fontconfig.
- A glyph takes 3.7 to 5 us to draw in grayscale and about 5.8 us in
  subpixel, against 3 to 4.5 us and 4.4 us with FreeType (ADR 0001). The
  glyph cache keeps it, so only its first draw pays.
- A font that holds only bitmaps, such as Noto Color Emoji, shows no glyph.
  With FreeType it showed one only at the sizes of its bitmaps, and in the
  color of the text.

## Alternatives

- FreeType, as ADR 0001 decided: it draws slightly better, at the cost of a
  shared library.
- Removing FreeType altogether: the maintainer chose to keep it behind a
  feature.
- A static FreeType, through the `bundled` feature of `freetype-rs`: it
  builds FreeType 2.13.2
  ([README.md](https://docs.rs/crate/freetype-sys/0.23.0/source/README.md)),
  older than the 2.14.3 of the desktop and without its changes for
  accents, takes security fixes only with a new build of rappel, and
  fontconfig still loads the system library.
- Another rasterizer under skrifa, such as
  [ab_glyph_rasterizer](https://crates.io/crates/ab_glyph_rasterizer): the
  accents change in skrifa's autohinter, before any rasterizer fills the
  outline.
- A trait object to pick the rasterizer: the maintainer asked for direct
  calls.
- A check of the default features only: the FreeType code would stop
  building unnoticed.
