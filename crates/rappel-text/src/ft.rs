use std::{borrow::Borrow, sync::Arc};

use freetype::{Library, Matrix, RenderMode, Vector, bitmap::PixelMode, face::LoadFlag};

use crate::{
    Error, Face, HintStyle, LcdFilter,
    errors::kind::*,
    raster::{Antialias, Bitmap, Extents, Format, PHASES, Rasterizer, RenderOptions},
};

const IDENTITY: Matrix = Matrix {
    xx: 0x10000,
    xy: 0,
    yx: 0,
    yy: 0x10000,
};

struct FontBytes(Arc<Vec<u8>>);

impl Borrow<[u8]> for FontBytes {
    fn borrow(&self) -> &[u8] {
        &self.0
    }
}

pub struct FreeType {
    face: Face,
    pixels: f64,
    ft_face: freetype::Face<FontBytes>,
    load_flags: LoadFlag,
    render_mode: RenderMode,
    format: Format,
    extents: Extents,
}

impl FreeType {
    pub fn new(face: &Face, options: &RenderOptions) -> Result<Self, Error> {
        let library = Library::init().map_err(setup_failed)?;
        if options.antialias == Antialias::Subpixel {
            let _ = library.set_lcd_filter(lcd_filter(options.lcd_filter));
        }
        let index = isize::try_from(face.index()).map_err(|_| NO_FACE)?;
        let ft_face = library
            .new_memory_face2(FontBytes(face.bytes().clone()), index)
            .map_err(setup_failed)?;
        let size = (options.pixels * 64.0).round() as isize;
        ft_face
            .set_char_size(size, size, 0, 0)
            .map_err(setup_failed)?;
        let metrics = ft_face.size_metrics().ok_or(NO_SIZE)?;
        let extents = Extents {
            ascent: metrics.ascender as f64 / 64.0,
            descent: -metrics.descender as f64 / 64.0,
        };
        let (render_mode, format) = match options.antialias {
            Antialias::None => (RenderMode::Mono, Format::Gray),
            Antialias::Gray => (RenderMode::Normal, Format::Gray),
            Antialias::Subpixel => (RenderMode::Lcd, Format::Lcd),
        };
        Ok(FreeType {
            face: face.clone(),
            pixels: options.pixels,
            ft_face,
            load_flags: load_flags(options),
            render_mode,
            format,
            extents,
        })
    }

    fn load(&mut self, glyph: u32, x_phase: u8) -> Result<(), Error> {
        let mut matrix = IDENTITY;
        let mut delta = Vector {
            x: 64 * i64::from(x_phase.min(PHASES - 1)) / i64::from(PHASES),
            y: 0,
        };
        self.ft_face.set_transform(&mut matrix, &mut delta);
        self.ft_face
            .load_glyph(glyph, self.load_flags)
            .map_err(|error| glyph_failed(error, glyph))?;
        Ok(())
    }
}

impl Rasterizer for FreeType {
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
        self.load(glyph, 0)?;
        Ok(self.ft_face.glyph().metrics().horiAdvance as f64 / 64.0)
    }

    fn render(&mut self, glyph: u32, x_phase: u8) -> Result<Bitmap, Error> {
        self.load(glyph, x_phase)?;
        let slot = self.ft_face.glyph();
        slot.render_glyph(self.render_mode)
            .map_err(|error| glyph_failed(error, glyph))?;
        copy_bitmap(
            &slot.bitmap(),
            slot.bitmap_left(),
            slot.bitmap_top(),
            self.format,
            glyph,
        )
    }
}

fn setup_failed(error: freetype::Error) -> Error {
    tracing::warn!(%error, "FreeType failed to set up a face");
    FREETYPE_FAILED.into()
}

fn glyph_failed(error: freetype::Error, glyph: u32) -> Error {
    tracing::trace!(%error, glyph, "FreeType failed on a glyph");
    FREETYPE_FAILED.into()
}

fn load_flags(options: &RenderOptions) -> LoadFlag {
    let target = match (options.hint_style, options.antialias) {
        (HintStyle::None, _) => LoadFlag::NO_HINTING | LoadFlag::NO_BITMAP,
        (_, Antialias::None) => LoadFlag::TARGET_MONO,
        (HintStyle::Slight, _) => LoadFlag::TARGET_LIGHT,
        (HintStyle::Medium, _) | (HintStyle::Full, Antialias::Gray) => LoadFlag::TARGET_NORMAL,
        (HintStyle::Full, Antialias::Subpixel) => LoadFlag::TARGET_LCD,
    };
    let mono = match options.antialias {
        Antialias::None => LoadFlag::MONOCHROME,
        Antialias::Gray | Antialias::Subpixel => LoadFlag::empty(),
    };
    target | mono | LoadFlag::IGNORE_GLOBAL_ADVANCE_WITH
}

