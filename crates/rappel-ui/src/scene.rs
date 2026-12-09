use std::{ops::Range, rc::Rc, sync::Arc};

use rappel_text::{Bitmap, GlyphKey};
use rappel_vt::{ImageRect, Pixels};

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

#[derive(Clone)]
pub struct Glyph {
    pub x: i32,
    pub y: i32,
    pub key: Option<GlyphKey>,
    pub bitmap: Rc<Bitmap>,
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
pub enum ImageLayer {
    UnderBackgrounds,
    UnderText,
    OverText,
}

#[derive(Clone, Debug)]
pub struct Image {
    pub pixels: Arc<Pixels>,
    pub source: ImageRect,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub layer: ImageLayer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quadrant {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub x: i32,
    pub y: i32,
    pub size: u32,
    pub thickness: u32,
    pub start: f32,
    pub sweep: f32,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corner {
    pub x: i32,
    pub y: i32,
    pub radius: u32,
    pub center: Quadrant,
    pub outside: bool,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphBase {
    Bottom,
    Top,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GraphStyle {
    Area {
        span: u32,
        line: f32,
        glow: f32,
        fill_at_line: f32,
        fill_at_base: f32,
    },
    Cells {
        cell_width: u32,
        cell_height: u32,
        gap: u32,
        unlit: f32,
        lit_above_zero: bool,
    },
}

impl GraphStyle {
    pub fn span(self, width: u32) -> u32 {
        match self {
            GraphStyle::Area { span, .. } => span.max(2),
            GraphStyle::Cells {
                cell_width, gap, ..
            } => width.saturating_add(gap) / cell_width.max(1).saturating_add(gap),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub radius: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub samples: Range<usize>,
    pub base: GraphBase,
    pub colors: [Rgba; 3],
    pub levels: [f32; 2],
    pub style: GraphStyle,
    pub clip: Option<Clip>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub down: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowFrame<'a> {
    pub area: Area,
    pub radius: u32,
    pub shadows: &'a [Shadow],
    pub outline: Option<(u32, Rgba)>,
}

pub struct Popup<'a> {
    pub frame: WindowFrame<'a>,
    pub rows: Vec<Row<'a>>,
}

#[derive(Clone, Copy)]
pub struct Row<'a> {
    pub id: u64,
    pub y: i32,
    pub damaged: bool,
    pub backgrounds: &'a [Rect],
    pub corners: &'a [Corner],
    pub rings: &'a [Ring],
    pub glyphs: &'a [Glyph],
    pub decorations: &'a [Decoration],
    pub graphs: &'a [Graph],
    pub samples: &'a [f32],
}

pub struct Scene<'a> {
    pub width: u32,
    pub height: u32,
    pub background: Rgba,
    pub body: Option<Area>,
    pub frame: Option<WindowFrame<'a>>,
    pub opacity: f32,
    pub zoom: f32,
    pub offset: u32,
    pub area: Option<Area>,
    pub rows: Vec<Row<'a>>,
    pub images: &'a [Image],
    pub cursor: &'a [Rect],
    pub strips: Vec<Row<'a>>,
    pub popup: Option<Popup<'a>>,
}

impl Default for Scene<'_> {
    fn default() -> Self {
        Scene {
            width: 0,
            height: 0,
            background: Rgba::default(),
            body: None,
            frame: None,
            opacity: 1.0,
            zoom: 1.0,
            offset: 0,
            area: None,
            rows: Vec::new(),
            images: &[],
            cursor: &[],
            strips: Vec::new(),
            popup: None,
        }
    }
}
