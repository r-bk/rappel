use std::ops::Range;

use rappel_sysmon::Card;
use rappel_text::Error;

use super::{
    Font, Frame, ITEMS, Labels, Line, LoadStyle, Look, Out, Place, TopStyle, Units, Values,
    after_line, cards, claude, core_bars, faded, fit_labels, gib, load_text, memory_parts,
    memory_unit, mixed, names, pair, rank_hue, rate_in, ring, room, swap_share, top_frames,
    top_rows, top_share, used_parts, values,
};
use crate::{Clip, FontStyle, Fonts, GraphBase, GraphStyle, Rgba};

const GAP: f64 = 6.0;
const PADDING: f64 = 10.0;
const COMPACT_PADDING: f64 = 8.0;
const SIDE_PADDING: f64 = 8.0;
const RADIUS: f64 = 10.0;
const COMPACT_RADIUS: f64 = 6.0;
const EDGE: f64 = 1.5;
const TRACKING: f64 = 0.12;
const TINT: f64 = 0.12;
const CPU_TINT: f64 = 0.13;
const CRITICAL_TINT: f64 = 0.24;
const CRITICAL_EDGE: f64 = 0.75;
const SCRIM: f64 = 0.62;
const SCRIM_WIDTH: f64 = 0.6;
const SCRIM_STRIPS: i32 = 16;
const LABEL: Font = Font {
    mono: false,
    px: 9.5,
    style: FontStyle::Bold,
};
const BIG: Font = Font {
    mono: false,
    px: 22.0,
    style: FontStyle::Bold,
};
const BIG_UNIT: Font = Font {
    mono: false,
    px: 13.0,
    style: FontStyle::Bold,
};
const MID: Font = Font {
    mono: false,
    px: 13.5,
    style: FontStyle::Bold,
};
const MID_UNIT: Font = Font {
    mono: false,
    px: 10.5,
    style: FontStyle::Bold,
};
const SIDE: Font = Font {
    mono: false,
    px: 10.0,
    style: FontStyle::Bold,
};
const COMPACT_VALUE: Font = Font {
    mono: false,
    px: 12.5,
    style: FontStyle::Bold,
};
const ROW: Font = Font {
    mono: false,
    px: 10.5,
    style: FontStyle::Bold,
};
const LOAD_VALUE: Font = Font {
    mono: false,
    px: 10.5,
    style: FontStyle::Bold,
};
const ROWS: (f64, f64, f64) = (18.0, 10.0, 11.0);
const BAR: f32 = 0.75;
const TAG: Font = Font {
    mono: false,
    px: 9.0,
    style: FontStyle::Bold,
};
const SHARE: Font = Font {
    mono: false,
    px: 14.0,
    style: FontStyle::Bold,
};
const TAG_TRACKING: f64 = 0.08;

struct Plate {
    frame: Frame,
    clip: Clip,
    solid: Range<usize>,
}

struct Memory {
    labels: Labels,
    big: usize,
    side: [usize; 2],
}

