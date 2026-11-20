mod about;
mod fonts;
mod palette;
mod scene;
mod shapes;
mod strip;
mod tab_bar;
mod terminal;
mod theme;

pub use about::AboutView;
pub use fonts::{FontSpec, FontStyle, Fonts, Placed};
pub use palette::Palette;
pub use scene::{Area, Corner, Decoration, Glyph, LineStyle, Quadrant, Rect, Rgba, Row, Scene};
pub use strip::StripView;
pub use tab_bar::{TabBarView, TabHit};
pub use terminal::{TerminalView, row_offset};
pub use theme::{StripColors, TabBarColors, TabListColors, Theme};
