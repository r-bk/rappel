use std::ops::Range;

use rappel_text::Error;

use crate::{
    Area, FontStyle, Fonts, Glyph, Placed, Popup, Rgba, Row, WindowFrame,
    popover::FADE,
    shapes::{Layer, Line, device},
};

const PADDING_X: f64 = 10.0;
const PADDING_Y: f64 = 6.0;
const BORDER: f64 = 1.0;
const RADIUS: f64 = 9.0;
const MAX_TEXT: f64 = 480.0;
const MAX_LINES: usize = 12;
const CURSOR: f64 = 16.0;
const ANCHOR: f64 = 4.0;
const BACKGROUND: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 6,
    a: 204,
};
const OUTLINE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 26,
};
const TEXT: Rgba = Rgba::opaque(255, 255, 255);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geometry {
    scale: f64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    text: i32,
}

impl Geometry {
    fn new(
        scale: f64,
        (left, top): (i32, i32),
        (text, line): (i32, i32),
        bounds: Area,
    ) -> Geometry {
        let text = text.min(device(MAX_TEXT, scale)).max(0);
        let border = device(BORDER, scale).max(1);
        let width = text + 2 * (device(PADDING_X, scale) + border);
        let height = line + 2 * (device(PADDING_Y, scale) + border);
        let anchor = device(ANCHOR, scale);
        let cursor = device(CURSOR, scale);
        let center = left - anchor + cursor / 2;
        let right = bounds.x + bounds.width as i32 - width;
        let x = (center - width / 2).min(right).max(bounds.x);
        let below = top - anchor + cursor;
        let bottom = bounds.y + bounds.height as i32;
        let y = if below + height <= bottom {
            below
        } else {
            (top - anchor - height).max(bounds.y)
        };
        Geometry {
            scale,
            x,
            y,
            width,
            height,
            text,
        }
    }
}

