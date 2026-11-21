use rappel_text::Error;

use crate::{
    AboutColors, Area, FontStyle, Fonts, Glyph, Placed, Rect, Rgba, Row, StripView, Theme,
    shapes::Layer,
};

const PADDING_X: f64 = 32.0;
const PADDING_Y: f64 = 24.0;
const MIN_WIDTH: f64 = 360.0;
const LINE: f64 = 1.0;
const PILL_X: f64 = 18.0;
const PILL_Y: f64 = 3.0;
const PILL_GAP: f64 = 3.0;
const TOAST_LEFT: f64 = 18.0;
const TOAST_RIGHT: f64 = 12.0;
const TOAST_Y: f64 = 6.0;
const TOAST_BOTTOM: f64 = 24.0;
const TOAST: &str = "Copied to clipboard";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AboutLine {
    pub label: String,
    pub value: Option<String>,
}

pub struct AboutView {
    lines: Vec<AboutLine>,
    color: Rgba,
    border: Rgba,
    colors: AboutColors,
    strip: StripView,
    hover: Option<usize>,
    pressed: Option<usize>,
    toast: bool,
    buttons: Vec<(usize, Area)>,
    body: Layer,
    glyphs: Vec<Glyph>,
    notice: Layer,
    notice_glyphs: Vec<Glyph>,
    edges: Vec<Rect>,
    placed: Vec<Placed>,
}

