use std::collections::HashMap;

use crate::errors::{Error, kind};
use crate::image::Image;
use crate::sample::Sample;

const FAR: u32 = 192;
const NEAR: u32 = 24;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub left: u32,
    pub top: u32,
    pub cell_width: f64,
    pub cell_height: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CellDiff {
    pub row: usize,
    pub column: usize,
    pub ch: char,
    pub max: u8,
    pub mean: f64,
    pub ink: f64,
    pub shift: f64,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub background: [u8; 4],
    pub foreground: [u8; 4],
    pub reference: Grid,
    pub ours: Grid,
    pub max: u8,
    pub mean: f64,
    pub cells: Vec<CellDiff>,
    pub montage: Image,
}

fn distance(a: [u8; 4], b: [u8; 4]) -> u32 {
    (0..3).map(|c| u32::from(a[c].abs_diff(b[c]))).sum()
}

pub fn background(image: &Image) -> [u8; 4] {
    let mut counts: HashMap<[u8; 4], usize> = HashMap::new();
    for px in image.pixels.as_chunks::<4>().0 {
        *counts.entry(*px).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|&(px, count)| (count, px))
        .map_or([0, 0, 0, 255], |(px, _)| px)
}

fn block_size(image: &Image, x: u32, y: u32, bg: [u8; 4], dx: i64, dy: i64) -> Option<(u32, u32)> {
    let color = image.get(x, y);
    if distance(color, bg) < FAR {
        return None;
    }
    let same = |px, py| distance(image.get(px, py), color) <= NEAR;
    let near_bg = |px: i64, py: i64| {
        px < 0
            || py < 0
            || px >= i64::from(image.width)
            || py >= i64::from(image.height)
            || distance(image.get(px as u32, py as u32), bg) <= NEAR
    };
    if !near_bg(i64::from(x) - dx, i64::from(y)) || !near_bg(i64::from(x), i64::from(y) - dy) {
        return None;
    }
    let run = |mut px: i64, mut py: i64, sx: i64, sy: i64| {
        let mut n = 0u32;
        while px >= 0
            && py >= 0
            && px < i64::from(image.width)
            && py < i64::from(image.height)
            && same(px as u32, py as u32)
        {
            n += 1;
            px += sx;
            py += sy;
        }
        n
    };
    let width = run(i64::from(x), i64::from(y), dx, 0);
    let height = run(i64::from(x), i64::from(y), 0, dy);
    let ratio = f64::from(width) / f64::from(height.max(1));
    if !(4..=64).contains(&width) || !(8..=128).contains(&height) || !(0.3..=0.9).contains(&ratio) {
        return None;
    }
    for j in 0..height {
        for i in 0..width {
            let px = (i64::from(x) + dx * i64::from(i)) as u32;
            let py = (i64::from(y) + dy * i64::from(j)) as u32;
            if !same(px, py) {
                return None;
            }
        }
    }
    Some((width, height))
}

pub fn find_grid(image: &Image, columns: usize, rows: usize) -> Result<Grid, Error> {
    let bg = background(image);
    let first = (0..image.height)
        .flat_map(|y| (0..image.width).map(move |x| (x, y)))
        .find_map(|(x, y)| block_size(image, x, y, bg, 1, 1).map(|_| (x, y)));
    let last = (0..image.height)
        .rev()
        .flat_map(|y| (0..image.width).rev().map(move |x| (x, y)))
        .find_map(|(x, y)| block_size(image, x, y, bg, -1, -1).map(|_| (x, y)));
    let (Some((left, top)), Some((right, bottom))) = (first, last) else {
        return Err(kind::NO_MARKS.into());
    };
    if right <= left || bottom <= top {
        return Err(kind::MARKS_MISPLACED.into());
    }
    Ok(Grid {
        left,
        top,
        cell_width: f64::from(right + 1 - left) / columns as f64,
        cell_height: f64::from(bottom + 1 - top) / rows as f64,
    })
}

fn cell_rect(grid: &Grid, row: usize, column: usize) -> (u32, u32, u32, u32) {
    let x0 = (f64::from(grid.left) + column as f64 * grid.cell_width).round() as u32;
    let x1 = (f64::from(grid.left) + (column + 1) as f64 * grid.cell_width).round() as u32;
    let y0 = (f64::from(grid.top) + row as f64 * grid.cell_height).round() as u32;
    let y1 = (f64::from(grid.top) + (row + 1) as f64 * grid.cell_height).round() as u32;
    (x0, y0, x1 - x0, y1 - y0)
}

