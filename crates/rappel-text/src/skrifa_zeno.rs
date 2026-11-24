use skrifa::{DrawMemory, GlyphId, HintOptions, OutlineSource, PathSink, RasterTarget, ScalerFont};
use zeno::{Command, Mask};

use crate::{
    Error, Face, HintStyle, LcdFilter, color, colr,
    errors::kind::*,
    raster::{Antialias, Bitmap, Extents, Format, PHASES, Rasterizer, RenderOptions, Room},
};

const SUBPIXELS: i32 = 3;
const LIMIT: f32 = 8192.0;
const MAX_AREA: f32 = 16_777_216.0;
const HALF: u8 = 127;

pub struct Skrifa {
    face: Face,
    pixels: f64,
    scaler: ScalerFont,
    antialias: Antialias,
    weights: [u32; 5],
    extents: Extents,
    outlines: bool,
    color: bool,
}

impl Skrifa {
    pub fn new(face: &Face, options: &RenderOptions) -> Result<Self, Error> {
        let weights = match options.lcd_filter {
            LcdFilter::None => [0x00, 0x00, 0x100, 0x00, 0x00],
            LcdFilter::Default | LcdFilter::Legacy => [0x08, 0x4d, 0x56, 0x4d, 0x08],
            LcdFilter::Light => [0x00, 0x55, 0x56, 0x55, 0x00],
        };
        let ppem = (options.pixels * 64.0).round() / 64.0;
        let extents = extents(face, ppem);
        let ppem = ppem as f32;
        let font = face.font().clone();
        let postscript = matches!(
            ScalerFont::unhinted(font.clone(), Some(ppem)).outline_source(),
            Some(OutlineSource::Cff | OutlineSource::Cff2 | OutlineSource::Type1)
        );
        let scaler = match hinting(options, postscript) {
            Some(hinting) => ScalerFont::hinted(font, ppem, hinting),
            None => ScalerFont::unhinted(font, Some(ppem)),
        };
        let outlines = scaler.outline_source().is_some();
        let color = options.bitmaps && face.has_color_bitmaps();
        if !outlines && !color {
            tracing::warn!(path = %face.path().display(), "skrifa finds no outlines in a face");
            return NO_OUTLINES.into();
        }
        Ok(Skrifa {
            face: face.clone(),
            pixels: options.pixels,
            scaler,
            antialias: options.antialias,
            weights,
            extents,
            outlines,
            color,
        })
    }

    fn colored(&self, glyph: u32, room: Option<Room>) -> Option<Result<Bitmap, Error>> {
        if let Some(painted) = colr::render(&self.face, glyph, self.pixels, room) {
            return Some(painted);
        }
        if !self.color {
            return None;
        }
        let font = self.face.font();
        let strikes = font.bitmap_strikes();
        let bitmap = strikes.select_bitmap(GlyphId::new(glyph), Some(self.pixels as f32))?;
        color::is_color(&bitmap)
            .then(|| color::render(&bitmap, font.units_per_em(), self.pixels, room))
    }

    fn draw(&self, glyph: u32, scale: [f32; 2], x_shift: f32) -> Result<(Outline, f64), Error> {
        let glyph_id = GlyphId::new(glyph);
        let outline = self.scaler.outline(glyph_id).ok_or(NO_GLYPH)?;
        let mut sink = Outline::new(scale, x_shift);
        let metrics = outline
            .draw(DrawMemory::Scratch, &mut sink)
            .map_err(|error| {
                tracing::trace!(%error, glyph, "skrifa failed to draw a glyph");
                SCALE_FAILED
            })?;
        let advance = metrics
            .h_advance
            .unwrap_or_else(|| self.scaler.linear_glyph_metrics().h_advance(glyph_id));
        if !sink.drawable() {
            tracing::trace!(glyph, "glyph outline too large to draw");
            return BAD_OUTLINE.into();
        }
        Ok((sink, f64::from(advance)))
    }
}

impl Rasterizer for Skrifa {
    fn face(&self) -> &Face {
        &self.face
    }

    fn pixels(&self) -> f64 {
        self.pixels
    }

