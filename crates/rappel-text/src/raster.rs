use crate::{Error, Face, HintStyle, LcdFilter};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Antialias {
    Gray,
    Subpixel,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderOptions {
    pub pixels: f64,
    pub antialias: Antialias,
    pub hint_style: HintStyle,
    pub lcd_filter: LcdFilter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Gray,
    Lcd,
}

impl Format {
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Format::Gray => 1,
            Format::Lcd => 3,
        }
    }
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
}