fn ink_and_centroid(image: &Image, rect: (u32, u32, u32, u32), bg: [u8; 4]) -> (f64, f64) {
    let (x0, y0, w, h) = rect;
    let mut ink = 0.0;
    let mut moment = 0.0;
    for y in y0..(y0 + h).min(image.height) {
        for x in x0..(x0 + w).min(image.width) {
            let d = f64::from(distance(image.get(x, y), bg)) / 3.0;
            ink += d;
            moment += d * f64::from(x - x0);
        }
    }
    (ink, if ink > 0.0 { moment / ink } else { 0.0 })
}

pub fn compare(reference: &Image, ours: &Image, sample: &Sample) -> Result<Report, Error> {
    let rows = sample.rows.len();
    let ref_grid = find_grid(reference, sample.columns, rows)?;
    let our_grid = find_grid(ours, sample.columns, rows)?;
    let ref_bg = background(reference);
    let our_bg = background(ours);
    let mut cells = Vec::new();
    let mut total = 0u64;
    let mut count = 0u64;
    let mut worst = 0u8;
    for (row, chars) in sample.rows.iter().enumerate() {
        for column in 0..sample.columns {
            let ch = chars.get(column).map_or(' ', |&(ch, _)| ch);
            let a = cell_rect(&ref_grid, row, column);
            let b = cell_rect(&our_grid, row, column);
            let (w, h) = (a.2.min(b.2), a.3.min(b.3));
            let mut max = 0u8;
            let mut sum = 0u64;
            for y in 0..h {
                for x in 0..w {
                    let (ax, ay, bx, by) = (a.0 + x, a.1 + y, b.0 + x, b.1 + y);
                    if ax >= reference.width
                        || ay >= reference.height
                        || bx >= ours.width
                        || by >= ours.height
                    {
                        continue;
                    }
                    let (pa, pb) = (reference.get(ax, ay), ours.get(bx, by));
                    for c in 0..4 {
                        let d = pa[c].abs_diff(pb[c]);
                        max = max.max(d);
                        sum += u64::from(d);
                    }
                }
            }
            let n = u64::from(w * h * 4).max(1);
            let (ink_a, centre_a) = ink_and_centroid(reference, a, ref_bg);
            let (ink_b, centre_b) = ink_and_centroid(ours, b, our_bg);
            total += sum;
            count += n;
            worst = worst.max(max);
            cells.push(CellDiff {
                row,
                column,
                ch,
                max,
                mean: sum as f64 / n as f64,
                ink: if ink_a > 0.0 { ink_b / ink_a } else { 1.0 },
                shift: centre_b - centre_a,
            });
        }
    }
    let montage = montage(reference, &ref_grid, ours, &our_grid, sample);
    Ok(Report {
        background: ref_bg,
        foreground: reference.get(ref_grid.left, ref_grid.top),
        reference: ref_grid,
        ours: our_grid,
        max: worst,
        mean: total as f64 / count.max(1) as f64,
        cells,
        montage,
    })
}