    fn extents(&self) -> Extents {
        self.extents
    }

    fn advance(&mut self, glyph: u32) -> Result<f64, Error> {
        if !self.outlines {
            let metrics = self.scaler.linear_glyph_metrics();
            return Ok(f64::from(metrics.h_advance(GlyphId::new(glyph))));
        }
        Ok(self.draw(glyph, [1.0, 1.0], 0.0)?.1)
    }

    fn render(&mut self, glyph: u32, x_phase: u8) -> Result<Bitmap, Error> {
        if let Some(bitmap) = self.colored(glyph, None) {
            return bitmap;
        }
        let shift = f32::from(x_phase.min(PHASES - 1)) / f32::from(PHASES);
        match self.antialias {
            Antialias::None | Antialias::Gray => {
                let (outline, _) = self.draw(glyph, [1.0, 1.0], shift)?;
                if outline.commands.is_empty() {
                    return Ok(Bitmap::empty(Format::Gray));
                }
                let (mut data, placement) = Mask::new(&outline.commands[..]).render();
                if self.antialias == Antialias::None {
                    for value in &mut data {
                        *value = if *value >= HALF { u8::MAX } else { 0 };
                    }
                }
                Ok(Bitmap {
                    format: Format::Gray,
                    width: placement.width,
                    height: placement.height,
                    left: placement.left,
                    top: -placement.top,
                    data,
                })
            }
            Antialias::Subpixel(order) => {
                let thirds = SUBPIXELS as f32;
                let (scale, shift) = if order.vertical() {
                    ([1.0, thirds], shift)
                } else {
                    ([thirds, 1.0], shift * thirds)
                };
                let (outline, _) = self.draw(glyph, scale, shift)?;
                if outline.commands.is_empty() {
                    return Ok(Bitmap::empty(Format::Lcd));
                }
                let (data, placement) = Mask::new(&outline.commands[..]).render();
                let mut bitmap = if order.vertical() {
                    filter_lcd_vertically(&data, placement, &self.weights)
                } else {
                    filter_lcd(&data, placement, &self.weights)
                };
                if order.blue_first() {
                    for pixel in bitmap.data.as_chunks_mut::<3>().0 {
                        pixel.swap(0, 2);
                    }
                }
                Ok(bitmap)
            }
        }
    }

    fn render_within(&mut self, glyph: u32, x_phase: u8, room: Room) -> Result<Bitmap, Error> {
        match self.colored(glyph, Some(room)) {
            Some(bitmap) => bitmap,
            None => self.render(glyph, x_phase),
        }
    }
}

fn hinting(options: &RenderOptions, postscript: bool) -> Option<HintOptions> {
    let target = match (options.hint_style, options.antialias) {
        (HintStyle::None, _) => return None,
        (_, Antialias::None) => RasterTarget::Mono,
        (HintStyle::Slight, _) if postscript && !options.autohint => {
            return Some(HintOptions::interpreter().with_target(RasterTarget::Light));
        }
        (HintStyle::Slight, _) => {
            return Some(HintOptions::auto().with_target(RasterTarget::Light));
        }
        (HintStyle::Medium, _) | (HintStyle::Full, Antialias::Gray) => RasterTarget::Normal,
        (HintStyle::Full, Antialias::Subpixel(order)) if order.vertical() => {
            RasterTarget::VerticalLcd
        }
        (HintStyle::Full, Antialias::Subpixel(_)) => RasterTarget::Lcd,
    };
    let hinting = if options.autohint {
        HintOptions::auto()
    } else {
        HintOptions::auto_fallback()
    };
    Some(hinting.with_target(target))
}

struct Outline {
    commands: Vec<Command>,
    scale: [f32; 2],
    x_shift: f32,
    finite: bool,
    min: [f32; 2],
    max: [f32; 2],
}

impl Outline {
    fn new(scale: [f32; 2], x_shift: f32) -> Self {
        Outline {
            commands: Vec::new(),
            scale,
            x_shift,
            finite: true,
            min: [f32::MAX; 2],
            max: [f32::MIN; 2],
        }
    }