pub(super) fn lay_out(
    look: &Look,
    panel: Frame,
    out: &mut Out,
    fonts: (&mut Fonts, &mut Fonts),
) -> Result<(), Error> {
    let compact = look.look.compact;
    let rows = if compact { (4.0, 24.0) } else { (6.0, 52.0) };
    let radius = look.px(if compact { COMPACT_RADIUS } else { RADIUS });
    let solid = out.shares(&[1.0, 1.0], 1.0);
    let mut labels = Vec::new();
    let mut memories = Vec::new();
    let mut lines = Vec::new();
    for (card, frame) in cards(look, panel, rows, GAP) {
        if frame.width <= 0 || frame.height <= 0 {
            continue;
        }
        out.cards.push((card, frame));
        let plate = Plate {
            frame,
            clip: Clip {
                x: frame.x,
                y: frame.y,
                width: frame.width as u32,
                height: frame.height as u32,
                radius: radius.max(0) as u32,
            },
            solid: solid.clone(),
        };
        ring(look, out, card, frame, radius);
        surface(look, out, card, &plate, radius);
        let cores = shapes(look, out, card, &plate);
        if !matches!(card, Card::Memory | Card::Top) && !claude::holds(card) {
            let height = if cores { look.px(41.0) } else { frame.height };
            scrim(look, out, &plate, height);
        }
        if compact {
            let padding = look.px(COMPACT_PADDING);
            let inner = frame.inset((padding, 0), (padding, 0));
            lines.push((compact_text(look, out, card, frame, inner), inner));
        } else {
            let padding = look.px(PADDING);
            let inner = frame.inset((padding, 0), (padding, 0));
            match card {
                Card::Memory => memories.push(memory_text(look, out, frame, inner)),
                Card::ClaudeUsage | Card::ClaudeSessions => {
                    let style = claude::Style {
                        head: frame.rows(look.scale, (5.0, 12.0)),
                        caption: (LABEL, look.shade(0.82), LABEL.px * TRACKING * look.scale),
                        tag: (TAG, TAG.px * TAG_TRACKING * look.scale),
                        share: SHARE,
                    };
                    claude::card(look, out, card, (frame, inner), style);
                }
                _ => labels.extend(text(look, out, card, frame, inner)),
            }
        }
    }
    out.texts.measure(fonts, look.scale)?;
    fit_labels(look, out, &labels);
    claude::fit(look, out, None);
    for memory in memories {
        fit_labels(look, out, std::slice::from_ref(&memory.labels));
        let side = memory
            .side
            .map(|run| out.texts.width(run))
            .into_iter()
            .max();
        let width = out.texts.width(memory.big) + look.px(ITEMS) + side.unwrap_or(0);
        if width > memory.labels.room {
            for run in memory.side {
                out.texts.hide(run);
            }
        }
    }
    for (line, inner) in lines {
        after_line(look, out, line, inner);
    }
    Ok(())
}

fn solid(out: &mut Out, plate: &Plate, frame: Frame, color: Rgba, (top, base): (f32, f32)) {
    if frame.width <= 0 || frame.height <= 0 {
        return;
    }
    let graph = out.graph(frame, plate.solid.clone(), GraphBase::Bottom);
    graph.colors = [color; 3];
    graph.style = GraphStyle::Area {
        span: 2,
        line: 0.0,
        glow: 0.0,
        fill_at_line: top,
        fill_at_base: base,
    };
    graph.clip = Some(plate.clip);
}

fn surface(look: &Look, out: &mut Out, card: Card, plate: &Plate, radius: i32) {
    let background = look.colors.background;
    let frame = plate.frame;
    let size = (frame.width, frame.height);
    match card {
        Card::Cpu => {
            let color = look.cpu_color();
            let critical = look.cpu_now().unwrap_or(0.0) >= look.look.critical;
            if critical {
                let edge = mixed(color, CRITICAL_EDGE, background);
                out.layer.rounded((frame.x, frame.y), size, radius, edge);
                let line = look.px(EDGE).max(1);
                let inner = frame.inset((line, line), (line, line));
                let tint = mixed(color, CRITICAL_TINT, background);
                let size = (inner.width, inner.height);
                out.layer
                    .rounded((inner.x, inner.y), size, radius - line, tint);
            } else {
                let tint = mixed(color, CPU_TINT, background);
                out.layer.rounded((frame.x, frame.y), size, radius, tint);
            }
        }
        Card::Memory | Card::Top | Card::ClaudeUsage | Card::ClaudeSessions => {
            let hue = match card {
                Card::Memory => look.colors.memory,
                Card::Top => rank_hue(look.colors, look.data.rank),
                _ => look.colors.claude,
            };
            let tint = mixed(hue, TINT, background);
            out.layer.rounded((frame.x, frame.y), size, radius, tint);
        }
        Card::Network | Card::Disk => {
            let (_, _, colors) = pair(look, card);
            let half = frame.height / 2;
            let upper = Frame {
                height: half,
                ..frame
            };
            let lower = Frame {
                y: frame.y + half,
                height: frame.height - half,
                ..frame
            };
            for (half, color) in [(upper, colors[0]), (lower, colors[1])] {
                let tint = mixed(color, TINT, background);
                solid(out, plate, half, tint, (1.0, 1.0));
            }
        }
    }
}

