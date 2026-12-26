# rappel-text

Fonts and glyphs: discovery and fallback, shaping, rasterization and cell
metrics (vision 10). The root `AGENTS.md` applies; these invariants add to it.

- The only IO is reading font files and asking fontconfig. No GPU, no
  windowing, no workspace crate other than `rappel-config` and
  `rappel-unsafe`, whose `FontCharset` reads the charset of a font and
  whose `pattern_bool` reads its yes/no values.
- No panic on any font file, any text and any fontconfig answer: a font that
  cannot be read or parsed is an `Error` or a skipped fallback.
- fontconfig is loaded at run time (`dlopen`), so building needs nothing
  from fontconfig, and a missing library is the `FONTCONFIG_UNAVAILABLE`
  error at run time.
- A fallback font is the first font of fontconfig's sorted list whose
  charset and cmap have the character, as in Pango. Each chain sorts once,
  for the first character its main font lacks, without the formats that
  the main font is asked in, and leaves out the fonts rappel cannot load.
  The list keeps the fonts that Pango trims, so that a font skipped for its
  file or its cmap leaves the next font that has the character.
  The answer for each character is remembered, and `FontChain` loads only
  the fonts it uses.
- A font name such as GNOME's `monospace-font-name` is read as Pango 1.58
  reads a font description (`pango_font_description_from_string`): a size
  last, in points or with `px` in pixels, then style words, and the rest a
  list of families. Widths, which Pango passes to fontconfig, the words
  that only Pango uses, such as small caps, and the variations and
  features at the end are read and dropped.
- A query adds its hint style only where fontconfig's pattern rules set
  none, as Pango adds the options of its context after
  `FcConfigSubstitute`. The fontconfig crate runs the rules again before
  every match, so `Discovery` runs them on a copy first to see what they
  set. `Match::render_options` merges as cairo's `_cairo_ft_options_merge`
  does, for the settings that rappel reads: the antialiasing and the hint
  style are the caller's, the font's `antialias` false turns antialiasing
  off, its `autohint` forces the autohinter, and its LCD filter applies.
  In a font that stays antialiased, its hint style `none` or `hinting`
  false turns hinting off and its `embeddedbitmap` false keeps embedded
  bitmaps out, since cairo's `_get_pattern_ft_options` reads these three
  only there. A match carries the font's `rgba` too, which the merge leaves
  out: the binary takes it on Plasma, where the rules decide the subpixel
  order.
  The skrifa rasterizer draws outlines, the color bitmaps of CBDT and
  sbix and the layers of COLR, so embedded gray bitmaps change FreeType's
  glyphs alone.
- `Shaper::shape_joined` shapes a cluster as if U+200D, the zero width
  joiner, came before or after it, which harfrust reads as context and
  shapes no glyph for, so that an Arabic letter shaped alone takes its
  initial, medial or final form.
- A face index follows fontconfig and FreeType: the low 16 bits pick the face
  in a collection, the high bits the named instance, counted from 1, with 0
  for the default instance.
- Tests that need system fonts skip, with a message on stderr, when fontconfig
  or the font is missing. Tests that must always run use the fonts under
  `fixtures/fonts/`, which are OFL only.
- A rasterizer holds one face at one size with one set of render options.
  `FreeType` is not `Send`: each thread that draws glyphs makes its own.
- A subpixel bitmap holds the red, green and blue coverage of each pixel in
  that order, whatever the subpixel order of the screen: the rasterizers
  swap the coverage for BGR and take it from three rows for the vertical
  orders, so that the GPU draws every order alike.
- skrifa is the rasterizer. `FreeType` and the `freetype-rs` dependency
  exist only with the `freetype` feature, and code that names them is
  behind `#[cfg(feature = "freetype")]` (ADR 0004).
- A `GlyphKey` names a face by its id, which each load gets anew: to the
  caches, two loads of one file are two faces. The key of a drawn glyph
  names its character and the size of its cell, and that of an icon the
  icon, with the turn of a descender, and its size.
