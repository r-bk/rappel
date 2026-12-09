use rappel_sysmon::Card;
use rappel_text::Error;

use super::{
    Font, Frame, Labels, Line, LoadStyle, Look, Out, SEGMENTS, TopStyle, Units, Values, after_line,
    cards, claude, core_bars, fit_labels, load_text, memory_parts, memory_text, mixed, names, pair,
    rank_hue, ring, segments, swap_share, top_frames, top_rows, top_share, values,
};
use crate::{FontStyle, Fonts, GraphBase, GraphStyle, Rgba};

const GAP: f64 = 8.0;
const PADDING: f64 = 8.0;
const RADIUS: f64 = 6.0;
const COMPACT_RADIUS: f64 = 5.0;
const TRACKING: f64 = 0.12;
const CELL: (f64, f64) = (4.0, 2.0);
const COMPACT_CELL: (f64, f64) = (3.0, 1.0);
const UNLIT: f32 = 0.12;
const LABEL: Font = Font {
    mono: false,
    px: 10.0,
    style: FontStyle::Bold,
};
const VALUE: Font = Font {
    mono: true,
    px: 17.0,
    style: FontStyle::Bold,
};
const COMPACT_VALUE: Font = Font {
    mono: true,
    px: 14.0,
    style: FontStyle::Bold,
};
const UNIT: Font = Font {
    mono: true,
    px: 12.0,
    style: FontStyle::Regular,
};
const SUB: Font = Font {
    mono: true,
    px: 11.5,
    style: FontStyle::Regular,
};
const LOAD_VALUE: Font = Font {
    mono: true,
    px: 12.0,
    style: FontStyle::Bold,
};
const ROW: Font = Font {
    mono: true,
    px: 11.0,
    style: FontStyle::Regular,
};
const ROW_VALUE: Font = Font {
    mono: true,
    px: 11.0,
    style: FontStyle::Bold,
};
const ROWS: (f64, f64, f64) = (17.0, 10.0, 11.0);
const TOP_BAR: (f64, f64) = (54.0, 6.0);
const TOP_VALUE: f64 = 36.0;
const TOP_GAP: f64 = 6.0;
const TOP_SEGMENTS: usize = 10;
const TAG: Font = Font {
    mono: true,
    px: 9.0,
    style: FontStyle::Bold,
};
const SHARE: Font = Font {
    mono: true,
    px: 14.0,
    style: FontStyle::Bold,
};

pub(super) fn lay_out(
    look: &Look,
    panel: Frame,
    out: &mut Out,
    fonts: (&mut Fonts, &mut Fonts),
) -> Result<(), Error> {
    let compact = look.look.compact;
    let rows = if compact { (4.0, 24.0) } else { (6.0, 52.0) };
    let radius = look.px(if compact { COMPACT_RADIUS } else { RADIUS });
    let padding = look.px(PADDING);
    let mut labels = Vec::new();
    let mut lines = Vec::new();
    for (card, frame) in cards(look, panel, rows, GAP) {
        if frame.width <= 0 || frame.height <= 0 {
            continue;
        }
        out.cards.push((card, frame));
        let size = (frame.width, frame.height);
        ring(look, out, card, frame, radius);
        out.layer
            .rounded((frame.x, frame.y), size, radius, look.colors.sunken);
        let inner = frame.inset((padding, 0), (padding, 0));
        if compact {
            let line = compact_text(look, out, card, frame, inner);
            lines.push((card, frame, inner, line));
        } else if claude::holds(card) {
            let style = claude::Style {
                head: frame.rows(look.scale, (4.0, 16.0)),
                caption: (LABEL, look.shade(0.5), LABEL.px * TRACKING * look.scale),
                tag: (TAG, 0.0),
                share: SHARE,
            };
            claude::card(look, out, card, (frame, inner), style);
        } else {
            labels.push(text(look, out, card, frame, inner));
            shapes(look, out, card, frame, inner);
        }
    }
    out.texts.measure(fonts, look.scale)?;
    fit_labels(look, out, &labels);
    claude::fit(look, out, None);
    for (card, frame, inner, line) in lines {
        let rest = after_line(look, out, line, inner);
        if rest.width > 0 {
            compact_shapes(look, out, card, frame, rest);
        }
    }
    Ok(())
}

