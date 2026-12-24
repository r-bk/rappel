use rappel_text::{CellMetrics, Error};

use crate::{
    Area, CopyLabelColors, FontStyle, Fonts, Glyph, Placed, Popup, Row, WindowFrame,
    popover::FADE,
    shapes::{Layer, Line, device, measure_in},
};

const GAP: f64 = 6.0;
const PADDING: f64 = 12.0;
const BETWEEN: f64 = 12.0;
const RADIUS: f64 = 9.0;
const ROOM: f64 = 1_000_000.0;
const NAME: &str = "Copy mode";
const KEY: &str = "Esc";

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geometry {
    scale: f64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    name: i32,
    key: i32,
    end: i32,
}

fn width(scale: f64, (name, key): (i32, i32)) -> i32 {
    name + device(BETWEEN, scale) + key + 2 * device(PADDING, scale)
}

impl Geometry {
    fn new(scale: f64, left: i32, button: Area, sizes: (i32, i32)) -> Geometry {
        let gap = device(GAP, scale);
        let padding = device(PADDING, scale);
        let right = button.x - gap;
        let width = width(scale, sizes).min(right - left - gap).max(0);
        let x = right - width;
        Geometry {
            scale,
            x,
            y: button.y,
            width,
            height: button.height as i32,
            name: x + padding,
            key: x + padding + sizes.0 + device(BETWEEN, scale),
            end: right - padding,
        }
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

pub struct CopyLabelView {
    colors: CopyLabelColors,
    sizes: Option<((u64, f64), (i32, i32))>,
    geometry: Option<Geometry>,
    shown: Option<u64>,
    damaged: bool,
    layer: Layer,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl CopyLabelView {
    pub fn new(colors: CopyLabelColors) -> Self {
        CopyLabelView {
            colors,
            sizes: None,
            geometry: None,
            shown: None,
            damaged: true,
            layer: Layer::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn set_colors(&mut self, colors: CopyLabelColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn contains(&self, at: (i32, i32)) -> bool {
        self.geometry.is_some_and(|geometry| geometry.contains(at))
    }

    pub fn reserve(&mut self, fonts: &mut Fonts, scale: f64) -> u32 {
        let sizes = self.sizes(fonts, scale);
        (width(scale, sizes) + device(GAP, scale)).max(0) as u32
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        left: i32,
        button: Area,
    ) -> Result<Popup<'_>, Error> {
        let cell = fonts.cell(scale)?;
        let sizes = self.sizes(fonts, scale);
        let geometry = Geometry::new(scale, left, button, sizes);
        let damaged =
            self.damaged || self.geometry != Some(geometry) || self.shown != Some(fonts.id());
        if damaged {
            self.damaged = false;
            self.geometry = Some(geometry);
            self.shown = Some(fonts.id());
            self.draw(fonts, &geometry, cell);
        }
        Ok(Popup {
            frame: WindowFrame {
                area: Area {
                    x: geometry.x,
                    y: geometry.y,
                    width: geometry.width as u32,
                    height: geometry.height as u32,
                },
                radius: device(RADIUS, scale).max(0) as u32,
                shadows: &[],
                outline: None,
            },
            rows: vec![Row {
                id: 19,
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

    fn sizes(&mut self, fonts: &mut Fonts, scale: f64) -> (i32, i32) {
        let of = (fonts.id(), scale);
        if let Some((measured, sizes)) = self.sizes
            && measured == of
        {
            return sizes;
        }
        let mut width = |style, text| {
            measure_in(fonts, scale, style, text, ROOM, &mut self.placed).ceil() as i32
        };
        let sizes = (width(FontStyle::Bold, NAME), width(FontStyle::Regular, KEY));
        self.sizes = Some((of, sizes));
        sizes
    }

    fn draw(&mut self, fonts: &mut Fonts, geometry: &Geometry, cell: CellMetrics) {
        let scale = geometry.scale;
        self.layer.clear();
        self.layer.rounded(
            (geometry.x, geometry.y),
            (geometry.width, geometry.height),
            device(RADIUS, scale),
            self.colors.background,
        );
        let top = geometry.y + (geometry.height - cell.height as i32) / 2;
        self.glyphs.clear();
        for (x, style, text) in [
            (geometry.name, FontStyle::Bold, NAME),
            (geometry.key, FontStyle::Regular, KEY),
        ] {
            if x >= geometry.end {
                continue;
            }
            let line = Line {
                x,
                baseline: top + cell.ascent as i32,
                end: geometry.end,
                color: self.colors.foreground,
                fade: device(FADE, scale).max(1),
            };
            line.place_in(
                fonts,
                scale,
                style,
                text,
                &mut self.placed,
                &mut self.glyphs,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use rappel_text::{Discovery, RasterKind};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Theme};

    const BUTTON: Area = Area {
        x: 766,
        y: 406,
        width: 28,
        height: 28,
    };

    // Exercises the place of the label in the tab bar.
    // Simulates a bar 800 px wide whose tab-list button is 28 px wide, 6 px
    // from its right end, a name 70 px wide and a key 24 px wide; then a bar
    // too narrow for them, and one with no room at all.
    #[test]
    fn sits_before_the_tab_list_button() {
        // The label ends 6 px before the button, as tall as the button and
        // in line with it, with 12 px at its ends and between its texts.
        let geometry = Geometry::new(1.0, 0, BUTTON, (70, 24));
        assert_eq!(
            (geometry.x, geometry.y, geometry.width, geometry.height),
            (760 - 130, 406, 130, 28)
        );
        assert_eq!((geometry.name, geometry.key, geometry.end), (642, 724, 748));
        // At scale 2 every size doubles.
        let button = Area {
            x: 1532,
            y: 812,
            width: 56,
            height: 56,
        };
        let double = Geometry::new(2.0, 0, button, (140, 48));
        assert_eq!((double.x, double.width), (1520 - 260, 260));
        // A narrow bar cuts the label 6 px from the left end of the bar.
        let narrow = Area { x: 100, ..BUTTON };
        let geometry = Geometry::new(1.0, 0, narrow, (70, 24));
        assert_eq!((geometry.x, geometry.width), (6, 88));
        // A bar with no room leaves it empty.
        let none = Area { x: 4, ..BUTTON };
        assert_eq!(Geometry::new(1.0, 0, none, (70, 24)).width, 0);
    }

    // Exercises the drawn label and what the pointer hits.
    // Simulates the label drawn twice in the same place, then in another
    // color, as when the desktop changes its style; skipped when fontconfig
    // is missing.
    #[test]
    fn draws_its_texts_inside_the_label() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts = Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap();
        let colors = Theme::gnome(ColorScheme::Dark, None, false).copy_label;
        let mut view = CopyLabelView::new(colors);
        // Before it is drawn, the pointer hits nothing.
        assert!(!view.contains((750, 420)));
        let reserve = view.reserve(&mut fonts, 1.0) as i32;
        let popup = view.popup(&mut fonts, 1.0, 0, BUTTON).unwrap();
        let area = popup.frame.area;
        assert_eq!(
            (area.x + area.width as i32, area.y, area.height),
            (760, 406, 28)
        );
        // The room it asks for is its width and the gap after it.
        assert_eq!(reserve, area.width as i32 + 6);
        let [row] = popup.rows.as_slice() else {
            panic!("the label has {} rows", popup.rows.len());
        };
        assert!(row.damaged);
        // It has the color of the theme, and every glyph lies inside it.
        assert!(
            row.backgrounds
                .iter()
                .all(|fill| fill.color == colors.background)
        );
        let left = row.backgrounds.iter().map(|fill| fill.x).min().unwrap();
        assert!(row.glyphs.len() >= "Copymode".len() + KEY.len());
        for glyph in row.glyphs {
            assert_eq!(glyph.color, colors.foreground);
            assert!(glyph.x >= left && glyph.x + glyph.bitmap.width as i32 <= 760);
            assert!(glyph.y >= 406 && glyph.y + glyph.bitmap.height as i32 <= 434);
        }
        // The pointer hits it up to its edges.
        assert!(view.contains((left, 406)));
        assert!(view.contains((759, 433)));
        assert!(!view.contains((760, 420)));
        assert!(!view.contains((left - 1, 420)));
        // The same place draws nothing new, and other colors do.
        let mut drawn = |view: &mut CopyLabelView| {
            view.popup(&mut fonts, 1.0, 0, BUTTON).unwrap().rows[0].damaged
        };
        assert!(!drawn(&mut view));
        view.set_colors(CopyLabelColors {
            background: colors.foreground,
            ..colors
        });
        assert!(drawn(&mut view));
    }
}
