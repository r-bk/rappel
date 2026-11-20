use zeno::Command;

use super::{
    blocks::{
        Align, BOTTOM, Horizontal, LEFT, MEDIUM, ON, RIGHT, TOP, Vertical, block, end, shade, start,
    },
    canvas::Canvas,
    lines::{Lines, Style, diagonal_down, diagonal_up, draw_lines, light},
    powerline::{ARC, polygon},
};

const EDGES: [Edge; 4] = [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom];

const TOP_LEFT: Align = (Horizontal::Left, Vertical::Top);
const TOP_RIGHT: Align = (Horizontal::Right, Vertical::Top);
const BOTTOM_LEFT: Align = (Horizontal::Left, Vertical::Bottom);
const BOTTOM_RIGHT: Align = (Horizontal::Right, Vertical::Bottom);
const MIDDLE: Align = (Horizontal::Center, Vertical::Middle);

const MOSAICS: [[&str; 4]; 44] = [
    ["...", "...", "#..", "##."],
    ["...", "...", "#\\.", "###"],
    ["...", "#..", "#\\.", "##."],
    ["...", "#..", "##.", "###"],
    ["#..", "#..", "##.", "##."],
    ["/##", "###", "###", "###"],
    ["./#", "###", "###", "###"],
    [".##", ".##", "###", "###"],
    ["..#", ".##", "###", "###"],
    [".##", ".##", ".##", "###"],
    ["...", "./#", "###", "###"],
    ["...", "...", "..#", ".##"],
    ["...", "...", "./#", "###"],
    ["...", "..#", "./#", ".##"],
    ["...", "..#", ".##", "###"],
    ["..#", "..#", ".##", ".##"],
    ["##\\", "###", "###", "###"],
    ["#\\.", "###", "###", "###"],
    ["##.", "##.", "###", "###"],
    ["#..", "##.", "###", "###"],
    ["##.", "##.", "##.", "###"],
    ["...", "#\\.", "###", "###"],
    ["###", "###", "###", "\\##"],
    ["###", "###", "###", ".\\#"],
    ["###", "###", ".##", ".##"],
    ["###", "###", ".##", "..#"],
    ["###", ".##", ".##", ".##"],
    ["##.", "#..", "...", "..."],
    ["###", "#/.", "...", "..."],
    ["##.", "#/.", "#..", "..."],
    ["###", "##.", "#..", "..."],
    ["##.", "##.", "#..", "#.."],
    ["###", "###", "#/.", "..."],
    ["###", "###", "###", "##/"],
    ["###", "###", "###", "#/."],
    ["###", "###", "##.", "##."],
    ["###", "###", "##.", "#.."],
    ["###", "##.", "##.", "##."],
    [".##", "..#", "...", "..."],
    ["###", ".\\#", "...", "..."],
    [".##", ".\\#", "..#", "..."],
    ["###", ".##", "..#", "..."],
    [".##", ".##", "..#", "..#"],
    ["###", "###", ".\\#", "..."],
];

const CORNER_LINES: [[bool; 4]; 15] = [
    [true, false, false, false],
    [false, true, false, false],
    [false, false, true, false],
    [false, false, false, true],
    [true, false, true, false],
    [false, true, false, true],
    [false, false, true, true],
    [true, true, false, false],
    [true, false, false, true],
    [false, true, true, false],
    [false, true, true, true],
    [true, false, true, true],
    [true, true, false, true],
    [true, true, true, false],
    [true, true, true, true],
];

