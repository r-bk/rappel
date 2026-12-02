mod cache;
mod chain;
mod color;
mod colr;
mod description;
mod discovery;
mod drawn;
mod emoji;
mod face;
#[cfg(feature = "freetype")]
mod ft;
mod metrics;
mod raster;
mod shape;
mod skrifa_zeno;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use cache::{GlyphCache, GlyphKey};
pub use chain::FontChain;
pub use description::{FontDescription, FontSize};
pub use discovery::{
    Candidate, Discovery, FontFlags, FontQuery, HintStyle, LcdFilter, Match, Slant, Weight,
};
pub use drawn::{DOTS_STEPS, Icon, RING_TURNS, draw, draw_icon, is_drawn};
pub use emoji::is_emoji;
pub use errors::Error;
pub use face::{Face, FaceId};
#[cfg(feature = "freetype")]
pub use ft::FreeType;
pub use metrics::{CellMetrics, Stroke, Strokes, cell_metrics, strokes};
pub use raster::{
    Antialias, Bitmap, Extents, Format, PHASES, Raster, RasterKind, Rasterizer, RenderOptions,
    Room, SubpixelOrder,
};
pub use shape::{Joins, ShapedGlyph, Shaper};
pub use skrifa_zeno::Skrifa;