fn shapes(look: &Look, out: &mut Out, card: Card, plate: &Plate) -> bool {
    let compact = look.look.compact;
    let frame = plate.frame;
    let rows = |top: f64, height: f64| frame.rows(look.scale, (top, height));
    let (line, edge) = if compact { (1.5, 1.2) } else { (2.0, 1.6) };
    match card {
        Card::Cpu => {
            let cores = !compact && look.data.per_core && !look.data.cores.is_empty();
            if cores {
                cpu_graph(look, out, plate, rows(4.0, 37.0), line);
                let radius = plate.clip.radius as i32;
                let strip = rows(43.0, 5.0).inset((radius, 0), (radius, 0));
                let track = mixed(look.colors.sunken, 0.6, look.cpu_color());
                core_bars(look, out, strip, true, track);
            } else if compact {
                cpu_graph(look, out, plate, rows(2.0, 22.0), line);
            } else {
                cpu_graph(look, out, plate, rows(4.0, 48.0), line);
            }
            cores
        }
        Card::Memory => {
            let bars = if compact {
                (rows(0.0, 22.0), rows(22.0, 2.0))
            } else {
                (rows(0.0, 48.0), rows(48.0, 4.0))
            };
            memory_level(look, out, plate, bars);
            false
        }
        Card::Network | Card::Disk => {
            let halves = if compact {
                (rows(1.0, 11.0), rows(12.0, 11.0))
            } else {
                (rows(2.0, 24.0), rows(26.0, 24.0))
            };
            mirrored(look, out, card, plate, halves, edge);
            false
        }
        Card::Top if compact => false,
        Card::ClaudeUsage | Card::ClaudeSessions => false,
        Card::Top => {
            let hue = rank_hue(look.colors, look.data.rank);
            for (program, row) in look
                .data
                .top
                .iter()
                .zip(top_frames(look, frame, frame, ROWS))
            {
                let width = (top_share(look, program) * f64::from(row.width)).round() as i32;
                let bar = Frame { width, ..row };
                solid(out, plate, bar, hue, (BAR, BAR));
            }
            false
        }
    }
}

fn area(look: &Look, line: f64, (top, base): (f32, f32)) -> GraphStyle {
    GraphStyle::Area {
        span: look.data.span,
        line: (line * look.scale) as f32,
        glow: 0.0,
        fill_at_line: top,
        fill_at_base: base,
    }
}

fn cpu_graph(look: &Look, out: &mut Out, plate: &Plate, frame: Frame, line: f64) {
    let room = room(frame.height);
    let samples = out.shares(&look.data.cpu, room);
    let graph = out.graph(frame, samples, GraphBase::Bottom);
    graph.colors = look.colors.cpu;
    graph.levels = look.levels(room);
    graph.style = area(look, line, (0.75, 0.3));
    graph.clip = Some(plate.clip);
}

fn mirrored(
    look: &Look,
    out: &mut Out,
    card: Card,
    plate: &Plate,
    (upper, lower): (Frame, Frame),
    line: f64,
) {
    let (rates, _, colors) = pair(look, card);
    let style = area(look, line, (0.95, 0.35));
    let top = rates.top(style, upper.width);
    for (index, (frame, base)) in [(upper, GraphBase::Bottom), (lower, GraphBase::Top)]
        .into_iter()
        .enumerate()
    {
        let series = [&rates.upper, &rates.lower][index];
        let samples = out.rates(series, top, room(frame.height));
        let graph = out.graph(frame, samples, base);
        graph.colors = [colors[index]; 3];
        graph.style = style;
        graph.clip = Some(plate.clip);
    }
}

