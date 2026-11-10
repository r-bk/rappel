use super::canvas::Canvas;

const DOTS: [(usize, usize); 8] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (1, 0),
    (1, 1),
    (1, 2),
    (0, 3),
    (1, 3),
];

pub(super) fn draw(ch: char, canvas: &mut Canvas) {
    let (width, height) = (canvas.width as i32, canvas.height as i32);
    let mut dot = (width / 4).min(height / 8);
    let mut x_spacing = width / 4;
    let mut y_spacing = height / 8;
    let mut x_margin = x_spacing / 2;
    let mut y_margin = y_spacing / 2;
    let mut x_left = width - 2 * x_margin - x_spacing - 2 * dot;
    let mut y_left = height - 2 * y_margin - 3 * y_spacing - 4 * dot;
    if x_left >= 2 && y_left >= 4 && dot == 0 {
        dot += 1;
        x_left -= 2;
        y_left -= 4;
    }
    if x_left >= 2 && x_margin == 0 {
        x_margin = 1;
        x_left -= 2;
    }
    if y_left >= 2 && y_margin == 0 {
        y_margin = 1;
        y_left -= 2;
    }
    if x_left >= 1 {
        x_spacing += 1;
        x_left -= 1;
    }
    if y_left >= 3 {
        y_spacing += 1;
        y_left -= 3;
    }
    if x_left >= 2 {
        x_margin += 1;
        x_left -= 2;
    }
    if y_left >= 2 {
        y_margin += 1;
        y_left -= 2;
    }
    if x_left >= 2 && y_left >= 4 {
        dot += 1;
    }
    let x = [x_margin, x_margin + dot + x_spacing];
    let y: [i32; 4] = std::array::from_fn(|row| y_margin + row as i32 * (dot + y_spacing));
    let pattern = ch as u32 & 0xff;
    for (bit, &(column, row)) in DOTS.iter().enumerate() {
        if pattern & (1 << bit) != 0 {
            let (left, top) = (x[column], y[row]);
            canvas.rect(left, top, left + dot, top + dot, 255);
        }
    }
}
