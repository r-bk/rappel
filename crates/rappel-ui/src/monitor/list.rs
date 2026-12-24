use rappel_sysmon::{Card, Interface, Load, Memory, Program};
use rappel_text::Error;

use super::{
    Font, Frame, MonitorDay, MonitorLook, MonitorRank, MonitorSession, MonitorSide, MonitorWindow,
    NONE, TIMES, Texts, UNITS, Units, amount, amount_text, faded, font_size, gib, list_hue,
    load_color, load_number, memory_unit, mixed, percent, rank_hue, ranked, rate,
};
use crate::{
    Area, FontStyle, Fonts, Glyph, MonitorColors, Placed, Popup, Rgba, Row, Shadow, WindowFrame,
    popover,
    shapes::{Layer, device},
};

const FRAME_ID: u64 = 20;
const CONTENT_ID: u64 = 21;
const WIDTH: f64 = 470.0;
const GAP: f64 = 6.0;
const PADDING: f64 = 10.0;
const RADIUS: f64 = 12.0;
const SIDES: f64 = 8.0;
const SPACE: f64 = 6.0;
const TABS: f64 = 36.0;
const TAB_PADDING: f64 = 3.0;
const TAB_GAP: f64 = 4.0;
const TABS_RADIUS: f64 = 8.0;
const TAB_RADIUS: f64 = 6.0;
const DOT: f64 = 6.0;
const HEAD: f64 = 18.0;
const ROW: f64 = 28.0;
const ROW_TEXT: f64 = 20.0;
const NET_ROW: f64 = 30.0;
const COLUMN: f64 = 84.0;
const NET_COLUMN: f64 = 96.0;
const COLUMN_GAP: f64 = 12.0;
const COUNT_GAP: f64 = 4.0;
const BAR: f64 = 3.0;
const ROWS: usize = 8;
const TABLE_LABEL: f64 = 40.0;
const TABLE_HEAD: f64 = 16.0;
const TABLE_ROW: f64 = 20.0;
const TABLE_BOTTOM: f64 = 8.0;
const NOTE_TOP: f64 = 2.0;
const NOTE_LINE: f64 = 16.0;
const BORDER: f64 = 0.45;
const GLOW: f64 = 0.18;
const GLOW_BLUR: f64 = 18.0;
const TRACKING: f64 = 0.06;
const TABS_OF: [(MonitorRank, &str); 3] = [
    (MonitorRank::Cpu, "CPU"),
    (MonitorRank::Memory, "Memory"),
    (MonitorRank::Disk, "Disk"),
];
const FREE_COLUMNS: [&str; 6] = ["total", "used", "free", "shared", "buff/cache", "available"];
const LOAD_COLUMNS: [&str; 6] = ["1 min", "5 min", "15 min", "cores", "running", "threads"];
const LIMITS: [&str; 2] = ["5 hours", "7 days"];
const LIMIT_NAME: f64 = 64.0;
const USED: f64 = 44.0;
const RESETS_GAP: f64 = 24.0;
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const USAGE_NOTE: &str = "The limits need `rappel claude install`. Claude Code reports them after the first reply of a session, and only to Pro, Max and Ultra subscribers. The times are local.";
const SESSIONS_NOTE: &str = "Your Claude Code sessions on this machine, the busy ones first. A subagent counts from its start to its stop, and a teammate until it goes idle. Counting subagents needs `rappel claude install`.";
const LOAD_NOTE: &str = "The load counts the threads that run, wait to run or wait for the disk, averaged over 1, 5 and 15 minutes. The running column counts those that run or wait to run now.";
const TEXT: Font = Font {
    mono: false,
    px: 13.0,
    style: FontStyle::Regular,
};
const BOLD: Font = Font {
    mono: false,
    px: 13.0,
    style: FontStyle::Bold,
};
const HEADER: Font = Font {
    mono: false,
    px: 11.0,
    style: FontStyle::Bold,
};
const TABLE: Font = Font {
    mono: false,
    px: 12.5,
    style: FontStyle::Regular,
};
const TABLE_BOLD: Font = Font {
    mono: false,
    px: 12.5,
    style: FontStyle::Bold,
};
const NOTE: Font = Font {
    mono: false,
    px: 12.0,
    style: FontStyle::Regular,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListPlace {
    pub card: Area,
    pub side: MonitorSide,
    pub bounds: Area,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitorListHit {
    Tab(MonitorRank),
    Inside,
}

#[derive(Clone, Copy, PartialEq)]
struct Shown {
    fonts: (u64, u64),
    scale: f64,
    place: ListPlace,
}

type Cell = Option<(Font, String, Rgba)>;

struct Builder<'a> {
    scale: f64,
    colors: &'a MonitorColors,
    layer: &'a mut Layer,
    texts: &'a mut Texts,
}

impl Builder<'_> {
    fn px(&self, logical: f64) -> i32 {
        device(logical, self.scale)
    }

    fn shade(&self, alpha: f64) -> Rgba {
        faded(self.colors.shade, alpha)
    }

    fn surface(&self, alpha: f64) -> Rgba {
        mixed(self.colors.shade, alpha, self.colors.popup)
    }

    fn text(
        &mut self,
        (x, right): (i32, bool),
        middle: (i32, i32),
        bounds: (i32, i32),
        (font, text, color): (Font, &str, Rgba),
    ) -> usize {
        let run = self.texts.run(x, right, middle, bounds);
        self.texts.add(font, text, color, (0.0, 0.0));
        run
    }

    fn header<const N: usize>(
        &mut self,
        y: i32,
        names: [(&str, i32, bool); N],
        (left, right): (i32, i32),
    ) {
        let middle = (y, self.px(HEAD));
        let spacing = HEADER.px * TRACKING * self.scale;
        let color = self.shade(0.6);
        for (text, x, at_right) in names {
            self.texts.run(x, at_right, middle, (left, right));
            self.texts.add(HEADER, text, color, (0.0, spacing));
        }
    }

    fn tabs(
        &mut self,
        tab: MonitorRank,
        (left, right): (i32, i32),
        y: i32,
    ) -> Vec<(MonitorRank, Frame, usize)> {
        let frame = Frame {
            x: left,
            y,
            width: right - left,
            height: self.px(TABS),
        };
        let back = self.surface(0.05);
        let radius = self.px(TABS_RADIUS);
        self.layer.rounded(
            (frame.x, frame.y),
            (frame.width, frame.height),
            radius,
            back,
        );
        let pad = self.px(TAB_PADDING);
        let gap = self.px(TAB_GAP);
        let count = TABS_OF.len() as i32;
        let room = frame.width - 2 * pad - (count - 1) * gap;
        let mut tabs = Vec::new();
        for (index, (rank, name)) in (0..).zip(TABS_OF) {
            let start = frame.x + pad + index * gap + index * room / count;
            let end = frame.x + pad + index * gap + (index + 1) * room / count;
            let button = Frame {
                x: start,
                y: frame.y + pad,
                width: end - start,
                height: frame.height - 2 * pad,
            };
            let active = rank == tab;
            if active {
                let size = (button.width, button.height);
                let color = self.surface(0.13);
                let radius = self.px(TAB_RADIUS);
                self.layer
                    .rounded((button.x, button.y), size, radius, color);
            }
            let color = if active {
                self.colors.ink
            } else {
                self.shade(0.65)
            };
            let middle = (button.y, button.height);
            let bounds = (button.x, button.right());
            let run = self.text((button.x, false), middle, bounds, (BOLD, name, color));
            tabs.push((rank, button, run));
        }
        tabs
    }

    fn free(&mut self, memory: &Memory, text: (i32, i32), y: i32) -> i32 {
        let unit = memory_unit(memory);
        let ink = self.colors.ink;
        let cell = |index: usize, value: u64| {
            let font = if matches!(index, 1 | 5) {
                TABLE_BOLD
            } else {
                TABLE
            };
            Some((font, gib(value, unit), ink))
        };
        let mem = [
            memory.total,
            memory.used,
            memory.free,
            memory.shared,
            memory.buff_cache,
            memory.available,
        ];
        let mut rows = vec![("Mem", std::array::from_fn(|index| cell(index, mem[index])))];
        if memory.swap_total > 0 {
            let free = memory.swap_total.saturating_sub(memory.swap_used);
            let swap = [memory.swap_total, memory.swap_used, free];
            let cells = std::array::from_fn(|index| {
                let value = swap.get(index)?;
                cell(index, *value)
            });
            rows.push(("Swap", cells));
        }
        self.table((UNITS[unit], FREE_COLUMNS), &rows, text, y)
    }

    fn load(&mut self, load: Load, color: Rgba, text: (i32, i32), y: i32) -> i32 {
        let ink = self.colors.ink;
        let cells = [
            Some((TABLE_BOLD, load_number(load.one), color)),
            Some((TABLE, load_number(load.five), ink)),
            Some((TABLE, load_number(load.fifteen), ink)),
            Some((TABLE, load.cpus.to_string(), ink)),
            Some((TABLE, load.running.to_string(), ink)),
            Some((TABLE, load.threads.to_string(), ink)),
        ];
        self.table(("", LOAD_COLUMNS), &[("Load", cells)], text, y)
    }

    fn table<const N: usize>(
        &mut self,
        (corner, columns): (&str, [&str; N]),
        rows: &[(&str, [Cell; N])],
        (left, right): (i32, i32),
        mut y: i32,
    ) -> i32 {
        let label = self.px(TABLE_LABEL);
        let gap = self.px(SPACE);
        let count = N as i32;
        let room = right - left - label - count * gap;
        let edge = |index: i32| left + label + (index + 1) * gap + (index + 1) * room / count;
        let spacing = HEADER.px * TRACKING * self.scale;
        let dim = self.shade(0.6);
        let middle = (y, self.px(TABLE_HEAD));
        self.texts.run(left, false, middle, (left, right));
        self.texts.add(HEADER, corner, dim, (0.0, spacing));
        for (index, name) in (0..).zip(columns) {
            self.texts.run(edge(index), true, middle, (left, right));
            self.texts.add(HEADER, name, dim, (0.0, spacing));
        }
        y += self.px(TABLE_HEAD);
        for (name, cells) in rows {
            let middle = (y, self.px(TABLE_ROW));
            let color = self.shade(0.8);
            self.text((left, false), middle, (left, right), (TABLE, name, color));
            for (index, cell) in (0..).zip(cells) {
                let Some((font, text, color)) = cell else {
                    continue;
                };
                self.text(
                    (edge(index), true),
                    middle,
                    (left, right),
                    (*font, text, *color),
                );
            }
            y += self.px(TABLE_ROW);
        }
        y += self.px(TABLE_BOTTOM);
        let line = self.px(1.0).max(1);
        let color = self.surface(0.08);
        self.layer.fill((left, y), (right - left, line), color);
        y + line + self.px(SPACE)
    }

    fn programs(
        &mut self,
        programs: &[Program],
        tab: MonitorRank,
        (left, right): (i32, i32),
        mut y: i32,
    ) -> i32 {
        let column = self.px(COLUMN);
        let gap = self.px(COLUMN_GAP);
        let second = right;
        let first = second - column - gap;
        let names = first - column - gap;
        let (one, two) = match tab {
            MonitorRank::Cpu => ("CPU", "MEMORY"),
            MonitorRank::Memory => ("MEMORY", "CPU"),
            MonitorRank::Disk => ("READ", "WRITE"),
        };
        let heads = [
            ("PROGRAM", left, false),
            (one, first, true),
            (two, second, true),
        ];
        self.header(y, heads, (left, right));
        y += self.px(HEAD);
        let order = ranked(programs, tab, ROWS);
        let first_amount = order
            .first()
            .and_then(|&index| amount(&programs[index], tab));
        let leader = first_amount.unwrap_or(0.0);
        let ink = self.colors.ink;
        for &index in &order {
            let program = &programs[index];
            let middle = (y, self.px(ROW_TEXT));
            self.text(
                (left, false),
                middle,
                (left, names),
                (TEXT, &program.name, ink),
            );
            if program.processes > 1 {
                let count = format!("{TIMES}{}", program.processes);
                let gap = COUNT_GAP * self.scale;
                let dim = self.shade(0.55);
                self.texts.add(TEXT, &count, dim, (gap, 0.0));
            }
            let (one, two) = columns(program, tab);
            self.text((first, true), middle, (names, first), (BOLD, &one, ink));
            let dim = self.shade(0.8);
            self.text((second, true), middle, (first, second), (TEXT, &two, dim));
            let share = match amount(program, tab) {
                Some(value) if leader > 0.0 => (value / leader).clamp(0.0, 1.0),
                _ => 0.0,
            };
            let bar = Frame {
                x: first - column,
                y: y + self.px(ROW_TEXT) + self.px(1.0),
                width: column,
                height: self.px(BAR).max(1),
            };
            self.bar(bar, share, program, tab);
            y += self.px(ROW);
        }
        y
    }

    fn bar(&mut self, frame: Frame, share: f64, program: &Program, tab: MonitorRank) {
        let width = (share * f64::from(frame.width)).round() as i32;
        if width <= 0 {
            return;
        }
        let radius = frame.height / 2;
        let start = frame.right() - width;
        let parts = match (tab, program.disk) {
            (MonitorRank::Disk, Some(io)) if io.read + io.written > 0.0 => {
                let read = (f64::from(width) * io.read / (io.read + io.written)).round() as i32;
                vec![
                    (read, self.colors.read),
                    (width - read, self.colors.written),
                ]
            }
            _ => vec![(width, rank_hue(self.colors, tab))],
        };
        let mut x = start;
        for (width, color) in parts {
            if width > 0 {
                self.layer
                    .rounded((x, frame.y), (width, frame.height), radius, color);
            }
            x += width;
        }
    }

    fn interfaces(
        &mut self,
        interfaces: &[Interface],
        (left, right): (i32, i32),
        mut y: i32,
    ) -> i32 {
        let column = self.px(NET_COLUMN);
        let gap = self.px(COLUMN_GAP);
        let second = right;
        let first = second - column - gap;
        let names = first - column - gap;
        let heads = [
            ("INTERFACE", left, false),
            ("RECEIVED", first, true),
            ("SENT", second, true),
        ];
        self.header(y, heads, (left, right));
        y += self.px(HEAD);
        let ink = self.colors.ink;
        for interface in interfaces.iter().take(ROWS) {
            let middle = (y, self.px(NET_ROW));
            self.text(
                (left, false),
                middle,
                (left, names),
                (TEXT, &interface.name, ink),
            );
            let (received, sent) = match interface.traffic {
                Some(traffic) => (per_second(traffic.received), per_second(traffic.sent)),
                None => (NONE.to_owned(), NONE.to_owned()),
            };
            self.text(
                (first, true),
                middle,
                (names, first),
                (BOLD, &received, ink),
            );
            let dim = self.shade(0.8);
            self.text((second, true), middle, (first, second), (TEXT, &sent, dim));
            y += self.px(NET_ROW);
        }
        y
    }

    fn limits(
        &mut self,
        (windows, look): ([Option<MonitorWindow>; 2], MonitorLook),
        (left, right): (i32, i32),
        mut y: i32,
    ) -> i32 {
        let names = left + self.px(LIMIT_NAME);
        let used = names + self.px(USED);
        let resets = used + self.px(RESETS_GAP);
        let heads = [
            ("LIMIT", left, false),
            ("USED", used, true),
            ("RESETS", resets, false),
            ("LEFT", right, true),
        ];
        self.header(y, heads, (left, right));
        y += self.px(HEAD);
        let ink = self.colors.ink;
        let dim = self.shade(0.8);
        for (name, window) in LIMITS.into_iter().zip(windows) {
            let middle = (y, self.px(NET_ROW));
            self.text((left, false), middle, (left, names), (TEXT, name, ink));
            let (share, color, when, left_text) = match window {
                Some(window) => {
                    let color = match look.level(window.used) {
                        0 => self.colors.claude,
                        level => self.colors.cpu[level],
                    };
                    let share = format!("{}%", percent(Some(window.used)));
                    (share, color, resets_text(window), left_of(window.left))
                }
                None => (NONE.to_owned(), dim, NONE.to_owned(), NONE.to_owned()),
            };
            self.text((used, true), middle, (names, used), (BOLD, &share, color));
            self.text((resets, false), middle, (resets, right), (TEXT, &when, ink));
            self.text(
                (right, true),
                middle,
                (resets, right),
                (TEXT, &left_text, dim),
            );
            y += self.px(NET_ROW);
        }
        y
    }

    fn sessions(
        &mut self,
        sessions: &[MonitorSession],
        (left, right): (i32, i32),
        mut y: i32,
    ) -> i32 {
        let column = self.px(COLUMN);
        let gap = self.px(COLUMN_GAP);
        let second = right;
        let first = second - column - gap;
        let names = first - column - gap;
        let heads = [
            ("SESSION", left, false),
            ("STATUS", first, true),
            ("SUBAGENTS", second, true),
        ];
        self.header(y, heads, (left, right));
        y += self.px(HEAD);
        let (ink, amber, gray) = (self.colors.ink, self.colors.cpu[1], self.shade(0.55));
        for session in sessions.iter().take(ROWS) {
            let middle = (y, self.px(NET_ROW));
            let name = (TEXT, session.name.as_str(), ink);
            self.text((left, false), middle, (left, names), name);
            let status = match session.busy {
                true => (BOLD, "busy", amber),
                false => (TEXT, "idle", gray),
            };
            self.text((first, true), middle, (names, first), status);
            let color = if session.subagents > 0 { amber } else { gray };
            let count = session.subagents.to_string();
            self.text(
                (second, true),
                middle,
                (first, second),
                (BOLD, &count, color),
            );
            y += self.px(NET_ROW);
        }
        y
    }

    fn note(&mut self, lines: &[String], (left, right): (i32, i32), mut y: i32) -> i32 {
        y += self.px(NOTE_TOP);
        let color = self.shade(0.6);
        for line in lines {
            let middle = (y, self.px(NOTE_LINE));
            self.text((left, false), middle, (left, right), (NOTE, line, color));
            y += self.px(NOTE_LINE);
        }
        y
    }
}

