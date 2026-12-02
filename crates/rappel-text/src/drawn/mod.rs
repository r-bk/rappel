mod blocks;
mod braille;
mod canvas;
mod icons;
mod legacy;
mod lines;
mod powerline;

use canvas::Canvas;
pub use icons::{DOTS_STEPS, Icon, RING_TURNS};

use crate::{Bitmap, Format};

const MAX_CELL: u32 = 4096;

pub fn is_drawn(ch: char) -> bool {
    matches!(
        ch,
        '\u{23ba}'..='\u{23bd}'
            | '\u{2500}'..='\u{259f}'
            | '\u{2800}'..='\u{28ff}'
            | '\u{e0b0}'..='\u{e0bf}'
            | '\u{e0d2}'
            | '\u{e0d4}'
            | '\u{1fb00}'..='\u{1fbaf}'
            | '\u{1fbbd}'..='\u{1fbbf}'
            | '\u{1fbce}'..='\u{1fbef}'
    )
}

pub fn draw(ch: char, width: u32, height: u32) -> Bitmap {
    if !is_drawn(ch) || width == 0 || height == 0 || width > MAX_CELL || height > MAX_CELL {
        return Bitmap::empty(Format::Gray);
    }
    let mut canvas = Canvas::new(width, height);
    match ch {
        '\u{2580}'..='\u{259f}' => blocks::draw(ch, &mut canvas),
        '\u{2800}'..='\u{28ff}' => braille::draw(ch, &mut canvas),
        '\u{e0b0}'..='\u{e0d4}' => powerline::draw(ch, &mut canvas),
        '\u{1fb00}'..='\u{1fbef}' => legacy::draw(ch, &mut canvas),
        _ => lines::draw(ch, &mut canvas),
    }
    canvas.into_bitmap()
}

