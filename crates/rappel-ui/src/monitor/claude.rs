use std::f64::consts::PI;

use rappel_sysmon::Card;

use super::{Font, Frame, ITEMS, Look, NONE, Out, Texts, Values, faded, mixed, names, percent};
use crate::{FontStyle, MonitorLimit, MonitorTheme, Rgba, shapes::Layer};

const WINDOWS: [&str; 2] = ["5H", "7D"];
const ROWS: [(f64, f64); 2] = [(19.0, 13.0), (34.0, 13.0)];
const WIDE_ROW: (f64, f64) = (20.0, 26.0);
const WIDE_FONTS: (f64, f64) = (10.0, 17.0);
const WIDE_GAP: f64 = 10.0;
const TAG_GAP: f64 = 3.0;
const DIAL: f64 = 44.0;
const INNER_DIAL: f64 = 30.0;
const DIAL_TOP: f64 = 4.0;
const DIAL_WIDTH: f64 = 5.0;
const TEXT_HALF: f64 = 4.0;
const CLEAR: f64 = 2.0;
const DIAL_SEGMENTS: usize = 20;
const DIAL_GAP: f32 = 1.0 / 120.0;
const GLOW_TRACK: f64 = 0.1;
const FILL_TRACK: f64 = 0.16;
const FILL_PART: f64 = 0.9;
const UNLIT: f64 = 0.14;
const HALO: f64 = 1.0;
const TICK: f64 = 2.0;
const TICK_OVER: f64 = 1.0;
const HALO_ALPHA: f64 = 0.3;
const DIGITS_TOP: f64 = 18.0;
const DIGIT_HEIGHT: f64 = 26.0;
const DIGIT_SIZES: [(f64, f64, f64); 4] = [
    (13.0, 3.0, 3.0),
    (12.0, 3.0, 3.0),
    (11.0, 2.5, 2.0),
    (10.0, 2.5, 2.0),
];
const JOINT: f64 = 0.6;
const SLASH: f64 = 0.55;
const SUB_GAP: f64 = 8.0;
const GHOST: f64 = 0.1;
const GRAY: f64 = 0.45;
const GRAY_GHOST: f64 = 0.06;
const SLASH_SHADE: f64 = 0.4;
const MOST: usize = 99;
const SEGMENTS: [&str; 10] = [
    "abcdef", "bc", "abged", "abgcd", "fgbc", "afgcd", "afgedc", "abc", "abcdefg", "abcdfg",
];
const COUNTS: (f64, f64) = (15.0, 30.0);
const COUNT_SIZES: [f64; 5] = [22.0, 20.0, 18.0, 16.0, 14.0];
const SUB: &str = "SUB";

#[derive(Default)]
pub(super) struct Pending {
    heads: Vec<Head>,
    dials: Vec<Dial>,
    counts: Vec<Counts>,
}

impl Pending {
    pub(super) fn clear(&mut self) {
        self.heads.clear();
        self.dials.clear();
        self.counts.clear();
    }
}

struct Head {
    inner: Frame,
    middle: (i32, i32),
    label: usize,
    sub: Option<usize>,
}

struct Dial {
    frame: Frame,
    head: Head,
    rows: [usize; 2],
    wide: usize,
}

struct Counts {
    inner: Frame,
    sets: Vec<[usize; 5]>,
}

#[derive(Clone, Copy)]
pub(super) struct Style {
    pub(super) head: Frame,
    pub(super) caption: (Font, Rgba, f64),
    pub(super) tag: (Font, f64),
    pub(super) share: Font,
}

#[derive(Clone, Copy)]
struct Count {
    value: Option<usize>,
    color: Rgba,
    ghost: Option<Rgba>,
}

impl Count {
    fn places(self) -> String {
        match self.value {
            Some(value) => format!("{:>2}", value.min(MOST)),
            None => "--".to_owned(),
        }
    }

    fn text(self) -> String {
        match self.value {
            Some(value) => value.min(MOST).to_string(),
            None => NONE.to_owned(),
        }
    }
}