    fn point(&mut self, x: f32, y: f32) -> [f32; 2] {
        let p = [x * self.scale[0] + self.x_shift, -y * self.scale[1]];
        if !p.iter().all(|v| v.is_finite() && v.abs() <= LIMIT) {
            self.finite = false;
            return [0.0, 0.0];
        }
        self.min = [self.min[0].min(p[0]), self.min[1].min(p[1])];
        self.max = [self.max[0].max(p[0]), self.max[1].max(p[1])];
        p
    }

    fn drawable(&self) -> bool {
        if !self.finite {
            return false;
        }
        if self.commands.is_empty() {
            return true;
        }
        let width = self.max[0] - self.min[0] + 2.0;
        let height = self.max[1] - self.min[1] + 2.0;
        width * height <= MAX_AREA
    }
}

impl PathSink for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.point(x, y);
        self.commands.push(Command::MoveTo(p.into()));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.point(x, y);
        self.commands.push(Command::LineTo(p.into()));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let c = self.point(cx0, cy0);
        let p = self.point(x, y);
        self.commands.push(Command::QuadTo(c.into(), p.into()));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let c0 = self.point(cx0, cy0);
        let c1 = self.point(cx1, cy1);
        let p = self.point(x, y);
        self.commands
            .push(Command::CurveTo(c0.into(), c1.into(), p.into()));
    }

    fn close(&mut self) {
        self.commands.push(Command::Close);
    }
}

fn extents(face: &Face, ppem: f64) -> Extents {
    let metrics = face.font().metrics();
    let scale = ppem / f64::from(metrics.units_per_em);
    match metrics.h_line() {
        Some(line) => Extents {
            ascent: (line.ascender.to_f64() * scale).ceil(),
            descent: -(line.descender.to_f64() * scale).floor(),
        },
        None => Extents {
            ascent: 0.0,
            descent: 0.0,
        },
    }
}

fn filter_lcd(data: &[u8], placement: zeno::Placement, weights: &[u32; 5]) -> Bitmap {
    if placement.width == 0 || placement.height == 0 {
        return Bitmap::empty(Format::Lcd);
    }
    let spread = (weights.len() / 2) as i32;
    let left = placement.left - spread;
    let right = placement.left + placement.width as i32 + spread;
    let start = left.div_euclid(SUBPIXELS) * SUBPIXELS;
    let end = (right + SUBPIXELS - 1).div_euclid(SUBPIXELS) * SUBPIXELS;
    let row_len = (end - start) as usize;
    let input_at = (placement.left - start) as usize;
    let width = placement.width as usize;
    let mut out = Vec::with_capacity(row_len * placement.height as usize);
    let mut row = vec![0u32; row_len];
    for source in data.chunks_exact(width).take(placement.height as usize) {
        row.fill(0);
        for (slot, &v) in row.iter_mut().skip(input_at).zip(source) {
            *slot = u32::from(v);
        }
        for s in 0..row_len {
            let mut sum = 0;
            for (k, w) in weights.iter().enumerate() {
                let at = s as i64 + k as i64 - i64::from(spread);
                if let Some(&v) = usize::try_from(at).ok().and_then(|at| row.get(at)) {
                    sum += w * v;
                }
            }
            out.push((sum >> 8).min(255) as u8);
        }
    }
    Bitmap {
        format: Format::Lcd,
        width: (row_len / SUBPIXELS as usize) as u32,
        height: placement.height,
        left: start / SUBPIXELS,
        top: -placement.top,
        data: out,
    }
}

