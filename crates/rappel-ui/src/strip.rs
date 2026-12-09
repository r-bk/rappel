use rappel_text::Error;

use crate::{
    Area, FontStyle, Fonts, Glyph, Placed, Row, StripColors,
    controls::{self, BUTTON, EDGE, Look},
    shapes::{Layer, half},
};

const HEIGHT: f64 = 37.0;
const PADDING: f64 = 12.0;
const LINE: f64 = 1.0;

struct Shown {
    fonts: u64,
    scale: f64,
    left: i32,
    width: u32,
    focused: bool,
    hover: bool,
    pressed: bool,
    colors: StripColors,
    title: String,
}

pub struct StripView {
    title: String,
    focused: bool,
    hover: bool,
    pressed: bool,
    colors: StripColors,
    shown: Option<Shown>,
    damaged: bool,
    layer: Layer,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl StripView {
    pub fn new(title: &str, focused: bool, colors: StripColors) -> Self {
        StripView {
            title: title.to_owned(),
            focused,
            hover: false,
            pressed: false,
            colors,
            shown: None,
            damaged: true,
            layer: Layer::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn height(scale: f64) -> u32 {
        device(HEIGHT, scale).max(1) as u32
    }

    pub fn min_width(scale: f64) -> u32 {
        device(BUTTON + 2.0 * EDGE, scale).max(1) as u32
    }

    pub fn close_button(scale: f64, width: u32) -> Area {
        let size = device(BUTTON, scale).max(1);
        Area {
            x: width as i32 - device(EDGE, scale) - size,
            y: device(((HEIGHT - BUTTON) / 2.0).floor(), scale),
            width: size as u32,
            height: size as u32,
        }
    }

    pub fn set_title(&mut self, title: &str) {
        title.clone_into(&mut self.title);
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn set_hover(&mut self, hover: bool) {
        self.hover = hover;
    }

    pub fn set_pressed(&mut self, pressed: bool) {
        self.pressed = pressed;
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
                && shown.hover == self.hover
                && shown.pressed == self.pressed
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
            self.layer.shift(left);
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
                hover: self.hover,
                pressed: self.pressed,
                colors: self.colors,
                title,
            });
        }
        Ok(Row {
            id: 0,
            y: top,
            damaged: self.damaged,
            backgrounds: &self.layer.fills,
            corners: &self.layer.corners,
            rings: &self.layer.rings,
            glyphs: &self.glyphs,
            decorations: &[],
            graphs: &[],
            samples: &[],
        })
    }

    fn lay_out(&mut self, fonts: &mut Fonts, scale: f64, width: u32) -> Result<(), Error> {
        let height = Self::height(scale);
        let colors = self.colors;
        let (background, color) = if self.focused {
            (colors.background, colors.foreground)
        } else {
            (colors.backdrop, half(colors.foreground))
        };
        let line = device(LINE, scale).max(1) as u32;
        let wide = i32::try_from(width).unwrap_or(i32::MAX);
        self.layer.clear();
        self.layer.fill((0, 0), (wide, height as i32), background);
        self.layer.fill(
            (0, height.saturating_sub(line) as i32),
            (wide, line.min(height) as i32),
            colors.line,
        );
        self.glyphs.clear();
        let button = Self::close_button(scale, width);
        let look = Look {
            hover: self.hover,
            pressed: self.pressed,
            focused: self.focused,
        };
        let at = (button.x, button.y);
        controls::disc(&mut self.layer, at, scale, colors.buttons, look, background);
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
        controls::cross(&mut self.glyphs, at, scale, color);
        Ok(())
    }
}

fn device(logical: f64, scale: f64) -> i32 {
    (logical * scale).round() as i32
}

#[cfg(test)]
mod tests {
    use rappel_text::{Discovery, GlyphKey, RasterKind, draw};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Rect, Rgba, Theme, theme};

