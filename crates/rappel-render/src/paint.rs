use rappel_text::Format;
use rappel_ui::{Corner, Quadrant, Rgba, Row};

use crate::premultiplied;

pub fn paint(canvas: &mut [u8], width: u32, height: u32, background: Rgba, rows: &[Row<'_>]) {
    let pixels = (width as usize) * (height as usize);
    let len = (pixels * 4).min(canvas.len());
    let canvas = &mut canvas[..len];
    let fill = bgra(premultiplied(background));
    for pixel in canvas.as_chunks_mut::<4>().0 {
        *pixel = fill;
    }
    let mut target = Target {
        canvas,
        width,
        height,
    };
    for row in rows {
        for rect in row.backgrounds {
            let color = premultiplied(rect.color);
            let top = row.y.saturating_add(rect.y);
            for y in 0..rect.height {
                for x in 0..rect.width {
                    let at = (
                        rect.x.saturating_add_unsigned(x),
                        top.saturating_add_unsigned(y),
                    );
                    target.blend(at, color, [1.0; 3]);
                }
            }
        }
        for corner in row.corners {
            paint_corner(&mut target, row.y, corner);
        }
        for glyph in row.glyphs {
            let color = premultiplied(glyph.color);
            let bitmap = &glyph.bitmap;
            let channels = bitmap.format.bytes_per_pixel();
            let top = row.y.saturating_add(glyph.y);
            for y in 0..bitmap.height {
                for x in 0..bitmap.width {
                    let at = ((y * bitmap.width + x) as usize) * channels;
                    let Some(data) = bitmap.data.get(at..at + channels) else {
                        continue;
                    };
                    let coverage = match bitmap.format {
                        Format::Gray => [f32::from(data[0]) / 255.0; 3],
                        Format::Lcd => [0, 1, 2].map(|c| f32::from(data[c]) / 255.0),
                    };
                    let at = (
                        glyph.x.saturating_add_unsigned(x),
                        top.saturating_add_unsigned(y),
                    );
                    target.blend(at, color, coverage);
                }
            }
        }
    }
}

fn paint_corner(target: &mut Target<'_>, top: i32, corner: &Corner) {
    let color = premultiplied(corner.color);
    let radius = corner.radius as f32;
    let (right, bottom) = match corner.center {
        Quadrant::TopLeft => (false, false),
        Quadrant::TopRight => (true, false),
        Quadrant::BottomLeft => (false, true),
        Quadrant::BottomRight => (true, true),
    };
    let center = (
        if right { radius } else { 0.0 },
        if bottom { radius } else { 0.0 },
    );
    let top = top.saturating_add(corner.y);
    for y in 0..corner.radius {
        for x in 0..corner.radius {
            let (dx, dy) = (x as f32 + 0.5 - center.0, y as f32 + 0.5 - center.1);
            let inside = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            let coverage = if corner.outside { 1.0 - inside } else { inside };
            let at = (
                corner.x.saturating_add_unsigned(x),
                top.saturating_add_unsigned(y),
            );
            target.blend(at, color, [coverage; 3]);
        }
    }
}

struct Target<'a> {
    canvas: &'a mut [u8],
    width: u32,
    height: u32,
}

impl Target<'_> {
    fn blend(&mut self, (x, y): (i32, i32), color: [f32; 4], coverage: [f32; 3]) {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
            return;
        };
        if x >= self.width || y >= self.height {
            return;
        }
        let at = ((y as usize) * (self.width as usize) + x as usize) * 4;
        let Some(pixel) = self.canvas.get_mut(at..at + 4) else {
            return;
        };
        let old = [pixel[2], pixel[1], pixel[0], pixel[3]].map(|value| f32::from(value) / 255.0);
        let mask = [coverage[0], coverage[1], coverage[2], coverage[1]];
        let new: [f32; 4] =
            std::array::from_fn(|c| color[c] * mask[c] + old[c] * (1.0 - color[3] * mask[c]));
        pixel.copy_from_slice(&bgra(new));
    }
}