#[derive(Clone, Copy)]
struct Size {
    width: f64,
    height: f64,
    thickness: f64,
    gap: f64,
    slash: f64,
}

impl Size {
    fn new(look: &Look, (width, thickness, gap): (f64, f64, f64), shrink: f64) -> Size {
        let device = |logical: f64| (logical * look.scale * shrink).round().max(1.0);
        let width = device(width);
        Size {
            width,
            height: device(DIGIT_HEIGHT),
            thickness: device(thickness),
            gap: device(gap),
            slash: (width * SLASH).round(),
        }
    }

    fn span(self, text: &str) -> f64 {
        let widths: f64 = text
            .chars()
            .map(|ch| if ch == '/' { self.slash } else { self.width })
            .sum();
        widths + self.gap * (text.chars().count().max(1) - 1) as f64
    }

    fn segments(self, (x, y): (f64, f64)) -> [(char, [f64; 4]); 7] {
        let Size {
            width: w,
            height: h,
            thickness: t,
            ..
        } = self;
        let half = (h - t) / 2.0;
        let across = |top: f64| {
            [
                x + t / 2.0 + JOINT,
                y + top,
                x + w - t / 2.0 - JOINT,
                y + top + t,
            ]
        };
        let down = |left: f64, top: f64| {
            let start = y + top + t / 2.0 + JOINT;
            [x + left, start, x + left + t, start + half - 2.0 * JOINT]
        };
        [
            ('a', across(0.0)),
            ('b', down(w - t, 0.0)),
            ('c', down(w - t, half)),
            ('d', across(2.0 * half)),
            ('e', down(0.0, half)),
            ('f', down(0.0, 0.0)),
            ('g', across(half)),
        ]
    }
}

pub(super) fn holds(card: Card) -> bool {
    matches!(card, Card::ClaudeUsage | Card::ClaudeSessions)
}

pub(super) fn card(
    look: &Look,
    out: &mut Out,
    card: Card,
    (frame, inner): (Frame, Frame),
    style: Style,
) {
    let middle = (style.head.y, style.head.height);
    let bounds = (inner.x, inner.right());
    let (font, color, spacing) = style.caption;
    let label = out.texts.run(inner.x, false, middle, bounds);
    out.texts
        .add(font, names(look, card).0, color, (0.0, spacing));
    if card == Card::ClaudeUsage {
        let (rows, wide) = usage_rows(look, out, (frame, inner), style);
        let head = Head {
            inner,
            middle,
            label,
            sub: None,
        };
        out.claude.dials.push(Dial {
            frame,
            head,
            rows,
            wide,
        });
    } else {
        let sub = out.texts.run(inner.right(), true, middle, bounds);
        out.texts.add(font, SUB, color, (0.0, spacing));
        out.claude.heads.push(Head {
            inner,
            middle,
            label,
            sub: Some(sub),
        });
        if look.look.theme == MonitorTheme::Fill {
            counts(look, out, (frame, inner));
        } else {
            digits(look, out, (frame, inner));
        }
    }
}