impl AboutView {
    pub fn new(title: &str, lines: Vec<AboutLine>, theme: &Theme) -> Self {
        AboutView {
            lines,
            color: theme.palette.foreground,
            border: theme.strip.line,
            colors: theme.about,
            strip: StripView::new(title, false, theme.strip),
            hover: None,
            pressed: None,
            toast: false,
            buttons: Vec::new(),
            body: Layer::default(),
            glyphs: Vec::new(),
            notice: Layer::default(),
            notice_glyphs: Vec::new(),
            edges: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn set_theme(&mut self, theme: &Theme) {
        self.color = theme.palette.foreground;
        self.border = theme.strip.line;
        self.colors = theme.about;
        self.strip.set_colors(theme.strip);
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.strip.set_focus(focused);
    }

    pub fn set_close_hover(&mut self, hover: bool) {
        self.strip.set_hover(hover);
    }

    pub fn set_close_pressed(&mut self, pressed: bool) {
        self.strip.set_pressed(pressed);
    }

    pub fn set_hover(&mut self, hover: Option<usize>) {
        self.hover = hover;
    }

    pub fn set_pressed(&mut self, pressed: Option<usize>) {
        self.pressed = pressed;
    }

    pub fn set_toast(&mut self, toast: bool) {
        self.toast = toast;
    }

    pub fn value(&self, line: usize) -> Option<&str> {
        self.lines.get(line)?.value.as_deref()
    }

    pub fn hit(&self, (x, y): (i32, i32)) -> Option<usize> {
        self.buttons
            .iter()
            .find(|(_, area)| {
                x >= area.x
                    && x < area.x + area.width as i32
                    && y >= area.y
                    && y < area.y + area.height as i32
            })
            .map(|&(line, _)| line)
    }

    pub fn size(&mut self, fonts: &mut Fonts, scale: f64) -> Result<(u32, u32), Error> {
        let cell = fonts.cell(scale)?;
        let mut widest: f64 = 0.0;
        for index in 0..self.lines.len() {
            widest = widest.max(self.line_width(fonts, scale, index)?);
        }
        self.placed.clear();
        let width = (widest + 2.0 * PADDING_X * scale)
            .max(MIN_WIDTH * scale)
            .ceil() as u32;
        let lines = u32::try_from(self.lines.len()).unwrap_or(u32::MAX);
        let height = StripView::height(scale)
            + device(2.0 * PADDING_Y, scale)
            + lines.saturating_mul(pitch(cell.height, scale));
        Ok((width.max(StripView::min_width(scale)), height))
    }

    pub fn rows(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        (width, height): (u32, u32),
    ) -> Result<[Row<'_>; 4], Error> {
        let cell = fonts.cell(scale)?;
        let top = StripView::height(scale);
        let lines = u32::try_from(self.lines.len()).unwrap_or(u32::MAX);
        let pitch = pitch(cell.height, scale);
        let block = lines.saturating_mul(pitch);
        let first = height.saturating_sub(top).saturating_sub(block) / 2;
        let left = device(PADDING_X, scale) as i32;
        let pad = device(PILL_X, scale) as f64;
        let pill_height = (cell.height + 2 * device(PILL_Y, scale)) as i32;
        self.glyphs.clear();
        self.body.clear();
        self.buttons.clear();
        for index in 0..self.lines.len() {
            let line = u32::try_from(index).unwrap_or(u32::MAX);
            let row_top = (first + line.saturating_mul(pitch) + device(PILL_GAP, scale)) as i32;
            let baseline = row_top + device(PILL_Y, scale) as i32 + cell.ascent as i32;
            let label = self.lines[index].label.clone();
            let advance = self.place(fonts, scale, &label, baseline)?;
            self.take(left, self.color);
            let Some(value) = self.lines[index].value.clone() else {
                continue;
            };
            let x = left + advance.round() as i32;
            let inner = self.place(fonts, scale, &value, baseline)?;
            let pill_width = (inner + 2.0 * pad).round() as i32;
            let fill = if self.pressed == Some(index) {
                self.colors.button_active
            } else if self.hover == Some(index) {
                self.colors.button_hover
            } else {
                self.colors.button
            };
            self.body.rounded(
                (x, row_top),
                (pill_width, pill_height),
                pill_height / 2,
                fill,
            );
            self.take(x + pad as i32, self.colors.value);
            self.buttons.push((
                index,
                Area {
                    x,
                    y: top as i32 + row_top,
                    width: pill_width as u32,
                    height: pill_height as u32,
                },
            ));
        }
        self.notice.clear();
        self.notice_glyphs.clear();
        if self.toast {
            let text_width = self.place(fonts, scale, TOAST, 0)?;
            let toast_height = (cell.height + 2 * device(TOAST_Y, scale)) as i32;
            let toast_width = (text_width
                + f64::from(device(TOAST_LEFT, scale) + device(TOAST_RIGHT, scale)))
            .round() as i32;
            let x = (width as i32 - toast_width) / 2;
            let y = height as i32 - device(TOAST_BOTTOM, scale) as i32 - toast_height;
            self.notice.rounded(
                (x, y),
                (toast_width, toast_height),
                toast_height / 2,
                self.colors.toast,
            );
            let baseline = y + device(TOAST_Y, scale) as i32 + cell.ascent as i32;
            let color = self.colors.toast_text;
            let at = x + device(TOAST_LEFT, scale) as i32;
            self.notice_glyphs
                .extend(self.placed.drain(..).map(|placed| Glyph {
                    x: at + placed.x,
                    y: baseline + placed.y,
                    key: placed.key,
                    bitmap: placed.bitmap,
                    color,
                }));
        }
        let line = device(LINE, scale).max(1).min(width / 2).min(height / 2);
        let side = height - 2 * line;
        self.edges.clear();
        for (x, y, w, h) in [
            (0, 0, width, line),
            (0, height - line, width, line),
            (0, line, line, side),
            (width - line, line, line, side),
        ] {
            self.edges.push(Rect {
                x: x as i32,
                y: y as i32,
                width: w,
                height: h,
                color: self.border,
            });
        }
        let strip = self.strip.row(fonts, scale, (0, 0), width)?;
        let body = Row {
            id: 1,
            y: top as i32,
            damaged: true,
            backgrounds: &self.body.fills,
            corners: &self.body.corners,
            glyphs: &self.glyphs,
            decorations: &[],
        };
        let notice = Row {
            id: 3,
            y: 0,
            damaged: true,
            backgrounds: &self.notice.fills,
            corners: &self.notice.corners,
            glyphs: &self.notice_glyphs,
            decorations: &[],
        };
        let edges = Row {
            id: 2,
            y: 0,
            damaged: true,
            backgrounds: &self.edges,
            corners: &[],
            glyphs: &[],
            decorations: &[],
        };
        Ok([strip, body, notice, edges])
    }

    fn line_width(&mut self, fonts: &mut Fonts, scale: f64, index: usize) -> Result<f64, Error> {
        let label = self.lines[index].label.clone();
        let mut width = self.place(fonts, scale, &label, 0)?;
        if let Some(value) = self.lines[index].value.clone() {
            width = width.round()
                + self.place(fonts, scale, &value, 0)?
                + 2.0 * f64::from(device(PILL_X, scale));
        }
        Ok(width)
    }

    fn take(&mut self, left: i32, color: Rgba) {
        self.glyphs
            .extend(self.placed.drain(..).map(|placed| Glyph {
                x: left + placed.x,
                y: placed.y,
                key: placed.key,
                bitmap: placed.bitmap,
                color,
            }));
    }

    fn place(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        text: &str,
        baseline: i32,
    ) -> Result<f64, Error> {
        self.placed.clear();
        let mut pen = 0.0;
        let mut bytes = [0; 4];
        for ch in text.chars() {
            let ch = ch.encode_utf8(&mut bytes);
            let before = self.placed.len();
            match fonts.place(
                scale,
                ch,
                FontStyle::Regular,
                (pen, baseline),
                &mut self.placed,
            ) {
                Ok(advance) => pen += advance,
                Err(_) => self.placed.truncate(before),
            }
        }
        Ok(pen)
    }
}

fn pitch(cell: u32, scale: f64) -> u32 {
    cell + 2 * device(PILL_Y, scale) + device(PILL_GAP, scale)
}

fn device(logical: f64, scale: f64) -> u32 {
    (logical * scale).round().max(0.0) as u32
}

#[cfg(test)]
mod tests {
    use rappel_text::{Discovery, RasterKind};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::FontSpec;

    fn fonts() -> Option<Fonts> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        Some(Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap())
    }

    fn line(label: &str, value: Option<&str>) -> AboutLine {
        AboutLine {
            label: label.to_owned(),
            value: value.map(str::to_owned),
        }
    }

    fn build(commit: bool) -> Vec<AboutLine> {
        let mut lines = vec![line("rappel ", Some("0.0.0"))];
        if commit {
            lines.push(line("commit ", Some("8da4e89a78-dirty")));
        }
        lines.push(line("built ", Some("1763400000")));
        lines.push(line("(c) 2026 A", None));
        lines
    }

    // Exercises the layout of the About window.
    // Simulates the lines of a build at scale 1 and 2; skipped when
    // fontconfig is missing.
    #[test]
    fn lays_out_the_lines_under_the_strip() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let mut view = AboutView::new("About rappel", build(true), &theme);
        let cell = fonts.cell(1.0).unwrap();
        // The window is at least 360 px wide, and as high as the strip, the
        // padding and, for each line, a cell, the 3 px above and below the
        // text of a button and the 3 px above a button.
        let (width, height) = view.size(&mut fonts, 1.0).unwrap();
        assert!(width >= 360, "{width}");
        assert_eq!(height, 37 + 48 + 4 * (cell.height + 9));
        // The strip comes first, at the top, and the lines below it, inside
        // the window, starting at the padding on the left.
        let [strip, body, notice, edges] = view.rows(&mut fonts, 1.0, (width, height)).unwrap();
        assert_eq!((strip.y, body.y), (0, 37));
        assert!(!body.glyphs.is_empty());
        let left = body.glyphs.iter().map(|glyph| glyph.x).min().unwrap();
        let right = body
            .glyphs
            .iter()
            .map(|glyph| glyph.x + glyph.bitmap.width as i32)
            .max()
            .unwrap();
        assert!((32..32 + cell.width as i32).contains(&left), "{left}");
        assert!(right < width as i32);
        let bottom = body
            .glyphs
            .iter()
            .map(|glyph| body.y + glyph.y + glyph.bitmap.height as i32)
            .max()
            .unwrap();
        assert!(bottom < height as i32);
        // The labels take the theme's foreground and the values the
        // accent, and no toast shows.
        let colors: Vec<Rgba> = body.glyphs.iter().map(|glyph| glyph.color).collect();
        assert!(colors.contains(&theme.palette.foreground));
        assert!(colors.contains(&theme.about.value));
        assert!(notice.backgrounds.is_empty() && notice.glyphs.is_empty());
        // A line of 1 px in the border color runs inside each edge, over
        // the strip, as libadwaita frames a window without a shadow.
        let lines: Vec<_> = edges
            .backgrounds
            .iter()
            .map(|rect| (rect.x, rect.y, rect.width, rect.height, rect.color))
            .collect();
        let border = theme.strip.line;
        assert_eq!(
            lines,
            [
                (0, 0, width, 1, border),
                (0, height as i32 - 1, width, 1, border),
                (0, 1, 1, height - 2, border),
                (width as i32 - 1, 1, 1, height - 2, border),
            ]
        );
        // At scale 2 the window grows with the scale.
        let (wide, high) = view.size(&mut fonts, 2.0).unwrap();
        assert!(wide >= 2 * 360 && high > height, "{wide}x{high}");
        // A new theme colors the lines, the strip and the edges.
        let light = Theme::gnome(ColorScheme::Light, None, false);
        view.set_theme(&light);
        let [strip, body, _, edges] = view.rows(&mut fonts, 1.0, (width, height)).unwrap();
        assert_eq!(strip.backgrounds[0].color, light.strip.backdrop);
        assert!(body.glyphs.iter().all(
            |glyph| glyph.color == light.palette.foreground || glyph.color == light.about.value
        ));
        assert_eq!(edges.backgrounds[0].color, light.strip.line);
    }