- A color bitmap, `Format::Color`, holds RGBA with the color premultiplied
  by the alpha, as the GPU blends it. skrifa takes the smallest strike at
  least as large as the text, else the largest, as cairo does, and scales
  it by the text over the strike. The PNG decoder refuses an image whose
  header asks for more than 16 MiB or 2048 px on a side before it reads
  it, and no side of a scaled bitmap passes 1024 px.
- A COLR glyph, of version 0 or 1, is painted by rappel's own painter
  into a color bitmap of its ink box, which is its clip box or else the
  box of what it paints, at the size of the text, and fitted to a `Room`
  as a color bitmap is. Its layers are outlines, so `bitmaps` false does
  not turn them off. It takes the colors of palette 0, and for the color
  of the text black, or white where palette 0 is for dark backgrounds, as
  FreeType does. Its layers blend on sRGB values, as cairo blends them,
  where the spec asks for linear light, and its gradients mix the colors
  of their stops on straight sRGB values, as pixman mixes them for cairo.
  A glyph that needs more than 16 layers, a point that is not a finite
  number or lies beyond 8192 px, or more than 2^26 steps of work, counted
  in pixels and in points, is the `BAD_PAINT` error, and its bitmap holds
  about 131072 pixels at most.
- `render_within` fits a color bitmap to a `Room`, the cells of its
  cluster: smaller when it would not fit, and moved inside it. A glyph
  drawn from outlines ignores the room. The key of a fitted bitmap is
  `GlyphKey::color`, which names the room and no subpixel phase.
- FreeType takes the strike as skrifa does, with `FT_LOAD_COLOR`, only for
  a face without outlines, since it sets the size of the whole face to the
  strike. It paints no COLRv1 glyph itself, so the FreeType rasterizer
  hands COLR glyphs to rappel's painter, as skrifa does.
- `is_emoji` tells a cluster that calls for an emoji font, as UTS #51 and
  Pango read it: a variation selector 15 asks for text, a variation
  selector 16, a keycap or a skin tone for an emoji, and else the first
  character decides by its `Emoji_Presentation`, from the table of
  Unicode 17.
- `GlyphCache` holds no more bytes than its limit when it returns: past the
  limit it drops the least recently used glyphs, down to three quarters of
  it. It keeps a glyph that failed to render too, so that the failure is
  not tried again on every frame. Its bitmaps are shared, so a bitmap it
  drops stays whole for whoever still holds it.
- Box drawing, block elements, braille, the Powerline separators, the symbols
  for legacy computing and the scan lines of the DEC line drawing set are
  drawn in code, to the size of the cell, so that they join across cells and
  rows (vision 10.4): `is_drawn` names the characters and `draw` draws them,
  in gray. A drawn bitmap is placed from the top left corner of its cell, not
  from a baseline: `left` counts from the left edge of the cell, and `top` is
  how far above its top edge the bitmap starts. `draw` never panics, and gives
  an empty bitmap for a cell without pixels or one larger than 4096 px on a
  side.
- `draw_icon` draws the icons of rappel's own controls, such as the search
  icon of the tab list, the descender of the tab-list button, turned in
  32nds of a half turn, the chevrons of the search field, and the progress
  of a tab, a disc at 15% that its share fills clockwise from the top, or
  three dots through its middle when the share is unknown, of which a step
  from 0 to 3 lights the first ones and leaves the rest at 15%, and the
  states of a program that wants the user: a disc with an exclamation mark
  cut out, a check mark, and a disc with a cross cut out, and the sparkle
  of a tab that runs an agent, a star of four points with curved sides.
  They come in gray in a square of the size they are given, placed as a
  drawn glyph and with the same limits.
- Golden images under `tests/snapshots/` come from the skrifa rasterizer,
  which is pure Rust and draws the same on every machine. Regenerate them
  with `RAPPEL_BLESS=1 cargo test -p rappel-text`, look at the images, and
  commit them only when the change is understood.
