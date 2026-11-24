use std::{borrow::Borrow, sync::Arc};

use freetype::{Library, Matrix, RenderMode, Vector, bitmap::PixelMode, face::LoadFlag};

use crate::{
    Error, Face, HintStyle, LcdFilter,
    color::{self, Strike},
    colr,
    errors::kind::*,
    raster::{Antialias, Bitmap, Extents, Format, PHASES, Rasterizer, RenderOptions, Room},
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
    blue_first: bool,
    extents: Extents,
    strike_scale: Option<f64>,
}

impl FreeType {
    pub fn new(face: &Face, options: &RenderOptions) -> Result<Self, Error> {
        let library = Library::init().map_err(setup_failed)?;
        if let Antialias::Subpixel(_) = options.antialias {
            let _ = library.set_lcd_filter(lcd_filter(options.lcd_filter));
        }
        let index = isize::try_from(face.index()).map_err(|_| NO_FACE)?;
        let ft_face = library
            .new_memory_face2(FontBytes(face.bytes().clone()), index)
            .map_err(setup_failed)?;
        let strike = options
            .bitmaps
            .then(|| strike(face, options.pixels))
            .flatten();
        let strike_scale = match strike {
            Some((index, ppem)) => {
                ft_face.select_size(index).map_err(setup_failed)?;
                Some(options.pixels / ppem)
            }
            None => {
                let size = (options.pixels * 64.0).round() as isize;
                ft_face
                    .set_char_size(size, size, 0, 0)
                    .map_err(setup_failed)?;
                None
            }
        };
        let metrics = ft_face.size_metrics().ok_or(NO_SIZE)?;
        let scale = strike_scale.unwrap_or(1.0);
        let extents = Extents {
            ascent: metrics.ascender as f64 / 64.0 * scale,
            descent: -metrics.descender as f64 / 64.0 * scale,
        };
        let (render_mode, format) = match options.antialias {
            Antialias::None => (RenderMode::Mono, Format::Gray),
            Antialias::Gray => (RenderMode::Normal, Format::Gray),
            Antialias::Subpixel(order) if order.vertical() => (RenderMode::LcdV, Format::Lcd),
            Antialias::Subpixel(_) => (RenderMode::Lcd, Format::Lcd),
        };
        let blue_first =
            matches!(options.antialias, Antialias::Subpixel(order) if order.blue_first());
        Ok(FreeType {
            face: face.clone(),
            pixels: options.pixels,
            ft_face,
            load_flags: match strike_scale {
                Some(_) => LoadFlag::COLOR,
                None => load_flags(options),
            },
            render_mode,
            format,
            blue_first,
            extents,
            strike_scale,
        })
    }

    fn colored(&mut self, glyph: u32, room: Option<Room>) -> Option<Result<Bitmap, Error>> {
        if let Some(painted) = colr::render(&self.face, glyph, self.pixels, room) {
            return Some(painted);
        }
        let scale = self.strike_scale?;
        if let Err(error) = self.load(glyph, 0) {
            return Some(Err(error));
        }
        let slot = self.ft_face.glyph();
        let bitmap = slot.bitmap();
        if !matches!(bitmap.pixel_mode(), Ok(PixelMode::Bgra)) {
            return None;
        }
        let strike = Strike {
            left: f64::from(slot.bitmap_left()),
            top: f64::from(slot.bitmap_top()),
        };
        Some(bgra(&bitmap).map(|image| color::fit(&image, strike, scale, room)))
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
        let scale = self.strike_scale.unwrap_or(1.0);
        Ok(self.ft_face.glyph().metrics().horiAdvance as f64 / 64.0 * scale)
    }

    fn render(&mut self, glyph: u32, x_phase: u8) -> Result<Bitmap, Error> {
        if let Some(bitmap) = self.colored(glyph, None) {
            return bitmap;
        }
        self.load(glyph, x_phase)?;
        let slot = self.ft_face.glyph();
        slot.render_glyph(self.render_mode)
            .map_err(|error| glyph_failed(error, glyph))?;
        copy_bitmap(
            &slot.bitmap(),
            slot.bitmap_left(),
            slot.bitmap_top(),
            self.format,
            self.blue_first,
            glyph,
        )
    }

    fn render_within(&mut self, glyph: u32, x_phase: u8, room: Room) -> Result<Bitmap, Error> {
        match self.colored(glyph, Some(room)) {
            Some(bitmap) => bitmap,
            None => self.render(glyph, x_phase),
        }
    }
}