pub struct MonitorListView {
    card: Card,
    tab: MonitorRank,
    look: MonitorLook,
    colors: MonitorColors,
    memory: Option<Memory>,
    load: Option<Load>,
    programs: Vec<Program>,
    interfaces: Vec<Interface>,
    windows: [Option<MonitorWindow>; 2],
    sessions: Vec<MonitorSession>,
    damaged: bool,
    shown: Option<Shown>,
    frame: Option<Frame>,
    tabs: Vec<(MonitorRank, Frame)>,
    border: Layer,
    content: Layer,
    texts: Texts,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
    shadows: [Shadow; 3],
}

impl MonitorListView {
    pub fn new(look: MonitorLook, colors: MonitorColors) -> Self {
        let shadow = Shadow {
            down: 0.0,
            blur: 0.0,
            spread: 0.0,
            color: Rgba::default(),
        };
        MonitorListView {
            card: Card::Cpu,
            tab: MonitorRank::Cpu,
            look,
            colors,
            memory: None,
            load: None,
            programs: Vec::new(),
            interfaces: Vec::new(),
            windows: [None; 2],
            sessions: Vec::new(),
            damaged: true,
            shown: None,
            frame: None,
            tabs: Vec::new(),
            border: Layer::default(),
            content: Layer::default(),
            texts: Texts::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
            shadows: [shadow; 3],
        }
    }

