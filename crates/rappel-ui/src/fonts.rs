use std::{
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use rappel_text::{
    Antialias, Bitmap, CellMetrics, Discovery, Error, Face, FontChain, FontQuery, GlyphCache,
    GlyphKey, HintStyle, Icon, Joins, LcdFilter, Raster, RasterKind, Rasterizer, RenderOptions,
    Room, Shaper, Slant, Strokes, Weight, cell_metrics, draw, draw_icon, errors::ErrorKind,
    is_drawn, is_emoji, strokes,
};

const DPI: f64 = 96.0;
const GLYPH_CACHE_BYTES: usize = 32 << 20;
const EMOJI_FAMILY: &str = "emoji";
const EMOJI_CELLS: u32 = 2;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq)]
pub struct FontSpec {
    pub family: String,
    pub points: f64,
    pub dpi: f64,
    pub regular: Weight,
    pub bold: Weight,
    pub antialias: Antialias,
    pub hint_style: HintStyle,
}

impl FontSpec {
    pub fn new(family: &str, points: f64) -> FontSpec {
        FontSpec {
            family: family.to_owned(),
            points,
            dpi: DPI,
            regular: Weight::REGULAR,
            bold: Weight::BOLD,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontStyle {
    Regular,
    Bold,
    Italic,
    BoldItalic,
}

pub struct Placed {
    pub x: i32,
    pub y: i32,
    pub key: Option<GlyphKey>,
    pub bitmap: Rc<Bitmap>,
}

pub struct Fonts {
    id: u64,
    discovery: Discovery,
    chains: [FontChain; 4],
    emoji: Option<Option<FontChain>>,
    spec: FontSpec,
    raster: RasterKind,
    size: Option<Size>,
    shaper: Shaper,
    glyphs: GlyphCache,
}

struct Size {
    scale: f64,
    pixels: f64,
    cell: CellMetrics,
    strokes: Strokes,
    rasterizers: HashMap<RasterKey, Result<Raster, ErrorKind>>,
}

impl Fonts {
    pub fn new(spec: &FontSpec, raster: RasterKind) -> Result<Fonts, Error> {
        let discovery = Discovery::new()?;
        let chain = |style| -> Result<FontChain, Error> {
            let query = query(spec, style);
            let found = discovery.best(&query)?;
            let face = Face::load(&found.candidate.path, found.candidate.index)?;
            Ok(FontChain::new(query, face, found))
        };
        let chains = [
            chain(FontStyle::Regular)?,
            chain(FontStyle::Bold)?,
            chain(FontStyle::Italic)?,
            chain(FontStyle::BoldItalic)?,
        ];
        Ok(Fonts {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            discovery,
            chains,
            emoji: None,
            spec: spec.clone(),
            raster,
            size: None,
            shaper: Shaper::default(),
            glyphs: GlyphCache::new(GLYPH_CACHE_BYTES),
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn spec(&self) -> &FontSpec {
        &self.spec
    }

    pub fn cell(&mut self, scale: f64) -> Result<CellMetrics, Error> {
        Ok(self.size(scale)?.cell)
    }

    pub fn strokes(&mut self, scale: f64) -> Result<Strokes, Error> {
        Ok(self.size(scale)?.strokes)
    }

    pub(crate) fn icon(&mut self, icon: Icon, size: u32) -> Result<Rc<Bitmap>, Error> {
        let key = GlyphKey::icon(icon, size);
        self.glyphs.glyph(key, || Ok(draw_icon(icon, size)))
    }

    pub(crate) fn drawn(&mut self, ch: char, width: u32, height: u32) -> Result<Rc<Bitmap>, Error> {
        let key = GlyphKey::drawn(ch, width, height);
        self.glyphs.glyph(key, || Ok(draw(ch, width, height)))
    }

    fn size(&mut self, scale: f64) -> Result<&mut Size, Error> {
        let Fonts {
            chains,
            spec,
            raster,
            size,
            ..
        } = self;
        sized(size, scale, || Size::new(&chains[0], spec, *raster, scale))
    }

    pub fn place(
        &mut self,
        scale: f64,
        text: &str,
        style: FontStyle,
        at: (f64, i32),
        placed: &mut Vec<Placed>,
    ) -> Result<f64, Error> {
        self.place_in(
            scale,
            (text, Joins::default()),
            style,
            at,
            EMOJI_CELLS,
            placed,
        )
    }

    pub fn place_in(
        &mut self,
        scale: f64,
        (text, joins): (&str, Joins),
        style: FontStyle,
        (left, baseline): (f64, i32),
        cells: u32,
        placed: &mut Vec<Placed>,
    ) -> Result<f64, Error> {
        let Some(first) = text.chars().next() else {
            return Ok(0.0);
        };
        let Fonts {
            discovery,
            chains,
            emoji,
            spec,
            raster,
            size,
            shaper,
            glyphs,
            ..
        } = self;
        let size = sized(size, scale, || Size::new(&chains[0], spec, *raster, scale))?;
        if text.len() == first.len_utf8() && is_drawn(first) {
            let CellMetrics {
                width,
                height,
                ascent,
            } = size.cell;
            let key = GlyphKey::drawn(first, width, height);
            let bitmap = glyphs.glyph(key, || Ok(draw(first, width, height)))?;
            placed.push(Placed {
                x: left.round() as i32 + bitmap.left,
                y: baseline - ascent as i32 - bitmap.top,
                key: Some(key),
                bitmap,
            });
            return Ok(f64::from(width));
        }
        let emoji = match is_emoji(text) {
            true => emoji
                .get_or_insert_with(|| emoji_chain(discovery, spec))
                .as_mut(),
            false => None,
        };
        let (face, found) = match emoji {
            Some(chain) => chain.font_for(discovery, first),
            None => chains[style as usize].font_for(discovery, first),
        };
        let render = found.render_options(spec.antialias, spec.hint_style, size.pixels);
        let shaped = shaper.shape_joined(face, text, joins)?;
        let color = shaped
            .first()
            .map(|glyph| glyph.glyph)
            .filter(|&glyph| face.draws_in_color(glyph, render.bitmaps));
        if let Some(glyph) = color {
            let CellMetrics {
                width,
                height,
                ascent,
            } = size.cell;
            let room = Room {
                width: width * cells,
                height,
                ascent,
            };
            let key = GlyphKey::color(face, glyph, size.pixels, room);
            let bitmap = glyphs.glyph(key, || {
                rasterizer(&mut size.rasterizers, *raster, face, &render)?
                    .render_within(glyph, 0, room)
            })?;
            placed.push(Placed {
                x: left.round() as i32 + bitmap.left,
                y: baseline - bitmap.top,
                key: Some(key),
                bitmap,
            });
            return Ok(f64::from(room.width));
        }
        let units = size.pixels / f64::from(face.font().units_per_em());
        let mut pen = 0.0;
        for glyph in shaped {
            let (x, phase) = phase_of(left + (pen + f64::from(glyph.x_offset)) * units);
            let key = GlyphKey::new(face, glyph.glyph, &render, phase);
            let bitmap = glyphs.glyph(key, || {
                rasterizer(&mut size.rasterizers, *raster, face, &render)?
                    .render(glyph.glyph, phase)
            })?;
            let lift = (f64::from(glyph.y_offset) * units).round() as i32;
            placed.push(Placed {
                x: x + bitmap.left,
                y: baseline - bitmap.top - lift,
                key: Some(key),
                bitmap,
            });
            pen += f64::from(glyph.x_advance);
        }
        Ok(pen * units)
    }
}

impl Size {
    fn new(
        chain: &FontChain,
        spec: &FontSpec,
        raster: RasterKind,
        scale: f64,
    ) -> Result<Size, Error> {
        let primary = chain.primary();
        let pixels = spec.points * spec.dpi / 72.0 * scale;
        let render = chain
            .primary_match()
            .render_options(spec.antialias, spec.hint_style, pixels);
        let mut rasterizers = HashMap::new();
        let cell = cell_metrics(rasterizer(&mut rasterizers, raster, primary, &render)?)?;
        Ok(Size {
            scale,
            pixels,
            cell,
            strokes: strokes(primary, pixels, cell),
            rasterizers,
        })
    }
}

fn sized(
    size: &mut Option<Size>,
    scale: f64,
    new: impl FnOnce() -> Result<Size, Error>,
) -> Result<&mut Size, Error> {
    let current = match size.take() {
        Some(current) if current.scale == scale => current,
        old => match new() {
            Ok(current) => current,
            Err(error) => {
                *size = old;
                return Err(error);
            }
        },
    };
    Ok(size.insert(current))
}

fn emoji_chain(discovery: &Discovery, spec: &FontSpec) -> Option<FontChain> {
    let query = FontQuery {
        family: EMOJI_FAMILY.to_owned(),
        ..query(spec, FontStyle::Regular)
    };
    let found = discovery.best(&query).ok()?;
    let face = Face::load(&found.candidate.path, found.candidate.index).ok()?;
    Some(FontChain::new(query, face, found))
}

fn query(spec: &FontSpec, style: FontStyle) -> FontQuery {
    FontQuery {
        family: spec.family.clone(),
        weight: if matches!(style, FontStyle::Bold | FontStyle::BoldItalic) {
            spec.bold
        } else {
            spec.regular
        },
        slant: if matches!(style, FontStyle::Italic | FontStyle::BoldItalic) {
            Slant::Italic
        } else {
            Slant::Roman
        },
        points: spec.points,
        dpi: spec.dpi,
        hint_style: spec.hint_style,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RasterKey {
    path: PathBuf,
    index: u32,
    antialias: Antialias,
    hint_style: HintStyle,
    lcd_filter: LcdFilter,
    autohint: bool,
    bitmaps: bool,
}

impl RasterKey {
    fn new(face: &Face, render: &RenderOptions) -> RasterKey {
        RasterKey {
            path: face.path().to_owned(),
            index: face.index(),
            antialias: render.antialias,
            hint_style: render.hint_style,
            lcd_filter: render.lcd_filter,
            autohint: render.autohint,
            bitmaps: render.bitmaps,
        }
    }
}

fn rasterizer<'a>(
    rasterizers: &'a mut HashMap<RasterKey, Result<Raster, ErrorKind>>,
    kind: RasterKind,
    face: &Face,
    render: &RenderOptions,
) -> Result<&'a mut Raster, Error> {
    let key = RasterKey::new(face, render);
    remembered(rasterizers, key, || Raster::new(kind, face, render))
}

fn remembered<R>(
    made: &mut HashMap<RasterKey, Result<R, ErrorKind>>,
    key: RasterKey,
    make: impl FnOnce() -> Result<R, Error>,
) -> Result<&mut R, Error> {
    made.entry(key)
        .or_insert_with(|| make().map_err(|error| error.kind()))
        .as_mut()
        .map_err(|kind| (*kind).into())
}

fn phase_of(x: f64) -> (i32, u8) {
    let quarters = (x * 4.0).round() as i64;
    (quarters.div_euclid(4) as i32, quarters.rem_euclid(4) as u8)
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, path::Path};

    use rappel_text::{Format, errors::kind::FREETYPE_FAILED};

    use super::*;

    const ADWAITA_MONO: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../rappel-text/fixtures/fonts/AdwaitaMono-Regular.ttf"
    );

    // Exercises what Fonts keeps of a face that FreeType cannot set up.
    // Simulates a face that FreeType rejects, as it rejects a font with
    // bitmaps only at a size it lacks, asked for twice.
    #[test]
    fn tries_to_set_up_a_failing_face_once() {
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let mut made = HashMap::new();
        let tries = Cell::new(0);
        let failing = || -> Result<(), Error> {
            tries.set(tries.get() + 1);
            FREETYPE_FAILED.into()
        };
        // The first request tries to set the face up, and fails.
        let render = RenderOptions {
            pixels: 17.0,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        };
        let key = RasterKey::new(&face, &render);
        let first = remembered(&mut made, key.clone(), failing).unwrap_err();
        assert_eq!(first.kind(), FREETYPE_FAILED);
        // The second fails with the same kind without trying again.
        let second = remembered(&mut made, key, failing).unwrap_err();
        assert_eq!(second.kind(), FREETYPE_FAILED);
        assert_eq!(tries.get(), 1);
    }

    // Exercises the rasterizers that Fonts keeps per face and render
    // settings.
    // Simulates one font file that two chains match with other settings,
    // as when fontconfig's rules give the autohinter to a font in one of
    // them.
    #[test]
    fn sets_up_a_face_once_per_render_settings() {
        let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
        let mut made = HashMap::new();
        let tries = Cell::new(0);
        let making = || -> Result<(), Error> {
            tries.set(tries.get() + 1);
            Ok(())
        };
        let render = RenderOptions {
            pixels: 17.0,
            antialias: Antialias::Gray,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        };
        let autohinted = RenderOptions {
            autohint: true,
            ..render
        };
        // Each of the two settings sets the face up.
        remembered(&mut made, RasterKey::new(&face, &render), making).unwrap();
        remembered(&mut made, RasterKey::new(&face, &autohinted), making).unwrap();
        assert_eq!(tries.get(), 2);
        // The first settings again find the face set up.
        remembered(&mut made, RasterKey::new(&face, &render), making).unwrap();
        assert_eq!(tries.get(), 2);
    }

    // Exercises the glyphs that Fonts keeps across frames and scales, and
    // the keys it places them with.
    // Simulates a letter drawn in one frame, then on a monitor at scale 2,
    // then on the first monitor again, in the machine's monospace font;
    // skipped when fontconfig is missing.
    #[test]
    fn draws_a_glyph_again_from_the_cache() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts =
            Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap();
        let mut place = |scale| {
            let mut placed = Vec::new();
            fonts
                .place(scale, "a", FontStyle::Regular, (0.0, 20), &mut placed)
                .unwrap();
            placed.remove(0)
        };
        // Draw the letter at scale 1, then at scale 2.
        let first = place(1.0);
        let doubled = place(2.0);
        assert!(doubled.bitmap.width > first.bitmap.width);
        // Both carry a key, and the size makes the keys differ.
        assert!(first.key.is_some());
        assert_ne!(doubled.key, first.key);
        // Back at scale 1, the letter is the bitmap drawn first, under the
        // same key.
        let again = place(1.0);
        assert!(Rc::ptr_eq(&again.bitmap, &first.bitmap));
        assert_eq!(again.key, first.key);
    }

    // Exercises the advance of a placed text.
    // Simulates a letter and two letters of the machine's monospace font
    // at 13 pt, placed from a left that falls between two pixels; skipped
    // when fontconfig is missing.
    #[test]
    fn returns_how_far_a_text_advances() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts =
            Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap();
        let cell = fonts.cell(1.0).unwrap();
        let mut placed = Vec::new();
        let mut advance = |text| {
            fonts
                .place(1.0, text, FontStyle::Regular, (10.5, 20), &mut placed)
                .unwrap()
        };
        // A letter advances by about the width of a cell, which is its
        // advance rounded, and two letters by twice as much.
        let one = advance("a");
        assert!((one - f64::from(cell.width)).abs() < 1.0);
        assert_eq!(advance("ab"), 2.0 * one);
    }

    // Exercises emoji, drawn from the font that fontconfig gives for the
    // family emoji and fitted to the cells of their cluster.
    // Simulates a grinning face in two cells, a heart with VS16, a flag,
    // and a keycap in one cell, in the machine's monospace font;
    // skipped when fontconfig or a color font for emoji is missing.
    #[test]
    fn draws_emoji_in_color_inside_their_cells() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts =
            Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap();
        let cell = fonts.cell(1.0).unwrap();
        let baseline = 20 + cell.ascent as i32;
        let mut place = |text, cells| {
            let mut placed = Vec::new();
            let advance = fonts
                .place_in(
                    1.0,
                    (text, Joins::default()),
                    FontStyle::Regular,
                    (30.0, baseline),
                    cells,
                    &mut placed,
                )
                .unwrap();
            (placed, advance)
        };
        // The grinning face is one glyph, which tells whether the emoji
        // font draws in color.
        let (face, advance) = place("\u{1f600}", 2);
        assert_eq!(face.len(), 1);
        if face[0].bitmap.format != Format::Color {
            eprintln!("skipped: the font for emoji has no color");
            return;
        }
        // It lies inside its two cells, which it advances by.
        let inside = |placed: &Placed, cells: u32| {
            placed.x >= 30
                && placed.x + placed.bitmap.width as i32 <= 30 + (cell.width * cells) as i32
                && placed.y >= 20
                && placed.y + placed.bitmap.height as i32 <= 20 + cell.height as i32
        };
        assert!(inside(&face[0], 2));
        assert_eq!(advance, f64::from(2 * cell.width));
        // A heart, text by default, is an emoji with VS16.
        let (heart, _) = place("\u{2764}\u{fe0f}", 2);
        assert_eq!(heart.len(), 1);
        assert_eq!(heart[0].bitmap.format, Format::Color);
        // A flag is the one glyph that the font joins from its two
        // letters, not its first letter alone.
        let (flag, _) = place("\u{1f1e9}\u{1f1ea}", 2);
        let (letter, _) = place("\u{1f1e9}", 2);
        assert_eq!(flag.len(), 1);
        assert_ne!(flag[0].bitmap.data, letter[0].bitmap.data);
        // A keycap that keeps one cell shrinks into it.
        let (keycap, _) = place("1\u{fe0f}\u{20e3}", 1);
        assert_eq!(keycap.len(), 1);
        assert!(inside(&keycap[0], 1));
    }

    // Exercises the glyphs that rappel-text draws itself.
    // Simulates a vertical line of box drawing in a bold cell, which the
    // font of the machine could draw too, and the same line with an accent
    // combined with it; skipped when fontconfig is missing.
    #[test]
    fn places_drawn_glyphs_from_the_top_of_the_cell() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts =
            Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap();
        let cell = fonts.cell(1.0).unwrap();
        let mut place = |text| {
            let mut placed = Vec::new();
            let at = (30.0, 20 + cell.ascent as i32);
            let advance = fonts
                .place(1.0, text, FontStyle::Bold, at, &mut placed)
                .unwrap();
            (placed, advance)
        };
        // The line alone is drawn in code, from the top of its cell to its
        // bottom, under the key of the drawing.
        let (mut line, advance) = place("\u{2502}");
        let line = line.remove(0);
        assert_eq!(advance, f64::from(cell.width));
        assert_eq!(
            line.key,
            Some(GlyphKey::drawn('\u{2502}', cell.width, cell.height))
        );
        assert_eq!((line.y, line.bitmap.height), (20, cell.height));
        assert!((30..30 + cell.width as i32).contains(&line.x));
        assert_eq!(*line.bitmap, draw('\u{2502}', cell.width, cell.height));
        // With an accent, the cluster comes from the font, which shapes
        // the two together.
        let (accented, _) = place("\u{2502}\u{301}");
        assert!(!accented.is_empty());
        assert!(accented.iter().all(|glyph| glyph.key != line.key));
    }