fn strike(face: &Face, pixels: f64) -> Option<(i32, f64)> {
    if !face.has_color_bitmaps() || face.has_outlines() {
        return None;
    }
    let strikes = face.font().bitmap_strikes();
    let chosen = strikes.select(Some(pixels as f32))?.ppem();
    let index = strikes.iter().position(|strike| strike.ppem() == chosen)?;
    Some((i32::try_from(index).ok()?, f64::from(chosen)))
}

fn bgra(bitmap: &freetype::Bitmap) -> Result<color::Image, Error> {
    let width = usize::try_from(bitmap.width()).unwrap_or(0);
    let rows = usize::try_from(bitmap.rows()).unwrap_or(0);
    let stride = bitmap.pitch().unsigned_abs() as usize;
    let buffer = bitmap.buffer();
    let mut data = Vec::with_capacity(width * rows * 4);
    for y in 0..rows {
        let line = if bitmap.pitch() >= 0 { y } else { rows - 1 - y };
        let start = line * stride;
        data.extend_from_slice(
            buffer
                .get(start..start + width * 4)
                .ok_or(UNSUPPORTED_BITMAP)?,
        );
    }
    Ok(color::from_bgra(
        &data,
        u32::try_from(width).unwrap_or(0),
        u32::try_from(rows).unwrap_or(0),
    ))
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
        (HintStyle::Full, Antialias::Subpixel(order)) if order.vertical() => LoadFlag::TARGET_LCD_V,
        (HintStyle::Full, Antialias::Subpixel(_)) => LoadFlag::TARGET_LCD,
    };
    let mono = match options.antialias {
        Antialias::None => LoadFlag::MONOCHROME,
        Antialias::Gray | Antialias::Subpixel(_) => LoadFlag::empty(),
    };
    let autohint = if options.autohint {
        LoadFlag::FORCE_AUTOHINT
    } else {
        LoadFlag::empty()
    };
    let bitmaps = if options.bitmaps {
        LoadFlag::empty()
    } else {
        LoadFlag::NO_BITMAP
    };
    target | mono | autohint | bitmaps | LoadFlag::IGNORE_GLOBAL_ADVANCE_WITH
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
    LcdV,
}

fn pixel(source: Source, lines: &[&[u8]], x: usize) -> [u8; 3] {
    let at = |line: usize, i: usize| {
        lines
            .get(line)
            .and_then(|row| row.get(i))
            .copied()
            .unwrap_or(0)
    };
    match source {
        Source::Mono => {
            let on = at(0, x / 8) & (0x80 >> (x % 8)) != 0;
            if on { [255; 3] } else { [0; 3] }
        }
        Source::Gray => [at(0, x); 3],
        Source::Lcd => [at(0, 3 * x), at(0, 3 * x + 1), at(0, 3 * x + 2)],
        Source::LcdV => [at(0, x), at(1, x), at(2, x)],
    }
}