pub(super) fn fit(look: &Look, out: &mut Out, dot: Option<(i32, i32)>) {
    for head in &out.claude.heads {
        let label = out.texts.width(head.label);
        let sub = head
            .sub
            .map_or(0, |sub| out.texts.width(sub) + look.px(ITEMS));
        let room = head.inner.width - label - sub;
        let shift = dot.filter(|(size, after)| size + after <= room);
        if let Some(dot) = shift {
            put_dot(look, (&mut out.layer, &mut out.texts), head, dot);
        }
        if room < 0 {
            out.texts.hide(head.label);
            if let Some(sub) = head.sub {
                out.texts.hide(sub);
            }
        }
    }
    for dial in &out.claude.dials {
        let at = dial_at(look, dial.frame, dial.head.inner);
        let [first, second] = dial.rows;
        let stacked = [dial.head.label, first, second]
            .into_iter()
            .all(|run| run_clears(look, out, at, run, 0));
        let wide = run_clears(look, out, at, dial.wide, 0)
            || (!stacked && out.texts.width(dial.wide) <= dial.head.inner.width);
        if wide {
            out.texts.hide(first);
            out.texts.hide(second);
        } else {
            out.texts.hide(dial.wide);
        }
        let room = dial.head.inner.width - out.texts.width(dial.head.label);
        let dot = dot.filter(|(size, after)| size + after <= room);
        let shift = dot.map_or(0, |(size, after)| size + after);
        let dot = match clears(look, out, dial, at, shift) {
            true => dot,
            false => dot.filter(|_| !clears(look, out, dial, at, 0)),
        };
        if let Some(dot) = dot {
            put_dot(look, (&mut out.layer, &mut out.texts), &dial.head, dot);
        }
        if clears(look, out, dial, at, 0) {
            draw_dial(look, &mut out.layer, at);
        }
    }
    for counts in &out.claude.counts {
        let inner = counts.inner;
        let width = |run: usize| out.texts.width(run);
        let gap = look.px(SUB_GAP);
        let chosen = counts
            .sets
            .iter()
            .position(|set| 3 * width(set[0]) + width(set[2]) + gap <= inner.width)
            .unwrap_or(counts.sets.len() - 1);
        let set = counts.sets[chosen];
        let (slot, slash) = (width(set[0]), width(set[2]));
        let runs = &mut out.texts.runs;
        runs[set[1]].x = inner.x + slot;
        runs[set[2]].x = inner.x + slot;
        runs[set[3]].x = inner.x + 2 * slot + slash;
        runs[set[4]].x = inner.right();
        for (index, set) in counts.sets.iter().enumerate() {
            out.texts.hide(set[0]);
            if index != chosen {
                for &run in &set[1..] {
                    out.texts.hide(run);
                }
            }
        }
    }
}

pub(super) fn values(look: &Look, out: &mut Out, card: Card, style: Values) {
    let Values {
        value,
        unit,
        dim,
        marks: (before, after),
        ..
    } = style;
    let ink = look.colors.ink;
    if card == Card::ClaudeUsage {
        for (index, (name, share)) in WINDOWS.into_iter().zip(shares(look)).enumerate() {
            let gap = if index == 0 { 0.0 } else { before * look.scale };
            let color = share.map_or(look.colors.claude, |share| level_color(look, share));
            out.texts.add(value, name, color, (gap, 0.0));
            let gap = (after + TAG_GAP) * look.scale;
            out.texts.add(value, &percent(share), ink, (gap, 0.0));
        }
        return;
    }
    let [busy, sessions, sub] = counts_of(look);
    out.texts.add(value, &busy.text(), busy.color, (0.0, 0.0));
    out.texts.add(unit, "/", dim, (0.0, 0.0));
    out.texts
        .add(value, &sessions.text(), sessions.color, (0.0, 0.0));
    out.texts
        .add(value, &sub.text(), sub.color, (before * look.scale, 0.0));
    out.texts.add(unit, " sub", dim, (0.0, 0.0));
}

fn limits(look: &Look) -> [Option<MonitorLimit>; 2] {
    look.data.claude.map_or([None; 2], |claude| claude.limits)
}

fn shares(look: &Look) -> [Option<f32>; 2] {
    limits(look).map(|limit| limit.map(|limit| limit.used))
}

fn level_color(look: &Look, share: f32) -> Rgba {
    match look.level(share) {
        0 => look.colors.claude,
        level => look.colors.cpu[level],
    }
}

fn counts_of(look: &Look) -> [Count; 3] {
    let claude = look.data.claude;
    let led = look.look.theme == MonitorTheme::Led;
    let [_, warning, critical] = look.colors.cpu;
    let gray = look.shade(GRAY);
    let count = |value: Option<usize>, lit: Rgba| {
        let color = match value {
            Some(value) if value > MOST => critical,
            Some(_) => lit,
            None => gray,
        };
        let ghost = match color == gray {
            true => mixed(look.colors.shade, GRAY_GHOST, look.colors.sunken),
            false => mixed(color, GHOST, look.colors.sunken),
        };
        Count {
            value,
            color,
            ghost: led.then_some(ghost),
        }
    };
    let hot = |value: Option<usize>| count(value, if value == Some(0) { gray } else { warning });
    let sessions = match look.look.theme {
        MonitorTheme::Fill => look.colors.ink,
        MonitorTheme::Glow | MonitorTheme::Led => look.colors.claude,
    };
    [
        hot(claude.map(|claude| claude.busy)),
        count(claude.map(|claude| claude.sessions), sessions),
        hot(claude.map(|claude| claude.subagents)),
    ]
}