const CELL_DIAGONALS: [&[(Align, Align)]; 16] = [
    &[(RIGHT, BOTTOM_LEFT)],
    &[(TOP_RIGHT, LEFT)],
    &[(TOP_LEFT, RIGHT)],
    &[(LEFT, BOTTOM_RIGHT)],
    &[(TOP_LEFT, BOTTOM)],
    &[(TOP, BOTTOM_RIGHT)],
    &[(TOP_RIGHT, BOTTOM)],
    &[(TOP, BOTTOM_LEFT)],
    &[(TOP_LEFT, MIDDLE), (MIDDLE, TOP_RIGHT)],
    &[(TOP_RIGHT, MIDDLE), (MIDDLE, BOTTOM_RIGHT)],
    &[(BOTTOM_LEFT, MIDDLE), (MIDDLE, BOTTOM_RIGHT)],
    &[(TOP_LEFT, MIDDLE), (MIDDLE, BOTTOM_LEFT)],
    &[(TOP_LEFT, BOTTOM), (BOTTOM, TOP_RIGHT)],
    &[(TOP_RIGHT, LEFT), (LEFT, BOTTOM_RIGHT)],
    &[(BOTTOM_LEFT, TOP), (TOP, BOTTOM_RIGHT)],
    &[(TOP_LEFT, RIGHT), (RIGHT, BOTTOM_LEFT)],
];

#[derive(Clone, Copy)]
enum Edge {
    Top,
    Left,
    Bottom,
    Right,
}

pub(super) fn draw(ch: char, canvas: &mut Canvas) {
    let code = ch as u32;
    let all = [true; 4];
    match code {
        0x1fb00..=0x1fb3b => sextants(canvas, code - 0x1fb00),
        0x1fb3c..=0x1fb67 => smooth_mosaic(canvas, MOSAICS[(code - 0x1fb3c) as usize]),
        0x1fb68..=0x1fb6b => {
            edge_triangle(canvas, EDGES[(code - 0x1fb68) as usize]);
            canvas.invert();
        }
        0x1fb6c..=0x1fb6f => edge_triangle(canvas, EDGES[(code - 0x1fb6c) as usize]),
        0x1fb70..=0x1fb75 => vertical_eighth(canvas, code + 1 - 0x1fb70),
        0x1fb76..=0x1fb7b => horizontal_eighth(canvas, code + 1 - 0x1fb76),
        0x1fb7c..=0x1fb97 => blocks_and_shades(canvas, code),
        0x1fb98 => diagonal_fill(canvas, false),
        0x1fb99 => diagonal_fill(canvas, true),
        0x1fb9a => {
            edge_triangle(canvas, Edge::Top);
            edge_triangle(canvas, Edge::Bottom);
        }
        0x1fb9b => {
            edge_triangle(canvas, Edge::Left);
            edge_triangle(canvas, Edge::Right);
        }
        0x1fb9c => corner_triangle(canvas, TOP_LEFT),
        0x1fb9d => corner_triangle(canvas, TOP_RIGHT),
        0x1fb9e => corner_triangle(canvas, BOTTOM_RIGHT),
        0x1fb9f => corner_triangle(canvas, BOTTOM_LEFT),
        0x1fba0..=0x1fbae => corner_lines(canvas, CORNER_LINES[(code - 0x1fba0) as usize]),
        0x1fbaf => draw_lines(
            canvas,
            Lines {
                up: Style::Heavy,
                right: Style::Light,
                down: Style::Heavy,
                left: Style::Light,
            },
        ),
        0x1fbbd => {
            let thickness = light(canvas);
            diagonal_up(canvas, thickness);
            diagonal_down(canvas, thickness);
            canvas.invert();
        }
        0x1fbbe => {
            corner_lines(canvas, [false, false, false, true]);
            canvas.invert();
        }
        0x1fbbf => {
            corner_lines(canvas, all);
            canvas.invert();
        }
        0x1fbce => block(canvas, LEFT, 2.0 / 3.0, 1.0, ON),
        0x1fbcf => block(canvas, LEFT, 1.0 / 3.0, 1.0, ON),
        0x1fbd0..=0x1fbdf => {
            for &(from, to) in CELL_DIAGONALS[(code - 0x1fbd0) as usize] {
                cell_diagonal(canvas, from, to);
            }
        }
        0x1fbe0..=0x1fbef => circles(canvas, code),
        _ => {}
    }
}