fn lcd_filter(filter: LcdFilter) -> freetype::LcdFilter {
    match filter {
        LcdFilter::None => freetype::LcdFilter::LcdFilterNone,
        LcdFilter::Default => freetype::LcdFilter::LcdFilterDefault,
        LcdFilter::Light => freetype::LcdFilter::LcdFilterLight,
        LcdFilter::Legacy => freetype::LcdFilter::LcdFilterLegacy,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Mono,
    Gray,
    Lcd,
}

fn pixel(source: Source, row: &[u8], x: usize) -> [u8; 3] {
    match source {
        Source::Mono => {
            let on = row
                .get(x / 8)
                .is_some_and(|byte| byte & (0x80 >> (x % 8)) != 0);
            if on { [255; 3] } else { [0; 3] }
        }
        Source::Gray => [row.get(x).copied().unwrap_or(0); 3],
        Source::Lcd => {
            let at = |i: usize| row.get(3 * x + i).copied().unwrap_or(0);
            [at(0), at(1), at(2)]
        }
    }
}

fn copy_bitmap(
    bitmap: &freetype::Bitmap,
    left: i32,
    top: i32,
    format: Format,
    glyph: u32,
) -> Result<Bitmap, Error> {
    let source = match bitmap
        .pixel_mode()
        .map_err(|error| glyph_failed(error, glyph))?
    {
        PixelMode::Mono => Source::Mono,
        PixelMode::Gray => Source::Gray,
        PixelMode::Lcd => Source::Lcd,
        _ => return UNSUPPORTED_BITMAP.into(),
    };
    let rows = usize::try_from(bitmap.rows()).unwrap_or(0);
    let raw_width = usize::try_from(bitmap.width()).unwrap_or(0);
    let (width, row_bytes) = match source {
        Source::Mono => (raw_width, raw_width.div_ceil(8)),
        Source::Gray => (raw_width, raw_width),
        Source::Lcd => (raw_width / 3, raw_width / 3 * 3),
    };
    let stride = bitmap.pitch().unsigned_abs() as usize;
    let buffer = bitmap.buffer();
    let mut data = Vec::with_capacity(rows * width * format.bytes_per_pixel());
    for y in 0..rows {
        let line = if bitmap.pitch() >= 0 { y } else { rows - 1 - y };
        let start = line * stride;
        let row = buffer
            .get(start..start + row_bytes)
            .ok_or(UNSUPPORTED_BITMAP)?;
        for x in 0..width {
            let rgb = pixel(source, row, x);
            match format {
                Format::Gray => data
                    .push(((u16::from(rgb[0]) + u16::from(rgb[1]) + u16::from(rgb[2])) / 3) as u8),
                Format::Lcd => data.extend_from_slice(&rgb),
            }
        }
    }
    Ok(Bitmap {
        format,
        width: u32::try_from(width).unwrap_or(0),
        height: u32::try_from(rows).unwrap_or(0),
        left,
        top,
        data,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(hint_style: HintStyle, antialias: Antialias) -> RenderOptions {
        RenderOptions {
            pixels: 17.0,
            antialias,
            hint_style,
            lcd_filter: LcdFilter::Default,
        }
    }

    // Exercises the load flags for every hint style and antialiasing mode.
    // Simulates cairo's _cairo_ft_options_merge, which the desktop's
    // terminals go through.
    #[test]
    fn loads_glyphs_as_cairo_does() {
        let common = LoadFlag::IGNORE_GLOBAL_ADVANCE_WITH;
        let none = LoadFlag::NO_HINTING | LoadFlag::NO_BITMAP | common;
        let mono = LoadFlag::TARGET_MONO | LoadFlag::MONOCHROME | common;
        // Each row: hint style, antialiasing, expected flags.
        for (style, antialias, expected) in [
            (
                HintStyle::None,
                Antialias::None,
                none | LoadFlag::MONOCHROME,
            ),
            (HintStyle::None, Antialias::Gray, none),
            (HintStyle::None, Antialias::Subpixel, none),
            (HintStyle::Slight, Antialias::None, mono),
            (HintStyle::Medium, Antialias::None, mono),
            (HintStyle::Full, Antialias::None, mono),
            (
                HintStyle::Slight,
                Antialias::Gray,
                LoadFlag::TARGET_LIGHT | common,
            ),
            (
                HintStyle::Slight,
                Antialias::Subpixel,
                LoadFlag::TARGET_LIGHT | common,
            ),
            (
                HintStyle::Medium,
                Antialias::Gray,
                LoadFlag::TARGET_NORMAL | common,
            ),
            (
                HintStyle::Medium,
                Antialias::Subpixel,
                LoadFlag::TARGET_NORMAL | common,
            ),
            (
                HintStyle::Full,
                Antialias::Gray,
                LoadFlag::TARGET_NORMAL | common,
            ),
            (
                HintStyle::Full,
                Antialias::Subpixel,
                LoadFlag::TARGET_LCD | common,
            ),
        ] {
            assert_eq!(
                load_flags(&options(style, antialias)),
                expected,
                "{style:?} {antialias:?}"
            );
        }
    }

    // Exercises reading pixels from the three bitmap formats FreeType gives.
    // Simulates a one-bit embedded bitmap row, a grayscale row and a
    // subpixel row.
    #[test]
    fn reads_mono_gray_and_lcd_pixels() {
        // A one-bit row: pixels 0 and 9 on, the rest off.
        let mono = [0b1000_0000, 0b0100_0000];
        assert_eq!(pixel(Source::Mono, &mono, 0), [255; 3]);
        assert_eq!(pixel(Source::Mono, &mono, 1), [0; 3]);
        assert_eq!(pixel(Source::Mono, &mono, 9), [255; 3]);
        // A pixel past the row reads as empty.
        assert_eq!(pixel(Source::Mono, &mono, 16), [0; 3]);
        // A grayscale pixel fills all three subpixels.
        assert_eq!(pixel(Source::Gray, &[7, 9], 1), [9; 3]);
        // A subpixel pixel keeps its three values in order.
        assert_eq!(pixel(Source::Lcd, &[1, 2, 3, 4, 5, 6], 1), [4, 5, 6]);
    }
}
