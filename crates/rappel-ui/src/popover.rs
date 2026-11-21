use crate::{
    Area, Rgba, Shadow, TabListColors, WindowFrame,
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

pub(crate) fn border(scale: f64) -> i32 {
    device(BORDER, scale).max(1)
}

pub(crate) fn inset(scale: f64) -> i32 {
    border(scale) + device(PADDING, scale)
}

pub(crate) fn draw_frame(
    layer: &mut Layer,
    (x, y): (i32, i32),
    (width, height): (i32, i32),
    scale: f64,
    colors: &TabListColors,
) {
    let border = border(scale);
    let radius = device(RADIUS, scale);
    layer.rounded((x, y), (width, height), radius, colors.border);
    layer.rounded(
        (x + border, y + border),
        (width - 2 * border, height - 2 * border),
        radius - border,
        colors.background,
    );
}

pub(crate) fn shadows(scale: f64) -> [Shadow; 2] {
    let shadow = |down: f64, blur: f64, spread: f64, alpha: f64| Shadow {
        down: (down * scale) as f32,
        blur: (blur * scale) as f32,
        spread: (spread * scale) as f32,
        color: Rgba {
            a: (alpha * 255.0).round() as u8,
            ..Rgba::opaque(0, 0, 0)
        },
    };
    [shadow(1.0, 5.0, 1.0, 0.09), shadow(2.0, 14.0, 3.0, 0.05)]
}

pub(crate) fn frame(
    (x, y): (i32, i32),
    (width, height): (i32, i32),
    scale: f64,
    shadows: &[Shadow],
) -> WindowFrame<'_> {
    WindowFrame {
        area: Area {
            x,
            y,
            width: width.max(0) as u32,
            height: height.max(0) as u32,
        },
        radius: device(RADIUS, scale).max(0) as u32,
        shadows,
        outline: None,
    }
}
