use rappel_text::{CellMetrics, Error};

use crate::{
    Area, Fonts, Glyph, Placed, Popup, Row, Shadow, TabListColors,
    popover::{FADE, MARGIN, ROW, TEXT, draw_frame, frame, inset, shadows},
    shapes::{Layer, Line, device, measure},
    tab_list::WIDTH,
};

const BEAM: f64 = 1.0;
const ROOM: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameAnchor {
    pub left: i32,
    pub edge: i32,
    pub limit: i32,
    pub bounds: Area,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geometry {
    scale: f64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    content: i32,
    row: i32,
}

impl Geometry {
    fn new(scale: f64, anchor: NameAnchor) -> Geometry {
        let margin = device(MARGIN, scale);
        let content = inset(scale);
        let row = device(ROW, scale).max(1);
        let bounds = anchor.bounds;
        let left = bounds.x + margin;
        let right = bounds.x + bounds.width as i32 - margin;
        let width = device(WIDTH, scale).min(right - left).max(0);
        let height = 2 * content + row;
        let y = if anchor.limit < anchor.edge {
            anchor.edge - margin - height
        } else {
            anchor.edge + margin
        };
        Geometry {
            scale,
            x: anchor.left.min(right - width).max(left),
            y,
            width,
            height,
            content,
            row,
        }
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Text {
    x: i32,
    baseline: i32,
    end: i32,
    shift: i32,
}

#[derive(Default)]
struct Layout {
    frame: Layer,
    content: Layer,
    text: Option<Text>,
}

impl Layout {
    fn build(&mut self, view: &TabNameView, geometry: &Geometry, cell: CellMetrics, width: i32) {
        self.frame.clear();
        self.content.clear();
        let scale = geometry.scale;
        let (x, y) = (geometry.x, geometry.y);
        draw_frame(
            &mut self.frame,
            (x, y),
            (geometry.width, geometry.height),
            scale,
            &view.colors,
        );
        let padding = geometry.content + device(TEXT, scale);
        let start = x + padding;
        let end = x + geometry.width - padding;
        let beam = device(BEAM, scale).max(1);
        let room = end - start - if view.selected { 0 } else { beam };
        let shift = (width - room).max(0);
        let baseline =
            y + geometry.content + (geometry.row - cell.height as i32) / 2 + cell.ascent as i32;
        let top = baseline - cell.ascent as i32;
        let after = start - shift + width;
        if view.selected {
            self.content.fill(
                (start, top),
                (after - start, cell.height as i32),
                view.colors.text_selection,
            );
        } else {
            self.content.fill(
                (after.min(end - beam), top),
                (beam, cell.height as i32),
                view.colors.foreground,
            );
        }
        self.text = Some(Text {
            x: start,
            baseline,
            end,
            shift,
        });
    }
}

pub struct TabNameView {
    text: String,
    selected: bool,
    edited: bool,
    colors: TabListColors,
    geometry: Option<Geometry>,
    shown: Option<u64>,
    damaged: bool,
    layout: Layout,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
    shadows: [Shadow; 2],
}

impl TabNameView {
    pub fn new(colors: TabListColors) -> Self {
        TabNameView {
            text: String::new(),
            selected: false,
            edited: false,
            colors,
            geometry: None,
            shown: None,
            damaged: true,
            layout: Layout::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
            shadows: shadows(1.0),
        }
    }

    pub fn open(&mut self, name: &str) {
        name.clone_into(&mut self.text);
        self.selected = true;
        self.edited = false;
        self.damaged = true;
    }

    pub fn push(&mut self, text: &str) {
        if text.chars().any(char::is_control) {
            return;
        }
        if std::mem::take(&mut self.selected) {
            self.text.clear();
        }
        self.text.push_str(text);
        self.edited = true;
        self.damaged = true;
    }

    pub fn pop(&mut self) {
        if std::mem::take(&mut self.selected) {
            self.text.clear();
        } else if self.text.pop().is_none() {
            return;
        }
        self.edited = true;
        self.damaged = true;
    }

    pub fn edited(&self) -> Option<&str> {
        self.edited.then_some(self.text.as_str())
    }

    pub fn set_colors(&mut self, colors: TabListColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn lay_out(&mut self, scale: f64, anchor: NameAnchor) {
        self.fit(scale, anchor);
    }

    fn fit(&mut self, scale: f64, anchor: NameAnchor) -> Geometry {
        let geometry = Geometry::new(scale, anchor);
        self.damaged |= self.geometry != Some(geometry);
        self.geometry = Some(geometry);
        geometry
    }

    pub fn contains(&self, at: (i32, i32)) -> bool {
        self.geometry.is_some_and(|geometry| geometry.contains(at))
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        anchor: NameAnchor,
    ) -> Result<Popup<'_>, Error> {
        let cell = fonts.cell(scale)?;
        let geometry = self.fit(scale, anchor);
        let damaged = self.damaged || self.shown != Some(fonts.id());
        if damaged {
            self.shown = Some(fonts.id());
            self.damaged = false;
            let width = measure(fonts, scale, &self.text, ROOM, &mut self.placed).ceil() as i32;
            let mut layout = std::mem::take(&mut self.layout);
            layout.build(self, &geometry, cell, width);
            self.layout = layout;
            self.place(fonts, scale);
        }
        self.shadows = shadows(scale);
        Ok(Popup {
            frame: frame(
                (geometry.x, geometry.y),
                (geometry.width, geometry.height),
                scale,
                &self.shadows,
            ),
            rows: vec![
                Row {
                    id: 10,
                    y: 0,
                    damaged,
                    backgrounds: &self.layout.frame.fills,
                    corners: &self.layout.frame.corners,
                    rings: &self.layout.frame.rings,
                    glyphs: &[],
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
                Row {
                    id: 11,
                    y: 0,
                    damaged,
                    backgrounds: &self.layout.content.fills,
                    corners: &self.layout.content.corners,
                    rings: &self.layout.content.rings,
                    glyphs: &self.glyphs,
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
            ],
        })
    }

    fn place(&mut self, fonts: &mut Fonts, scale: f64) {
        self.glyphs.clear();
        let Some(text) = self.layout.text else {
            return;
        };
        let line = Line {
            x: text.x - text.shift,
            baseline: text.baseline,
            end: text.end,
            color: self.colors.foreground,
            fade: device(FADE, scale).max(1),
        };
        line.place(fonts, scale, &self.text, &mut self.placed, &mut self.glyphs);
        self.glyphs.retain(|glyph| glyph.x >= text.x);
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use rappel_text::{Discovery, RasterKind};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Rgba, Theme};

    const CELL: CellMetrics = CellMetrics {
        width: 8,
        height: 18,
        ascent: 14,
    };
    const BAND: Area = Area {
        x: 0,
        y: 0,
        width: 800,
        height: 441,
    };
    const DOWN: NameAnchor = NameAnchor {
        left: 100,
        edge: 41,
        limit: 441,
        bounds: BAND,
    };
    const UP: NameAnchor = NameAnchor {
        left: 100,
        edge: 400,
        limit: 0,
        bounds: BAND,
    };

    fn colors() -> TabListColors {
        Theme::gnome(ColorScheme::Dark, None, false).tab_list
    }

    fn field(name: &str) -> TabNameView {
        let mut view = TabNameView::new(colors());
        view.open(name);
        view
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn content(view: &TabNameView, anchor: NameAnchor, width: i32) -> (String, Text) {
        let geometry = Geometry::new(1.0, anchor);
        let mut layout = Layout::default();
        layout.build(view, &geometry, CELL, width);
        let mut out = String::new();
        for rect in &layout.content.fills {
            writeln!(
                out,
                "fill {},{} {}x{} {}",
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                hex(rect.color)
            )
            .unwrap();
        }
        (out, layout.text.unwrap())
    }

    fn fonts() -> Option<Fonts> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        Some(Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap())
    }

    // Exercises typing in the field.
    // Simulates a tab named vim, the field opened on it, keys typed and
    // Backspace pressed, as GTK's entry takes them once it selects its
    // text on focus.
    #[test]
    fn replaces_the_selected_name_then_edits_its_end() {
        // The field opens with the name, which counts as not edited.
        let mut view = field("vim");
        assert_eq!(view.edited(), None);
        // Typing replaces the selected name, and later keys add to it.
        view.push("l");
        view.push("og");
        assert_eq!(view.edited(), Some("log"));
        // Backspace erases at the end, and control characters are not
        // typed.
        view.pop();
        view.push("\u{7f}");
        assert_eq!(view.edited(), Some("lo"));
        // Backspace on the selected name erases it all, which counts as
        // edited.
        view.open("vim");
        view.pop();
        assert_eq!(view.edited(), Some(""));
        // Backspace on an empty name changes nothing.
        view.pop();
        assert_eq!(view.edited(), Some(""));
    }

    // Exercises the place of the field.
    // Simulates the field of a tab whose left edge is at 100 px, under a
    // bar at the top and over a bar at the bottom, of a tab near the right
    // edge of the band, and a band narrower than the field.
    #[test]
    fn opens_the_field_at_its_tab_away_from_the_bar() {
        // Under a bar at the top, the field starts 6 px under the bar at
        // the left edge of the tab, 320 px wide and a row tall, with 1 px
        // of border and 6 px of padding.
        let geometry = Geometry::new(1.0, DOWN);
        assert_eq!(
            (geometry.x, geometry.y, geometry.width, geometry.height),
            (100, 47, 320, 46)
        );
        // Over a bar at the bottom, it ends 6 px over the bar.
        assert_eq!(Geometry::new(1.0, UP).y, 400 - 6 - 46);
        // Near the right edge it moves left, 6 px from the edge.
        let near = NameAnchor { left: 700, ..DOWN };
        assert_eq!(Geometry::new(1.0, near).x, 800 - 6 - 320);
        // A narrow band narrows the field.
        let narrow = NameAnchor {
            bounds: Area { width: 200, ..BAND },
            ..DOWN
        };
        let geometry = Geometry::new(1.0, narrow);
        assert_eq!((geometry.x, geometry.width), (6, 188));
    }

    // Exercises the selection and the beam.
    // Simulates a name 60 px wide, first selected, then typed over, then
    // a name too wide for the field.
    #[test]
    fn selects_the_name_until_it_is_edited() {
        // The selected name lies on the accent at 30%, from 12 px into the
        // row of the field to its end, and no beam shows, as in a GTK entry.
        let mut view = field("vim");
        let (fills, text) = content(&view, DOWN, 60);
        assert_eq!(fills, "fill 119,61 60x18 #3584e4/4d\n");
        assert_eq!(
            (text.x, text.baseline, text.end, text.shift),
            (119, 75, 401, 0)
        );
        // Once edited, a beam of 1 px follows the name.
        view.push("x");
        let (fills, _) = content(&view, DOWN, 60);
        assert_eq!(fills, "fill 179,61 1x18 #ffffff\n");
        // A name wider than the field moves left so that its end and the
        // beam show.
        let (fills, text) = content(&view, DOWN, 400);
        assert_eq!(text.shift, 400 - (401 - 119 - 1));
        assert_eq!(fills, "fill 400,61 1x18 #ffffff\n");
    }

    // Exercises what the pointer hits.
    // Simulates the field laid out under a bar at the top before it is
    // drawn.
    #[test]
    fn finds_the_pointer_inside_before_it_is_drawn() {
        let mut view = field("vim");
        assert!(!view.contains((150, 60)));
        view.lay_out(1.0, DOWN);
        assert!(view.contains((150, 60)));
        assert!(view.contains((100, 47)));
        assert!(!view.contains((99, 60)));
        assert!(!view.contains((150, 93)));
    }

    // Exercises the glyphs of a long name.
    // Simulates a name far wider than the field; skipped when fontconfig
    // is missing.
    #[test]
    fn shows_the_end_of_a_long_name() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let name = "a-very-long-name-".repeat(8) + "end";
        let mut view = field(&name);
        view.push("!");
        let popup = view.popup(&mut fonts, 1.0, DOWN).unwrap();
        let [_, content] = popup.rows.as_slice() else {
            panic!("the field has {} rows", popup.rows.len());
        };
        // The glyphs start inside the field, the last one ends before the
        // beam, and the beam sits 1 px before the end of the text room.
        let first = content.glyphs.iter().map(|glyph| glyph.x).min().unwrap();
        let last = content
            .glyphs
            .iter()
            .map(|glyph| glyph.x + glyph.bitmap.width as i32)
            .max()
            .unwrap();
        let beam = content.backgrounds.last().unwrap();
        assert!(first >= 119, "the name starts at {first}");
        assert!(
            last <= beam.x + 1,
            "the name ends at {last}, the beam at {}",
            beam.x
        );
        assert!(beam.x <= 400, "the beam at {}", beam.x);
        assert!(content.glyphs.len() < name.len());
    }
}
