# rappel-text

Fonts and glyphs: discovery and fallback, shaping, rasterization and cell
metrics (vision 10). The root `AGENTS.md` applies; these invariants add to it.

- The only IO is reading font files and asking fontconfig. No GPU, no
  windowing, no workspace crate other than `rappel-config`.
- No panic on any font file, any text and any fontconfig answer: a font that
  cannot be read or parsed is an `Error` or a skipped fallback.
- fontconfig is loaded at run time (`dlopen`), so building needs nothing
  from fontconfig, and a missing library is the `FONTCONFIG_UNAVAILABLE`
  error at run time.
- A fallback font is found per character, with a fontconfig match that
  requires the character, and remembered. `FontChain` loads only the fonts
  it uses.
- A face index follows fontconfig and FreeType: the low 16 bits pick the face
  in a collection, the high bits the named instance, counted from 1, with 0
  for the default instance.
- Tests that need system fonts skip, with a message on stderr, when fontconfig
  or the font is missing. Tests that must always run use the fonts under
  `fixtures/fonts/`, which are OFL only.
- A rasterizer holds one face at one size with one set of render options.
  `FreeType` is not `Send`: each thread that draws glyphs makes its own.
- A `GlyphKey` names a face by its id, which each load gets anew: to the
  caches, two loads of one file are two faces.
- `GlyphCache` holds no more bytes than its limit when it returns: past the
  limit it drops the least recently used glyphs, down to three quarters of
  it. It keeps a glyph that failed to render too, so that the failure is
  not tried again on every frame. Its bitmaps are shared, so a bitmap it
  drops stays whole for whoever still holds it.
- Golden images under `tests/snapshots/` come from the skrifa rasterizer,
  which is pure Rust and draws the same on every machine. Regenerate them
  with `RAPPEL_BLESS=1 cargo test -p rappel-text`, look at the images, and
  commit them only when the change is understood.