fn usage_rows(
    look: &Look,
    out: &mut Out,
    (frame, inner): (Frame, Frame),
    style: Style,
) -> ([usize; 2], usize) {
    let bounds = (inner.x, inner.right());
    let (tag, spacing) = style.tag;
    let windows = WINDOWS.into_iter().zip(shares(look));
    let mut rows = [0; 2];
    for (index, window) in windows.clone().enumerate() {
        let row = frame.rows(look.scale, ROWS[index]);
        rows[index] = out.texts.run(inner.x, false, (row.y, row.height), bounds);
        add_share(look, out, window, (tag, style.share), (0.0, spacing));
    }
    let row = frame.rows(look.scale, WIDE_ROW);
    let wide = out.texts.run(inner.x, false, (row.y, row.height), bounds);
    let (tag_px, share_px) = WIDE_FONTS;
    let fonts = (
        Font { px: tag_px, ..tag },
        Font {
            px: share_px,
            ..style.share
        },
    );
    let spacing = spacing * tag_px / tag.px;
    for (index, window) in windows.enumerate() {
        let gap = if index == 0 {
            0.0
        } else {
            WIDE_GAP * look.scale
        };
        add_share(look, out, window, fonts, (gap, spacing));
    }
    (rows, wide)
}

fn add_share(
    look: &Look,
    out: &mut Out,
    (name, share): (&str, Option<f32>),
    (tag, font): (Font, Font),
    (gap, spacing): (f64, f64),
) {
    let color = share.map_or(look.colors.claude, |share| level_color(look, share));
    out.texts.add(tag, name, color, (gap, spacing));
    let text = match share {
        Some(_) => format!("{}%", percent(share)),
        None => NONE.to_owned(),
    };
    out.texts
        .add(font, &text, look.colors.ink, (TAG_GAP * look.scale, 0.0));
}

fn put_dot(
    look: &Look,
    (layer, texts): (&mut Layer, &mut Texts),
    head: &Head,
    (size, after): (i32, i32),
) {
    let (x, middle) = (head.inner.x, head.middle);
    let y = middle.0 + (middle.1 - size) / 2;
    layer.rounded((x, y), (size, size), size / 2, look.colors.claude);
    texts.runs[head.label].x = x + size + after;
}

fn clears(look: &Look, out: &Out, dial: &Dial, at: (i32, i32), shift: i32) -> bool {
    let runs = [dial.head.label, dial.rows[0], dial.rows[1], dial.wide];
    runs.into_iter().all(|run| {
        let shift = if run == dial.head.label { shift } else { 0 };
        run_clears(look, out, at, run, shift)
    })
}

fn run_clears(look: &Look, out: &Out, (x, y): (i32, i32), run: usize, shift: i32) -> bool {
    let radius = f64::from(look.px(DIAL)) / 2.0;
    let middle = f64::from(y) + radius;
    let lift = f64::from(look.px(TEXT_HALF));
    let place = out.texts.runs[run].middle;
    let center = f64::from(place.0) + f64::from(place.1) / 2.0;
    let rise = ((middle - center).abs() - lift).max(0.0);
    let edge = match rise < radius {
        true => f64::from(x) + radius - (radius * radius - rise * rise).sqrt(),
        false => f64::INFINITY,
    };
    let end = out.texts.runs[run].x + shift + out.texts.width(run) + look.px(CLEAR);
    f64::from(end) <= edge
}

fn dial_at(look: &Look, frame: Frame, inner: Frame) -> (i32, i32) {
    (inner.right() - look.px(DIAL), frame.y + look.px(DIAL_TOP))
}