    const CLOSE: char = '\u{2573}';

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
        // The close button is a window button of window mode: 34 px wide,
        // 7 px from the right edge and in the middle of the strip, with the
        // odd pixel below it; a disc of 24 px in the foreground at 10% over
        // the strip, and a cross drawn in code in a box of 8 px in the
        // middle.
        let button = StripView::close_button(1.0, 400);
        assert_eq!(
            button,
            Area {
                x: 359,
                y: 1,
                width: 34,
                height: 34,
            }
        );
        let fill = theme::over(colors().buttons.rest, colors().background);
        let disc: Vec<_> = row
            .corners
            .iter()
            .map(|corner| (corner.x, corner.y, corner.radius, corner.color))
            .collect();
        assert_eq!(
            disc,
            [
                (364, 6, 12, fill),
                (376, 6, 12, fill),
                (364, 18, 12, fill),
                (376, 18, 12, fill)
            ]
        );
        assert_eq!(cross.key, Some(GlyphKey::drawn(CLOSE, 8, 8)));
        assert_eq!(*cross.bitmap, draw(CLOSE, 8, 8));
        let (left, top) = (cross.bitmap.left, cross.bitmap.top);
        assert_eq!((cross.x, cross.y), (372 + left, 14 - top));
        // The narrowest strip leaves 7 px on both sides of the button.
        assert_eq!(StripView::min_width(1.0), 48);
        // At scale 2 every size doubles: the button is 68 px wide, 14 px
        // from the right edge and 2 px from the top.
        let button = StripView::close_button(2.0, 800);
        assert_eq!((button.x, button.y, button.width), (718, 2, 68));
    }

    // Exercises the states of the close button.
    // Simulates the pointer over the button, a press on it, a window
    // without the focus, and high contrast; skipped when fontconfig is
    // missing.
    #[test]
    fn shows_the_close_button_under_the_pointer_and_pressed() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let disc = |strip: &mut StripView, fonts: &mut Fonts| -> Vec<(u32, Rgba)> {
            let row = strip.row(fonts, 1.0, (0, 0), 400).unwrap();
            row.corners
                .iter()
                .step_by(4)
                .map(|corner| (corner.radius, corner.color))
                .collect()
        };
        let colors = colors();
        let over = |fill| theme::over(fill, colors.background);
        let mut strip = StripView::new("rappel", true, colors);
        // The disc takes the foreground at 15% under the pointer and at
        // 30% while pressed, as the window buttons.
        strip.set_hover(true);
        assert_eq!(
            disc(&mut strip, &mut fonts),
            [(12, over(colors.buttons.hover))]
        );
        strip.set_pressed(true);
        assert_eq!(
            disc(&mut strip, &mut fonts),
            [(12, over(colors.buttons.active))]
        );
        // Without the focus the disc and the cross take half their
        // opacity, over the backdrop, as the window buttons do.
        strip.set_hover(false);
        strip.set_pressed(false);
        strip.set_focus(false);
        let backdrop = theme::over(half(colors.buttons.rest), colors.backdrop);
        assert_eq!(disc(&mut strip, &mut fonts), [(12, backdrop)]);
        let row = strip.row(&mut fonts, 1.0, (0, 0), 400).unwrap();
        assert_eq!(row.glyphs.last().unwrap().color, half(colors.foreground));
        // With high contrast the disc gets a ring of 1 px in the border
        // color.
        let high = Theme::gnome(ColorScheme::Dark, None, true).strip;
        let mut strip = StripView::new("rappel", true, high);
        let inner = theme::over(high.buttons.rest, high.background);
        let ring = theme::over(high.buttons.ring, inner);
        assert_eq!(disc(&mut strip, &mut fonts), [(12, ring), (11, inner)]);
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
    // again, the loss of the focus, the pointer over the close button and
    // a press on it, a wider window, another scale and new fonts.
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
        // The pointer over the close button and a press on it lay it out
        // again.
        strip.set_hover(true);
        assert!(damaged(&mut strip, fonts, 1.0, 400));
        strip.set_pressed(true);
        assert!(damaged(&mut strip, fonts, 1.0, 400));
        assert!(!damaged(&mut strip, fonts, 1.0, 400));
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