    // Exercises the buttons of the About window.
    // Simulates the pointer over a value, its label and the padding, a
    // hover and a press, and a build without git; skipped when fontconfig
    // is missing.
    #[test]
    fn makes_buttons_of_the_values() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let mut view = AboutView::new("About rappel", build(true), &theme);
        let size = view.size(&mut fonts, 1.0).unwrap();
        let [_, body, _, _] = view.rows(&mut fonts, 1.0, size).unwrap();
        // Each value sits in a pill in the accent at 10%, as tall as a
        // cell and 3 px above and below it, with 18 px at its ends.
        let pills: Vec<Rgba> = body.corners.iter().map(|corner| corner.color).collect();
        assert_eq!(pills.len(), 3 * 4);
        assert!(pills.iter().all(|&color| color == theme.about.button));
        let buttons = view.buttons.clone();
        assert_eq!(
            buttons.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        let cell = fonts.cell(1.0).unwrap();
        let (_, commit) = buttons[1];
        assert_eq!(commit.height, cell.height + 6);
        // The pill copies; the label before it, the space after it and the
        // copyright line do not.
        let inside = (commit.x + 1, commit.y + commit.height as i32 / 2);
        assert_eq!(view.hit(inside), Some(1));
        assert_eq!(view.value(1), Some("8da4e89a78-dirty"));
        assert_eq!(view.hit((33, inside.1)), None);
        assert_eq!(view.hit((commit.x + commit.width as i32, inside.1)), None);
        assert_eq!(view.hit((commit.x + 1, commit.y - 1)), None);
        assert_eq!(view.value(3), None);
        // Under the pointer the pill takes the accent at 15%, and pressed
        // at 30%.
        view.set_hover(Some(1));
        view.set_pressed(Some(2));
        let [_, body, _, _] = view.rows(&mut fonts, 1.0, size).unwrap();
        let colors: Vec<Rgba> = body
            .corners
            .iter()
            .step_by(4)
            .map(|corner| corner.color)
            .collect();
        let about = theme.about;
        assert_eq!(
            colors,
            [about.button, about.button_hover, about.button_active]
        );
        // A build without git has no commit button.
        let mut bare = AboutView::new("About rappel", build(false), &theme);
        let size = bare.size(&mut fonts, 1.0).unwrap();
        bare.rows(&mut fonts, 1.0, size).unwrap();
        assert_eq!(bare.buttons.len(), 2);
        assert_eq!(bare.value(1), Some("1763400000"));
    }