fn draw_dial(look: &Look, layer: &mut Layer, (x, y): (i32, i32)) {
    let size = look.px(DIAL);
    let small = look.px(INNER_DIAL);
    let thickness = look.px(DIAL_WIDTH);
    let inset = (size - small) / 2;
    let rings = [((x, y), size), ((x + inset, y + inset), small)];
    for ((at, size), limit) in rings.into_iter().zip(limits(look)) {
        let share = limit.map_or(0.0, |limit| limit.used.clamp(0.0, 1.0));
        arc(look, layer, (at, size, thickness), share);
        if let Some(limit) = limit {
            tick(
                look,
                layer,
                (at, size, thickness),
                limit.gone.clamp(0.0, 1.0),
            );
        }
    }
}

fn tick(look: &Look, layer: &mut Layer, (at, size, thickness): ((i32, i32), i32, i32), gone: f32) {
    let over = look.px(TICK_OVER).max(1);
    let middle = f64::from(size - thickness) / 2.0;
    let sweep = (f64::from(look.px(TICK)) / (2.0 * PI * middle.max(1.0))) as f32;
    let around = (at.0 - over, at.1 - over);
    let turns = (gone - sweep / 2.0, sweep);
    layer.ring(
        around,
        size + 2 * over,
        thickness + 2 * over,
        turns,
        look.colors.ink,
    );
}

fn arc(look: &Look, layer: &mut Layer, (at, size, thickness): ((i32, i32), i32, i32), share: f32) {
    let theme = look.look.theme;
    if theme == MonitorTheme::Led {
        let count = DIAL_SEGMENTS as f32;
        for index in 0..DIAL_SEGMENTS {
            let start = index as f32 / count;
            let middle = (index as f32 + 0.5) / count;
            let color = level_color(look, middle);
            let color = match middle < share {
                true => color,
                false => mixed(color, UNLIT, look.colors.sunken),
            };
            let turns = (start + DIAL_GAP, 1.0 / count - DIAL_GAP);
            layer.ring(at, size, thickness, turns, color);
        }
        return;
    }
    let glow = theme == MonitorTheme::Glow;
    let track = look.shade(if glow { GLOW_TRACK } else { FILL_TRACK });
    layer.ring(at, size, thickness, (0.0, 1.0), track);
    let [_, warning, critical] = look.colors.cpu;
    let parts = [
        (0.0, look.colors.claude),
        (look.look.warning, warning),
        (look.look.critical, critical),
    ];
    let parts = parts.into_iter().filter(|&(start, _)| start < share);
    if glow {
        let halo = look.px(HALO).max(1);
        let around = (at.0 - halo, at.1 - halo);
        for (start, color) in parts.clone() {
            let color = faded(color, HALO_ALPHA);
            let turns = (start, share - start);
            layer.ring(around, size + 2 * halo, thickness + 2 * halo, turns, color);
        }
    }
    for (start, color) in parts {
        let color = if glow { color } else { faded(color, FILL_PART) };
        layer.ring(at, size, thickness, (start, share - start), color);
    }
}

fn digit_size(look: &Look, room: i32) -> Size {
    let room = f64::from(room);
    let gap = f64::from(look.px(SUB_GAP));
    let needed = |size: Size| size.span("99/99") + gap + size.span("99");
    let sizes = DIGIT_SIZES.map(|size| Size::new(look, size, 1.0));
    if let Some(size) = sizes.into_iter().find(|&size| needed(size) <= room) {
        return size;
    }
    let smallest = DIGIT_SIZES[DIGIT_SIZES.len() - 1];
    let shrink = (room - gap).max(0.0) / (needed(sizes[sizes.len() - 1]) - gap);
    Size::new(look, smallest, shrink.clamp(0.0, 1.0))
}

fn digits(look: &Look, out: &mut Out, (frame, inner): (Frame, Frame)) {
    let [busy, sessions, sub] = counts_of(look);
    let size = digit_size(look, inner.width);
    let lower = (f64::from(look.px(DIGIT_HEIGHT)) - size.height) / 2.0;
    let y = (f64::from(frame.y + look.px(DIGITS_TOP)) + lower).round();
    let mut x = f64::from(inner.x);
    x = number(look, out, (x, y), size, busy) + size.gap;
    x = slash(out, (x, y), size, look.shade(SLASH_SHADE)) + size.gap;
    number(look, out, (x, y), size, sessions);
    let x = f64::from(inner.right()) - size.span("99");
    number(look, out, (x, y), size, sub);
}