pub fn draw_icon(icon: Icon, size: u32) -> Bitmap {
    if size == 0 || size > MAX_CELL {
        return Bitmap::empty(Format::Gray);
    }
    let mut canvas = Canvas::new(size, size);
    icons::draw(icon, &mut canvas);
    canvas.into_bitmap()
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::{
        lines::{Style, lines},
        *,
    };

    const CELLS: [(u32, u32); 6] = [(5, 11), (7, 15), (8, 17), (9, 20), (10, 21), (19, 41)];

    struct Drawn {
        bitmap: Bitmap,
        width: u32,
        height: u32,
    }

    impl Drawn {
        fn new(ch: char, (width, height): (u32, u32)) -> Drawn {
            Drawn {
                bitmap: draw(ch, width, height),
                width,
                height,
            }
        }

        fn alpha(&self, x: i32, y: i32) -> u8 {
            let (x, y) = (x - self.bitmap.left, y + self.bitmap.top);
            let (width, height) = (self.bitmap.width as i32, self.bitmap.height as i32);
            if !(0..width).contains(&x) || !(0..height).contains(&y) {
                return 0;
            }
            self.bitmap.data[(y * width + x) as usize]
        }

        fn row(&self, y: u32) -> Vec<u32> {
            (0..self.width)
                .filter(|&x| self.alpha(x as i32, y as i32) == 255)
                .collect()
        }

        fn column(&self, x: u32) -> Vec<u32> {
            (0..self.height)
                .filter(|&y| self.alpha(x as i32, y as i32) == 255)
                .collect()
        }

        fn runs_in_row(&self, y: u32) -> Vec<Range<u32>> {
            runs(&self.row(y))
        }

        fn runs_in_column(&self, x: u32) -> Vec<Range<u32>> {
            runs(&self.column(x))
        }

        fn inside(&self) -> bool {
            let bitmap = &self.bitmap;
            bitmap.left >= 0
                && bitmap.top <= 0
                && bitmap.left + bitmap.width as i32 <= self.width as i32
                && bitmap.height as i32 - bitmap.top <= self.height as i32
        }
    }

    fn runs(lit: &[u32]) -> Vec<Range<u32>> {
        let mut runs: Vec<Range<u32>> = Vec::new();
        for &at in lit {
            match runs.last_mut() {
                Some(run) if run.end == at => run.end += 1,
                _ => runs.push(at..at + 1),
            }
        }
        runs
    }

    fn light(width: u32) -> u32 {
        (width / 5).max(1)
    }

    fn stroke(style: Style, size: u32, width: u32) -> Vec<u32> {
        let light = light(width);
        let start = size.saturating_sub(light) / 2;
        match style {
            Style::None => Vec::new(),
            Style::Light => (start..start + light).collect(),
            Style::Heavy => {
                let start = size.saturating_sub(light + 2) / 2;
                (start..start + light + 2).collect()
            }
            Style::Double => (start - light..start)
                .chain(start + light..start + 2 * light)
                .collect(),
        }
    }

    // Exercises the lines of box drawing at the edges of a cell.
    // Simulates every character of U+2500 to U+257F made of lines from the
    // middle to the edges, at cell sizes from 5x11 to 19x41 px.
    #[test]
    fn reaches_the_edges_of_the_cell_with_each_line() {
        for cell in CELLS {
            let (width, height) = cell;
            for ch in '\u{2500}'..='\u{257f}' {
                let Some(lines) = lines(ch) else {
                    continue;
                };
                let drawn = Drawn::new(ch, cell);
                let at = format!("U+{:04X} in {width}x{height}", ch as u32);
                // Each line covers the same pixels at its edge as the line
                // of its style in the next cell, so that the two join.
                assert_eq!(drawn.row(0), stroke(lines.up, width, width), "{at}");
                let bottom = drawn.row(height - 1);
                assert_eq!(bottom, stroke(lines.down, width, width), "{at}");
                assert_eq!(drawn.column(0), stroke(lines.left, height, width), "{at}");
                let right = drawn.column(width - 1);
                assert_eq!(right, stroke(lines.right, height, width), "{at}");
                // Straight lines stay inside the cell.
                assert!(drawn.inside(), "{at}");
            }
        }
    }

    // Exercises the thickness of the lines.
    // Simulates cells 9, 10 and 19 px wide, as Ubuntu Mono gives at 13, 15
    // and 26 points.
    #[test]
    fn makes_lines_a_fifth_of_the_cell_wide() {
        for ((width, height), light) in [((9, 20), 1), ((10, 21), 2), ((19, 41), 3)] {
            // A light line is a fifth of the width, rounded down.
            let vertical = Drawn::new('\u{2502}', (width, height));
            assert_eq!(vertical.runs_in_row(0).len(), 1);
            assert_eq!(vertical.runs_in_row(0)[0].len() as u32, light);
            // A heavy one is 2 px thicker.
            let heavy = Drawn::new('\u{2503}', (width, height));
            assert_eq!(heavy.runs_in_row(0)[0].len() as u32, light + 2);
            // A double one is two light lines a light line apart.
            let double = Drawn::new('\u{2551}', (width, height));
            let runs = double.runs_in_row(0);
            assert_eq!(runs.len(), 2);
            assert_eq!(runs[0].len() as u32, light);
            assert_eq!(runs[1].start - runs[0].end, light);
        }
    }

    // Exercises the dashed lines of box drawing.
    // Simulates rows of dashed lines, each cell drawn alone, at several
    // cell sizes.
    #[test]
    fn spaces_dashes_evenly_across_cells() {
        let horizontal = [('\u{2504}', 3), ('\u{2508}', 4), ('\u{254c}', 2)];
        let vertical = [('\u{2506}', 3), ('\u{250a}', 4), ('\u{254e}', 2)];
        for cell in CELLS {
            let (width, height) = cell;
            let middle = height.saturating_sub(light(width)) / 2;
            for (ch, count) in horizontal {
                let runs = Drawn::new(ch, cell).runs_in_row(middle);
                // A cell without a pixel for each dash and each gap gets a
                // solid line.
                if width < 2 * count as u32 {
                    assert_eq!(runs.len(), 1, "U+{:04X}", ch as u32);
                    assert_eq!(runs[0], 0..width, "U+{:04X}", ch as u32);
                    continue;
                }
                // Otherwise the row of the line holds one run per dash.
                assert_eq!(runs.len(), count, "U+{:04X}", ch as u32);
                // The gaps at both edges add up to the gap between dashes,
                // so the gap where two cells meet matches the others.
                let gap = runs[1].start - runs[0].end;
                assert_eq!(runs[0].start + width - runs[count - 1].end, gap);
            }
            let center = width.saturating_sub(light(width)) / 2;
            for (ch, count) in vertical {
                // Vertical dashes start at the top of the cell and leave a
                // whole gap at its bottom.
                let runs = Drawn::new(ch, cell).runs_in_column(center);
                assert_eq!(runs.len(), count, "U+{:04X}", ch as u32);
                let gap = runs[1].start - runs[0].end;
                assert_eq!(runs[0].start, 0);
                assert_eq!(height - runs[count - 1].end, gap);
            }
        }
    }

    // Exercises the arcs of box drawing.
    // Simulates the four rounded corners of a frame at several cell sizes.
    #[test]
    fn ends_arcs_where_straight_lines_meet_them() {
        for cell in CELLS {
            let (width, height) = cell;
            let (right, bottom) = (width as i32 - 1, height as i32 - 1);
            let vertical = Drawn::new('\u{2502}', cell).row(0);
            let horizontal = Drawn::new('\u{2500}', cell).column(0);
            // The ends of each arc cover the pixels of the straight lines
            // at the same edges. The curve ends at a side edge, where it is
            // not quite flat yet, so it covers them a little less there.
            let ends = [
                ('\u{256d}', bottom, right),
                ('\u{256e}', bottom, 0),
                ('\u{256f}', 0, 0),
                ('\u{2570}', 0, right),
            ];
            for (ch, y, x) in ends {
                let arc = Drawn::new(ch, cell);
                let row: Vec<u8> = (0..width as i32).map(|x| arc.alpha(x, y)).collect();
                let column: Vec<u8> = (0..height as i32).map(|y| arc.alpha(x, y)).collect();
                assert_eq!(covered(&row, 255), vertical, "U+{:04X}", ch as u32);
                assert_eq!(covered(&column, 224), horizontal, "U+{:04X}", ch as u32);
            }
        }
    }

    fn covered(alphas: &[u8], least: u8) -> Vec<u32> {
        (0..alphas.len() as u32)
            .filter(|&at| alphas[at as usize] >= least)
            .collect()
    }

    // Exercises the diagonals of box drawing.
    // Simulates both diagonals and their cross at several cell sizes.
    #[test]
    fn runs_diagonals_corner_to_corner() {
        for cell in CELLS {
            let (right, bottom) = (cell.0 as i32 - 1, cell.1 as i32 - 1);
            // The rising diagonal covers the bottom left and top right
            // corners and leaves the other two.
            let rising = Drawn::new('\u{2571}', cell);
            assert!(rising.alpha(0, bottom) > 0 && rising.alpha(right, 0) > 0);
            assert!(rising.alpha(0, 0) == 0 && rising.alpha(right, bottom) == 0);
            // The falling one does the opposite.
            let falling = Drawn::new('\u{2572}', cell);
            assert!(falling.alpha(0, 0) > 0 && falling.alpha(right, bottom) > 0);
            assert!(falling.alpha(0, bottom) == 0 && falling.alpha(right, 0) == 0);
            // The cross covers all four.
            let cross = Drawn::new('\u{2573}', cell);
            let corners = [(0, 0), (right, 0), (0, bottom), (right, bottom)];
            assert!(corners.iter().all(|&(x, y)| cross.alpha(x, y) > 0));
        }
    }

    // Exercises the scan lines of the DEC line drawing set.
    // Simulates scan lines 1, 3, 7 and 9 next to U+2500, which is scan
    // line 5, at several cell sizes.
    #[test]
    fn spreads_the_scan_lines_over_the_cell() {
        for cell in CELLS {
            let (width, height) = cell;
            let light = light(width);
            let top = |ch: char| {
                let drawn = Drawn::new(ch, cell);
                let rows = drawn.runs_in_column(0);
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].len() as u32, light);
                // Each scan line spans the whole cell.
                assert_eq!(drawn.row(rows[0].start).len() as u32, width);
                rows[0].start
            };
            let tops = ['\u{23ba}', '\u{23bb}', '\u{2500}', '\u{23bc}', '\u{23bd}'].map(top);
            // Scan line 1 lies at the top of the cell and 9 at its bottom.
            assert_eq!(tops[0], 0);
            assert_eq!(tops[4], height - light);
            // The gaps between them differ by at most a pixel.
            let gaps: Vec<u32> = tops.windows(2).map(|pair| pair[1] - pair[0]).collect();
            let (least, most) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
            assert!(most - least <= 1, "{gaps:?} in {width}x{height}");
        }
    }

    // Exercises the block elements at the edges of a cell.
    // Simulates the full block, the shades, and halves and eighths of a
    // cell, at cell sizes from 5x11 to 19x41 px.
    #[test]
    fn fills_blocks_to_the_edges_of_the_cell() {
        for cell in CELLS {
            let (width, height) = cell;
            let all_rows: Vec<u32> = (0..height).collect();
            let all_columns: Vec<u32> = (0..width).collect();
            // The full block and the shades cover the whole cell, the
            // shades at a quarter, a half and three quarters.
            let shades = [
                ('\u{2588}', 255),
                ('\u{2591}', 64),
                ('\u{2592}', 128),
                ('\u{2593}', 192),
            ];
            for (ch, alpha) in shades {
                let drawn = Drawn::new(ch, cell);
                assert!(drawn.inside());
                assert_eq!((drawn.bitmap.width, drawn.bitmap.height), cell);
                assert!(drawn.bitmap.data.iter().all(|&value| value == alpha));
            }
            // An upper and a lower half block in the same column cover the
            // cell between them, and so do a left and a right half block.
            let mut rows = Drawn::new('\u{2580}', cell).column(0);
            rows.extend(Drawn::new('\u{2584}', cell).column(0));
            rows.sort_unstable();
            rows.dedup();
            assert_eq!(rows, all_rows);
            let mut columns = Drawn::new('\u{258c}', cell).row(0);
            columns.extend(Drawn::new('\u{2590}', cell).row(0));
            columns.sort_unstable();
            columns.dedup();
            assert_eq!(columns, all_columns);
            // Each lower block fills its eighths of the cell from the
            // bottom, across the whole width.
            for eighths in 1..=7 {
                let ch = char::from_u32(0x2580 + eighths).unwrap();
                let drawn = Drawn::new(ch, cell);
                let rows = (f64::from(height) * f64::from(eighths) / 8.0).round() as u32;
                assert_eq!(drawn.column(0), (height - rows..height).collect::<Vec<_>>());
                assert_eq!(drawn.row(height - 1), all_columns);
            }
            // Each left block fills its eighths of the cell from the left,
            // across the whole height.
            for (ch, eighths) in ('\u{2589}'..='\u{258f}').zip((1..=7).rev()) {
                let drawn = Drawn::new(ch, cell);
                let columns = (f64::from(width) * f64::from(eighths) / 8.0).round() as u32;
                assert_eq!(drawn.row(0), (0..columns).collect::<Vec<_>>());
                assert_eq!(drawn.column(0), all_rows);
            }
        }
    }

    // Exercises the quadrants of the block elements.
    // Simulates every character of U+2596 to U+259F at several cell sizes.
    #[test]
    fn fills_the_quadrants_that_each_character_names() {
        let named = [
            ('\u{2596}', [false, false, true, false]),
            ('\u{2597}', [false, false, false, true]),
            ('\u{2598}', [true, false, false, false]),
            ('\u{2599}', [true, false, true, true]),
            ('\u{259a}', [true, false, false, true]),
            ('\u{259b}', [true, true, true, false]),
            ('\u{259c}', [true, true, false, true]),
            ('\u{259d}', [false, true, false, false]),
            ('\u{259e}', [false, true, true, false]),
            ('\u{259f}', [false, true, true, true]),
        ];
        for cell in CELLS {
            let (right, bottom) = (cell.0 as i32 - 1, cell.1 as i32 - 1);
            let corners = [(0, 0), (right, 0), (0, bottom), (right, bottom)];
            for (ch, quads) in named {
                // Each corner of the cell is covered when its quadrant is.
                let drawn = Drawn::new(ch, cell);
                let lit = corners.map(|(x, y)| drawn.alpha(x, y) == 255);
                assert_eq!(lit, quads, "U+{:04X}", ch as u32);
            }
        }
    }

    // Exercises the dots of braille.
    // Simulates each of the eight dots alone, at cell sizes from 5x11 to
    // 19x41 px.
    #[test]
    fn places_each_braille_dot_where_its_bit_says() {
        for cell in CELLS {
            let dots: Vec<(i32, i32, u32)> = (0..8)
                .map(|bit| {
                    // Each dot alone is one square inside the cell.
                    let drawn = Drawn::new(char::from_u32(0x2800 + (1 << bit)).unwrap(), cell);
                    let bitmap = &drawn.bitmap;
                    assert!(drawn.inside());
                    assert_eq!(bitmap.width, bitmap.height);
                    assert!(bitmap.data.iter().all(|&alpha| alpha == 255));
                    (bitmap.left, -bitmap.top, bitmap.width)
                })
                .collect();
            // All dots have the same size.
            assert!(dots.iter().all(|dot| dot.2 == dots[0].2));
            // Dots 1, 2, 3 and 7 form the left column from the top down,
            // and dots 4, 5, 6 and 8 the right one, with rows that match.
            let (left, right) = ([0, 1, 2, 6], [3, 4, 5, 7]);
            for (l, r) in left.into_iter().zip(right) {
                assert_eq!(dots[l].0, dots[0].0);
                assert_eq!(dots[r].0, dots[3].0);
                assert!(dots[r].0 > dots[l].0 + dots[l].2 as i32);
                assert_eq!(dots[l].1, dots[r].1);
            }
            for pair in left.windows(2) {
                assert!(dots[pair[1]].1 > dots[pair[0]].1 + dots[0].2 as i32);
            }
        }
    }

    // Exercises the braille patterns with no dot and with all of them.
    // Simulates the blank pattern, which leaves the cell empty, and the
    // full one, at several cell sizes.
    #[test]
    fn draws_every_dot_of_a_pattern() {
        for cell in CELLS {
            assert_eq!(
                draw('\u{2800}', cell.0, cell.1),
                Bitmap::empty(Format::Gray)
            );
            // The full pattern covers as many pixels as its eight dots.
            let full = Drawn::new('\u{28ff}', cell);
            let dot = Drawn::new('\u{2801}', cell).bitmap.data.len();
            let lit = full
                .bitmap
                .data
                .iter()
                .filter(|&&alpha| alpha == 255)
                .count();
            assert_eq!(lit, 8 * dot);
            assert!(full.inside());
        }
    }

    // Exercises the solid Powerline separators.
    // Simulates the triangles and half circles that end and start the
    // segments of a prompt, at cell sizes from 5x11 to 19x41 px.
    #[test]
    fn fills_powerline_separators_along_their_flat_edges() {
        for cell in CELLS {
            let (width, height) = cell;
            let (right, bottom) = (width as i32 - 1, height as i32 - 1);
            let (left, top) = (0, 0);
            let shapes = [
                ('\u{e0b0}', [Some(left), None]),
                ('\u{e0b2}', [Some(right), None]),
                ('\u{e0b4}', [Some(left), None]),
                ('\u{e0b6}', [Some(right), None]),
                ('\u{e0b8}', [Some(left), Some(bottom)]),
                ('\u{e0ba}', [Some(right), Some(bottom)]),
                ('\u{e0bc}', [Some(left), Some(top)]),
                ('\u{e0be}', [Some(right), Some(top)]),
            ];
            for (ch, [column, row]) in shapes {
                let at = format!("U+{:04X} in {width}x{height}", ch as u32);
                let drawn = Drawn::new(ch, cell);
                // A flat edge is covered all along, fully in its middle,
                // so the shape meets the background of the next cell.
                if let Some(x) = column {
                    assert!((0..height as i32).all(|y| drawn.alpha(x, y) > 0), "{at}");
                    assert_eq!(drawn.alpha(x, height as i32 / 2), 255, "{at}");
                }
                if let Some(y) = row {
                    assert!((0..width as i32).all(|x| drawn.alpha(x, y) > 0), "{at}");
                    assert_eq!(drawn.alpha(width as i32 / 2, y), 255, "{at}");
                }
                // The shape stays inside its cell.
                assert!(drawn.inside(), "{at}");
            }
        }
    }

    // Exercises the Powerline separators drawn as lines.
    // Simulates the thin half circles and chevrons between segments of
    // the same color, at several cell sizes.
    #[test]
    fn draws_powerline_outlines_on_the_solid_shapes() {
        for cell in CELLS {
            let (width, height) = cell;
            let (right, bottom) = (width as i32 - 1, height as i32 - 1);
            let middle = height as i32 / 2;
            // A thin half circle lies on the solid one, inside its cell,
            // and reaches the top and the bottom of its flat edge. In the
            // middle row it covers the light line at the round edge, and
            // nothing just inside that line.
            let light = light(width) as i32;
            let halves = [
                ('\u{e0b5}', '\u{e0b4}', 0, right, right - light),
                ('\u{e0b7}', '\u{e0b6}', right, 0, light),
            ];
            for (outline, solid, flat, round, inner) in halves {
                let (outline, solid) = (Drawn::new(outline, cell), Drawn::new(solid, cell));
                for y in 0..height as i32 {
                    for x in 0..width as i32 {
                        assert!(outline.alpha(x, y) <= solid.alpha(x, y).saturating_add(8));
                    }
                }
                assert!(outline.inside());
                assert!(outline.alpha(flat, 0) > 0 && outline.alpha(flat, bottom) > 0);
                assert_eq!(outline.alpha(round, middle), 255);
                assert_eq!(outline.alpha(inner, middle), 0);
            }
            // A chevron runs from the corners of one side to the middle of
            // the other.
            let chevron = Drawn::new('\u{e0b1}', cell);
            assert!(chevron.alpha(0, 0) > 0 && chevron.alpha(0, bottom) > 0);
            assert!(chevron.alpha(right, middle) > 0);
            let chevron = Drawn::new('\u{e0b3}', cell);
            assert!(chevron.alpha(right, 0) > 0 && chevron.alpha(right, bottom) > 0);
            assert!(chevron.alpha(0, middle) > 0);
        }
    }

    // Exercises the Powerline separators that mirror others.
    // Simulates each pair of separators that point in opposite
    // directions, at several cell sizes.
    #[test]
    fn mirrors_the_separators_that_point_the_other_way() {
        // Each separator next to the one that points the other way.
        let pairs = [
            ('\u{e0b1}', '\u{e0b3}'),
            ('\u{e0b4}', '\u{e0b6}'),
            ('\u{e0b5}', '\u{e0b7}'),
            ('\u{e0d2}', '\u{e0d4}'),
        ];
        for cell in CELLS {
            let (width, height) = (cell.0 as i32, cell.1 as i32);
            for (one, other) in pairs {
                // Each pixel of one, the margin around the cell included,
                // is the pixel of the other mirrored around the middle.
                let (one, other) = (Drawn::new(one, cell), Drawn::new(other, cell));
                for y in -height..2 * height {
                    for x in -width..2 * width {
                        assert_eq!(one.alpha(x, y), other.alpha(width - 1 - x, y));
                    }
                }
            }
        }
    }

    // Exercises the Powerline separators drawn as diagonal lines.
    // Simulates the four of them, which match the diagonals of box
    // drawing, at several cell sizes.
    #[test]
    fn draws_the_diagonal_separators_as_box_drawing_does() {
        for (width, height) in CELLS {
            // U+E0B9 and U+E0BF fall from the top left as U+2572 does.
            let falling = draw('\u{2572}', width, height);
            assert_eq!(draw('\u{e0b9}', width, height), falling);
            assert_eq!(draw('\u{e0bf}', width, height), falling);
            // U+E0BB and U+E0BD rise from the bottom left as U+2571 does.
            let rising = draw('\u{2571}', width, height);
            assert_eq!(draw('\u{e0bb}', width, height), rising);
            assert_eq!(draw('\u{e0bd}', width, height), rising);
        }
    }

    // Exercises the separator U+E0D2, two trapezoids.
    // Simulates it at several cell sizes.
    #[test]
    fn parts_the_trapezoids_with_a_light_gap() {
        for cell in CELLS {
            let (width, height) = cell;
            let trapezoids = Drawn::new('\u{e0d2}', cell);
            // Its two pieces cover the top and the bottom of its flat
            // edge.
            assert_eq!(trapezoids.alpha(0, 0), 255);
            assert_eq!(trapezoids.alpha(0, height as i32 - 1), 255);
            // A gap as thick as a light line parts them in the middle.
            let gap: u32 = (0..height as i32)
                .map(|y| 255 - u32::from(trapezoids.alpha(0, y)))
                .sum();
            assert_eq!((f64::from(gap) / 255.0).round() as u32, light(width));
        }
    }

    // Exercises the sextants of the symbols for legacy computing.
    // Simulates every character of U+1FB00 to U+1FB3B, at cell sizes from
    // 5x11 to 19x41 px.
    #[test]
    fn fills_the_sextants_that_each_character_names() {
        for cell in CELLS {
            let (width, height) = (cell.0 as i32, cell.1 as i32);
            // The middles of the six sextants, in the order of the bits.
            let centers: Vec<(i32, i32)> = (0..6)
                .map(|bit| {
                    (
                        (1 + 2 * (bit % 2)) * width / 4,
                        (1 + 2 * (bit / 2)) * height / 6,
                    )
                })
                .collect();
            let mut patterns = Vec::new();
            for ch in '\u{1fb00}'..='\u{1fb3b}' {
                // Each sextant of the cell is covered or empty in its
                // middle, so the character shows a pattern of six bits.
                let drawn = Drawn::new(ch, cell);
                let bits = centers
                    .iter()
                    .enumerate()
                    .filter(|&(_, &(x, y))| drawn.alpha(x, y) == 255)
                    .fold(0, |bits, (bit, _)| bits | 1 << bit);
                assert!(drawn.inside());
                patterns.push(bits);
            }
            // The characters count through the patterns, skipping the
            // left and right halves and the full block, which block
            // elements draw.
            let expected: Vec<u32> = (1..63).filter(|&bits| bits != 21 && bits != 42).collect();
            assert_eq!(patterns, expected);
        }
    }

    // Exercises the blocks of the symbols for legacy computing at the
    // edges of a cell.
    // Simulates the one eighth blocks and two thirds of a cell, which
    // join the block elements, at several cell sizes.
    #[test]
    fn fills_legacy_blocks_to_the_edges_of_the_cell() {
        for cell in CELLS {
            let (width, height) = cell;
            // The vertical eighths tile the cell between the left and the
            // right eighth blocks of U+258F and U+2595.
            let mut columns = Drawn::new('\u{258f}', cell).row(0);
            for ch in '\u{1fb70}'..='\u{1fb75}' {
                // Each eighth spans the height of the cell; in a cell
                // narrower than 8 px some eighths have no pixels.
                let drawn = Drawn::new(ch, cell);
                for x in drawn.row(0) {
                    assert_eq!(drawn.column(x).len() as u32, height);
                }
                columns.extend(drawn.row(0));
            }
            columns.extend(Drawn::new('\u{2595}', cell).row(0));
            columns.sort_unstable();
            columns.dedup();
            assert_eq!(columns, (0..width).collect::<Vec<_>>());
            // The horizontal eighths tile it between U+2594 and U+2581.
            let mut rows = Drawn::new('\u{2594}', cell).column(0);
            for ch in '\u{1fb76}'..='\u{1fb7b}' {
                rows.extend(Drawn::new(ch, cell).column(0));
            }
            rows.extend(Drawn::new('\u{2581}', cell).column(0));
            rows.sort_unstable();
            rows.dedup();
            assert_eq!(rows, (0..height).collect::<Vec<_>>());
            // Two thirds and one third of a cell cover it from the left.
            let third = Drawn::new('\u{1fbcf}', cell).row(0).len() as u32;
            let two_thirds = Drawn::new('\u{1fbce}', cell).row(0).len() as u32;
            assert_eq!(third, (f64::from(width) / 3.0).round() as u32);
            assert_eq!(two_thirds, (f64::from(width) * 2.0 / 3.0).round() as u32);
        }
    }

    // Exercises the smooth mosaics of the symbols for legacy computing.
    // Simulates every character of U+1FB3C to U+1FB67 at several cell
    // sizes.
    #[test]
    fn covers_the_corners_that_each_mosaic_fills() {
        // Whether each mosaic fills the top left, top right, bottom left
        // and bottom right corner, from its shape.
        let filled = [
            [false, false, true, false],
            [false, false, true, true],
            [false, false, true, false],
            [false, false, true, true],
            [true, false, true, false],
            [false, true, true, true],
            [false, true, true, true],
            [false, true, true, true],
            [false, true, true, true],
            [false, true, true, true],
            [false, false, true, true],
            [false, false, false, true],
            [false, false, true, true],
            [false, false, false, true],
            [false, false, true, true],
            [false, true, false, true],
            [true, false, true, true],
            [true, false, true, true],
            [true, false, true, true],
            [true, false, true, true],
            [true, false, true, true],
            [false, false, true, true],
            [true, true, false, true],
            [true, true, false, true],
            [true, true, false, true],
            [true, true, false, true],
            [true, true, false, true],
            [true, false, false, false],
            [true, true, false, false],
            [true, false, false, false],
            [true, true, false, false],
            [true, false, true, false],
            [true, true, false, false],
            [true, true, true, false],
            [true, true, true, false],
            [true, true, true, false],
            [true, true, true, false],
            [true, true, true, false],
            [false, true, false, false],
            [true, true, false, false],
            [false, true, false, false],
            [true, true, false, false],
            [false, true, false, true],
            [true, true, false, false],
        ];
        for cell in CELLS {
            let (right, bottom) = (cell.0 as i32 - 1, cell.1 as i32 - 1);
            let corners = [(0, 0), (right, 0), (0, bottom), (right, bottom)];
            for (ch, filled) in ('\u{1fb3c}'..='\u{1fb67}').zip(filled) {
                // A corner that the mosaic fills is covered, at least in
                // part where the shape narrows to it, and the others are
                // empty.
                let drawn = Drawn::new(ch, cell);
                let covered = corners.map(|(x, y)| drawn.alpha(x, y) > 0);
                assert_eq!(covered, filled, "U+{:X}", ch as u32);
                assert!(drawn.inside());
            }
        }
    }

    // Exercises the symbols for legacy computing that invert a shape.
    // Simulates the triangles, the cross and the corner lines that cover
    // the rest of the cell, at several cell sizes.
    #[test]
    fn keeps_inverted_symbols_inside_the_cell() {
        for cell in CELLS {
            let (right, bottom, center) = (cell.0 as i32 - 1, cell.1 as i32 - 1, cell.0 as i32 / 2);
            // Each inverted symbol with a pixel away from its shape.
            let inverted = [
                ('\u{1fb68}', (right, 0)),
                ('\u{1fb69}', (0, bottom)),
                ('\u{1fb6a}', (0, 0)),
                ('\u{1fb6b}', (0, 0)),
                ('\u{1fbbd}', (center, 0)),
                ('\u{1fbbe}', (0, 0)),
                ('\u{1fbbf}', (0, 0)),
            ];
            for (ch, (x, y)) in inverted {
                // The inverse covers the cell away from the shape, and
                // nothing outside the cell.
                let drawn = Drawn::new(ch, cell);
                assert!(drawn.inside(), "U+{:X}", ch as u32);
                assert_eq!(drawn.alpha(x, y), 255, "U+{:X}", ch as u32);
            }
            // A triangle and its inverse cover the cell between them.
            for (ch, (inverse, _)) in ('\u{1fb6c}'..='\u{1fb6f}').zip(inverted) {
                let (shape, inverse) = (Drawn::new(ch, cell), Drawn::new(inverse, cell));
                for y in 0..cell.1 as i32 {
                    for x in 0..cell.0 as i32 {
                        let sum = u32::from(shape.alpha(x, y)) + u32::from(inverse.alpha(x, y));
                        assert_eq!(sum, 255, "U+{:X} at {x},{y}", ch as u32);
                    }
                }
            }
        }
    }

    // Exercises the hatch fills of the symbols for legacy computing.
    // Simulates the two of them at cell sizes from 5x11 to 19x41 px,
    // which a program repeats over many cells to fill an area.
    #[test]
    fn hatches_cells_evenly_to_their_edges() {
        for cell in CELLS {
            let (width, height) = (cell.0 as i32, cell.1 as i32);
            for ch in ['\u{1fb98}', '\u{1fb99}'] {
                let at = format!("U+{:X} in {width}x{height}", ch as u32);
                let drawn = Drawn::new(ch, cell);
                // Every row and every column of the cell holds as much
                // coverage as the others, the edges included, so the
                // lines run on into the next cells without a seam.
                let mean = |pixels: Vec<u8>| {
                    pixels.iter().map(|&alpha| f64::from(alpha)).sum::<f64>() / pixels.len() as f64
                };
                let rows: Vec<f64> = (0..height)
                    .map(|y| mean((0..width).map(|x| drawn.alpha(x, y)).collect()))
                    .collect();
                let columns: Vec<f64> = (0..width)
                    .map(|x| mean((0..height).map(|y| drawn.alpha(x, y)).collect()))
                    .collect();
                for means in [rows, columns] {
                    let least = means.iter().copied().fold(f64::MAX, f64::min);
                    let most = means.iter().copied().fold(f64::MIN, f64::max);
                    assert!(most - least <= 2.0, "{at}: {least:.1} to {most:.1}");
                }
            }
        }
    }

    // Exercises the checkerboards of the symbols for legacy computing.
    // Simulates the two of them at several cell sizes, repeated over the
    // rows and columns of cells.
    #[test]
    fn alternates_checkerboards_across_cells() {
        for cell in CELLS {
            let (right, bottom) = (cell.0 as i32 - 1, cell.1 as i32 - 1);
            for ch in ['\u{1fb95}', '\u{1fb96}'] {
                // The first and the last square of each row and of each
                // column differ, so the next cell, which starts as this
                // one does, goes on alternating.
                let drawn = Drawn::new(ch, cell);
                let at = format!("U+{:X} in {}x{}", ch as u32, cell.0, cell.1);
                assert_ne!(drawn.alpha(0, 0), drawn.alpha(right, 0), "{at}");
                assert_ne!(drawn.alpha(0, 0), drawn.alpha(0, bottom), "{at}");
            }
        }
    }

    // Exercises the corner lines of the symbols for legacy computing.
    // Simulates every character of U+1FBA0 to U+1FBAE, each a set of lines
    // between the middles of the edges, at several cell sizes.
    #[test]
    fn draws_the_corner_lines_that_each_character_names() {
        // Whether each character has the line from the top to the left,
        // from the top to the right, from the bottom to the left and from
        // the bottom to the right, from its name.
        let named = [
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
        for cell in CELLS {
            let (width, height) = (cell.0 as i32, cell.1 as i32);
            let (center, middle) = ((width + 1) / 2, (height + 1) / 2);
            // The middle of each of the four lines.
            let probes = [
                (center / 2, middle / 2),
                ((center + width) / 2, middle / 2),
                (center / 2, (middle + height) / 2),
                ((center + width) / 2, (middle + height) / 2),
            ];
            for (ch, lines) in ('\u{1fba0}'..='\u{1fbae}').zip(named) {
                // A line covers its middle, and a missing one leaves it.
                let drawn = Drawn::new(ch, cell);
                let lit = probes.map(|(x, y)| drawn.alpha(x, y) > 0);
                assert_eq!(lit, lines, "U+{:X} in {width}x{height}", ch as u32);
            }
        }
    }

    // Exercises the cell diagonals of the symbols for legacy computing.
    // Simulates every character of U+1FBD0 to U+1FBDF, each one or two
    // lines between corners and middles of the edges, at several cell
    // sizes.
    #[test]
    fn draws_the_cell_diagonals_that_each_character_names() {
        // The points that each line runs through, from the name of the
        // character, in halves of the cell from its top left.
        let named: [&[(u32, u32)]; 16] = [
            &[(2, 1), (0, 2)],
            &[(2, 0), (0, 1)],
            &[(0, 0), (2, 1)],
            &[(0, 1), (2, 2)],
            &[(0, 0), (1, 2)],
            &[(1, 0), (2, 2)],
            &[(2, 0), (1, 2)],
            &[(1, 0), (0, 2)],
            &[(0, 0), (1, 1), (2, 0)],
            &[(2, 0), (1, 1), (2, 2)],
            &[(0, 2), (1, 1), (2, 2)],
            &[(0, 0), (1, 1), (0, 2)],
            &[(0, 0), (1, 2), (2, 0)],
            &[(2, 0), (0, 1), (2, 2)],
            &[(0, 2), (1, 0), (2, 2)],
            &[(0, 0), (2, 1), (0, 2)],
        ];
        for cell in CELLS {
            let (width, height) = cell;
            for (ch, points) in ('\u{1fbd0}'..='\u{1fbdf}').zip(named) {
                // Each line covers the pixel at its middle.
                let drawn = Drawn::new(ch, cell);
                for pair in points.windows(2) {
                    let x = ((pair[0].0 + pair[1].0) * width / 4).min(width - 1);
                    let y = ((pair[0].1 + pair[1].1) * height / 4).min(height - 1);
                    let at = format!("U+{:X} in {width}x{height}", ch as u32);
                    assert!(drawn.alpha(x as i32, y as i32) > 0, "{at}");
                }
            }
        }
    }

    // Exercises the circles and the diagonal fills of the symbols for
    // legacy computing.
    // Simulates the quarter and half circles and the hatched cells at
    // several cell sizes.
    #[test]
    fn cuts_circles_and_fills_at_the_cell() {
        for cell in CELLS {
            let (width, height) = (cell.0 as i32, cell.1 as i32);
            for ch in ('\u{1fbe0}'..='\u{1fbef}').chain(['\u{1fb98}', '\u{1fb99}']) {
                assert!(Drawn::new(ch, cell).inside(), "U+{:X}", ch as u32);
            }
            // A filled half circle on an edge covers the middle of that
            // edge, and a quarter circle the corner it sits on.
            let top = Drawn::new('\u{1fbe8}', cell);
            assert_eq!(top.alpha(width / 2, 0), 255);
            assert_eq!(top.alpha(width / 2, height - 1), 0);
            let corner = Drawn::new('\u{1fbec}', cell);
            assert_eq!(corner.alpha(width - 1, 0), 255);
            assert_eq!(corner.alpha(0, height - 1), 0);
        }
    }

    // Exercises cells too small or too large to draw in.
    // Simulates every drawn character in cells of 1 and 2 px, in a cell
    // without a width, and in one wider than an atlas.
    #[test]
    fn draws_in_any_cell_without_panicking() {
        let all = ('\u{23ba}'..='\u{23bd}')
            .chain('\u{2500}'..='\u{259f}')
            .chain('\u{2800}'..='\u{28ff}')
            .chain('\u{e0b0}'..='\u{e0d4}')
            .chain('\u{1fb00}'..='\u{1fbef}');
        for ch in all {
            for (width, height) in [(1, 1), (1, 2), (2, 1), (2, 3), (4, 2)] {
                draw(ch, width, height);
            }
            assert_eq!(draw(ch, 0, 20), Bitmap::empty(Format::Gray));
            assert_eq!(draw(ch, MAX_CELL + 1, 20), Bitmap::empty(Format::Gray));
        }
    }

    // Exercises every character that rappel draws itself.
    // Simulates each of them in a cell of 9x20 px, as Ubuntu Mono gives at
    // 13 points, except the braille pattern without dots and U+1FB93,
    // which Unicode leaves unassigned.
    #[test]
    fn draws_something_for_every_character_it_names() {
        let blank = |ch| ch == '\u{2800}' || ch == '\u{1fb93}';
        for ch in (char::MIN..=char::MAX).filter(|&ch| is_drawn(ch) && !blank(ch)) {
            let bitmap = draw(ch, 9, 20);
            assert!(
                bitmap.data.iter().any(|&alpha| alpha > 0),
                "U+{:04X}",
                ch as u32
            );
        }
    }

    // Exercises the characters that rappel draws itself.
    // Simulates the characters at the ends of each drawn range, and those
    // just outside them, which fonts draw.
    #[test]
    fn draws_only_its_own_ranges() {
        let drawn = [
            '\u{23ba}',
            '\u{23bd}',
            '\u{2500}',
            '\u{259f}',
            '\u{2800}',
            '\u{28ff}',
            '\u{e0b0}',
            '\u{e0bf}',
            '\u{e0d2}',
            '\u{e0d4}',
            '\u{1fb00}',
            '\u{1fbaf}',
            '\u{1fbbd}',
            '\u{1fbbf}',
            '\u{1fbce}',
            '\u{1fbef}',
        ];
        assert!(drawn.into_iter().all(is_drawn));
        let fonts = [
            '\u{23b9}',
            '\u{23be}',
            '\u{24ff}',
            '\u{25a0}',
            '\u{27ff}',
            '\u{2900}',
            '\u{e0af}',
            '\u{e0c0}',
            '\u{e0d3}',
            '\u{e0d5}',
            '\u{1faff}',
            '\u{1fbb0}',
            '\u{1fbbc}',
            '\u{1fbc0}',
            '\u{1fbcd}',
            '\u{1fbf0}',
            'a',
        ];
        assert!(!fonts.into_iter().any(is_drawn));
        assert_eq!(draw('a', 9, 20), Bitmap::empty(Format::Gray));
    }
}
