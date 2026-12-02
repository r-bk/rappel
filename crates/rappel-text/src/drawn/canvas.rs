use zeno::{Command, Mask, Stroke};

use crate::{Bitmap, Format};

pub(super) struct Canvas {
    pub(super) width: u32,
    pub(super) height: u32,
    pad_x: u32,
    pad_y: u32,
    stride: usize,
    rows: usize,
    data: Vec<u8>,
}

impl Canvas {
    pub(super) fn new(width: u32, height: u32) -> Canvas {
        let (pad_x, pad_y) = (width / 4, height / 4);
        let stride = (width + 2 * pad_x) as usize;
        let rows = (height + 2 * pad_y) as usize;
        Canvas {
            width,
            height,
            pad_x,
            pad_y,
            stride,
            rows,
            data: vec![0; stride * rows],
        }
    }

    pub(super) fn rect(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, alpha: u8) {
        let column = |x: i32| (i64::from(x) + i64::from(self.pad_x)).clamp(0, self.stride as i64);
        let row = |y: i32| (i64::from(y) + i64::from(self.pad_y)).clamp(0, self.rows as i64);
        let (left, right) = (column(x0.min(x1)) as usize, column(x0.max(x1)) as usize);
        let (top, bottom) = (row(y0.min(y1)) as usize, row(y0.max(y1)) as usize);
        for y in top..bottom {
            self.data[y * self.stride + left..y * self.stride + right].fill(alpha);
        }
    }

    pub(super) fn fill(&mut self, path: &[Command]) {
        self.paint(Mask::new(path), 255);
    }

    pub(super) fn fill_shade(&mut self, path: &[Command], alpha: u8) {
        self.paint(Mask::new(path), alpha);
    }

    pub(super) fn stroke(&mut self, path: &[Command], width: f32) {
        let mut mask = Mask::new(path);
        mask.style(Stroke::new(width));
        self.paint(mask, 255);
    }

    pub(super) fn cut(&mut self, path: &[Command]) {
        let coverage = self.coverage(Mask::new(path));
        for (pixel, cover) in self.data.iter_mut().zip(coverage) {
            *pixel = ((u32::from(*pixel) * (255 - u32::from(cover)) + 127) / 255) as u8;
        }
    }

    fn paint(&mut self, mask: Mask<'_, '_, &[Command]>, alpha: u8) {
        let coverage = self.coverage(mask);
        for (pixel, cover) in self.data.iter_mut().zip(coverage) {
            let cover = (u32::from(cover) * u32::from(alpha) + 127) / 255;
            let under = u32::from(*pixel) * (255 - cover);
            *pixel = (cover + (under + 127) / 255) as u8;
        }
    }

    fn coverage(&self, mut mask: Mask<'_, '_, &[Command]>) -> Vec<u8> {
        let mut coverage = vec![0; self.data.len()];
        mask.size(self.stride as u32, self.rows as u32)
            .offset([self.pad_x as f32, self.pad_y as f32])
            .render_into(&mut coverage, None);
        coverage
    }

    pub(super) fn invert(&mut self) {
        for alpha in &mut self.data {
            *alpha = 255 - *alpha;
        }
        self.clip_to_cell();
    }

    pub(super) fn clip_to_cell(&mut self) {
        let columns = self.pad_x as usize..(self.pad_x + self.width) as usize;
        let rows = self.pad_y as usize..(self.pad_y + self.height) as usize;
        for (y, row) in self.data.chunks_exact_mut(self.stride).enumerate() {
            for (x, alpha) in row.iter_mut().enumerate() {
                if !rows.contains(&y) || !columns.contains(&x) {
                    *alpha = 0;
                }
            }
        }
    }

    pub(super) fn flip_horizontal(&mut self) {
        for row in self.data.chunks_exact_mut(self.stride) {
            row.reverse();
        }
    }