fn sextants(canvas: &mut Canvas, index: u32) {
    let bits = index + index / 0x14 + 1;
    let (width, height) = (canvas.width, canvas.height);
    let columns = [(0, end(0.5, width)), (start(0.5, width), width)];
    let rows = [
        (0, end(1.0 / 3.0, height)),
        (start(1.0 / 3.0, height), end(2.0 / 3.0, height)),
        (start(2.0 / 3.0, height), height),
    ];
    for bit in 0..6 {
        if bits & (1 << bit) != 0 {
            let ((x0, x1), (y0, y1)) = (columns[bit % 2], rows[bit / 2]);
            canvas.rect(x0 as i32, y0 as i32, x1 as i32, y1 as i32, ON);
        }
    }
}

fn smooth_mosaic(canvas: &mut Canvas, rows: [&str; 4]) {
    let on = |row: usize, column: usize| rows[row].as_bytes()[column] == b'#';
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let (upper, lower, center) = (h / 3.0, h * 2.0 / 3.0, w / 2.0);
    let corners = [
        (on(0, 0), (0.0, 0.0)),
        (on(1, 0) && !(on(0, 0) && on(2, 0)), (0.0, upper)),
        (on(2, 0) && !(on(1, 0) && on(3, 0)), (0.0, lower)),
        (on(3, 0), (0.0, h)),
        (on(3, 1) && !(on(3, 0) && on(3, 2)), (center, h)),
        (on(3, 2), (w, h)),
        (on(2, 2) && !(on(3, 2) && on(1, 2)), (w, lower)),
        (on(1, 2) && !(on(2, 2) && on(0, 2)), (w, upper)),
        (on(0, 2), (w, 0.0)),
        (on(0, 1) && !(on(0, 2) && on(0, 0)), (center, 0.0)),
    ];
    let points: Vec<(f32, f32)> = corners
        .into_iter()
        .filter_map(|(set, point)| set.then_some(point))
        .collect();
    canvas.fill(&polygon(&points));
}

fn edge_triangle(canvas: &mut Canvas, edge: Edge) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let (center, middle) = ((w / 2.0).round(), (h / 2.0).round());
    let [from, to] = match edge {
        Edge::Top => [(w, 0.0), (0.0, 0.0)],
        Edge::Left => [(0.0, 0.0), (0.0, h)],
        Edge::Bottom => [(0.0, h), (w, h)],
        Edge::Right => [(w, h), (w, 0.0)],
    };
    canvas.fill(&polygon(&[(center, middle), from, to]));
}

fn vertical_eighth(canvas: &mut Canvas, eighth: u32) {
    let width = canvas.width;
    let x0 = start(f64::from(eighth) / 8.0, width);
    let x1 = end(f64::from(eighth + 1) / 8.0, width);
    canvas.rect(x0 as i32, 0, x1 as i32, canvas.height as i32, ON);
}

fn horizontal_eighth(canvas: &mut Canvas, eighth: u32) {
    let height = canvas.height;
    let y0 = start(f64::from(eighth) / 8.0, height);
    let y1 = end(f64::from(eighth + 1) / 8.0, height);
    canvas.rect(0, y0 as i32, canvas.width as i32, y1 as i32, ON);
}