    // Exercises the icons and drawn characters that Fonts gives the bar and
    // the list: each is drawn once a size and then kept, so a frame that
    // shows it again draws nothing.
    // Simulates two frames that both show the dots at the same step and
    // the plus of the bar, and one with the dots at the next step; skipped
    // when fontconfig is missing.
    #[test]
    fn keeps_the_icons_it_draws() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts = Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap();
        // The first frame draws the dots and the plus as rappel-text does.
        let dots = fonts.icon(Icon::Dots(1), 16).unwrap();
        let plus = fonts.drawn('\u{253c}', 16, 16).unwrap();
        assert_eq!(*dots, draw_icon(Icon::Dots(1), 16));
        assert_eq!(*plus, draw('\u{253c}', 16, 16));
        // The second frame gets the same bitmaps back.
        assert!(Rc::ptr_eq(&dots, &fonts.icon(Icon::Dots(1), 16).unwrap()));
        assert!(Rc::ptr_eq(&plus, &fonts.drawn('\u{253c}', 16, 16).unwrap()));
        // The next step and another size are drawn anew.
        let stepped = fonts.icon(Icon::Dots(2), 16).unwrap();
        assert_eq!(*stepped, draw_icon(Icon::Dots(2), 16));
        assert!(!Rc::ptr_eq(&dots, &fonts.icon(Icon::Dots(1), 32).unwrap()));
    }

    // Exercises the rasterizer that Fonts draws with.
    // Simulates rappel started once with FreeType and once with skrifa, each
    // drawing a letter of the machine's monospace font at 13 pt; skipped when
    // fontconfig is missing.
    #[cfg(feature = "freetype")]
    #[test]
    fn draws_with_the_rasterizer_it_is_given() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let place = |raster| {
            let mut fonts = Fonts::new(&FontSpec::new("monospace", 13.0), raster).unwrap();
            let mut placed = Vec::new();
            fonts
                .place(1.0, "a", FontStyle::Regular, (0.0, 20), &mut placed)
                .unwrap();
            placed.remove(0)
        };
        // Both draw the letter, each in its own way.
        let by_freetype = place(RasterKind::FreeType);
        let by_skrifa = place(RasterKind::Skrifa);
        assert!(by_freetype.bitmap.data.iter().any(|&value| value > 0));
        assert!(by_skrifa.bitmap.data.iter().any(|&value| value > 0));
        assert_ne!(by_freetype.bitmap, by_skrifa.bitmap);
    }
}
