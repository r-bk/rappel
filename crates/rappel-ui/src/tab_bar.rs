use rappel_text::{CellMetrics, Error, GlyphKey};
use rappel_vt::Progress;

use crate::{
    Area, Fonts, Glyph, Placed, Quadrant, Rgba, Row, TabBarColors,
    shapes::{Layer, Line, device, half, measure},
    theme,
};

const HEIGHT: f64 = 41.0;
const PADDING: f64 = 6.0;
const LINE: f64 = 1.0;
const TOP_RADIUS: f64 = 10.0;
const BASE_RADIUS: f64 = 12.0;
const OVERLAP: f64 = 18.0;
const MAX_WIDTH: f64 = 256.0;
const MIN_WIDTH: f64 = 64.0;
const SHRUNK_WIDTH: f64 = 136.0;
const INSET: f64 = 20.0;
const HOVER_HEIGHT: f64 = 28.0;
const DIVIDER_WIDTH: f64 = 2.0;
const DIVIDER_HEIGHT: f64 = 16.0;
const DIVIDER_LEFT: f64 = 8.0;
const DIVIDER_MARGIN: f64 = 2.0;
const BUTTON: f64 = 28.0;
const BUTTON_ICON: f64 = 12.0;
const LIST_ICON: f64 = 16.0;
const MARGIN: f64 = 6.0;
const FADE: f64 = 18.0;
const PLUS: char = '\u{253c}';
const TURNS: f64 = 32.0;
const MARK: f64 = 16.0;
const MARK_GAP: f64 = 6.0;
const ATTENTION: f64 = 2.0;
const ATTENTION_SHARE: f64 = 0.6;
const ATTENTION_MIN: f64 = 20.0;
const ATTENTION_MAX: f64 = 180.0;
const EDGE_MARGIN: f64 = 6.0;
const EDGE_INSET: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabHit {
    Tab(usize),
    NewTab,
    List,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub progress: Option<Progress>,
    pub status: Option<Status>,
    pub attention: bool,
    pub agent: bool,
}

impl Mark {
    pub fn steps(&self) -> bool {
        matches!(
            (self.status, self.progress),
            (Some(Status::Working(None)), _) | (None, Some(Progress::Indeterminate))
        )
    }