fn blocks_and_shades(canvas: &mut Canvas, code: u32) {
    match code {
        0x1fb7c => {
            block(canvas, LEFT, 0.125, 1.0, ON);
            block(canvas, BOTTOM, 1.0, 0.125, ON);
        }
        0x1fb7d => {
            block(canvas, LEFT, 0.125, 1.0, ON);
            block(canvas, TOP, 1.0, 0.125, ON);
        }
        0x1fb7e => {
            block(canvas, RIGHT, 0.125, 1.0, ON);
            block(canvas, TOP, 1.0, 0.125, ON);
        }
        0x1fb7f => {
            block(canvas, RIGHT, 0.125, 1.0, ON);
            block(canvas, BOTTOM, 1.0, 0.125, ON);
        }
        0x1fb80 => {
            block(canvas, TOP, 1.0, 0.125, ON);
            block(canvas, BOTTOM, 1.0, 0.125, ON);
        }
        0x1fb81 => {
            for eighth in [0, 2, 4, 7] {
                horizontal_eighth(canvas, eighth);
            }
        }
        0x1fb82 => block(canvas, TOP, 1.0, 0.25, ON),
        0x1fb83 => block(canvas, TOP, 1.0, 0.375, ON),
        0x1fb84 => block(canvas, TOP, 1.0, 0.625, ON),
        0x1fb85 => block(canvas, TOP, 1.0, 0.75, ON),
        0x1fb86 => block(canvas, TOP, 1.0, 0.875, ON),
        0x1fb87 => block(canvas, RIGHT, 0.25, 1.0, ON),
        0x1fb88 => block(canvas, RIGHT, 0.375, 1.0, ON),
        0x1fb89 => block(canvas, RIGHT, 0.625, 1.0, ON),
        0x1fb8a => block(canvas, RIGHT, 0.75, 1.0, ON),
        0x1fb8b => block(canvas, RIGHT, 0.875, 1.0, ON),
        0x1fb8c => block(canvas, LEFT, 0.5, 1.0, MEDIUM),
        0x1fb8d => block(canvas, RIGHT, 0.5, 1.0, MEDIUM),
        0x1fb8e => block(canvas, TOP, 1.0, 0.5, MEDIUM),
        0x1fb8f => block(canvas, BOTTOM, 1.0, 0.5, MEDIUM),
        0x1fb90 => shade(canvas, MEDIUM),
        0x1fb91 => {
            shade(canvas, MEDIUM);
            block(canvas, TOP, 1.0, 0.5, ON);
        }
        0x1fb92 => {
            shade(canvas, MEDIUM);
            block(canvas, BOTTOM, 1.0, 0.5, ON);
        }
        0x1fb94 => {
            shade(canvas, MEDIUM);
            block(canvas, RIGHT, 0.5, 1.0, ON);
        }
        0x1fb95 => checkerboard(canvas, 0),
        0x1fb96 => checkerboard(canvas, 1),
        0x1fb97 => {
            let (width, height) = (canvas.width as i32, canvas.height);
            canvas.rect(0, (height / 4) as i32, width, (2 * height / 4) as i32, ON);
            canvas.rect(0, (3 * height / 4) as i32, width, height as i32, ON);
        }
        _ => {}
    }
}

fn checkerboard(canvas: &mut Canvas, parity: u32) {
    let (width, height) = (canvas.width, canvas.height);
    let columns = 4;
    let rows = ((2.0 * f64::from(height) / f64::from(width)).round() as u32).max(1) * 2;
    for x in 0..columns {
        let (x0, x1) = (width * x / columns, width * (x + 1) / columns);
        for y in 0..rows {
            let (y0, y1) = (height * y / rows, height * (y + 1) / rows);
            if (x + y) % 2 == parity {
                canvas.rect(x0 as i32, y0 as i32, x1 as i32, y1 as i32, ON);
            }
        }
    }
}

fn diagonal_fill(canvas: &mut Canvas, rising: bool) {
    let thickness = light(canvas);
    let count = (canvas.width / (2 * thickness)).max(1) as i32;
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let stride = w / count as f32;
    for i in -count..=count {
        let offset = i as f32 * stride;
        let (top, bottom) = if rising {
            (w + offset, offset)
        } else {
            (offset, w + offset)
        };
        let (dx, dy) = ((bottom - top) / 4.0, h / 4.0);
        line(canvas, (top - dx, -dy), (bottom + dx, h + dy), thickness);
    }
    canvas.clip_to_cell();
}

fn corner_triangle(canvas: &mut Canvas, corner: Align) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let points = match corner {
        (Horizontal::Left, Vertical::Top) => [(0.0, 0.0), (0.0, h), (w, 0.0)],
        (Horizontal::Right, Vertical::Top) => [(0.0, 0.0), (w, h), (w, 0.0)],
        (Horizontal::Left, Vertical::Bottom) => [(0.0, 0.0), (0.0, h), (w, h)],
        _ => [(0.0, h), (w, h), (w, 0.0)],
    };
    canvas.fill_shade(&polygon(&points), MEDIUM);
}

