use std::f32::consts::FRAC_1_SQRT_2;

use super::{canvas::Canvas, legacy::circle_path, powerline::polygon};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Search,
}

pub(super) fn draw(icon: Icon, canvas: &mut Canvas) {
    match icon {
        Icon::Search => search(canvas),
    }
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
}
