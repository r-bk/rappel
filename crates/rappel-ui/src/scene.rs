use rappel_text::{Bitmap, GlyphKey};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn opaque(r: u8, g: u8, b: u8) -> Self {
        Rgba { r, g, b, a: 255 }
    }
}

pub struct Glyph<'a> {
    pub x: i32,
    pub y: i32,
    pub key: Option<GlyphKey>,
    pub bitmap: &'a Bitmap,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decoration {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub thickness: u32,
    pub style: LineStyle,
    pub color: Rgba,
}

#[derive(Default)]
pub struct Scene<'a> {
    pub width: u32,
    pub height: u32,
    pub background: Rgba,
    pub backgrounds: Vec<Rect>,
    pub glyphs: Vec<Glyph<'a>>,
    pub decorations: Vec<Decoration>,
    pub cursor: Vec<Rect>,
}
