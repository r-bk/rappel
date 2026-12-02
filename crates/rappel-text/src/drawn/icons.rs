use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};

use zeno::Command;

use super::{canvas::Canvas, legacy::circle_path, powerline::polygon};

const TILT: f32 = PI / 6.0;
const SMALL: ((f32, f32), f32, f32) = ((8.0, 3.5), 3.0, 1.25);
const LARGE: ((f32, f32), f32, f32) = ((8.0, 10.5), 5.0, 3.0);
const FILLET: f32 = 2.0;
const CHEVRON_REACH: f32 = 5.0;
const CHEVRON_WIDTH: f32 = 2.0;
const FAINT: u8 = 38;
const BAR: f32 = 2.0;
const GAP: f32 = FRAC_PI_2;
const BEND: f32 = 1.0;
const DOTS: [f32; 3] = [3.0, 8.0, 13.0];
const DOT: f32 = 2.0;

pub const RING_TURNS: u8 = 48;
pub const DOTS_STEPS: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Search,
    Descender(u8),
    Up,
    Down,
    Progress(u8),
    Ring(u8),
    Dots(u8),
    Exclamation,
    Check,
    Cross,
    Sparkle,
}

pub(super) fn draw(icon: Icon, canvas: &mut Canvas) {
    match icon {
        Icon::Search => search(canvas),
        Icon::Descender(turn) => descender(canvas, turn),
        Icon::Up => chevron(canvas, true),
        Icon::Down => chevron(canvas, false),
        Icon::Progress(percent) => progress(canvas, percent),
        Icon::Ring(turn) => ring(canvas, turn),
        Icon::Dots(step) => dots(canvas, step),
        Icon::Exclamation => exclamation(canvas),
        Icon::Check => check(canvas),
        Icon::Cross => cross(canvas),
        Icon::Sparkle => sparkle(canvas),
    }
}

fn progress(canvas: &mut Canvas, percent: u8) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    let (center, radius) = (8.0 * unit, 8.0 * unit);
    let disc = circle_path(center, center, radius);
    match percent {
        0 => canvas.fill_shade(&disc, FAINT),
        100.. => canvas.fill(&disc),
        _ => {
            canvas.fill_shade(&disc, FAINT);
            let sweep = f32::from(percent) / 100.0 * TAU;
            let mut path = vec![
                Command::MoveTo([center, center].into()),
                Command::LineTo([center, center - radius].into()),
            ];
            let place = |x: f32, y: f32| [x, y];
            arc(
                &mut path,
                &place,
                ((center, center), radius),
                (-FRAC_PI_2, sweep),
            );
            path.push(Command::Close);
            canvas.fill(&path);
        }
    }
}

fn ring(canvas: &mut Canvas, turn: u8) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    let (center, radius) = (8.0 * unit, 8.0 * unit);
    canvas.fill_shade(&circle_path(center, center, radius), FAINT);
    let from = -FRAC_PI_2 + f32::from(turn % RING_TURNS) * TAU / f32::from(RING_TURNS);
    let (sin, cos) = from.sin_cos();
    let mut path = vec![
        Command::MoveTo([center, center].into()),
        Command::LineTo([center + radius * cos, center + radius * sin].into()),
    ];
    let place = |x: f32, y: f32| [x, y];
    arc(
        &mut path,
        &place,
        ((center, center), radius),
        (from, TAU - GAP),
    );
    path.push(Command::Close);
    canvas.fill(&path);
    canvas.cut(&circle_path(center, center, 6.0 * unit));
}

fn dots(canvas: &mut Canvas, step: u8) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    let lit = usize::from(step % DOTS_STEPS);
    for (index, x) in DOTS.into_iter().enumerate() {
        let dot = circle_path(x * unit, 8.0 * unit, DOT * unit);
        if index < lit {
            canvas.fill(&dot);
        } else {
            canvas.fill_shade(&dot, FAINT);
        }
    }
}

