use super::canvas::Canvas;

const ON: u8 = 0xff;
const LIGHT: u8 = 0x40;
const MEDIUM: u8 = 0x80;
const DARK: u8 = 0xc0;

#[derive(Clone, Copy)]
enum Align {
    Top,
    Bottom,
    Left,
    Right,
}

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
        '\u{2580}' => block(canvas, Align::Top, 1.0, 0.5),
        '\u{2581}' => block(canvas, Align::Bottom, 1.0, 0.125),
        '\u{2582}' => block(canvas, Align::Bottom, 1.0, 0.25),
        '\u{2583}' => block(canvas, Align::Bottom, 1.0, 0.375),
        '\u{2584}' => block(canvas, Align::Bottom, 1.0, 0.5),
        '\u{2585}' => block(canvas, Align::Bottom, 1.0, 0.625),
        '\u{2586}' => block(canvas, Align::Bottom, 1.0, 0.75),
        '\u{2587}' => block(canvas, Align::Bottom, 1.0, 0.875),
        '\u{2588}' => shade(canvas, ON),
        '\u{2589}' => block(canvas, Align::Left, 0.875, 1.0),
        '\u{258a}' => block(canvas, Align::Left, 0.75, 1.0),
        '\u{258b}' => block(canvas, Align::Left, 0.625, 1.0),
        '\u{258c}' => block(canvas, Align::Left, 0.5, 1.0),
        '\u{258d}' => block(canvas, Align::Left, 0.375, 1.0),
        '\u{258e}' => block(canvas, Align::Left, 0.25, 1.0),
        '\u{258f}' => block(canvas, Align::Left, 0.125, 1.0),
        '\u{2590}' => block(canvas, Align::Right, 0.5, 1.0),
        '\u{2591}' => shade(canvas, LIGHT),
        '\u{2592}' => shade(canvas, MEDIUM),
        '\u{2593}' => shade(canvas, DARK),
        '\u{2594}' => block(canvas, Align::Top, 1.0, 0.125),
        '\u{2595}' => block(canvas, Align::Right, 0.125, 1.0),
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

fn block(canvas: &mut Canvas, align: Align, width: f64, height: f64) {
    let (cell_width, cell_height) = (canvas.width, canvas.height);
    let w = (f64::from(cell_width) * width).round() as u32;
    let h = (f64::from(cell_height) * height).round() as u32;
    let x = match align {
        Align::Right => cell_width - w,
        Align::Top | Align::Bottom | Align::Left => 0,
    };
    let y = match align {
        Align::Bottom => cell_height - h,
        Align::Top | Align::Left | Align::Right => 0,
    };
    canvas.rect(x as i32, y as i32, (x + w) as i32, (y + h) as i32, ON);
}

fn shade(canvas: &mut Canvas, alpha: u8) {
    canvas.rect(0, 0, canvas.width as i32, canvas.height as i32, alpha);
}

fn quadrants(canvas: &mut Canvas, quads: Quads) {
    let (width, height) = (canvas.width, canvas.height);
    let (left_end, right_start) = (half_end(width), half_start(width));
    let (top_end, bottom_start) = (half_end(height), half_start(height));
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

fn half_end(size: u32) -> u32 {
    (f64::from(size) / 2.0).round() as u32
}

fn half_start(size: u32) -> u32 {
    size - half_end(size)
}
