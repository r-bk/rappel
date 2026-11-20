use std::rc::Rc;

use rappel_text::{CellMetrics, Error, GlyphKey, draw};

use crate::{
    Area, Fonts, Glyph, Placed, Quadrant, Rgba, Row, TabBarColors,
    shapes::{Layer, Line, device, half},
    theme,
};

const HEIGHT: f64 = 41.0;
const PADDING: f64 = 6.0;
const LINE: f64 = 1.0;
const TOP_RADIUS: f64 = 10.0;
const BASE_RADIUS: f64 = 12.0;
const OVERLAP: f64 = 18.0;
const STRIDE: f64 = 238.0;
const MIN_STRIDE: f64 = 118.0;
const INSET: f64 = 20.0;
const HOVER_HEIGHT: f64 = 28.0;
const DIVIDER_WIDTH: f64 = 2.0;
const DIVIDER_HEIGHT: f64 = 16.0;
const DIVIDER_LEFT: f64 = 8.0;
const DIVIDER_MARGIN: f64 = 2.0;
const CLOSE: f64 = 16.0;
const CLOSE_HIT: f64 = 28.0;
const CLOSE_ICON: f64 = 8.0;
const AFTER_TITLE: f64 = 4.0;
const BUTTON: f64 = 28.0;
const BUTTON_ICON: f64 = 12.0;
const MARGIN: f64 = 6.0;
const FADE: f64 = 18.0;
const CROSS: char = '\u{2573}';
const PLUS: char = '\u{253c}';
const POINTS_DOWN: char = '\u{1fb6d}';
const POINTS_UP: char = '\u{1fb6f}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabHit {
    Tab(usize),
    Close(usize),
    NewTab,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geometry {
    scale: f64,
    below: bool,
    width: i32,
    height: i32,
    count: usize,
    stride: i32,
    overlap: i32,
    scroll: i32,
    end: i32,
    new_tab: i32,
    list: i32,
    button: i32,
    button_top: i32,
}

impl Geometry {
    fn new(
        scale: f64,
        width: u32,
        (count, active): (usize, usize),
        below: bool,
        scroll: i32,
    ) -> Geometry {
        let width = i32::try_from(width).unwrap_or(i32::MAX);
        let button = device(BUTTON, scale);
        let margin = device(MARGIN, scale);
        let overlap = device(OVERLAP, scale);
        let list = width - margin - button;
        let end = list - margin - button;
        let tabs = i32::try_from(count.max(1)).unwrap_or(i32::MAX);
        let stride = ((end - overlap) / tabs)
            .min(device(STRIDE, scale))
            .max(device(MIN_STRIDE, scale));
        let total = stride.saturating_mul(tabs) + overlap;
        let room = end.max(0);
        let active = i32::try_from(active.min(count.saturating_sub(1))).unwrap_or(0);
        let left = active * stride;
        let right = left + stride + overlap;
        let mut scroll = scroll.min(left);
        if right - scroll > room {
            scroll = right - room;
        }
        let scroll = scroll.min(total - room).max(0);
        Geometry {
            scale,
            below,
            width,
            height: TabBarView::height(scale) as i32,
            count,
            stride,
            overlap,
            scroll,
            end: room,
            new_tab: (total - scroll).min(room),
            list,
            button,
            button_top: device(PADDING, scale),
        }
    }

    fn left(&self, index: usize) -> i32 {
        i32::try_from(index).unwrap_or(i32::MAX) * self.stride - self.scroll
    }

    fn tab_width(&self) -> i32 {
        self.stride + self.overlap
    }

    fn close(&self, index: usize) -> (i32, i32, i32) {
        let size = device(CLOSE, self.scale);
        let right = self.left(index) + self.tab_width() - device(INSET, self.scale);
        let top = device(PADDING, self.scale);
        let body = self.height - device(LINE, self.scale).max(1) - top;
        (right - size, top + (body - size) / 2, size)
    }