fn memory_level(look: &Look, out: &mut Out, plate: &Plate, (level, swap_bar): (Frame, Frame)) {
    let Some(memory) = look.data.memory else {
        return;
    };
    let violet = look.colors.memory;
    let (used, cache) = memory_parts(&memory);
    let at = |share: f64| level.x + (share * f64::from(level.width)).round() as i32;
    let parts = used_parts(look, used, violet);
    let mut x = level.x;
    for &(share, color) in &parts {
        let end = at(share);
        let part = Frame {
            x,
            width: end - x,
            ..level
        };
        solid(out, plate, part, color, (0.95, 0.5));
        x = x.max(end);
    }
    let cached = Frame {
        x,
        width: at(used + cache) - x,
        ..level
    };
    solid(out, plate, cached, violet, (0.24, 0.24));
    if x > level.x {
        let color = parts.last().map_or(violet, |part| part.1);
        let width = look.px(2.0).min(x - level.x);
        let edge = Frame {
            x: x - width,
            width,
            ..level
        };
        solid(
            out,
            plate,
            edge,
            mixed(look.colors.ink, 0.5, color),
            (1.0, 1.0),
        );
    }
    if let Some(swap) = swap_share(&memory) {
        let track = faded(look.colors.sunken, 0.6);
        solid(out, plate, swap_bar, track, (1.0, 1.0));
        let used = Frame {
            width: (swap * f64::from(swap_bar.width)).round() as i32,
            ..swap_bar
        };
        let color = mixed(look.colors.ink, 0.5, violet);
        solid(out, plate, used, color, (0.8, 0.8));
    }
}

fn scrim(look: &Look, out: &mut Out, plate: &Plate, height: i32) {
    let frame = plate.frame;
    let width = f64::from(frame.width) * SCRIM_WIDTH;
    let strips = f64::from(SCRIM_STRIPS);
    let edge = |index: i32| frame.x + (f64::from(index) * width / strips).round() as i32;
    for index in 0..SCRIM_STRIPS {
        let x = edge(index);
        let strip = Frame {
            x,
            width: edge(index + 1) - x,
            height,
            ..frame
        };
        let alpha = SCRIM * (1.0 - (f64::from(index) + 0.5) / strips);
        let color = faded(look.colors.sunken, alpha);
        solid(out, plate, strip, color, (1.0, 1.0));
    }
}

fn label(look: &Look, out: &mut Out, text: &str, (x, right): (i32, bool), place: Place) -> usize {
    let run = out.texts.run(x, right, place.0, place.1);
    let spacing = LABEL.px * TRACKING * look.scale;
    out.texts.add(LABEL, text, look.shade(0.82), (0.0, spacing));
    run
}

fn big(look: &Look, out: &mut Out, card: Card, x: i32, place: Place) -> usize {
    let run = out.texts.run(x, false, place.0, place.1);
    let style = Values {
        value: BIG,
        unit: BIG_UNIT,
        dim: look.shade(0.75),
        units: Units::Brief,
        marks: (0.0, 0.0),
    };
    values(look, out, card, style);
    run
}

fn text(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) -> Option<Labels> {
    let bounds = (inner.x, inner.right());
    let head = frame.rows(look.scale, (5.0, 12.0));
    let head = ((head.y, head.height), bounds);
    if card == Card::Top {
        let (long, short) = names(look, card);
        let long = label(look, out, long, (inner.x, false), head);
        let short = label(look, out, short, (inner.x, false), head);
        let value = out.texts.run(inner.right(), true, head.0, head.1);
        let style = TopStyle {
            name: ROW,
            value: ROW,
            count: look.shade(0.7),
        };
        let rows = top_frames(look, frame, inner, ROWS);
        top_rows(look, out, &rows, (bounds, inner.right()), style);
        return Some(Labels {
            long,
            short,
            value,
            load: None,
            room: inner.width,
            sub: None,
        });
    }
    if card == Card::Cpu {
        let long = label(look, out, names(look, card).0, (inner.x, false), head);
        let short = out.texts.run(inner.x, false, head.0, head.1);
        let value = out.texts.run(inner.right(), true, head.0, head.1);
        let row = frame.rows(look.scale, (17.0, 26.0));
        big(look, out, card, inner.x, ((row.y, row.height), bounds));
        let style = LoadStyle {
            label: Some((LABEL, look.shade(0.6), LABEL.px * TRACKING * look.scale)),
            value: LOAD_VALUE,
        };
        return Some(Labels {
            long,
            short,
            value,
            load: load_text(look, out, card, head, style),
            room: inner.width,
            sub: None,
        });
    }
    let first = rate_rows(look, out, card, frame, inner);
    let (long, short) = names(look, card);
    let long = label(look, out, long, (inner.right(), true), head);
    let short = label(look, out, short, (inner.right(), true), head);
    Some(Labels {
        long,
        short,
        value: first,
        load: None,
        room: inner.width,
        sub: None,
    })
}