fn number(look: &Look, out: &mut Out, (x, y): (f64, f64), size: Size, count: Count) -> f64 {
    let glow = look.look.theme == MonitorTheme::Glow;
    let halo = f64::from(look.px(HALO).max(1));
    let mut x = x;
    for ch in count.places().chars() {
        let lit = match ch.to_digit(10) {
            Some(digit) => SEGMENTS[digit as usize],
            None if ch == '-' => "g",
            None => "",
        };
        for (name, edges) in size.segments((x, y)) {
            if lit.contains(name) {
                if glow {
                    pill(out, edges, halo, faded(count.color, HALO_ALPHA));
                }
                pill(out, edges, 0.0, count.color);
            } else if let Some(ghost) = count.ghost {
                pill(out, edges, 0.0, ghost);
            }
        }
        x += size.width + size.gap;
    }
    x - size.gap
}

fn pill(out: &mut Out, [left, top, right, bottom]: [f64; 4], grow: f64, color: Rgba) {
    let (left, top) = ((left - grow).round() as i32, (top - grow).round() as i32);
    let (right, bottom) = (
        (right + grow).round() as i32,
        (bottom + grow).round() as i32,
    );
    let size = (right - left, bottom - top);
    if size.0 > 0 && size.1 > 0 {
        out.layer
            .rounded((left, top), size, size.0.min(size.1) / 2, color);
    }
}

fn slash(out: &mut Out, (x, y): (f64, f64), size: Size, color: Rgba) -> f64 {
    let top = y.round() as i32;
    let run = size.slash - size.thickness;
    let rows = size.height as i32;
    for row in 0..rows {
        let down = (f64::from(row) + 0.5) / size.height;
        let left = x + run * (1.0 - down);
        let right = left + size.thickness;
        let (inside, outside) = (left.ceil(), right.floor());
        let y = top + row;
        if outside > inside {
            let width = (outside - inside) as i32;
            out.layer.fill((inside as i32, y), (width, 1), color);
        }
        if inside > left {
            out.layer.fill(
                (left.floor() as i32, y),
                (1, 1),
                faded(color, inside - left),
            );
        }
        if right > outside {
            out.layer
                .fill((outside as i32, y), (1, 1), faded(color, right - outside));
        }
    }
    x + size.slash
}

fn counts(look: &Look, out: &mut Out, (frame, inner): (Frame, Frame)) {
    let [busy, sessions, sub] = counts_of(look);
    let row = frame.rows(look.scale, COUNTS);
    let middle = (row.y, row.height);
    let bounds = (inner.x, inner.right());
    let ink = look.colors.ink;
    let texts = [
        ("99".to_owned(), ink, false),
        (busy.text(), busy.color, true),
        ("/".to_owned(), look.shade(GRAY), false),
        (sessions.text(), sessions.color, true),
        (sub.text(), sub.color, true),
    ];
    let mut sets = Vec::new();
    for px in COUNT_SIZES {
        let font = Font {
            mono: false,
            px,
            style: FontStyle::Bold,
        };
        let mut set = [0; 5];
        for (run, (text, color, right)) in set.iter_mut().zip(&texts) {
            *run = out.texts.run(inner.x, *right, middle, bounds);
            out.texts.add(font, text, *color, (0.0, 0.0));
        }
        sets.push(set);
    }
    out.claude.counts.push(Counts { inner, sets });
}

#[cfg(test)]
mod tests {
    use rappel_vt::ColorScheme;

    use super::{
        super::{Data, Units},
        *,
    };
    use crate::{MonitorClaude, MonitorColors, MonitorLook, Theme};

    fn colors() -> MonitorColors {
        Theme::gnome(ColorScheme::Dark, None, false).monitor
    }