fn filter_lcd_vertically(data: &[u8], placement: zeno::Placement, weights: &[u32; 5]) -> Bitmap {
    if placement.width == 0 || placement.height == 0 {
        return Bitmap::empty(Format::Lcd);
    }
    let (width, height) = (placement.width as usize, placement.height as usize);
    let mut turned = vec![0; width * height];
    for (y, row) in data.chunks_exact(width).take(height).enumerate() {
        for (x, &v) in row.iter().enumerate() {
            turned[x * height + y] = v;
        }
    }
    let turned_placement = zeno::Placement {
        left: placement.top,
        top: placement.left,
        width: placement.height,
        height: placement.width,
    };
    let across = filter_lcd(&turned, turned_placement, weights);
    let (columns, rows) = (across.height as usize, across.width as usize);
    let mut out = vec![0; across.data.len()];
    for (x, line) in across.data.chunks_exact(3 * rows).enumerate() {
        for (y, pixel) in line.as_chunks::<3>().0.iter().enumerate() {
            let at = 3 * (y * columns + x);
            out[at..at + 3].copy_from_slice(pixel);
        }
    }
    Bitmap {
        format: Format::Lcd,
        width: across.height,
        height: across.width,
        left: placement.left,
        top: -across.left,
        data: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SubpixelOrder;

    fn options(hint_style: HintStyle, antialias: Antialias, autohint: bool) -> RenderOptions {
        RenderOptions {
            pixels: 17.0,
            antialias,
            hint_style,
            lcd_filter: LcdFilter::Default,
            autohint,
            bitmaps: true,
        }
    }

    // Exercises the hinting for every hint style and antialiasing mode.
    // Simulates cairo's _cairo_ft_options_merge, which picks FreeType's load
    // target, for a TrueType font and for a PostScript one.
    #[test]
    fn hints_as_cairo_loads() {
        let interpreter = |target| Some(HintOptions::interpreter().with_target(target));
        let auto = |target| Some(HintOptions::auto().with_target(target));
        let fallback = |target| Some(HintOptions::auto_fallback().with_target(target));
        let rgb = Antialias::Subpixel(SubpixelOrder::Rgb);
        let vbgr = Antialias::Subpixel(SubpixelOrder::Vbgr);
        // Each row: hint style, antialiasing, the hinting of a TrueType font.
        for (style, antialias, expected) in [
            (HintStyle::None, Antialias::None, None),
            (HintStyle::None, rgb, None),
            (
                HintStyle::Slight,
                Antialias::None,
                fallback(RasterTarget::Mono),
            ),
            (
                HintStyle::Medium,
                Antialias::None,
                fallback(RasterTarget::Mono),
            ),
            (
                HintStyle::Full,
                Antialias::None,
                fallback(RasterTarget::Mono),
            ),
            (
                HintStyle::Slight,
                Antialias::Gray,
                auto(RasterTarget::Light),
            ),
            (HintStyle::Slight, vbgr, auto(RasterTarget::Light)),
            (
                HintStyle::Medium,
                Antialias::Gray,
                fallback(RasterTarget::Normal),
            ),
            (HintStyle::Medium, rgb, fallback(RasterTarget::Normal)),
            (HintStyle::Medium, vbgr, fallback(RasterTarget::Normal)),
            (
                HintStyle::Full,
                Antialias::Gray,
                fallback(RasterTarget::Normal),
            ),
            (HintStyle::Full, rgb, fallback(RasterTarget::Lcd)),
            (HintStyle::Full, vbgr, fallback(RasterTarget::VerticalLcd)),
        ] {
            assert_eq!(
                hinting(&options(style, antialias, false), false),
                expected,
                "{style:?} {antialias:?}"
            );
        }
        // A PostScript font runs its own hints for slight hinting, and
        // otherwise hints as a TrueType font does.
        assert_eq!(
            hinting(&options(HintStyle::Slight, rgb, false), true),
            interpreter(RasterTarget::Light)
        );
        assert_eq!(
            hinting(&options(HintStyle::Slight, Antialias::None, false), true),
            fallback(RasterTarget::Mono)
        );
        assert_eq!(
            hinting(&options(HintStyle::Full, rgb, false), true),
            fallback(RasterTarget::Lcd)
        );
        // A font that fontconfig gives autohint takes the autohinter, also
        // where it would run its own hints, as FreeType's
        // FT_LOAD_FORCE_AUTOHINT does; without hinting it stays unhinted.
        assert_eq!(
            hinting(&options(HintStyle::Slight, rgb, true), true),
            auto(RasterTarget::Light)
        );
        assert_eq!(
            hinting(&options(HintStyle::Full, rgb, true), false),
            auto(RasterTarget::Lcd)
        );
        assert_eq!(
            hinting(&options(HintStyle::Medium, Antialias::None, true), false),
            auto(RasterTarget::Mono)
        );
        assert_eq!(hinting(&options(HintStyle::None, rgb, true), false), None);
    }

    // Exercises the guard in front of zeno.
    // Simulates outlines that a crafted font or runaway hinting produces:
    // a point beyond the coordinate limit, a box too large to allocate, and
    // a coordinate that is not a number.
    #[test]
    fn refuses_outlines_too_large_to_draw() {
        // A small outline is drawable.
        let mut small = Outline::new([1.0, 1.0], 0.0);
        small.move_to(0.0, 0.0);
        small.line_to(10.0, 10.0);
        assert!(small.drawable());
        // A point past the limit is not.
        let mut far = Outline::new([1.0, 1.0], 0.0);
        far.move_to(0.0, 0.0);
        far.line_to(LIMIT + 1.0, 0.0);
        assert!(!far.drawable());
        // A box within the limit but too large in area is not.
        let mut wide = Outline::new([1.0, 1.0], 0.0);
        wide.move_to(-LIMIT, -LIMIT);
        wide.line_to(LIMIT, LIMIT);
        assert!(!wide.drawable());
        // A coordinate that is not a number is not.
        let mut nan = Outline::new([1.0, 1.0], 0.0);
        nan.move_to(f32::NAN, 0.0);
        assert!(!nan.drawable());
    }

    // Exercises the LCD filter weights.
    // Simulates one fully covered subpixel, which each filter spreads
    // differently but keeps at the same total.
    #[test]
    fn filters_one_subpixel_as_freetype_does() {
        let placement = zeno::Placement {
            left: 0,
            top: 0,
            width: 1,
            height: 1,
        };
        // No filter keeps the subpixel as it is.
        let none = filter_lcd(&[255], placement, &[0, 0, 0x100, 0, 0]);
        assert_eq!(none.data.iter().map(|&v| u32::from(v)).sum::<u32>(), 255);
        // The default filter spreads it over five subpixels.
        let default = filter_lcd(&[255], placement, &[0x08, 0x4d, 0x56, 0x4d, 0x08]);
        assert_eq!(default.data.iter().filter(|&&v| v > 0).count(), 5);
        // The light filter spreads it over three.
        let light = filter_lcd(&[255], placement, &[0x00, 0x55, 0x56, 0x55, 0x00]);
        assert_eq!(light.data.iter().filter(|&&v| v > 0).count(), 3);
    }

    // Exercises the LCD filter of the vertical subpixel orders.
    // Simulates one covered subpixel in each of the three rows of a pixel,
    // as a horizontal edge in each third of it gives, without a filter.
    #[test]
    fn takes_vertical_subpixels_from_the_top_down() {
        for (top, expected) in [(0, [255, 0, 0]), (1, [0, 255, 0]), (2, [0, 0, 255])] {
            let placement = zeno::Placement {
                left: 4,
                top,
                width: 1,
                height: 1,
            };
            let bitmap = filter_lcd_vertically(&[255], placement, &[0, 0, 0x100, 0, 0]);
            // One column, at the column of the subpixel.
            assert_eq!((bitmap.width, bitmap.left), (1, 4));
            assert_eq!(bitmap.data.len(), 3 * bitmap.height as usize);
            // The pixel row on the baseline holds the subpixel in the channel
            // of its third, and every other value is empty.
            let row = bitmap.top as usize;
            assert_eq!(bitmap.data[3 * row..3 * row + 3], expected, "{top}");
            assert_eq!(bitmap.data.iter().map(|&v| u32::from(v)).sum::<u32>(), 255);
        }
        // A subpixel in the next pixel row lands one row lower.
        let placement = zeno::Placement {
            left: 0,
            top: 3,
            width: 1,
            height: 1,
        };
        let bitmap = filter_lcd_vertically(&[255], placement, &[0, 0, 0x100, 0, 0]);
        let row = (bitmap.top + 1) as usize;
        assert_eq!(bitmap.data[3 * row..3 * row + 3], [255, 0, 0]);
    }
}
