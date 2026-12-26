#[cfg(feature = "freetype")]
use crate::FreeType;
use crate::{Error, Face, HintStyle, LcdFilter, Skrifa};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Antialias {
    None,
    Gray,
    Subpixel(SubpixelOrder),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SubpixelOrder {
    Rgb,
    Bgr,
    Vrgb,
    Vbgr,
}

impl SubpixelOrder {
    pub(crate) fn from_fontconfig(value: i32) -> Option<Self> {
        match value {
            1 => Some(SubpixelOrder::Rgb),
            2 => Some(SubpixelOrder::Bgr),
            3 => Some(SubpixelOrder::Vrgb),
            4 => Some(SubpixelOrder::Vbgr),
            _ => None,
        }
    }

    pub(crate) fn vertical(self) -> bool {
        matches!(self, SubpixelOrder::Vrgb | SubpixelOrder::Vbgr)
    }

    pub(crate) fn blue_first(self) -> bool {
        matches!(self, SubpixelOrder::Bgr | SubpixelOrder::Vbgr)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderOptions {
    pub pixels: f64,
    pub antialias: Antialias,
    pub hint_style: HintStyle,
    pub lcd_filter: LcdFilter,
    pub autohint: bool,
    pub bitmaps: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Gray,
    Lcd,
    Color,
}

impl Format {
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Format::Gray => 1,
            Format::Lcd => 3,
            Format::Color => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Room {
    pub width: u32,
    pub height: u32,
    pub ascent: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bitmap {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub data: Vec<u8>,
}

impl Bitmap {
    pub fn empty(format: Format) -> Self {
        Bitmap {
            format,
            width: 0,
            height: 0,
            left: 0,
            top: 0,
            data: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extents {
    pub ascent: f64,
    pub descent: f64,
}

pub const PHASES: u8 = 4;

pub trait Rasterizer {
    fn face(&self) -> &Face;

    fn pixels(&self) -> f64;

    fn extents(&self) -> Extents;

    fn advance(&mut self, glyph: u32) -> Result<f64, Error>;

    fn render(&mut self, glyph: u32, x_phase: u8) -> Result<Bitmap, Error>;

    fn render_within(&mut self, glyph: u32, x_phase: u8, _room: Room) -> Result<Bitmap, Error> {
        self.render(glyph, x_phase)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RasterKind {
    #[cfg(feature = "freetype")]
    FreeType,
    #[default]
    Skrifa,
}

pub enum Raster {
    #[cfg(feature = "freetype")]
    FreeType(FreeType),
    Skrifa(Skrifa),
}

impl Raster {
    pub fn new(kind: RasterKind, face: &Face, options: &RenderOptions) -> Result<Self, Error> {
        Ok(match kind {
            #[cfg(feature = "freetype")]
            RasterKind::FreeType => Raster::FreeType(FreeType::new(face, options)?),
            RasterKind::Skrifa => Raster::Skrifa(Skrifa::new(face, options)?),
        })
    }
}

impl Rasterizer for Raster {
    fn face(&self) -> &Face {
        match self {
            #[cfg(feature = "freetype")]
            Raster::FreeType(raster) => raster.face(),
            Raster::Skrifa(raster) => raster.face(),
        }
    }

    fn pixels(&self) -> f64 {
        match self {
            #[cfg(feature = "freetype")]
            Raster::FreeType(raster) => raster.pixels(),
            Raster::Skrifa(raster) => raster.pixels(),
        }
    }

    fn extents(&self) -> Extents {
        match self {
            #[cfg(feature = "freetype")]
            Raster::FreeType(raster) => raster.extents(),
            Raster::Skrifa(raster) => raster.extents(),
        }
    }

    fn advance(&mut self, glyph: u32) -> Result<f64, Error> {
        match self {
            #[cfg(feature = "freetype")]
            Raster::FreeType(raster) => raster.advance(glyph),
            Raster::Skrifa(raster) => raster.advance(glyph),
        }
    }

    fn render(&mut self, glyph: u32, x_phase: u8) -> Result<Bitmap, Error> {
        match self {
            #[cfg(feature = "freetype")]
            Raster::FreeType(raster) => raster.render(glyph, x_phase),
            Raster::Skrifa(raster) => raster.render(glyph, x_phase),
        }
    }

    fn render_within(&mut self, glyph: u32, x_phase: u8, room: Room) -> Result<Bitmap, Error> {
        match self {
            #[cfg(feature = "freetype")]
            Raster::FreeType(raster) => raster.render_within(glyph, x_phase, room),
            Raster::Skrifa(raster) => raster.render_within(glyph, x_phase, room),
        }
    }
}