    pub fn urgency(&self) -> u8 {
        match self.status {
            Some(Status::Error) => 4,
            Some(Status::Blocked) => 3,
            _ if self.attention => 2,
            Some(Status::Done) => 1,
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Working(Option<u8>),
    Blocked,
    Done,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub tab: Option<usize>,
    pub weight: f64,
    pub advance: f64,
    pub shift: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    tab: usize,
    left: i32,
    width: i32,
    full: i32,
}

#[derive(Clone, Debug, PartialEq)]
struct Geometry {
    scale: f64,
    below: bool,
    width: i32,
    height: i32,
    scroll: i32,
    end: i32,
    total: i32,
    new_tab: i32,
    list: i32,
    button: i32,
    button_top: i32,
    places: Vec<Place>,
    dragged: Option<usize>,
}

impl Geometry {
    fn new(
        scale: f64,
        width: u32,
        (slots, active, dragged): (&[Slot], usize, Option<(usize, f64)>),
        below: bool,
        (scroll, reserve): (i32, u32),
    ) -> Geometry {
        let room = room(width.saturating_sub(reserve), scale);
        let width = i32::try_from(width).unwrap_or(i32::MAX);
        let button = device(BUTTON, scale);
        let margin = device(MARGIN, scale);
        let overlap = device(OVERLAP, scale);
        let list = width - margin - button;
        let mut at = 0.0;
        let (mut active_left, mut active_width) = (0, 0);
        let mut places = Vec::with_capacity(slots.len());
        for slot in slots {
            let weight = slot.weight.clamp(0.0, 1.0);
            let advance = slot.advance.max(0.0);
            let full = advance + f64::from(overlap);
            if let Some(tab) = slot.tab {
                let place = Place {
                    tab,
                    left: (at + slot.shift).round() as i32,
                    width: (weight * full).round() as i32,
                    full: full.round() as i32,
                };
                if tab == active {
                    (active_left, active_width) = (at.round() as i32, place.full);
                }
                places.push(place);
            }
            at += weight * advance;
        }
        let total = at.round() as i32 + overlap;
        let mut scroll = scroll;
        if dragged.is_none() {
            let right = active_left + active_width;
            scroll = scroll.min(active_left);
            if right - scroll > room {
                scroll = right - room;
            }
        }
        let scroll = scroll.min(total - room).max(0);
        let mut dragging = None;
        for (index, place) in places.iter_mut().enumerate() {
            place.left -= scroll;
            if let Some((tab, left)) = dragged
                && tab == place.tab
            {
                place.left = left.round() as i32 - scroll;
                place.width = place.full;
                dragging = Some(index);
            }
        }
        Geometry {
            scale,
            below,
            width,
            height: TabBarView::height(scale) as i32,
            scroll,
            end: room,
            total,
            new_tab: (total - scroll).min(room),
            list,
            button,
            button_top: device(PADDING, scale),
            places,
            dragged: dragging,
        }
    }

    fn place(&self, tab: usize) -> Option<Place> {
        self.places.iter().copied().find(|place| place.tab == tab)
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
        let edge = device(BASE_RADIUS, self.scale) - margins / 2;
        let covers = |place: &Place| {
            let edge = edge.min(place.width / 2);
            x >= place.left + edge && x < place.left + place.width - edge
        };
        let dragged = self.dragged.map(|index| self.places[index]);
        dragged
            .iter()
            .chain(&self.places)
            .find(|place| covers(place))
            .map(|place| TabHit::Tab(place.tab))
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
enum Shape {
    Char(char),
    Icon(rappel_text::Icon),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Icon {
    shape: Shape,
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
    fn turn(&mut self, spin: u8) {
        for icon in &mut self.icons {
            if let Shape::Icon(rappel_text::Icon::Dots(step)) = &mut icon.shape {
                *step = spin;
            }
        }
    }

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
        let active = view.active.min(view.titles.len().saturating_sub(1));
        let hovered = |index| view.hover == Some(TabHit::Tab(index));
        let hole = geometry.place(active);
        let (hole_left, hole_right) = hole.map_or((geometry.width, geometry.width), |place| {
            (place.left, place.left + place.width)
        });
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
        if let Some(place) = hole {
            let (rb, rt) = radii(place.width, scale);
            let side = (base - rb - pad).max(0);
            let outline = theme::over(colors.line, background);
            bar.fill((hole_left, pad), (rb, side), background);
            bar.fill((hole_right - rb, pad), (rb, side), background);
            bar.fill((hole_left + rb, pad), (line, side), outline);
            bar.fill((hole_right - rb - line, pad), (line, side), outline);
            bar.fill((hole_left + rb, pad), (place.width - 2 * rb, line), outline);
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
        let hover_height = device(HOVER_HEIGHT, scale);
        let title_top = pad + (hover_height - cell.height as i32) / 2;
        let baseline = title_top + cell.ascent as i32;
        let attention = device(ATTENTION, scale).max(1);
        let title_bottom = title_top + cell.height as i32;
        let attention_y =
            (title_bottom + (base - title_bottom - attention) / 2).min(base - attention);
        let under = |x: i32, width: i32| {
            geometry.dragged.is_some() && x < hole_right && x + width > hole_left
        };
        let mut previous: Option<usize> = None;
        for (order, place) in geometry.places.iter().enumerate() {
            let index = place.tab;
            let left = place.left;
            let right = left + place.width;
            let dragged = geometry.dragged == Some(order);
            let before = previous;
            previous = Some(index);
            if right <= 0 || left >= geometry.end || index >= view.titles.len() {
                continue;
            }
            let hover = hovered(index);
            let (rb, rt) = radii(place.width, scale);
            if hover && index != active {
                let x = left + rb;
                let width = place.width - 2 * rb;
                if width > 0 && x >= 0 && x + width <= geometry.end && !under(x, width) {
                    over.rounded((x, pad), (width, hover_height), rt, colors.hover);
                }
            }
            let next_to = |other: Option<usize>| other.is_some_and(|o| o == active || hovered(o));
            if !dragged && before.is_some() && !hover && index != active && !next_to(before) {
                let x = left + device(DIVIDER_LEFT, scale);
                let size = (device(DIVIDER_WIDTH, scale), device(DIVIDER_HEIGHT, scale));
                if x >= 0 && x + size.0 <= geometry.end && !under(x, size.0) {
                    over.fill((x, (height - size.1) / 2), size, divider);
                }
            }
            let mark = view.marks.get(index).copied().unwrap_or_default();
            if mark.attention {
                let content = f64::from(place.width - 2 * inset).max(0.0) / scale;
                let width = (content * ATTENTION_SHARE).clamp(ATTENTION_MIN, ATTENTION_MAX);
                let width = device(width, scale).max(1);
                let size = (width, attention);
                let x = left + (place.width - width) / 2;
                let (mut from, mut to) = (x.max(0), (x + width).min(geometry.end));
                if index != active && left < hole_left {
                    to = to.min(hole_left);
                } else if index != active {
                    from = from.max(hole_right);
                }
                if to - from >= size.1 && !under(from, to - from) {
                    let size = (to - from, size.1);
                    over.rounded((from, attention_y), size, size.1 / 2, colors.attention);
                }
            }
            let mut x = left + inset;
            let mut end = (right - inset).min(geometry.end);
            if index != active {
                if x < hole_left {
                    end = end.min(hole_left);
                } else if x < hole_right {
                    continue;
                }
            }
            let size = device(MARK, scale).max(1);
            let sparkle = mark.agent.then_some((rappel_text::Icon::Sparkle, ink));
            let status = mark_icon(mark, view.spin, ink, colors.accent, colors.error);
            for (icon, color) in sparkle.into_iter().chain(status) {
                if x + size <= end {
                    self.icons.push(Icon {
                        shape: Shape::Icon(icon),
                        x,
                        y: pad + (hover_height - size) / 2,
                        size: size as u32,
                        color,
                    });
                }
                x += size + device(MARK_GAP, scale);
            }
            if end > x {
                self.titles.push(Title {
                    index,
                    x,
                    baseline,
                    end,
                    color: ink,
                });
            }
        }
        let (mut past_left, mut past_right) = (false, false);
        for place in &geometry.places {
            if view.marks.get(place.tab).is_some_and(|mark| mark.attention) {
                let middle = place.left + place.width / 2;
                past_left |= middle <= 0;
                past_right |= middle >= geometry.end;
            }
        }
        let size = (attention, (body - 2 * device(EDGE_INSET, scale)).max(1));
        let y = pad + device(EDGE_INSET, scale);
        let margin = device(EDGE_MARGIN, scale);
        for (beyond, x) in [
            (past_left, margin),
            (past_right, geometry.end - margin - size.0),
        ] {
            if beyond {
                over.rounded((x, y), size, size.0 / 2, colors.attention);
            }
        }
        let button = geometry.button;
        let top = geometry.button_top;
        let plus = Shape::Char(PLUS);
        let descender = Shape::Icon(rappel_text::Icon::Descender(view.turn));
        for (left, hit, shape, icon) in [
            (geometry.new_tab, TabHit::NewTab, plus, BUTTON_ICON),
            (geometry.list, TabHit::List, descender, LIST_ICON),
        ] {
            if view.hover == Some(hit) {
                over.rounded((left, top), (button, button), button / 2, colors.hover);
            }
            let icon = device(icon, scale).max(1);
            self.icons.push(Icon {
                shape,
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
            let (ascent, cell_height) = (cell.ascent as i32, cell.height as i32);
            for title in &mut self.titles {
                title.baseline = height - title.baseline + 2 * ascent - cell_height;
            }
        }
    }
}

fn room(width: u32, scale: f64) -> i32 {
    let width = i32::try_from(width).unwrap_or(i32::MAX);
    (width - 2 * (device(MARGIN, scale) + device(BUTTON, scale))).max(0)
}

fn fit(texts: &[Option<i32>], scale: f64, width: u32) -> Vec<i32> {
    let overlap = device(OVERLAP, scale);
    let inset = device(INSET, scale);
    let widest = device(MAX_WIDTH, scale);
    let narrowest = device(MIN_WIDTH, scale);
    let shrunk = device(SHRUNK_WIDTH, scale);
    let room = i64::from(room(width, scale));
    let natural: Vec<i32> = texts
        .iter()
        .map(|text| text.map_or(widest, |text| text.saturating_add(2 * inset)))
        .map(|width| width.clamp(narrowest, widest))
        .collect();
    let total = |cap: i32| -> i64 {
        let advances: i64 = natural
            .iter()
            .map(|&width| i64::from(width.min(cap) - overlap))
            .sum();
        advances + i64::from(overlap)
    };
    let cap = if total(widest) <= room {
        widest
    } else if total(shrunk) > room {
        shrunk
    } else {
        let (mut low, mut high) = (shrunk, widest);
        while high - low > 1 {
            let middle = low + (high - low) / 2;
            if total(middle) <= room {
                low = middle;
            } else {
                high = middle;
            }
        }
        low
    };
    natural
        .iter()
        .map(|&width| width.min(cap) - overlap)
        .collect()
}

pub(crate) fn mark_icon(
    mark: Mark,
    spin: u8,
    ink: Rgba,
    accent: Rgba,
    error: Rgba,
) -> Option<(rappel_text::Icon, Rgba)> {
    use rappel_text::Icon;
    Some(match (mark.status, mark.progress) {
        (Some(Status::Working(Some(value))), _) => (Icon::Progress(value), ink),
        (Some(Status::Working(None)), _) => (Icon::Dots(spin), ink),
        (Some(Status::Blocked), _) => (Icon::Exclamation, accent),
        (Some(Status::Done), _) => (Icon::Check, ink),
        (Some(Status::Error), _) => (Icon::Cross, error),
        (None, Some(Progress::Normal(value))) => (Icon::Progress(value), ink),
        (None, Some(Progress::Error(value))) => (Icon::Progress(value.unwrap_or(100)), error),
        (None, Some(Progress::Paused(value))) => (Icon::Progress(value.unwrap_or(0)), half(ink)),
        (None, Some(Progress::Indeterminate)) => (Icon::Dots(spin), ink),
        (None, None) => return None,
    })
}

fn radii(width: i32, scale: f64) -> (i32, i32) {
    let base = device(BASE_RADIUS, scale);
    let top = device(TOP_RADIUS, scale);
    let fit = (f64::from(width) / f64::from(2 * (base + top))).min(1.0);
    (
        (f64::from(base) * fit).floor() as i32,
        (f64::from(top) * fit).floor() as i32,
    )
}

pub struct TabBarView {
    titles: Vec<String>,
    cut: Vec<String>,
    texts: Vec<Option<i32>>,
    contents: Vec<Option<i32>>,
    measured: Option<(u64, u64)>,
    fitted: Option<(u64, u64, u32)>,
    targets: Vec<i32>,
    active: usize,
    reserve: u32,
    unreserved: i32,
    slots: Option<Vec<Slot>>,
    dragged: Option<(usize, f64)>,
    hover: Option<TabHit>,
    turn: u8,
    spin: u8,
    marks: Vec<Mark>,
    below: bool,
    focused: bool,
    colors: TabBarColors,
    scroll: i32,
    geometry: Option<Geometry>,
    shown: Option<(u64, i32)>,
    at: (i32, i32),
    damaged: bool,
    spun: bool,
    layout: Layout,
    glyphs: Vec<Glyph>,
    icon_glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
}

impl TabBarView {
    pub fn new(colors: TabBarColors) -> Self {
        TabBarView {
            titles: Vec::new(),
            cut: Vec::new(),
            texts: Vec::new(),
            contents: Vec::new(),
            measured: None,
            fitted: None,
            targets: Vec::new(),
            active: 0,
            reserve: 0,
            unreserved: 0,
            slots: None,
            dragged: None,
            hover: None,
            turn: 0,
            spin: 0,
            marks: Vec::new(),
            below: true,
            focused: true,
            colors,
            scroll: 0,
            geometry: None,
            shown: None,
            at: (0, 0),
            damaged: true,
            spun: false,
            layout: Layout::default(),
            glyphs: Vec::new(),
            icon_glyphs: Vec::new(),
            placed: Vec::new(),
        }
    }

    pub fn height(scale: f64) -> u32 {
        device(HEIGHT, scale).max(1) as u32
    }

    pub fn min_width(scale: f64) -> u32 {
        (2 * (device(BUTTON, scale) + device(MARGIN, scale))) as u32
    }

    pub fn set_titles<'a>(&mut self, titles: impl IntoIterator<Item = &'a str>) {
        let mut count = 0;
        for (index, title) in titles.into_iter().enumerate() {
            match self.titles.get_mut(index) {
                Some(kept) if kept == title => {}
                Some(kept) => {
                    title.clone_into(kept);
                    self.texts[index] = None;
                    self.damaged = true;
                }
                None => {
                    self.titles.push(title.to_owned());
                    self.texts.push(None);
                    self.damaged = true;
                }
            }
            count = index + 1;
        }
        if count < self.titles.len() {
            self.titles.truncate(count);
            self.texts.truncate(count);
            self.damaged = true;
        }
    }

    pub fn widths(&mut self, fonts: &mut Fonts, scale: f64, width: u32) -> (&[i32], bool) {
        let measured = Some((fonts.id(), scale.to_bits()));
        if self.measured != measured {
            self.measured = measured;
            self.texts.fill(None);
        }
        let fitted = Some((fonts.id(), scale.to_bits(), width));
        let animate = self.fitted == fitted;
        let mut refit = !animate || self.targets.len() != self.texts.len();
        self.fitted = fitted;
        let room = f64::from(device(MAX_WIDTH, scale) - 2 * device(INSET, scale));
        for (text, title) in self.texts.iter_mut().zip(&self.titles) {
            if text.is_none() {
                let pen = measure(fonts, scale, title, room, &mut self.placed);
                *text = Some(pen.ceil() as i32);
                refit = true;
            }
        }
        let mut changed = self.contents.len() != self.texts.len();
        self.contents.resize(self.texts.len(), None);
        for index in 0..self.texts.len() {
            let content = self.content(index, scale);
            changed |= self.contents[index] != content;
            self.contents[index] = content;
        }
        if refit || changed {
            self.targets = fit(&self.contents, scale, width.saturating_sub(self.reserve));
        }
        (&self.targets, animate)
    }

    fn content(&self, index: usize, scale: f64) -> Option<i32> {
        let mark = self.marks.get(index).copied().unwrap_or_default();
        let icons =
            i32::from(mark.agent) + i32::from(mark.progress.is_some() || mark.status.is_some());
        let room = icons * (device(MARK, scale) + device(MARK_GAP, scale));
        self.texts
            .get(index)
            .copied()
            .flatten()
            .map(|text| text.saturating_add(room))
    }

    pub fn reset_widths(&mut self) {
        self.fitted = None;
    }

    pub fn set_reserve(&mut self, reserve: u32) {
        if self.reserve == reserve {
            return;
        }
        if self.reserve == 0 {
            self.unreserved = self.scroll;
        } else if reserve == 0 {
            self.scroll = self.unreserved;
        }
        self.reserve = reserve;
        self.fitted = None;
        self.damaged = true;
    }

    pub fn set_active(&mut self, active: usize) {
        self.damaged |= self.active != active;
        self.active = active;
    }

    pub fn set_slots(&mut self, slots: &[Slot]) {
        if self.slots.as_deref() != Some(slots) {
            self.slots = Some(slots.to_vec());
            self.damaged = true;
        }
    }

    pub fn set_dragged(&mut self, dragged: Option<(usize, f64)>) {
        self.damaged |= self.dragged != dragged;
        self.dragged = dragged;
    }

    pub fn set_hover(&mut self, hover: Option<TabHit>) {
        self.damaged |= self.hover != hover;
        self.hover = hover;
    }

    pub fn set_turn(&mut self, turn: f64) {
        let turn = (turn.clamp(0.0, 1.0) * TURNS).round() as u8;
        self.damaged |= self.turn != turn;
        self.turn = turn;
    }

    pub fn set_spin(&mut self, spin: u8) {
        self.spun |= self.spin != spin && self.marks.iter().any(Mark::steps);
        self.spin = spin;
    }

    pub fn set_marks(&mut self, marks: impl IntoIterator<Item = Mark>) {
        let mut count = 0;
        for (index, mark) in marks.into_iter().enumerate() {
            match self.marks.get_mut(index) {
                Some(kept) if *kept == mark => {}
                Some(kept) => {
                    *kept = mark;
                    self.damaged = true;
                }
                None => {
                    self.marks.push(mark);
                    self.damaged = true;
                }
            }
            count = index + 1;
        }
        if count < self.marks.len() {
            self.marks.truncate(count);
            self.damaged = true;
        }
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

    pub fn cut_title(&self, tab: usize) -> Option<&str> {
        self.cut
            .get(tab)
            .map(String::as_str)
            .filter(|title| !title.is_empty())
    }

    pub fn hit(&self, (x, y): (i32, i32)) -> Option<TabHit> {
        let (left, top) = self.at;
        self.geometry.as_ref()?.hit((x - left, y - top))
    }

    pub fn slot_at(&self, x: i32) -> Option<f64> {
        let geometry = self.geometry.as_ref()?;
        Some(f64::from(x - self.at.0 + geometry.scroll))
    }

    pub fn tab_slot(&self, tab: usize) -> Option<f64> {
        let geometry = self.geometry.as_ref()?;
        let place = geometry.place(tab)?;
        Some(f64::from(place.left + geometry.scroll))
    }

    pub fn tab_left(&self, tab: usize) -> Option<i32> {
        let geometry = self.geometry.as_ref()?;
        Some(self.at.0 + geometry.place(tab)?.left)
    }

    pub fn drag_range(&self, tab: usize) -> Option<(f64, f64)> {
        let geometry = self.geometry.as_ref()?;
        let place = geometry.place(tab)?;
        let end = geometry.end.min(geometry.total - geometry.scroll);
        let low = f64::from(geometry.scroll);
        let high = f64::from(end - place.full + geometry.scroll);
        Some((low, high.max(low)))
    }

    fn geometry(&self, scale: f64, width: u32) -> Geometry {
        let all: Vec<Slot>;
        let slots = match &self.slots {
            Some(slots) => slots.as_slice(),
            None => {
                let contents: Vec<Option<i32>> = (0..self.texts.len())
                    .map(|index| self.content(index, scale))
                    .collect();
                all = fit(&contents, scale, width.saturating_sub(self.reserve))
                    .into_iter()
                    .enumerate()
                    .map(|(tab, advance)| Slot {
                        tab: Some(tab),
                        weight: 1.0,
                        advance: f64::from(advance),
                        shift: 0.0,
                    })
                    .collect();
                &all
            }
        };
        let tabs = (slots, self.active, self.dragged);
        Geometry::new(scale, width, tabs, self.below, (self.scroll, self.reserve))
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
    ) -> Result<[Row<'_>; 3], Error> {
        let cell = fonts.cell(scale)?;
        self.at = (left, top);
        let geometry = self.geometry(scale, width);
        let shown = (fonts.id(), left);
        let damaged =
            self.damaged || self.geometry.as_ref() != Some(&geometry) || self.shown != Some(shown);
        let spun = std::mem::take(&mut self.spun);
        if damaged {
            self.scroll = geometry.scroll;
            self.shown = Some(shown);
            self.damaged = false;
            let mut layout = std::mem::take(&mut self.layout);
            layout.build(self, &geometry, cell);
            self.layout = layout;
            self.geometry = Some(geometry);
            self.place(fonts, scale);
            self.layout.bar.shift(left);
            self.layout.over.shift(left);
            for glyph in &mut self.glyphs {
                glyph.x += left;
            }
        } else if spun {
            self.layout.turn(self.spin);
        }
        let icons_damaged = damaged || spun;
        if icons_damaged {
            self.place_icons(fonts)?;
            for glyph in &mut self.icon_glyphs {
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
                rings: &self.layout.bar.rings,
                glyphs: &[],
                decorations: &[],
                graphs: &[],
                samples: &[],
            },
            Row {
                id: 2,
                y: top,
                damaged,
                backgrounds: &self.layout.over.fills,
                corners: &self.layout.over.corners,
                rings: &self.layout.over.rings,
                glyphs: &self.glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            },
            Row {
                id: 18,
                y: top,
                damaged: icons_damaged,
                backgrounds: &[],
                corners: &[],
                rings: &[],
                glyphs: &self.icon_glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            },
        ])
    }

    fn place(&mut self, fonts: &mut Fonts, scale: f64) {
        self.glyphs.clear();
        self.cut.resize_with(self.titles.len(), String::new);
        for (cut, title) in self.cut.iter_mut().zip(&self.titles) {
            cut.clone_from(title);
        }
        let fade = device(FADE, scale).max(1);
        for title in &self.layout.titles {
            let line = Line {
                x: title.x,
                baseline: title.baseline,
                end: title.end,
                color: title.color,
                fade,
            };
            let pen = line.place(
                fonts,
                scale,
                &self.titles[title.index],
                &mut self.placed,
                &mut self.glyphs,
            );
            let whole = title.x >= 0 && pen <= f64::from(title.end - title.x);
            if let (true, Some(cut)) = (whole, self.cut.get_mut(title.index)) {
                cut.clear();
            }
        }
    }

    fn place_icons(&mut self, fonts: &mut Fonts) -> Result<(), Error> {
        self.icon_glyphs.clear();
        for icon in &self.layout.icons {
            let size = icon.size;
            let (bitmap, key) = match icon.shape {
                Shape::Char(ch) => (
                    fonts.drawn(ch, size, size)?,
                    GlyphKey::drawn(ch, size, size),
                ),
                Shape::Icon(drawn) => (fonts.icon(drawn, size)?, GlyphKey::icon(drawn, size)),
            };
            self.icon_glyphs.push(Glyph {
                x: icon.x + bitmap.left,
                y: icon.y - bitmap.top,
                key: Some(key),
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

    use rappel_text::{Antialias, Discovery, RasterKind, SubpixelOrder};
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
        let geometry = view.geometry(scale, width);
        view.scroll = geometry.scroll;
        let mut layout = Layout::default();
        layout.build(view, &geometry, CELL);
        view.geometry = Some(geometry);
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
            let shape = match icon.shape {
                Shape::Char(ch) => ch.escape_unicode().to_string(),
                Shape::Icon(icon) => format!("{icon:?}"),
            };
            writeln!(
                out,
                "icon {shape} at {},{} size {} {}",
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

    // Exercises the status of a program in the place of the progress:
    // three dots or its share while it works, a disc with an exclamation
    // mark in the accent while it waits on the user, a check mark once it
    // is done, and a disc with a cross in the color of errors when it
    // failed; a status hides the progress that the tab reports besides.
    // Simulates five tabs whose programs report through OSC 7501, the
    // second with a share and with an OSC 9;4 progress too.
    #[test]
    fn marks_the_status_of_a_program_before_the_title() {
        let mut view = view(&["one", "two", "three", "four", "five"], 0, false);
        let status = |status| Mark {
            status: Some(status),
            ..Mark::default()
        };
        view.set_marks([
            status(Status::Working(None)),
            Mark {
                progress: Some(Progress::Normal(10)),
                ..status(Status::Working(Some(60)))
            },
            status(Status::Blocked),
            status(Status::Done),
            status(Status::Error),
        ]);
        let icons: String = dump_over(&mut view, 1.0, 1400)
            .lines()
            .filter(|line| line.starts_with("icon ") || line.starts_with("title "))
            .map(|line| format!("{line}\n"))
            .collect();
        insta::assert_snapshot!(icons, @r"
        title 0 at 42,25 until 236 #ffffff
        title 1 at 280,25 until 474 #ffffff
        title 2 at 518,25 until 712 #ffffff
        title 3 at 756,25 until 950 #ffffff
        title 4 at 994,25 until 1188 #ffffff
        icon Dots(0) at 20,12 size 16 #ffffff
        icon Progress(60) at 258,12 size 16 #ffffff
        icon Exclamation at 496,12 size 16 #81d0ff
        icon Check at 734,12 size 16 #ffffff
        icon Cross at 972,12 size 16 #ff938c
        icon \u{253c} at 1216,14 size 12 #ffffff
        icon Descender(0) at 1372,12 size 16 #ffffff
        ");
    }

    // Exercises the sparkle of a tab that runs an agent: the bar draws it
    // in the ink before the status, or alone when there is none, and
    // widens the tab by the sparkle and its gap, so that the title keeps
    // its room.
    // Simulates a shell, an agent that waits for a prompt and one that is
    // done, first with short titles and then with one long title each,
    // whose widths are measured; the widths are skipped when fontconfig is
    // missing.
    #[test]
    fn marks_the_tabs_of_an_agent_before_the_status() {
        let agent = Mark {
            agent: true,
            ..Mark::default()
        };
        let marks = [
            Mark::default(),
            agent,
            Mark {
                status: Some(Status::Done),
                ..agent
            },
        ];
        let mut bar = view(&["one", "two", "three"], 0, false);
        bar.set_marks(marks);
        let icons: String = dump_over(&mut bar, 1.0, 1400)
            .lines()
            .filter(|line| line.starts_with("icon ") || line.starts_with("title "))
            .map(|line| format!("{line}\n"))
            .collect();
        insta::assert_snapshot!(icons, @r"
        title 0 at 20,25 until 236 #ffffff
        title 1 at 280,25 until 474 #ffffff
        title 2 at 540,25 until 712 #ffffff
        icon Sparkle at 258,12 size 16 #ffffff
        icon Sparkle at 496,12 size 16 #ffffff
        icon Check at 518,12 size 16 #ffffff
        icon \u{253c} at 740,14 size 12 #ffffff
        icon Descender(0) at 1372,12 size 16 #ffffff
        ");
        // Each icon widens its tab by 22 px.
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut bar = view(&["a title of some width"; 3], 0, false);
        bar.set_marks(marks);
        let (widths, _) = bar.widths(&mut fonts, 1.0, 1400);
        assert_eq!([widths[1] - widths[0], widths[2] - widths[1]], [22, 22]);
    }

    // Exercises the steps of the dots: the bar draws the dots of a program
    // that works without a share, and of an OSC 9;4 progress without one,
    // at the step it is given, and a new step places them again only while
    // a tab shows such dots.
    // Simulates the steps that the binary gives the bar while a program
    // works and a copy runs, and after both are done.
    #[test]
    fn steps_the_dots_of_an_unknown_share() {
        let mut view = view(&["one", "two"], 0, false);
        view.set_marks([
            Mark {
                status: Some(Status::Working(None)),
                ..Mark::default()
            },
            Mark {
                progress: Some(Progress::Indeterminate),
                ..Mark::default()
            },
        ]);
        // Both take the step.
        view.set_spin(1);
        let dots: Vec<String> = dump_over(&mut view, 1.0, 800)
            .lines()
            .filter_map(|line| line.strip_prefix("icon Dots"))
            .map(|line| line.split(" at").next().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(dots, ["(1)", "(1)"]);
        // The same step changes nothing, a new one steps the dots again.
        view.spun = false;
        view.set_spin(1);
        assert!(!view.spun);
        view.set_spin(2);
        assert!(view.spun);
        // Without dots, a new step changes nothing.
        view.set_marks([
            Mark {
                status: Some(Status::Done),
                ..Mark::default()
            },
            Mark::default(),
        ]);
        view.spun = false;
        view.set_spin(3);
        assert!(!view.spun);
    }

    // Exercises a new step of the dots: it places again only the icons of
    // the bar, which have a row of their own, and keeps the bar and the
    // titles as they were.
    // Simulates frames of a band whose first tab runs an agent that works,
    // one frame at each step that the binary gives the bar, which starts 10
    // pixels from the left of the window; skipped when fontconfig is
    // missing.
    #[test]
    fn places_only_the_icons_again_at_a_new_step() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = view(&["one", "two"], 0, false);
        view.set_marks([
            Mark {
                status: Some(Status::Working(None)),
                agent: true,
                ..Mark::default()
            },
            Mark::default(),
        ]);
        view.set_spin(1);
        let damaged = |view: &mut TabBarView, fonts: &mut Fonts| {
            let rows = view.rows(fonts, 1.0, (10, 0), 800).unwrap();
            rows.map(|row| row.damaged)
        };
        let dots = |step| Some(GlyphKey::icon(rappel_text::Icon::Dots(step), 16));
        let dots_x = |view: &TabBarView, step| {
            view.icon_glyphs
                .iter()
                .find(|glyph| glyph.key == dots(step))
                .map(|glyph| glyph.x)
        };
        // The first frame lays the whole bar out, the dots at their step.
        assert_eq!(damaged(&mut view, &mut fonts), [true, true, true]);
        let x = dots_x(&view, 1);
        assert!(x.is_some());
        let titles = view.glyphs.len();
        // A new step places again only the icons, the dots at the new
        // step and the sparkle before them, and leaves the titles alone.
        view.set_spin(2);
        assert_eq!(damaged(&mut view, &mut fonts), [false, false, true]);
        let keys: Vec<_> = view.icon_glyphs.iter().map(|glyph| glyph.key).collect();
        assert!(keys.contains(&dots(2)) && !keys.contains(&dots(1)));
        let sparkle = Some(GlyphKey::icon(rappel_text::Icon::Sparkle, 16));
        assert!(keys.contains(&sparkle));
        assert_eq!(view.glyphs.len(), titles);
        // The dots keep their place, shifted once by the left of the bar.
        assert_eq!(dots_x(&view, 2), x);
        // The same step again changes nothing.
        view.set_spin(2);
        assert_eq!(damaged(&mut view, &mut fonts), [false, false, false]);
    }

    // Exercises the marks of the tabs: the progress before the title, in
    // the ink while running, in the color of errors on an error, full when
    // the error has no value, dimmed while paused and as three dots when
    // its share is unknown, and the line under a tab that wants the user, in
    // the accent; the bar is laid out again only when the marks change.
    // Simulates four tabs, the second active, that a build, a failed
    // build, a paused copy and a job without a share report, the first and
    // the last of them marked as printed while rappel was hidden.
    #[test]
    fn marks_the_progress_and_the_tabs_that_want_the_user() {
        let mut view = view(&["one", "two", "three", "four"], 1, false);
        let marks = [
            Mark {
                progress: Some(Progress::Normal(40)),
                status: None,
                attention: true,
                agent: false,
            },
            Mark {
                progress: Some(Progress::Error(None)),
                status: None,
                attention: false,
                agent: false,
            },
            Mark {
                progress: Some(Progress::Paused(Some(30))),
                status: None,
                attention: false,
                agent: false,
            },
            Mark {
                progress: Some(Progress::Indeterminate),
                status: None,
                attention: true,
                agent: false,
            },
        ];
        view.set_marks(marks);
        // Each icon takes 16 px and a gap of 6 px from the start of its
        // title, and the lines of attention run under the first and the
        // last title, 2 px tall, 4 px below its cell and 5 px above the
        // base.
        insta::assert_snapshot!(dump_over(&mut view, 1.0, 1200), @r"
        over fill 64,33 128x2 #81d0ff/80
        over fill 722,12 2x16 #ffffff/26
        over fill 778,33 128x2 #81d0ff/80
        over corner 63,33 r1 BottomRight inside #81d0ff/80
        over corner 192,33 r1 BottomLeft inside #81d0ff/80
        over corner 63,34 r1 TopRight inside #81d0ff/80
        over corner 192,34 r1 TopLeft inside #81d0ff/80
        over corner 777,33 r1 BottomRight inside #81d0ff/80
        over corner 906,33 r1 BottomLeft inside #81d0ff/80
        over corner 777,34 r1 TopRight inside #81d0ff/80
        over corner 906,34 r1 TopLeft inside #81d0ff/80
        title 0 at 42,25 until 236 #ffffff
        title 1 at 280,25 until 474 #ffffff
        title 2 at 518,25 until 712 #ffffff
        title 3 at 756,25 until 950 #ffffff
        icon Progress(40) at 20,12 size 16 #ffffff
        icon Progress(100) at 258,12 size 16 #ff938c
        icon Progress(30) at 496,12 size 16 #ffffff/80
        icon Dots(0) at 734,12 size 16 #ffffff
        icon \u{253c} at 978,14 size 12 #ffffff
        icon Descender(0) at 1172,12 size 16 #ffffff
        ");
        // At other scales the line keeps its share of the tab in logical
        // pixels: 130 of the 216 that a tab of 256 leaves, less its round
        // ends.
        for (scale, wanted) in [(1.25, 160), (2.0, 255)] {
            let layout = lay_out(&mut view, scale, 3000);
            let height = device(ATTENTION, scale) as u32;
            let line = layout
                .over
                .fills
                .iter()
                .find(|fill| fill.color == colors().attention && fill.height == height)
                .unwrap();
            assert_eq!(line.width, wanted, "at scale {scale}");
        }
        // The same marks change nothing; another one lays the bar out
        // again.
        view.damaged = false;
        view.set_marks(marks);
        assert!(!view.damaged);
        view.set_marks([Mark::default(); 4]);
        assert!(view.damaged);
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
        // Titles not measured yet take the widest tab, 256 px, and tabs
        // overlap by 18 px, with no close button, so every title runs to
        // 20 px before the end of its tab; the
        // new-tab button follows the last tab, before the tab-list button
        // at the end.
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
        title 0 at 20,25 until 236 #ffffff
        title 1 at 258,25 until 474 #ffffff
        title 2 at 496,25 until 712 #ffffff
        icon \u{253c} at 740,14 size 12 #ffffff
        icon Descender(0) at 772,12 size 16 #ffffff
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
        // The cells of the titles lie mirrored too, 12 px from the top as
        // they are 12 px from the bottom above the terminal, and the
        // descender of the tab-list button is not mirrored, so it keeps its
        // smaller ring at the upper right.
        assert!(up.titles.iter().all(|title| title.baseline == 25));
        assert!(down.titles.iter().all(|title| title.baseline == 26));
        let descender = down.icons.last().unwrap();
        let rest = Shape::Icon(rappel_text::Icon::Descender(0));
        assert_eq!((descender.shape, descender.y), (rest, 13));
    }

    // Exercises the place of the line of a tab that wants the user: it
    // lies on the terminal's side of the title, midway between the title's
    // cell and the line along the terminal, at least 4 px from each.
    // Simulates two tabs, the first marked and the second active, in a bar
    // above the terminal and under it, at scale 1 and 2.
    #[test]
    fn puts_the_mark_midway_between_the_title_and_the_line() {
        for below in [false, true] {
            for scale in [1.0, 2.0] {
                let mut view = view(&["one", "two"], 1, below);
                let marked = Mark {
                    progress: None,
                    status: None,
                    attention: true,
                    agent: false,
                };
                view.set_marks([marked, Mark::default()]);
                let layout = lay_out(&mut view, scale, 800);
                // Find the mark, the cell of the first title and the line
                // along the terminal.
                let mark = layout
                    .over
                    .fills
                    .iter()
                    .find(|fill| fill.color == colors().attention)
                    .unwrap();
                let (mark_top, mark_bottom) = (mark.y, mark.y + mark.height as i32);
                let cell_top = layout.titles[0].baseline - CELL.ascent as i32;
                let cell_bottom = cell_top + CELL.height as i32;
                let line = device(LINE, scale).max(1);
                let height = TabBarView::height(scale) as i32;
                // Measure the gaps on both sides of the mark.
                let (to_line, to_title) = match below {
                    true => (mark_top - line, cell_top - mark_bottom),
                    false => (height - line - mark_bottom, mark_top - cell_bottom),
                };
                let at = format!("below {below} at scale {scale}");
                assert!(
                    (to_line - to_title).abs() <= 1,
                    "{at}: {to_line} {to_title}"
                );
                assert!(to_title >= device(4.0, scale), "{at}: {to_title}");
                assert!(to_line >= device(4.0, scale), "{at}: {to_line}");
            }
        }
    }

    // Exercises the turn of the descender.
    // Simulates the turns that the binary gives the bar while the tab list
    // opens, and turns past both ends.
    #[test]
    fn turns_the_descender_in_32nds_of_a_half_turn() {
        let mut view = view(&["one"], 0, false);
        let turn = |view: &mut TabBarView, turn: f64| {
            view.set_turn(turn);
            lay_out(view, 1.0, 800).icons.last().unwrap().shape
        };
        let descender = |turn| Shape::Icon(rappel_text::Icon::Descender(turn));
        // Halfway the descender shows a quarter turn, and a turn between
        // two steps takes the nearer one.
        assert_eq!(turn(&mut view, 0.5), descender(16));
        assert_eq!(turn(&mut view, 0.52), descender(17));
        assert_eq!(turn(&mut view, 1.0), descender(32));
        // Turns past the ends stop at them.
        assert_eq!(turn(&mut view, 2.0), descender(32));
        assert_eq!(turn(&mut view, -1.0), descender(0));
    }

    // Exercises the look of a tab under the pointer.
    // Simulates the pointer over the last tab while the first one is
    // active.
    #[test]
    fn shows_the_hover_of_the_hovered_tab() {
        let mut view = view(&["one", "two", "three"], 0, false);
        view.set_hover(Some(TabHit::Tab(2)));
        // The hovered tab gets a rounded fill between its curves, 28 px
        // tall, and neither it nor the active tab shows a close button.
        insta::assert_snapshot!(dump_over(&mut view, 1.0, 800), @r#"
        over fill 498,6 212x28 #ffffff/12
        over fill 488,16 10x8 #ffffff/12
        over fill 710,16 10x8 #ffffff/12
        over corner 488,6 r10 BottomRight inside #ffffff/12
        over corner 710,6 r10 BottomLeft inside #ffffff/12
        over corner 488,24 r10 TopRight inside #ffffff/12
        over corner 710,24 r10 TopLeft inside #ffffff/12
        title 0 at 20,25 until 236 #ffffff
        title 1 at 258,25 until 474 #ffffff
        title 2 at 496,25 until 712 #ffffff
        icon \u{253c} at 740,14 size 12 #ffffff
        icon Descender(0) at 772,12 size 16 #ffffff
        "#);
    }

    // Exercises the hover next to the active tab.
    // Simulates three tabs with the first one active and the pointer over
    // the second.
    #[test]
    fn shows_the_hover_of_a_neighbor_of_the_active_tab() {
        let mut view = view(&["one", "two", "three"], 0, false);
        view.set_hover(Some(TabHit::Tab(1)));
        // The fill of the second tab shows, although it overlaps the curve
        // at the foot of the active tab.
        insta::assert_snapshot!(dump_over(&mut view, 1.0, 800), @r#"
        over fill 260,6 212x28 #ffffff/12
        over fill 250,16 10x8 #ffffff/12
        over fill 472,16 10x8 #ffffff/12
        over corner 250,6 r10 BottomRight inside #ffffff/12
        over corner 472,6 r10 BottomLeft inside #ffffff/12
        over corner 250,24 r10 TopRight inside #ffffff/12
        over corner 472,24 r10 TopLeft inside #ffffff/12
        title 0 at 20,25 until 236 #ffffff
        title 1 at 258,25 until 474 #ffffff
        title 2 at 496,25 until 712 #ffffff
        icon \u{253c} at 740,14 size 12 #ffffff
        icon Descender(0) at 772,12 size 16 #ffffff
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
        // Tabs of long titles shrink to 136 px, 118 px apart, and the bar
        // scrolls so that the last tab ends where the new-tab button
        // starts.
        let layout = lay_out(&mut view, 1.0, 800);
        assert_eq!(view.scroll, 20 * 118 + 18 - 732);
        assert_eq!(layout.bar.fills[2].x, 732);
        let new_tab = &layout.icons[layout.icons.len() - 2];
        assert_eq!((new_tab.shape, new_tab.x), (Shape::Char(PLUS), 740));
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

    // Exercises the marks at the ends of a bar that scrolled: a tab that
    // wants the user, with more than half of it past an end, lights a line
    // at that end, as libadwaita does, and one in view lights none.
    // Simulates twenty tabs in a band 800 px wide, the last one active and
    // the first one marked, then the first one active and the last one
    // marked, then the fourth one marked.
    #[test]
    fn marks_the_ends_past_which_a_tab_wants_the_user() {
        let mut view = view(&["tab"; 20], 19, false);
        let marked = |tab: usize| {
            (0..20).map(move |index| Mark {
                progress: None,
                status: None,
                attention: index == tab,
                agent: false,
            })
        };
        // The lines at the ends are the only fills in the accent taller
        // than the line under a title.
        let edges = |view: &mut TabBarView| -> Vec<i32> {
            let layout = lay_out(view, 1.0, 800);
            layout
                .over
                .fills
                .iter()
                .filter(|fill| fill.color == colors().attention && fill.height > 2)
                .map(|fill| fill.x)
                .collect()
        };
        assert!(edges(&mut view).is_empty());
        // The first tab lies past the left end: its line is 2 px wide, 6
        // px from the end.
        view.set_marks(marked(0));
        assert_eq!(edges(&mut view), [6, 7]);
        // The last tab lies past the right end, where the tabs end at 732
        // px.
        view.set_active(0);
        view.set_marks(marked(19));
        assert_eq!(edges(&mut view), [724, 725]);
        // A tab in view lights no end.
        view.set_marks(marked(3));
        assert!(edges(&mut view).is_empty());
        // A tab cut by the left end, its middle still in view, keeps the
        // part of its line in view and lights no end: in a band 740 px
        // wide the fifteenth tab starts 54 px left of the bar, and its
        // line of 58 px, 39 px into the tab, shows its last 43 px, less
        // its round end.
        view.set_active(19);
        view.set_marks(marked(14));
        let layout = lay_out(&mut view, 1.0, 740);
        let lines: Vec<(i32, u32)> = layout
            .over
            .fills
            .iter()
            .filter(|fill| fill.color == colors().attention)
            .map(|fill| (fill.x, fill.width))
            .collect();
        assert_eq!(lines, [(1, 41)]);
    }

    // Exercises what the pointer hits on the bar.
    // Simulates the bar of three tabs above the terminal and under it.
    #[test]
    fn finds_what_the_pointer_hits() {
        let mut view = view(&["one", "two", "three"], 1, false);
        lay_out(&mut view, 1.0, 800);
        // A tab takes the pointer from 9 px into its left curve to 9 px
        // into its right one, so neighbors meet without a gap, and the end
        // of a tab, where Chrome has a close button, hits the tab; the
        // buttons take their 28 px.
        assert_eq!(view.hit((5, 20)), None);
        assert_eq!(view.hit((100, 20)), Some(TabHit::Tab(0)));
        assert_eq!(view.hit((246, 20)), Some(TabHit::Tab(0)));
        assert_eq!(view.hit((247, 20)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((466, 23)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((484, 20)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((485, 20)), Some(TabHit::Tab(2)));
        assert_eq!(view.hit((745, 20)), Some(TabHit::NewTab));
        assert_eq!(view.hit((780, 20)), Some(TabHit::List));
        assert_eq!(view.hit((780, 2)), None);
        assert_eq!(view.hit((800, 20)), None);
        // Under the terminal the bar is mirrored, and so are its hits.
        view.set_below(true);
        lay_out(&mut view, 1.0, 800);
        assert_eq!(view.hit((300, 17)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((780, 38)), None);
        // The places are in the pixels of the scene, from where the bar
        // was last drawn.
        view.at = (10, 300);
        assert_eq!(view.hit((310, 317)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((300, 17)), None);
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
        // The bar keeps room for its two buttons and the margin before
        // each, which the header bar of window mode leaves it.
        assert_eq!(TabBarView::min_width(1.0), 68);
        let mut narrow = super::tests::view(&["one"], 0, false);
        lay_out(&mut narrow, 1.0, 68);
        assert_eq!(narrow.hit((20, 20)), Some(TabHit::NewTab));
        assert_eq!(narrow.hit((50, 20)), Some(TabHit::List));
    }

    fn slot(tab: Option<usize>, weight: f64, shift: f64) -> Slot {
        Slot {
            tab,
            weight,
            advance: 238.0,
            shift,
        }
    }

    // Exercises a bar whose tabs open and close.
    // Simulates a second tab halfway through opening, then the gap that a
    // closed tab leaves halfway through closing, in a band 800 px wide.
    #[test]
    fn makes_room_for_a_new_tab_and_closes_the_gap_of_a_closed_one() {
        let mut view = view(&["one", "two"], 1, false);
        // The opening tab is half as wide as a tab, and the new-tab button
        // follows it, a tab and a half after the start.
        view.set_slots(&[slot(Some(0), 1.0, 0.0), slot(Some(1), 0.5, 0.0)]);
        let layout = lay_out(&mut view, 1.0, 800);
        let opening = view.geometry.as_ref().unwrap().place(1).unwrap();
        assert_eq!((opening.left, opening.width), (238, 128));
        let new_tab = &layout.icons[layout.icons.len() - 2];
        assert_eq!(new_tab.x, 357 + 18 + 8);
        // A gap half a tab wide lies between the first and the second tab,
        // with no title and nothing that the pointer hits.
        view.set_slots(&[
            slot(Some(0), 1.0, 0.0),
            slot(None, 0.5, 0.0),
            slot(Some(1), 1.0, 0.0),
        ]);
        let layout = lay_out(&mut view, 1.0, 800);
        assert_eq!(view.geometry.as_ref().unwrap().place(1).unwrap().left, 357);
        assert_eq!(layout.titles.len(), 2);
        assert_eq!(view.hit((300, 20)), None);
        assert_eq!(view.hit((400, 20)), Some(TabHit::Tab(1)));
    }

    // Exercises the shape of a tab narrower than its curves.
    // Simulates the active tab at a tenth of its width, early in its
    // opening.
    #[test]
    fn narrows_the_curves_of_a_narrow_tab() {
        let mut view = view(&["one", "two"], 1, false);
        view.set_slots(&[slot(Some(0), 1.0, 0.0), slot(Some(1), 0.1, 0.0)]);
        let layout = lay_out(&mut view, 1.0, 800);
        // The tab is 26 px wide, too narrow for curves of 12 px and corners
        // of 10 px, which shrink to fit it, and it has no title yet.
        let radii: Vec<_> = layout.bar.corners.iter().map(|c| c.radius).collect();
        assert_eq!(radii, [8, 7, 8, 7, 4, 5, 4, 5]);
        assert_eq!(layout.titles.len(), 1);
    }

    // Exercises a tab that the pointer drags.
    // Simulates the first of three tabs dragged 309 px to the right, over
    // the second, which has not moved aside yet, and the third moving
    // aside, a third of the way.
    #[test]
    fn draws_the_dragged_tab_above_the_others() {
        let mut view = view(&["one", "two", "three"], 0, false);
        view.set_slots(&[
            slot(Some(0), 1.0, 0.0),
            slot(Some(1), 1.0, 0.0),
            slot(Some(2), 1.0, -79.0),
        ]);
        view.set_dragged(Some((0, 309.0)));
        let layout = lay_out(&mut view, 1.0, 800);
        // The dragged tab, which is active, leaves its hole in the bar where
        // the pointer has it, and takes the pointer there, above the second.
        assert_eq!(layout.bar.fills[1].width, 309);
        assert_eq!(view.hit((400, 20)), Some(TabHit::Tab(0)));
        assert_eq!(view.hit((300, 20)), Some(TabHit::Tab(1)));
        assert_eq!(view.geometry.as_ref().unwrap().place(2).unwrap().left, 397);
        // The title of the second tab stops at the hole, and the third,
        // which starts inside the hole, shows no title.
        let titles: Vec<_> = layout.titles.iter().map(|t| (t.index, t.end)).collect();
        assert_eq!(titles, [(0, 545), (1, 309)]);
        // The divider of the third tab, inside the hole, does not show.
        assert!(layout.over.fills.is_empty());
        // Nor does the fill of the second tab when the pointer is over it.
        view.set_hover(Some(TabHit::Tab(1)));
        let layout = lay_out(&mut view, 1.0, 800);
        assert!(layout.over.fills.is_empty());
    }

    // Exercises the places that a drag and the field of a name read from
    // the bar.
    // Simulates the bar of three tabs of different widths drawn at 10,300
    // in the scene.
    #[test]
    fn gives_the_places_of_a_drag_in_pixels() {
        let mut view = view(&["one", "two", "three"], 0, false);
        view.texts = vec![Some(400), Some(8), Some(400)];
        lay_out(&mut view, 1.0, 800);
        view.at = (10, 300);
        // A place in the scene, in pixels from the start of the bar, and
        // the place of each tab.
        assert_eq!(view.slot_at(10 + 119), Some(119.0));
        assert_eq!(view.tab_slot(1), Some(238.0));
        assert_eq!(view.tab_slot(2), Some(284.0));
        // A dragged tab stays between the start of the bar and the end of
        // the last tab, so the narrow one goes further.
        assert_eq!(view.drag_range(0), Some((0.0, 284.0)));
        assert_eq!(view.drag_range(1), Some((0.0, 476.0)));
        // The left edge of a tab in the scene, where the field of its name
        // opens.
        assert_eq!(view.tab_left(0), Some(10));
        assert_eq!(view.tab_left(2), Some(10 + 284));
        assert_eq!(view.tab_left(3), None);
    }

    // Exercises the widths of tabs that fit their titles.
    // Simulates titles of 8, 33, 150 and 400 px in a band 800 px wide.
    #[test]
    fn fits_each_tab_to_its_title() {
        let mut view = view(&["~", "bash", "vim notes.md", "long"], 3, false);
        view.texts = vec![Some(8), Some(33), Some(150), Some(400)];
        lay_out(&mut view, 1.0, 800);
        // A tab is its title and 20 px on each side, at least 64 px wide,
        // as Chrome's pinned tabs, and at most 256 px; its title runs to
        // 20 px before its end.
        let places: Vec<_> = view
            .geometry
            .as_ref()
            .unwrap()
            .places
            .iter()
            .map(|place| (place.left, place.width))
            .collect();
        assert_eq!(places, [(0, 64), (46, 73), (101, 190), (273, 256)]);
        let layout = lay_out(&mut view, 1.0, 800);
        let titles: Vec<_> = layout.titles.iter().map(|t| (t.x, t.end)).collect();
        assert_eq!(titles, [(20, 44), (66, 99), (121, 271), (293, 509)]);
        // The new-tab button follows the last tab.
        let new_tab = &layout.icons[layout.icons.len() - 2];
        assert_eq!(new_tab.x, 273 + 256 + 8);
        // A tab takes the pointer between its curves, as before.
        assert_eq!(view.hit((54, 20)), Some(TabHit::Tab(0)));
        assert_eq!(view.hit((56, 20)), Some(TabHit::Tab(1)));
        assert_eq!(view.hit((300, 20)), Some(TabHit::Tab(3)));
        // A tab with progress grows by its icon and the gap after it, 22
        // px, and its title keeps its room.
        view.set_marks([
            Mark::default(),
            Mark {
                progress: Some(Progress::Normal(10)),
                status: None,
                attention: false,
                agent: false,
            },
        ]);
        let layout = lay_out(&mut view, 1.0, 800);
        let places: Vec<_> = view
            .geometry
            .as_ref()
            .unwrap()
            .places
            .iter()
            .map(|place| (place.left, place.width))
            .collect();
        assert_eq!(places, [(0, 64), (46, 95), (123, 190), (295, 256)]);
        assert_eq!((layout.titles[1].x, layout.titles[1].end), (88, 121));
    }

    // Exercises tabs that do not fit the bar.
    // Simulates two short titles and four long ones in a band 800 px wide,
    // then two short titles and ten long ones.
    #[test]
    fn shrinks_the_widest_tabs_first() {
        // The long tabs shrink to the widest width that lets all tabs fit,
        // 173 px, and the short ones keep their 64 px.
        let six = [Some(8), Some(8), Some(400), Some(400), Some(400), Some(400)];
        assert_eq!(fit(&six, 1.0, 800), [46, 46, 155, 155, 155, 155]);
        // The long tabs shrink no narrower than 136 px, so that their
        // titles keep 96 px, and past that the bar scrolls.
        let mut twelve = vec![Some(8), Some(8)];
        twelve.extend([Some(400); 10]);
        let advances = fit(&twelve, 1.0, 800);
        assert_eq!(advances[..3], [46, 46, 118]);
        assert!(advances[2..].iter().all(|&advance| advance == 118));
        let mut view = view(&["a"; 12], 11, false);
        view.texts = twelve;
        lay_out(&mut view, 1.0, 800);
        assert_eq!(view.scroll, 2 * 46 + 10 * 118 + 18 - 732);
        // A tab narrower than 136 px keeps its own width while the long
        // ones shrink to 136 px.
        let mut mid = vec![Some(60)];
        mid.extend([Some(400); 10]);
        assert_eq!(fit(&mid, 1.0, 800)[..2], [100 - 18, 118]);
    }

    // Exercises the room kept for the label of copy mode at the end of the
    // bar.
    // Simulates a bar 800 px wide with one short tab, then with ten long
    // ones and the last active, and 136 px kept, then given back.
    #[test]
    fn keeps_room_at_its_end() {
        let ends = |view: &TabBarView| {
            let geometry = view.geometry.as_ref().unwrap();
            let last = geometry.places.last().unwrap();
            (last.left + last.width, geometry.new_tab, geometry.list)
        };
        // A short tab and the new-tab button stay where they are.
        let mut one = view(&["~"], 0, false);
        one.texts = vec![Some(8)];
        lay_out(&mut one, 1.0, 800);
        let before = ends(&one);
        one.set_reserve(136);
        lay_out(&mut one, 1.0, 800);
        assert_eq!(ends(&one), before);
        // Tabs that fill the bar end 136 px earlier with the new-tab
        // button, the active one in view, and the tab-list button stays.
        let mut ten = view(&["a"; 10], 9, false);
        ten.texts = vec![Some(400); 10];
        lay_out(&mut ten, 1.0, 800);
        assert_eq!(ends(&ten), (732, 732, 766));
        ten.set_reserve(136);
        lay_out(&mut ten, 1.0, 800);
        assert_eq!(ends(&ten), (596, 596, 766));
        // The room given back puts them where they were.
        ten.set_reserve(0);
        lay_out(&mut ten, 1.0, 800);
        assert_eq!(ends(&ten), (732, 732, 766));
        // So it does when the active tab, the seventh, came into view from
        // the left, which leaves it at the right end with tabs after it.
        for active in [0, 6] {
            ten.set_active(active);
            lay_out(&mut ten, 1.0, 800);
        }
        let scroll = ten.scroll;
        assert_eq!(scroll, 7 * 118 + 18 - 732);
        ten.set_reserve(136);
        lay_out(&mut ten, 1.0, 800);
        assert_eq!(ten.scroll, scroll + 136);
        ten.set_reserve(0);
        lay_out(&mut ten, 1.0, 800);
        assert_eq!(ten.scroll, scroll);
        // A bar narrower than the room it keeps shows no tab past its
        // start.
        ten.set_active(9);
        ten.set_reserve(136);
        lay_out(&mut ten, 1.0, 120);
        assert_eq!(ends(&ten), (0, 0, 86));
    }

    // Exercises the widths at other scales.
    // Simulates a title of 10 px and one of 1,000 px at scales 2 and 1.25.
    #[test]
    fn fits_the_tabs_in_device_pixels() {
        // At scale 2 a tab is at least 128 px and at most 512 px wide,
        // overlapping by 36 px.
        assert_eq!(fit(&[Some(10), Some(1000)], 2.0, 1600), [92, 476]);
        // At 1.25 the sizes round to whole pixels: 80 px at least, 320 px
        // at most, an overlap of 23 px.
        assert_eq!(fit(&[Some(10), Some(1000)], 1.25, 1000), [57, 297]);
    }

    // Exercises the measured widths of the titles.
    // Simulates a short title and one of 100,000 letters, a frame with
    // nothing new, a new title, a wider bar, scale 2, new fonts and a show
    // of the band; skipped when fontconfig is missing.
    #[test]
    fn measures_the_titles_and_says_when_widths_move() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let long = "a".repeat(100_000);
        let mut view = view(&["ab", &long], 0, false);
        // The short title takes the narrowest tab and the long one the
        // widest, measured no further than the widest tab holds. The first
        // widths come at once.
        let (widths, animate) = view.widths(&mut fonts, 1.0, 800);
        assert_eq!((widths, animate), (&[46, 238][..], false));
        assert!(view.placed.capacity() < 200);
        // From then on the tabs move to their widths, as to that of a new
        // title, which is measured again.
        assert!(view.widths(&mut fonts, 1.0, 800).1);
        view.set_titles(["ab", "a title of some width"]);
        let (widths, animate) = view.widths(&mut fonts, 1.0, 800);
        assert!(animate && widths[1] > 46 && widths[1] < 238);
        // Room kept at the end of the bar narrows a long title, and widens
        // it again once given back, both at once, since tabs that move to
        // their widths would run past the room until they get there.
        view.set_titles(["ab", &long]);
        view.set_reserve(550);
        let (widths, animate) = view.widths(&mut fonts, 1.0, 800);
        assert_eq!((widths, animate), (&[46, 118][..], false));
        assert!(view.widths(&mut fonts, 1.0, 800).1);
        view.set_reserve(0);
        let (widths, animate) = view.widths(&mut fonts, 1.0, 800);
        assert_eq!((widths, animate), (&[46, 238][..], false));
        // A wider bar, another scale, new fonts and a reset set them at
        // once. At scale 2 the short title takes the narrowest tab of the
        // scale.
        assert!(!view.widths(&mut fonts, 1.0, 900).1);
        let (widths, animate) = view.widths(&mut fonts, 2.0, 1600);
        assert_eq!((widths[0], animate), (92, false));
        let mut renewed = Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap();
        assert!(!view.widths(&mut renewed, 2.0, 1600).1);
        assert!(view.widths(&mut renewed, 2.0, 1600).1);
        view.reset_widths();
        assert!(!view.widths(&mut renewed, 2.0, 1600).1);
    }

    // Exercises titles whose last letter reaches past its advance.
    // Simulates titles that end in letters with little room on their
    // right, in subpixel text, whose filter widens every bitmap; skipped
    // when fontconfig is missing.
    #[test]
    fn keeps_the_last_letter_of_a_fitted_title() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let spec = FontSpec {
            antialias: Antialias::Subpixel(SubpixelOrder::Rgb),
            ..FontSpec::new("sans", 11.0)
        };
        let mut fonts = Fonts::new(&spec, RasterKind::default()).unwrap();
        let titles = ["mostly wavy", "a fast surf", "the lazy dog ran far"];
        let mut view = view(&titles, 0, false);
        // Fit the tabs to the titles and place them.
        view.widths(&mut fonts, 1.0, 800);
        let ends: Vec<_> = {
            view.rows(&mut fonts, 1.0, (0, 0), 800).unwrap();
            view.layout.titles.iter().map(|t| (t.x, t.end)).collect()
        };
        // Every letter of every title shows whole, so none was dropped at
        // the end of its tab. A glyph may start a little left of its title,
        // where the filter widens it, but not in the title before.
        for ((x, end), title) in ends.iter().zip(titles) {
            let start = x - INSET as i32;
            let inked = view
                .glyphs
                .iter()
                .filter(|glyph| glyph.x >= start && glyph.x < *end && glyph.bitmap.width > 0)
                .count();
            let letters = title.chars().filter(|ch| *ch != ' ').count();
            assert_eq!(inked, letters, "{title}");
        }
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
            let [bar, over, _] = view.rows(&mut fonts, 1.0, (0, 0), 800).unwrap();
            assert!(bar.glyphs.is_empty());
            over.glyphs
                .iter()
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

    // Exercises the titles that the bar reports cut, those it does not
    // show whole, as its last layout drew them: one that fades out before
    // the end of its tab, one that starts left of a scrolled bar and one of
    // a tab out of view, and not one that shows whole.
    // Simulates a short title and a title of 100,000 letters, then the long
    // title replaced by a short one, before and after the bar is laid out
    // again, then twenty tabs that scroll the bar.
    #[test]
    fn reports_the_titles_that_it_cuts() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let long = "a".repeat(100_000);
        let mut bar = view(&["ab", &long], 0, false);
        // The long title is cut and the short one is not; past the last tab
        // there is no title.
        bar.rows(&mut fonts, 1.0, (0, 0), 800).unwrap();
        assert_eq!(bar.cut_title(0), None);
        assert_eq!(bar.cut_title(1), Some(long.as_str()));
        assert_eq!(bar.cut_title(2), None);
        // A short title takes the place of the long one: until the bar is
        // laid out again, it reports the long title it drew, and then none.
        bar.set_titles(["ab", "cd"]);
        assert_eq!(bar.cut_title(1), Some(long.as_str()));
        bar.rows(&mut fonts, 1.0, (0, 0), 800).unwrap();
        assert_eq!(bar.cut_title(1), None);
        // In a scrolled bar the first tab in view starts left of the bar
        // and the first tab is out of view, so both are cut, while the
        // last one shows whole.
        let mut scrolled = view(&["tab"; 20], 19, false);
        scrolled.rows(&mut fonts, 1.0, (0, 0), 800).unwrap();
        assert_eq!(scrolled.cut_title(13), Some("tab"));
        assert_eq!(scrolled.cut_title(0), Some("tab"));
        assert_eq!(scrolled.cut_title(19), None);
    }

    // Exercises when the bar is laid out again.
    // Simulates frames with nothing new, the same titles set again, a new
    // title, another active tab, the pointer over a tab, turns of the
    // descender, a move of the bar to the right and down, and new fonts;
    // skipped when fontconfig is missing.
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
        // A turn of the descender lays it out again, unless it rounds to
        // the step that shows.
        view.set_turn(0.5);
        assert!(damaged(&mut view, &mut fonts, (0, 0)));
        view.set_turn(0.51);
        assert!(!damaged(&mut view, &mut fonts, (0, 0)));
        // A move to the right lays it out again; a move down changes only
        // the top of its rows.
        assert!(damaged(&mut view, &mut fonts, (10, 0)));
        let [bar, _, _] = view.rows(&mut fonts, 1.0, (10, 300), 800).unwrap();
        assert_eq!((bar.y, bar.damaged), (300, false));
        assert_eq!(bar.backgrounds[0].x, 10);
        // New fonts lay it out again.
        let mut renewed = Fonts::new(&FontSpec::new("sans", 11.0), RasterKind::default()).unwrap();
        assert!(damaged(&mut view, &mut renewed, (10, 300)));
    }
}