fn exclamation(canvas: &mut Canvas) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    canvas.fill(&circle_path(8.0 * unit, 8.0 * unit, 8.0 * unit));
    let half = BAR / 2.0;
    let place = |(x, y): (f32, f32)| (x * unit, y * unit);
    canvas.cut(&polygon(&[
        place((8.0 - half, 3.0)),
        place((8.0 + half, 3.0)),
        place((8.0 + half, 9.5)),
        place((8.0 - half, 9.5)),
    ]));
    canvas.cut(&circle_path(8.0 * unit, 12.0 * unit, 1.25 * unit));
}

fn check(canvas: &mut Canvas) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    canvas.fill(&bar((2.5, 8.5), (6.5, 12.5), unit));
    canvas.fill(&bar((6.5, 12.5), (13.5, 4.5), unit));
    canvas.fill(&circle_path(6.5 * unit, 12.5 * unit, BAR / 2.0 * unit));
}

fn cross(canvas: &mut Canvas) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    canvas.fill(&circle_path(8.0 * unit, 8.0 * unit, 8.0 * unit));
    canvas.cut(&bar((4.5, 4.5), (11.5, 11.5), unit));
    canvas.cut(&bar((11.5, 4.5), (4.5, 11.5), unit));
}

fn sparkle(canvas: &mut Canvas) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    let place = |(x, y): (f32, f32)| [x * unit, y * unit];
    let tips = [(8.0, 0.0), (16.0, 8.0), (8.0, 16.0), (0.0, 8.0)];
    let (low, high) = (8.0 - BEND, 8.0 + BEND);
    let bends = [(high, low), (high, high), (low, high), (low, low)];
    let mut path = vec![Command::MoveTo(place(tips[0]).into())];
    for (index, bend) in bends.into_iter().enumerate() {
        let (from, to) = (tips[index], tips[(index + 1) % tips.len()]);
        let pull = |end: (f32, f32)| {
            (
                end.0 + (bend.0 - end.0) * 2.0 / 3.0,
                end.1 + (bend.1 - end.1) * 2.0 / 3.0,
            )
        };
        path.push(Command::CurveTo(
            place(pull(from)).into(),
            place(pull(to)).into(),
            place(to).into(),
        ));
    }
    path.push(Command::Close);
    canvas.fill(&path);
}

fn bar(from: (f32, f32), to: (f32, f32), unit: f32) -> Vec<Command> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    let (nx, ny) = (-dy / length * BAR / 2.0, dx / length * BAR / 2.0);
    let place = |(x, y): (f32, f32)| (x * unit, y * unit);
    polygon(&[
        place((from.0 + nx, from.1 + ny)),
        place((to.0 + nx, to.1 + ny)),
        place((to.0 - nx, to.1 - ny)),
        place((from.0 - nx, from.1 - ny)),
    ])
}

fn search(canvas: &mut Canvas) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    let center = 6.0 * unit;
    canvas.stroke(&circle_path(center, center, 4.5 * unit), 2.0 * unit);
    let side = unit * FRAC_1_SQRT_2;
    let (from, to) = (9.0 * unit, 14.0 * unit);
    canvas.fill(&polygon(&[
        (from + side, from - side),
        (to + side, to - side),
        (to - side, to + side),
        (from - side, from + side),
    ]));
    canvas.fill(&circle_path(to, to, unit));
}

fn chevron(canvas: &mut Canvas, up: bool) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    let (reach, corner) = (CHEVRON_REACH, CHEVRON_WIDTH * FRAC_1_SQRT_2);
    let end = corner / 2.0;
    let apex = (16.0 + corner - reach - end) / 2.0;
    let place = |(x, y): (f32, f32)| (x * unit, if up { y } else { 16.0 - y } * unit);
    canvas.fill(&polygon(&[
        place((8.0, apex - corner)),
        place((8.0 + reach + end, apex + reach - end)),
        place((8.0 + reach - end, apex + reach + end)),
        place((8.0, apex + corner)),
        place((8.0 - reach + end, apex + reach + end)),
        place((8.0 - reach - end, apex + reach - end)),
    ]));
}