    pub(super) fn into_bitmap(self) -> Bitmap {
        let lit_row = |y: usize| {
            self.data[y * self.stride..(y + 1) * self.stride]
                .iter()
                .any(|&alpha| alpha != 0)
        };
        let Some(top) = (0..self.rows).find(|&y| lit_row(y)) else {
            return Bitmap::empty(Format::Gray);
        };
        let bottom = (0..self.rows).rfind(|&y| lit_row(y)).unwrap_or(top) + 1;
        let lit_column = |x: usize| (top..bottom).any(|y| self.data[y * self.stride + x] != 0);
        let left = (0..self.stride).find(|&x| lit_column(x)).unwrap_or(0);
        let right = (0..self.stride).rfind(|&x| lit_column(x)).unwrap_or(left) + 1;
        let data = (top..bottom)
            .flat_map(|y| &self.data[y * self.stride + left..y * self.stride + right])
            .copied()
            .collect();
        Bitmap {
            format: Format::Gray,
            width: (right - left) as u32,
            height: (bottom - top) as u32,
            left: left as i32 - self.pad_x as i32,
            top: self.pad_y as i32 - top as i32,
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises the rectangles of a canvas.
    // Simulates a box that starts left of a cell of 8x16 px and ends past
    // its bottom, with its corners given in the wrong order.
    #[test]
    fn fills_rectangles_from_the_top_left_of_the_cell() {
        // Fill 3 px left of the cell to 2 px right of its left edge, from
        // 14 px down to 2 px past its bottom.
        let mut canvas = Canvas::new(8, 16);
        canvas.rect(2, 18, -3, 14, 255);
        let bitmap = canvas.into_bitmap();
        // The padding of a quarter of the cell keeps 2 of the 3 px left of
        // it and all of the rows below it.
        assert_eq!((bitmap.left, bitmap.top), (-2, -14));
        assert_eq!((bitmap.width, bitmap.height), (4, 4));
        assert!(bitmap.data.iter().all(|&alpha| alpha == 255));
    }

    // Exercises the paths of a canvas and how they blend.
    // Simulates a half-covered rectangle under a line 1 px thick that
    // overlaps it, in a cell of 8x8 px.
    #[test]
    fn paints_paths_over_what_the_canvas_holds() {
        // Fill the left half of the top row at half coverage, then stroke
        // a line along that row from 2 px to 6 px.
        let mut canvas = Canvas::new(8, 8);
        canvas.rect(0, 0, 4, 1, 128);
        let path = [
            Command::MoveTo([2.0, 0.5].into()),
            Command::LineTo([6.0, 0.5].into()),
        ];
        canvas.stroke(&path, 1.0);
        let bitmap = canvas.into_bitmap();
        // The line lands in the cell's coordinates, and covers what lies
        // under it; the rest keeps its half coverage.
        assert_eq!((bitmap.left, bitmap.top), (0, 0));
        assert_eq!(bitmap.data, [128, 128, 255, 255, 255, 255]);
    }

    // Exercises the mirror image of a canvas.
    // Simulates a box at the left edge of a cell of 8x8 px that reaches
    // into the margin on the left.
    #[test]
    fn flips_drawings_around_the_middle_of_the_cell() {
        // Fill from 1 px left of the cell to 3 px into it, then flip.
        let mut canvas = Canvas::new(8, 8);
        canvas.rect(-1, 0, 3, 1, 255);
        canvas.flip_horizontal();
        // The box now ends 1 px right of the cell and starts 3 px into it
        // from the right.
        let bitmap = canvas.into_bitmap();
        assert_eq!((bitmap.left, bitmap.width), (5, 4));
    }

    // Exercises the inverse of a canvas.
    // Simulates a box that covers the left half of a cell of 8x8 px and
    // reaches into the margin, inverted.
    #[test]
    fn inverts_the_cell_and_drops_the_margin() {
        // Fill from 2 px left of the cell to its middle, then invert.
        let mut canvas = Canvas::new(8, 8);
        canvas.rect(-2, 0, 4, 8, 255);
        canvas.invert();
        // The right half of the cell is left, and nothing outside it.
        let bitmap = canvas.into_bitmap();
        assert_eq!((bitmap.left, bitmap.top), (4, 0));
        assert_eq!((bitmap.width, bitmap.height), (4, 8));
    }

    // Exercises a canvas on which nothing is drawn.
    // Simulates a glyph that leaves a cell empty.
    #[test]
    fn gives_an_empty_bitmap_for_an_empty_canvas() {
        let bitmap = Canvas::new(8, 16).into_bitmap();
        assert_eq!(bitmap, Bitmap::empty(Format::Gray));
    }
}