fn unlit(look: &Look) -> Rgba {
    mixed(look.colors.shade, 0.06, look.colors.sunken)
}

fn style(look: &Look, value: Font, units: Units, marks: (f64, f64)) -> Values {
    Values {
        value,
        unit: UNIT,
        dim: look.shade(0.6),
        units,
        marks,
    }
}

fn label(
    look: &Look,
    out: &mut Out,
    text: &str,
    x: i32,
    (middle, bounds): ((i32, i32), (i32, i32)),
) -> usize {
    let run = out.texts.run(x, false, middle, bounds);
    let spacing = LABEL.px * TRACKING * look.scale;
    out.texts.add(LABEL, text, look.shade(0.5), (0.0, spacing));
    run
}

fn text(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) -> Labels {
    let head = frame.rows(look.scale, (4.0, 16.0));
    let middle = (head.y, head.height);
    let bounds = (inner.x, inner.right());
    let (long, short) = names(look, card);
    let long = label(look, out, long, inner.x, (middle, bounds));
    let short = label(look, out, short, inner.x, (middle, bounds));
    let value = out.texts.run(inner.right(), true, middle, bounds);
    if card == Card::Top {
        let rows = top_frames(look, frame, inner, ROWS);
        let end = top_bar_x(look, inner).map_or(inner.right(), |x| x - look.px(TOP_GAP));
        let names = (inner.x, end);
        let style = TopStyle {
            name: ROW,
            value: ROW_VALUE,
            count: look.shade(0.5),
        };
        top_rows(look, out, &rows, (names, inner.right()), style);
    } else {
        values(
            look,
            out,
            card,
            style(look, VALUE, Units::Short, (8.0, 2.0)),
        );
    }
    let mut sub = None;
    if card == Card::Memory {
        let row = frame.rows(look.scale, (38.0, 12.0));
        sub = memory_text(look, out, (row, bounds), (SUB, look.shade(0.55)));
    }
    let style = LoadStyle {
        label: Some((LABEL, look.shade(0.36), LABEL.px * TRACKING * look.scale)),
        value: LOAD_VALUE,
    };
    let load = load_text(look, out, card, (middle, bounds), style);
    Labels {
        long,
        short,
        value,
        load,
        room: inner.width,
        sub,
    }
}

fn shapes(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) {
    let graph = |top: f64, height: f64| {
        let rows = frame.rows(look.scale, (top, height));
        Frame {
            x: inner.x,
            width: inner.width,
            ..rows
        }
    };
    match card {
        Card::Cpu => {
            let cores = look.data.per_core && !look.data.cores.is_empty();
            let area = graph(22.0, if cores { 20.0 } else { 26.0 });
            cpu_cells(look, out, area, CELL);
            if cores {
                core_bars(look, out, graph(44.0, 4.0), true, unlit(look));
            }
        }
        Card::Memory => memory_segments(look, out, (graph(22.0, 8.0), graph(32.0, 4.0))),
        Card::Network | Card::Disk => {
            let halves = (graph(22.0, 12.0), graph(36.0, 12.0));
            mirrored(look, out, card, halves, CELL);
        }
        Card::Top => top_segments(look, out, frame, inner),
        Card::ClaudeUsage | Card::ClaudeSessions => {}
    }
}

fn top_bar_x(look: &Look, inner: Frame) -> Option<i32> {
    let width = look.px(TOP_BAR.0);
    let x = inner.right() - look.px(TOP_VALUE) - look.px(TOP_GAP) - width;
    (x - look.px(TOP_GAP) - inner.x >= width).then_some(x)
}

fn top_segments(look: &Look, out: &mut Out, frame: Frame, inner: Frame) {
    let Some(x) = top_bar_x(look, inner) else {
        return;
    };
    let hue = rank_hue(look.colors, look.data.rank);
    let unlit = unlit(look);
    let (top, height, step) = ROWS;
    let (width, tall) = TOP_BAR;
    let count = TOP_SEGMENTS as f64;
    for (index, program) in look.data.top.iter().enumerate() {
        let middle = top + step * index as f64 + (height - tall) / 2.0;
        let bar = Frame {
            x,
            width: look.px(width),
            ..frame.rows(look.scale, (middle, tall))
        };
        let lit = (top_share(look, program) * count).round() as usize;
        let gap = look.px(1.0).max(1);
        segments(out, bar, (TOP_SEGMENTS, gap), |segment| {
            if segment < lit { hue } else { unlit }
        });
    }
}

