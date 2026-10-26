mod chain;
mod discovery;
mod face;
mod shape;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use chain::FontChain;
pub use discovery::{Candidate, Discovery, FontQuery, HintStyle, LcdFilter, Match, Slant, Weight};
pub use errors::Error;
pub use face::Face;
pub use shape::{ShapedGlyph, shape_cell};
