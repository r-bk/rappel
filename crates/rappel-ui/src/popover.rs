use crate::{
    TabListColors,
    shapes::{Layer, device},
};

pub(crate) const MARGIN: f64 = 6.0;
pub(crate) const ROW: f64 = 32.0;
pub(crate) const ROW_RADIUS: f64 = 9.0;
pub(crate) const TEXT: f64 = 12.0;
pub(crate) const FADE: f64 = 18.0;
const BORDER: f64 = 1.0;
const PADDING: f64 = 6.0;
const RADIUS: f64 = 15.0;

pub(crate) fn inset(scale: f64) -> i32 {
    device(BORDER, scale).max(1) + device(PADDING, scale)
}

pub(crate) fn draw_frame(
    layer: &mut Layer,
    (x, y): (i32, i32),
    (width, height): (i32, i32),
    scale: f64,
    colors: &TabListColors,
) {
    let border = device(BORDER, scale).max(1);
    let radius = device(RADIUS, scale);
    layer.rounded((x, y), (width, height), radius, colors.border);
    layer.rounded(
        (x + border, y + border),
        (width - 2 * border, height - 2 * border),
        radius - border,
        colors.background,
    );
}
