use std::rc::Rc;

use rappel_text::{Error, GlyphKey, draw};

use crate::{Area, FontStyle, Fonts, Glyph, Placed, Rect, Rgba, Row, StripColors};

const HEIGHT: f64 = 37.0;
const BUTTON: f64 = 30.0;
const BUTTON_TOP: f64 = 3.0;
const BUTTON_RIGHT: f64 = 4.0;
const ICON: f64 = 10.0;
const PADDING: f64 = 12.0;
const LINE: f64 = 1.0;
const CLOSE: char = '\u{2573}';

struct Shown {
    fonts: u64,
    scale: f64,
    left: i32,
    width: u32,
    focused: bool,
    colors: StripColors,
    title: String,
}

pub struct StripView {
    title: String,
    focused: bool,
    colors: StripColors,
    shown: Option<Shown>,
    damaged: bool,
    backgrounds: Vec<Rect>,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl StripView {
    pub fn new(title: &str, focused: bool, colors: StripColors) -> Self {
        StripView {
            title: title.to_owned(),
            focused,
            colors,
            shown: None,
            damaged: true,
            backgrounds: Vec::new(),
            glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn height(scale: f64) -> u32 {
        device(HEIGHT, scale).max(1) as u32
    }

    pub fn min_width(scale: f64) -> u32 {
        device(BUTTON + 2.0 * BUTTON_RIGHT, scale).max(1) as u32
    }

    pub fn close_button(scale: f64, width: u32) -> Area {
        let size = device(BUTTON, scale).max(1) as u32;
        Area {
            x: width as i32 - device(BUTTON_RIGHT, scale) - size as i32,
            y: device(BUTTON_TOP, scale),
            width: size,
            height: size,
        }
    }

    pub fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn set_colors(&mut self, colors: StripColors) {
        self.colors = colors;
    }

    pub fn row(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        (left, top): (i32, i32),
        width: u32,
    ) -> Result<Row<'_>, Error> {
        let fonts_id = fonts.id();
        self.damaged = !self.shown.as_ref().is_some_and(|shown| {
            shown.fonts == fonts_id
                && shown.scale == scale
                && shown.left == left
                && shown.width == width
                && shown.focused == self.focused
                && shown.colors == self.colors
                && shown.title == self.title
        });
        if self.damaged {
            let mut title = self
                .shown
                .take()
                .map(|shown| shown.title)
                .unwrap_or_default();
            self.lay_out(fonts, scale, width)?;
            for rect in &mut self.backgrounds {
                rect.x += left;
            }
            for glyph in &mut self.glyphs {
                glyph.x += left;
            }
            title.clone_from(&self.title);
            self.shown = Some(Shown {
                fonts: fonts_id,
                scale,
                left,
                width,
                focused: self.focused,
                colors: self.colors,
                title,
            });
        }
        Ok(Row {
            id: 0,
            y: top,
            damaged: self.damaged,
            backgrounds: &self.backgrounds,
            corners: &[],
            glyphs: &self.glyphs,
            decorations: &[],
        })
    }

    fn lay_out(&mut self, fonts: &mut Fonts, scale: f64, width: u32) -> Result<(), Error> {
        let height = Self::height(scale);
        let colors = self.colors;
        let (background, color) = if self.focused {
            (colors.background, colors.foreground)
        } else {
            (
                colors.backdrop,
                Rgba {
                    a: colors.foreground.a.div_ceil(2),
                    ..colors.foreground
                },
            )
        };
        let line = device(LINE, scale).max(1) as u32;
        self.backgrounds.clear();
        self.backgrounds.extend([
            Rect {
                x: 0,
                y: 0,
                width,
                height,
                color: background,
            },
            Rect {
                x: 0,
                y: height.saturating_sub(line) as i32,
                width,
                height: line.min(height),
                color: colors.line,
            },
        ]);
        self.glyphs.clear();
        let button = Self::close_button(scale, width);
        let padding = device(PADDING, scale);
        let cell = fonts.cell(scale)?;
        let baseline = (height as i32 - cell.height as i32) / 2 + cell.ascent as i32;
        let end = button.x - padding;
        let room = f64::from(end - padding);
        self.placed.clear();
        let mut pen = 0.0;
        let mut text = [0; 4];
        for ch in self.title.chars() {
            if pen > room {
                break;
            }
            let ch = ch.encode_utf8(&mut text);
            let before = self.placed.len();
            let at = (pen, baseline);
            match fonts.place(scale, ch, FontStyle::Bold, at, &mut self.placed) {
                Ok(advance) => pen += advance,
                Err(_) => self.placed.truncate(before),
            }
        }
        let centered = ((f64::from(width) - pen) / 2.0).round() as i32;
        let left = centered.min(end - pen.ceil() as i32).max(padding);
        self.glyphs.extend(
            self.placed
                .drain(..)
                .map(|glyph| Glyph {
                    x: left + glyph.x,
                    y: glyph.y,
                    key: glyph.key,
                    bitmap: glyph.bitmap,
                    color,
                })
                .filter(|glyph| glyph.x + glyph.bitmap.width as i32 <= end),
        );
        let icon = device(ICON, scale).max(1) as u32;
        let bitmap = Rc::new(draw(CLOSE, icon, icon));
        let inset = (button.width as i32 - icon as i32) / 2;
        self.glyphs.push(Glyph {
            x: button.x + inset + bitmap.left,
            y: button.y + inset - bitmap.top,
            key: Some(GlyphKey::drawn(CLOSE, icon, icon)),
            bitmap,
            color,
        });
        Ok(())
    }
}

fn device(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

#[cfg(test)]
mod tests {
    use rappel_text::{Discovery, RasterKind};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Theme};

    fn colors() -> StripColors {
        Theme::gnome(ColorScheme::Dark, None, false).strip
    }

    fn fonts() -> Option<Fonts> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        Some(Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap())
    }

    // Exercises the layout of the strip of window mode.
    // Simulates a window 400 px wide at scale 1 whose shell set a short
    // title; skipped when fontconfig is missing.
    #[test]
    fn lays_out_the_title_and_the_close_button() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let cell = fonts.cell(1.0).unwrap();
        let mut strip = StripView::new("abc", true, colors());
        let row = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        // The strip fills its 37 px with its background, at the top, and
        // draws its line along its bottom edge.
        assert_eq!((row.y, row.damaged), (0, true));
        let fill = Rect {
            x: 0,
            y: 0,
            width: 400,
            height: 37,
            color: colors().background,
        };
        let line = Rect {
            x: 0,
            y: 36,
            width: 400,
            height: 1,
            color: colors().line,
        };
        assert_eq!(row.backgrounds, [fill, line]);
        // The title comes first, in the middle of the strip, and the cross
        // of the close button last.
        let (cross, title) = row.glyphs.split_last().unwrap();
        assert_eq!(title.len(), 3);
        let middle = 200 - (3 * cell.width as i32) / 2;
        assert!((title[0].x - middle).abs() <= 2);
        assert!(title.iter().all(|glyph| glyph.color == colors().foreground));
        // The cross is drawn in code in a box of 10 px in the middle of
        // the button, which is 30 px wide and 4 px from the right edge.
        let button = StripView::close_button(1.0, 400);
        assert_eq!(
            button,
            Area {
                x: 366,
                y: 3,
                width: 30,
                height: 30,
            }
        );
        // The narrowest strip leaves 4 px on both sides of the button.
        assert_eq!(StripView::min_width(1.0), 38);
        assert_eq!(cross.key, Some(GlyphKey::drawn(CLOSE, 10, 10)));
        assert_eq!(*cross.bitmap, draw(CLOSE, 10, 10));
        let (left, top) = (cross.bitmap.left, cross.bitmap.top);
        assert_eq!((cross.x, cross.y), (376 + left, 13 - top));
    }