    pub fn open(&mut self, card: Card, tab: MonitorRank) {
        self.card = card;
        self.tab = tab;
        self.frame = None;
        self.damaged = true;
    }

    pub fn card(&self) -> Card {
        self.card
    }

    pub fn tab(&self) -> MonitorRank {
        self.tab
    }

    pub fn set_tab(&mut self, tab: MonitorRank) {
        self.damaged |= self.tab != tab;
        self.tab = tab;
    }

    pub fn set_look(&mut self, look: MonitorLook) {
        self.damaged |= self.look != look;
        self.look = look;
    }

    pub fn set_colors(&mut self, colors: MonitorColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn set_reading(
        &mut self,
        memory: Option<Memory>,
        load: Option<Load>,
        programs: &[Program],
        interfaces: &[Interface],
    ) {
        self.memory = memory;
        self.load = load;
        self.programs.clear();
        self.programs.extend_from_slice(programs);
        self.interfaces.clear();
        self.interfaces.extend_from_slice(interfaces);
        self.damaged = true;
    }

    pub fn set_claude(&mut self, windows: [Option<MonitorWindow>; 2], sessions: &[MonitorSession]) {
        self.windows = windows;
        self.sessions.clear();
        self.sessions.extend_from_slice(sessions);
        self.sessions.sort_by(|one, two| {
            (two.busy.cmp(&one.busy))
                .then(two.subagents.cmp(&one.subagents))
                .then(one.name.cmp(&two.name))
        });
        self.damaged = true;
    }

    pub fn hit(&self, (x, y): (i32, i32)) -> Option<MonitorListHit> {
        let frame = self.frame?;
        if !contains(frame, (x, y)) {
            return None;
        }
        let mut tabs = self.tabs.iter();
        let tab = tabs.find(|(_, button)| contains(*button, (x, y)));
        Some(tab.map_or(MonitorListHit::Inside, |&(rank, _)| {
            MonitorListHit::Tab(rank)
        }))
    }

    pub fn popup(
        &mut self,
        fonts: (&mut Fonts, &mut Fonts),
        scale: f64,
        place: ListPlace,
    ) -> Result<Popup<'_>, Error> {
        let shown = Shown {
            fonts: (fonts.0.id(), fonts.1.id()),
            scale,
            place,
        };
        let damaged = self.damaged || self.shown != Some(shown) || self.frame.is_none();
        if damaged {
            self.shown = None;
            self.lay_out(fonts, scale, place)?;
            self.shown = Some(shown);
            self.damaged = false;
        }
        let hue = list_hue(&self.colors, self.card, self.tab);
        let [first, second] = popover::shadows(scale);
        let glow = Shadow {
            down: 0.0,
            blur: (GLOW_BLUR * scale) as f32,
            spread: 0.0,
            color: faded(hue, GLOW),
        };
        self.shadows = [first, second, glow];
        let frame = self.frame.unwrap_or(Frame {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        });
        Ok(Popup {
            frame: WindowFrame {
                area: Area {
                    x: frame.x,
                    y: frame.y,
                    width: frame.width.max(0) as u32,
                    height: frame.height.max(0) as u32,
                },
                radius: device(RADIUS, scale).max(0) as u32,
                shadows: &self.shadows,
                outline: None,
            },
            rows: vec![
                Row {
                    id: FRAME_ID,
                    y: 0,
                    damaged,
                    backgrounds: &self.border.fills,
                    corners: &self.border.corners,
                    rings: &self.border.rings,
                    glyphs: &[],
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
                Row {
                    id: CONTENT_ID,
                    y: 0,
                    damaged,
                    backgrounds: &self.content.fills,
                    corners: &self.content.corners,
                    rings: &self.content.rings,
                    glyphs: &self.glyphs,
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
            ],
        })
    }

    #[cfg(test)]
    pub(super) fn shown(&self) -> Vec<String> {
        let texts = &self.texts;
        let run = |(start, end): (usize, usize)| {
            let pieces = texts.pieces[start..end].iter();
            pieces
                .map(|piece| &texts.text[piece.text.clone()])
                .collect()
        };
        texts.runs.iter().map(|shown| run(shown.pieces)).collect()
    }

    fn shown_load(&self) -> Option<Load> {
        let tabbed = matches!(self.card, Card::Cpu | Card::Memory | Card::Disk | Card::Top);
        (self.load).filter(|_| tabbed && self.tab == MonitorRank::Cpu)
    }

    fn note(&self) -> String {
        let note = self.tab_note();
        match self.shown_load() {
            Some(_) => format!("{LOAD_NOTE} {note}"),
            None => note.to_owned(),
        }
    }

    fn tab_note(&self) -> &'static str {
        match (self.card, self.tab) {
            (Card::Network, _) => {
                "Linux counts traffic per interface, not per program, so the list shows the interfaces that the card counts."
            }
            (Card::ClaudeUsage, _) => USAGE_NOTE,
            (Card::ClaudeSessions, _) => SESSIONS_NOTE,
            (_, MonitorRank::Cpu) => {
                "Programs group their processes by name. CPU is a share of all cores, and memory the resident memory of the processes, summed."
            }
            (_, MonitorRank::Memory) => {
                "The columns of free come first, then the programs by the resident memory of their processes, summed."
            }
            (_, MonitorRank::Disk) => {
                "Only your own programs: Linux shows the disk use of a process only to processes that may trace it."
            }
        }
    }

    fn lay_out(
        &mut self,
        (fonts, mono): (&mut Fonts, &mut Fonts),
        scale: f64,
        place: ListPlace,
    ) -> Result<(), Error> {
        self.border.clear();
        self.content.clear();
        self.texts.clear();
        self.glyphs.clear();
        self.tabs.clear();
        let bounds = i32::try_from(place.bounds.width).unwrap_or(i32::MAX);
        let width = device(WIDTH, scale).min(bounds);
        let padding = device(PADDING, scale);
        let sides = device(SIDES, scale);
        let boxed = (padding, width - padding);
        let text = (padding + sides, width - padding - sides);
        let room = f64::from(text.1 - text.0);
        let lines = wrap(fonts, scale, &self.note(), room, &mut self.placed)?;
        let load =
            (self.shown_load()).map(|load| (load, load_color(self.look, &self.colors, load)));
        let mut builder = Builder {
            scale,
            colors: &self.colors,
            layer: &mut self.content,
            texts: &mut self.texts,
        };
        let mut y = padding;
        let mut tabs = Vec::new();
        if self.card == Card::Network {
            y = builder.interfaces(&self.interfaces, text, y);
        } else if self.card == Card::ClaudeUsage {
            y = builder.limits((self.windows, self.look), text, y);
        } else if self.card == Card::ClaudeSessions {
            y = builder.sessions(&self.sessions, text, y);
        } else {
            tabs = builder.tabs(self.tab, boxed, y);
            y += builder.px(TABS) + builder.px(SPACE);
            if let Some(memory) = self.memory.filter(|_| self.tab == MonitorRank::Memory) {
                y = builder.free(&memory, text, y);
            }
            if let Some((load, color)) = load {
                y = builder.load(load, color, text, y);
            }
            y = builder.programs(&self.programs, self.tab, text, y);
        }
        y = builder.note(&lines, text, y);
        let height = y + padding;
        self.texts.measure((fonts, mono), scale)?;
        let dot = device(DOT, scale).max(2);
        let space = device(SPACE, scale);
        for &(rank, button, run) in &tabs {
            let width = self.texts.width(run);
            let start = button.x + (button.width - dot - space - width) / 2;
            let at = (start, button.y + (button.height - dot) / 2);
            let color = rank_hue(&self.colors, rank);
            self.content.rounded(at, (dot, dot), dot / 2, color);
            self.texts.runs[run].x = start + dot + space;
        }
        self.texts.emit(&mut self.glyphs);
        let (x, y) = placed(place, (width, height), device(GAP, scale));
        offset(&mut self.content, (x, y));
        for glyph in &mut self.glyphs {
            glyph.x += x;
            glyph.y += y;
        }
        self.tabs.extend(tabs.into_iter().map(|(rank, button, _)| {
            let button = Frame {
                x: button.x + x,
                y: button.y + y,
                ..button
            };
            (rank, button)
        }));
        let frame = Frame {
            x,
            y,
            width,
            height,
        };
        let hue = list_hue(&self.colors, self.card, self.tab);
        let border = mixed(hue, BORDER, self.colors.popup);
        let line = device(1.0, scale).max(1);
        let radius = device(RADIUS, scale);
        self.border.rounded((x, y), (width, height), radius, border);
        self.border.rounded(
            (x + line, y + line),
            (width - 2 * line, height - 2 * line),
            radius - line,
            self.colors.popup,
        );
        self.frame = Some(frame);
        Ok(())
    }
}

pub(super) fn resets_text(window: MonitorWindow) -> String {
    let day = match window.resets {
        MonitorDay::Today => "today".to_owned(),
        MonitorDay::Tomorrow => "tomorrow".to_owned(),
        MonitorDay::On {
            weekday,
            day,
            month,
        } => {
            let weekday = WEEKDAYS.get(usize::from(weekday)).unwrap_or(&"");
            let month = month
                .checked_sub(1)
                .and_then(|month| MONTHS.get(usize::from(month)));
            format!("{weekday} {day} {}", month.unwrap_or(&""))
        }
    };
    let (hour, minute) = window.at;
    format!("{day} at {hour:02}:{minute:02}")
}

pub(super) fn left_of(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else {
        format!("{minutes}m")
    }
}

fn contains(frame: Frame, (x, y): (i32, i32)) -> bool {
    (frame.x..frame.right()).contains(&x) && (frame.y..frame.bottom()).contains(&y)
}

fn columns(program: &Program, tab: MonitorRank) -> (String, String) {
    match tab {
        MonitorRank::Cpu => (
            amount_text(program, MonitorRank::Cpu, Units::Long),
            amount_text(program, MonitorRank::Memory, Units::Long),
        ),
        MonitorRank::Memory => (
            amount_text(program, MonitorRank::Memory, Units::Long),
            amount_text(program, MonitorRank::Cpu, Units::Long),
        ),
        MonitorRank::Disk => match program.disk {
            Some(io) => (per_second(io.read), per_second(io.written)),
            None => (NONE.to_owned(), NONE.to_owned()),
        },
    }
}

fn per_second(value: f64) -> String {
    let (number, unit, _) = rate(Some(value));
    format!("{number} {unit}/s")
}

fn placed(place: ListPlace, (width, height): (i32, i32), gap: i32) -> (i32, i32) {
    let card = place.card;
    let (card_width, card_height) = (card.width as i32, card.height as i32);
    let (x, y) = match place.side {
        MonitorSide::Top => (card.x, card.y + card_height + gap),
        MonitorSide::Bottom => (card.x, card.y - gap - height),
        MonitorSide::Left => (card.x + card_width + gap, card.y),
        MonitorSide::Right => (card.x - gap - width, card.y),
    };
    let bounds = place.bounds;
    let right = bounds.x + bounds.width as i32 - width;
    let bottom = bounds.y + bounds.height as i32 - height;
    (x.min(right).max(bounds.x), y.min(bottom).max(bounds.y))
}

fn offset(layer: &mut Layer, (x, y): (i32, i32)) {
    layer.shift(x);
    for fill in &mut layer.fills {
        fill.y += y;
    }
    for corner in &mut layer.corners {
        corner.y += y;
    }
}

fn wrap(
    fonts: &mut Fonts,
    scale: f64,
    text: &str,
    room: f64,
    placed: &mut Vec<Placed>,
) -> Result<Vec<String>, Error> {
    let size = font_size(fonts, scale, NOTE);
    fonts.cell(size)?;
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split(' ') {
        let mut wider = line.clone();
        if !wider.is_empty() {
            wider.push(' ');
        }
        wider.push_str(word);
        placed.clear();
        let width = fonts
            .place(size, &wider, NOTE.style, (0.0, 0), placed)
            .unwrap_or(0.0);
        if width > room && !line.is_empty() {
            lines.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = wider;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    Ok(lines)
}
