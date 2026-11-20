use rappel_text::Error;

use crate::{FontStyle, Fonts, Glyph, Placed, Rect, Rgba, Row, StripView, Theme};

const PADDING_X: f64 = 32.0;
const PADDING_Y: f64 = 24.0;
const MIN_WIDTH: f64 = 360.0;
const LINE: f64 = 1.0;

pub struct AboutView {
    lines: Vec<String>,
    color: Rgba,
    border: Rgba,
    strip: StripView,
    edges: Vec<Rect>,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl AboutView {
    pub fn new(title: &str, lines: Vec<String>, theme: &Theme) -> Self {
        AboutView {
            lines,
            color: theme.palette.foreground,
            border: theme.strip.line,
            strip: StripView::new(title, false, theme.strip),
            edges: Vec::new(),
            glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn set_theme(&mut self, theme: &Theme) {
        self.color = theme.palette.foreground;
        self.border = theme.strip.line;
        self.strip.set_colors(theme.strip);
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.strip.set_focus(focused);
    }

    pub fn size(&mut self, fonts: &mut Fonts, scale: f64) -> Result<(u32, u32), Error> {
        let cell = fonts.cell(scale)?;
        let mut widest: f64 = 0.0;
        for index in 0..self.lines.len() {
            widest = widest.max(self.place(fonts, scale, index, 0)?);
        }
        self.placed.clear();
        let width = (widest + 2.0 * PADDING_X * scale)
            .max(MIN_WIDTH * scale)
            .ceil() as u32;
        let lines = u32::try_from(self.lines.len()).unwrap_or(u32::MAX);
        let height = StripView::height(scale)
            + device(2.0 * PADDING_Y, scale)
            + lines.saturating_mul(cell.height);
        Ok((width.max(StripView::min_width(scale)), height))
    }

    pub fn rows(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        (width, height): (u32, u32),
    ) -> Result<[Row<'_>; 3], Error> {
        let cell = fonts.cell(scale)?;
        let top = StripView::height(scale);
        let lines = u32::try_from(self.lines.len()).unwrap_or(u32::MAX);
        let block = lines.saturating_mul(cell.height);
        let first = height.saturating_sub(top).saturating_sub(block) / 2;
        let left = device(PADDING_X, scale) as i32;
        self.glyphs.clear();
        for index in 0..self.lines.len() {
            let line = u32::try_from(index).unwrap_or(u32::MAX);
            let baseline = first + line.saturating_mul(cell.height) + cell.ascent;
            self.place(fonts, scale, index, baseline)?;
            let color = self.color;
            self.glyphs
                .extend(self.placed.drain(..).map(|placed| Glyph {
                    x: left + placed.x,
                    y: placed.y,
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
            backgrounds: &[],
            corners: &[],
            glyphs: &self.glyphs,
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
        Ok([strip, body, edges])
    }

    fn place(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        index: usize,
        baseline: u32,
    ) -> Result<f64, Error> {
        self.placed.clear();
        let baseline = i32::try_from(baseline).unwrap_or(i32::MAX);
        let mut pen = 0.0;
        let mut text = [0; 4];
        for ch in self.lines[index].chars() {
            let ch = ch.encode_utf8(&mut text);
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

    // Exercises the layout of the About window.
    // Simulates the lines of a build at scale 1 and 2; skipped when
    // fontconfig is missing.
    #[test]
    fn lays_out_the_lines_under_the_strip() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let lines = vec!["rappel 0.0.0".to_owned(), "built 1763400000".to_owned()];
        let theme = Theme::gnome(ColorScheme::Dark, None, false);
        let mut view = AboutView::new("About rappel", lines, &theme);
        let cell = fonts.cell(1.0).unwrap();
        // The window is at least 360 px wide, and as high as the strip, the
        // padding and one cell for each line.
        let (width, height) = view.size(&mut fonts, 1.0).unwrap();
        assert!(width >= 360, "{width}");
        assert_eq!(height, 37 + 48 + 2 * cell.height);
        // The strip comes first, at the top, and the lines below it, inside
        // the window, starting at the padding on the left.
        let [strip, body, edges] = view.rows(&mut fonts, 1.0, (width, height)).unwrap();
        assert_eq!((strip.y, body.y), (0, 37));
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
        // The lines take the theme's foreground.
        assert!(
            body.glyphs
                .iter()
                .all(|glyph| glyph.color == theme.palette.foreground)
        );
        // At scale 2 the window grows with the scale.
        let (wide, high) = view.size(&mut fonts, 2.0).unwrap();
        assert!(wide >= 2 * 360 && high > height, "{wide}x{high}");
        // A new theme colors the lines and the strip.
        let light = Theme::gnome(ColorScheme::Light, None, false);
        view.set_theme(&light);
        let [strip, body, edges] = view.rows(&mut fonts, 1.0, (width, height)).unwrap();
        assert_eq!(strip.backgrounds[0].color, light.strip.backdrop);
        assert_eq!(edges.backgrounds[0].color, light.strip.line);
        assert!(
            body.glyphs
                .iter()
                .all(|glyph| glyph.color == light.palette.foreground)
        );
    }
}