fn rate_rows(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) -> usize {
    let (rates, marks, _) = pair(look, card);
    let now = rates.now();
    let ink = look.colors.ink;
    let dim = look.shade(0.75);
    let bounds = (inner.x, inner.right());
    let mut first = None;
    for (index, mark) in marks.into_iter().enumerate() {
        let row = frame.rows(look.scale, (4.0 + 25.0 * index as f64, 16.0));
        let run = out.texts.run(inner.x, false, (row.y, row.height), bounds);
        first.get_or_insert(run);
        out.texts.add(MID, mark, ink, (0.0, 0.0));
        let current = now.map(|now| if index == 0 { now.0 } else { now.1 });
        let (number, long, _) = rate_in(current, rates.unit);
        out.texts.add(MID, &number, ink, (3.0 * look.scale, 0.0));
        if !long.is_empty() {
            out.texts
                .add(MID_UNIT, &format!(" {long}/s"), dim, (0.0, 0.0));
        }
    }
    first.unwrap_or_default()
}

fn memory_text(look: &Look, out: &mut Out, frame: Frame, inner: Frame) -> Memory {
    let bounds = (inner.x, inner.right());
    let head = frame.rows(look.scale, (5.0, 12.0));
    let head = ((head.y, head.height), bounds);
    let (long, short) = names(look, Card::Memory);
    let long = label(look, out, long, (inner.x, false), head);
    let short = label(look, out, short, (inner.x, false), head);
    let row = frame.rows(look.scale, (17.0, 26.0));
    let big = big(
        look,
        out,
        Card::Memory,
        inner.x,
        ((row.y, row.height), bounds),
    );
    let right = frame.right() - look.px(SIDE_PADDING);
    let bounds = (inner.x, right);
    let dim = look.shade(0.85);
    let mut lines: [Option<String>; 3] = Default::default();
    if let Some(memory) = look.data.memory {
        let unit = memory_unit(&memory);
        let suffix = super::SHORT_UNITS[unit];
        lines[0] = Some(format!("of {}{suffix}", gib(memory.total, unit)));
        lines[1] = Some(format!("avail {}{suffix}", gib(memory.available, unit)));
        if memory.swap_total > 0 {
            lines[2] = Some(format!(
                "swap {}/{}{suffix}",
                gib(memory.swap_used, unit),
                gib(memory.swap_total, unit)
            ));
        }
    }
    let mut runs = [0; 3];
    for (index, (run, text)) in runs.iter_mut().zip(&lines).enumerate() {
        let row = frame.rows(look.scale, (5.0 + 13.0 * index as f64, 13.0));
        *run = out.texts.run(right, true, (row.y, row.height), bounds);
        if let Some(text) = text {
            out.texts.add(SIDE, text, dim, (0.0, 0.0));
        }
    }
    Memory {
        labels: Labels {
            long,
            short,
            value: runs[0],
            load: None,
            room: right - inner.x,
            sub: None,
        },
        big,
        side: [runs[1], runs[2]],
    }
}

fn compact_text(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) -> Line {
    let place = ((frame.y, frame.height), (inner.x, inner.right()));
    let label = label(look, out, names(look, card).1, (inner.x, false), place);
    let value = out.texts.run(inner.x, false, place.0, place.1);
    let style = Values {
        value: COMPACT_VALUE,
        unit: COMPACT_VALUE,
        dim: look.colors.ink,
        units: Units::Brief,
        marks: (4.0, 1.0),
    };
    values(look, out, card, style);
    let style = LoadStyle {
        label: None,
        value: LOAD_VALUE,
    };
    let load = load_text(look, out, card, place, style);
    Line {
        label,
        value,
        load,
        spare: claude::holds(card),
    }
}
