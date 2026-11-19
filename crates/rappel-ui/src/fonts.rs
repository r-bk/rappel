use std::{
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

use rappel_text::{
    Antialias, Bitmap, CellMetrics, Discovery, Error, Face, FontChain, FontQuery, GlyphCache,
    GlyphKey, HintStyle, Match, Raster, RasterKind, Rasterizer, RenderOptions, Shaper, Slant,
    Strokes, Weight, cell_metrics, draw, errors::ErrorKind, is_drawn, strokes,
};

const DPI: f64 = 96.0;
const GLYPH_CACHE_BYTES: usize = 32 << 20;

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
    spec: FontSpec,
    found: Match,
    raster: RasterKind,
    size: Option<Size>,
    shaper: Shaper,
    glyphs: GlyphCache,
}

struct Size {
    scale: f64,
    pixels: f64,
    render: RenderOptions,
    cell: CellMetrics,
    strokes: Strokes,
    rasterizers: HashMap<(PathBuf, u32), Result<Raster, ErrorKind>>,
}

impl Fonts {
    pub fn new(spec: &FontSpec, raster: RasterKind) -> Result<Fonts, Error> {
        let discovery = Discovery::new()?;
        let chain = |style| -> Result<(FontChain, Match), Error> {
            let query = query(spec, style);
            let found = discovery.best(&query)?;
            let face = Face::load(&found.candidate.path, found.candidate.index)?;
            Ok((FontChain::new(query, face), found))
        };
        let (regular, found) = chain(FontStyle::Regular)?;
        let chains = [
            regular,
            chain(FontStyle::Bold)?.0,
            chain(FontStyle::Italic)?.0,
            chain(FontStyle::BoldItalic)?.0,
        ];
        Ok(Fonts {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            discovery,
            chains,
            spec: spec.clone(),
            found,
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

    fn size(&mut self, scale: f64) -> Result<&mut Size, Error> {
        let Fonts {
            chains,
            spec,
            found,
            raster,
            size,
            ..
        } = self;
        sized(size, scale, || {
            Size::new(chains[0].primary(), spec, found, *raster, scale)
        })
    }

    pub fn place(
        &mut self,
        scale: f64,
        text: &str,
        style: FontStyle,
        (left, baseline): (f64, i32),
        placed: &mut Vec<Placed>,
    ) -> Result<f64, Error> {
        let Some(first) = text.chars().next() else {
            return Ok(0.0);
        };
        let Fonts {
            discovery,
            chains,
            spec,
            found,
            raster,
            size,
            shaper,
            glyphs,
            ..
        } = self;
        let size = sized(size, scale, || {
            Size::new(chains[0].primary(), spec, found, *raster, scale)
        })?;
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
        let face = chains[style as usize].face_for(discovery, first);
        let units = size.pixels / f64::from(face.font().units_per_em());
        let mut pen = 0.0;
        for glyph in shaper.shape(face, text)? {
            let (x, phase) = phase_of(left + (pen + f64::from(glyph.x_offset)) * units);
            let key = GlyphKey::new(face, glyph.glyph, &size.render, phase);
            let bitmap = glyphs.glyph(key, || {
                rasterizer(&mut size.rasterizers, *raster, face, &size.render)?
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
        primary: &Face,
        spec: &FontSpec,
        found: &Match,
        raster: RasterKind,
        scale: f64,
    ) -> Result<Size, Error> {
        let pixels = spec.points * spec.dpi / 72.0 * scale;
        let render = found.render_options(spec.antialias, spec.hint_style, pixels);
        let mut rasterizers = HashMap::new();
        let cell = cell_metrics(rasterizer(&mut rasterizers, raster, primary, &render)?)?;
        Ok(Size {
            scale,
            pixels,
            render,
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

fn rasterizer<'a>(
    rasterizers: &'a mut HashMap<(PathBuf, u32), Result<Raster, ErrorKind>>,
    kind: RasterKind,
    face: &Face,
    render: &RenderOptions,
) -> Result<&'a mut Raster, Error> {
    remembered(rasterizers, face, || Raster::new(kind, face, render))
}

fn remembered<'a, R>(
    made: &'a mut HashMap<(PathBuf, u32), Result<R, ErrorKind>>,
    face: &Face,
    make: impl FnOnce() -> Result<R, Error>,
) -> Result<&'a mut R, Error> {
    made.entry((face.path().to_owned(), face.index()))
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

    use rappel_text::errors::kind::FREETYPE_FAILED;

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
        let first = remembered(&mut made, &face, failing).unwrap_err();
        assert_eq!(first.kind(), FREETYPE_FAILED);
        // The second fails with the same kind without trying again.
        let second = remembered(&mut made, &face, failing).unwrap_err();
        assert_eq!(second.kind(), FREETYPE_FAILED);
        assert_eq!(tries.get(), 1);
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
