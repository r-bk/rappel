use super::canvas::Canvas;

pub(super) const ON: u8 = 0xff;
const LIGHT: u8 = 0x40;
pub(super) const MEDIUM: u8 = 0x80;
const DARK: u8 = 0xc0;

#[derive(Clone, Copy)]
pub(super) enum Horizontal {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub(super) enum Vertical {
    Top,
    Middle,
    Bottom,
}

pub(super) type Align = (Horizontal, Vertical);

pub(super) const TOP: Align = (Horizontal::Center, Vertical::Top);
pub(super) const BOTTOM: Align = (Horizontal::Center, Vertical::Bottom);
pub(super) const LEFT: Align = (Horizontal::Left, Vertical::Middle);
pub(super) const RIGHT: Align = (Horizontal::Right, Vertical::Middle);

#[derive(Clone, Copy, Default)]
struct Quads {
    top_left: bool,
    top_right: bool,
    bottom_left: bool,
    bottom_right: bool,
}

pub(super) fn draw(ch: char, canvas: &mut Canvas) {
    let quads = |top_left, top_right, bottom_left, bottom_right| Quads {
        top_left,
        top_right,
        bottom_left,
        bottom_right,
    };
    match ch {
        '\u{2580}' => block(canvas, TOP, 1.0, 0.5, ON),
        '\u{2581}' => block(canvas, BOTTOM, 1.0, 0.125, ON),
        '\u{2582}' => block(canvas, BOTTOM, 1.0, 0.25, ON),
        '\u{2583}' => block(canvas, BOTTOM, 1.0, 0.375, ON),
        '\u{2584}' => block(canvas, BOTTOM, 1.0, 0.5, ON),
        '\u{2585}' => block(canvas, BOTTOM, 1.0, 0.625, ON),
        '\u{2586}' => block(canvas, BOTTOM, 1.0, 0.75, ON),
        '\u{2587}' => block(canvas, BOTTOM, 1.0, 0.875, ON),
        '\u{2588}' => shade(canvas, ON),
        '\u{2589}' => block(canvas, LEFT, 0.875, 1.0, ON),
        '\u{258a}' => block(canvas, LEFT, 0.75, 1.0, ON),
        '\u{258b}' => block(canvas, LEFT, 0.625, 1.0, ON),
        '\u{258c}' => block(canvas, LEFT, 0.5, 1.0, ON),
        '\u{258d}' => block(canvas, LEFT, 0.375, 1.0, ON),
        '\u{258e}' => block(canvas, LEFT, 0.25, 1.0, ON),
        '\u{258f}' => block(canvas, LEFT, 0.125, 1.0, ON),
        '\u{2590}' => block(canvas, RIGHT, 0.5, 1.0, ON),
        '\u{2591}' => shade(canvas, LIGHT),
        '\u{2592}' => shade(canvas, MEDIUM),
        '\u{2593}' => shade(canvas, DARK),
        '\u{2594}' => block(canvas, TOP, 1.0, 0.125, ON),
        '\u{2595}' => block(canvas, RIGHT, 0.125, 1.0, ON),
        '\u{2596}' => quadrants(canvas, quads(false, false, true, false)),
        '\u{2597}' => quadrants(canvas, quads(false, false, false, true)),
        '\u{2598}' => quadrants(canvas, quads(true, false, false, false)),
        '\u{2599}' => quadrants(canvas, quads(true, false, true, true)),
        '\u{259a}' => quadrants(canvas, quads(true, false, false, true)),
        '\u{259b}' => quadrants(canvas, quads(true, true, true, false)),
        '\u{259c}' => quadrants(canvas, quads(true, true, false, true)),
        '\u{259d}' => quadrants(canvas, quads(false, true, false, false)),
        '\u{259e}' => quadrants(canvas, quads(false, true, true, false)),
        '\u{259f}' => quadrants(canvas, quads(false, true, true, true)),
        _ => {}
    }
}

pub(super) fn block(canvas: &mut Canvas, align: Align, width: f64, height: f64, alpha: u8) {
    let (cell_width, cell_height) = (canvas.width, canvas.height);
    let w = (f64::from(cell_width) * width).round() as u32;
    let h = (f64::from(cell_height) * height).round() as u32;
    let x = match align.0 {
        Horizontal::Left => 0,
        Horizontal::Center => (cell_width - w) / 2,
        Horizontal::Right => cell_width - w,
    };
    let y = match align.1 {
        Vertical::Top => 0,
        Vertical::Middle => (cell_height - h) / 2,
        Vertical::Bottom => cell_height - h,
    };
    canvas.rect(x as i32, y as i32, (x + w) as i32, (y + h) as i32, alpha);
}

pub(super) fn shade(canvas: &mut Canvas, alpha: u8) {
    canvas.rect(0, 0, canvas.width as i32, canvas.height as i32, alpha);
}

fn quadrants(canvas: &mut Canvas, quads: Quads) {
    let (width, height) = (canvas.width, canvas.height);
    let (left_end, right_start) = (end(0.5, width), start(0.5, width));
    let (top_end, bottom_start) = (end(0.5, height), start(0.5, height));
    let mut fill = |x0: u32, y0: u32, x1: u32, y1: u32| {
        canvas.rect(x0 as i32, y0 as i32, x1 as i32, y1 as i32, ON);
    };
    if quads.top_left {
        fill(0, 0, left_end, top_end);
    }
    if quads.top_right {
        fill(right_start, 0, width, top_end);
    }
    if quads.bottom_left {
        fill(0, bottom_start, left_end, height);
    }
    if quads.bottom_right {
        fill(right_start, bottom_start, width, height);
    }
}

pub(super) fn end(fraction: f64, size: u32) -> u32 {
    (f64::from(size) * fraction).round() as u32
}

pub(super) fn start(fraction: f64, size: u32) -> u32 {
    size - end(1.0 - fraction, size)
}
