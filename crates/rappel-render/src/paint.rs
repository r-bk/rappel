use std::f32::consts::PI;

use rappel_text::Format;
use rappel_ui::{Area, Corner, Quadrant, Rgba, Ring, Row, Shadow, WindowFrame};

use crate::{premultiplied, window_frame};

#[derive(Default)]
pub struct Painter {
    framing: Option<Framing>,
}

impl Painter {
    pub fn paint(
        &mut self,
        canvas: &mut [u8],
        (width, height): (u32, u32),
        background: Rgba,
        frame: Option<&WindowFrame<'_>>,
        rows: &[Row<'_>],
    ) {
        let pixels = (width as usize) * (height as usize);
        let len = (pixels * 4).min(canvas.len());
        let canvas = &mut canvas[..len];
        let framing = match frame {
            Some(frame) => {
                let fits = |framing: &Framing| framing.fits((width, height), background, frame);
                if !self.framing.as_ref().is_some_and(fits) {
                    self.framing = Some(Framing::new((width, height), background, frame));
                }
                self.framing.as_ref()
            }
            None => {
                self.framing = None;
                None
            }
        };
        match framing {
            Some(framing) => canvas.copy_from_slice(&framing.base[..len]),
            None => {
                let fill = bgra(premultiplied(background));
                for pixel in canvas.as_chunks_mut::<4>().0 {
                    *pixel = fill;
                }
            }
        }
        let mut target = Target {
            canvas,
            width,
            height,
        };
        for row in rows {
            paint_row(&mut target, row);
        }
        for touch in framing.iter().flat_map(|framing| &framing.touches) {
            let Some(pixel) = target.canvas.get_mut(touch.at..touch.at + 4) else {
                continue;
            };
            let old =
                [pixel[2], pixel[1], pixel[0], pixel[3]].map(|value| f32::from(value) / 255.0);
            let new: [f32; 4] = std::array::from_fn(|c| touch.add[c] + old[c] * touch.keep);
            pixel.copy_from_slice(&bgra(new));
        }
    }
}

fn paint_row(target: &mut Target<'_>, row: &Row<'_>) {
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
        paint_corner(target, row.y, corner);
    }
    for ring in row.rings {
        paint_ring(target, row.y, ring);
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
                let (color, coverage) = match bitmap.format {
                    Format::Gray => (color, [f32::from(data[0]) / 255.0; 3]),
                    Format::Lcd => (color, [0, 1, 2].map(|c| f32::from(data[c]) / 255.0)),
                    Format::Color => (
                        std::array::from_fn(|c| f32::from(data[c]) / 255.0 * color[3]),
                        [1.0; 3],
                    ),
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

struct Framing {
    size: (u32, u32),
    background: Rgba,
    area: Area,
    radius: u32,
    shadows: Vec<Shadow>,
    outline: Option<(u32, Rgba)>,
    base: Vec<u8>,
    touches: Vec<Touch>,
}

struct Touch {
    at: usize,
    add: [f32; 4],
    keep: f32,
}

impl Framing {
    fn new((width, height): (u32, u32), background: Rgba, frame: &WindowFrame<'_>) -> Self {
        let mut effect = Effect {
            width,
            height,
            add: vec![[0.0; 4]; (width as usize) * (height as usize)],
            keep: vec![1.0; (width as usize) * (height as usize)],
        };
        effect.shade(frame);
        let fill = bgra(premultiplied(background));
        let area = frame.area;
        let inside = |at: u32, start: i32, length: u32| {
            let at = i64::from(at);
            at >= i64::from(start) && at < i64::from(start) + i64::from(length)
        };
        let mut base = Vec::with_capacity(effect.add.len() * 4);
        let mut touches = Vec::new();
        for (i, (&add, &keep)) in effect.add.iter().zip(&effect.keep).enumerate() {
            let (x, y) = ((i % width as usize) as u32, (i / width as usize) as u32);
            if !(inside(x, area.x, area.width) && inside(y, area.y, area.height)) {
                base.extend(bgra(add));
                continue;
            }
            base.extend(fill);
            if keep != 1.0 || add != [0.0; 4] {
                touches.push(Touch {
                    at: i * 4,
                    add,
                    keep,
                });
            }
        }
        Framing {
            size: (width, height),
            background,
            area,
            radius: frame.radius,
            shadows: frame.shadows.to_vec(),
            outline: frame.outline,
            base,
            touches,
        }
    }

    fn fits(&self, size: (u32, u32), background: Rgba, frame: &WindowFrame<'_>) -> bool {
        self.size == size
            && self.background == background
            && self.area == frame.area
            && self.radius == frame.radius
            && self.shadows == frame.shadows
            && self.outline == frame.outline
    }
}

struct Effect {
    width: u32,
    height: u32,
    add: Vec<[f32; 4]>,
    keep: Vec<f32>,
}

impl Effect {
    fn index(&self, (x, y): (i32, i32)) -> Option<usize> {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
            return None;
        };
        (x < self.width && y < self.height)
            .then(|| (y as usize) * (self.width as usize) + x as usize)
    }

    fn scale(&mut self, at: (i32, i32), by: f32) {
        if let Some(i) = self.index(at) {
            self.add[i] = self.add[i].map(|value| value * by);
            self.keep[i] *= by;
        }
    }

    fn blend(&mut self, at: (i32, i32), color: [f32; 4], coverage: f32) {
        if let Some(i) = self.index(at) {
            let kept = 1.0 - color[3] * coverage;
            self.add[i] = std::array::from_fn(|c| color[c] * coverage + self.add[i][c] * kept);
            self.keep[i] *= kept;
        }
    }

    fn shade(&mut self, frame: &WindowFrame<'_>) {
        let Some((bounds, radius)) = window_frame::shape(frame) else {
            return;
        };
        let [x, y, width, height] = bounds;
        if radius > 0.0 {
            for (left, top) in [
                (x, y),
                (x + width - radius, y),
                (x, y + height - radius),
                (x + width - radius, y + height - radius),
            ] {
                for at in covered([left, top, radius, radius]) {
                    self.scale(at, inside(center(at), bounds, radius));
                }
            }
        }
        for shadow in frame.shadows.iter().rev() {
            if shadow.color.a == 0 {
                continue;
            }
            let sigma = shadow.blur.max(0.0) / 2.0;
            let reach = (3.0 * sigma + shadow.spread.max(0.0)).ceil() + 1.0;
            let cast = [x, y + shadow.down, width, height];
            let spread = grown(cast, shadow.spread);
            let corner = if radius > 0.0 {
                radius + shadow.spread
            } else {
                0.0
            };
            let color = premultiplied(shadow.color);
            let quads = window_frame::around(cast, reach, radius.max(shadow.down.abs()));
            for at in quads.into_iter().flatten().flat_map(covered) {
                let p = center(at);
                let outside = 1.0 - inside(p, bounds, radius);
                if outside <= 0.0 {
                    continue;
                }
                let d = distance_to(p, spread, corner);
                let falloff = if sigma > 0.0 {
                    0.5 - 0.5 * erf(d / (sigma * std::f32::consts::SQRT_2))
                } else {
                    (0.5 - d).clamp(0.0, 1.0)
                };
                self.blend(at, color, falloff * outside);
            }
        }
        if let Some((line, color)) = frame.outline
            && line > 0
            && color.a > 0
        {
            let line = line as f32;
            let within = grown(bounds, -line);
            let color = premultiplied(color);
            let quads = window_frame::around(bounds, 0.0, radius.max(line));
            for at in quads.into_iter().flatten().flat_map(covered) {
                let p = center(at);
                let inner = inside(p, within, (radius - line).max(0.0));
                self.blend(at, color, inside(p, bounds, radius) - inner);
            }
        }
    }
}

fn covered([x, y, width, height]: [f32; 4]) -> impl Iterator<Item = (i32, i32)> {
    let span =
        |start: f32, length: f32| (start - 0.5).ceil() as i32..(start + length - 0.5).ceil() as i32;
    let columns = span(x, width);
    span(y, height).flat_map(move |row| columns.clone().map(move |column| (column, row)))
}

fn center((x, y): (i32, i32)) -> (f32, f32) {
    (x as f32 + 0.5, y as f32 + 0.5)
}

fn inside(p: (f32, f32), bounds: [f32; 4], radius: f32) -> f32 {
    (0.5 - distance_to(p, bounds, radius)).clamp(0.0, 1.0)
}

fn distance_to((x, y): (f32, f32), [left, top, width, height]: [f32; 4], radius: f32) -> f32 {
    let (half_x, half_y) = (width / 2.0, height / 2.0);
    let r = radius.min(half_x).min(half_y);
    let qx = (x - left - half_x).abs() - half_x + r;
    let qy = (y - top - half_y).abs() - half_y + r;
    let (ox, oy) = (qx.max(0.0), qy.max(0.0));
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

fn erf(x: f32) -> f32 {
    let x = f64::from(x);
    let a = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * a);
    let poly = ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736)
        * t
        + 0.254_829_592)
        * t;
    (x.signum() * (1.0 - poly * (-a * a).exp())) as f32
}

