use rappel_text::{CellMetrics, Error};

use crate::{
    Area, Fonts, Glyph, Placed, Popup, Row, Shadow, TabListColors,
    popover::{FADE, MARGIN, ROW, ROW_RADIUS, TEXT, border, draw_frame, frame, inset, shadows},
    shapes::{Layer, Line, device, measure},
};

const MIN_WIDTH: f64 = 120.0;
const ROOM: f64 = 1024.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuItem {
    NewTab,
    Rename,
    Close,
}

impl MenuItem {
    const ALL: [MenuItem; 3] = [MenuItem::NewTab, MenuItem::Rename, MenuItem::Close];

    fn label(self) -> &'static str {
        match self {
            MenuItem::NewTab => "New Tab",
            MenuItem::Rename => "Rename",
            MenuItem::Close => "Close",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuAnchor {
    pub up: bool,
    pub bounds: Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuHit {
    Item(MenuItem),
    Inside,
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
    fn new(scale: f64, (x, y): (i32, i32), anchor: MenuAnchor, text: i32) -> Geometry {
        let margin = device(MARGIN, scale);
        let content = inset(scale);
        let row = device(ROW, scale).max(1);
        let narrowest = device(MIN_WIDTH, scale) + 2 * border(scale);
        let wanted = narrowest.max(text + 2 * device(TEXT, scale) + 2 * content);
        let bounds = anchor.bounds;
        let left = bounds.x + margin;
        let right = bounds.x + bounds.width as i32 - margin;
        let width = wanted.min(right - left).max(0);
        let rows = i32::try_from(MenuItem::ALL.len()).unwrap_or(i32::MAX);
        let height = 2 * content + row * rows;
        let top = if anchor.up { y - height } else { y };
        let bottom = bounds.y + bounds.height as i32;
        Geometry {
            scale,
            x: x.min(right - width).max(left),
            y: top.min(bottom - height).max(bounds.y),
            width,
            height,
            content,
            row,
        }
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    fn item_at(&self, y: i32) -> Option<MenuItem> {
        let from = y - self.y - self.content;
        if from < 0 {
            return None;
        }
        let place = usize::try_from(from / self.row).ok()?;
        MenuItem::ALL.get(place).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Text {
    item: MenuItem,
    x: i32,
    baseline: i32,
    end: i32,
}

#[derive(Default)]
struct Layout {
    frame: Layer,
    content: Layer,
    texts: Vec<Text>,
}

impl Layout {
    fn build(
        &mut self,
        colors: &TabListColors,
        selected: Option<usize>,
        geometry: &Geometry,
        cell: CellMetrics,
    ) {
        self.frame.clear();
        self.content.clear();
        self.texts.clear();
        let scale = geometry.scale;
        let (x, y, width) = (geometry.x, geometry.y, geometry.width);
        draw_frame(
            &mut self.frame,
            (x, y),
            (width, geometry.height),
            scale,
            colors,
        );
        let left = x + geometry.content;
        let inner = width - 2 * geometry.content;
        let text = device(TEXT, scale);
        let radius = device(ROW_RADIUS, scale);
        let middle = (geometry.row - cell.height as i32) / 2 + cell.ascent as i32;
        let top = y + geometry.content;
        for (place, &item) in MenuItem::ALL.iter().enumerate() {
            let row_top = top + geometry.row * i32::try_from(place).unwrap_or(i32::MAX);
            if selected == Some(place) {
                let (at, size) = ((left, row_top), (inner, geometry.row));
                self.content.rounded(at, size, radius, colors.row_hover);
                if colors.row_ring.a > 0 {
                    let line = border(scale);
                    let within = (
                        (left + line, row_top + line),
                        (inner - 2 * line, geometry.row - 2 * line),
                    );
                    self.content.rounded(at, size, radius, colors.row_ring);
                    self.content
                        .rounded(within.0, within.1, radius - line, colors.background);
                    self.content
                        .rounded(within.0, within.1, radius - line, colors.row_hover);
                }
            }
            self.texts.push(Text {
                item,
                x: left + text,
                baseline: row_top + middle,
                end: left + inner - text,
            });
        }
    }
}

pub struct TabMenuView {
    at: (i32, i32),
    selected: Option<usize>,
    colors: TabListColors,
    geometry: Option<Geometry>,
    shown: Option<u64>,
    measured: Option<(u64, f64, i32)>,
    damaged: bool,
    layout: Layout,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
    shadows: [Shadow; 2],
}

impl TabMenuView {
    pub fn new(colors: TabListColors) -> Self {
        TabMenuView {
            at: (0, 0),
            selected: None,
            colors,
            geometry: None,
            shown: None,
            measured: None,
            damaged: true,
            layout: Layout::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
            shadows: shadows(1.0),
        }
    }

    pub fn open(&mut self, at: (i32, i32)) {
        self.at = at;
        self.selected = None;
        self.damaged = true;
    }

    pub fn move_selection(&mut self, by: isize) {
        let last = MenuItem::ALL.len() - 1;
        let selected = match self.selected {
            _ if by == 0 => return,
            None if by > 0 => 0,
            None => last,
            Some(place) => place.saturating_add_signed(by).min(last),
        };
        self.damaged |= self.selected != Some(selected);
        self.selected = Some(selected);
    }

    pub fn select(&mut self, item: MenuItem) {
        let place = MenuItem::ALL.iter().position(|&kept| kept == item);
        self.damaged |= self.selected != place;
        self.selected = place;
    }

    pub fn chosen(&self) -> Option<MenuItem> {
        self.selected.map(|place| MenuItem::ALL[place])
    }

    pub fn set_colors(&mut self, colors: TabListColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn hit(&self, at: (i32, i32)) -> Option<MenuHit> {
        let geometry = self.geometry?;
        if !geometry.contains(at) {
            return None;
        }
        let item = geometry.item_at(at.1);
        Some(item.map_or(MenuHit::Inside, MenuHit::Item))
    }

    pub fn popup(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        anchor: MenuAnchor,
    ) -> Result<Popup<'_>, Error> {
        let cell = fonts.cell(scale)?;
        let geometry = self.fit(fonts, scale, anchor);
        let damaged = self.damaged || self.shown != Some(fonts.id());
        if damaged {
            self.shown = Some(fonts.id());
            self.damaged = false;
            self.layout
                .build(&self.colors, self.selected, &geometry, cell);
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
                    id: 8,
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
                    id: 9,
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

    pub fn lay_out(&mut self, fonts: &mut Fonts, scale: f64, anchor: MenuAnchor) {
        self.fit(fonts, scale, anchor);
    }

    fn fit(&mut self, fonts: &mut Fonts, scale: f64, anchor: MenuAnchor) -> Geometry {
        let text = self.text_width(fonts, scale);
        let geometry = Geometry::new(scale, self.at, anchor, text);
        self.damaged |= self.geometry != Some(geometry);
        self.geometry = Some(geometry);
        geometry
    }

    fn text_width(&mut self, fonts: &mut Fonts, scale: f64) -> i32 {
        let id = fonts.id();
        if let Some((kept, at, width)) = self.measured
            && kept == id
            && at == scale
        {
            return width;
        }
        let width = MenuItem::ALL
            .iter()
            .map(|item| measure(fonts, scale, item.label(), ROOM, &mut self.placed))
            .fold(0.0, f64::max)
            .ceil() as i32;
        self.measured = Some((id, scale, width));
        width
    }

    fn place(&mut self, fonts: &mut Fonts, scale: f64) {
        self.glyphs.clear();
        let fade = device(FADE, scale).max(1);
        for text in &self.layout.texts {
            let line = Line {
                x: text.x,
                baseline: text.baseline,
                end: text.end,
                color: self.colors.foreground,
                fade,
            };
            line.place(
                fonts,
                scale,
                text.item.label(),
                &mut self.placed,
                &mut self.glyphs,
            );
        }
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
    const TEXT_WIDTH: i32 = 50;
    const BAND: Area = Area {
        x: 0,
        y: 0,
        width: 800,
        height: 441,
    };
    const DOWN: MenuAnchor = MenuAnchor {
        up: false,
        bounds: BAND,
    };
    const UP: MenuAnchor = MenuAnchor {
        up: true,
        bounds: BAND,
    };

    fn colors(high_contrast: bool) -> TabListColors {
        Theme::gnome(ColorScheme::Dark, None, high_contrast).tab_list
    }

    fn menu(at: (i32, i32)) -> TabMenuView {
        let mut view = TabMenuView::new(colors(false));
        view.open(at);
        view
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn lay_out(view: &mut TabMenuView, anchor: MenuAnchor) -> Layout {
        let geometry = Geometry::new(1.0, view.at, anchor, TEXT_WIDTH);
        view.geometry = Some(geometry);
        let mut layout = Layout::default();
        layout.build(&view.colors, view.selected, &geometry, CELL);
        layout
    }

    fn dump(view: &mut TabMenuView, anchor: MenuAnchor) -> String {
        let layout = lay_out(view, anchor);
        let mut out = String::new();
        for (name, layer) in [("frame", &layout.frame), ("content", &layout.content)] {
            for rect in &layer.fills {
                writeln!(
                    out,
                    "{name} fill {},{} {}x{} {}",
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    hex(rect.color)
                )
                .unwrap();
            }
            for corner in &layer.corners {
                writeln!(
                    out,
                    "{name} corner {},{} r{} {:?} {}",
                    corner.x,
                    corner.y,
                    corner.radius,
                    corner.center,
                    hex(corner.color)
                )
                .unwrap();
            }
        }
        for text in &layout.texts {
            writeln!(
                out,
                "text {:?} at {},{} until {}",
                text.item, text.x, text.baseline, text.end
            )
            .unwrap();
        }
        out
    }

    fn fonts() -> Option<Fonts> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        Some(Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap())
    }

    // Exercises the layout of the menu under a bar at the top.
    // Simulates a right click at 100,20 on a tab of a bar at the top of the
    // band, with labels whose widest is 50 px, and Down pressed once.
    #[test]
    fn lays_out_the_menu_down_from_the_pointer() {
        let mut view = menu((100, 20));
        view.move_selection(1);
        // The menu takes the 120 px of a libadwaita popover menu inside its
        // border of 1 px, since its labels need less, and holds three rows
        // of 32 px, 6 px inside. Its top left corner is at the pointer. The
        // first row is selected, in the foreground at 10%, and the labels
        // start 12 px into their rows.
        insta::assert_snapshot!(dump(&mut view, DOWN), @r"
        frame fill 115,20 92x110 #000000/24
        frame fill 100,35 15x80 #000000/24
        frame fill 207,35 15x80 #000000/24
        frame fill 115,21 92x108 #36363a
        frame fill 101,35 14x80 #36363a
        frame fill 207,35 14x80 #36363a
        frame corner 100,20 r15 BottomRight #000000/24
        frame corner 207,20 r15 BottomLeft #000000/24
        frame corner 100,115 r15 TopRight #000000/24
        frame corner 207,115 r15 TopLeft #000000/24
        frame corner 101,21 r14 BottomRight #36363a
        frame corner 207,21 r14 BottomLeft #36363a
        frame corner 101,115 r14 TopRight #36363a
        frame corner 207,115 r14 TopLeft #36363a
        content fill 116,27 90x32 #ffffff/1a
        content fill 107,36 9x14 #ffffff/1a
        content fill 206,36 9x14 #ffffff/1a
        content corner 107,27 r9 BottomRight #ffffff/1a
        content corner 206,27 r9 BottomLeft #ffffff/1a
        content corner 107,50 r9 TopRight #ffffff/1a
        content corner 206,50 r9 TopLeft #ffffff/1a
        text NewTab at 119,48 until 203
        text Rename at 119,80 until 203
        text Close at 119,112 until 203
        ");
    }

    // Exercises the place of the menu in the band.
    // Simulates a bar under the terminal, so that the menu grows up from
    // the pointer, a click near the right edge of the band, a band too
    // short for the menu and labels wider than the narrowest menu.
    #[test]
    fn keeps_the_menu_in_the_band() {
        // Under the terminal the bottom left corner is at the pointer.
        let geometry = Geometry::new(1.0, (100, 420), UP, TEXT_WIDTH);
        assert_eq!(
            (geometry.x, geometry.y, geometry.width, geometry.height),
            (100, 310, 122, 110)
        );
        // Near the right edge the menu moves left, 6 px from the edge.
        let geometry = Geometry::new(1.0, (790, 20), DOWN, TEXT_WIDTH);
        assert_eq!(geometry.x, 800 - 6 - 122);
        // In a band too short for it, the menu keeps to the band.
        let short = MenuAnchor {
            bounds: Area { height: 60, ..BAND },
            ..DOWN
        };
        let geometry = Geometry::new(1.0, (100, 20), short, TEXT_WIDTH);
        assert_eq!(geometry.y, 0);
        // Wide labels widen the menu: 12 px on each side of the text, 6 px
        // of padding and 1 px of border.
        let geometry = Geometry::new(1.0, (100, 20), DOWN, 200);
        assert_eq!(geometry.width, 200 + 2 * 12 + 2 * 7);
        // At scale 2 every size doubles.
        let geometry = Geometry::new(2.0, (100, 20), DOWN, 2 * TEXT_WIDTH);
        assert_eq!((geometry.width, geometry.height), (244, 220));
    }

    // Exercises what the pointer hits in the menu.
    // Simulates the menu opened at 100,20 under a bar at the top.
    #[test]
    fn finds_the_item_under_the_pointer() {
        let mut view = menu((100, 20));
        lay_out(&mut view, DOWN);
        // Each row gives its item, the padding and the border give the
        // menu itself, and outside the menu there is no hit.
        assert_eq!(view.hit((150, 40)), Some(MenuHit::Item(MenuItem::NewTab)));
        assert_eq!(view.hit((150, 70)), Some(MenuHit::Item(MenuItem::Rename)));
        assert_eq!(view.hit((150, 100)), Some(MenuHit::Item(MenuItem::Close)));
        assert_eq!(view.hit((150, 22)), Some(MenuHit::Inside));
        assert_eq!(view.hit((150, 125)), Some(MenuHit::Inside));
        assert_eq!(view.hit((99, 40)), None);
        assert_eq!(view.hit((150, 130)), None);
    }

    // Exercises the selection with the keys and the pointer.
    // Simulates Up and Down pressed past both ends, and the pointer over
    // an item.
    #[test]
    fn moves_the_selection_between_the_items() {
        // Nothing is selected when the menu opens, so nothing is chosen.
        let mut view = menu((100, 20));
        assert_eq!(view.chosen(), None);
        // Up selects the last item, and stops there going down.
        view.move_selection(-1);
        assert_eq!(view.chosen(), Some(MenuItem::Close));
        view.move_selection(1);
        assert_eq!(view.chosen(), Some(MenuItem::Close));
        // Up stops at the first item.
        view.move_selection(-5);
        assert_eq!(view.chosen(), Some(MenuItem::NewTab));
        // Opening the menu again forgets the selection, and Down selects
        // the first item.
        view.open((100, 20));
        assert_eq!(view.chosen(), None);
        view.move_selection(1);
        assert_eq!(view.chosen(), Some(MenuItem::NewTab));
        // The pointer selects the item it is over.
        view.select(MenuItem::Close);
        assert_eq!(view.chosen(), Some(MenuItem::Close));
    }

    // Exercises the selected row with high contrast.
    // Simulates the last item selected in the high contrast theme.
    #[test]
    fn rings_the_selected_row_with_high_contrast() {
        let mut view = TabMenuView::new(colors(true));
        view.open((100, 20));
        view.select(MenuItem::Close);
        let layout = lay_out(&mut view, DOWN);
        // The row keeps its fill, and a line of 1 px in the border color
        // runs inside its edge, as libadwaita's inset shadow does.
        let colors = colors(true);
        let fills: Vec<_> = layout
            .content
            .fills
            .iter()
            .map(|fill| (fill.x, fill.y, fill.width, fill.height, fill.color))
            .collect();
        assert_eq!(fills[0], (116, 91, 90, 32, colors.row_hover));
        assert_eq!(fills[3], (116, 91, 90, 32, colors.row_ring));
        assert_eq!(fills[6], (116, 92, 90, 30, colors.background));
        assert_eq!(fills[9], (116, 92, 90, 30, colors.row_hover));
    }

    // Exercises the glyphs and the frame of the menu.
    // Simulates the menu opened at 100,20 in the interface font, then at
    // 300,20 and at 100,20 again; skipped when fontconfig is missing.
    #[test]
    fn places_the_labels_in_a_popover() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = menu((100, 20));
        // Laid out when it opens, the menu finds the item under the
        // pointer before it is drawn, and opened again elsewhere, it finds
        // the items at the new place.
        view.lay_out(&mut fonts, 1.0, DOWN);
        assert_eq!(view.hit((150, 40)), Some(MenuHit::Item(MenuItem::NewTab)));
        view.open((300, 20));
        view.lay_out(&mut fonts, 1.0, DOWN);
        assert_eq!(view.hit((150, 40)), None);
        assert_eq!(view.hit((350, 40)), Some(MenuHit::Item(MenuItem::NewTab)));
        view.open((100, 20));
        let popup = view.popup(&mut fonts, 1.0, DOWN).unwrap();
        // The popup casts the shadows of a popover around the menu.
        assert_eq!(popup.frame.area.x, 100);
        assert_eq!(popup.frame.area.y, 20);
        assert_eq!(popup.frame.radius, 15);
        assert_eq!(popup.frame.shadows.len(), 2);
        // The second row holds the seven glyphs of New Tab, the six of
        // Rename and the five of Close, in the foreground.
        let [frame, content] = popup.rows.as_slice() else {
            panic!("the menu has {} rows", popup.rows.len());
        };
        assert!(frame.glyphs.is_empty());
        assert_eq!(content.glyphs.len(), 7 + 6 + 5);
        assert!(
            content
                .glyphs
                .iter()
                .all(|glyph| glyph.color == colors(false).foreground)
        );
    }
}