fn descender(canvas: &mut Canvas, turn: u8) {
    let unit = canvas.width.min(canvas.height) as f32 / 16.0;
    let (sin, cos) = (TILT + f32::from(turn) * PI / 32.0).sin_cos();
    let place = |x: f32, y: f32| {
        let (x, y) = (x - 8.0, y - 8.0);
        [
            (8.0 + x * cos - y * sin) * unit,
            (8.0 + x * sin + y * cos) * unit,
        ]
    };
    let ((small, r1, h1), (large, r2, h2)) = (SMALL, LARGE);
    let gap = large.1 - small.1;
    let rise = (gap * gap + (r1 + FILLET).powi(2) - (r2 + FILLET).powi(2)) / (2.0 * gap);
    let side = ((r1 + FILLET).powi(2) - rise * rise).sqrt();
    let (top, bottom) = (rise.atan2(side), (rise - gap).atan2(side));
    let (left, right) = (
        (small.0 - side, small.1 + rise),
        (small.0 + side, small.1 + rise),
    );
    let mut path = vec![Command::MoveTo(
        place(small.0 + r1 * top.cos(), small.1 + r1 * top.sin()).into(),
    )];
    arc(&mut path, &place, (small, r1), (top, -PI - 2.0 * top));
    arc(&mut path, &place, (left, FILLET), (-top, top - bottom));
    arc(
        &mut path,
        &place,
        (large, r2),
        (PI - bottom, 2.0 * bottom - PI),
    );
    arc(
        &mut path,
        &place,
        (right, FILLET),
        (PI + bottom, top - bottom),
    );
    path.push(Command::Close);
    for (center, radius) in [(small, h1), (large, h2)] {
        path.push(Command::MoveTo(place(center.0 + radius, center.1).into()));
        arc(&mut path, &place, (center, radius), (0.0, TAU));
        path.push(Command::Close);
    }
    canvas.fill(&path);
}

