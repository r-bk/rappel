use std::ops::Range;

use rappel_sysmon::{Card, History, Load, Memory, Options, Program, Ring};
use rappel_text::Error;

use crate::{
    Area, FontStyle, Fonts, Glyph, Graph, GraphBase, GraphStyle, MonitorColors, Placed, Rgba, Row,
    shapes::{Layer, device},
    theme::over,
};

mod claude;
mod fill;
mod glow;
mod led;
mod list;

pub use list::{ListPlace, MonitorListHit, MonitorListView};

const ID: u64 = 19;
const HEIGHT: f64 = 64.0;
const COMPACT: f64 = 32.0;
const COLUMN: f64 = 240.0;
const SIDES: f64 = 8.0;
const LINE: f64 = 1.0;
const LEAST_TOP: f64 = 1024.0;
const UNIT_SAMPLES: usize = 2;
const TAIL: usize = 135;
const DECAY: f64 = 0.95;
const STEPS: [f64; 3] = [1.0, 2.0, 5.0];
const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
const SHORT_UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
const DOWN: &str = "\u{2193}";
const UP: &str = "\u{2191}";
const NONE: &str = "-";
const ITEMS: f64 = 7.0;
const SEGMENTS: usize = 20;
const TOP: usize = 3;
const TIMES: &str = "\u{d7}";
const LOAD: &str = "LOAD";
const LOAD_GAP: f64 = 4.0;
const CROWDED: f64 = 4.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MonitorTheme {
    #[default]
    Glow,
    Led,
    Fill,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MonitorSide {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MonitorRank {
    #[default]
    Cpu,
    Memory,
    Disk,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorLook {
    pub theme: MonitorTheme,
    pub compact: bool,
    pub warning: f32,
    pub critical: f32,
}

impl MonitorLook {
    fn level(&self, share: f32) -> usize {
        if share >= self.critical {
            2
        } else if share >= self.warning {
            1
        } else {
            0
        }
    }
}

impl Default for MonitorLook {
    fn default() -> Self {
        MonitorLook {
            theme: MonitorTheme::default(),
            compact: false,
            warning: 0.7,
            critical: 0.9,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MonitorClaude {
    pub sessions: usize,
    pub busy: usize,
    pub subagents: usize,
    pub limits: [Option<MonitorLimit>; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorLimit {
    pub used: f32,
    pub gone: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitorDay {
    Today,
    Tomorrow,
    On { weekday: u8, day: u8, month: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MonitorWindow {
    pub used: f32,
    pub resets: MonitorDay,
    pub at: (u8, u8),
    pub left: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorSession {
    pub name: String,
    pub busy: bool,
    pub subagents: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Rates {
    upper: Vec<f32>,
    lower: Vec<f32>,
    unit: usize,
}

impl Rates {
    fn set(&mut self, upper: &Ring, lower: &Ring) {
        self.upper.clear();
        self.upper.extend(upper.iter());
        self.lower.clear();
        self.lower.extend(lower.iter());
        self.unit = scaled(f64::from(self.most(UNIT_SAMPLES))).1;
    }

    fn most(&self, newest: usize) -> f32 {
        let first = |series: &[f32]| series.len().saturating_sub(newest);
        let upper = &self.upper[first(&self.upper)..];
        let lower = &self.lower[first(&self.lower)..];
        upper.iter().chain(lower).copied().fold(0.0, f32::max)
    }

    fn top(&self, style: GraphStyle, width: i32) -> f64 {
        let shown = style.span(width.max(0) as u32) as usize;
        match style {
            GraphStyle::Cells { .. } => self.held(shown).max(LEAST_TOP),
            GraphStyle::Area { .. } => scale_top(f64::from(self.most(shown))),
        }
    }

    fn held(&self, shown: usize) -> f64 {
        let held = |series: &[f32]| {
            let ages = series.iter().rev().enumerate();
            let weighed = ages.map(|(age, &rate)| {
                let past = i32::try_from((age + 1).saturating_sub(shown)).unwrap_or(i32::MAX);
                f64::from(rate) * DECAY.powi(past)
            });
            weighed.fold(0.0, f64::max)
        };
        held(&self.upper).max(held(&self.lower))
    }

    fn now(&self) -> Option<(f64, f64)> {
        Some((
            f64::from(*self.upper.last()?),
            f64::from(*self.lower.last()?),
        ))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Data {
    cards: Vec<Card>,
    per_core: bool,
    span: u32,
    cpu: Vec<f32>,
    cores: Vec<f32>,
    load: Option<Load>,
    network: Rates,
    disk: Rates,
    memory: Option<Memory>,
    rank: MonitorRank,
    top: Vec<Program>,
    claude: Option<MonitorClaude>,
}

#[derive(Clone, Copy, PartialEq)]
struct Shown {
    fonts: (u64, u64),
    scale: f64,
    left: i32,
    size: (u32, u32),
    look: MonitorLook,
    colors: MonitorColors,
    side: MonitorSide,
    open: Option<(Card, MonitorRank)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Frame {
    fn right(self) -> i32 {
        self.x + self.width
    }

    fn bottom(self) -> i32 {
        self.y + self.height
    }

    fn inset(self, (left, top): (i32, i32), (right, bottom): (i32, i32)) -> Frame {
        Frame {
            x: self.x + left,
            y: self.y + top,
            width: (self.width - left - right).max(0),
            height: (self.height - top - bottom).max(0),
        }
    }

    fn rows(self, scale: f64, (top, height): (f64, f64)) -> Frame {
        let start = device(top, scale);
        Frame {
            y: self.y + start,
            height: device(top + height, scale) - start,
            ..self
        }
    }
}

struct Look<'a> {
    scale: f64,
    column: bool,
    look: MonitorLook,
    colors: &'a MonitorColors,
    data: &'a Data,
    open: Option<(Card, Rgba)>,
}

impl Look<'_> {
    fn px(&self, logical: f64) -> i32 {
        device(logical, self.scale)
    }

    fn level(&self, share: f32) -> usize {
        self.look.level(share)
    }

    fn levels(&self, room: f32) -> [f32; 2] {
        [self.look.warning * room, self.look.critical * room]
    }

    fn cpu_now(&self) -> Option<f32> {
        self.data.cpu.last().copied()
    }

    fn cpu_color(&self) -> Rgba {
        let share = self.cpu_now().unwrap_or(0.0);
        self.colors.cpu[self.level(share)]
    }

    fn shade(&self, alpha: f64) -> Rgba {
        faded(self.colors.shade, alpha)
    }
}

#[derive(Default)]
struct Out {
    layer: Layer,
    graphs: Vec<Graph>,
    samples: Vec<f32>,
    texts: Texts,
    glyphs: Vec<Glyph>,
    tops: Vec<(usize, usize)>,
    claude: claude::Pending,
    cards: Vec<(Card, Frame)>,
}

impl Out {
    fn clear(&mut self) {
        self.layer.clear();
        self.graphs.clear();
        self.samples.clear();
        self.texts.clear();
        self.glyphs.clear();
        self.tops.clear();
        self.claude.clear();
        self.cards.clear();
    }

    fn shares(&mut self, shares: &[f32], room: f32) -> Range<usize> {
        let start = self.samples.len();
        self.samples.extend(shares.iter().map(|share| share * room));
        start..self.samples.len()
    }

    fn rates(&mut self, rates: &[f32], top: f64, room: f32) -> Range<usize> {
        let start = self.samples.len();
        let shares = rates
            .iter()
            .map(|&rate| (f64::from(rate) / top) as f32 * room);
        self.samples.extend(shares);
        start..self.samples.len()
    }

    fn graph(&mut self, frame: Frame, samples: Range<usize>, base: GraphBase) -> &mut Graph {
        let index = self.graphs.len();
        self.graphs.push(Graph {
            x: frame.x,
            y: frame.y,
            width: frame.width.max(0) as u32,
            height: frame.height.max(0) as u32,
            samples,
            base,
            colors: [Rgba::default(); 3],
            levels: [2.0, 2.0],
            style: GraphStyle::Area {
                span: 2,
                line: 0.0,
                glow: 0.0,
                fill_at_line: 0.0,
                fill_at_base: 0.0,
            },
            clip: None,
        });
        &mut self.graphs[index]
    }

    fn bar(
        &mut self,
        frame: Frame,
        parts: &[(f64, Rgba)],
        (track, surface): (Rgba, Rgba),
        radius: i32,
    ) {
        self.layer
            .fill((frame.x, frame.y), (frame.width, frame.height), track);
        let mut x = frame.x;
        for &(share, color) in parts {
            let end =
                (frame.x + (share * f64::from(frame.width)).round() as i32).min(frame.right());
            self.layer
                .fill((x, frame.y), (end - x, frame.height), color);
            x = x.max(end);
        }
        let radius = radius.min(frame.height / 2).min(frame.width / 2);
        mask_corners(&mut self.layer, frame, radius, surface);
    }
}

pub struct MonitorView {
    look: MonitorLook,
    colors: MonitorColors,
    side: MonitorSide,
    open: Option<(Card, MonitorRank)>,
    data: Data,
    damaged: bool,
    fresh: bool,
    shown: Option<Shown>,
    top: i32,
    out: Out,
}

impl MonitorView {
    pub fn new(look: MonitorLook, colors: MonitorColors) -> Self {
        MonitorView {
            look,
            colors,
            side: MonitorSide::Top,
            open: None,
            data: Data::default(),
            damaged: true,
            fresh: false,
            shown: None,
            top: 0,
            out: Out::default(),
        }
    }

    pub fn height(scale: f64, compact: bool) -> u32 {
        device(if compact { COMPACT } else { HEIGHT }, scale).max(1) as u32
    }

    pub fn set_look(&mut self, look: MonitorLook) {
        self.look = look;
    }

    pub fn set_colors(&mut self, colors: MonitorColors) {
        self.colors = colors;
    }

    pub fn width(scale: f64) -> u32 {
        device(COLUMN, scale).max(1) as u32
    }

    pub fn set_side(&mut self, side: MonitorSide) {
        self.side = side;
    }

    pub fn set_open(&mut self, open: Option<(Card, MonitorRank)>) {
        self.open = open;
    }

    pub fn card_at(&self, (x, y): (i32, i32)) -> Option<(Card, Area)> {
        let y = y - self.top;
        let (card, frame) = self.laid_out().find(|(_, frame)| {
            (frame.x..frame.right()).contains(&x) && (frame.y..frame.bottom()).contains(&y)
        })?;
        Some((card, self.area(frame)))
    }

    pub fn card_area(&self, card: Card) -> Option<Area> {
        let (_, frame) = self.laid_out().find(|&(laid, _)| laid == card)?;
        Some(self.area(frame))
    }

    fn laid_out(&self) -> impl Iterator<Item = (Card, Frame)> + '_ {
        let cards = self.shown.map(|_| &self.out.cards);
        cards.into_iter().flatten().copied()
    }

    fn area(&self, frame: Frame) -> Area {
        Area {
            x: frame.x,
            y: frame.y + self.top,
            width: frame.width.max(0) as u32,
            height: frame.height.max(0) as u32,
        }
    }

    pub fn set_history(&mut self, history: &History, options: &Options) {
        let data = &mut self.data;
        data.cards.clone_from(&options.cards);
        data.per_core = options.per_core;
        data.span = options.history.try_into().unwrap_or(u32::MAX);
        data.cpu.clear();
        data.cpu.extend(history.cpu.iter());
        data.cores.clear();
        data.cores
            .extend(history.cores.iter().filter_map(Ring::last));
        data.network.set(&history.sent, &history.received);
        data.disk.set(&history.read, &history.written);
        data.load = history.latest.load;
        data.memory = history.latest.memory;
        self.damaged = true;
    }

    pub fn samples_wanted(&self) -> usize {
        match self.columns_shown() {
            0 => 0,
            columns => columns + TAIL,
        }
    }

    fn columns_shown(&self) -> usize {
        let shown = self.shown.filter(|shown| shown.look == self.look);
        let graphs = shown.map(|_| &self.out.graphs).into_iter().flatten();
        let cells = graphs.filter(|graph| matches!(graph.style, GraphStyle::Cells { .. }));
        let columns = cells.map(|graph| graph.style.span(graph.width) as usize);
        columns.max().unwrap_or(0)
    }

    pub fn set_top(&mut self, rank: MonitorRank, programs: &[Program]) {
        let data = &mut self.data;
        data.rank = rank;
        data.top.clear();
        let order = ranked(programs, rank, TOP);
        data.top
            .extend(order.into_iter().map(|index| programs[index].clone()));
        self.damaged = true;
    }

    pub fn set_claude(&mut self, claude: Option<MonitorClaude>) {
        if self.data.claude != claude {
            self.data.claude = claude;
            self.damaged = true;
        }
    }

    pub fn lay_out(
        &mut self,
        (fonts, mono): (&mut Fonts, &mut Fonts),
        scale: f64,
        (left, top): (i32, i32),
        size: (u32, u32),
    ) -> Result<(), Error> {
        let shown = Shown {
            fonts: (fonts.id(), mono.id()),
            scale,
            left,
            size,
            look: self.look,
            colors: self.colors,
            side: self.side,
            open: self.open,
        };
        self.top = top;
        let damaged = self.damaged || self.shown != Some(shown);
        if damaged {
            self.shown = None;
            self.out.clear();
            self.build((fonts, mono), scale, size)?;
            let out = &mut self.out;
            out.texts.emit(&mut out.glyphs);
            out.layer.shift(left);
            for graph in &mut out.graphs {
                graph.x += left;
                if let Some(clip) = &mut graph.clip {
                    clip.x += left;
                }
            }
            for glyph in &mut out.glyphs {
                glyph.x += left;
            }
            for (_, frame) in &mut out.cards {
                frame.x += left;
            }
            self.shown = Some(shown);
            self.damaged = false;
        }
        self.fresh = damaged;
        Ok(())
    }

    pub fn row(&self) -> Row<'_> {
        let out = &self.out;
        Row {
            id: ID,
            y: self.top,
            damaged: self.fresh,
            backgrounds: &out.layer.fills,
            corners: &out.layer.corners,
            rings: &out.layer.rings,
            glyphs: &out.glyphs,
            decorations: &[],
            graphs: &out.graphs,
            samples: &out.samples,
        }
    }

    fn build(
        &mut self,
        fonts: (&mut Fonts, &mut Fonts),
        scale: f64,
        (width, height): (u32, u32),
    ) -> Result<(), Error> {
        let width = i32::try_from(width).unwrap_or(i32::MAX);
        let height = i32::try_from(height).unwrap_or(i32::MAX);
        let line = device(LINE, scale).max(1);
        let (at, size) = match self.side {
            MonitorSide::Top => ((0, height - line), (width, line.min(height))),
            MonitorSide::Bottom => ((0, 0), (width, line.min(height))),
            MonitorSide::Left => ((width - line, 0), (line.min(width), height)),
            MonitorSide::Right => ((0, 0), (line.min(width), height)),
        };
        self.out.layer.fill(at, size, self.colors.line);
        let look = Look {
            scale,
            column: matches!(self.side, MonitorSide::Left | MonitorSide::Right),
            look: self.look,
            colors: &self.colors,
            data: &self.data,
            open: (self.open).map(|(card, tab)| (card, list_hue(&self.colors, card, tab))),
        };
        let panel = Frame {
            x: 0,
            y: 0,
            width,
            height,
        };
        match self.look.theme {
            MonitorTheme::Glow => glow::lay_out(&look, panel, &mut self.out, fonts)?,
            MonitorTheme::Led => led::lay_out(&look, panel, &mut self.out, fonts)?,
            MonitorTheme::Fill => fill::lay_out(&look, panel, &mut self.out, fonts)?,
        }
        fit_top(&look, &mut self.out);
        Ok(())
    }
}

fn cards(look: &Look, panel: Frame, (top, height): (f64, f64), gap: f64) -> Vec<(Card, Frame)> {
    let cards = &look.data.cards;
    let sides = look.px(SIDES);
    if look.column {
        let column = cards.iter().enumerate().map(|(index, &card)| {
            let top = top + index as f64 * (height + gap);
            let frame = panel.rows(look.scale, (top, height));
            let frame = Frame {
                x: panel.x + sides,
                width: panel.width - 2 * sides,
                ..frame
            };
            (card, frame)
        });
        return column
            .take_while(|(_, frame)| frame.bottom() <= panel.bottom())
            .collect();
    }
    let full = |card: Card| match card {
        Card::Memory | Card::ClaudeUsage | Card::ClaudeSessions => 0.5,
        Card::Cpu | Card::Network | Card::Disk | Card::Top => 1.0,
    };
    let crowded = cards.iter().map(|&card| full(card)).sum::<f64>() > CROWDED;
    let weight = |card: Card| match card {
        Card::Disk if crowded => 0.5,
        card => full(card),
    };
    let total: f64 = cards.iter().map(|&card| weight(card)).sum();
    let gap = look.px(gap);
    let count = cards.len() as i32;
    let room = f64::from((panel.width - 2 * sides - (count - 1).max(0) * gap).max(0));
    let mut before = 0.0;
    let frame = panel.rows(look.scale, (top, height));
    if frame.bottom() > panel.bottom() {
        return Vec::new();
    }
    cards
        .iter()
        .enumerate()
        .map(|(index, &card)| {
            let start = (before / total * room).round() as i32;
            before += weight(card);
            let end = (before / total * room).round() as i32;
            let x = panel.x + sides + start + index as i32 * gap;
            let frame = Frame {
                x,
                width: end - start,
                ..frame
            };
            (card, frame)
        })
        .collect()
}

fn room(height: i32) -> f32 {
    if height > 1 {
        (height - 1) as f32 / height as f32
    } else {
        1.0
    }
}

fn scale_top(most: f64) -> f64 {
    let most = most.max(LEAST_TOP);
    let mut unit = 1.0;
    while most / unit >= 1000.0 {
        unit *= 1024.0;
    }
    let mut decade = unit;
    loop {
        for step in STEPS {
            if step * decade >= most {
                return step * decade;
            }
        }
        decade *= 10.0;
    }
}

fn percent(share: Option<f32>) -> String {
    match share {
        Some(share) => format!("{}", (share.clamp(0.0, 1.0) * 100.0).round()),
        None => NONE.to_owned(),
    }
}

fn load_color(look: MonitorLook, colors: &MonitorColors, load: Load) -> Rgba {
    match look.level(load.one / load.cpus.max(1) as f32) {
        0 => colors.ink,
        level => colors.cpu[level],
    }
}

fn load_number(load: f32) -> String {
    if load < 10.0 {
        format!("{load:.2}")
    } else if load < 100.0 {
        format!("{load:.1}")
    } else {
        format!("{load:.0}")
    }
}

fn scaled(value: f64) -> (f64, usize) {
    let mut value = value.max(0.0);
    let mut unit = 0;
    while value >= 999.5 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    (value, unit)
}

fn number(value: f64, unit: usize) -> String {
    if unit == 0 || value >= 9.95 {
        format!("{value:.0}")
    } else {
        format!("{value:.1}")
    }
}

fn rate(value: Option<f64>) -> (String, &'static str, &'static str) {
    rate_in(value, value.map_or(0, |value| scaled(value).1))
}

fn rate_in(value: Option<f64>, unit: usize) -> (String, &'static str, &'static str) {
    match value {
        Some(value) => {
            let value = value.max(0.0) / 1024f64.powi(unit as i32);
            (number(value, unit), UNITS[unit], SHORT_UNITS[unit])
        }
        None => (NONE.to_owned(), "", ""),
    }
}

fn gib(bytes: u64, unit: usize) -> String {
    let value = bytes as f64 / 1024f64.powi(unit as i32);
    format!("{value:.1}")
}

fn memory_unit(memory: &Memory) -> usize {
    scaled(memory.total as f64).1.max(1)
}

fn memory_parts(memory: &Memory) -> (f64, f64) {
    let total = memory.total.max(1) as f64;
    let used = (memory.used as f64 / total).clamp(0.0, 1.0);
    let cache = memory.available.saturating_sub(memory.free) as f64 / total;
    (used, cache.clamp(0.0, 1.0 - used))
}

fn swap_share(memory: &Memory) -> Option<f64> {
    (memory.swap_total > 0)
        .then(|| (memory.swap_used as f64 / memory.swap_total as f64).clamp(0.0, 1.0))
}

fn core_bars(look: &Look, out: &mut Out, strip: Frame, full: bool, track: Rgba) {
    let cores = &look.data.cores;
    let count = cores.len() as i32;
    if count == 0 || strip.width <= 0 || strip.height <= 0 {
        return;
    }
    let gap = if strip.width >= count * look.px(3.0) {
        look.px(2.0)
    } else {
        0
    };
    for (index, &load) in cores.iter().enumerate() {
        let index = index as i32;
        let start = strip.x + index * (strip.width + gap) / count;
        let end = strip.x + (index + 1) * (strip.width + gap) / count - gap;
        let width = (end - start).max(1);
        out.layer
            .fill((start, strip.y), (width, strip.height), track);
        let height = match full {
            true if load >= 0.1 => strip.height,
            true => 0,
            false => ((load.clamp(0.0, 1.0) * strip.height as f32).round() as i32).max(1),
        };
        let color = look.colors.cpu[look.level(load)];
        out.layer
            .fill((start, strip.bottom() - height), (width, height), color);
    }
}

fn used_parts(look: &Look, used: f64, color: Rgba) -> Vec<(f64, Rgba)> {
    let [warning, critical] = [look.look.warning, look.look.critical].map(f64::from);
    let mut parts = vec![(used.min(warning), color)];
    if used > warning {
        parts.push((used.min(critical), look.colors.cpu[1]));
    }
    if used > critical {
        parts.push((used, look.colors.cpu[2]));
    }
    parts
}

fn mask_corners(layer: &mut Layer, frame: Frame, radius: i32, color: Rgba) {
    use crate::Quadrant::*;
    if radius <= 0 {
        return;
    }
    let (left, top) = (frame.x, frame.y);
    let (right, bottom) = (frame.right() - radius, frame.bottom() - radius);
    layer.corner((left, top), radius, BottomRight, true, color);
    layer.corner((right, top), radius, BottomLeft, true, color);
    layer.corner((left, bottom), radius, TopRight, true, color);
    layer.corner((right, bottom), radius, TopLeft, true, color);
}

fn faded(color: Rgba, alpha: f64) -> Rgba {
    Rgba {
        a: (f64::from(color.a) * alpha).round() as u8,
        ..color
    }
}

fn mixed(color: Rgba, alpha: f64, under: Rgba) -> Rgba {
    over(faded(color, alpha), under)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Units {
    Long,
    Short,
    Brief,
}

#[derive(Clone, Copy)]
struct Values {
    value: Font,
    unit: Font,
    dim: Rgba,
    units: Units,
    marks: (f64, f64),
}

struct Labels {
    long: usize,
    short: usize,
    value: usize,
    load: Option<usize>,
    room: i32,
    sub: Option<(usize, usize)>,
}

#[derive(Clone, Copy)]
struct LoadStyle {
    label: Option<(Font, Rgba, f64)>,
    value: Font,
}

fn load_text(
    look: &Look,
    out: &mut Out,
    card: Card,
    place: Place,
    style: LoadStyle,
) -> Option<usize> {
    let load = look.data.load.filter(|_| card == Card::Cpu)?;
    let ((middle, bounds), x) = (place, place.1.0);
    let run = out.texts.run(x, false, middle, bounds);
    let mut gap = 0.0;
    if let Some((font, color, spacing)) = style.label {
        out.texts.add(font, LOAD, color, (0.0, spacing));
        gap = LOAD_GAP * look.scale;
    }
    let text = load_number(load.one);
    out.texts.add(
        style.value,
        &text,
        load_color(look.look, look.colors, load),
        (gap, 0.0),
    );
    Some(run)
}

type Place = ((i32, i32), (i32, i32));

fn names(look: &Look, card: Card) -> (&'static str, &'static str) {
    match card {
        Card::Cpu => ("CPU", "CPU"),
        Card::Memory => ("MEMORY", "MEM"),
        Card::Network => ("NETWORK", "NET"),
        Card::Disk => ("DISK", "DISK"),
        Card::Top => match look.data.rank {
            MonitorRank::Cpu => ("TOP \u{b7} CPU", "TOP"),
            MonitorRank::Memory => ("TOP \u{b7} MEMORY", "TOP"),
            MonitorRank::Disk => ("TOP \u{b7} DISK", "TOP"),
        },
        Card::ClaudeUsage | Card::ClaudeSessions => ("CLAUDE", "CLAUDE"),
    }
}

fn list_hue(colors: &MonitorColors, card: Card, tab: MonitorRank) -> Rgba {
    match card {
        Card::Network => colors.received,
        Card::ClaudeUsage | Card::ClaudeSessions => colors.claude,
        _ => rank_hue(colors, tab),
    }
}

fn ring(look: &Look, out: &mut Out, card: Card, frame: Frame, radius: i32) {
    let Some((_, hue)) = look.open.filter(|&(open, _)| open == card) else {
        return;
    };
    let line = look.px(LINE).max(1);
    let at = (frame.x - line, frame.y - line);
    let size = (frame.width + 2 * line, frame.height + 2 * line);
    out.layer.rounded(at, size, radius + line, hue);
}

fn font_size(fonts: &Fonts, scale: f64, font: Font) -> f64 {
    let spec = fonts.spec();
    scale * font.px / (spec.points * spec.dpi / 72.0).max(1.0)
}

fn rank_hue(colors: &MonitorColors, rank: MonitorRank) -> Rgba {
    match rank {
        MonitorRank::Cpu => colors.cpu[0],
        MonitorRank::Memory => colors.memory,
        MonitorRank::Disk => colors.read,
    }
}

fn amount(program: &Program, rank: MonitorRank) -> Option<f64> {
    match rank {
        MonitorRank::Cpu => program.cpu.map(f64::from),
        MonitorRank::Memory => Some(program.memory as f64),
        MonitorRank::Disk => program.disk.map(|io| io.read + io.written),
    }
}

fn ranked(programs: &[Program], rank: MonitorRank, count: usize) -> Vec<usize> {
    let mut order: Vec<(f64, usize)> = (programs.iter().enumerate())
        .filter_map(|(index, program)| Some((amount(program, rank)?, index)))
        .collect();
    order.sort_by(|(left, first), (right, second)| {
        let names = || programs[*first].name.cmp(&programs[*second].name);
        right.total_cmp(left).then_with(names)
    });
    order.truncate(count);
    order.into_iter().map(|(_, index)| index).collect()
}

fn amount_text(program: &Program, rank: MonitorRank, units: Units) -> String {
    let Some(amount) = amount(program, rank) else {
        return NONE.to_owned();
    };
    if rank == MonitorRank::Cpu {
        return format!("{:.1}%", amount.clamp(0.0, 1.0) * 100.0);
    }
    let (value, unit) = scaled(amount);
    let number = number(value, unit);
    let per = if rank == MonitorRank::Disk { "/s" } else { "" };
    match units {
        Units::Long => format!("{number} {}{per}", UNITS[unit]),
        Units::Short | Units::Brief => format!("{number}{}{per}", SHORT_UNITS[unit]),
    }
}

fn top_share(look: &Look, program: &Program) -> f64 {
    let rank = look.data.rank;
    let value = amount(program, rank).unwrap_or(0.0);
    if rank == MonitorRank::Cpu {
        return value.clamp(0.0, 1.0);
    }
    let first = look.data.top.first();
    let leader = first.and_then(|first| amount(first, rank)).unwrap_or(0.0);
    if leader > 0.0 {
        (value / leader).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn top_frames(
    look: &Look,
    frame: Frame,
    inner: Frame,
    (top, height, step): (f64, f64, f64),
) -> Vec<Frame> {
    let rows = (0..look.data.top.len().clamp(1, TOP)).map(|index| {
        let row = frame.rows(look.scale, (top + step * index as f64, height));
        Frame {
            x: inner.x,
            width: inner.width,
            ..row
        }
    });
    rows.collect()
}

#[derive(Clone, Copy)]
struct TopStyle {
    name: Font,
    value: Font,
    count: Rgba,
}

fn top_rows(
    look: &Look,
    out: &mut Out,
    rows: &[Frame],
    (names, right): ((i32, i32), i32),
    style: TopStyle,
) {
    let ink = look.colors.ink;
    let rank = look.data.rank;
    if let (true, Some(row)) = (look.data.top.is_empty(), rows.first()) {
        out.texts.run(names.0, false, (row.y, row.height), names);
        out.texts.add(style.name, NONE, ink, (0.0, 0.0));
    }
    for (program, row) in look.data.top.iter().zip(rows) {
        let middle = (row.y, row.height);
        let name = out.texts.run(names.0, false, middle, names);
        out.texts.add(style.name, &program.name, ink, (0.0, 0.0));
        if program.processes > 1 {
            let count = format!("{TIMES}{}", program.processes);
            out.texts
                .add(style.name, &count, style.count, (3.0 * look.scale, 0.0));
        }
        let value = out.texts.run(right, true, middle, (names.0, right));
        let text = amount_text(program, rank, Units::Short);
        out.texts.add(style.value, &text, ink, (0.0, 0.0));
        out.tops.push((name, value));
    }
}

fn fit_top(look: &Look, out: &mut Out) {
    for &(name, value) in &out.tops {
        let start = out.texts.runs[value].x - out.texts.width(value) - look.px(ITEMS);
        let bounds = &mut out.texts.runs[name].bounds;
        bounds.1 = bounds.1.min(start);
    }
}

fn pair<'a>(look: &'a Look, card: Card) -> (&'a Rates, [&'static str; 2], [Rgba; 2]) {
    let colors = look.colors;
    match card {
        Card::Disk => (&look.data.disk, ["R", "W"], [colors.read, colors.written]),
        _ => (
            &look.data.network,
            [UP, DOWN],
            [colors.sent, colors.received],
        ),
    }
}

fn values(look: &Look, out: &mut Out, card: Card, style: Values) {
    let Values {
        value,
        unit,
        dim,
        units,
        marks: (before, after),
    } = style;
    let ink = look.colors.ink;
    match card {
        Card::Cpu => {
            out.texts
                .add(value, &percent(look.cpu_now()), ink, (0.0, 0.0));
            out.texts.add(unit, "%", dim, (0.0, 0.0));
        }
        Card::Memory => match look.data.memory {
            Some(memory) => {
                let unit_index = memory_unit(&memory);
                let suffix = SHORT_UNITS[unit_index];
                out.texts
                    .add(value, &gib(memory.used, unit_index), ink, (0.0, 0.0));
                let total = if units == Units::Brief {
                    suffix.to_owned()
                } else {
                    format!("/{}{suffix}", gib(memory.total, unit_index))
                };
                out.texts.add(unit, &total, dim, (0.0, 0.0));
            }
            None => out.texts.add(value, NONE, ink, (0.0, 0.0)),
        },
        Card::Top => {
            let rank = look.data.rank;
            for (index, program) in look.data.top.iter().enumerate() {
                let gap = if index == 0 { 0.0 } else { before * look.scale };
                out.texts.add(value, &program.name, ink, (gap, 0.0));
                let text = amount_text(program, rank, units);
                out.texts
                    .add(unit, &text, dim, ((after + 2.0) * look.scale, 0.0));
            }
            if look.data.top.is_empty() {
                out.texts.add(value, NONE, ink, (0.0, 0.0));
            }
        }
        Card::ClaudeUsage | Card::ClaudeSessions => claude::values(look, out, card, style),
        Card::Network | Card::Disk => {
            let (rates, marks, colors) = pair(look, card);
            let now = rates.now();
            for (index, (mark, color)) in marks.into_iter().zip(colors).enumerate() {
                let gap = if index == 0 { 0.0 } else { before * look.scale };
                out.texts.add(value, mark, color, (gap, 0.0));
                let current = now.map(|now| if index == 0 { now.0 } else { now.1 });
                let (number, long, short) = rate_in(current, rates.unit);
                out.texts
                    .add(value, &number, ink, (after * look.scale, 0.0));
                let text = match units {
                    Units::Long => format!(" {long}/s"),
                    Units::Short => format!("{short}/s"),
                    Units::Brief => short.to_owned(),
                };
                if !long.is_empty() {
                    out.texts.add(unit, &text, dim, (0.0, 0.0));
                }
            }
        }
    }
}

fn memory_text(
    look: &Look,
    out: &mut Out,
    (row, bounds): (Frame, (i32, i32)),
    (font, color): (Font, Rgba),
) -> Option<(usize, usize)> {
    let memory = look.data.memory?;
    let middle = (row.y, row.height);
    let unit = memory_unit(&memory);
    let suffix = SHORT_UNITS[unit];
    let avail = out.texts.run(bounds.0, false, middle, bounds);
    let text = format!("avail {}{suffix}", gib(memory.available, unit));
    out.texts.add(font, &text, color, (0.0, 0.0));
    if memory.swap_total == 0 {
        return None;
    }
    let swap = out.texts.run(bounds.1, true, middle, bounds);
    let text = format!(
        "swap {}/{}{suffix}",
        gib(memory.swap_used, unit),
        gib(memory.swap_total, unit)
    );
    out.texts.add(font, &text, color, (0.0, 0.0));
    Some((avail, swap))
}

fn fit_labels(look: &Look, out: &mut Out, labels: &[Labels]) {
    for labels in labels {
        let values = out.texts.width(labels.value) + look.px(ITEMS);
        let long = out.texts.width(labels.long);
        if let Some(load) = labels.load {
            let width = out.texts.width(load) + look.px(ITEMS);
            if long + width + values <= labels.room {
                out.texts.runs[load].x = out.texts.runs[labels.long].x + long + look.px(ITEMS);
            } else {
                out.texts.hide(load);
            }
        }
        if long + values <= labels.room {
            out.texts.hide(labels.short);
        } else {
            out.texts.hide(labels.long);
            if out.texts.width(labels.short) + values > labels.room {
                out.texts.hide(labels.short);
            }
        }
        if let Some((avail, swap)) = labels.sub {
            let (left, right) = out.texts.runs[avail].bounds;
            let width = out.texts.width(avail) + look.px(ITEMS) + out.texts.width(swap);
            if width > right - left {
                out.texts.hide(swap);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Line {
    label: usize,
    value: usize,
    load: Option<usize>,
    spare: bool,
}

fn after_line(look: &Look, out: &mut Out, line: Line, inner: Frame) -> Frame {
    let start = out.texts.runs[line.label].x;
    let mut after_label = start + out.texts.width(line.label) + look.px(ITEMS);
    if line.spare && after_label + out.texts.width(line.value) > inner.right() {
        out.texts.hide(line.label);
        after_label = start;
    }
    out.texts.runs[line.value].x = after_label;
    let mut after_value = after_label + out.texts.width(line.value) + look.px(ITEMS);
    if let Some(load) = line.load {
        let width = out.texts.width(load);
        let after_load = after_value + width + look.px(ITEMS);
        if inner.right() - after_load >= width {
            out.texts.runs[load].x = after_value;
            after_value = after_load;
        } else {
            out.texts.hide(load);
        }
    }
    Frame {
        x: after_value,
        width: inner.right() - after_value,
        ..inner
    }
}

fn segments(
    out: &mut Out,
    frame: Frame,
    (count, gap): (usize, i32),
    colors: impl Fn(usize) -> Rgba,
) {
    if frame.width <= 0 || frame.height <= 0 {
        return;
    }
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    for index in 0..count {
        let start = frame.x + index * (frame.width + gap) / count;
        let end = frame.x + (index + 1) * (frame.width + gap) / count - gap;
        let color = colors(index as usize);
        out.layer.fill(
            (start, frame.y),
            ((end - start).max(1), frame.height),
            color,
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Font {
    mono: bool,
    px: f64,
    style: FontStyle,
}

struct Piece {
    font: Font,
    text: Range<usize>,
    color: Rgba,
    gap: f64,
    spacing: f64,
    width: f64,
    cell: (i32, i32),
    glyphs: Range<usize>,
}

#[derive(Clone, Copy)]
struct Run {
    x: i32,
    right: bool,
    middle: (i32, i32),
    bounds: (i32, i32),
    pieces: (usize, usize),
}

#[derive(Default)]
struct Texts {
    text: String,
    pieces: Vec<Piece>,
    runs: Vec<Run>,
    placed: Vec<Placed>,
}

impl Texts {
    fn clear(&mut self) {
        self.text.clear();
        self.pieces.clear();
        self.runs.clear();
        self.placed.clear();
    }

    fn run(&mut self, x: i32, right: bool, middle: (i32, i32), bounds: (i32, i32)) -> usize {
        let at = self.pieces.len();
        self.runs.push(Run {
            x,
            right,
            middle,
            bounds,
            pieces: (at, at),
        });
        self.runs.len() - 1
    }

    fn add(&mut self, font: Font, text: &str, color: Rgba, (gap, spacing): (f64, f64)) {
        let start = self.text.len();
        self.text.push_str(text);
        self.pieces.push(Piece {
            font,
            text: start..self.text.len(),
            color,
            gap,
            spacing,
            width: 0.0,
            cell: (0, 0),
            glyphs: 0..0,
        });
        if let Some(run) = self.runs.last_mut() {
            run.pieces.1 = self.pieces.len();
        }
    }

    fn hide(&mut self, run: usize) {
        let run = &mut self.runs[run];
        run.pieces.1 = run.pieces.0;
    }

    fn width(&self, run: usize) -> i32 {
        let (start, end) = self.runs[run].pieces;
        let width: f64 = self.pieces[start..end]
            .iter()
            .map(|piece| piece.gap + piece.width)
            .sum();
        width.ceil() as i32
    }

    fn measure(
        &mut self,
        (fonts, mono): (&mut Fonts, &mut Fonts),
        scale: f64,
    ) -> Result<(), Error> {
        let mut done = vec![false; self.pieces.len()];
        for first in 0..self.pieces.len() {
            if done[first] {
                continue;
            }
            let font = self.pieces[first].font;
            let fonts = if font.mono { &mut *mono } else { &mut *fonts };
            let size = font_size(fonts, scale, font);
            let cell = fonts.cell(size)?;
            for index in first..self.pieces.len() {
                let same = self.pieces[index].font;
                if done[index] || same.mono != font.mono || same.px != font.px {
                    continue;
                }
                done[index] = true;
                let piece = &mut self.pieces[index];
                let start = self.placed.len();
                let text = &self.text[piece.text.clone()];
                let mut pen = 0.0;
                if piece.spacing > 0.0 {
                    let mut bytes = [0; 4];
                    for ch in text.chars() {
                        let ch = ch.encode_utf8(&mut bytes);
                        let at = (pen, 0);
                        let before = self.placed.len();
                        match fonts.place(size, ch, same.style, at, &mut self.placed) {
                            Ok(advance) => pen += advance + piece.spacing,
                            Err(_) => self.placed.truncate(before),
                        }
                    }
                    pen = (pen - piece.spacing).max(0.0);
                } else {
                    match fonts.place(size, text, same.style, (0.0, 0), &mut self.placed) {
                        Ok(advance) => pen = advance,
                        Err(_) => self.placed.truncate(start),
                    }
                }
                piece.width = pen;
                piece.cell = (cell.height as i32, cell.ascent as i32);
                piece.glyphs = start..self.placed.len();
            }
        }
        Ok(())
    }

    fn emit(&mut self, glyphs: &mut Vec<Glyph>) {
        for (index, run) in self.runs.iter().enumerate() {
            let (start, end) = run.pieces;
            let Some(first) = self.pieces.get(start).filter(|_| start < end) else {
                continue;
            };
            let (height, ascent) = first.cell;
            let baseline = run.middle.0 + (run.middle.1 - height) / 2 + ascent;
            let width = self.width(index);
            let mut pen = f64::from(if run.right { run.x - width } else { run.x });
            for piece in &self.pieces[start..end] {
                pen += piece.gap;
                let left = pen.round() as i32;
                for placed in &self.placed[piece.glyphs.clone()] {
                    let x = left + placed.x;
                    let fits = match run.right {
                        true => x >= run.bounds.0,
                        false => x + placed.bitmap.width as i32 <= run.bounds.1,
                    };
                    if fits {
                        glyphs.push(Glyph {
                            x,
                            y: baseline + placed.y,
                            key: placed.key,
                            bitmap: placed.bitmap.clone(),
                            color: piece.color,
                        });
                    }
                }
                pen += piece.width;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use rappel_sysmon::{Interface, Io, Program, Reading, Traffic};
    use rappel_text::{Bitmap, Discovery, FontQuery, Format, HintStyle, RasterKind, Slant, Weight};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Theme};

    impl MonitorView {
        fn lay_out_row(
            &mut self,
            fonts: (&mut Fonts, &mut Fonts),
            scale: f64,
            place: (i32, i32),
            size: (u32, u32),
        ) -> Result<Row<'_>, Error> {
            self.lay_out(fonts, scale, place, size)?;
            Ok(self.row())
        }
    }

    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: u64 = 1024 * 1024 * 1024;

    fn fonts() -> Option<(Fonts, Fonts)> {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return None;
        }
        let raster = RasterKind::default();
        let fonts = Fonts::new(&FontSpec::new("sans", 11.0), raster).unwrap();
        let mono = Fonts::new(&FontSpec::new("monospace", 13.0), raster).unwrap();
        Some((fonts, mono))
    }

    fn ubuntu_sans() -> Option<Fonts> {
        let query = FontQuery {
            family: "Ubuntu Sans".to_owned(),
            weight: Weight::REGULAR,
            slant: Slant::Roman,
            points: 11.0,
            dpi: 96.0,
            hint_style: HintStyle::Slight,
        };
        let found = Discovery::new().ok()?.best(&query).ok()?;
        (found.candidate.family == query.family).then(|| {
            Fonts::new(&FontSpec::new(&query.family, 11.0), RasterKind::default()).unwrap()
        })
    }

    fn colors(scheme: ColorScheme) -> MonitorColors {
        Theme::gnome(scheme, None, false).monitor
    }

    fn memory(used: u64) -> Memory {
        Memory {
            total: 10 * GIB,
            used,
            free: GIB,
            shared: 0,
            buff_cache: 4 * GIB,
            available: 10 * GIB - used,
            swap_total: 4 * GIB,
            swap_used: GIB,
        }
    }

    fn history(cpu: &[f32], cores: &[f32], used: u64) -> History {
        let mut history = History::new(60);
        for (index, &share) in cpu.iter().enumerate() {
            history.push(&Reading {
                cpu: Some(share),
                cores: cores.to_vec(),
                load: None,
                memory: Some(memory(used)),
                network: Some(Traffic {
                    received: index as f64 * MIB,
                    sent: 0.5 * MIB,
                }),
                disk: Some(Io {
                    read: 3.0 * MIB,
                    written: 0.0,
                }),
                interfaces: Vec::new(),
            });
        }
        history
    }

    fn options(per_core: bool) -> Options {
        Options {
            cards: vec![Card::Cpu, Card::Memory, Card::Network, Card::Disk],
            per_core,
            ..Options::default()
        }
    }

    fn view(look: MonitorLook, history: &History, options: &Options) -> MonitorView {
        let mut view = MonitorView::new(look, colors(ColorScheme::Dark));
        view.set_history(history, options);
        view
    }

    fn program(
        name: &str,
        processes: u32,
        cpu: Option<f32>,
        memory: u64,
        disk: Option<f64>,
    ) -> Program {
        Program {
            name: name.into(),
            processes,
            cpu,
            memory,
            disk: disk.map(|read| Io {
                read,
                written: read / 2.0,
            }),
        }
    }

    fn programs() -> Vec<Program> {
        vec![
            program("bash", 1, Some(0.0), 4 << 20, Some(0.0)),
            program("code", 3, Some(0.12), 3 * GIB / 2, None),
            program("firefox", 8, Some(0.382), 3 * GIB, Some(MIB)),
            program("new", 1, None, 2 << 20, None),
            program("zsh", 1, Some(0.12), 8 << 20, Some(4096.0)),
        ]
    }

    fn top_view(look: MonitorLook) -> MonitorView {
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        let options = Options {
            cards: vec![Card::Top],
            ..Options::default()
        };
        let mut view = view(look, &history, &options);
        view.set_top(MonitorRank::Cpu, &programs());
        view
    }

    fn fills_of(row: &Row, color: Rgba) -> Vec<(i32, i32, u32, u32)> {
        let fills = row.backgrounds.iter().filter(|fill| fill.color == color);
        fills
            .map(|fill| (fill.x, fill.y, fill.width, fill.height))
            .collect()
    }

    fn frames(row: &Row) -> Vec<(i32, i32, u32, u32)> {
        let graphs = row.graphs.iter();
        graphs
            .map(|graph| (graph.x, graph.y, graph.width, graph.height))
            .collect()
    }

    // Exercises the top of the scale of network and disk.
    // Simulates histories whose largest rate is none, small, just under a
    // step, just over one, and near a larger unit.
    #[test]
    fn rounds_the_top_of_the_scale_up_to_steps() {
        // A history without traffic still has a scale of 1 KiB/s.
        assert_eq!(scale_top(0.0), 1024.0);
        assert_eq!(scale_top(300.0), 1024.0);
        // Within a unit the top takes steps of 1, 2 and 5.
        assert_eq!(scale_top(1500.0), 2048.0);
        assert_eq!(scale_top(3.4 * MIB), 5.0 * MIB);
        assert_eq!(scale_top(12.0 * MIB), 20.0 * MIB);
        assert_eq!(scale_top(700.0 * 1024.0), 1000.0 * 1024.0);
        // From 1000 of a unit on, the top is 1 of the next.
        assert_eq!(scale_top(1010.0 * 1024.0), MIB);
        assert_eq!(scale_top(1.5 * 1024.0 * MIB), 2.0 * 1024.0 * MIB);
    }

    // Exercises the digits of a load.
    // Simulates loads below 10, below 100 and from 100 up.
    #[test]
    fn writes_a_load_with_fewer_decimals_as_it_grows() {
        assert_eq!(load_number(0.52), "0.52");
        assert_eq!(load_number(3.617), "3.62");
        assert_eq!(load_number(21.43), "21.4");
        assert_eq!(load_number(123.4), "123");
    }

    // Exercises the load average in the CPU card of each theme.
    // Simulates 22 CPUs busy at 50%, with a load that keeps all of them
    // busy and one that keeps two busy, in a wide panel, a narrow one and
    // compact ones from 300 to 1280 px wide; skipped when fontconfig is
    // missing.
    #[test]
    fn shows_the_load_in_the_cpu_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let load = |one: f32| Load {
            one,
            five: 18.9,
            fifteen: 12.6,
            running: 23,
            threads: 1998,
            cpus: 22,
        };
        let mut row_of = |theme: MonitorTheme, compact: bool, load: Option<Load>, width: u32| {
            let mut history = history(&[0.5; 3], &[], GIB);
            history.latest.load = load;
            let look = MonitorLook {
                theme,
                compact,
                ..MonitorLook::default()
            };
            let mut view = view(look, &history, &options(false));
            let height = if compact { 32 } else { 64 };
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (width, height))
                .unwrap();
            let glyphs = row.glyphs.to_vec();
            let graphs: Vec<(i32, u32)> = (row.graphs.iter())
                .map(|graph| (graph.x, graph.width))
                .collect();
            let cpu = view.card_area(Card::Cpu).unwrap();
            let inside = |x: &i32| (cpu.x..cpu.x + cpu.width as i32).contains(x);
            let glyphs: Vec<Glyph> = (glyphs.into_iter())
                .filter(|glyph| inside(&glyph.x))
                .collect();
            let graph = graphs.into_iter().filter(|(x, _)| inside(x)).max();
            (glyphs, graph)
        };
        let red = colors.cpu[2];
        for theme in [MonitorTheme::Glow, MonitorTheme::Led, MonitorTheme::Fill] {
            // A load as large as the count of CPUs is written in red after
            // the label, with LOAD before it.
            let (without, _) = row_of(theme, false, None, 1280);
            let (busy, _) = row_of(theme, false, Some(load(21.4)), 1280);
            let reds = busy.iter().filter(|glyph| glyph.color == red).count();
            assert_eq!(reds, 4, "{theme:?}");
            assert_eq!(busy.len(), without.len() + "LOAD21.4".len(), "{theme:?}");
            // A load of two CPUs takes the ink.
            let (idle, _) = row_of(theme, false, Some(load(2.0)), 1280);
            assert!(idle.iter().all(|glyph| glyph.color != red), "{theme:?}");
            assert_eq!(idle.len(), busy.len(), "{theme:?}");
            // A card with no room for it leaves the load out first.
            let (without, _) = row_of(theme, false, None, 400);
            let (narrow, _) = row_of(theme, false, Some(load(21.4)), 400);
            assert_eq!(narrow.len(), without.len(), "{theme:?}");
            assert!(!narrow.is_empty(), "{theme:?}");
            // When compact, the load follows the value without LOAD, and
            // the graph follows the load.
            let (without, _) = row_of(theme, true, None, 1280);
            let (compact, graph) = row_of(theme, true, Some(load(21.4)), 1280);
            assert_eq!(compact.len(), without.len() + "21.4".len(), "{theme:?}");
            let last = (compact.iter())
                .filter(|glyph| glyph.color == red)
                .map(|glyph| glyph.x)
                .max()
                .unwrap();
            if theme == MonitorTheme::Fill {
                continue;
            }
            assert!(graph.unwrap().0 > last, "{theme:?}");
            // A compact card leaves the load out rather than leave the graph
            // less room than the load takes.
            let mut hidden = false;
            for width in (300..=1280).step_by(20) {
                let (glyphs, graph) = row_of(theme, true, Some(load(21.4)), width);
                let reds = glyphs.iter().filter(|glyph| glyph.color == red);
                let ends = reds.map(|glyph| (glyph.x, glyph.x + glyph.bitmap.width as i32));
                let span = ends.reduce(|(left, right), (x, end)| (left.min(x), right.max(end)));
                match span {
                    Some((left, right)) => {
                        let (_, room) = graph.unwrap();
                        assert!(room as i32 >= right - left, "{theme:?} {width}");
                    }
                    None => hidden = true,
                }
            }
            assert!(hidden, "{theme:?}");
        }
    }

    // Exercises the values that the cards write.
    // Simulates a share of CPU, rates of every size, the first sample
    // that has none, and memory in GiB.
    #[test]
    fn writes_values_in_steps_of_1024() {
        // CPU is a whole percent, and a missing value is a dash.
        assert_eq!(percent(Some(0.984)), "98");
        assert_eq!(percent(Some(1.2)), "100");
        assert_eq!(percent(None), "-");
        // Bytes are whole, and larger units take one decimal below 10.
        assert_eq!(rate(Some(512.0)), ("512".to_owned(), "B", "B"));
        assert_eq!(rate(Some(180.0 * 1024.0)), ("180".to_owned(), "KiB", "K"));
        assert_eq!(rate(Some(2.4 * MIB)), ("2.4".to_owned(), "MiB", "M"));
        assert_eq!(rate(Some(9.97 * MIB)), ("10".to_owned(), "MiB", "M"));
        assert_eq!(rate(Some(999.6)), ("1.0".to_owned(), "KiB", "K"));
        assert_eq!(rate(None), ("-".to_owned(), "", ""));
        // Memory takes the unit of the total, at least KiB.
        let memory = memory(3 * GIB);
        assert_eq!(memory_unit(&memory), 3);
        assert_eq!(gib(memory.used, 3), "3.0");
        assert_eq!(memory_parts(&memory), (0.3, 0.6));
        assert_eq!(swap_share(&memory), Some(0.25));
    }

    // Exercises the unit of the two rates of a network or disk card, the
    // unit of the largest rate of their two newest samples.
    // Simulates a peak of 2.4 MiB/s followed by one and then two pairs of
    // 300 KiB/s and 512 B/s, and then a history of bytes alone.
    #[test]
    fn writes_both_rates_of_a_card_in_the_unit_of_the_largest() {
        let rings = |pairs: &[(f64, f64)]| {
            let (mut upper, mut lower) = (Ring::new(4), Ring::new(4));
            for &(up, down) in pairs {
                upper.push(up as f32);
                lower.push(down as f32);
            }
            let mut rates = Rates::default();
            rates.set(&upper, &lower);
            rates
        };
        let written = |rates: &Rates| {
            let (up, down) = rates.now().unwrap();
            [Some(up), Some(down)].map(|rate| rate_in(rate, rates.unit).0)
        };
        // Both rates take MiB from the peak one sample back.
        let peak = (2.4 * MIB, 0.0);
        let after = (300.0 * 1024.0, 512.0);
        let rates = rings(&[peak, after]);
        assert_eq!(UNITS[rates.unit], "MiB");
        assert_eq!(written(&rates), ["0.3", "0.0"]);
        // Two samples after the peak they take KiB.
        let rates = rings(&[peak, after, after]);
        assert_eq!(UNITS[rates.unit], "KiB");
        assert_eq!(written(&rates), ["300", "0.5"]);
        // A history of bytes keeps them in bytes.
        let rates = rings(&[(800.0, 64.0), (512.0, 0.0)]);
        assert_eq!(UNITS[rates.unit], "B");
        assert_eq!(written(&rates), ["512", "0"]);
        // A missing rate stays a dash.
        assert_eq!(rate_in(None, 2), ("-".to_owned(), "", ""));
    }

    // Exercises the top of the scale of the samples that a graph shows,
    // and of those that left a led graph.
    // Simulates a history of six pairs whose oldest holds the peak, under
    // led graphs of six, five and three columns and an area of three
    // samples.
    #[test]
    fn scales_the_rates_to_the_samples_shown_and_those_that_left_led() {
        // Fill a history whose oldest sample is its peak, 3 MiB/s.
        let (mut upper, mut lower) = (Ring::new(6), Ring::new(6));
        let pairs = [
            (3.0 * MIB, 0.0),
            (0.0, 300.0 * 1024.0),
            (0.0, 0.0),
            (0.0, 0.0),
            (100.0 * 1024.0, 0.0),
            (0.0, 0.0),
        ];
        for (up, down) in pairs {
            upper.push(up as f32);
            lower.push(down as f32);
        }
        let mut rates = Rates::default();
        rates.set(&upper, &lower);
        let cells = GraphStyle::Cells {
            cell_width: 4,
            cell_height: 2,
            gap: 1,
            unlit: 0.12,
            lit_above_zero: false,
        };
        // Six columns or more show the peak, which sets the scale as it
        // is, with no step.
        assert_eq!(rates.top(cells, 29), 3.0 * MIB);
        assert_eq!(rates.top(cells, 300), 3.0 * MIB);
        // Five columns leave it one column past the left edge, where it
        // still weighs more than the received 300 KiB/s.
        assert_eq!(rates.top(cells, 24), 3.0 * MIB * DECAY);
        // Three columns leave it three columns past.
        assert_eq!(rates.top(cells, 14), 3.0 * MIB * DECAY.powi(3));
        // An area shows its span whatever its width, and keeps the steps.
        let area = GraphStyle::Area {
            span: 3,
            line: 1.0,
            glow: 0.0,
            fill_at_line: 0.5,
            fill_at_base: 0.0,
        };
        assert_eq!(rates.top(area, 1000), 100.0 * 1024.0);
        // The unit follows the two newest samples alone.
        assert_eq!(UNITS[rates.unit], "KiB");
    }

    // Exercises the length of the tail against the decay: a sample at its
    // far end weighs less than a thousandth.
    // Simulates nothing; checks the two constants alone.
    #[test]
    fn keeps_a_tail_long_enough_for_the_decay() {
        let tail = i32::try_from(TAIL).unwrap();
        assert!(DECAY.powi(tail) < 0.001);
    }

    // Exercises the decay of the led scale after a peak leaves the graph.
    // Simulates a led graph of 68 columns under a peak of 4 MiB/s sent and
    // 250 KiB/s received after it, then a new peak of 1 MiB/s, and a link
    // idle at 100 B/s.
    #[test]
    fn decays_the_led_scale_after_a_peak_leaves() {
        let cells = GraphStyle::Cells {
            cell_width: 4,
            cell_height: 2,
            gap: 1,
            unlit: 0.12,
            lit_above_zero: true,
        };
        let top = |upper: &Ring, lower: &Ring| {
            let mut rates = Rates::default();
            rates.set(upper, lower);
            rates.top(cells, 339)
        };
        let push = |(upper, lower): (&mut Ring, &mut Ring), (up, down): (f64, f64), count| {
            for _ in 0..count {
                upper.push(up as f32);
                lower.push(down as f32);
            }
        };
        let (mut upper, mut lower) = (Ring::new(200), Ring::new(200));
        let received = (0.0, 250.0 * 1024.0);
        // The peak and 67 samples after it fill the 68 columns, and the
        // peak sets the top as it is.
        push((&mut upper, &mut lower), (4.0 * MIB, 0.0), 1);
        push((&mut upper, &mut lower), received, 67);
        assert_eq!(top(&upper, &lower), 4.0 * MIB);
        // One more sample moves the peak a column past the left edge.
        push((&mut upper, &mut lower), received, 1);
        assert_eq!(top(&upper, &lower), 4.0 * MIB * DECAY);
        // Fourteen columns past it weighs less than half.
        push((&mut upper, &mut lower), received, 13);
        assert_eq!(top(&upper, &lower), 4.0 * MIB * DECAY.powi(14));
        assert!(top(&upper, &lower) < 2.0 * MIB);
        // Fifty-five columns past it weighs less than the traffic on the
        // graph, which then holds the top.
        push((&mut upper, &mut lower), received, 41);
        assert_eq!(top(&upper, &lower), 250.0 * 1024.0);
        // A larger sample sets the top at once.
        push((&mut upper, &mut lower), (MIB, 0.0), 1);
        assert_eq!(top(&upper, &lower), MIB);
        // An idle link keeps the least top.
        let (mut upper, mut lower) = (Ring::new(200), Ring::new(200));
        push((&mut upper, &mut lower), (100.0, 100.0), 10);
        assert_eq!(top(&upper, &lower), LEAST_TOP);
    }

    // Exercises the scale of the network graphs of a led row.
    // Simulates a panel 1280 px wide at scale 1 with a history of 80
    // samples, whose oldest received rate, 4 MiB/s, is the peak, and the
    // others 250 KiB/s; skipped when fontconfig is missing.
    #[test]
    fn scales_the_led_graphs_to_their_decayed_peak() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        // Fill a history whose oldest received rate is the peak.
        let mut history = History::new(100);
        for index in 0..80 {
            history.push(&Reading {
                cpu: Some(0.5),
                cores: Vec::new(),
                load: None,
                memory: Some(memory(GIB)),
                network: Some(Traffic {
                    received: if index == 0 {
                        4.0 * MIB
                    } else {
                        250.0 * 1024.0
                    },
                    sent: 0.0,
                }),
                disk: Some(Io {
                    read: 0.0,
                    written: 0.0,
                }),
                interfaces: Vec::new(),
            });
        }
        let look = MonitorLook {
            theme: MonitorTheme::Led,
            ..MonitorLook::default()
        };
        let mut view = view(look, &history, &options(false));
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        // Received shows its newest 68 samples, so the peak lies 12
        // columns past the left edge, and the scale is the peak weighed
        // 12 times, which 250 KiB/s fills a part of and the peak exceeds.
        let down = &row.graphs[2];
        assert_eq!(down.style.span(down.width), 68);
        let samples = &row.samples[down.samples.clone()];
        let top = 4.0 * MIB * DECAY.powi(12);
        assert_eq!(samples[79], (250.0 * 1024.0 / top) as f32);
        assert!(samples[0] > 1.0);
    }

    // Exercises the order of the programs in the top card and their values.
    // Simulates five programs, one of them without a share of CPU, as on
    // the first scan, two without disk rates, and two with the same share
    // of CPU.
    #[test]
    fn ranks_the_programs_by_each_measure() {
        let programs = programs();
        let names = |rank: MonitorRank, count: usize| -> Vec<&str> {
            let order = ranked(&programs, rank, count);
            order.iter().map(|&index| &*programs[index].name).collect()
        };
        // CPU leaves out the program without a share, and a tie goes by
        // name.
        assert_eq!(
            names(MonitorRank::Cpu, 5),
            ["firefox", "code", "zsh", "bash"]
        );
        assert_eq!(names(MonitorRank::Cpu, 3), ["firefox", "code", "zsh"]);
        // Memory ranks every program.
        assert_eq!(
            names(MonitorRank::Memory, 5),
            ["firefox", "code", "zsh", "bash", "new"]
        );
        // Disk leaves out the programs without rates, of other users.
        assert_eq!(names(MonitorRank::Disk, 5), ["firefox", "zsh", "bash"]);
        // CPU takes one decimal, memory and disk the units of the cards,
        // and a program without a value a dash.
        let firefox = &programs[2];
        assert_eq!(
            amount_text(firefox, MonitorRank::Cpu, Units::Short),
            "38.2%"
        );
        assert_eq!(
            amount_text(firefox, MonitorRank::Memory, Units::Long),
            "3.0 GiB"
        );
        assert_eq!(
            amount_text(firefox, MonitorRank::Memory, Units::Short),
            "3.0G"
        );
        assert_eq!(
            amount_text(firefox, MonitorRank::Disk, Units::Short),
            "1.5M/s"
        );
        assert_eq!(
            amount_text(&programs[3], MonitorRank::Cpu, Units::Short),
            "-"
        );
    }

    // Exercises the top card of every theme.
    // Simulates the top card alone in a panel 1280 px wide at scale 1,
    // ranked by CPU, then by memory, in a narrow column with a long name,
    // and compact; skipped when fontconfig is missing.
    #[test]
    fn draws_the_top_card_of_every_theme() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let surface = mixed(colors.shade, 0.04, colors.background);
        // In glow each program has a bar behind its row, as long as its
        // share of all cores, of the inner width of the card, 1246 px.
        let mut view = top_view(MonitorLook::default());
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        let bars = fills_of(&row, mixed(colors.cpu[0], 0.4, surface));
        let bars: Vec<_> = bars.into_iter().filter(|bar| bar.3 == 10).collect();
        assert_eq!(
            bars,
            [(19, 23, 472, 10), (19, 34, 146, 10), (19, 45, 146, 10)]
        );
        assert!(row.graphs.is_empty());
        // Ranked by memory the bars turn violet, and the first program
        // fills the card.
        view.set_top(MonitorRank::Memory, &programs());
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        let bars = fills_of(&row, mixed(colors.memory, 0.4, surface));
        let bars: Vec<_> = bars.into_iter().filter(|bar| bar.3 == 10).collect();
        assert_eq!(
            bars,
            [(19, 23, 1242, 10), (19, 34, 619, 10), (18, 45, 1, 10)]
        );
        // In led each program lights a tenth of a meter for each tenth of
        // all cores, right of its name.
        let mut view = top_view(MonitorLook {
            theme: MonitorTheme::Led,
            ..MonitorLook::default()
        });
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        let lit = fills_of(&row, colors.cpu[0]);
        let rows: Vec<_> = [25, 36, 47]
            .iter()
            .map(|&y| lit.iter().filter(|fill| fill.1 == y).count())
            .collect();
        assert_eq!(rows, [4, 1, 1]);
        assert!(lit.iter().all(|fill| fill.0 >= 1168 && fill.3 == 6));
        // In fill each program has a bar from the left edge of the card,
        // a solid graph that the round corners of the card clip.
        let mut view = top_view(MonitorLook {
            theme: MonitorTheme::Fill,
            ..MonitorLook::default()
        });
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        assert_eq!(
            frames(&row),
            [(8, 24, 483, 10), (8, 35, 152, 10), (8, 46, 152, 10)]
        );
        assert!(row.graphs.iter().all(|graph| graph.clip.is_some()));
        // In a narrow column a long name stops before the value, so that
        // the glyphs of the first row leave a gap between them.
        let mut view = top_view(MonitorLook::default());
        let mut long = programs();
        long[2].name = "a-program-with-a-very-long-name-indeed".into();
        view.set_top(MonitorRank::Cpu, &long);
        view.set_side(MonitorSide::Left);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (240, 400))
            .unwrap();
        let mut first: Vec<_> = (row.glyphs.iter())
            .filter(|glyph| (23..33).contains(&glyph.y))
            .map(|glyph| (glyph.x, glyph.x + glyph.bitmap.width as i32))
            .collect();
        first.sort_unstable();
        let widest = first.windows(2).map(|pair| pair[1].0 - pair[0].1).max();
        assert!(widest.is_some_and(|gap| gap >= 6), "{first:?}");
        assert!(first.last().is_some_and(|last| last.1 <= 240 - 8 - 9));
        // A compact card writes the programs on its one line, with no
        // bars, inside the card.
        for theme in [MonitorTheme::Glow, MonitorTheme::Led, MonitorTheme::Fill] {
            let mut view = top_view(MonitorLook {
                theme,
                compact: true,
                ..MonitorLook::default()
            });
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 32))
                .unwrap();
            assert!(row.graphs.is_empty(), "{theme:?}");
            assert!(row.glyphs.len() > 20, "{theme:?}");
            let inside =
                |glyph: &Glyph| glyph.x >= 8 && glyph.x + (glyph.bitmap.width as i32) <= 1272;
            assert!(row.glyphs.iter().all(inside), "{theme:?}");
        }
        // A card with no program to show yet has a dash in its first row,
        // and nothing more under its label.
        for theme in [MonitorTheme::Glow, MonitorTheme::Led, MonitorTheme::Fill] {
            let mut view = top_view(MonitorLook {
                theme,
                ..MonitorLook::default()
            });
            view.set_top(MonitorRank::Cpu, &[]);
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
                .unwrap();
            let below = row.glyphs.iter().filter(|glyph| glyph.y > 20);
            let drawn = below.filter(|glyph| glyph.bitmap.width > 0).count();
            assert_eq!(drawn, 1, "{theme:?}");
        }
        // In led a card too narrow for both the meter and the names leaves
        // the meter out, and the names keep the room, inside the card.
        let mut view = top_view(MonitorLook {
            theme: MonitorTheme::Led,
            ..MonitorLook::default()
        });
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (150, 64))
            .unwrap();
        let lit = fills_of(&row, colors.cpu[0]);
        assert!(lit.iter().all(|fill| fill.3 != 6), "{lit:?}");
        assert!(row.glyphs.iter().any(|glyph| glyph.y > 20 && glyph.x < 40));
        let inside = |glyph: &Glyph| glyph.x >= 8 && glyph.x + (glyph.bitmap.width as i32) <= 142;
        assert!(row.glyphs.iter().all(inside));
        // Wide enough, the meter is back.
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (220, 64))
            .unwrap();
        let lit = fills_of(&row, colors.cpu[0]);
        assert!(lit.iter().any(|fill| fill.3 == 6), "{lit:?}");
    }

    // Exercises where a text of a card is cut.
    // Simulates glyphs 10 px apart and 11 px wide, as subpixel
    // antialiasing widens them, whose edge reaches a pixel past their
    // advance: on the left for a run from the left edge of its box, as
    // in a C, and on the right for a run to its right edge. The box runs
    // from 10 to 40.
    #[test]
    fn cuts_a_text_only_at_its_far_end() {
        let font = Font {
            mono: false,
            px: 10.0,
            style: FontStyle::Bold,
        };
        let color = Rgba::opaque(255, 255, 255);
        let bitmap = Rc::new(Bitmap {
            format: Format::Lcd,
            width: 11,
            height: 10,
            left: 0,
            top: 8,
            data: vec![0; 11 * 10 * 3],
        });
        let mut texts = Texts::default();
        let add = |texts: &mut Texts, count: i32, (x, right): (i32, bool), shift: i32| {
            texts.run(x, right, (0, 20), (10, 40));
            texts.add(font, "", color, (0.0, 0.0));
            let start = texts.placed.len();
            texts.placed.extend((0..count).map(|index| Placed {
                x: index * 10 + shift,
                y: 0,
                key: None,
                bitmap: bitmap.clone(),
            }));
            let piece = texts.pieces.last_mut().unwrap();
            piece.width = f64::from(count * 10);
            piece.cell = (12, 10);
            piece.glyphs = start..texts.placed.len();
        };
        let drawn = |texts: &mut Texts| {
            let mut glyphs = Vec::new();
            texts.emit(&mut glyphs);
            texts.clear();
            glyphs.iter().map(|glyph| glyph.x).collect::<Vec<_>>()
        };
        // A run from the left edge keeps its first glyph, which reaches
        // a pixel left of the edge, and drops the one past the right
        // edge.
        add(&mut texts, 4, (10, false), -1);
        assert_eq!(drawn(&mut texts), [9, 19, 29]);
        // A run to the right edge keeps its last glyph, which reaches a
        // pixel right of the edge.
        add(&mut texts, 3, (40, true), 0);
        assert_eq!(drawn(&mut texts), [10, 20, 30]);
        // A run too long for the box drops the glyph past the left edge.
        add(&mut texts, 4, (40, true), 0);
        assert_eq!(drawn(&mut texts), [10, 20, 30]);
    }

    // Exercises the cards under a point.
    // Simulates the four cards in a panel 1280 px wide at the top 100 of
    // the window, then in a column too short for them, and the top card
    // alone; skipped when fontconfig is missing.
    #[test]
    fn finds_the_card_under_a_point() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        let mut view = view(MonitorLook::default(), &history, &options(false));
        // Before the first layout no card is anywhere.
        assert_eq!(view.card_at((20, 120)), None);
        view.lay_out_row((&mut fonts, &mut mono), 1.0, (0, 100), (1280, 64))
            .unwrap();
        // A point on a card gives it and its box in the window, and a
        // point between two cards gives none.
        let cpu = Area {
            x: 8,
            y: 106,
            width: 354,
            height: 52,
        };
        assert_eq!(view.card_at((20, 120)), Some((Card::Cpu, cpu)));
        assert_eq!(view.card_at((365, 120)), None);
        assert_eq!(view.card_at((20, 99)), None);
        assert_eq!(
            view.card_at((600, 157)).map(|(card, _)| card),
            Some(Card::Network)
        );
        // In a column 150 px tall the third card does not fit, and no
        // card is under its place.
        view.set_side(MonitorSide::Left);
        view.lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (240, 150))
            .unwrap();
        assert_eq!(
            view.card_at((20, 70)).map(|(card, _)| card),
            Some(Card::Memory)
        );
        assert_eq!(view.card_at((20, 140)), None);
        // The top card is found like any other.
        let mut view = top_view(MonitorLook::default());
        view.lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        assert_eq!(
            view.card_at((20, 20)).map(|(card, _)| card),
            Some(Card::Top)
        );
    }

    // Exercises the box of a card found by its name.
    // Simulates the four cards in a panel 1280 px wide at the top 100 of
    // the window, then in a column too short for the third one; skipped
    // when fontconfig is missing.
    #[test]
    fn finds_the_box_of_a_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        let mut view = view(MonitorLook::default(), &history, &options(false));
        // Before the first layout no card has a box.
        assert_eq!(view.card_area(Card::Cpu), None);
        view.lay_out_row((&mut fonts, &mut mono), 1.0, (0, 100), (1280, 64))
            .unwrap();
        // Each card gives the box in the window that a point on it gives.
        let cpu = Area {
            x: 8,
            y: 106,
            width: 354,
            height: 52,
        };
        assert_eq!(view.card_area(Card::Cpu), Some(cpu));
        let network = view.card_at((600, 157)).map(|(_, area)| area);
        assert_eq!(view.card_area(Card::Network), network);
        // A card that the options leave out has no box.
        assert_eq!(view.card_area(Card::Top), None);
        // In a column 150 px tall the third card does not fit, and has no
        // box, while the second keeps one.
        view.set_side(MonitorSide::Left);
        view.lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (240, 150))
            .unwrap();
        assert!(view.card_area(Card::Memory).is_some());
        assert_eq!(view.card_area(Card::Network), None);
    }

    // Exercises the ring around the card whose list is open.
    // Simulates the four cards in a panel 1280 px wide in each theme, with
    // the list of the CPU card open on the CPU tab, then on the memory
    // tab, then the list of the network card; skipped when fontconfig is
    // missing.
    #[test]
    fn rings_the_open_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        let themes = [
            (MonitorTheme::Glow, 10),
            (MonitorTheme::Led, 6),
            (MonitorTheme::Fill, 10),
        ];
        for (theme, radius) in themes {
            let look = MonitorLook {
                theme,
                ..MonitorLook::default()
            };
            let mut view = view(look, &history, &options(false));
            let mut fills = |view: &mut MonitorView, color: Rgba| {
                let row = view
                    .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
                    .unwrap();
                (row.damaged, fills_of(&row, color))
            };
            // The ring lies 1 px outside the card, its corners 1 px wider,
            // so that the middle of its rounded box spans the full height.
            let ring = |area: Area| {
                let radius = radius + 1;
                let x = area.x - 1 + radius;
                let width = area.width + 2 - 2 * radius as u32;
                (x, area.y - 1, width, area.height + 2)
            };
            // With no list open no card has a ring.
            let (_, none) = fills(&mut view, colors.cpu[0]);
            let (_, cpu) = view.card_at((20, 20)).unwrap();
            let (_, network) = view.card_at((600, 20)).unwrap();
            assert!(!none.contains(&ring(cpu)), "{theme:?}");
            // The CPU card rings in teal on the CPU tab.
            view.set_open(Some((Card::Cpu, MonitorRank::Cpu)));
            let (damaged, teal) = fills(&mut view, colors.cpu[0]);
            assert!(damaged);
            assert!(teal.contains(&ring(cpu)), "{theme:?} {teal:?}");
            // On the memory tab the ring turns violet.
            view.set_open(Some((Card::Cpu, MonitorRank::Memory)));
            let (_, violet) = fills(&mut view, colors.memory);
            assert!(violet.contains(&ring(cpu)), "{theme:?} {violet:?}");
            // The network card rings in the blue of received, whatever
            // the tab.
            view.set_open(Some((Card::Network, MonitorRank::Disk)));
            let (_, blue) = fills(&mut view, colors.received);
            assert!(blue.contains(&ring(network)), "{theme:?} {blue:?}");
        }
    }

    // Exercises the load average in the list of the CPU card.
    // Simulates a list under a panel at the top of a window 1280 by 800
    // px, on 22 CPUs: a load that keeps them all busy, one under the
    // warning level, one past it, lower levels, and the other tabs;
    // skipped when fontconfig is missing.
    #[test]
    fn shows_the_load_in_the_list_of_the_cpu_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let [amber, red] = [colors.cpu[1], colors.cpu[2]];
        let place = ListPlace {
            card: Area {
                x: 8,
                y: 6,
                width: 354,
                height: 52,
            },
            side: MonitorSide::Top,
            bounds: Area {
                x: 0,
                y: 0,
                width: 1280,
                height: 800,
            },
        };
        let mut list = MonitorListView::new(MonitorLook::default(), colors);
        list.open(Card::Cpu, MonitorRank::Cpu);
        let mut lay_out = |list: &mut MonitorListView, one: f32| {
            let load = Load {
                one,
                five: 18.9,
                fifteen: 12.6,
                running: 23,
                threads: 1998,
                cpus: 22,
            };
            let load = (one > 0.0).then_some(load);
            list.set_reading(Some(memory(8 * GIB)), load, &programs(), &[]);
            let popup = list.popup((&mut fonts, &mut mono), 1.0, place).unwrap();
            let glyphs = &popup.rows[1].glyphs;
            let count = |color| glyphs.iter().filter(|glyph| glyph.color == color).count();
            (popup.frame.area.height, count(amber), count(red))
        };
        // Without a load the list has no block of it.
        let (without, _, _) = lay_out(&mut list, 0.0);
        // A load as large as the count of CPUs writes the 1-minute load in
        // red, in a block that makes the list taller.
        let (height, ambers, reds) = lay_out(&mut list, 21.4);
        assert!(height > without);
        assert_eq!((ambers, reds), (0, "21.4".len()));
        // A load of 70% of the CPUs and up turns amber, and one below it
        // takes the ink.
        assert_eq!(lay_out(&mut list, 16.0).1, "16.0".len());
        let (_, ambers, reds) = lay_out(&mut list, 15.0);
        assert_eq!((ambers, reds), (0, 0));
        // Lower levels color a lower load.
        list.set_look(MonitorLook {
            warning: 0.5,
            critical: 0.6,
            ..MonitorLook::default()
        });
        assert_eq!(lay_out(&mut list, 14.0).2, "14.0".len());
        // The memory tab and the network list leave the load out.
        list.set_tab(MonitorRank::Memory);
        assert_eq!(lay_out(&mut list, 21.4).2, 0);
        list.open(Card::Network, MonitorRank::Cpu);
        let (network, _, reds) = lay_out(&mut list, 21.4);
        assert_eq!((network, reds), (lay_out(&mut list, 0.0).0, 0));
    }

    // Exercises the list that a card opens.
    // Simulates the list of the CPU card under a panel at the top of a
    // window 1280 by 800 px, its three tabs, the list of the network
    // card, and lists by cards at the edges and on each side; skipped
    // when fontconfig is missing.
    #[test]
    fn opens_the_list_of_each_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let mut list = MonitorListView::new(MonitorLook::default(), colors);
        let interfaces = [
            Interface {
                name: "eth0".into(),
                traffic: Some(Traffic {
                    received: MIB,
                    sent: 2048.0,
                }),
            },
            Interface {
                name: "wlan0".into(),
                traffic: None,
            },
        ];
        list.set_reading(Some(memory(8 * GIB)), None, &programs(), &interfaces);
        list.open(Card::Cpu, MonitorRank::Cpu);
        assert_eq!(list.hit((100, 100)), None);
        let window = Area {
            x: 0,
            y: 0,
            width: 1280,
            height: 800,
        };
        let card = Area {
            x: 8,
            y: 6,
            width: 354,
            height: 52,
        };
        let mut place = ListPlace {
            card,
            side: MonitorSide::Top,
            bounds: window,
        };
        let bars = |row: &Row, color: Rgba| -> Vec<u32> {
            let fills = fills_of(row, color).into_iter();
            fills
                .filter(|fill| fill.3 == 3)
                .map(|fill| fill.2)
                .collect()
        };
        // The list lies 6 px under the card, from its left edge, 470 px
        // wide, its frame bordered in the hue of the tab.
        let popup = list.popup((&mut fonts, &mut mono), 1.0, place).unwrap();
        let area = popup.frame.area;
        assert_eq!((area.x, area.y, area.width), (8, 64, 470));
        let border = mixed(colors.cpu[0], 0.45, colors.popup);
        assert!(
            popup.rows[0]
                .backgrounds
                .iter()
                .any(|fill| fill.color == border)
        );
        // A bar under each value is a share of the first, 84 px wide.
        assert_eq!(bars(&popup.rows[1], colors.cpu[0]), [82, 24, 24]);
        let inside = |glyph: &Glyph| {
            glyph.x >= 8 && glyph.x + glyph.bitmap.width as i32 <= 8 + 470 && glyph.y >= 64
        };
        assert!(popup.rows[1].glyphs.iter().all(inside));
        let height = area.height as i32;
        // The tabs take the width in three, and a point elsewhere in the
        // list is inside it.
        assert_eq!(
            list.hit((242, 92)),
            Some(MonitorListHit::Tab(MonitorRank::Memory))
        );
        assert_eq!(
            list.hit((400, 92)),
            Some(MonitorListHit::Tab(MonitorRank::Disk))
        );
        assert_eq!(
            list.hit((100, 64 + height - 2)),
            Some(MonitorListHit::Inside)
        );
        assert_eq!(list.hit((100, 64 + height)), None);
        // The memory tab puts the columns of free first, under a line,
        // and ranks by memory, in violet.
        list.set_tab(MonitorRank::Memory);
        let popup = list.popup((&mut fonts, &mut mono), 1.0, place).unwrap();
        assert!(popup.rows[1].damaged);
        let line = mixed(colors.shade, 0.08, colors.popup);
        assert!(
            popup.rows[1]
                .backgrounds
                .iter()
                .any(|fill| fill.color == line && fill.height == 1)
        );
        assert_eq!(bars(&popup.rows[1], colors.memory), [82, 40]);
        assert!(popup.frame.area.height as i32 > height);
        // The disk tab splits each bar into read and written.
        list.set_tab(MonitorRank::Disk);
        let popup = list.popup((&mut fonts, &mut mono), 1.0, place).unwrap();
        assert_eq!(bars(&popup.rows[1], colors.read), [54]);
        assert_eq!(bars(&popup.rows[1], colors.written), [26]);
        // The network list has no tabs, and takes the hue of received.
        list.open(Card::Network, MonitorRank::Cpu);
        let popup = list.popup((&mut fonts, &mut mono), 1.0, place).unwrap();
        let border = mixed(colors.received, 0.45, colors.popup);
        assert!(
            popup.rows[0]
                .backgrounds
                .iter()
                .any(|fill| fill.color == border)
        );
        assert_eq!(list.hit((242, 92)), Some(MonitorListHit::Inside));
        // By a card at the right edge the list keeps inside the window.
        place.card.x = 1100;
        let area = list
            .popup((&mut fonts, &mut mono), 1.0, place)
            .unwrap()
            .frame
            .area;
        assert_eq!(area.x, 1280 - 470);
        // Under the terminal the list opens above the card, and beside it
        // the list opens next to the card.
        place.card = Area { y: 740, ..card };
        place.side = MonitorSide::Bottom;
        let area = list
            .popup((&mut fonts, &mut mono), 1.0, place)
            .unwrap()
            .frame
            .area;
        assert_eq!(area.y + area.height as i32, 740 - 6);
        place.card = Area { y: 100, ..card };
        place.side = MonitorSide::Left;
        let area = list
            .popup((&mut fonts, &mut mono), 1.0, place)
            .unwrap()
            .frame
            .area;
        assert_eq!((area.x, area.y), (8 + 354 + 6, 100));
        place.card = Area {
            x: 1000,
            y: 100,
            ..card
        };
        place.side = MonitorSide::Right;
        let area = list
            .popup((&mut fonts, &mut mono), 1.0, place)
            .unwrap()
            .frame
            .area;
        assert_eq!(area.x, 1000 - 6 - 470);
    }

    // Exercises the places of the cards along the panel.
    // Simulates the four cards in a panel 1280 px wide at scale 1, two
    // cards at scale 2, and a panel too short for them.
    #[test]
    fn lays_the_cards_out_along_the_panel() {
        let data = Data {
            cards: vec![Card::Cpu, Card::Memory, Card::Network, Card::Disk],
            ..Data::default()
        };
        let colors = colors(ColorScheme::Dark);
        let mut look = Look {
            scale: 1.0,
            column: false,
            look: MonitorLook::default(),
            colors: &colors,
            data: &data,
            open: None,
        };
        let panel = Frame {
            x: 0,
            y: 0,
            width: 1280,
            height: 64,
        };
        let laid: Vec<_> = cards(&look, panel, (6.0, 52.0), 8.0)
            .into_iter()
            .map(|(card, frame)| (card, frame.x, frame.width, frame.y, frame.height))
            .collect();
        // The cards share the width less 8 px at the sides and between
        // them, memory half as wide as the others.
        assert_eq!(
            laid,
            [
                (Card::Cpu, 8, 354, 6, 52),
                (Card::Memory, 370, 177, 6, 52),
                (Card::Network, 555, 355, 6, 52),
                (Card::Disk, 918, 354, 6, 52),
            ]
        );
        // The cards of Claude Code are half as wide too.
        let claude = Data {
            cards: vec![Card::Cpu, Card::ClaudeUsage, Card::ClaudeSessions],
            ..Data::default()
        };
        look.data = &claude;
        let laid: Vec<_> = cards(&look, panel, (6.0, 52.0), 8.0)
            .into_iter()
            .map(|(card, frame)| (card, frame.x, frame.width))
            .collect();
        assert_eq!(
            laid,
            [
                (Card::Cpu, 8, 624),
                (Card::ClaudeUsage, 640, 312),
                (Card::ClaudeSessions, 960, 312),
            ]
        );
        // Cards that would take more than the five default cards do, 4.5
        // widths, halve disk too.
        let crowded = Data {
            cards: vec![
                Card::Cpu,
                Card::Memory,
                Card::Network,
                Card::Disk,
                Card::Top,
                Card::ClaudeUsage,
                Card::ClaudeSessions,
            ],
            ..Data::default()
        };
        look.data = &crowded;
        let laid: Vec<_> = cards(&look, panel, (6.0, 52.0), 8.0)
            .into_iter()
            .map(|(card, frame)| (card, frame.x, frame.width))
            .collect();
        assert_eq!(
            laid,
            [
                (Card::Cpu, 8, 243),
                (Card::Memory, 259, 122),
                (Card::Network, 389, 243),
                (Card::Disk, 640, 122),
                (Card::Top, 770, 243),
                (Card::ClaudeUsage, 1021, 121),
                (Card::ClaudeSessions, 1150, 122),
            ]
        );
        // At scale 2 every size doubles.
        let data = Data {
            cards: vec![Card::Disk, Card::Cpu],
            ..Data::default()
        };
        look.scale = 2.0;
        look.data = &data;
        let panel = Frame {
            width: 1000,
            height: 128,
            ..panel
        };
        let laid: Vec<_> = cards(&look, panel, (6.0, 52.0), 8.0)
            .into_iter()
            .map(|(card, frame)| (card, frame.x, frame.width, frame.y, frame.height))
            .collect();
        assert_eq!(
            laid,
            [
                (Card::Disk, 16, 476, 12, 104),
                (Card::Cpu, 508, 476, 12, 104)
            ]
        );
        // A panel too short for the cards, as a short band makes it,
        // leaves them all out.
        let panel = Frame {
            height: 100,
            ..panel
        };
        assert!(cards(&look, panel, (6.0, 52.0), 8.0).is_empty());
    }

    // Exercises the samples that the led graphs of the panel ask for: a
    // sample per column and a tail past the left edge.
    // Simulates a panel 1280 px wide at scale 1 before its first layout,
    // in the glow theme, in the led theme, and in compact led before and
    // after its first layout; skipped when fontconfig is missing.
    #[test]
    fn wants_a_sample_for_every_column_of_the_led_graphs_and_a_tail() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        let mut view = view(MonitorLook::default(), &history, &options(false));
        let columns = |row: &Row| -> Vec<u32> {
            (row.graphs.iter())
                .map(|graph| graph.style.span(graph.width))
                .collect()
        };
        // Nothing counts before the first layout.
        assert_eq!(view.samples_wanted(), 0);
        // Glow has no columns, and wants no tail.
        view.lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        assert_eq!(view.samples_wanted(), 0);
        // Led shows a sample per column of 5 px, the most in the graphs of
        // network, 339 px wide.
        let led = MonitorLook {
            theme: MonitorTheme::Led,
            ..MonitorLook::default()
        };
        view.set_look(led);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        assert_eq!(columns(&row), [67, 68, 68, 67, 67]);
        assert_eq!(view.samples_wanted(), 68 + TAIL);
        // A new look counts nothing until it is laid out.
        view.set_look(MonitorLook {
            compact: true,
            ..led
        });
        assert_eq!(view.samples_wanted(), 0);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 32))
            .unwrap();
        let most = columns(&row).into_iter().max().unwrap() as usize;
        assert_eq!(view.samples_wanted(), most + TAIL);
    }

    // Exercises the span of the glow graphs.
    // Simulates a history of 90 samples under the default setting of 60,
    // as led leaves it until a switch to glow shrinks it; skipped when
    // fontconfig is missing.
    #[test]
    fn spans_the_glow_graphs_over_the_history_setting() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let mut view = view(MonitorLook::default(), &History::new(90), &options(false));
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        // Every graph spans the 60 samples of the setting.
        let spans = row.graphs.iter().map(|graph| graph.style.span(graph.width));
        assert_eq!(spans.collect::<Vec<_>>(), [60; 5]);
    }

    // Exercises the graphs and the shapes of the glow theme.
    // Simulates a panel 1280 px wide at scale 1 with the four cards, CPU
    // rising to 95% and memory used at 80%; skipped when fontconfig is
    // missing.
    #[test]
    fn draws_the_cards_of_the_glow_theme() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let cpu = [0.2, 0.5, 0.95];
        let history = history(&cpu, &[], 8 * GIB);
        let mut view = view(MonitorLook::default(), &history, &options(false));
        let colors = colors(ColorScheme::Dark);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 100), (1280, 64))
            .unwrap();
        // One row, at the top it is given.
        assert_eq!((row.id, row.y, row.damaged), (19, 100, true));
        // A line runs along the bottom edge of the panel.
        let line = row.backgrounds[0];
        assert_eq!((line.x, line.y, line.width, line.height), (0, 63, 1280, 1));
        assert_eq!(line.color, colors.line);
        // CPU spans the card less 9 px at the sides, under the head, and
        // the two halves of network and disk meet in the middle.
        assert_eq!(
            frames(&row),
            [
                (17, 28, 336, 26),
                (564, 28, 337, 13),
                (564, 41, 337, 13),
                (927, 28, 336, 13),
                (927, 41, 336, 13),
            ]
        );
        // The CPU graph keeps a pixel above 100%, its colors change at the
        // levels, scaled alike, and it spans the history.
        let graph = &row.graphs[0];
        let room = 25.0 / 26.0;
        let shown: Vec<f32> = cpu.iter().map(|share| share * room).collect();
        assert_eq!(row.samples[graph.samples.clone()], shown);
        assert_eq!((graph.base, graph.colors), (GraphBase::Bottom, colors.cpu));
        assert_eq!(graph.levels, [0.7 * room, 0.9 * room]);
        assert_eq!(
            graph.style,
            GraphStyle::Area {
                span: 60,
                line: 1.8,
                glow: 5.0,
                fill_at_line: 0.5,
                fill_at_base: 0.06,
            }
        );
        // Sent grows up to the middle and received down from it, as their
        // arrows point, both scaled to the top of the larger, 2 MiB/s.
        let (up, down) = (&row.graphs[1], &row.graphs[2]);
        assert_eq!((up.base, down.base), (GraphBase::Bottom, GraphBase::Top));
        assert_eq!(
            (up.colors[0], down.colors[0]),
            (colors.sent, colors.received)
        );
        let room = 12.0 / 13.0;
        assert_eq!(row.samples[up.samples.clone()], [0.25 * room; 3]);
        assert_eq!(row.samples[down.samples.clone()], [0.0, 0.5 * room, room]);
        // The arrow and the value of sent come before those of received,
        // in the order of the halves.
        let arrow = |color: Rgba| {
            let mut glyphs = row.glyphs.iter();
            glyphs.find(|glyph| glyph.color == color).unwrap().x
        };
        assert!(arrow(colors.sent) < arrow(colors.received));
        // CPU at 95% borders its card and fills its dot in red.
        let red = colors.cpu[2];
        let dot = row
            .corners
            .iter()
            .find(|corner| corner.radius == 3)
            .unwrap();
        assert_eq!(dot.color, red);
        let border = mixed(red, glow::STRONG_BORDER, colors.background);
        assert!(row.backgrounds.iter().any(|fill| fill.color == border));
        // The bar of used memory turns amber past 70%, and the cache that
        // the kernel can give back follows it, on a track 159 px wide.
        let [violet, amber] = [colors.memory, colors.cpu[1]];
        let track = mixed(
            colors.shade,
            0.08,
            mixed(colors.shade, 0.04, colors.background),
        );
        let cache = mixed(violet, 0.3, track);
        let bar: Vec<_> = (row.backgrounds.iter())
            .filter(|fill| fill.y == 28 && fill.height == 7)
            .map(|fill| (fill.x, fill.width, fill.color))
            .collect();
        assert_eq!(
            bar,
            [
                (379, 159, track),
                (379, 111, violet),
                (490, 16, amber),
                (506, 16, cache)
            ]
        );
        // Every glyph lies inside its card.
        let inside = |x: i32, right: i32| (8..=1272).contains(&x) && right <= 1272;
        assert!(!row.glyphs.is_empty());
        assert!(
            (row.glyphs.iter()).all(|glyph| inside(glyph.x, glyph.x + glyph.bitmap.width as i32))
        );
    }

    // Exercises the text under the memory bars of a narrow card.
    // Simulates a panel 1280 px wide, then 900 px wide, where the
    // available memory and the swap do not fit side by side; skipped when
    // fontconfig is missing.
    #[test]
    fn drops_the_swap_text_from_a_narrow_memory_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let history = history(&[0.4, 0.5], &[], 8 * GIB);
        let mut view = view(MonitorLook::default(), &history, &options(false));
        let mut ends = |width: u32| {
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (width, 64))
                .unwrap();
            let under = (row.glyphs.iter()).filter(|glyph| glyph.y > 35);
            let ends = under.map(|glyph| (glyph.x, glyph.x + glyph.bitmap.width as i32));
            ends.fold((i32::MAX, 0), |(left, right), (x, end)| {
                (left.min(x), right.max(end))
            })
        };
        // In a wide card the swap reaches the right edge of the card less
        // 9 px.
        let (left, right) = ends(1280);
        assert!((379..=380).contains(&left) && (536..=538).contains(&right));
        // In a narrow one only the available memory is left.
        let (left, right) = ends(900);
        assert!((271..=272).contains(&left) && right < 376 - 20);
    }

    // Exercises the cards of the led theme.
    // Simulates a panel 1280 px wide at scale 1 with the four cards, CPU
    // rising to 95%, memory used at 80% and two cores, one idle and one
    // busy, then the same panel compact and at scale 2; skipped when
    // fontconfig is missing.
    #[test]
    fn draws_the_cards_of_the_led_theme() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let cpu = [0.2, 0.5, 0.95];
        let history = history(&cpu, &[0.05, 0.95], 8 * GIB);
        let look = MonitorLook {
            theme: MonitorTheme::Led,
            ..MonitorLook::default()
        };
        let mut view = view(look, &history, &options(true));
        let colors = colors(ColorScheme::Dark);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        // The cards sink into the panel, with corners of 6 px.
        assert!(
            (row.corners.iter()).any(|corner| corner.radius == 6 && corner.color == colors.sunken)
        );
        // The graphs span the card less 8 px at the sides, CPU above the
        // strip of cores, and the halves of network and disk keep 2 px
        // apart.
        assert_eq!(
            frames(&row),
            [
                (16, 28, 338, 20),
                (563, 28, 339, 12),
                (563, 42, 339, 12),
                (926, 28, 338, 12),
                (926, 42, 338, 12),
            ]
        );
        // The graphs are cells of 4 by 2 px over the whole height, those
        // of network and disk lit at the base by any traffic, and the
        // levels of CPU need no room above 100%.
        let cells = |lit_above_zero| GraphStyle::Cells {
            cell_width: 4,
            cell_height: 2,
            gap: 1,
            unlit: 0.12,
            lit_above_zero,
        };
        assert_eq!(row.graphs[0].style, cells(false));
        let rates = row.graphs[1..].iter();
        assert!(rates.clone().all(|graph| graph.style == cells(true)));
        let graph = &row.graphs[0];
        assert_eq!(row.samples[graph.samples.clone()], cpu);
        assert_eq!((graph.colors, graph.levels), (colors.cpu, [0.7, 0.9]));
        // Sent lights upwards from the middle and received downwards.
        let (up, down) = (&row.graphs[1], &row.graphs[2]);
        assert_eq!(row.samples[up.samples.clone()], [0.25; 3]);
        assert_eq!(row.samples[down.samples.clone()], [0.0, 0.5, 1.0]);
        // A core lights its whole segment from 10% up, in the color of
        // its level.
        let unlit = mixed(colors.shade, 0.06, colors.sunken);
        let fills = |y: i32, height: u32| -> Vec<_> {
            (row.backgrounds.iter())
                .filter(|fill| fill.y == y && fill.height == height)
                .map(|fill| (fill.x, fill.width, fill.color))
                .collect()
        };
        assert_eq!(
            fills(50, 4),
            [
                (16, 168, unlit),
                (186, 168, unlit),
                (186, 168, colors.cpu[2])
            ]
        );
        // Memory lights 16 of 20 segments, amber past 70%, then the cache
        // that the kernel can give back.
        let violet = colors.memory;
        let cache = mixed(violet, 0.3, colors.sunken);
        let bar = fills(28, 8);
        assert_eq!(
            (bar[0].0, bar[0].1, bar[19].0 + bar[19].1 as i32),
            (378, 6, 539)
        );
        let lit: Vec<_> = bar.iter().map(|segment| segment.2).collect();
        let mut expected = vec![violet; 14];
        expected.extend([colors.cpu[1]; 2]);
        expected.extend([cache; 2]);
        expected.extend([unlit; 2]);
        assert_eq!(lit, expected);
        // Swap at 25% lights 5 segments.
        let swap = mixed(violet, 0.65, colors.sunken);
        let lit: Vec<_> = fills(38, 4).iter().map(|segment| segment.2).collect();
        assert_eq!(lit.iter().filter(|&&color| color == swap).count(), 5);
        assert_eq!(lit.len(), 20);
        // Compact cells are 3 by 1 px, in the 16 px under the middle of
        // the card.
        view.set_look(MonitorLook {
            compact: true,
            ..look
        });
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 32))
            .unwrap();
        let graph = &row.graphs[0];
        assert_eq!((graph.y, graph.height), (8, 16));
        assert!(matches!(
            graph.style,
            GraphStyle::Cells {
                cell_width: 3,
                cell_height: 1,
                gap: 1,
                ..
            }
        ));
        // At scale 2 the cells double.
        view.set_look(look);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 2.0, (0, 0), (2560, 128))
            .unwrap();
        assert!(matches!(
            row.graphs[0].style,
            GraphStyle::Cells {
                cell_width: 8,
                cell_height: 4,
                gap: 2,
                ..
            }
        ));
    }

    // Exercises the cards of the fill theme.
    // Simulates a panel 1280 px wide at scale 1 with the four cards, CPU
    // rising to 95% and memory used at 80%, then the same panel 900 px
    // wide, compact, and 20 px from the left of the window; skipped when
    // fontconfig is missing.
    #[test]
    fn draws_the_cards_of_the_fill_theme() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let cpu = [0.2, 0.5, 0.95];
        let history = history(&cpu, &[], 8 * GIB);
        let look = MonitorLook {
            theme: MonitorTheme::Fill,
            ..MonitorLook::default()
        };
        let mut view = view(look, &history, &options(false));
        let colors = colors(ColorScheme::Dark);
        let background = colors.background;
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        // Every graph is clipped to its card, with corners of 10 px.
        let clips: Vec<_> = (row.graphs.iter())
            .map(|graph| graph.clip.unwrap())
            .map(|clip| (clip.x, clip.width))
            .collect();
        assert!(row.graphs.iter().all(|graph| {
            let clip = graph.clip.unwrap();
            let inside = graph.x >= clip.x
                && graph.x + graph.width as i32 <= clip.x + clip.width as i32
                && graph.y >= clip.y
                && graph.y + graph.height as i32 <= clip.y + clip.height as i32;
            inside && (clip.y, clip.height, clip.radius) == (6, 52, 10)
        }));
        assert_eq!(clips[0], (8, 356));
        // The CPU graph fills its card edge to edge, 4 px under its top.
        let graph = &row.graphs[0];
        assert_eq!(frames(&row)[0], (8, 10, 356, 48));
        assert_eq!(graph.colors, colors.cpu);
        assert_eq!(
            graph.style,
            GraphStyle::Area {
                span: 60,
                line: 2.0,
                glow: 0.0,
                fill_at_line: 0.75,
                fill_at_base: 0.3,
            }
        );
        // CPU at 95% tints its card red and edges it in red.
        let red = colors.cpu[2];
        let corners = |radius: u32, color: Rgba| {
            (row.corners.iter()).any(|corner| corner.radius == radius && corner.color == color)
        };
        assert!(corners(10, mixed(red, 0.75, background)));
        assert!(corners(8, mixed(red, 0.24, background)));
        // A scrim of 16 strips of the sunken color fades out over the
        // left 60% of the card.
        let scrim = &row.graphs[1..17];
        assert_eq!(scrim[0].x, 8);
        assert_eq!(scrim[15].x + scrim[15].width as i32, 8 + 214);
        assert!(scrim.windows(2).all(|pair| {
            pair[0].x + pair[0].width as i32 == pair[1].x
                && pair[0].colors[0].a > pair[1].colors[0].a
        }));
        let rgb = |color: Rgba| (color.r, color.g, color.b);
        assert!(
            (scrim.iter())
                .all(|strip| rgb(strip.colors[0]) == rgb(colors.sunken) && strip.height == 52)
        );
        // Memory fills its card from the left: used, amber past 70%, an
        // edge at its end, the cache, and the swap along the bottom, with
        // no scrim.
        let violet = colors.memory;
        let amber = colors.cpu[1];
        let memory: Vec<_> = row.graphs[17..23]
            .iter()
            .map(|graph| (graph.x, graph.y, graph.width, graph.height, graph.colors[0]))
            .collect();
        let edge = mixed(colors.ink, 0.5, amber);
        let swap = mixed(colors.ink, 0.5, violet);
        let track = faded(colors.sunken, 0.6);
        assert_eq!(
            memory,
            [
                (370, 6, 125, 48, violet),
                (495, 6, 17, 48, amber),
                (512, 6, 18, 48, violet),
                (510, 6, 2, 48, edge),
                (370, 54, 178, 4, track),
                (370, 54, 45, 4, swap),
            ]
        );
        // Network tints its halves and mirrors its graphs around the
        // middle of the card.
        assert_eq!(
            frames(&row)[23..27],
            [
                (554, 6, 356, 26),
                (554, 32, 356, 26),
                (554, 8, 356, 24),
                (554, 32, 356, 24),
            ]
        );
        let tints = (row.graphs[23].colors[0], row.graphs[24].colors[0]);
        assert_eq!(
            tints,
            (
                mixed(colors.sent, 0.12, background),
                mixed(colors.received, 0.12, background)
            )
        );
        assert_eq!(row.graphs.len(), 63);
        // A narrow panel leaves out the available memory and the swap,
        // which would cover the value.
        let mut side = |view: &mut MonitorView, width: u32, (left, right): (i32, i32)| {
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (width, 64))
                .unwrap();
            let glyphs = row.glyphs.iter();
            glyphs
                .filter(|glyph| glyph.y > 24 && glyph.x > left && glyph.x < right)
                .count()
        };
        assert!(side(&mut view, 1280, (450, 548)) > 0);
        assert_eq!(side(&mut view, 900, (331, 385)), 0);
        // A compact card has corners of 6 px, and its CPU graph fills it
        // 2 px under its top.
        view.set_look(MonitorLook {
            compact: true,
            ..look
        });
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 32))
            .unwrap();
        assert_eq!(frames(&row)[0], (8, 6, 356, 22));
        assert_eq!(row.graphs[0].clip.unwrap().radius, 6);
        // A panel 20 px from the left of the window moves the clips with
        // their graphs.
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (20, 0), (1280, 32))
            .unwrap();
        assert_eq!(frames(&row)[0], (28, 6, 356, 22));
        assert!(row.graphs.iter().all(|graph| {
            let clip = graph.clip.unwrap();
            graph.x >= clip.x && graph.x + graph.width as i32 <= clip.x + clip.width as i32
        }));
        assert_eq!(row.graphs[0].clip.unwrap().x, 28);
    }

    // Exercises a panel beside the terminal.
    // Simulates a column 240 px wide and 400 px tall on the left of the
    // terminal, the same column 130 px tall, and one on the right;
    // skipped when fontconfig is missing.
    #[test]
    fn stacks_the_cards_in_a_column_beside_the_terminal() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        let mut view = view(MonitorLook::default(), &history, &options(false));
        view.set_side(MonitorSide::Left);
        assert_eq!(MonitorView::width(1.0), 240);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (240, 400))
            .unwrap();
        // The line runs down the edge that meets the terminal.
        let line = row.backgrounds[0];
        assert_eq!((line.x, line.y, line.width, line.height), (239, 0, 1, 400));
        // The cards keep their height and stack 8 px apart, each as wide
        // as the column less 8 px at its sides, memory too.
        assert_eq!(
            frames(&row),
            [
                (17, 28, 206, 26),
                (17, 148, 206, 13),
                (17, 161, 206, 13),
                (17, 208, 206, 13),
                (17, 221, 206, 13),
            ]
        );
        assert!(
            (row.backgrounds.iter())
                .any(|fill| (fill.x, fill.y, fill.width, fill.height) == (17, 88, 206, 7))
        );
        // A column too short for a card leaves it out.
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (240, 130))
            .unwrap();
        assert_eq!(frames(&row), [(17, 28, 206, 26)]);
        // On the right of the terminal the line runs down the left edge.
        view.set_side(MonitorSide::Right);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (240, 400))
            .unwrap();
        let line = row.backgrounds[0];
        assert_eq!((line.x, line.y, line.width, line.height), (0, 0, 1, 400));
    }

    // Exercises the column of every theme, compact or not.
    // Simulates the same samples in a panel as wide as a window of
    // 1280 px, then in a column 240 px wide and 400 px tall, in Ubuntu Sans,
    // the font of Ubuntu's desktop; skipped when fontconfig or Ubuntu Sans
    // is missing.
    #[test]
    fn keeps_the_text_of_every_theme_in_a_column() {
        let Some((_, mut mono)) = fonts() else {
            return;
        };
        // Lay the text out in Ubuntu Sans rather than in the default sans:
        // the column fits its text with little room to spare, and the
        // default sans of a machine can be wider.
        let Some(mut fonts) = ubuntu_sans() else {
            eprintln!("skipped: Ubuntu Sans is not installed");
            return;
        };
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        for theme in [MonitorTheme::Glow, MonitorTheme::Led, MonitorTheme::Fill] {
            for compact in [false, true] {
                let look = MonitorLook {
                    theme,
                    compact,
                    ..MonitorLook::default()
                };
                let mut view = view(look, &history, &options(false));
                // Lay the panel out along the top of the window.
                let size = (1280, MonitorView::height(1.0, compact));
                let row = view
                    .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
                    .unwrap();
                let (what, wide) = (format!("{theme:?}, compact {compact}"), row.glyphs.len());
                assert_ne!(wide, 0, "{what}");
                // Lay it out again in a column on the left of the terminal.
                view.set_side(MonitorSide::Left);
                let row = view
                    .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (240, 400))
                    .unwrap();
                // The column drops no text that the window shows, and
                // every graph lies inside the cards, 8 px from the sides.
                assert!(row.glyphs.len() >= wide, "{what}: {}", row.glyphs.len());
                for (x, y, width, height) in frames(&row) {
                    assert!(x >= 8 && x + width as i32 <= 232, "{what}: x {x}");
                    assert!(y >= 0 && y + height as i32 <= 400, "{what}: y {y}");
                }
            }
        }
    }

    // Exercises the strip of cores and the compact panel.
    // Simulates two cores, one idle and one busy, then the same panel
    // compact; skipped when fontconfig is missing.
    #[test]
    fn draws_the_cores_and_the_compact_cards() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let history = history(&[0.4, 0.5], &[0.0, 0.95], 2 * GIB);
        let mut view = view(MonitorLook::default(), &history, &options(true));
        let colors = colors(ColorScheme::Dark);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        // The CPU graph makes room for a strip of 5 px with a bar per
        // core, as tall as its load, at least 1 px, in the color of its
        // level.
        assert_eq!(frames(&row)[0], (17, 28, 336, 19));
        let bars: Vec<_> = (row.backgrounds.iter())
            .filter(|fill| fill.y >= 49 && fill.y + fill.height as i32 == 54)
            .filter(|fill| colors.cpu.contains(&fill.color))
            .map(|fill| (fill.x, fill.width, fill.height, fill.color))
            .collect();
        assert_eq!(
            bars,
            [(17, 167, 1, colors.cpu[0]), (186, 167, 5, colors.cpu[2])]
        );
        // A compact panel is 32 px tall, its cards 24 px, and each graph
        // starts after the label and the value of its card.
        let look = MonitorLook {
            compact: true,
            ..MonitorLook::default()
        };
        view.set_look(look);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 32))
            .unwrap();
        assert_eq!(MonitorView::height(1.0, true), 32);
        let cpu = &row.graphs[0];
        assert_eq!((cpu.y, cpu.height), (8, 16));
        let text_end = (row.glyphs.iter())
            .filter(|glyph| glyph.x < cpu.x + cpu.width as i32 / 2)
            .map(|glyph| glyph.x + glyph.bitmap.width as i32)
            .max()
            .unwrap();
        assert!(text_end < cpu.x && cpu.x < 8 + 354 - 8 - 100);
        assert_eq!(cpu.x + cpu.width as i32, 8 + 354 - 8);
    }

    // Exercises when the panel lays itself out again.
    // Simulates frames without a change, a new sample, another look, the
    // light color scheme, a panel below the terminal and a panel without
    // cards; skipped when fontconfig is missing.
    #[test]
    fn lays_out_again_only_after_a_change() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let history = history(&[0.4], &[], GIB);
        let mut view = view(MonitorLook::default(), &history, &options(false));
        let mut damaged = |view: &mut MonitorView| {
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (800, 64))
                .unwrap();
            (row.damaged, row.backgrounds[0], row.backgrounds.len())
        };
        // The first frame lays the panel out, and the next keeps it.
        assert!(damaged(&mut view).0);
        assert!(!damaged(&mut view).0);
        // A sample, a look, colors and a side each lay it out again.
        view.set_history(&history, &options(false));
        assert!(damaged(&mut view).0);
        view.set_look(MonitorLook {
            warning: 0.5,
            ..MonitorLook::default()
        });
        assert!(damaged(&mut view).0);
        let light = colors(ColorScheme::Light);
        view.set_colors(light);
        assert!(damaged(&mut view).0);
        view.set_side(MonitorSide::Bottom);
        let (laid, line, _) = damaged(&mut view);
        assert!(laid);
        assert!(!damaged(&mut view).0);
        // Below the terminal the line runs along the top edge, in the
        // color of the light scheme.
        assert_eq!((line.y, line.height, line.color), (0, 1, light.line));
        // A panel without cards has its line alone.
        view.set_history(
            &History::new(60),
            &Options {
                cards: Vec::new(),
                ..Options::default()
            },
        );
        assert_eq!(damaged(&mut view).2, 1);
    }

    // Exercises the first sample, which has no share and no rates.
    // Simulates a panel just shown, with memory alone; skipped when
    // fontconfig is missing.
    #[test]
    fn shows_dashes_before_the_second_sample() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let mut history = History::new(60);
        history.push(&Reading {
            memory: Some(memory(GIB)),
            ..Reading::default()
        });
        let mut view = view(MonitorLook::default(), &history, &options(true));
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 64))
            .unwrap();
        // Every graph is there, with no samples, and the values are
        // written.
        assert_eq!(row.graphs.len(), 5);
        assert!(row.samples.is_empty());
        assert!(!row.glyphs.is_empty());
    }

    fn claude() -> MonitorClaude {
        let limit = |used, gone| Some(MonitorLimit { used, gone });
        MonitorClaude {
            sessions: 5,
            busy: 2,
            subagents: 3,
            limits: [limit(0.42, 0.57), limit(0.93, 0.69)],
        }
    }

    fn claude_view(theme: MonitorTheme, compact: bool) -> MonitorView {
        let history = history(&[0.2, 0.5], &[], 8 * GIB);
        let options = Options {
            cards: vec![Card::ClaudeUsage, Card::ClaudeSessions],
            ..Options::default()
        };
        let look = MonitorLook {
            theme,
            compact,
            ..MonitorLook::default()
        };
        let mut view = view(look, &history, &options);
        view.set_claude(Some(claude()));
        view
    }

    type RingShape = (i32, i32, u32, u32, i32, i32, Rgba);

    fn rings_of(row: &Row) -> Vec<RingShape> {
        let turns = |turn: f32| (turn * 1000.0).round() as i32;
        let rings = row.rings.iter();
        rings
            .map(|ring| {
                let (start, sweep) = (turns(ring.start), turns(ring.sweep));
                (
                    ring.x,
                    ring.y,
                    ring.size,
                    ring.thickness,
                    start,
                    sweep,
                    ring.color,
                )
            })
            .collect()
    }

    fn pills(row: &Row, color: Rgba) -> usize {
        row.corners
            .iter()
            .filter(|corner| corner.color == color)
            .count()
            / 4
    }

    // Exercises the dial of the usage card of Claude Code in every theme.
    // Simulates a 5-hour limit at 42% with 57% of its window gone, below
    // warning, and a weekly one at 93% with 69% gone, past critical, on
    // a panel 1280 px wide, the same panel 10 px from the left edge of
    // the window, then no reading and a narrow panel; skipped when
    // fontconfig is missing.
    #[test]
    fn draws_the_dial_of_the_usage_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let [_, warning, critical] = colors.cpu;
        let (claude, ink) = (colors.claude, colors.ink);
        let size = (1280, 64);
        // In glow the dial sits at the right of the card, the 5-hour ring
        // 44 px across and the weekly one 30 px inside it, each a track,
        // the parts of its levels over a halo, and a mark across the
        // ring 2 px wide where its window stands.
        let mut view = claude_view(MonitorTheme::Glow, false);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        let halo = |color| faded(color, 0.3);
        assert_eq!(
            rings_of(&row),
            [
                (583, 10, 44, 5, 0, 1000, faded(colors.shade, 0.1)),
                (582, 9, 46, 7, 0, 420, halo(claude)),
                (583, 10, 44, 5, 0, 420, claude),
                (582, 9, 46, 7, 562, 16, ink),
                (590, 17, 30, 5, 0, 1000, faded(colors.shade, 0.1)),
                (589, 16, 32, 7, 0, 930, halo(claude)),
                (589, 16, 32, 7, 700, 230, halo(warning)),
                (589, 16, 32, 7, 900, 30, halo(critical)),
                (590, 17, 30, 5, 0, 930, claude),
                (590, 17, 30, 5, 700, 230, warning),
                (590, 17, 30, 5, 900, 30, critical),
                (589, 16, 32, 7, 677, 25, ink),
            ]
        );
        // A panel 10 px from the left edge of the window moves every ring
        // with it.
        let placed = rings_of(&row);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (10, 0), size)
            .unwrap();
        let moved: Vec<_> = placed
            .iter()
            .map(|&(x, y, size, width, start, sweep, color)| {
                (x + 10, y, size, width, start, sweep, color)
            })
            .collect();
        assert_eq!(rings_of(&row), moved);
        // In fill the parts are a little translucent over a darker track.
        let mut view = claude_view(MonitorTheme::Fill, false);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        let colors_of = |row: &Row| row.rings.iter().map(|ring| ring.color).collect::<Vec<_>>();
        let part = |color| faded(color, 0.9);
        let track = faded(colors.shade, 0.16);
        assert_eq!(
            colors_of(&row),
            [
                track,
                part(claude),
                ink,
                track,
                part(claude),
                part(warning),
                part(critical),
                ink
            ]
        );
        // In led each ring is 20 segments, lit up to its share in the
        // color of the level of their middle, the rest faint.
        let mut view = claude_view(MonitorTheme::Led, false);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        let lit = |size, color| {
            let rings = row.rings.iter();
            rings
                .filter(|ring| ring.size == size && ring.color == color)
                .count()
        };
        assert_eq!(row.rings.len(), 42);
        assert_eq!(lit(44, claude), 8);
        assert_eq!(
            [lit(30, claude), lit(30, warning), lit(30, critical)],
            [14, 4, 1]
        );
        assert_eq!([lit(46, ink), lit(32, ink)], [1, 1]);
        let first = rings_of(&row)[0];
        assert_eq!((first.4, first.5), (8, 42));
        // Without a reading the rings are bare tracks.
        let mut view = claude_view(MonitorTheme::Glow, false);
        view.set_claude(None);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        let tracks = rings_of(&row)
            .iter()
            .map(|ring| (ring.2, ring.5))
            .collect::<Vec<_>>();
        assert_eq!(tracks, [(44, 1000), (30, 1000)]);
        // A card too narrow for the dial beside its text leaves it out.
        let mut view = claude_view(MonitorTheme::Glow, false);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (200, 64))
            .unwrap();
        assert!(row.rings.is_empty());
        assert!(!row.glyphs.is_empty());
    }

    // Exercises where the usage card of Claude Code writes its shares.
    // Simulates the two cards of Claude Code on panels 1280, 270 and 200
    // px wide, so that the usage card is 628, 123 and 88 px wide;
    // skipped when fontconfig is missing.
    #[test]
    fn puts_the_shares_on_one_row_when_the_usage_card_has_room() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let mut shares_at = |width| {
            // Lay the cards out, and note whether the dial shows.
            let mut view = claude_view(MonitorTheme::Glow, false);
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (width, 64))
                .unwrap();
            let dial = !row.rings.is_empty();
            // Take the size of each share that shows.
            let texts = &view.out.texts;
            let sizes: Vec<f64> = (texts.runs.iter())
                .flat_map(|run| &texts.pieces[run.pieces.0..run.pieces.1])
                .filter(|piece| texts.text[piece.text.clone()].ends_with('%'))
                .map(|piece| piece.font.px)
                .collect();
            (sizes, dial)
        };
        // A wide card holds both shares on one row of 17 px beside the
        // dial.
        assert_eq!(shares_at(1280), (vec![17.0, 17.0], true));
        // A narrow one stacks them in rows of 14 px beside the dial.
        assert_eq!(shares_at(270), (vec![14.0, 14.0], true));
        // One too narrow for the dial stacks them alone.
        assert_eq!(shares_at(200), (vec![14.0, 14.0], false));
    }

    // Exercises the counts of the sessions card of Claude Code.
    // Simulates 2 busy sessions of 5 with 3 subagents, then 140
    // subagents, on a panel 1280 px wide in each theme, and a compact
    // card; skipped when fontconfig is missing.
    #[test]
    fn draws_the_counts_of_the_sessions_card() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let [_, warning, critical] = colors.cpu;
        let size = (1280, 64);
        // In led the digits are 13 px wide and 26 px tall, 18 px down the
        // card: the top segment of the busy 2, the second digit from the
        // left edge of the card, is a bar of 3 px with round ends.
        let mut view = claude_view(MonitorTheme::Led, false);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        assert!(fills_of(&row, warning).contains(&(671, 24, 7, 3)));
        // The busy 2 and the 3 subagents light five segments each in
        // amber, the 5 sessions five in indigo, and every other segment
        // of the two places of a count is faint in its color.
        assert_eq!([pills(&row, warning), pills(&row, colors.claude)], [10, 5]);
        let ghost = |color| mixed(color, 0.1, colors.sunken);
        assert_eq!(
            [
                pills(&row, ghost(warning)),
                pills(&row, ghost(colors.claude))
            ],
            [18, 9]
        );
        // The slash between them is shade, its edges in part.
        let slash = fills_of(&row, faded(colors.shade, 0.4));
        assert!(!slash.is_empty());
        // Glow leaves the unlit segments out and gives the lit ones a
        // halo.
        let mut view = claude_view(MonitorTheme::Glow, false);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        assert_eq!(pills(&row, ghost(warning)), 0);
        assert_eq!(
            [pills(&row, warning), pills(&row, faded(warning, 0.3))],
            [10, 10]
        );
        // A count past 99 shows 99 in red.
        let mut busier = claude();
        busier.subagents = 140;
        view.set_claude(Some(busier));
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        assert_eq!([pills(&row, critical), pills(&row, warning)], [12, 5]);
        // Fill writes the counts in its font, the subagents at the right
        // edge of the card, 10 px in.
        let mut view = claude_view(MonitorTheme::Fill, false);
        let row = view
            .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), size)
            .unwrap();
        assert_eq!(pills(&row, warning), 0);
        let amber = row.glyphs.iter().filter(|glyph| glyph.color == warning);
        let right = amber
            .map(|glyph| glyph.x + glyph.bitmap.width as i32)
            .max()
            .unwrap();
        assert!((1250..=1262).contains(&right), "{right}");
        // A compact card holds text alone.
        for theme in [MonitorTheme::Glow, MonitorTheme::Led, MonitorTheme::Fill] {
            let mut view = claude_view(theme, true);
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (1280, 32))
                .unwrap();
            assert!(row.rings.is_empty());
            assert_eq!(pills(&row, warning), 0);
            assert!(row.glyphs.iter().any(|glyph| glyph.color == warning));
        }
    }

    // Exercises when a reading of Claude Code lays the panel out again.
    // Simulates the same reading twice, then another; skipped when
    // fontconfig is missing.
    #[test]
    fn lays_out_again_only_for_another_reading_of_claude_code() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let mut view = claude_view(MonitorTheme::Glow, false);
        let mut damaged = |view: &mut MonitorView| {
            let row = view
                .lay_out_row((&mut fonts, &mut mono), 1.0, (0, 0), (800, 64))
                .unwrap();
            row.damaged
        };
        assert!(damaged(&mut view));
        // The same reading changes nothing.
        view.set_claude(Some(claude()));
        assert!(!damaged(&mut view));
        // Another lays the panel out again.
        let mut busier = claude();
        busier.busy = 3;
        view.set_claude(Some(busier));
        assert!(damaged(&mut view));
    }

    // Exercises the labels of the cards of Claude Code, full and compact.
    // Simulates both cards on a panel 1280 px wide, where every label
    // fits; skipped when fontconfig is missing.
    #[test]
    fn labels_both_cards_of_claude_code() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        for compact in [false, true] {
            // Lay the two cards out.
            let mut view = claude_view(MonitorTheme::Glow, compact);
            let size = (1280, MonitorView::height(1.0, compact));
            view.lay_out((&mut fonts, &mut mono), 1.0, (0, 0), size)
                .unwrap();
            // Both cards name Claude, and neither names what it counts.
            let texts = &view.out.texts;
            let shown: Vec<&str> = (texts.runs.iter())
                .flat_map(|run| &texts.pieces[run.pieces.0..run.pieces.1])
                .map(|piece| &texts.text[piece.text.clone()])
                .collect();
            let named = |name: &str| shown.iter().filter(|&&text| text == name).count();
            assert_eq!(named("CLAUDE"), 2, "compact {compact}: {shown:?}");
            for name in ["USAGE", "BUSY/SESS", "SESS"] {
                assert_eq!(named(name), 0, "compact {compact}: {shown:?}");
            }
        }
    }

    // Exercises the words for when a limit of Claude Code resets.
    // Simulates resets today, tomorrow and on a later day, a day or month
    // out of range, and the time left from none to days.
    #[test]
    fn words_when_the_limits_of_claude_code_reset() {
        let window = |resets: MonitorDay, at: (u8, u8)| MonitorWindow {
            used: 0.5,
            resets,
            at,
            left: 0,
        };
        // The day comes in words, then the time on a 24-hour clock.
        assert_eq!(
            list::resets_text(window(MonitorDay::Today, (14, 30))),
            "today at 14:30"
        );
        assert_eq!(
            list::resets_text(window(MonitorDay::Tomorrow, (1, 5))),
            "tomorrow at 01:05"
        );
        let friday = MonitorDay::On {
            weekday: 4,
            day: 12,
            month: 12,
        };
        assert_eq!(
            list::resets_text(window(friday, (9, 0))),
            "Fri 12 Dec at 09:00"
        );
        // A weekday or a month out of range leaves its name out.
        let wrong = MonitorDay::On {
            weekday: 7,
            day: 1,
            month: 0,
        };
        assert_eq!(list::resets_text(window(wrong, (9, 0))), " 1  at 09:00");
        // The time left counts whole minutes, rounded up, and drops the
        // minutes past a day.
        let left = [
            (0, "0m"),
            (59, "1m"),
            (3600, "1h 0m"),
            (2 * 3600 + 10 * 60 + 30, "2h 11m"),
            (86_399, "1d 0h"),
            (2 * 86_400 + 18 * 3600, "2d 18h"),
        ];
        for (seconds, text) in left {
            assert_eq!(list::left_of(seconds), text, "{seconds} s");
        }
    }

    // Exercises the lists that the cards of Claude Code open.
    // Simulates a 5-hour limit at 42% that resets today and a weekly one
    // at 93% that resets on a Friday, then no limits, and ten sessions,
    // busy and idle, with and without subagents, in a list under a panel
    // at the top of a window 1280 by 800 px; skipped when fontconfig is
    // missing.
    #[test]
    fn opens_the_lists_of_the_claude_code_cards() {
        let Some((mut fonts, mut mono)) = fonts() else {
            return;
        };
        let colors = colors(ColorScheme::Dark);
        let place = ListPlace {
            card: Area {
                x: 640,
                y: 6,
                width: 160,
                height: 52,
            },
            side: MonitorSide::Top,
            bounds: Area {
                x: 0,
                y: 0,
                width: 1280,
                height: 800,
            },
        };
        let windows = [
            Some(MonitorWindow {
                used: 0.42,
                resets: MonitorDay::Today,
                at: (14, 30),
                left: 2 * 3600 + 10 * 60 + 30,
            }),
            Some(MonitorWindow {
                used: 0.93,
                resets: MonitorDay::On {
                    weekday: 4,
                    day: 12,
                    month: 12,
                },
                at: (9, 0),
                left: 2 * 86_400 + 18 * 3600,
            }),
        ];
        let session = |name: &str, busy, subagents| MonitorSession {
            name: name.to_owned(),
            busy,
            subagents,
        };
        let mut sessions = vec![
            session("spire", false, 0),
            session("rappel", true, 3),
            session("api", false, 2),
            session("zed", true, 0),
        ];
        sessions.extend((0..6).map(|index| session(&format!("idle-{index}"), false, 0)));
        let mut list = MonitorListView::new(MonitorLook::default(), colors);
        list.set_reading(Some(memory(8 * GIB)), None, &programs(), &[]);
        list.set_claude(windows, &sessions);
        let mut popup = |list: &mut MonitorListView| {
            let popup = list.popup((&mut fonts, &mut mono), 1.0, place).unwrap();
            let border = popup.rows[0].backgrounds.iter().map(|fill| fill.color);
            let borders: Vec<Rgba> = border.collect();
            let red = colors.cpu[2];
            let glyphs = popup.rows[1].glyphs.iter();
            let reds = glyphs.filter(|glyph| glyph.color == red).count();
            (borders, reds)
        };
        // The usage list, bordered in indigo, has a row per limit with its
        // share, the day and time it resets and the time left, and no tabs.
        list.open(Card::ClaudeUsage, MonitorRank::Cpu);
        let (borders, reds) = popup(&mut list);
        assert!(borders.contains(&mixed(colors.claude, 0.45, colors.popup)));
        let shown = list.shown();
        assert_eq!(
            shown[..12],
            [
                "LIMIT",
                "USED",
                "RESETS",
                "LEFT",
                "5 hours",
                "42%",
                "today at 14:30",
                "2h 11m",
                "7 days",
                "93%",
                "Fri 12 Dec at 09:00",
                "2d 18h",
            ]
        );
        // A note under the rows names the command that the limits need, and
        // says where they come from.
        let note = shown[12..].join(" ");
        assert!(
            note.starts_with("The limits need `rappel claude install`. Claude Code reports them"),
            "{note}"
        );
        // The share past critical is red.
        assert_eq!(reds, "93%".len());
        assert_eq!(list.hit((700, 80)), Some(MonitorListHit::Inside));
        // Without a reading each limit has dashes.
        list.set_claude([None; 2], &sessions);
        popup(&mut list);
        let shown = list.shown();
        assert_eq!(
            shown[4..12],
            ["5 hours", "-", "-", "-", "7 days", "-", "-", "-"]
        );
        // The sessions list has the busy ones first, then those with the
        // most subagents, then by name, eight at most.
        list.open(Card::ClaudeSessions, MonitorRank::Cpu);
        popup(&mut list);
        let shown = list.shown();
        assert_eq!(shown[..3], ["SESSION", "STATUS", "SUBAGENTS"]);
        let rows: Vec<&[String]> = shown[3..27].chunks(3).collect();
        assert_eq!(rows[0], ["rappel", "busy", "3"]);
        assert_eq!(rows[1], ["zed", "busy", "0"]);
        assert_eq!(rows[2], ["api", "idle", "2"]);
        assert_eq!(rows[3], ["idle-0", "idle", "0"]);
        assert_eq!(rows[7], ["idle-4", "idle", "0"]);
        // The note names the command that the count of subagents needs.
        let note = shown[27..].join(" ");
        assert!(note.starts_with("Your Claude Code sessions"), "{note}");
        assert!(
            note.ends_with("Counting subagents needs `rappel claude install`."),
            "{note}"
        );
    }

    // Exercises the label of a compact line that may give way.
    // Simulates a label 40 px wide and values 50 px wide in a card 80 px
    // wide, with a label that may go and one that may not.
    #[test]
    fn drops_a_spare_label_from_a_full_line() {
        let data = Data::default();
        let colors = colors(ColorScheme::Dark);
        let look = Look {
            scale: 1.0,
            column: false,
            look: MonitorLook::default(),
            colors: &colors,
            data: &data,
            open: None,
        };
        let font = Font {
            mono: false,
            px: 10.0,
            style: FontStyle::Regular,
        };
        let inner = Frame {
            x: 10,
            y: 0,
            width: 80,
            height: 20,
        };
        let line = |spare| {
            let mut out = Out::default();
            let label = out.texts.run(10, false, (0, 20), (10, 90));
            out.texts.add(font, "LABEL", colors.ink, (0.0, 0.0));
            let value = out.texts.run(10, false, (0, 20), (10, 90));
            out.texts.add(font, "VALUE", colors.ink, (0.0, 0.0));
            // Give the texts the widths that measuring them would.
            out.texts.pieces[0].width = 40.0;
            out.texts.pieces[1].width = 50.0;
            let line = Line {
                label,
                value,
                load: None,
                spare,
            };
            after_line(&look, &mut out, line, inner);
            (out.texts.width(label), out.texts.runs[value].x)
        };
        // A spare label goes, and the values take its place.
        assert_eq!(line(true), (0, 10));
        // Another stays, and the values follow it.
        assert_eq!(line(false), (40, 57));
    }
}