fn grown([x, y, width, height]: [f32; 4], by: f32) -> [f32; 4] {
    [x - by, y - by, width + 2.0 * by, height + 2.0 * by]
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

fn paint_ring(target: &mut Target<'_>, top: i32, ring: &Ring) {
    let color = premultiplied(ring.color);
    let radius = ring.size as f32 / 2.0;
    let thickness = ring.thickness as f32;
    let span = 2.0 * PI * (radius - thickness / 2.0).max(1.0);
    let top = top.saturating_add(ring.y);
    for y in 0..ring.size {
        for x in 0..ring.size {
            let (dx, dy) = (x as f32 + 0.5 - radius, y as f32 + 0.5 - radius);
            let d = dx.hypot(dy);
            let band = (radius - d + 0.5).clamp(0.0, 1.0)
                * (d - (radius - thickness) + 0.5).clamp(0.0, 1.0);
            let coverage = if ring.sweep >= 1.0 {
                band
            } else {
                let mut t = (dx.atan2(-dy) / (2.0 * PI) - ring.start).rem_euclid(1.0);
                if t > (ring.sweep + 1.0) / 2.0 {
                    t -= 1.0;
                }
                band * (t * span + 0.5).clamp(0.0, 1.0)
                    * ((ring.sweep - t) * span + 0.5).clamp(0.0, 1.0)
            };
            let at = (
                ring.x.saturating_add_unsigned(x),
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
    fn pixel(&mut self, (x, y): (i32, i32)) -> Option<&mut [u8]> {
        let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
            return None;
        };
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = ((y as usize) * (self.width as usize) + x as usize) * 4;
        self.canvas.get_mut(at..at + 4)
    }

    fn blend(&mut self, at: (i32, i32), color: [f32; 4], coverage: [f32; 3]) {
        let Some(pixel) = self.pixel(at) else {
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
    // past the right edge, glyphs of gray and subpixel coverage, one of
    // them outside the canvas, and a color glyph.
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
            glyph(3, 1, Format::Color, vec![100, 50, 0, 128], WHITE),
        ];
        let rows = [Row {
            id: 0,
            y: 1,
            damaged: true,
            backgrounds: &backgrounds,
            corners: &[],
            rings: &[],
            glyphs: &glyphs,
            decorations: &[],
            graphs: &[],
            samples: &[],
        }];
        Painter::default().paint(&mut canvas, (width, height), BLACK, None, &rows);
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
        // A color glyph keeps its own premultiplied colors, over black.
        assert_eq!(pixel(&canvas, width, 3, 2), [0, 50, 100, 255]);
        // A translucent background stays premultiplied.
        let mut clear = vec![0; 4];
        Painter::default().paint(&mut clear, (1, 1), Rgba { a: 128, ..WHITE }, None, &[]);
        assert_eq!(clear, [128, 128, 128, 128]);
    }

    // Exercises the frame that a painter keeps between paints.
    // Simulates the About window repainted for the pointer: a window of 12
    // by 8 px inside a margin of 4 px, with round corners, a blurred shadow
    // and an outline, painted under one row and then another, then without
    // the focus, whose shadow is lighter, over another background, on a
    // larger surface, with smaller corners and without the outline.
    #[test]
    fn keeps_the_frame_of_a_window_between_paints() {
        let area = Area {
            x: 4,
            y: 4,
            width: 12,
            height: 8,
        };
        let shadow = |a: u8| Shadow {
            down: 0.0,
            blur: 4.0,
            spread: 1.0,
            color: Rgba { a, ..BLACK },
        };
        let (focused, unfocused) = ([shadow(38)], [shadow(20)]);
        let line = Some((1, Rgba { a: 18, ..WHITE }));
        let frame = |shadows, radius, outline| WindowFrame {
            area,
            radius,
            shadows,
            outline,
        };
        let fill = |color: Rgba| {
            [Rect {
                x: 4,
                y: 4,
                width: 12,
                height: 3,
                color,
            }]
        };
        let gray = Rgba::opaque(0x40, 0x40, 0x40);
        let (light, dark) = (fill(WHITE), fill(gray));
        let row = |backgrounds| Row {
            id: 0,
            y: 0,
            damaged: true,
            backgrounds,
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        };
        let painted = |painter: &mut Painter,
                       ((width, height), background): ((u32, u32), Rgba),
                       frame: &WindowFrame,
                       backgrounds| {
            let mut canvas = vec![0; (width * height * 4) as usize];
            let rows = [row(backgrounds)];
            painter.paint(&mut canvas, (width, height), background, Some(frame), &rows);
            canvas
        };
        let (small, large) = ((20, 16), (24, 20));
        let mut kept = Painter::default();
        for (surface, frame, backgrounds) in [
            ((small, BLACK), frame(&focused, 3, line), &light),
            ((small, BLACK), frame(&focused, 3, line), &dark),
            ((small, BLACK), frame(&unfocused, 3, line), &dark),
            ((small, gray), frame(&unfocused, 3, line), &dark),
            ((large, gray), frame(&unfocused, 3, line), &dark),
            ((large, gray), frame(&unfocused, 2, line), &dark),
            ((large, gray), frame(&unfocused, 2, None), &dark),
        ] {
            // A painter that kept the frame of earlier paints paints what a
            // new one does, over the new row, and with the new shadow,
            // background, size, corners and outline.
            let again = painted(&mut kept, surface, &frame, backgrounds);
            let new = painted(&mut Painter::default(), surface, &frame, backgrounds);
            assert_eq!(again, new);
        }
        // The corner of the window shows the shadow alone, over a clear
        // margin, and the row inside the window keeps its color.
        let canvas = painted(&mut kept, (small, BLACK), &frame(&focused, 3, line), &light);
        let corner = pixel(&canvas, small.0, 4, 4);
        assert!(corner[3] > 0 && corner[3] < 40, "{corner:?}");
        assert_eq!(pixel(&canvas, small.0, 0, 0), [0; 4]);
        assert_eq!(pixel(&canvas, small.0, 10, 5), [255; 4]);
    }

    // Exercises the rings of a row on the CPU.
    // Simulates a white ring 12 px across and 3 px thick whose part runs
    // from the top a quarter turn clockwise, on a row 2 px down, over
    // black, and a whole ring of the same size beside it.
    #[test]
    fn paints_rings_by_their_distance_and_their_turn() {
        let (width, height) = (24, 14);
        let mut canvas = vec![0; 24 * 14 * 4];
        let ring = |x, sweep| Ring {
            x,
            y: 0,
            size: 12,
            thickness: 3,
            start: 0.0,
            sweep,
            color: WHITE,
        };
        let rings = [ring(0, 0.25), ring(12, 1.0)];
        let rows = [Row {
            id: 0,
            y: 2,
            damaged: true,
            backgrounds: &[],
            corners: &[],
            rings: &rings,
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        }];
        Painter::default().paint(&mut canvas, (width, height), BLACK, None, &rows);
        // The part covers the band halfway along it, and leaves the band
        // at its left and its bottom, and its center, bare.
        assert_eq!(pixel(&canvas, width, 9, 4), [255, 255, 255, 255]);
        assert_eq!(pixel(&canvas, width, 1, 8), [0, 0, 0, 255]);
        assert_eq!(pixel(&canvas, width, 6, 12), [0, 0, 0, 255]);
        assert_eq!(pixel(&canvas, width, 6, 8), [0, 0, 0, 255]);
        // At the top, where the part starts, it covers the pixel right of
        // the line of its start and leaves the one left of it.
        let (left, right) = (
            pixel(&canvas, width, 5, 3)[0],
            pixel(&canvas, width, 6, 3)[0],
        );
        assert!(left < 50 && right > 200, "{left} {right}");
        // The whole ring covers its band on every side.
        for (x, y) in [(18, 3), (22, 8), (18, 12), (13, 8)] {
            assert_eq!(pixel(&canvas, width, x, y), [255, 255, 255, 255], "{x} {y}");
        }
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
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        }];
        Painter::default().paint(&mut canvas, (width, height), BLACK, None, &rows);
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
