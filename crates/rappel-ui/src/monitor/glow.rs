use rappel_sysmon::Card;
use rappel_text::Error;

use super::{
    Font, Frame, Labels, Line, LoadStyle, Look, Out, TopStyle, Units, Values, after_line, cards,
    claude, core_bars, fit_labels, load_text, memory_parts, memory_text, mixed, names, pair,
    rank_hue, ring, room, swap_share, top_frames, top_rows, top_share, used_parts, values,
};
use crate::{FontStyle, Fonts, GraphBase, GraphStyle, Rgba};

const GAP: f64 = 8.0;
const PADDING: f64 = 9.0;
const COMPACT_PADDING: f64 = 8.0;
const RADIUS: f64 = 10.0;
const COMPACT_RADIUS: f64 = 7.0;
const DOT: f64 = 6.0;
const AFTER_DOT: f64 = 6.0;
const TRACKING: f64 = 0.08;
const SURFACE: f64 = 0.04;
const BORDER: f64 = 0.28;
pub(super) const STRONG_BORDER: f64 = 0.62;
const LABEL: Font = Font {
    mono: false,
    px: 10.5,
    style: FontStyle::Bold,
};
const VALUE: Font = Font {
    mono: false,
    px: 15.0,
    style: FontStyle::Bold,
};
const COMPACT_VALUE: Font = Font {
    mono: false,
    px: 13.0,
    style: FontStyle::Bold,
};
const UNIT: Font = Font {
    mono: false,
    px: 11.0,
    style: FontStyle::Regular,
};
const SUB: Font = Font {
    mono: false,
    px: 10.5,
    style: FontStyle::Regular,
};
const LOAD_VALUE: Font = Font {
    mono: false,
    px: 12.0,
    style: FontStyle::Bold,
};
const ROW: Font = Font {
    mono: false,
    px: 10.0,
    style: FontStyle::Regular,
};
const ROW_VALUE: Font = Font {
    mono: false,
    px: 10.0,
    style: FontStyle::Bold,
};
const ROWS: (f64, f64, f64) = (17.0, 10.0, 11.0);
const ROW_PADDING: f64 = 3.0;
const BAR: f64 = 0.4;
const BAR_RADIUS: f64 = 2.0;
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