fn copy_bitmap(
    bitmap: &freetype::Bitmap,
    left: i32,
    top: i32,
    format: Format,
    blue_first: bool,
    glyph: u32,
) -> Result<Bitmap, Error> {
    if format == Format::Color {
        return UNSUPPORTED_BITMAP.into();
    }
    let source = match bitmap
        .pixel_mode()
        .map_err(|error| glyph_failed(error, glyph))?
    {
        PixelMode::Mono => Source::Mono,
        PixelMode::Gray => Source::Gray,
        PixelMode::Lcd => Source::Lcd,
        PixelMode::LcdV => Source::LcdV,
        _ => return UNSUPPORTED_BITMAP.into(),
    };
    let raw_rows = usize::try_from(bitmap.rows()).unwrap_or(0);
    let raw_width = usize::try_from(bitmap.width()).unwrap_or(0);
    let (width, rows, row_bytes, lines) = match source {
        Source::Mono => (raw_width, raw_rows, raw_width.div_ceil(8), 1),
        Source::Gray => (raw_width, raw_rows, raw_width, 1),
        Source::Lcd => (raw_width / 3, raw_rows, raw_width / 3 * 3, 1),
        Source::LcdV => (raw_width, raw_rows / 3, raw_width, 3),
    };
    let stride = bitmap.pitch().unsigned_abs() as usize;
    let buffer = bitmap.buffer();
    let mut data = Vec::with_capacity(rows * width * format.bytes_per_pixel());
    for y in 0..rows {
        let mut row = Vec::with_capacity(lines);
        for i in 0..lines {
            let line = y * lines + i;
            let line = if bitmap.pitch() >= 0 {
                line
            } else {
                raw_rows - 1 - line
            };
            let start = line * stride;
            row.push(
                buffer
                    .get(start..start + row_bytes)
                    .ok_or(UNSUPPORTED_BITMAP)?,
            );
        }
        for x in 0..width {
            let mut rgb = pixel(source, &row, x);
            if blue_first {
                rgb.swap(0, 2);
            }
            match format {
                Format::Gray => data
                    .push(((u16::from(rgb[0]) + u16::from(rgb[1]) + u16::from(rgb[2])) / 3) as u8),
                Format::Lcd | Format::Color => data.extend_from_slice(&rgb),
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
    use crate::SubpixelOrder;

    const RGB: Antialias = Antialias::Subpixel(SubpixelOrder::Rgb);
    const VRGB: Antialias = Antialias::Subpixel(SubpixelOrder::Vrgb);

    fn options(hint_style: HintStyle, antialias: Antialias) -> RenderOptions {
        RenderOptions {
            pixels: 17.0,
            antialias,
            hint_style,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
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
            (HintStyle::None, RGB, none),
            (HintStyle::Slight, Antialias::None, mono),
            (HintStyle::Medium, Antialias::None, mono),
            (HintStyle::Full, Antialias::None, mono),
            (
                HintStyle::Slight,
                Antialias::Gray,
                LoadFlag::TARGET_LIGHT | common,
            ),
            (HintStyle::Slight, RGB, LoadFlag::TARGET_LIGHT | common),
            (
                HintStyle::Medium,
                Antialias::Gray,
                LoadFlag::TARGET_NORMAL | common,
            ),
            (HintStyle::Medium, RGB, LoadFlag::TARGET_NORMAL | common),
            (
                HintStyle::Full,
                Antialias::Gray,
                LoadFlag::TARGET_NORMAL | common,
            ),
            (HintStyle::Full, RGB, LoadFlag::TARGET_LCD | common),
            (
                HintStyle::Full,
                Antialias::Subpixel(SubpixelOrder::Bgr),
                LoadFlag::TARGET_LCD | common,
            ),
            (HintStyle::Full, VRGB, LoadFlag::TARGET_LCD_V | common),
            (
                HintStyle::Full,
                Antialias::Subpixel(SubpixelOrder::Vbgr),
                LoadFlag::TARGET_LCD_V | common,
            ),
            (HintStyle::Slight, VRGB, LoadFlag::TARGET_LIGHT | common),
            (HintStyle::Medium, VRGB, LoadFlag::TARGET_NORMAL | common),
        ] {
            assert_eq!(
                load_flags(&options(style, antialias)),
                expected,
                "{style:?} {antialias:?}"
            );
        }
        // A font that fontconfig gives autohint forces the autohinter, and
        // one that it denies embedded bitmaps loads none, as cairo's
        // _get_pattern_ft_options sets those flags.
        let autohinted = RenderOptions {
            autohint: true,
            ..options(HintStyle::Slight, Antialias::Gray)
        };
        assert_eq!(
            load_flags(&autohinted),
            LoadFlag::TARGET_LIGHT | LoadFlag::FORCE_AUTOHINT | common
        );
        let outlined = RenderOptions {
            bitmaps: false,
            ..options(HintStyle::Slight, Antialias::Gray)
        };
        assert_eq!(
            load_flags(&outlined),
            LoadFlag::TARGET_LIGHT | LoadFlag::NO_BITMAP | common
        );
    }

    // Exercises reading pixels from the four bitmap formats FreeType gives.
    // Simulates a one-bit embedded bitmap row, a grayscale row, a subpixel
    // row and the three rows of a vertical subpixel row.
    #[test]
    fn reads_mono_gray_and_lcd_pixels() {
        // A one-bit row: pixels 0 and 9 on, the rest off.
        let mono: &[u8] = &[0b1000_0000, 0b0100_0000];
        assert_eq!(pixel(Source::Mono, &[mono], 0), [255; 3]);
        assert_eq!(pixel(Source::Mono, &[mono], 1), [0; 3]);
        assert_eq!(pixel(Source::Mono, &[mono], 9), [255; 3]);
        // A pixel past the row reads as empty.
        assert_eq!(pixel(Source::Mono, &[mono], 16), [0; 3]);
        // A grayscale pixel fills all three subpixels.
        assert_eq!(pixel(Source::Gray, &[&[7, 9]], 1), [9; 3]);
        // A subpixel pixel keeps its three values in order.
        assert_eq!(pixel(Source::Lcd, &[&[1, 2, 3, 4, 5, 6]], 1), [4, 5, 6]);
        // A vertical subpixel pixel takes one value from each row, from the
        // top one down.
        let rows: [&[u8]; 3] = [&[1, 2], &[3, 4], &[5, 6]];
        assert_eq!(pixel(Source::LcdV, &rows, 1), [2, 4, 6]);
    }
}
