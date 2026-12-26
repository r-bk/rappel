use rappel_text::Error;

use crate::{
    AboutColors, Area, FontStyle, Fonts, Glyph, Placed, Rgba, Row, StripView, Theme, shapes::Layer,
    theme,
};

const PADDING_X: f64 = 32.0;
const PADDING_Y: f64 = 24.0;
const MIN_WIDTH: f64 = 360.0;
const LINE: f64 = 1.0;
const FILL_X: f64 = 6.0;
const FILL_Y: f64 = 1.0;
const GAP: f64 = 3.0;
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
    background: Rgba,
    colors: AboutColors,
    strip: StripView,
    decorated: bool,
    hover: Option<usize>,
    pressed: Option<usize>,
    toast: bool,
    buttons: Vec<(usize, Area)>,
    body: Layer,
    glyphs: Vec<Glyph>,
    notice: Layer,
    notice_glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl AboutView {
    pub fn new(title: &str, lines: Vec<AboutLine>, theme: &Theme) -> Self {
        AboutView {
            lines,
            color: theme.about.foreground,
            background: theme.about.background,
            colors: theme.about,
            strip: StripView::new(title, false, theme.strip),
            decorated: false,
            hover: None,
            pressed: None,
            toast: false,
            buttons: Vec::new(),
            body: Layer::default(),
            glyphs: Vec::new(),
            notice: Layer::default(),
            notice_glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn set_theme(&mut self, theme: &Theme) {
        self.color = theme.about.foreground;
        self.background = theme.about.background;
        self.colors = theme.about;
        self.strip.set_colors(theme.strip);
    }

    pub fn set_decorated(&mut self, decorated: bool) {
        self.decorated = decorated;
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
        let height = self.top(scale)
            + device(2.0 * PADDING_Y, scale)
            + lines.saturating_mul(pitch(cell.height, scale));
        Ok((width.max(StripView::min_width(scale)), height))
    }

    pub fn rows(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        area: Area,
    ) -> Result<[Row<'_>; 3], Error> {
        let (width, height) = (area.width, area.height);
        let cell = fonts.cell(scale)?;
        let top = self.top(scale);
        let lines = u32::try_from(self.lines.len()).unwrap_or(u32::MAX);
        let pitch = pitch(cell.height, scale);
        let block = lines.saturating_mul(pitch);
        let first = height.saturating_sub(top).saturating_sub(block) / 2;
        let left = area.x + device(PADDING_X, scale) as i32;
        let pad = device(FILL_X, scale) as i32;
        let fill_height = (cell.height + 2 * device(FILL_Y, scale)) as i32;
        self.glyphs.clear();
        self.body.clear();
        self.buttons.clear();
        for index in 0..self.lines.len() {
            let line = u32::try_from(index).unwrap_or(u32::MAX);
            let row_top = (first + line.saturating_mul(pitch) + device(GAP, scale)) as i32;
            let baseline = row_top + device(FILL_Y, scale) as i32 + cell.ascent as i32;
            let label = self.lines[index].label.clone();
            let advance = self.place(fonts, scale, &label, baseline)?;
            self.take(left, self.color);
            let Some(value) = self.lines[index].value.clone() else {
                continue;
            };
            let x = left + advance.round() as i32;
            let inner = self.place(fonts, scale, &value, baseline)?;
            self.take(x + pad, self.color);
            let at = (x, row_top);
            let size = (inner.round() as i32 + 2 * pad, fill_height);
            if self.pressed == Some(index) {
                self.flat(at, size, scale, self.colors.active);
            } else if self.hover == Some(index) {
                self.flat(at, size, scale, self.colors.hover);
            }
            self.buttons.push((
                index,
                Area {
                    x: at.0,
                    y: area.y + top as i32 + row_top,
                    width: size.0 as u32,
                    height: size.1 as u32,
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
            let x = area.x + (width as i32 - toast_width) / 2;
            let y = area.y + height as i32 - device(TOAST_BOTTOM, scale) as i32 - toast_height;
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
        let strip = match self.decorated {
            true => Row {
                id: 0,
                y: area.y,
                damaged: true,
                backgrounds: &[],
                corners: &[],
                rings: &[],
                glyphs: &[],
                decorations: &[],
                graphs: &[],
                samples: &[],
            },
            false => self.strip.row(fonts, scale, (area.x, area.y), width)?,
        };
        let body = Row {
            id: 1,
            y: area.y + top as i32,
            damaged: true,
            backgrounds: &self.body.fills,
            corners: &self.body.corners,
            rings: &self.body.rings,
            glyphs: &self.glyphs,
            decorations: &[],
            graphs: &[],
            samples: &[],
        };
        let notice = Row {
            id: 3,
            y: 0,
            damaged: true,
            backgrounds: &self.notice.fills,
            corners: &self.notice.corners,
            rings: &self.notice.rings,
            glyphs: &self.notice_glyphs,
            decorations: &[],
            graphs: &[],
            samples: &[],
        };
        Ok([strip, body, notice])
    }

    fn top(&self, scale: f64) -> u32 {
        match self.decorated {
            true => 0,
            false => StripView::height(scale),
        }
    }

    fn line_width(&mut self, fonts: &mut Fonts, scale: f64, index: usize) -> Result<f64, Error> {
        let label = self.lines[index].label.clone();
        let mut width = self.place(fonts, scale, &label, 0)?;
        if let Some(value) = self.lines[index].value.clone() {
            width = width.round()
                + self.place(fonts, scale, &value, 0)?
                + 2.0 * f64::from(device(FILL_X, scale));
        }
        Ok(width)
    }

    fn flat(&mut self, at: (i32, i32), (width, height): (i32, i32), scale: f64, fill: Rgba) {
        let ring = self.colors.ring;
        if ring.a == 0 {
            self.body.rounded(at, (width, height), height / 2, fill);
            return;
        }
        let line = device(LINE, scale).max(1) as i32;
        let within = (at.0 + line, at.1 + line);
        let inside = (width - 2 * line, height - 2 * line);
        let inner = theme::over(fill, self.background);
        self.body
            .rounded(at, (width, height), height / 2, theme::over(ring, inner));
        self.body.rounded(within, inside, inside.1 / 2, inner);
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
    cell + 2 * device(FILL_Y, scale) + device(GAP, scale)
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

    fn whole((width, height): (u32, u32)) -> Area {
        Area {
            x: 0,
            y: 0,
            width,
            height,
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
        // padding and, for each line, a cell, the 1 px above and below the
        // text of a button and the 3 px above a button.
        let (width, height) = view.size(&mut fonts, 1.0).unwrap();
        assert!(width >= 360, "{width}");
        assert_eq!(height, 37 + 48 + 4 * (cell.height + 5));
        // The strip comes first, at the top, and the lines below it, inside
        // the window, starting at the padding on the left.
        let [strip, body, notice] = view.rows(&mut fonts, 1.0, whole((width, height))).unwrap();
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
        // The labels and the values take the theme's foreground, on no fill,
        // and no toast shows.
        assert!(
            body.glyphs
                .iter()
                .all(|glyph| glyph.color == theme.about.foreground)
        );
        assert!(body.backgrounds.is_empty() && body.corners.is_empty());
        assert!(notice.backgrounds.is_empty() && notice.glyphs.is_empty());
        // At scale 2 the window grows with the scale, and so do the
        // padding, the 1 px around the text of a button and the 3 px above
        // it.
        let (wide, high) = view.size(&mut fonts, 2.0).unwrap();
        let big = fonts.cell(2.0).unwrap();
        assert!(wide >= 2 * 360, "{wide}");
        assert_eq!(high, 74 + 96 + 4 * (big.height + 10));
        // A new theme colors the lines and the strip.
        let light = Theme::gnome(ColorScheme::Light, None, false);
        view.set_theme(&light);
        let [strip, body, _] = view.rows(&mut fonts, 1.0, whole((width, height))).unwrap();
        assert_eq!(strip.backgrounds[0].color, light.strip.backdrop);
        assert!(
            body.glyphs
                .iter()
                .all(|glyph| glyph.color == light.about.foreground)
        );
    }

    // Exercises the About window without a strip of its own.
    // Simulates KWin, which draws the title and the close button above the
    // window, and then a compositor that takes its frame away again;
    // skipped when fontconfig is missing.
    #[test]
    fn leaves_out_the_strip_in_the_frame_of_the_compositor() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let mut view = AboutView::new("About rappel", build(true), &theme);
        let (width, height) = view.size(&mut fonts, 1.0).unwrap();
        // The window is lower by the strip, and as wide.
        view.set_decorated(true);
        let lower = view.size(&mut fonts, 1.0).unwrap();
        assert_eq!(lower, (width, height - 37));
        // The strip draws nothing, and the lines start at the top.
        let [strip, body, _] = view.rows(&mut fonts, 1.0, whole(lower)).unwrap();
        assert!(strip.backgrounds.is_empty() && strip.glyphs.is_empty());
        assert_eq!(body.y, 0);
        assert!(!body.glyphs.is_empty());
        // Without the frame of the compositor the strip is back.
        view.set_decorated(false);
        assert_eq!(view.size(&mut fonts, 1.0).unwrap(), (width, height));
        let [strip, body, _] = view.rows(&mut fonts, 1.0, whole((width, height))).unwrap();
        assert!(!strip.glyphs.is_empty());
        assert_eq!(body.y, 37);
    }

    // Exercises the layout of the About window inside its surface.
    // Simulates the window 25 px right of and 20 px below the corner of its
    // surface, with a value under the pointer and the toast showing;
    // skipped when fontconfig is missing.
    #[test]
    fn lays_out_the_window_inside_its_area() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let mut view = AboutView::new("About rappel", build(true), &theme);
        view.set_hover(Some(1));
        view.set_toast(true);
        let size = view.size(&mut fonts, 1.0).unwrap();
        let spots = |rows: &[Row<'_>]| -> Vec<(i32, i32)> {
            rows.iter()
                .flat_map(|row| {
                    let rects = row.backgrounds.iter().map(|rect| (rect.x, rect.y));
                    let corners = row.corners.iter().map(|corner| (corner.x, corner.y));
                    let glyphs = row.glyphs.iter().map(|glyph| (glyph.x, glyph.y));
                    let spots: Vec<_> = rects.chain(corners).chain(glyphs).collect();
                    spots.into_iter().map(|(x, y)| (x, row.y + y))
                })
                .collect()
        };
        // Lay out the window at the corner of its surface, then inside it.
        let cornered = spots(&view.rows(&mut fonts, 1.0, whole(size)).unwrap());
        let hits = view.buttons.clone();
        let area = Area {
            x: 25,
            y: 20,
            width: size.0,
            height: size.1,
        };
        let inside = spots(&view.rows(&mut fonts, 1.0, area).unwrap());
        // Every fill, corner and glyph moves by the corner of the area, and
        // so does what the pointer hits.
        let moved: Vec<_> = cornered.iter().map(|&(x, y)| (x + 25, y + 20)).collect();
        assert_eq!(inside, moved);
        let moved: Vec<_> = hits
            .iter()
            .map(|&(line, hit)| {
                let (x, y) = (hit.x + 25, hit.y + 20);
                (line, Area { x, y, ..hit })
            })
            .collect();
        assert_eq!(view.buttons, moved);
    }

    // Exercises the buttons of the About window.
    // Simulates the pointer over a value, its label and the padding, a
    // hover and a press, at scale 1 and 2, and a build without git;
    // skipped when fontconfig is missing.
    #[test]
    fn makes_flat_buttons_of_the_values() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let mut view = AboutView::new("About rappel", build(true), &theme);
        let size = view.size(&mut fonts, 1.0).unwrap();
        // Lay out the window at rest and keep where each glyph starts, in
        // the coordinates of the window.
        let [_, body, _] = view.rows(&mut fonts, 1.0, whole(size)).unwrap();
        let inks: Vec<(i32, i32)> = body
            .glyphs
            .iter()
            .map(|glyph| (glyph.x, body.y + glyph.y))
            .collect();
        // Each value is a button that starts after its label, as tall as a
        // cell and 1 px above and below it, and reaches 6 px past the value
        // on each side.
        let buttons = view.buttons.clone();
        assert_eq!(
            buttons.iter().map(|(line, _)| *line).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        let cell = fonts.cell(1.0).unwrap();
        let label = view.place(&mut fonts, 1.0, "commit ", 0).unwrap();
        let value = view.place(&mut fonts, 1.0, "8da4e89a78-dirty", 0).unwrap();
        let (_, commit) = buttons[1];
        assert_eq!(commit.x, 32 + label.round() as i32);
        assert_eq!(commit.width, value.round() as u32 + 12);
        assert_eq!(commit.height, cell.height + 2);
        // The text of the commit starts 6 px inside its button, give or
        // take the bearing of its first glyph.
        let start = inks
            .iter()
            .filter(|&&(x, y)| {
                x >= commit.x && (commit.y..commit.y + commit.height as i32).contains(&y)
            })
            .map(|&(x, _)| x)
            .min()
            .unwrap();
        let text = commit.x + 6;
        assert!((text..text + cell.width as i32).contains(&start), "{start}");
        // The button copies; the label before it, the space after it and
        // the copyright line do not.
        let inside = (commit.x + 1, commit.y + commit.height as i32 / 2);
        assert_eq!(view.hit(inside), Some(1));
        assert_eq!(view.value(1), Some("8da4e89a78-dirty"));
        assert_eq!(view.hit((33, inside.1)), None);
        assert_eq!(view.hit((commit.x - 1, inside.1)), None);
        assert_eq!(view.hit((commit.x + commit.width as i32, inside.1)), None);
        assert_eq!(view.hit((commit.x + 1, commit.y - 1)), None);
        assert_eq!(
            view.hit((commit.x + 1, commit.y + commit.height as i32)),
            None
        );
        assert_eq!(view.value(3), None);
        // Under the pointer the button fills with the foreground at 7%,
        // and pressed at 16%, with round ends, over the area that the
        // pointer hits.
        view.set_hover(Some(1));
        view.set_pressed(Some(2));
        let [_, body, _] = view.rows(&mut fonts, 1.0, whole(size)).unwrap();
        let colors: Vec<Rgba> = body
            .corners
            .iter()
            .step_by(4)
            .map(|corner| corner.color)
            .collect();
        let about = theme.about;
        assert_eq!(colors, [about.hover, about.active]);
        let corners = &body.corners[..4];
        let left = corners.iter().map(|corner| corner.x).min().unwrap();
        let right = corners
            .iter()
            .map(|corner| corner.x + corner.radius as i32)
            .max()
            .unwrap();
        let top = corners.iter().map(|corner| corner.y).min().unwrap();
        assert_eq!((left, right), (commit.x, commit.x + commit.width as i32));
        assert_eq!(body.y + top, commit.y);
        assert_eq!(corners[0].radius, commit.height / 2);
        // At scale 2 the button is a cell and 2 px above and below it,
        // reaching 12 px past the value.
        let big = view.size(&mut fonts, 2.0).unwrap();
        view.rows(&mut fonts, 2.0, whole(big)).unwrap();
        let value = view.place(&mut fonts, 2.0, "8da4e89a78-dirty", 0).unwrap();
        let (_, commit) = view.buttons[1];
        assert_eq!(commit.height, fonts.cell(2.0).unwrap().height + 4);
        assert_eq!(commit.width, value.round() as u32 + 24);
        // A build without git has no commit button.
        let mut bare = AboutView::new("About rappel", build(false), &theme);
        let size = bare.size(&mut fonts, 1.0).unwrap();
        bare.rows(&mut fonts, 1.0, whole(size)).unwrap();
        assert_eq!(bare.buttons.len(), 2);
        assert_eq!(bare.value(1), Some("1763400000"));
    }

    // Exercises the buttons of the About window with high contrast.
    // Simulates the pointer over a value with the desktop's high contrast
    // setting; skipped when fontconfig is missing.
    #[test]
    fn rings_the_fill_of_a_value_in_high_contrast() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let theme = Theme::gnome(ColorScheme::Dark, None, true);
        let mut view = AboutView::new("About rappel", build(true), &theme);
        let size = view.size(&mut fonts, 1.0).unwrap();
        // At rest the values show no ring.
        let [_, body, _] = view.rows(&mut fonts, 1.0, whole(size)).unwrap();
        assert!(body.backgrounds.is_empty() && body.corners.is_empty());
        let (_, commit) = view.buttons[1];
        // Under the pointer a ring of 1 px in the border color goes around
        // the fill, over the fill as libadwaita draws it: the ring's shape,
        // then the fill 1 px inside it.
        view.set_hover(Some(1));
        let [_, body, _] = view.rows(&mut fonts, 1.0, whole(size)).unwrap();
        let colors: Vec<Rgba> = body
            .corners
            .iter()
            .step_by(4)
            .map(|corner| corner.color)
            .collect();
        let fill = theme::over(theme.about.hover, theme.about.background);
        assert_eq!(colors, [theme::over(theme.about.ring, fill), fill]);
        let ring = body.corners[0];
        let inner = body.corners[4];
        assert_eq!((ring.x, body.y + ring.y), (commit.x, commit.y));
        assert_eq!((inner.x, inner.y), (ring.x + 1, ring.y + 1));
        assert_eq!(inner.radius, (commit.height - 2) / 2);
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
        let [_, _, notice] = view.rows(&mut fonts, 1.0, whole((width, height))).unwrap();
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
        let [_, _, notice] = view.rows(&mut fonts, 1.0, whole((width, height))).unwrap();
        assert!(notice.backgrounds.is_empty());
    }
}