    fn look<'a>(colors: &'a MonitorColors, data: &'a Data, theme: MonitorTheme) -> Look<'a> {
        Look {
            scale: 1.0,
            column: false,
            look: MonitorLook {
                theme,
                ..MonitorLook::default()
            },
            colors,
            data,
            open: None,
        }
    }

    fn data(claude: Option<MonitorClaude>) -> Data {
        Data {
            claude,
            ..Data::default()
        }
    }

    fn limit(used: f32, gone: f32) -> Option<MonitorLimit> {
        Some(MonitorLimit { used, gone })
    }

    fn reading(busy: usize, sessions: usize, subagents: usize) -> MonitorClaude {
        MonitorClaude {
            sessions,
            busy,
            subagents,
            limits: [limit(0.42, 0.57), limit(0.93, 0.69)],
        }
    }

    // Exercises the two places of a count.
    // Simulates a count of one digit, one past 99 and no reading.
    #[test]
    fn keeps_two_places_for_a_count() {
        let count = |value| Count {
            value,
            color: Rgba::default(),
            ghost: None,
        };
        // In seven segments a count of one digit leaves its first place
        // blank, a count past 99 shows 99, and no reading shows dashes.
        assert_eq!(count(Some(5)).places(), " 5");
        assert_eq!(count(Some(140)).places(), "99");
        assert_eq!(count(None).places(), "--");
        // As text a count takes the places it needs.
        assert_eq!(count(Some(5)).text(), "5");
        assert_eq!(count(Some(140)).text(), "99");
        assert_eq!(count(None).text(), "-");
    }

    // Exercises the colors of the counts.
    // Simulates no busy session, 5 sessions and 140 subagents, then 2
    // busy sessions of 5 with 3 subagents, in each theme, and no reading.
    #[test]
    fn colors_the_counts_by_what_they_mean() {
        let colors = colors();
        let [_, warning, critical] = colors.cpu;
        let gray = faded(colors.shade, GRAY);
        let idle = data(Some(reading(0, 5, 140)));
        let busy = data(Some(reading(2, 5, 3)));
        let none = data(None);
        let counts = |data, theme| counts_of(&look(&colors, data, theme));
        // No busy session is gray, the sessions are indigo, and a count
        // past 99 is red.
        let [idle_busy, sessions, sub] = counts(&idle, MonitorTheme::Led);
        assert_eq!(
            [idle_busy.color, sessions.color, sub.color],
            [gray, colors.claude, critical]
        );
        // Led keeps the unlit segments faint, in the color of the count.
        let ghost = mixed(colors.claude, GHOST, colors.sunken);
        assert_eq!(sessions.ghost, Some(ghost));
        let ghost = mixed(colors.shade, GRAY_GHOST, colors.sunken);
        assert_eq!(idle_busy.ghost, Some(ghost));
        // Busy sessions and subagents are amber, and glow draws no
        // unlit segments.
        let [busy_now, sessions, sub] = counts(&busy, MonitorTheme::Glow);
        assert_eq!(
            [busy_now.color, sessions.color, sub.color],
            [warning, colors.claude, warning]
        );
        assert!(busy_now.ghost.is_none());
        // Fill writes the sessions in the ink, on a card tinted indigo.
        assert_eq!(counts(&busy, MonitorTheme::Fill)[1].color, colors.ink);
        // Without a reading every count is gray.
        let empty = counts(&none, MonitorTheme::Led).map(|count| (count.value, count.color));
        assert_eq!(empty, [(None, gray); 3]);
    }