fn corner_lines(canvas: &mut Canvas, [top_left, top_right, bottom_left, bottom_right]: [bool; 4]) {
    let thickness = light(canvas);
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let center = canvas.width.div_ceil(2) as f32;
    let middle = canvas.height.div_ceil(2) as f32;
    let lines = [
        (top_left, (center, 0.0), (0.0, middle)),
        (top_right, (center, 0.0), (w, middle)),
        (bottom_left, (center, h), (0.0, middle)),
        (bottom_right, (center, h), (w, middle)),
    ];
    for (set, from, to) in lines {
        if set {
            line(canvas, from, to, thickness);
        }
    }
}

fn point(canvas: &Canvas, (horizontal, vertical): Align) -> (f32, f32) {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let x = match horizontal {
        Horizontal::Left => 0.0,
        Horizontal::Center => w / 2.0,
        Horizontal::Right => w,
    };
    let y = match vertical {
        Vertical::Top => 0.0,
        Vertical::Middle => h / 2.0,
        Vertical::Bottom => h,
    };
    (x, y)
}

fn cell_diagonal(canvas: &mut Canvas, from: Align, to: Align) {
    let (from, to) = (point(canvas, from), point(canvas, to));
    line(canvas, from, to, light(canvas));
}

fn line(canvas: &mut Canvas, from: (f32, f32), to: (f32, f32), thickness: u32) {
    let path = [Command::MoveTo(from.into()), Command::LineTo(to.into())];
    canvas.stroke(&path, thickness as f32);
}

fn circles(canvas: &mut Canvas, code: u32) {
    let sides = [TOP, RIGHT, BOTTOM, LEFT];
    match code {
        0x1fbe0..=0x1fbe3 => circle(canvas, sides[(code - 0x1fbe0) as usize], false),
        0x1fbe4 => block(canvas, TOP, 0.5, 0.5, ON),
        0x1fbe5 => block(canvas, BOTTOM, 0.5, 0.5, ON),
        0x1fbe6 => block(canvas, LEFT, 0.5, 0.5, ON),
        0x1fbe7 => block(canvas, RIGHT, 0.5, 0.5, ON),
        0x1fbe8..=0x1fbeb => circle(canvas, sides[(code - 0x1fbe8) as usize], true),
        0x1fbec => circle(canvas, TOP_RIGHT, true),
        0x1fbed => circle(canvas, BOTTOM_LEFT, true),
        0x1fbee => circle(canvas, BOTTOM_RIGHT, true),
        0x1fbef => circle(canvas, TOP_LEFT, true),
        _ => {}
    }
}

fn circle(canvas: &mut Canvas, at: Align, filled: bool) {
    let (x, y) = point(canvas, at);
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let r = 0.5 * w.min(h);
    let thickness = light(canvas);
    if filled {
        canvas.fill(&circle_path(x, y, r));
    } else {
        canvas.stroke(
            &circle_path(x, y, r - thickness as f32 / 2.0),
            thickness as f32,
        );
    }
    canvas.clip_to_cell();
}

pub(super) fn circle_path(x: f32, y: f32, r: f32) -> [Command; 6] {
    let k = r * ARC;
    [
        Command::MoveTo([x + r, y].into()),
        Command::CurveTo(
            [x + r, y + k].into(),
            [x + k, y + r].into(),
            [x, y + r].into(),
        ),
        Command::CurveTo(
            [x - k, y + r].into(),
            [x - r, y + k].into(),
            [x - r, y].into(),
        ),
        Command::CurveTo(
            [x - r, y - k].into(),
            [x - k, y - r].into(),
            [x, y - r].into(),
        ),
        Command::CurveTo(
            [x + k, y - r].into(),
            [x + r, y - k].into(),
            [x + r, y].into(),
        ),
        Command::Close,
    ]
}