    // Exercises the place of the strip in the scene.
    // Simulates the strip of a window inside a margin of 12 px, which moves
    // it 12 px down and to the right, and then a margin that goes, as when
    // the window is maximized.
    #[test]
    fn lays_out_the_strip_at_its_place() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut strip = StripView::new("abc", true, colors());
        let at = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        let (x, cross) = (at.backgrounds[0].x, at.glyphs.last().unwrap().x);
        // Inside the margin the strip lies 12 px lower and further right,
        // with all it holds, and is laid out again.
        let placed = strip.row(&mut fonts, 1.0, (12, 12), 400).unwrap();
        assert!(placed.damaged);
        assert_eq!(placed.y, 12);
        assert_eq!(placed.backgrounds[0].x, x + 12);
        assert_eq!(placed.glyphs.last().unwrap().x, cross + 12);
        // Back at the edge of the window, it lies where it was.
        let back = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        assert_eq!((back.y, back.backgrounds[0].x), (0, x));
    }

    // Exercises a title too long for the strip.
    // Simulates a title of 100 letters in a window 400 px wide, and one of
    // 100,000, as a program may set: the title starts at the padding on
    // the left and stops before the close button, and the strip places no
    // more of it than fits.
    #[test]
    fn cuts_a_long_title_before_the_close_button() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let end = StripView::close_button(1.0, 400).x - 12;
        let mut strip = StripView::new(&"a".repeat(100), true, colors());
        let row = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        let (_, title) = row.glyphs.split_last().unwrap();
        let shown = title.len();
        assert!(shown > 0 && shown < 100);
        assert!((12..14).contains(&title[0].x));
        assert!(
            title
                .iter()
                .all(|glyph| glyph.x + glyph.bitmap.width as i32 <= end)
        );
        // A huge title shows as many letters, and the strip stops placing
        // them one past the room.
        strip.set_title(&"a".repeat(100_000));
        strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        assert!(strip.placed.capacity() <= 2 * shown + 2);
        assert_eq!(strip.glyphs.len(), shown + 1);
    }

    // Exercises the strip of a window that opens without the focus.
    // Simulates a window that GNOME Shell maps behind another.
    #[test]
    fn starts_in_the_look_of_the_focus_it_is_given() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut strip = StripView::new("rappel", false, colors());
        let row = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        assert_eq!(row.backgrounds[0].color, colors().backdrop);
        assert!(row.glyphs.iter().all(|glyph| glyph.color.a == 128));
    }

    // Exercises the strip in the light style.
    // Simulates a window in the light style that has the focus, then
    // loses it.
    #[test]
    fn takes_the_colors_of_the_light_header_bar() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let light = Theme::gnome(ColorScheme::Light, None, false).strip;
        let mut strip = StripView::new("rappel", true, light);
        // The title keeps the translucent foreground of the header bar, and
        // the line its shade at half its opacity.
        let row = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        assert_eq!(row.backgrounds[0].color, Rgba::opaque(0xff, 0xff, 0xff));
        assert_eq!(row.backgrounds[1].color, light.line);
        assert!(
            row.glyphs
                .iter()
                .all(|glyph| glyph.color == light.foreground)
        );
        // Without the focus the title fades to half of its opacity.
        strip.set_focus(false);
        let row = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        assert_eq!(row.backgrounds[0].color, Rgba::opaque(0xfa, 0xfa, 0xfb));
        assert!(row.glyphs.iter().all(|glyph| glyph.color.a == 102));
    }

    // Exercises when the strip is laid out again.
    // Simulates frames with nothing new, a new title, the same title set
    // again, the loss of the focus, a wider window, another scale and new
    // fonts.
    #[test]
    fn lays_out_the_strip_again_only_when_it_changes() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut strip = StripView::new("rappel", true, colors());
        let fonts = &mut fonts;
        let damaged = |strip: &mut StripView, fonts: &mut Fonts, scale, width| {
            strip.row(fonts, scale, (0, 0), width).unwrap().damaged
        };
        // The first frame lays the strip out, and the next one keeps it.
        assert!(damaged(&mut strip, fonts, 1.0, 400));
        assert!(!damaged(&mut strip, fonts, 1.0, 400));
        // A new title lays it out again, the same one does not.
        strip.set_title("vim");
        assert!(damaged(&mut strip, fonts, 1.0, 400));
        strip.set_title("vim");
        assert!(!damaged(&mut strip, fonts, 1.0, 400));
        // Without the focus the strip darkens and its title and cross fade
        // to half.
        strip.set_focus(false);
        assert!(damaged(&mut strip, fonts, 1.0, 400));
        let row = strip.row(fonts, 1.0, (0, 0), 400).unwrap();
        assert_eq!(row.backgrounds[0].color, colors().backdrop);
        assert!(row.glyphs.iter().all(|glyph| glyph.color.a == 128));
        // New colors lay it out again.
        let light = Theme::gnome(ColorScheme::Light, None, false).strip;
        strip.set_colors(light);
        assert!(damaged(&mut strip, fonts, 1.0, 400));
        assert!(!damaged(&mut strip, fonts, 1.0, 400));
        // A new width or scale lays it out again, twice as tall at scale 2,
        // with a line 2 px thick.
        assert!(damaged(&mut strip, fonts, 1.0, 500));
        assert!(damaged(&mut strip, fonts, 2.0, 500));
        let row = strip.row(fonts, 2.0, (0, 0), 500).unwrap();
        assert_eq!(row.backgrounds[0].height, 74);
        assert_eq!((row.backgrounds[1].y, row.backgrounds[1].height), (72, 2));
        // New fonts lay it out again, and the same fonts again do not.
        let mut renewed =
            Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap();
        assert!(damaged(&mut strip, &mut renewed, 2.0, 500));
        assert!(!damaged(&mut strip, &mut renewed, 2.0, 500));
    }
}
