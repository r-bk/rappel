use crate::{Corner, FontStyle, Fonts, Glyph, Placed, Quadrant, Rect, Rgba, Ring};

#[derive(Default)]
pub(crate) struct Layer {
    pub(crate) fills: Vec<Rect>,
    pub(crate) corners: Vec<Corner>,
    pub(crate) rings: Vec<Ring>,
}

impl Layer {
    pub(crate) fn clear(&mut self) {
        self.fills.clear();
        self.corners.clear();
        self.rings.clear();
    }

    pub(crate) fn fill(&mut self, (x, y): (i32, i32), (width, height): (i32, i32), color: Rgba) {
        if width > 0 && height > 0 {
            self.fills.push(Rect {
                x,
                y,
                width: width as u32,
                height: height as u32,
                color,
            });
        }
    }

    pub(crate) fn corner(
        &mut self,
        (x, y): (i32, i32),
        radius: i32,
        center: Quadrant,
        outside: bool,
        color: Rgba,
    ) {
        if radius > 0 {
            self.corners.push(Corner {
                x,
                y,
                radius: radius as u32,
                center,
                outside,
                color,
            });
        }
    }

    pub(crate) fn ring(
        &mut self,
        (x, y): (i32, i32),
        size: i32,
        thickness: i32,
        (start, sweep): (f32, f32),
        color: Rgba,
    ) {
        if size > 0 && thickness > 0 && sweep > 0.0 {
            self.rings.push(Ring {
                x,
                y,
                size: size as u32,
                thickness: thickness.min(size / 2) as u32,
                start: start.rem_euclid(1.0),
                sweep: sweep.min(1.0),
                color,
            });
        }
    }

    pub(crate) fn rounded(
        &mut self,
        (x, y): (i32, i32),
        (width, height): (i32, i32),
        radius: i32,
        color: Rgba,
    ) {
        let r = radius.min(width / 2).min(height / 2).max(0);
        self.fill((x + r, y), (width - 2 * r, height), color);
        self.fill((x, y + r), (r, height - 2 * r), color);
        self.fill((x + width - r, y + r), (r, height - 2 * r), color);
        self.corner((x, y), r, Quadrant::BottomRight, false, color);
        self.corner((x + width - r, y), r, Quadrant::BottomLeft, false, color);
        self.corner((x, y + height - r), r, Quadrant::TopRight, false, color);
        self.corner(
            (x + width - r, y + height - r),
            r,
            Quadrant::TopLeft,
            false,
            color,
        );
    }

    pub(crate) fn flip(&mut self, height: i32) {
        for rect in &mut self.fills {
            rect.y = height - rect.y - rect.height as i32;
        }
        for ring in &mut self.rings {
            ring.y = height - ring.y - ring.size as i32;
            ring.start = (0.5 - ring.start - ring.sweep).rem_euclid(1.0);
        }
        for corner in &mut self.corners {
            corner.y = height - corner.y - corner.radius as i32;
            corner.center = match corner.center {
                Quadrant::TopLeft => Quadrant::BottomLeft,
                Quadrant::TopRight => Quadrant::BottomRight,
                Quadrant::BottomLeft => Quadrant::TopLeft,
                Quadrant::BottomRight => Quadrant::TopRight,
            };
        }
    }

    pub(crate) fn shift(&mut self, left: i32) {
        for rect in &mut self.fills {
            rect.x += left;
        }
        for corner in &mut self.corners {
            corner.x += left;
        }
        for ring in &mut self.rings {
            ring.x += left;
        }
    }
}

pub(crate) struct Line {
    pub(crate) x: i32,
    pub(crate) baseline: i32,
    pub(crate) end: i32,
    pub(crate) color: Rgba,
    pub(crate) fade: i32,
}

impl Line {
    pub(crate) fn place(
        &self,
        fonts: &mut Fonts,
        scale: f64,
        text: &str,
        placed: &mut Vec<Placed>,
        glyphs: &mut Vec<Glyph>,
    ) -> f64 {
        self.place_in(fonts, scale, FontStyle::Regular, text, placed, glyphs)
    }

    pub(crate) fn place_in(
        &self,
        fonts: &mut Fonts,
        scale: f64,
        style: FontStyle,
        text: &str,
        placed: &mut Vec<Placed>,
        glyphs: &mut Vec<Glyph>,
    ) -> f64 {
        let room = f64::from(self.end - self.x);
        if room <= 0.0 {
            return 0.0;
        }
        let pen = shape(fonts, (scale, style), text, (room, self.baseline), placed);
        let cut = pen > room;
        let fade = f64::from(self.fade.max(1));
        for glyph in placed.drain(..) {
            let x = self.x + glyph.x;
            if x + glyph.bitmap.width as i32 > self.end || x < 0 {
                continue;
            }
            let mut color = self.color;
            if cut {
                let middle = f64::from(x) + f64::from(glyph.bitmap.width) / 2.0;
                let left = (f64::from(self.end) - middle) / fade;
                color.a = (f64::from(color.a) * left.clamp(0.0, 1.0)).round() as u8;
            }
            glyphs.push(Glyph {
                x,
                y: glyph.y,
                key: glyph.key,
                bitmap: glyph.bitmap,
                color,
            });
        }
        pen
    }
}

pub(crate) fn measure(
    fonts: &mut Fonts,
    scale: f64,
    text: &str,
    room: f64,
    placed: &mut Vec<Placed>,
) -> f64 {
    measure_in(fonts, scale, FontStyle::Regular, text, room, placed)
}

pub(crate) fn measure_in(
    fonts: &mut Fonts,
    scale: f64,
    style: FontStyle,
    text: &str,
    room: f64,
    placed: &mut Vec<Placed>,
) -> f64 {
    let pen = shape(fonts, (scale, style), text, (room, 0), placed);
    let ink = placed
        .iter()
        .map(|glyph| glyph.x + glyph.bitmap.width as i32)
        .max()
        .unwrap_or(0);
    placed.clear();
    pen.max(f64::from(ink))
}

fn shape(
    fonts: &mut Fonts,
    (scale, style): (f64, FontStyle),
    text: &str,
    (room, baseline): (f64, i32),
    placed: &mut Vec<Placed>,
) -> f64 {
    placed.clear();
    let mut pen = 0.0;
    let mut bytes = [0; 4];
    for ch in text.chars().take(room as usize + 1) {
        if pen > room {
            break;
        }
        let ch = ch.encode_utf8(&mut bytes);
        let before = placed.len();
        match fonts.place(scale, ch, style, (pen, baseline), placed) {
            Ok(advance) => pen += advance,
            Err(_) => placed.truncate(before),
        }
    }
    pen
}

pub(crate) fn half(color: Rgba) -> Rgba {
    Rgba {
        a: color.a.div_ceil(2),
        ..color
    }
}

pub(crate) fn device(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}
