mod atlas;
mod correction;
mod gpu;
mod window;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use correction::Correction;
pub use errors::Error;
pub use gpu::{Frame, Renderer, RendererOptions};
pub use window::{Presented, WindowRenderer};

use rappel_text::Bitmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    pub(crate) fn premultiplied(self) -> [f32; 4] {
        let a = f32::from(self.a) / 255.0;
        [
            f32::from(self.r) / 255.0 * a,
            f32::from(self.g) / 255.0 * a,
            f32::from(self.b) / 255.0 * a,
            a,
        ]
    }
}

pub struct Glyph<'a> {
    pub x: i32,
    pub y: i32,
    pub bitmap: &'a Bitmap,
    pub color: Rgba,
}

pub struct Scene<'a> {
    pub width: u32,
    pub height: u32,
    pub background: Rgba,
    pub glyphs: Vec<Glyph<'a>>,
}