    // Exercises the toast of the About window.
    // Simulates the toast after a copy; skipped when fontconfig is missing.
    #[test]
    fn shows_the_toast_at_the_bottom() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let mut view = AboutView::new("About rappel", build(true), &theme);
        let (width, height) = view.size(&mut fonts, 1.0).unwrap();
        view.set_toast(true);
        let [_, _, notice, _] = view.rows(&mut fonts, 1.0, (width, height)).unwrap();
        let cell = fonts.cell(1.0).unwrap();
        // The toast is a pill of libadwaita's toast color, centered, 24 px
        // above the bottom, 6 px above and below its text, with the text
        // in white 18 px from its left end.
        let top = height as i32 - 24 - (cell.height as i32 + 12);
        let fills: Vec<_> = notice.backgrounds.iter().map(|rect| rect.y).collect();
        assert!(fills.contains(&top), "{fills:?}");
        assert!(
            notice
                .backgrounds
                .iter()
                .all(|rect| rect.color == theme.about.toast)
        );
        let left = notice.corners.iter().map(|corner| corner.x).min().unwrap();
        let right = notice
            .corners
            .iter()
            .map(|corner| corner.x + corner.radius as i32)
            .max()
            .unwrap();
        assert!((left + right - width as i32).abs() <= 1, "{left} {right}");
        assert!(!notice.glyphs.is_empty());
        assert!(
            notice
                .glyphs
                .iter()
                .all(|glyph| glyph.color == theme.about.toast_text)
        );
        let first = notice.glyphs.iter().map(|glyph| glyph.x).min().unwrap();
        assert!(
            (left + 18..left + 18 + cell.width as i32).contains(&first),
            "{first}"
        );
        // Once it is over, the toast goes.
        view.set_toast(false);
        let [_, _, notice, _] = view.rows(&mut fonts, 1.0, (width, height)).unwrap();
        assert!(notice.backgrounds.is_empty());
    }
}