    fn hit(&self, (x, y): (i32, i32)) -> Option<TabHit> {
        if y < 0 || y >= self.height || x < 0 || x >= self.width {
            return None;
        }
        let y = if self.below { self.height - 1 - y } else { y };
        let top = self.button_top;
        let inside = |left: i32| x >= left && x < left + self.button && y >= top;
        if inside(self.list) && y < top + self.button {
            return Some(TabHit::List);
        }
        if inside(self.new_tab) && y < top + self.button {
            return Some(TabHit::NewTab);
        }
        if x >= self.end {
            return None;
        }
        let margins = device(DIVIDER_WIDTH + 2.0 * DIVIDER_MARGIN, self.scale);
        let from = x + self.scroll - device(BASE_RADIUS, self.scale) + margins / 2;
        if from < 0 {
            return None;
        }
        let index = usize::try_from(from / self.stride).ok()?;
        if index >= self.count {
            return None;
        }
        let (left, top, size) = self.close(index);
        let pad = (device(CLOSE_HIT, self.scale) - size) / 2;
        let close =
            x >= left - pad && x < left + size + pad && y >= top - pad && y < top + size + pad;
        Some(if close {
            TabHit::Close(index)
        } else {
            TabHit::Tab(index)
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Title {
    index: usize,
    x: i32,
    baseline: i32,
    end: i32,
    color: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Icon {
    ch: char,
    x: i32,
    y: i32,
    size: u32,
    color: Rgba,
}

#[derive(Default)]
struct Layout {
    bar: Layer,
    over: Layer,
    titles: Vec<Title>,
    icons: Vec<Icon>,
}

impl Layout {
    fn build(&mut self, view: &TabBarView, geometry: &Geometry, cell: CellMetrics) {
        self.bar.clear();
        self.over.clear();
        self.titles.clear();
        self.icons.clear();
        let scale = geometry.scale;
        let colors = view.colors;
        let (background, ink) = if view.focused {
            (colors.background, colors.foreground)
        } else {
            (colors.backdrop, half(colors.foreground))
        };
        let divider = if view.focused {
            colors.divider
        } else {
            half(colors.divider)
        };
        let height = geometry.height;
        let pad = device(PADDING, scale);
        let line = device(LINE, scale).max(1);
        let base = height - line;
        let tab_width = geometry.tab_width();
        let active = view.active.min(view.titles.len().saturating_sub(1));
        let hovered =
            |index| matches!(view.hover, Some(TabHit::Tab(at) | TabHit::Close(at)) if at == index);
        let shown = !view.titles.is_empty();
        let (hole_left, hole_right) = if shown {
            let left = geometry.left(active);
            (left, left + tab_width)
        } else {
            (geometry.width, geometry.width)
        };
        let bar = &mut self.bar;
        bar.fill((0, 0), (geometry.width, pad), background);
        bar.fill((0, pad), (hole_left, height - pad), background);
        bar.fill(
            (hole_right, pad),
            (geometry.width - hole_right, height - pad),
            background,
        );
        bar.fill((0, base), (hole_left, line), colors.line);
        bar.fill(
            (hole_right, base),
            (geometry.width - hole_right, line),
            colors.line,
        );
        if shown {
            let rb = device(BASE_RADIUS, scale);
            let rt = device(TOP_RADIUS, scale);
            let side = (base - rb - pad).max(0);
            let outline = theme::over(colors.line, background);
            bar.fill((hole_left, pad), (rb, side), background);
            bar.fill((hole_right - rb, pad), (rb, side), background);
            bar.fill((hole_left + rb, pad), (line, side), outline);
            bar.fill((hole_right - rb - line, pad), (line, side), outline);
            bar.fill((hole_left + rb, pad), (tab_width - 2 * rb, line), outline);
            bar.corner(
                (hole_left, base - rb),
                rb + line,
                Quadrant::TopLeft,
                false,
                outline,
            );
            bar.corner(
                (hole_left, base - rb),
                rb,
                Quadrant::TopLeft,
                false,
                background,
            );
            bar.corner(
                (hole_right - rb - line, base - rb),
                rb + line,
                Quadrant::TopRight,
                false,
                outline,
            );
            bar.corner(
                (hole_right - rb, base - rb),
                rb,
                Quadrant::TopRight,
                false,
                background,
            );
            bar.corner(
                (hole_left + rb + line, pad + line),
                rt - line,
                Quadrant::BottomRight,
                true,
                outline,
            );
            bar.corner(
                (hole_left + rb, pad),
                rt,
                Quadrant::BottomRight,
                true,
                background,
            );
            bar.corner(
                (hole_right - rb - rt, pad + line),
                rt - line,
                Quadrant::BottomLeft,
                true,
                outline,
            );
            bar.corner(
                (hole_right - rb - rt, pad),
                rt,
                Quadrant::BottomLeft,
                true,
                background,
            );
        }
        let over = &mut self.over;
        let body = base - pad;
        let inset = device(INSET, scale);
        let baseline = pad + (body - cell.height as i32) / 2 + cell.ascent as i32;
        for index in 0..view.titles.len() {
            let left = geometry.left(index);
            let right = left + tab_width;
            if right <= 0 || left >= geometry.end {
                continue;
            }
            let hover = hovered(index);
            if hover && index != active {
                let rb = device(BASE_RADIUS, scale);
                let rt = device(TOP_RADIUS, scale);
                let x = left + rb;
                let width = tab_width - 2 * rb;
                if x >= 0 && x + width <= geometry.end {
                    over.rounded(
                        (x, pad),
                        (width, device(HOVER_HEIGHT, scale)),
                        rt,
                        colors.hover,
                    );
                }
            }
            if index > 0 && !hover && index != active && index - 1 != active && !hovered(index - 1)
            {
                let x = left + device(DIVIDER_LEFT, scale);
                let size = (device(DIVIDER_WIDTH, scale), device(DIVIDER_HEIGHT, scale));
                if x >= 0 && x + size.0 <= geometry.end {
                    over.fill((x, (height - size.1) / 2), size, divider);
                }
            }
            let close = index == active || hover;
            let mut end = right - inset;
            let (x, y, size) = geometry.close(index);
            if close && x >= 0 && x + size <= geometry.end {
                end = x - device(AFTER_TITLE, scale);
                if view.hover == Some(TabHit::Close(index)) {
                    over.rounded((x, y), (size, size), size / 2, colors.hover);
                }
                let icon = device(CLOSE_ICON, scale).max(1);
                self.icons.push(Icon {
                    ch: CROSS,
                    x: x + (size - icon) / 2,
                    y: y + (size - icon) / 2,
                    size: icon as u32,
                    color: ink,
                });
            }
            self.titles.push(Title {
                index,
                x: left + inset,
                baseline,
                end: end.min(geometry.end),
                color: ink,
            });
        }
        let button = geometry.button;
        let top = geometry.button_top;
        let icon = device(BUTTON_ICON, scale).max(1);
        let arrow = if view.below { POINTS_UP } else { POINTS_DOWN };
        for (left, hit, ch) in [
            (geometry.new_tab, TabHit::NewTab, PLUS),
            (geometry.list, TabHit::List, arrow),
        ] {
            if view.hover == Some(hit) {
                over.rounded((left, top), (button, button), button / 2, colors.hover);
            }
            self.icons.push(Icon {
                ch,
                x: left + (button - icon) / 2,
                y: top + (button - icon) / 2,
                size: icon as u32,
                color: ink,
            });
        }
        if view.below {
            self.bar.flip(height);
            self.over.flip(height);
            for icon in &mut self.icons {
                icon.y = height - icon.y - icon.size as i32;
            }
            let shift = line - pad;
            for title in &mut self.titles {
                title.baseline += shift;
            }
        }
    }
}

pub struct TabBarView {
    titles: Vec<String>,
    active: usize,
    hover: Option<TabHit>,
    below: bool,
    focused: bool,
    colors: TabBarColors,
    scroll: i32,
    geometry: Option<Geometry>,
    shown: Option<(u64, i32)>,
    at: (i32, i32),
    damaged: bool,
    layout: Layout,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl TabBarView {
    pub fn new(colors: TabBarColors) -> Self {
        TabBarView {
            titles: Vec::new(),
            active: 0,
            hover: None,
            below: true,
            focused: true,
            colors,
            scroll: 0,
            geometry: None,
            shown: None,
            at: (0, 0),
            damaged: true,
            layout: Layout::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn height(scale: f64) -> u32 {
        device(HEIGHT, scale).max(1) as u32
    }

    pub fn set_titles<'a>(&mut self, titles: impl IntoIterator<Item = &'a str>) {
        let mut count = 0;
        for (index, title) in titles.into_iter().enumerate() {
            match self.titles.get_mut(index) {
                Some(kept) if kept == title => {}
                Some(kept) => {
                    title.clone_into(kept);
                    self.damaged = true;
                }
                None => {
                    self.titles.push(title.to_owned());
                    self.damaged = true;
                }
            }
            count = index + 1;
        }
        if count < self.titles.len() {
            self.titles.truncate(count);
            self.damaged = true;
        }
    }

    pub fn set_active(&mut self, active: usize) {
        self.damaged |= self.active != active;
        self.active = active;
    }

    pub fn set_hover(&mut self, hover: Option<TabHit>) {
        self.damaged |= self.hover != hover;
        self.hover = hover;
    }

    pub fn set_below(&mut self, below: bool) {
        self.damaged |= self.below != below;
        self.below = below;
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.damaged |= self.focused != focused;
        self.focused = focused;
    }

    pub fn set_colors(&mut self, colors: TabBarColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn hit(&self, (x, y): (i32, i32)) -> Option<TabHit> {
        let (left, top) = self.at;
        self.geometry?.hit((x - left, y - top))
    }

    pub fn list_button(&self, scale: f64, (left, top): (i32, i32), width: u32) -> Area {
        let size = device(BUTTON, scale);
        let margin = device(MARGIN, scale);
        let width = i32::try_from(width).unwrap_or(i32::MAX);
        let y = if self.below {
            Self::height(scale) as i32 - margin - size
        } else {
            margin
        };
        Area {
            x: left + width - margin - size,
            y: top + y,
            width: size as u32,
            height: size as u32,
        }
    }

    pub fn rows(
        &mut self,
        fonts: &mut Fonts,
        scale: f64,
        (left, top): (i32, i32),
        width: u32,
    ) -> Result<[Row<'_>; 2], Error> {
        let cell = fonts.cell(scale)?;
        self.at = (left, top);
        let tabs = (self.titles.len(), self.active);
        let geometry = Geometry::new(scale, width, tabs, self.below, self.scroll);
        let shown = (fonts.id(), left);
        let damaged = self.damaged || self.geometry != Some(geometry) || self.shown != Some(shown);
        if damaged {
            self.scroll = geometry.scroll;
            self.geometry = Some(geometry);
            self.shown = Some(shown);
            self.damaged = false;
            let mut layout = std::mem::take(&mut self.layout);
            layout.build(self, &geometry, cell);
            self.layout = layout;
            self.place(fonts, scale)?;
            self.layout.bar.shift(left);
            self.layout.over.shift(left);
            for glyph in &mut self.glyphs {
                glyph.x += left;
            }
        }
        Ok([
            Row {
                id: 1,
                y: top,
                damaged,
                backgrounds: &self.layout.bar.fills,
                corners: &self.layout.bar.corners,
                glyphs: &[],
                decorations: &[],
            },
            Row {
                id: 2,
                y: top,
                damaged,
                backgrounds: &self.layout.over.fills,
                corners: &self.layout.over.corners,
                glyphs: &self.glyphs,
                decorations: &[],
            },
        ])
    }

    fn place(&mut self, fonts: &mut Fonts, scale: f64) -> Result<(), Error> {
        self.glyphs.clear();
        let fade = device(FADE, scale).max(1);
        for title in &self.layout.titles {
            let line = Line {
                x: title.x,
                baseline: title.baseline,
                end: title.end,
                color: title.color,
                fade,
            };
            line.place(
                fonts,
                scale,
                &self.titles[title.index],
                &mut self.placed,
                &mut self.glyphs,
            );
        }
        for icon in &self.layout.icons {
            let bitmap = Rc::new(draw(icon.ch, icon.size, icon.size));
            self.glyphs.push(Glyph {
                x: icon.x + bitmap.left,
                y: icon.y - bitmap.top,
                key: Some(GlyphKey::drawn(icon.ch, icon.size, icon.size)),
                bitmap,
                color: icon.color,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use rappel_text::{Discovery, RasterKind};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Rect, Theme};

    const CELL: CellMetrics = CellMetrics {
        width: 8,
        height: 18,
        ascent: 14,
    };

    fn colors() -> TabBarColors {
        Theme::gnome(ColorScheme::Dark, None, false).tab_bar
    }

    fn view(titles: &[&str], active: usize, below: bool) -> TabBarView {
        let mut view = TabBarView::new(colors());
        view.set_titles(titles.iter().copied());
        view.set_active(active);
        view.set_below(below);
        view
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn lay_out(view: &mut TabBarView, scale: f64, width: u32) -> Layout {
        let tabs = (view.titles.len(), view.active);
        let geometry = Geometry::new(scale, width, tabs, view.below, view.scroll);
        view.scroll = geometry.scroll;
        view.geometry = Some(geometry);
        let mut layout = Layout::default();
        layout.build(view, &geometry, CELL);
        layout
    }

    fn dump_layer(out: &mut String, name: &str, layer: &Layer) {
        for rect in &layer.fills {
            let Rect {
                x,
                y,
                width,
                height,
                color,
            } = *rect;
            writeln!(out, "{name} fill {x},{y} {width}x{height} {}", hex(color)).unwrap();
        }
        for corner in &layer.corners {
            let side = if corner.outside { "outside" } else { "inside" };
            writeln!(
                out,
                "{name} corner {},{} r{} {:?} {side} {}",
                corner.x,
                corner.y,
                corner.radius,
                corner.center,
                hex(corner.color)
            )
            .unwrap();
        }
    }

    fn dump(view: &mut TabBarView, scale: f64, width: u32) -> String {
        let layout = lay_out(view, scale, width);
        let mut out = String::new();
        dump_layer(&mut out, "bar", &layout.bar);
        dump_layer(&mut out, "over", &layout.over);
        for title in &layout.titles {
            writeln!(
                out,
                "title {} at {},{} until {} {}",
                title.index,
                title.x,
                title.baseline,
                title.end,
                hex(title.color)
            )
            .unwrap();
        }
        for icon in &layout.icons {
            writeln!(
                out,
                "icon {} at {},{} size {} {}",
                icon.ch.escape_unicode(),
                icon.x,
                icon.y,
                icon.size,
                hex(icon.color)
            )
            .unwrap();
        }
        out
    }

    fn dump_over(view: &mut TabBarView, scale: f64, width: u32) -> String {
        dump(view, scale, width)
            .lines()
            .filter(|line| !line.starts_with("bar "))
            .map(|line| format!("{line}\n"))
            .collect()
    }

    fn fonts() -> Option<Fonts> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        Some(Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap())
    }

    // Exercises the shape of the bar, the widths of its tabs and its
    // buttons.
    // Simulates a band 800 px wide at scale 1 that rises from the bottom of
    // the screen, so that its bar sits above the terminal, with three tabs
    // and the second one active.
    #[test]
    fn lays_out_the_tabs_above_the_terminal() {
        let mut view = view(&["one", "two", "three"], 1, false);
        // The bar leaves out the shape of the active tab, with its rounded
        // top and the curves that flow into the terminal at its base, so
        // that the background of the terminal shows there. The line along
        // the terminal runs on around the active tab, inside its edge, in
        // its color over the bar's, and leaves the base of the tab open.
        // Tabs are 256 px wide and overlap by 18 px; the title of the
        // active tab stops before its close button, and the new-tab button
        // follows the last tab, before the tab-list button at the end.
        insta::assert_snapshot!(dump(&mut view, 1.0, 800), @r#"
        bar fill 0,0 800x6 #2e2e32
        bar fill 0,6 238x35 #2e2e32
        bar fill 494,6 306x35 #2e2e32
        bar fill 0,40 238x1 #ffffff/26
        bar fill 494,40 306x1 #ffffff/26
        bar fill 238,6 12x22 #2e2e32
        bar fill 482,6 12x22 #2e2e32
        bar fill 250,6 1x22 #4d4d51
        bar fill 481,6 1x22 #4d4d51
        bar fill 250,6 232x1 #4d4d51
        bar corner 238,28 r13 TopLeft inside #4d4d51
        bar corner 238,28 r12 TopLeft inside #2e2e32
        bar corner 481,28 r13 TopRight inside #4d4d51
        bar corner 482,28 r12 TopRight inside #2e2e32
        bar corner 251,7 r9 BottomRight outside #4d4d51
        bar corner 250,6 r10 BottomRight outside #2e2e32
        bar corner 472,7 r9 BottomLeft outside #4d4d51
        bar corner 472,6 r10 BottomLeft outside #2e2e32
        title 0 at 20,28 until 236 #ffffff
        title 1 at 258,28 until 454 #ffffff
        title 2 at 496,28 until 712 #ffffff
        icon \u{2573} at 462,19 size 8 #ffffff
        icon \u{253c} at 740,14 size 12 #ffffff
        icon \u{1fb6d} at 774,14 size 12 #ffffff
        "#);
    }

    // Exercises the bar under the terminal.
    // Simulates the same band dropping from the top of the screen, which
    // puts the bar under the terminal.
    #[test]
    fn mirrors_the_bar_under_the_terminal() {
        let up = lay_out(&mut view(&["one", "two", "three"], 1, false), 1.0, 800);
        let down = lay_out(&mut view(&["one", "two", "three"], 1, true), 1.0, 800);
        // Every fill and corner lies mirrored from top to bottom, with the
        // curves turned, so that the active tab flows upward into the
        // terminal and the line runs along the top of the bar.
        let height = 41;
        for (up, down) in up.bar.fills.iter().zip(&down.bar.fills) {
            assert_eq!(down.y, height - up.y - up.height as i32);
            assert_eq!(
                (down.x, down.width, down.height),
                (up.x, up.width, up.height)
            );
        }
        assert_eq!(down.bar.fills[3].y, 0);
        let centers: Vec<_> = down
            .bar
            .corners
            .iter()
            .map(|corner| corner.center)
            .collect();
        assert_eq!(
            centers,
            [
                Quadrant::BottomLeft,
                Quadrant::BottomLeft,
                Quadrant::BottomRight,
                Quadrant::BottomRight,
                Quadrant::TopRight,
                Quadrant::TopRight,
                Quadrant::TopLeft,
                Quadrant::TopLeft,
            ]
        );
        // The titles sit in the middle of the tabs, now 1 px from the top,
        // and the arrow of the tab-list button points up, where the list
        // opens.
        assert!(down.titles.iter().all(|title| title.baseline == 23));
        let arrow = down.icons.last().unwrap();
        assert_eq!((arrow.ch, arrow.y), (POINTS_UP, 15));
    }

    // Exercises the look of a tab under the pointer.
    // Simulates the pointer over the close button of the last tab while the
    // first one is active.
    #[test]
    fn shows_the_close_button_and_the_hover_of_the_hovered_tab() {
        let mut view = view(&["one", "two", "three"], 0, false);
        view.set_hover(Some(TabHit::Close(2)));
        // The hovered tab gets a rounded fill between its curves, 28 px
        // tall, and its close button a circle under the cross; the active
        // tab keeps its close button.
        insta::assert_snapshot!(dump_over(&mut view, 1.0, 800), @r#"
        over fill 498,6 212x28 #ffffff/12
        over fill 488,16 10x8 #ffffff/12
        over fill 710,16 10x8 #ffffff/12
        over corner 488,6 r10 BottomRight inside #ffffff/12
        over corner 710,6 r10 BottomLeft inside #ffffff/12
        over corner 488,24 r10 TopRight inside #ffffff/12
        over corner 710,24 r10 TopLeft inside #ffffff/12
        over corner 696,15 r8 BottomRight inside #ffffff/12
        over corner 704,15 r8 BottomLeft inside #ffffff/12
        over corner 696,23 r8 TopRight inside #ffffff/12
        over corner 704,23 r8 TopLeft inside #ffffff/12
        title 0 at 20,28 until 216 #ffffff
        title 1 at 258,28 until 474 #ffffff
        title 2 at 496,28 until 692 #ffffff
        icon \u{2573} at 224,19 size 8 #ffffff
        icon \u{2573} at 700,19 size 8 #ffffff
        icon \u{253c} at 740,14 size 12 #ffffff
        icon \u{1fb6d} at 774,14 size 12 #ffffff
        "#);
    }

    // Exercises the dividers between tabs.
    // Simulates six tabs with the first one active and the pointer over the
    // fourth.
    #[test]
    fn hides_the_dividers_next_to_the_active_and_the_hovered_tab() {
        let mut view = view(&["a"; 6], 0, false);
        view.set_hover(Some(TabHit::Tab(3)));
        let layout = lay_out(&mut view, 1.0, 800);
        // Only the dividers between the second and the third tab and
        // between the fifth and the sixth show, 2 px wide and 16 px tall
        // in the middle of the bar, in the border color.
        let dividers: Vec<_> = layout
            .over
            .fills
            .iter()
            .filter(|fill| fill.width == 2)
            .map(|fill| (fill.x, fill.y, fill.height, fill.color))
            .collect();
        let color = colors().divider;
        assert_eq!(dividers, [(246, 12, 16, color), (603, 12, 16, color)]);
    }

    // Exercises a bar with more tabs than fit.
    // Simulates twenty tabs in a band 800 px wide, then switching to the
    // first, the eleventh and the tenth tab.
    #[test]
    fn scrolls_to_keep_the_active_tab_in_view() {
        let mut view = view(&["tab"; 20], 19, false);
        // Tabs shrink to their minimum, 118 px apart, and the bar scrolls
        // so that the last tab ends where the new-tab button starts.
        let layout = lay_out(&mut view, 1.0, 800);
        assert_eq!(view.scroll, 20 * 118 + 18 - 732);
        assert_eq!(layout.bar.fills[2].x, 732);
        let new_tab = &layout.icons[layout.icons.len() - 2];
        assert_eq!((new_tab.ch, new_tab.x), (PLUS, 740));
        // Tabs scrolled out of view have no title, and the first one in
        // view keeps its title, whose glyphs left of the bar go.
        let first = layout.titles[0];
        assert_eq!(first.index, 13);
        assert!(first.x < 0);
        // The first tab scrolls the bar back to its start, the eleventh
        // to where it just fits, and the tenth, already in view, leaves
        // the bar where it is.
        view.set_active(0);
        lay_out(&mut view, 1.0, 800);
        assert_eq!(view.scroll, 0);
        view.set_active(10);
        lay_out(&mut view, 1.0, 800);
        assert_eq!(view.scroll, 11 * 118 + 18 - 732);
        view.set_active(9);
        lay_out(&mut view, 1.0, 800);
        assert_eq!(view.scroll, 11 * 118 + 18 - 732);
    }

    // Exercises what the pointer hits on the bar.
    // Simulates the bar of three tabs above the terminal and under it.
    #[test]
    fn finds_what_the_pointer_hits() {
        let mut view = view(&["one", "two", "three"], 1, false);
        lay_out(&mut view, 1.0, 800);
        // A tab takes the pointer from 9 px into its left curve to 9 px
        // into its right one, so neighbors meet without a gap; its close
        // button takes 6 px around the cross; the buttons take their 28 px.
        assert_eq!(view.hit((5, 20)), None);
        assert_eq!(view.hit((100, 20)), Some(TabHit::Tab(0)));
        assert_eq!(view.hit((246, 20)), Some(TabHit::Tab(0)));
        assert_eq!(view.hit((247, 20)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((466, 23)), Some(TabHit::Close(1)));
        assert_eq!(view.hit((452, 9)), Some(TabHit::Close(1)));
        assert_eq!(view.hit((451, 9)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((745, 20)), Some(TabHit::NewTab));
        assert_eq!(view.hit((780, 20)), Some(TabHit::List));
        assert_eq!(view.hit((780, 2)), None);
        assert_eq!(view.hit((800, 20)), None);
        // Under the terminal the bar is mirrored, and so are its hits.
        view.set_below(true);
        lay_out(&mut view, 1.0, 800);
        assert_eq!(view.hit((466, 17)), Some(TabHit::Close(1)));
        assert_eq!(view.hit((780, 38)), None);
        // The places are in the pixels of the scene, from where the bar
        // was last drawn.
        view.at = (10, 300);
        assert_eq!(view.hit((476, 317)), Some(TabHit::Close(1)));
        assert_eq!(view.hit((466, 17)), None);
    }

    // Exercises the place of the tab-list button, where the list opens.
    // Simulates the bar above the terminal and under it, at the corner of
    // the scene and lower in it.
    #[test]
    fn gives_the_place_of_the_tab_list_button() {
        let mut view = view(&["one"], 0, false);
        // The button is 28 px square, 6 px from the end of the bar and its
        // far edge, so 7 px from the terminal, where the layout puts it.
        let button = view.list_button(1.0, (0, 0), 800);
        assert_eq!((button.x, button.y, button.width), (766, 6, 28));
        lay_out(&mut view, 1.0, 800);
        assert_eq!(view.hit((780, 20)), Some(TabHit::List));
        view.set_below(true);
        assert_eq!(view.list_button(1.0, (0, 0), 800).y, 7);
        // The place is in the pixels of the scene, and doubles at scale 2.
        let button = view.list_button(1.0, (10, 300), 800);
        assert_eq!((button.x, button.y), (776, 307));
        let double = view.list_button(2.0, (0, 0), 1600);
        assert_eq!((double.x, double.y, double.width), (1532, 14, 56));
    }

    // Exercises the bar at scale 2.
    // Simulates a band 1600 px wide on a monitor at scale 2 with the same
    // three tabs.
    #[test]
    fn doubles_every_size_at_scale_two() {
        let mut view = view(&["one", "two", "three"], 1, false);
        let layout = lay_out(&mut view, 2.0, 1600);
        assert_eq!(TabBarView::height(2.0), 82);
        // The tabs are 512 px wide, 476 px apart, and the line along the
        // terminal is 2 px thick, as is its part around the curves of 24 px
        // at the base of the active tab.
        assert_eq!(layout.bar.fills[1].width, 476);
        assert_eq!(layout.bar.fills[2].x, 476 + 512);
        assert_eq!((layout.bar.fills[3].y, layout.bar.fills[3].height), (80, 2));
        let corners = &layout.bar.corners;
        assert_eq!((corners[0].radius, corners[1].radius), (26, 24));
    }

    // Exercises the bar of a band without the focus.
    // Simulates a band that stays shown while another window has the
    // focus.
    #[test]
    fn fades_its_contents_without_the_focus() {
        let mut view = view(&["one", "two", "three"], 1, false);
        view.set_focus(false);
        let layout = lay_out(&mut view, 1.0, 800);
        // The bar takes the backdrop color, and its titles and icons half
        // their opacity, as libadwaita's tab bar in the backdrop. The line
        // around the active tab takes its color over the backdrop.
        assert_eq!(layout.bar.fills[0].color, colors().backdrop);
        let outline = theme::over(colors().line, colors().backdrop);
        assert_eq!(layout.bar.corners[0].color, outline);
        assert!(layout.titles.iter().all(|title| title.color.a == 128));
        assert!(layout.icons.iter().all(|icon| icon.color.a == 128));
    }

    // Exercises the titles that the bar places.
    // Simulates a short title and one of 100,000 letters, as a program may
    // set; skipped when fontconfig is missing.
    #[test]
    fn places_the_titles_and_fades_a_long_one() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let long = "a".repeat(100_000);
        let mut view = view(&["ab", &long], 0, false);
        let glyphs: Vec<_> = {
            let [bar, over] = view.rows(&mut fonts, 1.0, (0, 0), 800).unwrap();
            assert!(bar.glyphs.is_empty());
            over.glyphs
                .iter()
                .filter(|glyph| glyph.key != Some(GlyphKey::drawn(CROSS, 8, 8)))
                .map(|glyph| (glyph.x, glyph.x + glyph.bitmap.width as i32, glyph.color))
                .collect()
        };
        // The short title shows whole, in the foreground; the long one
        // stops before the end of its tab, and its last glyphs fade out.
        let (short, cut) = (view.layout.titles[0], view.layout.titles[1]);
        let of = |title: Title| -> Vec<(i32, i32, Rgba)> {
            glyphs
                .iter()
                .copied()
                .filter(|&(x, _, _)| x >= title.x && x < title.end)
                .collect()
        };
        assert_eq!(of(short).len(), 2);
        assert!(
            of(short)
                .iter()
                .all(|&(_, _, color)| color == colors().foreground)
        );
        let letters = of(cut);
        assert!(letters.len() > 10 && letters.len() < 100);
        assert!(letters.iter().all(|&(_, right, _)| right <= cut.end));
        assert_eq!(letters[0].2.a, 255);
        assert!(letters.last().unwrap().2.a < 128);
        assert!(view.placed.capacity() < 200);
        // A title of a letter and 100,000 combining accents, which do not
        // advance, stops too: the bar looks at no more characters than its
        // tab has pixels for the title.
        let accents = format!("a{}", "\u{301}".repeat(100_000));
        view.set_titles(["ab", &accents]);
        view.rows(&mut fonts, 1.0, (0, 0), 800).unwrap();
        assert!(view.placed.capacity() < 1000);
    }

    // Exercises when the bar is laid out again.
    // Simulates frames with nothing new, the same titles set again, a new
    // title, another active tab, the pointer over a tab, a move of the bar
    // to the right and down, and new fonts; skipped when fontconfig is
    // missing.
    #[test]
    fn lays_out_the_bar_again_only_when_it_changes() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = view(&["one", "two"], 0, true);
        let damaged = |view: &mut TabBarView, fonts: &mut Fonts, at| {
            let rows = view.rows(fonts, 1.0, at, 800).unwrap();
            rows.iter().all(|row| row.damaged)
        };
        // The first frame lays the bar out and the next one keeps it, as
        // does setting the same titles.
        assert!(damaged(&mut view, &mut fonts, (0, 0)));
        assert!(!damaged(&mut view, &mut fonts, (0, 0)));
        view.set_titles(["one", "two"]);
        assert!(!damaged(&mut view, &mut fonts, (0, 0)));
        // A new title, another active tab and the pointer lay it out again.
        view.set_titles(["one", "vim"]);
        assert!(damaged(&mut view, &mut fonts, (0, 0)));
        view.set_active(1);
        assert!(damaged(&mut view, &mut fonts, (0, 0)));
        view.set_hover(Some(TabHit::Tab(0)));
        assert!(damaged(&mut view, &mut fonts, (0, 0)));
        // A move to the right lays it out again; a move down changes only
        // the top of its rows.
        assert!(damaged(&mut view, &mut fonts, (10, 0)));
        let [bar, _] = view.rows(&mut fonts, 1.0, (10, 300), 800).unwrap();
        assert_eq!((bar.y, bar.damaged), (300, false));
        assert_eq!(bar.backgrounds[0].x, 10);
        // New fonts lay it out again.
        let mut renewed = Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap();
        assert!(damaged(&mut view, &mut renewed, (10, 300)));
    }
}