pub(super) fn lay_out(
    look: &Look,
    panel: Frame,
    out: &mut Out,
    fonts: (&mut Fonts, &mut Fonts),
) -> Result<(), Error> {
    let compact = look.look.compact;
    let rows = if compact { (4.0, 24.0) } else { (6.0, 52.0) };
    let mut labels = Vec::new();
    let mut lines = Vec::new();
    for (card, frame) in cards(look, panel, rows, GAP) {
        if frame.width <= 0 || frame.height <= 0 {
            continue;
        }
        out.cards.push((card, frame));
        let radius = look.px(if compact { COMPACT_RADIUS } else { RADIUS });
        ring(look, out, card, frame, radius);
        let inner = surface(look, out, card, frame);
        if compact {
            lines.push(compact_text(look, out, card, frame, inner));
        } else if claude::holds(card) {
            let style = claude::Style {
                head: frame.rows(look.scale, (4.0, 16.0)),
                caption: (LABEL, look.shade(0.6), LABEL.px * TRACKING * look.scale),
                tag: (TAG, TAG.px * TRACKING * look.scale),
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
    let dot = (look.px(DOT).max(2), look.px(AFTER_DOT));
    claude::fit(look, out, Some(dot));
    for (card, frame, inner, line) in lines {
        let rest = after_line(look, out, line, inner);
        if rest.width > 0 {
            compact_shapes(look, out, card, frame, rest);
        }
    }
    Ok(())
}

fn accent(look: &Look, card: Card) -> Rgba {
    match card {
        Card::Cpu => look.cpu_color(),
        Card::Memory => look.colors.memory,
        Card::Network => look.colors.received,
        Card::Disk => look.colors.read,
        Card::Top => rank_hue(look.colors, look.data.rank),
        Card::ClaudeUsage | Card::ClaudeSessions => look.colors.claude,
    }
}

fn card_surface(look: &Look) -> Rgba {
    mixed(look.colors.shade, SURFACE, look.colors.background)
}

fn surface(look: &Look, out: &mut Out, card: Card, frame: Frame) -> Frame {
    let compact = look.look.compact;
    let strong = card == Card::Cpu && look.cpu_now().is_some_and(|cpu| cpu >= look.look.critical);
    let border = mixed(
        accent(look, card),
        if strong { STRONG_BORDER } else { BORDER },
        look.colors.background,
    );
    let radius = look.px(if compact { COMPACT_RADIUS } else { RADIUS });
    let line = look.px(1.0).max(1);
    let size = (frame.width, frame.height);
    out.layer.rounded((frame.x, frame.y), size, radius, border);
    out.layer.rounded(
        (frame.x + line, frame.y + line),
        (frame.width - 2 * line, frame.height - 2 * line),
        radius - line,
        card_surface(look),
    );
    let padding = look.px(if compact { COMPACT_PADDING } else { PADDING });
    frame.inset((padding, 0), (padding, 0))
}

fn dot(look: &Look, out: &mut Out, card: Card, (x, middle): (i32, (i32, i32))) -> i32 {
    if !matches!(card, Card::Cpu | Card::Memory | Card::Top) {
        return x;
    }
    let size = look.px(DOT).max(2);
    let y = middle.0 + (middle.1 - size) / 2;
    out.layer
        .rounded((x, y), (size, size), size / 2, accent(look, card));
    x + size + look.px(AFTER_DOT)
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
    out.texts.add(LABEL, text, look.shade(0.6), (0.0, spacing));
    run
}

fn style(look: &Look, value: Font, units: Units) -> Values {
    Values {
        value,
        unit: UNIT,
        dim: look.shade(0.62),
        units,
        marks: (8.0, 2.0),
    }
}

fn text(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) -> Labels {
    let head = frame.rows(look.scale, (4.0, 16.0));
    let middle = (head.y, head.height);
    let bounds = (inner.x, inner.right());
    let x = dot(look, out, card, (inner.x, middle));
    let (long, short) = names(look, card);
    let long = label(look, out, long, x, (middle, bounds));
    let short = label(look, out, short, x, (middle, bounds));
    let value = out.texts.run(inner.right(), true, middle, bounds);
    if card == Card::Top {
        let rows = top_frames(look, frame, inner, ROWS);
        let padding = look.px(ROW_PADDING);
        let names = (inner.x + padding, inner.right() - padding);
        let style = TopStyle {
            name: ROW,
            value: ROW_VALUE,
            count: look.shade(0.5),
        };
        top_rows(look, out, &rows, (names, names.1), style);
    } else {
        values(look, out, card, style(look, VALUE, Units::Long));
    }
    let mut sub = None;
    if card == Card::Memory {
        let row = frame.rows(look.scale, (37.0, 12.0));
        sub = memory_text(look, out, (row, bounds), (SUB, look.shade(0.55)));
    }
    let style = LoadStyle {
        label: Some((LABEL, look.shade(0.4), LABEL.px * TRACKING * look.scale)),
        value: LOAD_VALUE,
    };
    let load = load_text(look, out, card, (middle, bounds), style);
    Labels {
        long,
        short,
        value,
        load,
        room: inner.right() - x,
        sub,
    }
}

fn shapes(look: &Look, out: &mut Out, card: Card, frame: Frame, inner: Frame) {
    let scale = look.scale;
    let graph = |top: f64, height: f64| {
        let rows = frame.rows(scale, (top, height));
        Frame {
            x: inner.x,
            width: inner.width,
            ..rows
        }
    };
    match card {
        Card::Cpu => {
            let cores = look.data.per_core && !look.data.cores.is_empty();
            let area = graph(22.0, if cores { 19.0 } else { 26.0 });
            cpu_graph(look, out, area, (1.8, 5.0));
            if cores {
                core_bars(look, out, graph(43.0, 5.0), false, look.shade(0.06));
            }
        }
        Card::Memory => memory_bars(look, out, (graph(22.0, 7.0), graph(31.0, 4.0))),
        Card::Network | Card::Disk => {
            let line = look.px(1.0).max(1);
            let upper = graph(22.0, 13.0);
            let lower = graph(35.0, 13.0);
            out.layer
                .fill((inner.x, lower.y), (inner.width, line), look.shade(0.14));
            mirrored(look, out, card, (upper, lower), (1.8, 4.0));
        }
        Card::Top => top_bars(look, out, top_frames(look, frame, inner, ROWS)),
        Card::ClaudeUsage | Card::ClaudeSessions => {}
    }
}

fn top_bars(look: &Look, out: &mut Out, rows: Vec<Frame>) {
    let color = mixed(accent(look, Card::Top), BAR, card_surface(look));
    for (program, row) in look.data.top.iter().zip(rows) {
        let width = (top_share(look, program) * f64::from(row.width)).round() as i32;
        if width > 0 {
            let radius = look.px(BAR_RADIUS);
            out.layer
                .rounded((row.x, row.y), (width, row.height), radius, color);
        }
    }
}

fn compact_text(
    look: &Look,
    out: &mut Out,
    card: Card,
    frame: Frame,
    inner: Frame,
) -> (Card, Frame, Frame, Line) {
    let middle = (frame.y, frame.height);
    let bounds = (inner.x, inner.right());
    let x = dot(look, out, card, (inner.x, middle));
    let label = label(look, out, names(look, card).1, x, (middle, bounds));
    let value = out.texts.run(x, false, middle, bounds);
    values(look, out, card, style(look, COMPACT_VALUE, Units::Brief));
    let style = LoadStyle {
        label: None,
        value: LOAD_VALUE,
    };
    let load = load_text(look, out, card, (middle, bounds), style);
    let line = Line {
        label,
        value,
        load,
        spare: claude::holds(card),
    };
    (card, frame, inner, line)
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
        Card::Cpu => cpu_graph(look, out, graph(4.0, 16.0), (1.4, 3.0)),
        Card::Memory => memory_bars(look, out, (graph(7.0, 5.0), graph(14.0, 2.0))),
        Card::Network | Card::Disk => {
            mirrored(
                look,
                out,
                card,
                (graph(4.0, 8.0), graph(12.0, 8.0)),
                (1.4, 3.0),
            );
        }
        Card::Top | Card::ClaudeUsage | Card::ClaudeSessions => {}
    }
}

fn area(look: &Look, (line, glow): (f64, f64)) -> GraphStyle {
    GraphStyle::Area {
        span: look.data.span,
        line: (line * look.scale) as f32,
        glow: (glow * look.scale) as f32,
        fill_at_line: 0.5,
        fill_at_base: 0.06,
    }
}

fn cpu_graph(look: &Look, out: &mut Out, frame: Frame, widths: (f64, f64)) {
    let room = room(frame.height);
    let samples = out.shares(&look.data.cpu, room);
    let graph = out.graph(frame, samples, GraphBase::Bottom);
    graph.colors = look.colors.cpu;
    graph.levels = look.levels(room);
    graph.style = area(look, widths);
}

fn mirrored(
    look: &Look,
    out: &mut Out,
    card: Card,
    (upper, lower): (Frame, Frame),
    widths: (f64, f64),
) {
    let (rates, _, colors) = pair(look, card);
    let style = area(look, widths);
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
    }
}

fn memory_bars(look: &Look, out: &mut Out, (used_bar, swap_bar): (Frame, Frame)) {
    let surface = card_surface(look);
    let track = mixed(look.colors.shade, 0.08, surface);
    let violet = look.colors.memory;
    let radius = |frame: Frame| (frame.height / 2).min(look.px(4.0));
    let memory = look.data.memory;
    let mut parts = Vec::new();
    if let Some(memory) = memory {
        let (used, cache) = memory_parts(&memory);
        parts = used_parts(look, used, violet);
        parts.push((used + cache, mixed(violet, 0.3, track)));
    }
    out.bar(used_bar, &parts, (track, surface), radius(used_bar));
    if let Some(swap) = memory.as_ref().and_then(swap_share) {
        let parts = [(swap, mixed(violet, 0.65, track))];
        out.bar(swap_bar, &parts, (track, surface), radius(swap_bar));
    }
}