fn compact_text(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) -> Line {
    let middle = (frame.y, frame.height);
    let bounds = (inner.x, inner.right());
    let label = label(look, out, names(look, card).1, inner.x, (middle, bounds));
    let value = out.texts.run(inner.x, false, middle, bounds);
    let style = style(look, COMPACT_VALUE, Units::Brief, (5.0, 1.0));
    values(look, out, card, style);
    let style = LoadStyle {
        label: None,
        value: LOAD_VALUE,
    };
    let load = load_text(look, out, card, (middle, bounds), style);
    Line {
        label,
        value,
        load,
        spare: claude::holds(card),
    }
}

fn compact_shapes(look: &Look, out: &mut Out, card: Card, frame: Frame, rest: Frame) {
    let graph = |top: f64, height: f64| {
        let rows = frame.rows(look.scale, (top, height));
        Frame {
            x: rest.x,
            width: rest.width,
            ..rows
        }
    };
    match card {
        Card::Cpu => cpu_cells(look, out, graph(4.0, 16.0), COMPACT_CELL),
        Card::Memory => memory_segments(look, out, (graph(6.0, 6.0), graph(14.0, 3.0))),
        Card::Network | Card::Disk => {
            let halves = (graph(4.0, 7.0), graph(13.0, 7.0));
            mirrored(look, out, card, halves, COMPACT_CELL);
        }
        Card::Top | Card::ClaudeUsage | Card::ClaudeSessions => {}
    }
}

fn cells(look: &Look, (width, height): (f64, f64), lit_above_zero: bool) -> GraphStyle {
    GraphStyle::Cells {
        cell_width: look.px(width).max(1) as u32,
        cell_height: look.px(height).max(1) as u32,
        gap: look.px(1.0).max(1) as u32,
        unlit: UNLIT,
        lit_above_zero,
    }
}

fn cpu_cells(look: &Look, out: &mut Out, frame: Frame, cell: (f64, f64)) {
    let samples = out.shares(&look.data.cpu, 1.0);
    let graph = out.graph(frame, samples, GraphBase::Bottom);
    graph.colors = look.colors.cpu;
    graph.levels = look.levels(1.0);
    graph.style = cells(look, cell, false);
}

fn mirrored(
    look: &Look,
    out: &mut Out,
    card: Card,
    (upper, lower): (Frame, Frame),
    cell: (f64, f64),
) {
    let (rates, _, colors) = pair(look, card);
    let style = cells(look, cell, true);
    let top = rates.top(style, upper.width);
    for (index, (frame, base)) in [(upper, GraphBase::Bottom), (lower, GraphBase::Top)]
        .into_iter()
        .enumerate()
    {
        let series = [&rates.upper, &rates.lower][index];
        let samples = out.rates(series, top, 1.0);
        let graph = out.graph(frame, samples, base);
        graph.colors = [colors[index]; 3];
        graph.style = style;
    }
}

fn memory_segments(look: &Look, out: &mut Out, (used_bar, swap_bar): (Frame, Frame)) {
    let violet = look.colors.memory;
    let surface = look.colors.sunken;
    let unlit = unlit(look);
    let count = SEGMENTS as f64;
    let memory = look.data.memory;
    let (used, cache) = memory.as_ref().map_or((0.0, 0.0), memory_parts);
    let lit = (used * count).round() as usize;
    let cached = ((used + cache) * count).round() as usize;
    let cache = mixed(violet, 0.3, surface);
    let gap = look.px(2.0);
    segments(out, used_bar, (SEGMENTS, gap), |index| {
        let middle = ((index as f64 + 0.5) / count) as f32;
        match look.level(middle) {
            _ if index >= cached => unlit,
            _ if index >= lit => cache,
            0 => violet,
            level => look.colors.cpu[level],
        }
    });
    if let Some(swap) = memory.as_ref().and_then(swap_share) {
        let lit = (swap * count).round() as usize;
        let color = mixed(violet, 0.65, surface);
        segments(out, swap_bar, (SEGMENTS, gap), |index| {
            if index < lit { color } else { unlit }
        });
    }
}