fn bgra([r, g, b, a]: [f32; 4]) -> [u8; 4] {
    [b, g, r, a].map(|value| (value * 255.0).round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use rappel_text::Bitmap;
    use rappel_ui::{Glyph, Rect};

    use super::*;

    const WHITE: Rgba = Rgba::opaque(0xff, 0xff, 0xff);
    const BLACK: Rgba = Rgba::opaque(0, 0, 0);

    fn pixel(canvas: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * width + x) * 4) as usize;
        canvas[at..at + 4].try_into().unwrap()
    }

    fn glyph(x: i32, y: i32, format: Format, data: Vec<u8>, color: Rgba) -> Glyph {
        Glyph {
            x,
            y,
            key: None,
            bitmap: Rc::new(Bitmap {
                format,
                width: 1,
                height: 1,
                left: 0,
                top: 0,
                data,
            }),
            color,
        }
    }

    // Exercises the CPU painter of the About window.
    // Simulates a background, a row below the top with a rect that reaches
    // past the right edge, and glyphs of gray and subpixel coverage, one of
    // them outside the canvas.
    #[test]
    fn paints_rows_into_premultiplied_bgra() {
        let (width, height) = (4, 3);
        let mut canvas = vec![0; 4 * 4 * 3];
        let backgrounds = [Rect {
            x: 2,
            y: 0,
            width: 5,
            height: 1,
            color: Rgba::opaque(0x10, 0x20, 0x30),
        }];
        let glyphs = [
            glyph(0, 0, Format::Gray, vec![128], WHITE),
            glyph(1, 1, Format::Lcd, vec![255, 0, 255], WHITE),
            glyph(9, 9, Format::Gray, vec![255], WHITE),
        ];
        let rows = [Row {
            id: 0,
            y: 1,
            damaged: true,
            backgrounds: &backgrounds,
            corners: &[],
            glyphs: &glyphs,
            decorations: &[],
        }];
        paint(&mut canvas, width, height, BLACK, &rows);
        // The background fills the canvas, in blue, green, red, alpha.
        assert_eq!(pixel(&canvas, width, 0, 0), [0, 0, 0, 255]);
        // The rect sits on its row and is cut at the right edge.
        assert_eq!(pixel(&canvas, width, 2, 1), [0x30, 0x20, 0x10, 255]);
        assert_eq!(pixel(&canvas, width, 3, 1), [0x30, 0x20, 0x10, 255]);
        assert_eq!(pixel(&canvas, width, 2, 0), [0, 0, 0, 255]);
        // Gray coverage blends white over black by half.
        assert_eq!(pixel(&canvas, width, 0, 1), [128, 128, 128, 255]);
        // Subpixel coverage blends each channel by its own coverage.
        assert_eq!(pixel(&canvas, width, 1, 2), [255, 0, 255, 255]);
        // A translucent background stays premultiplied.
        let mut clear = vec![0; 4];
        paint(&mut clear, 1, 1, Rgba { a: 128, ..WHITE }, &[]);
        assert_eq!(clear, [128, 128, 128, 128]);
    }

    // Exercises the corners of a row on the CPU.
    // Simulates a white quarter of a disc of radius 4 whose center is the
    // top left corner of its box, and the rest of a box of radius 4 whose
    // center is its bottom right corner, on a row 2 px down, over black.
    #[test]
    fn paints_corners_by_their_distance_from_the_center() {
        let (width, height) = (8, 6);
        let mut canvas = vec![0; 8 * 6 * 4];
        let corners = [
            Corner {
                x: 0,
                y: 0,
                radius: 4,
                center: Quadrant::TopLeft,
                outside: false,
                color: WHITE,
            },
            Corner {
                x: 4,
                y: 0,
                radius: 4,
                center: Quadrant::BottomRight,
                outside: true,
                color: WHITE,
            },
        ];
        let rows = [Row {
            id: 0,
            y: 2,
            damaged: true,
            backgrounds: &[],
            corners: &corners,
            glyphs: &[],
            decorations: &[],
        }];
        paint(&mut canvas, width, height, BLACK, &rows);
        // Near its center the quarter covers the pixel, at the arc a part
        // of it, and beyond the arc none.
        assert_eq!(pixel(&canvas, width, 0, 2), [255, 255, 255, 255]);
        let arc = pixel(&canvas, width, 2, 5)[0];
        assert!(arc > 0 && arc < 255, "{arc}");
        assert_eq!(pixel(&canvas, width, 3, 5), [0, 0, 0, 255]);
        // The rest of the box covers the corner far from its center and
        // leaves the pixel at the center bare.
        assert_eq!(pixel(&canvas, width, 4, 2), [255, 255, 255, 255]);
        assert_eq!(pixel(&canvas, width, 7, 5), [0, 0, 0, 255]);
        // The row above the corners stays black.
        assert_eq!(pixel(&canvas, width, 0, 1), [0, 0, 0, 255]);
    }
}