pub struct TooltipView {
    text: String,
    at: (i32, i32),
    wrapped: Option<(u64, f64)>,
    lines: Vec<Range<usize>>,
    width: i32,
    geometry: Option<Geometry>,
    damaged: bool,
    layer: Layer,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl Default for TooltipView {
    fn default() -> Self {
        Self::new()
    }
}

impl TooltipView {
    pub fn new() -> Self {
        TooltipView {
            text: String::new(),
            at: (0, 0),
            wrapped: None,
            lines: Vec::new(),
            width: 0,
            geometry: None,
            damaged: true,
            layer: Layer::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn show(&mut self, text: &str, at: (i32, i32)) -> bool {
        let renamed = self.text != text;
        if renamed {
            text.clone_into(&mut self.text);
            self.wrapped = None;
        }
        let moved = self.at != at;
        self.damaged |= moved;
        self.at = at;
        renamed || moved
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        bounds: Area,
    ) -> Result<Popup<'_>, Error> {
        let cell = fonts.cell(scale)?;
        if self.wrapped != Some((fonts.id(), scale)) {
            self.wrapped = Some((fonts.id(), scale));
            self.wrap(fonts, scale);
            self.damaged = true;
        }
        let height = self.lines.len() as i32 * cell.height as i32;
        let geometry = Geometry::new(scale, self.at, (self.width, height), bounds);
        let damaged = self.damaged || self.geometry != Some(geometry);
        if damaged {
            self.damaged = false;
            self.geometry = Some(geometry);
            self.layer.clear();
            let (x, y) = (geometry.x, geometry.y);
            let radius = device(RADIUS, scale);
            self.layer.rounded(
                (x, y),
                (geometry.width, geometry.height),
                radius,
                BACKGROUND,
            );
            let border = device(BORDER, scale).max(1);
            let left = x + border + device(PADDING_X, scale);
            let top = y + border + device(PADDING_Y, scale);
            self.glyphs.clear();
            for (place, range) in self.lines.iter().enumerate() {
                let line = Line {
                    x: left,
                    baseline: top + place as i32 * cell.height as i32 + cell.ascent as i32,
                    end: left + geometry.text,
                    color: TEXT,
                    fade: device(FADE, scale).max(1),
                };
                let text = self.text.get(range.clone()).unwrap_or("");
                line.place(fonts, scale, text, &mut self.placed, &mut self.glyphs);
            }
        }
        Ok(Popup {
            frame: WindowFrame {
                area: Area {
                    x: geometry.x,
                    y: geometry.y,
                    width: geometry.width.max(0) as u32,
                    height: geometry.height.max(0) as u32,
                },
                radius: device(RADIUS, scale).max(0) as u32,
                shadows: &[],
                outline: Some((device(BORDER, scale).max(1) as u32, OUTLINE)),
            },
            rows: vec![Row {
                id: 17,
                y: 0,
                damaged,
                backgrounds: &self.layer.fills,
                corners: &self.layer.corners,
                rings: &self.layer.rings,
                glyphs: &self.glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            }],
        })
    }

    fn wrap(&mut self, fonts: &mut Fonts, scale: f64) {
        let room = f64::from(device(MAX_TEXT, scale));
        let mut bytes = [0; 4];
        let placed = &mut self.placed;
        let advances = self.text.char_indices().map(|(at, ch)| {
            placed.clear();
            let ch_text = ch.encode_utf8(&mut bytes);
            let advance = fonts
                .place(scale, ch_text, FontStyle::Regular, (0.0, 0), placed)
                .unwrap_or(0.0);
            (at, advance)
        });
        let (lines, width) = wrap(advances, self.text.len(), room, MAX_LINES);
        self.placed.clear();
        self.lines = lines;
        self.width = width.ceil() as i32;
    }
}

fn wrap(
    advances: impl IntoIterator<Item = (usize, f64)>,
    len: usize,
    room: f64,
    most: usize,
) -> (Vec<Range<usize>>, f64) {
    let mut lines = Vec::new();
    let (mut start, mut pen, mut widest) = (0, 0.0f64, 0.0f64);
    for (at, advance) in advances {
        if pen + advance > room && at > start {
            if lines.len() + 1 == most {
                widest = room;
                break;
            }
            lines.push(start..at);
            widest = widest.max(pen);
            (start, pen) = (at, 0.0);
        }
        pen += advance;
    }
    lines.push(start..len);
    (lines, widest.max(pen).min(room))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAND: Area = Area {
        x: 0,
        y: 0,
        width: 800,
        height: 400,
    };

    // Exercises the place of the tooltip, as GTK places one under the
    // pointer: below a box of 16 px whose corner lies 4 px above and left
    // of the pointer, centered on it, above it where there is no room
    // below, and inside the band.
    // Simulates a link hovered in the middle of the band, near its bottom
    // and near its left and right edges, and a text too long for a
    // tooltip.
    #[test]
    fn places_the_tooltip_under_the_pointer() {
        // A text 100 px wide in lines of 18 px takes 10 px of padding at
        // the sides, 6 px at the top and bottom and a border of 1 px.
        let geometry = Geometry::new(1.0, (400, 200), (100, 18), BAND);
        assert_eq!(
            (geometry.x, geometry.y, geometry.width, geometry.height),
            (404 - 61, 212, 122, 32)
        );
        // Near the bottom it goes above the pointer.
        let geometry = Geometry::new(1.0, (400, 390), (100, 18), BAND);
        assert_eq!(geometry.y, 390 - 4 - 32);
        // Near the edges it slides inside the band.
        assert_eq!(Geometry::new(1.0, (5, 200), (100, 18), BAND).x, 0);
        assert_eq!(Geometry::new(1.0, (795, 200), (100, 18), BAND).x, 800 - 122);
        // Lines are at most 480 px wide.
        let geometry = Geometry::new(1.0, (400, 200), (2000, 18), BAND);
        assert_eq!((geometry.text, geometry.width), (480, 502));
        // At scale 2 every size doubles.
        let geometry = Geometry::new(
            2.0,
            (800, 400),
            (200, 36),
            Area {
                width: 1600,
                height: 800,
                ..BAND
            },
        );
        assert_eq!(
            (geometry.y, geometry.width, geometry.height),
            (424, 244, 64)
        );
    }

    // Exercises the lines of a long tooltip: the text breaks where a line
    // would pass 480 px, anywhere, since a URI has no spaces, into at most
    // 12 lines, the last of which holds the rest, and no character is
    // measured past the one that fills the last line.
    // Simulates characters of 10 px, a text that fits, one of two lines and
    // one far too long.
    #[test]
    fn wraps_a_long_text() {
        let advances = |count: usize| (0..count).map(|at| (at, 10.0));
        // A text that fits takes one line.
        let (lines, width) = wrap(advances(30), 30, 480.0, 12);
        assert_eq!(
            (lines.len(), lines.first().cloned(), width),
            (1, Some(0..30), 300.0)
        );
        // A longer one breaks at 480 px.
        let (lines, width) = wrap(advances(60), 60, 480.0, 12);
        assert_eq!((lines, width), (vec![0..48, 48..60], 480.0));
        // A far longer one takes 12 lines, the last with the rest, and
        // only its first 577 characters are measured: 11 lines of 48, 48
        // more and the one that passes the last line.
        let mut measured = 0;
        let counted = advances(1000).inspect(|_| measured += 1);
        let (lines, width) = wrap(counted, 1000, 480.0, 12);
        assert_eq!(lines.len(), 12);
        assert_eq!(lines[11], 528..1000);
        assert_eq!(width, 480.0);
        assert_eq!(measured, 577);
        // An empty text is one empty line.
        let (lines, width) = wrap([], 0, 480.0, 12);
        assert_eq!(
            (lines.len(), lines.first().cloned(), width),
            (1, Some(0..0), 0.0)
        );
    }
}