fn montage(
    reference: &Image,
    ref_grid: &Grid,
    ours: &Image,
    our_grid: &Grid,
    sample: &Sample,
) -> Image {
    let width = (ref_grid.cell_width * sample.columns as f64).round() as u32;
    let height = (ref_grid.cell_height * sample.rows.len() as f64).round() as u32;
    let a = reference.crop(ref_grid.left, ref_grid.top, width, height);
    let b = ours.crop(our_grid.left, our_grid.top, width, height);
    let mut out = Image::new(width, height * 3, [0, 0, 0, 255]);
    for y in 0..height {
        for x in 0..width {
            let pa = if x < a.width && y < a.height {
                a.get(x, y)
            } else {
                [0; 4]
            };
            let pb = if x < b.width && y < b.height {
                b.get(x, y)
            } else {
                [0; 4]
            };
            out.set(x, y, [pa[0], pa[1], pa[2], 255]);
            out.set(x, y + height, [pb[0], pb[1], pb[2], 255]);
            let d = [0, 1, 2].map(|c| (u32::from(pa[c].abs_diff(pb[c])) * 4).min(255) as u8);
            out.set(x, y + 2 * height, [d[0], d[1], d[2], 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_image(left: u32, top: u32, cell: (u32, u32), size: (usize, usize)) -> Image {
        let width = left * 2 + cell.0 * size.0 as u32;
        let height = top * 2 + cell.1 * size.1 as u32;
        let mut image = Image::new(width, height, [20, 20, 20, 255]);
        for (cx, cy) in [(0, 0), (size.0 as u32 - 1, size.1 as u32 - 1)] {
            for y in 0..cell.1 {
                for x in 0..cell.0 {
                    image.set(
                        left + cx * cell.0 + x,
                        top + cy * cell.1 + y,
                        [250, 250, 250, 255],
                    );
                }
            }
        }
        image
    }

    // Exercises finding the text grid from the corner blocks.
    // Simulates a screenshot with 6 px of padding around a 4x3 grid of
    // 10x21 cells.
    #[test]
    fn finds_the_grid_from_its_corner_blocks() {
        // Draw the two corner blocks of a 4x3 grid.
        let image = grid_image(6, 6, (10, 21), (4, 3));
        // The grid starts at the padding and has the cells' size.
        let grid = find_grid(&image, 4, 3).unwrap();
        assert_eq!((grid.left, grid.top), (6, 6));
        assert_eq!((grid.cell_width, grid.cell_height), (10.0, 21.0));
    }

    // Exercises the check that a screenshot holds the marks.
    // Simulates an empty screenshot.
    #[test]
    fn refuses_a_screenshot_without_marks() {
        // A plain black image has no blocks to find.
        let image = Image::new(50, 50, [0, 0, 0, 255]);
        assert_eq!(find_grid(&image, 4, 3).unwrap_err().kind(), kind::NO_MARKS);
    }

    // Exercises comparing a screenshot with itself.
    // Simulates identical images, which differ nowhere.
    #[test]
    fn finds_no_difference_between_equal_images() {
        // Compare a 4x3 grid with itself.
        let sample = Sample::parse("\u{2588}  \u{2588}\n    \n\u{2588}  \u{2588}\n");
        let image = grid_image(6, 6, (10, 21), (4, 3));
        let report = compare(&image, &image, &sample).unwrap();
        // Nothing differs, every cell is reported, and the montage stacks
        // three copies of the grid.
        assert_eq!(report.max, 0);
        assert_eq!(report.cells.len(), 12);
        assert_eq!(report.montage.height, 3 * 63);
    }

    // Exercises the per-cell numbers on images that differ.
    // Simulates a glyph drawn one pixel further right in our shot, and a
    // background drawn more transparent.
    #[test]
    fn measures_a_moved_glyph_and_a_changed_alpha() {
        // A 2x10 bar in cell (1, 1), one pixel further right in ours.
        let sample = Sample::parse("\u{2588}  \u{2588}\n x  \n\u{2588}  \u{2588}\n");
        let mut reference = grid_image(6, 6, (10, 21), (4, 3));
        let mut ours = reference.clone();
        for y in 0..10 {
            for x in 0..2 {
                reference.set(6 + 10 + 3 + x, 6 + 21 + 5 + y, [250, 250, 250, 255]);
                ours.set(6 + 10 + 4 + x, 6 + 21 + 5 + y, [250, 250, 250, 255]);
            }
        }
        let report = compare(&reference, &ours, &sample).unwrap();
        // The cell keeps its ink but moves its centre by one pixel.
        let cell = report
            .cells
            .iter()
            .find(|c| (c.row, c.column) == (1, 1))
            .unwrap();
        assert_eq!(cell.ch, 'x');
        assert!((cell.ink - 1.0).abs() < 1e-9);
        assert!((cell.shift - 1.0).abs() < 1e-9);
        assert_eq!(cell.max, 230);
        // A background with less alpha shows up although its color is the
        // same.
        let mut faded = reference.clone();
        for y in 0..faded.height {
            for x in 0..faded.width {
                if faded.get(x, y) == [20, 20, 20, 255] {
                    faded.set(x, y, [20, 20, 20, 186]);
                }
            }
        }
        let report = compare(&reference, &faded, &sample).unwrap();
        assert_eq!(report.max, 69);
    }
}