fn arc(
    path: &mut Vec<Command>,
    place: &impl Fn(f32, f32) -> [f32; 2],
    ((x, y), radius): ((f32, f32), f32),
    (from, sweep): (f32, f32),
) {
    let steps = (sweep.abs() / FRAC_PI_2).ceil().max(1.0);
    let step = sweep / steps;
    let handle = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    let point = |angle: f32, along: f32| {
        let (sin, cos) = angle.sin_cos();
        place(
            x + radius * cos - along * sin,
            y + radius * sin + along * cos,
        )
        .into()
    };
    for index in 0..steps as usize {
        let start = from + step * index as f32;
        let end = start + step;
        path.push(Command::CurveTo(
            point(start, handle),
            point(end, -handle),
            point(end, 0.0),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bitmap, draw_icon};

    fn grid(bitmap: &Bitmap, size: i32) -> Vec<Vec<u8>> {
        (0..size)
            .map(|y| {
                (0..size)
                    .map(|x| {
                        let (column, row) = (x - bitmap.left, y + bitmap.top);
                        let inside = (0..bitmap.width as i32).contains(&column)
                            && (0..bitmap.height as i32).contains(&row);
                        if inside {
                            bitmap.data[(row * bitmap.width as i32 + column) as usize]
                        } else {
                            0
                        }
                    })
                    .collect()
            })
            .collect()
    }

    // Exercises the search icon.
    // Simulates the icon at 16 px, the size of the tab list's at scale 1.
    #[test]
    fn draws_a_ring_with_a_handle_to_the_bottom_right() {
        let bitmap = draw_icon(Icon::Search, 16);
        // The icon stays inside its square.
        assert!(bitmap.left >= 0 && bitmap.top <= 0);
        assert!(bitmap.left + bitmap.width as i32 <= 16);
        assert!(bitmap.height as i32 - bitmap.top <= 16);
        let grid = grid(&bitmap, 16);
        // The ring is 2 px thick around an empty middle, and the handle
        // runs along the diagonal to the bottom right corner, which leaves
        // the other two corners empty.
        assert!(grid[1][6] > 200, "the top of the ring: {}", grid[1][6]);
        assert_eq!(grid[6][6], 0);
        assert!(grid[12][12] > 200, "the handle: {}", grid[12][12]);
        assert_eq!((grid[0][15], grid[15][0]), (0, 0));
        // The icon is the same on both sides of the diagonal.
        for y in 0..16 {
            for x in 0..16 {
                let (a, b) = (grid[y][x], grid[x][y]);
                assert!(a.abs_diff(b) <= 2, "{a} at {x},{y} and {b} at {y},{x}");
            }
        }
    }

    // Exercises the sizes of the search icon.
    // Simulates the icon at scale 2, and at sizes without pixels or larger
    // than a cell can be.
    #[test]
    fn scales_the_search_icon_with_its_size() {
        let small = draw_icon(Icon::Search, 16);
        let large = draw_icon(Icon::Search, 32);
        // At twice the size the icon is about twice as wide and tall.
        assert!(large.width.abs_diff(2 * small.width) <= 1);
        assert!(large.height.abs_diff(2 * small.height) <= 1);
        // No pixels, or too many, give an empty bitmap.
        assert_eq!(draw_icon(Icon::Search, 0).width, 0);
        assert_eq!(draw_icon(Icon::Search, 5000).width, 0);
    }

    fn regions(grid: &[Vec<u8>]) -> (usize, Vec<(usize, f64, f64)>) {
        let size = grid.len();
        let mut seen = vec![vec![false; size]; size];
        let (mut pieces, mut holes) = (0, Vec::new());
        for start in 0..size * size {
            let (x, y) = (start % size, start / size);
            if seen[y][x] {
                continue;
            }
            let lit = grid[y][x] > 127;
            let (mut area, mut sum, mut edge) = (0, (0.0, 0.0), false);
            let mut stack = vec![(x, y)];
            seen[y][x] = true;
            while let Some((x, y)) = stack.pop() {
                area += 1;
                sum = (sum.0 + x as f64 + 0.5, sum.1 + y as f64 + 0.5);
                edge |= x == 0 || y == 0 || x == size - 1 || y == size - 1;
                let near = [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ];
                for (x, y) in near {
                    if x < size && y < size && !seen[y][x] && (grid[y][x] > 127) == lit {
                        seen[y][x] = true;
                        stack.push((x, y));
                    }
                }
            }
            if lit {
                pieces += 1;
            } else if !edge {
                holes.push((area, sum.0 / area as f64, sum.1 / area as f64));
            }
        }
        (pieces, holes)
    }

    // Exercises the descender at rest.
    // Simulates the icon at 16 px, the size of the tab-list button's at
    // scale 1, and at 32 px, where its holes are large enough to measure.
    #[test]
    fn draws_a_tilted_plate_with_two_holes() {
        let bitmap = draw_icon(Icon::Descender(0), 16);
        // The icon stays inside its square.
        assert!(bitmap.left >= 0 && bitmap.top <= 0);
        assert!(bitmap.left + bitmap.width as i32 <= 16);
        assert!(bitmap.height as i32 - bitmap.top <= 16);
        // The plate is one piece around two holes: a small one, the
        // attachment hole, and one more than three times as large, the
        // rope ring.
        let (pieces, mut holes) = regions(&grid(&draw_icon(Icon::Descender(0), 32), 32));
        assert_eq!(pieces, 1);
        assert_eq!(holes.len(), 2, "{holes:?}");
        holes.sort_by_key(|&(area, _, _)| area);
        let [(small, sx, sy), (large, lx, ly)] = [holes[0], holes[1]];
        assert!(3 * small < large, "{small} and {large} px");
        // The small hole lies above the large one and to its right, 30
        // degrees off the vertical, so that the plate does not stand as
        // the digit 8 does.
        let tilt = (sx - lx).atan2(ly - sy).to_degrees();
        assert!((tilt - 30.0).abs() < 3.0, "{tilt} degrees");
    }

    // Exercises the turns of the descender.
    // Simulates the icon a quarter and a half turn clockwise, in 32nds of
    // a half turn.
    #[test]
    fn turns_the_descender_clockwise() {
        let rest = grid(&draw_icon(Icon::Descender(0), 16), 16);
        let quarter = grid(&draw_icon(Icon::Descender(16), 16), 16);
        let half = grid(&draw_icon(Icon::Descender(32), 16), 16);
        for y in 0..16 {
            for x in 0..16 {
                // A quarter turn takes what lies at the top to the right,
                // and a half turn to the bottom. The turned curves cover
                // the pixels at their edges a few levels apart.
                let (a, b) = (quarter[y][x], rest[15 - x][y]);
                assert!(a.abs_diff(b) <= 6, "{a} at {x},{y} and {b}");
                let (a, b) = (half[y][x], rest[15 - y][15 - x]);
                assert!(a.abs_diff(b) <= 6, "{a} at {x},{y} and {b}");
            }
        }
        // The lower right of the rope ring at rest lies off the plate
        // after a half turn, where the harness test of the tab list looks.
        assert!(rest[13][9] > 200, "{}", rest[13][9]);
        assert_eq!(half[13][9], 0);
        // Each turn is an icon of its own.
        assert_ne!(Icon::Descender(1), Icon::Descender(2));
    }

    // Exercises the sizes of the descender.
    // Simulates the icon at scale 2, and at sizes without pixels or larger
    // than a cell can be.
    #[test]
    fn scales_the_descender_with_its_size() {
        let small = draw_icon(Icon::Descender(0), 16);
        let large = draw_icon(Icon::Descender(0), 32);
        // At twice the size the icon is about twice as wide and tall.
        assert!(large.width.abs_diff(2 * small.width) <= 2);
        assert!(large.height.abs_diff(2 * small.height) <= 2);
        // No pixels, or too many, give an empty bitmap.
        assert_eq!(draw_icon(Icon::Descender(0), 0).width, 0);
        assert_eq!(draw_icon(Icon::Descender(0), 5000).width, 0);
    }

    // Exercises the up and down chevrons.
    // Simulates both icons at 16 px, the size of the search field's at
    // scale 1, and at scale 2.
    #[test]
    fn draws_chevrons_that_point_up_and_down() {
        let (up, down) = (draw_icon(Icon::Up, 16), draw_icon(Icon::Down, 16));
        // Both icons stay inside their square.
        for bitmap in [&up, &down] {
            assert!(bitmap.left >= 0 && bitmap.top <= 0);
            assert!(bitmap.left + bitmap.width as i32 <= 16);
            assert!(bitmap.height as i32 - bitmap.top <= 16);
        }
        let (up, down) = (grid(&up, 16), grid(&down, 16));
        // The up chevron is a stroke 2 px thick with its tip at the top
        // middle and the space under the tip empty, its arms ending low at
        // both sides, and the corners empty.
        assert!(up[5][7] > 200 && up[5][8] > 200, "the tip");
        assert_eq!((up[9][7], up[9][8]), (0, 0));
        assert!(up[10][3] > 150 && up[10][12] > 150, "the arms");
        assert_eq!((up[0][0], up[0][15], up[15][0], up[15][15]), (0, 0, 0, 0));
        // Each chevron is the same at both sides, and the down chevron is
        // the up one upside down.
        for y in 0..16 {
            for x in 0..16 {
                let (a, b) = (up[y][x], up[y][15 - x]);
                assert!(
                    a.abs_diff(b) <= 2,
                    "{a} at {x},{y} and {b} at {},{y}",
                    15 - x
                );
                let (a, b) = (up[y][x], down[15 - y][x]);
                assert!(
                    a.abs_diff(b) <= 2,
                    "{a} at {x},{y} and {b} at {x},{}",
                    15 - y
                );
            }
        }
        // At twice the size the icon is about twice as wide and tall.
        let (small, large) = (draw_icon(Icon::Up, 16), draw_icon(Icon::Up, 32));
        assert!(large.width.abs_diff(2 * small.width) <= 2);
        assert!(large.height.abs_diff(2 * small.height) <= 2);
    }

    // Exercises the progress icon: a faint disc that the share of the job
    // fills from the top clockwise, empty at 0 and full at 100.
    // Simulates a job at 0, 25, 50 and 100 percent, and past 100.
    #[test]
    fn fills_the_progress_disc_clockwise_from_the_top() {
        let at = |percent| grid(&draw_icon(Icon::Progress(percent), 16), 16);
        let faint = |value: u8| (20..60).contains(&value);
        // At 0 the whole disc is faint, and its corners stay empty.
        let empty = at(0);
        assert!(
            faint(empty[4][11]) && faint(empty[11][4]),
            "{}",
            empty[4][11]
        );
        assert_eq!(empty[0][0], 0);
        // At 25 the top right quarter is full and the rest faint.
        let quarter = at(25);
        assert!(quarter[4][11] > 200, "top right: {}", quarter[4][11]);
        assert!(faint(quarter[11][11]) && faint(quarter[11][4]) && faint(quarter[4][4]));
        // At 50 the right half is full.
        let half = at(50);
        assert!(half[11][11] > 200 && faint(half[11][4]) && faint(half[4][4]));
        // At 100 and past it the disc is full.
        for percent in [100, 255] {
            let full = at(percent);
            assert!(full[4][4] > 200 && full[11][4] > 200, "{percent}");
        }
    }

    fn inner() -> impl Iterator<Item = (usize, usize)> {
        (0..16 * 16).map(|i| (i % 16, i / 16)).filter(|&(x, y)| {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
            dx * dx + dy * dy <= 36.0
        })
    }

    // Exercises the icon of a program that waits on the user: a full disc
    // with an exclamation mark cut out of it.
    // Simulates the icon at 16 px, the size of the status in a tab.
    #[test]
    fn cuts_an_exclamation_mark_out_of_a_disc() {
        let grid = grid(&draw_icon(Icon::Exclamation, 16), 16);
        // The disc is full at its sides, and its corners stay empty.
        assert!(grid[8][2] > 200 && grid[8][13] > 200 && grid[2][8] > 200);
        assert_eq!(grid[0][0], 0);
        // The bar and the dot are cut out, with the disc between them.
        assert!(
            grid[5][7] < 30 && grid[5][8] < 30,
            "the bar: {}",
            grid[5][7]
        );
        assert!(
            grid[12][7] < 60 && grid[12][8] < 60,
            "the dot: {}",
            grid[12][7]
        );
        assert!(grid[10][7] > 100, "between: {}", grid[10][7]);
        // The mark is the same at both sides.
        for (x, y) in inner() {
            let (a, b) = (grid[y][x], grid[y][15 - x]);
            assert!(a.abs_diff(b) <= 2, "{a} at {x},{y} and {b}");
        }
    }

    // Exercises the icon of a program that is done: a check mark, its short
    // arm down to the left of its corner and its long arm up to the right.
    // Simulates the icon at 16 px, the size of the status in a tab.
    #[test]
    fn draws_a_check_mark() {
        let bitmap = draw_icon(Icon::Check, 16);
        // The icon stays inside its square.
        assert!(bitmap.left >= 0 && bitmap.top <= 0);
        assert!(bitmap.left + bitmap.width as i32 <= 16);
        assert!(bitmap.height as i32 - bitmap.top <= 16);
        let grid = grid(&bitmap, 16);
        // The corner, the middle of each arm, and the empty space above
        // the corner and in the top left.
        assert!(grid[12][6] > 200, "the corner: {}", grid[12][6]);
        assert!(grid[10][4] > 150 && grid[8][10] > 150, "the arms");
        assert_eq!((grid[8][6], grid[2][2]), (0, 0));
    }

    // Exercises the icon of a program that failed: a full disc with a cross
    // cut out of it.
    // Simulates the icon at 16 px, the size of the status in a tab.
    #[test]
    fn cuts_a_cross_out_of_a_disc() {
        let grid = grid(&draw_icon(Icon::Cross, 16), 16);
        // The disc is full between the arms, the arms are cut out where
        // they cross and further out, and the corners stay empty.
        assert!(grid[8][2] > 200 && grid[2][8] > 200 && grid[13][8] > 200);
        assert!(grid[7][7] < 30 && grid[5][5] < 60 && grid[10][5] < 60);
        assert_eq!(grid[0][0], 0);
        // The cross is the same at both sides and upside down.
        for (x, y) in inner() {
            let a = grid[y][x];
            for b in [grid[y][15 - x], grid[15 - y][x]] {
                assert!(a.abs_diff(b) <= 2, "{a} at {x},{y} and {b}");
            }
        }
    }

    // Exercises the sparkle of a tab that runs an agent: a star of four
    // points with curved sides, full in the middle, out to the middle of
    // each edge, empty between the points, and the same at both sides,
    // upside down and across its diagonal.
    // Simulates the icon at 16 px, the size of the marks in a tab.
    #[test]
    fn draws_a_star_of_four_points() {
        let grid = grid(&draw_icon(Icon::Sparkle, 16), 16);
        // Full in the middle, and the points reach the edges.
        assert!(grid[7][7] > 240 && grid[8][8] > 240);
        for (x, y) in [(7, 1), (14, 7), (8, 14), (1, 8)] {
            assert!(grid[y][x] > 60, "{} at {x},{y}", grid[y][x]);
        }
        // Empty between the points.
        for (x, y) in [(3, 3), (12, 3), (12, 12), (3, 12), (0, 0)] {
            assert_eq!(grid[y][x], 0, "at {x},{y}");
        }
        // The same at both sides, upside down and across the diagonal.
        for y in 0..16 {
            for x in 0..16 {
                let a = grid[y][x];
                for b in [grid[y][15 - x], grid[15 - y][x], grid[x][y]] {
                    assert!(a.abs_diff(b) <= 4, "{a} at {x},{y} and {b}");
                }
            }
        }
    }

    // Exercises the ring of a program that works without a share: a ring
    // with an empty middle, faint in the quarter before its top, and turned
    // clockwise in 48ths of a turn, the 48th wrapping to the first.
    // Simulates the icon at 16 px, the size of the progress in a tab, at
    // the turns that the binary gives it.
    #[test]
    fn turns_a_ring_with_a_faint_quarter() {
        let ring = |turn| grid(&draw_icon(Icon::Ring(turn), 16), 16);
        let (start, quarter) = (ring(0), ring(RING_TURNS / 4));
        // The quarter before the top is faint, the rest of the ring full,
        // and the middle and the corners empty.
        let faint = |value: u8| value < 60;
        assert!(faint(start[3][3]));
        assert!(start[3][12] > 200 && start[12][12] > 200 && start[12][3] > 200);
        assert_eq!(start[8][8], 0);
        assert_eq!(start[0][0], 0);
        assert_ne!(start[3][3], 0);
        // A quarter turn on, the faint quarter is the one after the top.
        assert!(faint(quarter[3][12]));
        assert!(quarter[3][3] > 200 && quarter[12][12] > 200 && quarter[12][3] > 200);
        // A whole turn is the start again.
        assert_eq!(ring(RING_TURNS), start);
    }

    // Exercises the dots of a program that works without a share: three
    // dots in a row through the middle, of which the step lights the first
    // ones and leaves the rest faint, the fourth step wrapping to the
    // first.
    // Simulates the icon at 16 px, the size of the progress in a tab, at
    // each step that the binary gives it.
    #[test]
    fn lights_three_dots_one_a_step() {
        let dots = |step| grid(&draw_icon(Icon::Dots(step), 16), 16);
        let middles = |grid: &[Vec<u8>]| [grid[8][3], grid[8][8], grid[8][13]];
        let faint = |value: u8| value > 0 && value < 60;
        // The first step leaves all three faint.
        assert!(middles(&dots(0)).into_iter().all(faint));
        // Each next step lights one more, from the left.
        for step in 1..DOTS_STEPS {
            let middles = middles(&dots(step));
            for (index, value) in middles.into_iter().enumerate() {
                match index < usize::from(step) {
                    true => assert!(value > 200, "dot {index} at step {step}"),
                    false => assert!(faint(value), "dot {index} at step {step}"),
                }
            }
        }
        // Between the dots, above and below them, nothing is drawn.
        let start = dots(DOTS_STEPS - 1);
        assert_eq!(
            [start[8][0], start[8][5], start[8][10], start[8][15]],
            [0; 4]
        );
        assert_eq!([start[3][8], start[13][8]], [0, 0]);
        // A whole round is the start again.
        assert_eq!(dots(DOTS_STEPS), dots(0));
    }
}