    // Exercises the size of the seven-segment digits.
    // Simulates rooms that fit each size, and one too narrow for the
    // smallest.
    #[test]
    fn picks_the_largest_digits_that_fit() {
        let colors = colors();
        let data = Data::default();
        let look = look(&colors, &data, MonitorTheme::Led);
        let width = |room| digit_size(&look, room).width;
        // "99/99", a gap of 8 px and "99" take 108 px at the largest
        // size, 102, 90 and 84 px at the others.
        assert_eq!([width(200), width(108), width(107)], [13.0, 13.0, 12.0]);
        assert_eq!(
            [width(102), width(101), width(90), width(89)],
            [12.0, 11.0, 11.0, 10.0]
        );
        assert_eq!(width(84), 10.0);
        assert_eq!(digit_size(&look, 84).height, 26.0);
        // A narrower room shrinks the smallest digits whole, their
        // height and their strokes too.
        let shrunk = digit_size(&look, 80);
        let sizes = (shrunk.width, shrunk.height, shrunk.thickness);
        assert_eq!(sizes, (9.0, 25.0, 2.0));
        assert!(shrunk.span("99/99") + 8.0 + shrunk.span("99") <= 80.0);
    }

    // Exercises the slash between the busy sessions and the sessions.
    // Simulates a slash 7 px wide and 26 px tall with strokes of 3 px.
    #[test]
    fn draws_a_slash_with_smooth_edges() {
        let colors = colors();
        let data = Data::default();
        let look = look(&colors, &data, MonitorTheme::Led);
        let size = Size::new(&look, DIGIT_SIZES[0], 1.0);
        let mut out = Out::default();
        let white = Rgba::opaque(255, 255, 255);
        // The slash ends where its width does.
        assert_eq!(slash(&mut out, (10.0, 0.0), size, white), 17.0);
        // Each row covers 3 px in all, its edges in part.
        for row in 0..26 {
            let fills = out.layer.fills.iter().filter(|fill| fill.y == row);
            let cover: f64 = fills
                .map(|fill| f64::from(fill.width) * f64::from(fill.color.a) / 255.0)
                .sum();
            assert!((cover - 3.0).abs() < 0.02, "{row} {cover}");
        }
        // It leans right: the top row starts right of the bottom row.
        let start = |row| {
            let fills = out.layer.fills.iter().filter(|fill| fill.y == row);
            fills.map(|fill| fill.x).min().unwrap()
        };
        assert_eq!((start(0), start(25)), (13, 10));
    }

    // Exercises the line of a compact card.
    // Simulates a 5-hour limit at 42% and a weekly one at 93%, 2 busy
    // sessions of 5 with 3 subagents, then no reading.
    #[test]
    fn writes_the_values_of_a_compact_card() {
        let colors = colors();
        let [_, warning, critical] = colors.cpu;
        let font = Font {
            mono: false,
            px: 10.0,
            style: FontStyle::Regular,
        };
        let style = Values {
            value: font,
            unit: font,
            dim: colors.ink,
            units: Units::Brief,
            marks: (5.0, 1.0),
        };
        let line = |data: &Data, card| {
            let look = look(&colors, data, MonitorTheme::Led);
            let mut out = Out::default();
            out.texts.run(0, false, (0, 10), (0, 100));
            values(&look, &mut out, card, style);
            let texts = &out.texts;
            let pieces = texts.pieces.iter();
            pieces
                .map(|piece| (texts.text[piece.text.clone()].to_owned(), piece.color))
                .collect::<Vec<_>>()
        };
        let words = |line: &[(String, Rgba)]| {
            let words: Vec<_> = line.iter().map(|(word, _)| word.as_str()).collect();
            words.join("|")
        };
        let busy = data(Some(reading(2, 5, 3)));
        // Each limit follows its tag, which takes the color of the level.
        let usage = line(&busy, Card::ClaudeUsage);
        assert_eq!(words(&usage), "5H|42|7D|93");
        assert_eq!([usage[0].1, usage[2].1], [colors.claude, critical]);
        // The busy sessions come over all of them, then the subagents.
        let sessions = line(&busy, Card::ClaudeSessions);
        assert_eq!(words(&sessions), "2|/|5|3| sub");
        let counts = [sessions[0].1, sessions[2].1, sessions[3].1];
        assert_eq!(counts, [warning, colors.claude, warning]);
        // Without a reading the values are dashes.
        let none = data(None);
        assert_eq!(words(&line(&none, Card::ClaudeUsage)), "5H|-|7D|-");
        assert_eq!(words(&line(&none, Card::ClaudeSessions)), "-|/|-|-| sub");
    }
}
