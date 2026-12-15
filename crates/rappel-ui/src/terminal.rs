use std::{
    collections::HashMap,
    f64::consts::PI,
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use rappel_text::{CellMetrics, Error, Joins, Strokes};
use rappel_vt::{Attrs, Cell, CellWidth, CursorShape, Snapshot, SnapshotRow, Style, Underline};

use crate::{
    Area, Decoration, FontStyle, Fonts, Glyph, Image, ImageLayer, LineStyle, Palette, Placed, Rect,
    Rgba, Row, Scene, Terminal, Theme, mirror, theme::over,
};

const FAINT_ALPHA: u8 = 128;
const UNDER_BACKGROUNDS: i32 = i32::MIN / 2;

static KEYS: AtomicU64 = AtomicU64::new(0);

pub struct TerminalView {
    key: u64,
    theme: Theme,
    focused: bool,
    cursor_shown: bool,
    labels: Vec<Label>,
    scale: Option<f64>,
    layout: Layout,
    text: String,
    placed: Vec<Placed>,
}

#[derive(Default)]
struct Layout {
    background: Rgba,
    offset: u32,
    rows: Vec<RowLayout>,
    images: Vec<Image>,
    cursor: Vec<Rect>,
    kept: HashMap<u64, RowLayout>,
    spare: Vec<RowLayout>,
    context: Option<Context>,
    block: Option<(u64, Range<usize>)>,
    focused: Option<bool>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Context {
    fonts: u64,
    cell: CellMetrics,
    strokes: Strokes,
    reverse_video: bool,
    left: i32,
}

#[derive(Default)]
struct RowLayout {
    id: u64,
    top: i32,
    damaged: bool,
    backgrounds: Vec<Rect>,
    texts: Vec<Text>,
    glyphs: Vec<Glyph>,
    decorations: Vec<Decoration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Text {
    col: usize,
    x: i32,
    baseline: i32,
    style: FontStyle,
    color: Rgba,
    mirror: Option<char>,
    label: Option<char>,
    joins: Joins,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub row: u16,
    pub col: u16,
    pub text: String,
}

#[derive(Clone, Copy)]
struct Stripe {
    y: u32,
    height: u32,
    thickness: u32,
}

struct Stripes {
    underline: Stripe,
    double: Stripe,
    curly: Stripe,
    strikeout: Stripe,
    overline: Stripe,
}

#[derive(Clone, Copy)]
struct Defaults {
    foreground: Rgba,
    background: Rgba,
}

impl TerminalView {
    pub fn new(theme: Theme) -> Self {
        TerminalView {
            key: KEYS.fetch_add(1, Ordering::Relaxed),
            theme,
            focused: true,
            cursor_shown: true,
            labels: Vec::new(),
            scale: None,
            layout: Layout::default(),
            text: String::new(),
            placed: Vec::new(),
        }
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn set_cursor_shown(&mut self, shown: bool) {
        self.cursor_shown = shown;
    }

    pub fn set_labels(&mut self, labels: Vec<Label>) {
        if self.labels != labels {
            self.labels = labels;
            self.layout.context = None;
        }
    }

    pub fn set_theme(&mut self, theme: Theme) {
        if self.theme != theme {
            self.theme = theme;
            self.layout.context = None;
        }
    }

    pub fn scene(
        &mut self,
        snapshot: &Snapshot,
        fonts: &mut Fonts,
        scale: f64,
        (width, height): (u32, u32),
        place: Area,
    ) -> Result<Scene<'_>, Error> {
        let metrics = fonts
            .cell(scale)
            .and_then(|cell| Ok((cell, fonts.strokes(scale)?)));
        let (cell, strokes) = metrics.inspect_err(|_| self.layout.context = None)?;
        let fonts_id = fonts.id();
        let TerminalView {
            key,
            theme,
            focused,
            cursor_shown,
            labels,
            scale: laid_out,
            layout,
            text,
            placed,
        } = self;
        if *laid_out != Some(scale) {
            *laid_out = Some(scale);
            layout.context = None;
        }
        let origin = (place.x, place.y);
        layout.build(
            snapshot,
            (fonts_id, cell, strokes),
            origin,
            theme,
            (*focused, *cursor_shown),
            labels,
        );
        for (row, cells) in layout.rows.iter_mut().zip(snapshot.rows()) {
            if !row.damaged {
                continue;
            }
            row.glyphs.clear();
            for drawn in &row.texts {
                if drawn.col >= cells.cells().len() {
                    continue;
                }
                text.clear();
                push_drawn(cells, drawn, text);
                placed.clear();
                let at = (f64::from(drawn.x), drawn.baseline);
                let span = match (drawn.label, cells.cells()[drawn.col].width()) {
                    (None, CellWidth::Wide) => 2,
                    _ => 1,
                };
                if fonts
                    .place_in(scale, (text, drawn.joins), drawn.style, at, span, placed)
                    .is_err()
                {
                    continue;
                }
                row.glyphs.extend(placed.drain(..).map(|glyph| Glyph {
                    x: glyph.x,
                    y: glyph.y,
                    key: glyph.key,
                    bitmap: glyph.bitmap,
                    color: drawn.color,
                }));
            }
        }
        Ok(Scene {
            width,
            height,
            background: layout.background,
            body: None,
            frame: None,
            opacity: 1.0,
            zoom: 1.0,
            terminals: vec![Terminal {
                key: *key,
                area: area(place, cell),
                offset: layout.offset,
                rows: layout
                    .rows
                    .iter()
                    .map(|row| Row {
                        id: row.id,
                        y: row.top,
                        damaged: row.damaged,
                        backgrounds: &row.backgrounds,
                        corners: &[],
                        rings: &[],
                        glyphs: &row.glyphs,
                        decorations: &row.decorations,
                        graphs: &[],
                        samples: &[],
                    })
                    .collect(),
                images: &layout.images,
                cursor: &layout.cursor,
            }],
            strips: Vec::new(),
            popup: None,
        })
    }
}

impl Layout {
    fn build(
        &mut self,
        snapshot: &Snapshot,
        (fonts, cell, strokes): (u64, CellMetrics, Strokes),
        (left, top): (i32, i32),
        theme: &Theme,
        (focused, cursor_shown): (bool, bool),
        labels: &[Label],
    ) {
        self.cursor.clear();
        let palette = &theme.palette;
        let stripes = Stripes::new(cell, strokes);
        let defaults = if snapshot.reverse_video() {
            Defaults {
                foreground: palette.background,
                background: palette.foreground,
            }
        } else {
            Defaults {
                foreground: palette.foreground,
                background: palette.background,
            }
        };
        self.background = defaults.background;
        self.offset = row_offset(snapshot.fraction(), cell.height);
        place_images(snapshot, cell, (left, top), &mut self.images);
        let context = Context {
            fonts,
            cell,
            strokes,
            reverse_video: snapshot.reverse_video(),
            left,
        };
        let all = self.context.replace(context) != Some(context);
        let refocused = self.focused.replace(focused) != Some(focused);
        let reverse = snapshot.reverse_video();
        let cursor = if reverse {
            theme.reverse_cursor
        } else {
            theme.cursor
        };
        let selection = match (focused, reverse) {
            (true, _) => theme.selection,
            (false, false) => theme.unfocused_selection,
            (false, true) => theme.reverse_unfocused_selection,
        };
        let shape = snapshot.cursor().shape;
        let cells = cursor_cells(snapshot).filter(|_| !focused || cursor_shown);
        let block = cells
            .clone()
            .filter(|_| focused && shape == CursorShape::Block);
        let block_row = block.as_ref().and_then(|(line, cols)| {
            let row = snapshot.rows().get(*line)?;
            Some((row.id(), cols.clone()))
        });
        let before = std::mem::replace(&mut self.block, block_row);
        let moved = before != self.block;
        let holds_block = |id: u64| {
            [&before, &self.block]
                .iter()
                .any(|block| block.as_ref().is_some_and(|(row, _)| *row == id))
        };
        let (width, height) = (cell.width as i32, cell.height as i32);
        self.kept
            .extend(self.rows.drain(..).map(|row| (row.id, row)));
        for (r, row) in snapshot.rows().iter().enumerate() {
            let kept = self.kept.remove(&row.id());
            let damaged = all
                || row.damaged()
                || kept.is_none()
                || (moved && holds_block(row.id()))
                || (refocused && row.selected().is_some());
            let mut out = kept.or_else(|| self.spare.pop()).unwrap_or_default();
            out.id = row.id();
            out.top = top + r as i32 * height;
            out.damaged = damaged;
            self.rows.push(out);
            if !damaged {
                continue;
            }
            let out = self.rows.last_mut().expect("a row was just pushed");
            out.backgrounds.clear();
            out.texts.clear();
            out.decorations.clear();
            let marks: Vec<(usize, char)> = labels
                .iter()
                .filter(|label| usize::from(label.row) == r)
                .flat_map(|label| {
                    let col = usize::from(label.col);
                    label
                        .text
                        .chars()
                        .enumerate()
                        .map(move |(at, ch)| (col + at, ch))
                })
                .collect();
            let selected = row.selected();
            let found = row.found();
            let order = row.order();
            let mut run: Option<Rect> = None;
            for at in 0..row.cells().len() {
                let c = order.get(at).map_or(at, |&col| usize::from(col));
                let Some(content) = row.cells().get(c) else {
                    out.backgrounds.extend(run.take());
                    continue;
                };
                let x = left + at as i32 * width;
                let in_selection = selected
                    .as_ref()
                    .is_some_and(|range| range.contains(&(c as u16)));
                let in_cursor = block
                    .as_ref()
                    .is_some_and(|(line, cols)| *line == r && cols.contains(&c));
                let mark = found
                    .get(found.partition_point(|found| usize::from(found.cols.end) <= c))
                    .filter(|found| found.cols.contains(&(c as u16)));
                let label = marks.iter().find(|(col, _)| *col == c).map(|&(_, ch)| ch);
                let style = content.style();
                let (color, fill) = colors(
                    style,
                    palette,
                    defaults,
                    (
                        in_selection.then_some(selection),
                        mark.filter(|mark| !mark.current).map(|_| theme.found),
                    ),
                    (in_cursor || mark.is_some_and(|mark| mark.current) || label.is_some())
                        .then_some(cursor),
                );
                match (&mut run, fill) {
                    (Some(rect), Some(fill)) if rect.color == fill => rect.width += cell.width,
                    (run, fill) => {
                        out.backgrounds.extend(run.take());
                        *run = fill.map(|color| Rect {
                            x,
                            y: 0,
                            width: cell.width,
                            height: cell.height,
                            color,
                        });
                    }
                }
                if let Some(label) = label {
                    out.texts.push(Text {
                        col: c,
                        x,
                        baseline: cell.ascent as i32,
                        style: FontStyle::Bold,
                        color: defaults.background,
                        mirror: None,
                        label: Some(label),
                        joins: Joins::default(),
                    });
                    continue;
                }
                if !style.attrs.contains(Attrs::HIDDEN) {
                    let underline = if in_cursor {
                        color
                    } else {
                        palette
                            .color(style.underline_color)
                            .map_or(color, |underline| Rgba {
                                a: color.a,
                                ..underline
                            })
                    };
                    let line = |stripe: Stripe, style, color| Decoration {
                        x,
                        y: stripe.y as i32,
                        width: cell.width,
                        height: stripe.height,
                        thickness: stripe.thickness,
                        style,
                        color,
                    };
                    if let Some((stripe, line_style)) = stripes.underline(style.underline) {
                        out.decorations.push(line(stripe, line_style, underline));
                    }
                    let hovered = row.hovered().iter().any(|cols| cols.contains(&(c as u16)));
                    if hovered && style.underline != Underline::Single {
                        out.decorations
                            .push(line(stripes.underline, LineStyle::Single, color));
                    }
                    if style.attrs.contains(Attrs::OVERLINE) {
                        out.decorations
                            .push(line(stripes.overline, LineStyle::Single, color));
                    }
                    if style.attrs.contains(Attrs::STRIKE) {
                        out.decorations
                            .push(line(stripes.strikeout, LineStyle::Single, color));
                    }
                }
                if drawn(content) {
                    let joins = row.joins(c);
                    out.texts.push(Text {
                        col: c,
                        x,
                        baseline: cell.ascent as i32,
                        style: font_style(style.attrs),
                        color,
                        mirror: row
                            .right_to_left(c)
                            .then(|| mirror::mirror(content.base()))
                            .flatten(),
                        label: None,
                        joins: Joins {
                            before: joins.before,
                            after: joins.after,
                        },
                    });
                }
            }
            out.backgrounds.extend(run);
            if row.failed() {
                out.backgrounds.push(Rect {
                    x: left,
                    y: 0,
                    width: (2 * strokes.underline.thickness).min(cell.width),
                    height: cell.height,
                    color: palette.colors[1],
                });
            }
        }
        self.spare.extend(self.kept.drain().map(|(_, mut row)| {
            row.glyphs.clear();
            row
        }));
        self.spare.truncate(self.rows.len());
        if let Some((row, cols)) = cells {
            let shown = snapshot.rows().get(row);
            let at = shown.map_or(cols.start, |shown| shown.screen_col(cols.start));
            let rtl = shown.is_some_and(|shown| shown.right_to_left(cols.start));
            let x = left + at as i32 * width;
            let top = top + row as i32 * height;
            let wide = cols.len() as u32 * cell.width;
            let thickness = strokes.underline.thickness;
            let rect = |x, y, width, height| Rect {
                x,
                y,
                width,
                height,
                color: cursor,
            };
            match (focused, shape) {
                (true, CursorShape::Block) => {}
                (true, CursorShape::Bar) => {
                    let x = match rtl {
                        true => x + wide.saturating_sub(thickness) as i32,
                        false => x,
                    };
                    self.cursor.push(rect(x, top, thickness, cell.height));
                }
                (true, CursorShape::Underline) => {
                    let y = top + stripes.underline.y as i32;
                    self.cursor.push(rect(x, y, wide, thickness));
                }
                (false, _) => {
                    let side = cell.height.saturating_sub(2 * thickness);
                    let bottom = top + cell.height.saturating_sub(thickness) as i32;
                    let right = x + wide.saturating_sub(thickness) as i32;
                    let below = top + thickness as i32;
                    self.cursor.extend([
                        rect(x, top, wide, thickness),
                        rect(x, bottom, wide, thickness),
                        rect(x, below, thickness, side),
                        rect(right, below, thickness, side),
                    ]);
                    self.cursor.retain(|rect| rect.height > 0);
                }
            }
        }
    }
}

impl Stripes {
    fn new(cell: CellMetrics, strokes: Strokes) -> Stripes {
        let height = cell.height;
        let (top, thickness) = (strokes.underline.top, strokes.underline.thickness);
        let double = (3 * thickness).min(height);
        let amplitude = (f64::from(cell.width) / PI).ceil() as u32;
        let curly = (amplitude + thickness).min(height);
        Stripes {
            underline: Stripe {
                y: top,
                height: thickness,
                thickness,
            },
            double: Stripe {
                y: top.saturating_sub(thickness).min(height - double),
                height: double,
                thickness,
            },
            curly: Stripe {
                y: top.min(height - curly),
                height: curly,
                thickness,
            },
            strikeout: Stripe {
                y: strokes.strikeout.top,
                height: strokes.strikeout.thickness,
                thickness: strokes.strikeout.thickness,
            },
            overline: Stripe {
                y: 0,
                height: thickness,
                thickness,
            },
        }
    }

    fn underline(&self, underline: Underline) -> Option<(Stripe, LineStyle)> {
        match underline {
            Underline::None => None,
            Underline::Single => Some((self.underline, LineStyle::Single)),
            Underline::Double => Some((self.double, LineStyle::Double)),
            Underline::Curly => Some((self.curly, LineStyle::Curly)),
            Underline::Dotted => Some((self.underline, LineStyle::Dotted)),
            Underline::Dashed => Some((self.underline, LineStyle::Dashed)),
        }
    }
}

fn colors(
    style: &Style,
    palette: &Palette,
    defaults: Defaults,
    (selection, found): (Option<Rgba>, Option<Rgba>),
    cursor: Option<Rgba>,
) -> (Rgba, Option<Rgba>) {
    if let Some(cursor) = cursor {
        return (defaults.background, Some(cursor));
    }
    let foreground = palette.color(style.fg).unwrap_or(defaults.foreground);
    let background = palette.color(style.bg);
    let (mut color, fill) = if style.attrs.contains(Attrs::INVERSE) {
        (background.unwrap_or(defaults.background), Some(foreground))
    } else {
        (foreground, background)
    };
    let fill = [selection, found]
        .into_iter()
        .flatten()
        .fold(fill, |fill, mark| {
            Some(over(mark, fill.unwrap_or(defaults.background)))
        });
    if style.attrs.contains(Attrs::FAINT) {
        color.a = FAINT_ALPHA;
    }
    (color, fill)
}

fn place_images(
    snapshot: &Snapshot,
    cell: CellMetrics,
    (left, top): (i32, i32),
    out: &mut Vec<Image>,
) {
    out.clear();
    let (width, height) = (f64::from(cell.width), f64::from(cell.height));
    let cols = snapshot.rows().first().map_or(0, |row| row.cells().len());
    let right = cols as f64 * width;
    for shown in snapshot.images() {
        let cells = shown.cells;
        let (start, end) = (
            f64::from(cells.x) * width,
            f64::from(cells.x + cells.width) * width,
        );
        let (above, below) = (
            f64::from(cells.y) * height,
            f64::from(cells.y + cells.height) * height,
        );
        let mut source = shown.source;
        if end > right {
            source.width *= ((right - start) / (end - start)).max(0.0) as f32;
        }
        let (start, end) = (start.round(), end.min(right).round());
        let (above, below) = (above.round(), below.round());
        if end <= start || below <= above || source.width <= 0.0 {
            continue;
        }
        out.push(Image {
            pixels: Arc::clone(&shown.pixels),
            source,
            x: left.saturating_add(start as i32),
            y: top.saturating_add(above as i32),
            width: (end - start) as u32,
            height: (below - above) as u32,
            layer: match shown.z {
                z if z < UNDER_BACKGROUNDS => ImageLayer::UnderBackgrounds,
                z if z < 0 => ImageLayer::UnderText,
                _ => ImageLayer::OverText,
            },
        });
    }
}

pub fn row_offset(fraction: f32, row_height: u32) -> u32 {
    (fraction.clamp(0.0, 1.0) * row_height as f32).round() as u32
}

fn area(place: Area, cell: CellMetrics) -> Area {
    let row = cell.height.max(1);
    Area {
        height: (place.height / row).max(1) * row,
        ..place
    }
}

fn cursor_cells(snapshot: &Snapshot) -> Option<(usize, Range<usize>)> {
    let cursor = snapshot.cursor();
    if !cursor.visible {
        return None;
    }
    let row = usize::from(cursor.row);
    let cells = snapshot.rows().get(row)?.cells();
    let col = usize::from(cursor.col);
    let start = match cells.get(col)?.width() {
        CellWidth::WideTail => col.saturating_sub(1),
        _ => col,
    };
    let end = match cells.get(start)?.width() {
        CellWidth::Wide => start + 2,
        _ => start + 1,
    };
    Some((row, start..end.min(cells.len())))
}

fn push_drawn(row: &SnapshotRow, drawn: &Text, out: &mut String) {
    if let Some(label) = drawn.label {
        out.push(label);
        return;
    }
    match drawn.mirror {
        Some(mirror) => {
            out.push(mirror);
            out.push_str(row.rest(drawn.col));
        }
        None => row.push_text(drawn.col, out),
    }
}

fn drawn(cell: &Cell) -> bool {
    matches!(cell.width(), CellWidth::Narrow | CellWidth::Wide)
        && !cell.style().attrs.contains(Attrs::HIDDEN)
        && !(cell.base() == ' ' && !cell.joined())
}

fn font_style(attrs: Attrs) -> FontStyle {
    match (attrs.contains(Attrs::BOLD), attrs.contains(Attrs::ITALIC)) {
        (false, false) => FontStyle::Regular,
        (true, false) => FontStyle::Bold,
        (false, true) => FontStyle::Italic,
        (true, true) => FontStyle::BoldItalic,
    }
}

#[cfg(test)]
mod tests {
    use std::{fmt::Write, rc::Rc};

    use rappel_text::{Bitmap, Discovery, Format, RasterKind, Stroke};
    use rappel_vt::{ColorScheme, Query, SearchOptions, SearchState, SelectionKind, Terminal};

    use super::*;
    use crate::FontSpec;

    const CELL: CellMetrics = CellMetrics {
        width: 10,
        height: 20,
        ascent: 15,
    };
    const STROKES: Strokes = Strokes {
        underline: Stroke {
            top: 17,
            thickness: 1,
        },
        strikeout: Stroke {
            top: 9,
            thickness: 1,
        },
    };
    const HIDE_CURSOR: &str = "\x1b[?25l";

    fn theme() -> Theme {
        Theme::gnome(ColorScheme::Dark, None, false)
    }

    fn terminal(cols: u16, rows: u16, input: &str) -> Terminal {
        let mut term = Terminal::new(cols, rows);
        term.advance(input.as_bytes());
        term
    }

    fn snapshot(term: &mut Terminal) -> Snapshot {
        let mut snap = Snapshot::default();
        term.snapshot(&mut snap);
        snap.reorder();
        snap
    }

    struct Frames {
        snap: Snapshot,
        layout: Layout,
        origin: (i32, i32),
    }

    impl Frames {
        fn new() -> Frames {
            Frames {
                snap: Snapshot::default(),
                layout: Layout::default(),
                origin: (0, 0),
            }
        }

        fn build(&mut self, term: &mut Terminal, cell: CellMetrics, focused: bool) -> Vec<bool> {
            term.snapshot(&mut self.snap);
            self.snap.reorder();
            self.layout.build(
                &self.snap,
                (0, cell, STROKES),
                self.origin,
                &theme(),
                (focused, true),
                &[],
            );
            self.layout.rows.iter().map(|row| row.damaged).collect()
        }
    }

    // Exercises the layout of images: each lies at its cells in device
    // pixels from the origin of the view, cut at the right edge of the
    // columns, in the layer of its z-index.
    // Simulates a program that shows an image under the cell backgrounds,
    // one under the text, and one over the text that passes the right edge.
    #[test]
    fn images_lie_at_their_cells_in_their_layers() {
        let mut term = Terminal::new(4, 3);
        term.set_cell_size(10, 20);
        // Send an image of 20 by 20 pixels and decode it.
        let data = "A".repeat(20 * 20 * 3 / 3 * 4);
        term.advance(format!("\x1b_Ga=t,i=1,f=24,s=20,v=20;{data}\x1b\\").as_bytes());
        let mut pending = Vec::new();
        term.take_pending_images(&mut pending);
        for image in pending {
            term.put_decoded_image(image.decode());
        }
        // Show it at three cells with three z-indexes.
        term.advance(b"\x1b_Ga=p,i=1,C=1,z=-1073741825\x1b\\");
        term.advance(b"\x1b[2;2H\x1b_Ga=p,i=1,C=1,z=-1\x1b\\");
        term.advance(b"\x1b[3;4H\x1b_Ga=p,i=1,C=1\x1b\\");
        let (_, layout) = lay_out_at(&mut term, true, (5, 7));
        let images: Vec<_> = layout
            .images
            .iter()
            .map(|image| {
                let size = (image.x, image.y, image.width, image.height);
                (size, image.source.width, image.layer)
            })
            .collect();
        assert_eq!(
            images,
            [
                ((5, 7, 20, 20), 20.0, ImageLayer::UnderBackgrounds),
                ((15, 27, 20, 20), 20.0, ImageLayer::UnderText),
                ((35, 47, 10, 20), 10.0, ImageLayer::OverText),
            ]
        );
    }

    fn lay_out(term: &mut Terminal, focused: bool) -> (Snapshot, Layout) {
        lay_out_at(term, focused, (0, 0))
    }

    fn lay_out_at(term: &mut Terminal, focused: bool, origin: (i32, i32)) -> (Snapshot, Layout) {
        let snap = snapshot(term);
        let mut layout = Layout::default();
        layout.build(
            &snap,
            (0, CELL, STROKES),
            origin,
            &theme(),
            (focused, true),
            &[],
        );
        (snap, layout)
    }

    fn whole(width: u32, height: u32) -> Area {
        Area {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn dump(term: &mut Terminal, focused: bool) -> String {
        dump_at(term, focused, (0, 0))
    }

    fn dump_at(term: &mut Terminal, focused: bool, origin: (i32, i32)) -> String {
        let (snap, layout) = lay_out_at(term, focused, origin);
        let mut out = format!("background {}\n", hex(layout.background));
        if layout.offset > 0 {
            writeln!(out, "offset {}", layout.offset).unwrap();
        }
        for row in &layout.rows {
            for rect in &row.backgrounds {
                writeln!(
                    out,
                    "fill {},{} {}x{} {}",
                    rect.x,
                    row.top + rect.y,
                    rect.width,
                    rect.height,
                    hex(rect.color)
                )
                .unwrap();
            }
        }
        for row in &layout.rows {
            for line in &row.decorations {
                writeln!(
                    out,
                    "line {},{} {}x{} by {} {:?} {}",
                    line.x,
                    row.top + line.y,
                    line.width,
                    line.height,
                    line.thickness,
                    line.style,
                    hex(line.color)
                )
                .unwrap();
            }
        }
        for rect in &layout.cursor {
            writeln!(
                out,
                "cursor {},{} {}x{} {}",
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                hex(rect.color)
            )
            .unwrap();
        }
        for (r, row) in layout.rows.iter().enumerate() {
            for text in &row.texts {
                let mut content = String::new();
                if text.joins.before {
                    content.push('\u{200d}');
                }
                push_drawn(&snap.rows()[r], text, &mut content);
                if text.joins.after {
                    content.push('\u{200d}');
                }
                writeln!(
                    out,
                    "text {}:{} at {},{} \"{}\" {:?} {}",
                    r,
                    text.col,
                    text.x,
                    row.top + text.baseline,
                    content.escape_default(),
                    text.style,
                    hex(text.color)
                )
                .unwrap();
            }
        }
        out
    }

    // Exercises text in the colors of the palette.
    // Simulates a shell that prints two words on two rows with the cursor
    // hidden.
    #[test]
    fn draws_text_in_the_default_colors() {
        let mut term = terminal(8, 2, &format!("{HIDE_CURSOR}ab c\r\nd"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        text 0:3 at 30,15 "c" Regular #ffffff
        text 1:0 at 0,35 "d" Regular #ffffff
        "#);
    }

    // Exercises cells with background colors of their own.
    // Simulates SGR 41 and 42 on adjacent cells, a default background
    // between them, and a true-color background that equals the default
    // one.
    #[test]
    fn fills_the_backgrounds_that_cells_set() {
        let mut term = terminal(
            8,
            1,
            &format!("{HIDE_CURSOR}\x1b[41mab\x1b[42mc\x1b[m d\x1b[48;2;0;0;0me"),
        );
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        fill 0,0 20x20 #ed333b
        fill 20,0 10x20 #26a269
        fill 50,0 10x20 #000000
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        text 0:2 at 20,15 "c" Regular #ffffff
        text 0:4 at 40,15 "d" Regular #ffffff
        text 0:5 at 50,15 "e" Regular #ffffff
        "#);
    }

    // Exercises SGR 7.
    // Simulates an inverse cell in the default colors and one with a red
    // foreground on a green background.
    #[test]
    fn swaps_the_colors_of_inverse_cells() {
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[7mA\x1b[31;42mB"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        fill 0,0 10x20 #ffffff
        fill 10,0 10x20 #ed333b
        text 0:0 at 0,15 "A" Regular #1d1d20
        text 0:1 at 10,15 "B" Regular #26a269
        "#);
    }

    // Exercises the selection.
    // Simulates a drag over the first four cells of a row whose first
    // three cells are red and whose second one is inverse, in a focused
    // window and in one that lost the focus.
    #[test]
    fn mixes_the_accent_into_the_selection() {
        let mut term = terminal(
            8,
            1,
            &format!("{HIDE_CURSOR}\x1b[31mh\x1b[7me\x1b[27ml\x1b[mlo"),
        );
        term.select(0, 0, SelectionKind::Cells);
        term.extend_selection(0, 3);
        // Each selected cell mixes the accent at 30% into its background,
        // the default one or the red of the inverse cell, and its text
        // keeps its color.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        fill 0,0 10x20 #243c5b
        fill 10,0 10x20 #b54b6e
        fill 20,0 20x20 #243c5b
        text 0:0 at 0,15 "h" Regular #ed333b
        text 0:1 at 10,15 "e" Regular #1d1d20
        text 0:2 at 20,15 "l" Regular #ed333b
        text 0:3 at 30,15 "l" Regular #ffffff
        text 0:4 at 40,15 "o" Regular #ffffff
        "#);
        // Without the focus the cells mix the foreground at 10% instead.
        insta::assert_snapshot!(dump(&mut term, false), @r#"
        background #1d1d20
        fill 0,0 10x20 #343437
        fill 10,0 10x20 #ef484f
        fill 20,0 20x20 #343437
        text 0:0 at 0,15 "h" Regular #ed333b
        text 0:1 at 10,15 "e" Regular #1d1d20
        text 0:2 at 20,15 "l" Regular #ed333b
        text 0:3 at 30,15 "l" Regular #ffffff
        text 0:4 at 40,15 "o" Regular #ffffff
        "#);
    }

    // Exercises the block cursor of a focused terminal.
    // Simulates the cursor moved back onto a faint, selected letter, and
    // the cursor on an empty cell after the text.
    #[test]
    fn applies_the_block_cursor_as_cell_colors() {
        let mut term = terminal(4, 1, "\x1b[2;41mab\x1b[1G");
        term.select(0, 0, SelectionKind::Cells);
        // The cursor cell takes the cursor color of the theme as its
        // background and the default background as its text color, over
        // the selection and without the fading of SGR 2.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        fill 0,0 10x20 #81d0ff
        fill 10,0 10x20 #ed333b
        text 0:0 at 0,15 "a" Regular #1d1d20
        text 0:1 at 10,15 "b" Regular #ffffff/80
        "#);
        // On an empty cell the cursor is a filled cell.
        term.clear_selection();
        term.advance(b"\x1b[3G");
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        fill 0,0 20x20 #ed333b
        fill 20,0 10x20 #81d0ff
        text 0:0 at 0,15 "a" Regular #ffffff/80
        text 0:1 at 10,15 "b" Regular #ffffff/80
        "#);
    }

    // Exercises the cursor and the selection in reverse video.
    // Simulates DECSCNM, which a visual bell sets, over a selected letter
    // with the cursor on the next one, focused and unfocused.
    #[test]
    fn keeps_the_cursor_and_the_selection_visible_in_reverse_video() {
        let mut term = terminal(4, 1, "\x1b[?5hab\x1b[2G");
        term.select(0, 0, SelectionKind::Cells);
        // The block takes the cursor color of the light style, which
        // contrasts with the white background, and the selection mixes the
        // accent into white.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #ffffff
        fill 0,0 10x20 #c2daf7
        fill 10,0 10x20 #0461be
        text 0:0 at 0,15 "a" Regular #1d1d20
        text 0:1 at 10,15 "b" Regular #ffffff
        "#);
        // Without the focus the frame keeps that color, and the selection
        // mixes the dark foreground of reverse video at 10%.
        insta::assert_snapshot!(dump(&mut term, false), @r#"
        background #ffffff
        fill 0,0 10x20 #e8e8e8
        cursor 10,0 10x1 #0461be
        cursor 10,19 10x1 #0461be
        cursor 10,1 1x18 #0461be
        cursor 19,1 1x18 #0461be
        text 0:0 at 0,15 "a" Regular #1d1d20
        text 0:1 at 10,15 "b" Regular #1d1d20
        "#);
    }

    // Exercises the block cursor on a wide character.
    // Simulates the cursor on the first cell of a CJK character, then on
    // its second cell.
    #[test]
    fn covers_a_wide_character_with_the_cursor() {
        let mut term = terminal(4, 1, "\u{4e2d}\r");
        let first = dump(&mut term, true);
        insta::assert_snapshot!(first, @r#"
        background #1d1d20
        fill 0,0 20x20 #81d0ff
        text 0:0 at 0,15 "\u{4e2d}" Regular #1d1d20
        "#);
        // On the second cell the cursor still covers both.
        term.advance(b"\x1b[2G");
        assert_eq!(dump(&mut term, true), first);
    }

    // Exercises the cases that fill no cell for the cursor.
    // Simulates a terminal without the focus and a bar cursor set by
    // DECSCUSR.
    #[test]
    fn fills_the_cursor_cell_only_for_a_focused_block() {
        let filled = |term: &mut Terminal, focused| {
            let (_, layout) = lay_out(term, focused);
            layout.rows.iter().any(|row| !row.backgrounds.is_empty())
        };
        // A focused terminal fills the cursor cell.
        let mut term = terminal(4, 2, "a");
        assert!(filled(&mut term, true));
        // Without the focus it does not.
        assert!(!filled(&mut term, false));
        // Nor with a bar cursor.
        assert!(!filled(&mut terminal(4, 2, "\x1b[6 q"), true));
    }

    // Exercises the off phase of a blinking cursor.
    // Simulates a block cursor after a letter in a focused terminal whose
    // cursor blinks off, a bar cursor that does the same, and the block
    // without the focus.
    #[test]
    fn hides_a_focused_cursor_in_the_off_phase() {
        let build = |layout: &mut Layout, snap: &Snapshot, focus| {
            layout.build(snap, (0, CELL, STROKES), (0, 0), &theme(), focus, &[]);
        };
        let mut term = terminal(4, 1, "a");
        let snap = snapshot(&mut term);
        let mut layout = Layout::default();
        // Shown, the block fills the cell after the letter.
        build(&mut layout, &snap, (true, true));
        assert!(layout.rows[0].backgrounds.iter().any(|rect| rect.x == 10));
        // Off, the row is laid out again without the block.
        build(&mut layout, &snap, (true, false));
        assert!(layout.rows[0].damaged);
        assert!(layout.rows[0].backgrounds.is_empty());
        assert!(layout.cursor.is_empty());
        // Without the focus, the hollow box shows whatever the phase.
        build(&mut layout, &snap, (false, false));
        assert_eq!(layout.cursor.len(), 4);
        // A bar goes in the off phase too.
        let mut term = terminal(4, 1, "\x1b[5 qa");
        let snap = snapshot(&mut term);
        let mut layout = Layout::default();
        build(&mut layout, &snap, (true, true));
        assert_eq!(layout.cursor.len(), 1);
        build(&mut layout, &snap, (true, false));
        assert!(layout.cursor.is_empty());
    }

    // Exercises the cursor shapes that DECSCUSR sets in a focused
    // terminal.
    // Simulates a bar cursor after two letters, then an underline cursor
    // on a wide character, in a cell whose underline is 1 px thick.
    #[test]
    fn draws_bar_and_underline_cursors_over_the_cell() {
        // The bar is as thick as the underline, at the left edge of the
        // cell, and leaves the cell colors alone.
        let mut term = terminal(4, 1, "\x1b[6 qab");
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        cursor 20,0 1x20 #81d0ff
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        "#);
        // The underline lies where an underline does, across both cells of
        // a wide character.
        let mut term = terminal(4, 1, "\x1b[4 q\u{4e2d}\r");
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        cursor 0,17 20x1 #81d0ff
        text 0:0 at 0,15 "\u{4e2d}" Regular #ffffff
        "#);
    }

    // Exercises the cursor of a terminal without the focus.
    // Simulates a bar cursor on a letter and a block cursor on a wide
    // character, in reverse video.
    #[test]
    fn draws_a_hollow_box_without_focus() {
        // Whatever the shape, the cursor is a frame as thick as the
        // underline around the cell.
        let mut term = terminal(4, 1, "\x1b[6 qa\r");
        insta::assert_snapshot!(dump(&mut term, false), @r#"
        background #1d1d20
        cursor 0,0 10x1 #81d0ff
        cursor 0,19 10x1 #81d0ff
        cursor 0,1 1x18 #81d0ff
        cursor 9,1 1x18 #81d0ff
        text 0:0 at 0,15 "a" Regular #ffffff
        "#);
        // Around a wide character it frames both cells, in reverse video in
        // the cursor color of the opposite style, which contrasts with the
        // swapped background.
        let mut term = terminal(4, 1, "\x1b[?5h\u{4e2d}\r");
        insta::assert_snapshot!(dump(&mut term, false), @r#"
        background #ffffff
        cursor 0,0 20x1 #0461be
        cursor 0,19 20x1 #0461be
        cursor 0,1 1x18 #0461be
        cursor 19,1 1x18 #0461be
        text 0:0 at 0,15 "\u{4e2d}" Regular #1d1d20
        "#);
    }

    // Exercises the cases that draw no cursor at all.
    // Simulates a cursor hidden by DECTCEM and a view scrolled back, with
    // and without the focus.
    #[test]
    fn draws_no_cursor_when_it_is_hidden() {
        let shown = |term: &mut Terminal, focused| {
            let (_, layout) = lay_out(term, focused);
            !layout.cursor.is_empty() || layout.rows.iter().any(|row| !row.backgrounds.is_empty())
        };
        for focused in [true, false] {
            // DECTCEM hides the cursor.
            assert!(!shown(&mut terminal(4, 2, HIDE_CURSOR), focused));
            // So does a view scrolled away from the cursor's row.
            let mut term = terminal(4, 2, "1\r\n2\r\n3\r\n4");
            term.scroll_view_up(2);
            assert!(!shown(&mut term, focused));
        }
    }

    // Exercises DECSCNM.
    // Simulates reverse video over text in the default colors and in red.
    #[test]
    fn swaps_the_default_colors_in_reverse_video() {
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[?5ha\x1b[31mb"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #ffffff
        text 0:0 at 0,15 "a" Regular #1d1d20
        text 0:1 at 10,15 "b" Regular #ed333b
        "#);
    }

    // Exercises the attributes that change how text is drawn.
    // Simulates faint, hidden, bold, italic and bold italic letters.
    #[test]
    fn draws_the_attributes_of_text() {
        let mut term = terminal(
            8,
            1,
            &format!("{HIDE_CURSOR}\x1b[2ma\x1b[22;8mb\x1b[28;1mc\x1b[22;3md\x1b[1me"),
        );
        // The hidden letter draws no glyph.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        text 0:0 at 0,15 "a" Regular #ffffff/80
        text 0:2 at 20,15 "c" Bold #ffffff
        text 0:3 at 30,15 "d" Italic #ffffff
        text 0:4 at 40,15 "e" BoldItalic #ffffff
        "#);
    }

    // Exercises wide characters and grapheme clusters.
    // Simulates a CJK character followed by a letter with a combining
    // accent.
    #[test]
    fn draws_a_wide_character_and_a_cluster_once() {
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\u{4e2d}e\u{301}"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        text 0:0 at 0,15 "\u{4e2d}" Regular #ffffff
        text 0:2 at 20,15 "e\u{301}" Regular #ffffff
        "#);
    }

    // Exercises a row whose cells show in another order than that of its
    // text.
    // Simulates a shell that prints a Latin word and then the Hebrew
    // letters alef, bet and gimel, which show from right to left after the
    // word.
    #[test]
    fn places_right_to_left_text_in_its_screen_order() {
        let mut term = terminal(8, 1, &format!("{HIDE_CURSOR}ab \u{5d0}\u{5d1}\u{5d2}"));
        // Alef, the fourth cell of the text, shows in the sixth column.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        text 0:5 at 30,15 "\u{5d2}" Regular #ffffff
        text 0:4 at 40,15 "\u{5d1}" Regular #ffffff
        text 0:3 at 50,15 "\u{5d0}" Regular #ffffff
        "#);
    }

    // Exercises the joins of Arabic letters: each cell is shaped with a
    // joiner on the sides where its letter joins the letters next to it,
    // which the dump shows around its text.
    // Simulates a shell that prints the word salaam, seen, lam, alef and
    // meem, and a beh after a space.
    #[test]
    fn shapes_arabic_letters_with_the_joins_of_their_cells() {
        let input = format!("{HIDE_CURSOR}\u{633}\u{644}\u{627}\u{645} \u{628}");
        // Seen joins lam after it, lam joins both, alef joins lam before
        // it only, and meem and beh stand alone.
        insta::assert_snapshot!(dump(&mut terminal(8, 1, &input), true), @r#"
        background #1d1d20
        text 0:5 at 0,15 "\u{628}" Regular #ffffff
        text 0:3 at 20,15 "\u{645}" Regular #ffffff
        text 0:2 at 30,15 "\u{200d}\u{627}" Regular #ffffff
        text 0:1 at 40,15 "\u{200d}\u{644}\u{200d}" Regular #ffffff
        text 0:0 at 50,15 "\u{633}\u{200d}" Regular #ffffff
        "#);
    }

    // Exercises characters with a mirror image in a right-to-left run, and
    // outside one.
    // Simulates two Hebrew letters before a number in brackets, the closing
    // one with an acute accent, then a call in a Latin row.
    #[test]
    fn mirrors_brackets_in_a_right_to_left_run() {
        let input = format!("{HIDE_CURSOR}\u{5d0}\u{5d1} (12)\u{301}\r\nf(x)");
        // The brackets after the Hebrew letters take their direction and
        // show their mirror images, the accent on the image of the closing
        // one, and those of the Latin row do not.
        insta::assert_snapshot!(dump(&mut terminal(8, 2, &input), true), @r#"
        background #1d1d20
        text 0:6 at 0,15 "(\u{301}" Regular #ffffff
        text 0:4 at 10,15 "1" Regular #ffffff
        text 0:5 at 20,15 "2" Regular #ffffff
        text 0:3 at 30,15 ")" Regular #ffffff
        text 0:1 at 50,15 "\u{5d1}" Regular #ffffff
        text 0:0 at 60,15 "\u{5d0}" Regular #ffffff
        text 1:0 at 0,35 "f" Regular #ffffff
        text 1:1 at 10,35 "(" Regular #ffffff
        text 1:2 at 20,35 "x" Regular #ffffff
        text 1:3 at 30,35 ")" Regular #ffffff
        "#);
    }

    // Exercises the fills of a reordered row: each lies under the column
    // where its cell shows, and a run joins cells that lie next to each
    // other on the screen.
    // Simulates Hebrew letters on red and green, a selection of the first
    // two letters of a Hebrew word, and a search for bet in a row that
    // holds it twice.
    #[test]
    fn fills_the_cells_of_a_reordered_row_where_they_show() {
        // Alef on red shows on the right, and bet and gimel on green join
        // in one fill on its left.
        let input = format!("{HIDE_CURSOR}\x1b[41m\u{5d0}\x1b[42m\u{5d1}\u{5d2}");
        insta::assert_snapshot!(dump(&mut terminal(4, 1, &input), true), @r#"
        background #1d1d20
        fill 0,0 20x20 #26a269
        fill 20,0 10x20 #ed333b
        text 0:2 at 0,15 "\u{5d2}" Regular #ffffff
        text 0:1 at 10,15 "\u{5d1}" Regular #ffffff
        text 0:0 at 20,15 "\u{5d0}" Regular #ffffff
        "#);
        // The selection of alef and bet lights up the second and third
        // columns, where they show.
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\u{5d0}\u{5d1}\u{5d2}"));
        term.select(0, 0, SelectionKind::Cells);
        term.extend_selection(0, 1);
        let fills = |term: &mut Terminal| -> String {
            dump(term, true)
                .lines()
                .filter(|line| line.starts_with("fill"))
                .map(|line| format!("{line}\n"))
                .collect()
        };
        insta::assert_snapshot!(fills(&mut term), @"fill 10,0 20x20 #243c5b");
        // Each match of bet lies where it shows: the newer one, the current
        // match, in the first column, and the older in the fourth.
        let mut term = terminal(6, 1, &format!("{HIDE_CURSOR}\u{5d0}\u{5d1} \u{5d0}\u{5d1}"));
        term.search(Query::new("\u{5d1}", SearchOptions::default()).unwrap());
        while term.continue_search() == SearchState::Searching {}
        insta::assert_snapshot!(fills(&mut term), @r"
        fill 0,0 10x20 #81d0ff
        fill 30,0 10x20 #243c5b
        ");
    }

    // Exercises a wide character in a right-to-left run: it keeps its two
    // cells, the first on the left, and its underline lies under both.
    // Simulates an underlined smiling face between two Hebrew letters,
    // whose direction it takes.
    #[test]
    fn keeps_a_wide_character_whole_in_a_right_to_left_run() {
        let input = format!("{HIDE_CURSOR}\u{5d0}\x1b[4m\u{1f600}\x1b[24m\u{5d1}");
        insta::assert_snapshot!(dump(&mut terminal(6, 1, &input), true), @r#"
        background #1d1d20
        line 10,17 10x1 by 1 Single #ffffff
        line 20,17 10x1 by 1 Single #ffffff
        text 0:3 at 0,15 "\u{5d1}" Regular #ffffff
        text 0:1 at 10,15 "\u{1f600}" Regular #ffffff
        text 0:0 at 30,15 "\u{5d0}" Regular #ffffff
        "#);
    }

    // Exercises the cursor on a reordered row: it shows on the cell of its
    // character, wherever that shows, and a bar lies at the right edge of
    // a cell in a right-to-left run.
    // Simulates the cursor on alef, the first of three Hebrew letters,
    // which shows in the third column, as a block, a bar, an underline and
    // the hollow box of a terminal without the focus; then a bar on a
    // wide character in such a run.
    #[test]
    fn draws_the_cursor_on_the_cell_of_its_character() {
        let shapes = |input: &str, focused| -> String {
            dump(&mut terminal(4, 1, input), focused)
                .lines()
                .filter(|line| line.starts_with("cursor") || line.starts_with("fill"))
                .map(|line| format!("{line}\n"))
                .collect()
        };
        let hebrew = "\u{5d0}\u{5d1}\u{5d2}\x1b[1G";
        // The block fills the third column.
        insta::assert_snapshot!(shapes(hebrew, true), @"fill 20,0 10x20 #81d0ff");
        // The bar lies at the right edge of that column.
        let bar = format!("\x1b[6 q{hebrew}");
        insta::assert_snapshot!(shapes(&bar, true), @"cursor 29,0 1x20 #81d0ff");
        // The underline and the hollow box lie in that column.
        let underline = format!("\x1b[4 q{hebrew}");
        insta::assert_snapshot!(shapes(&underline, true), @"cursor 20,17 10x1 #81d0ff");
        insta::assert_snapshot!(shapes(hebrew, false), @r"
        cursor 20,0 10x1 #81d0ff
        cursor 20,19 10x1 #81d0ff
        cursor 20,1 1x18 #81d0ff
        cursor 29,1 1x18 #81d0ff
        ");
        // On a smiling face between two Hebrew letters the bar lies at the
        // right edge of its second cell.
        let wide = "\x1b[6 q\u{5d0}\u{1f600}\u{5d1}\x1b[2G";
        insta::assert_snapshot!(shapes(wide, true), @"cursor 29,0 1x20 #81d0ff");
    }

    // Exercises a paragraph that a program set right to left: its rows end
    // at the right edge, and a Latin word in it keeps its own order.
    // Simulates SCP before a Latin word, with a bar cursor after the word.
    #[test]
    fn ends_the_rows_of_a_right_to_left_paragraph_at_the_right_edge() {
        let mut term = terminal(6, 1, "\x1b[2 k\x1b[6 qab");
        // The word shows in the last two columns, and the cursor in the
        // column on their left, at its right edge, next to the word.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        cursor 39,0 1x20 #81d0ff
        text 0:0 at 40,15 "a" Regular #ffffff
        text 0:1 at 50,15 "b" Regular #ffffff
        "#);
    }

    // Exercises the five underline styles of SGR 4.
    // Simulates a letter in each style, in a cell of 10x20 px whose
    // underline is 1 px thick with its top 17 px from the top of the cell.
    #[test]
    fn underlines_cells_in_each_style() {
        let mut term = terminal(
            8,
            1,
            &format!("{HIDE_CURSOR}\x1b[4ma\x1b[4:2mb\x1b[4:3mc\x1b[4:4md\x1b[4:5me"),
        );
        // A double underline spans three strokes from 16 px, a curly one
        // the 4 px of its wave plus a stroke, raised to end at the bottom
        // of the cell; dotted and dashed lines lie where a single one does.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        line 0,17 10x1 by 1 Single #ffffff
        line 10,16 10x3 by 1 Double #ffffff
        line 20,15 10x5 by 1 Curly #ffffff
        line 30,17 10x1 by 1 Dotted #ffffff
        line 40,17 10x1 by 1 Dashed #ffffff
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        text 0:2 at 20,15 "c" Regular #ffffff
        text 0:3 at 30,15 "d" Regular #ffffff
        text 0:4 at 40,15 "e" Regular #ffffff
        "#);
    }

    // Exercises the colors of decorations.
    // Simulates an underline colored by SGR 58 on red text, a faint one
    // with the same color, and one without SGR 58; then the cursor on the
    // first letter.
    #[test]
    fn colors_decorations_like_their_text_unless_sgr_58_says_otherwise() {
        let mut term = terminal(
            8,
            2,
            &format!("{HIDE_CURSOR}\x1b[31;4;58;5;4ma\x1b[2mb\x1b[22;59mc\x1b[2;1H"),
        );
        // SGR 58 colors the underline blue, at the alpha of faint text;
        // without it the underline takes the color of the text.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        line 0,17 10x1 by 1 Single #3584e4
        line 10,17 10x1 by 1 Single #3584e4/80
        line 20,17 10x1 by 1 Single #ed333b
        text 0:0 at 0,15 "a" Regular #ed333b
        text 0:1 at 10,15 "b" Regular #ed333b/80
        text 0:2 at 20,15 "c" Regular #ed333b
        "#);
        // Under the cursor the underline takes the text color of the
        // cursor.
        term.advance(b"\x1b[?25h\x1b[1;1H");
        let (_, layout) = lay_out(&mut term, true);
        assert_eq!(
            layout.rows[0].decorations[0].color,
            theme().palette.background
        );
    }

    // Exercises SGR 9 and SGR 53.
    // Simulates a struck letter and an overlined one.
    #[test]
    fn strikes_and_overlines_cells() {
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[9ma\x1b[29;53mb"));
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        line 0,9 10x1 by 1 Single #ffffff
        line 10,0 10x1 by 1 Single #ffffff
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:1 at 10,15 "b" Regular #ffffff
        "#);
    }

    // Exercises decorations on cells without glyphs.
    // Simulates an underlined space and wide character, and hidden text
    // that is underlined and struck.
    #[test]
    fn decorates_every_cell_but_hidden_ones() {
        let mut term = terminal(8, 1, &format!("{HIDE_CURSOR}\x1b[4m \u{4e2d}\x1b[8;9mx"));
        // The space and both halves of the wide character are underlined;
        // the hidden letter has neither glyph nor lines.
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        line 0,17 10x1 by 1 Single #ffffff
        line 10,17 10x1 by 1 Single #ffffff
        line 20,17 10x1 by 1 Single #ffffff
        text 0:1 at 10,15 "\u{4e2d}" Regular #ffffff
        "#);
    }

    // Exercises decorations in cells too short for them.
    // Simulates a cell of 10x4 px with a 2 px underline at its bottom.
    #[test]
    fn keeps_decorations_inside_short_cells() {
        let cell = CellMetrics {
            width: 10,
            height: 4,
            ascent: 3,
        };
        let stroke = Stroke {
            top: 2,
            thickness: 2,
        };
        let stripes = Stripes::new(
            cell,
            Strokes {
                underline: stroke,
                strikeout: stroke,
            },
        );
        // A double underline would need 6 px: it takes the 4 px of the
        // cell. A curly one, 4 px of wave and 2 of stroke, does too.
        assert_eq!((stripes.double.y, stripes.double.height), (0, 4));
        assert_eq!((stripes.curly.y, stripes.curly.height), (0, 4));
    }

    // Exercises the rows that the terminal view lays out again.
    // Simulates a shell that prints on the second of three rows, with the
    // cursor hidden, between frames that change nothing.
    #[test]
    fn lays_out_only_the_damaged_rows() {
        let mut term = terminal(4, 3, &format!("{HIDE_CURSOR}a\r\nb\r\nc"));
        let mut frames = Frames::new();
        // The first frame lays out every row.
        assert_eq!(frames.build(&mut term, CELL, true), [true; 3]);
        // A frame without changes lays out none, and keeps their text.
        assert_eq!(frames.build(&mut term, CELL, true), [false; 3]);
        assert_eq!(frames.layout.rows[1].texts.len(), 1);
        // A letter printed on the second row lays out that row only.
        term.advance(b"\x1b[2;2Hx");
        assert_eq!(frames.build(&mut term, CELL, true), [false, true, false]);
        assert_eq!(frames.layout.rows[1].texts.len(), 2);
    }

    // Exercises rows that scroll.
    // Simulates a line feed on the last of three rows, which moves the
    // rows up and brings in a new one at the bottom.
    #[test]
    fn keeps_the_layout_of_scrolled_rows() {
        let mut term = terminal(4, 3, &format!("{HIDE_CURSOR}a\r\nb\r\nc"));
        let mut frames = Frames::new();
        frames.build(&mut term, CELL, true);
        let ids: Vec<u64> = frames.layout.rows.iter().map(|row| row.id).collect();
        // Print a letter on a new row.
        term.advance(b"\r\nd");
        // The rows of b and c keep their layout, one row higher, and only
        // the new row is laid out.
        assert_eq!(frames.build(&mut term, CELL, true), [false, false, true]);
        let rows = &frames.layout.rows;
        assert_eq!((rows[0].id, rows[1].id), (ids[1], ids[2]));
        let tops: Vec<i32> = rows.iter().map(|row| row.top).collect();
        assert_eq!(tops, [0, 20, 40]);
        assert!(rows.iter().all(|row| row.texts.len() == 1));
    }

    // Exercises the memory of rows that scroll out of the view: the layout
    // keeps it aside without their glyphs, rows that come in at a later
    // frame take it over and hold only their own text, and the rows kept
    // aside never outnumber the rows of the view.
    // Simulates output that scrolls three rows of text off, then three
    // blank rows, and a view that shrinks to two rows.
    #[test]
    fn reuses_the_layout_of_rows_that_left() {
        let mut term = terminal(4, 3, &format!("{HIDE_CURSOR}ab\r\ncd\r\nef"));
        let mut frames = Frames::new();
        let memory = |rows: &[RowLayout]| -> Vec<*const Text> {
            let mut texts: Vec<*const Text> = rows.iter().map(|row| row.texts.as_ptr()).collect();
            texts.sort();
            texts
        };
        let bitmap = Rc::new(Bitmap {
            format: Format::Gray,
            width: 1,
            height: 1,
            left: 0,
            top: 0,
            data: vec![255],
        });
        // Lay out three rows of text, and give each a glyph.
        frames.build(&mut term, CELL, true);
        for row in &mut frames.layout.rows {
            row.glyphs.push(Glyph {
                x: 0,
                y: 0,
                key: None,
                bitmap: bitmap.clone(),
                color: Rgba::opaque(255, 255, 255),
            });
        }
        let first = memory(&frames.layout.rows);
        // Scroll the three rows off: the layout keeps their memory aside,
        // and lets their glyphs go.
        term.advance(b"\r\n\r\n\r\n");
        frames.build(&mut term, CELL, true);
        assert_eq!(memory(&frames.layout.spare), first);
        assert_eq!(Rc::strong_count(&bitmap), 1);
        // Scroll in three rows of one letter each: they take over that
        // memory and lay out only their own letter.
        term.advance(b"\r\ng\r\nh\r\ni");
        assert_eq!(frames.build(&mut term, CELL, true), [true; 3]);
        assert_eq!(memory(&frames.layout.rows), first);
        assert!(frames.layout.rows.iter().all(|row| row.texts.len() == 1));
        // Shrink the view to two new rows: two rows at most stay aside.
        term.resize(4, 2);
        frames.build(&mut term, CELL, true);
        assert_eq!(frames.layout.spare.len(), 2);
    }

    // Exercises the rows that a block cursor leaves and enters.
    // Simulates the cursor moving from the first row to the third, and the
    // window losing the focus, which turns the block into a hollow box.
    #[test]
    fn lays_out_the_rows_of_the_block_cursor() {
        let mut term = terminal(4, 3, "a\r\nb\r\nc\x1b[1;1H");
        let mut frames = Frames::new();
        frames.build(&mut term, CELL, true);
        // Moving the cursor lays out the row it left and the row it
        // entered.
        term.advance(b"\x1b[3;1H");
        assert_eq!(frames.build(&mut term, CELL, true), [true, false, true]);
        // Moving it within its row lays out that row.
        term.advance(b"\x1b[3;2H");
        assert_eq!(frames.build(&mut term, CELL, true), [false, false, true]);
        // Losing the focus lays out the row whose cell lost its fill, and
        // nothing more on the next frame.
        assert_eq!(frames.build(&mut term, CELL, false), [false, false, true]);
        assert_eq!(frames.build(&mut term, CELL, false), [false; 3]);
    }

    // Exercises the rows that a change of the focus lays out again.
    // Simulates a selection on the second of three rows, with the cursor
    // hidden, in a window that loses the focus and gets it back.
    #[test]
    fn lays_out_the_selected_rows_when_the_focus_changes() {
        let mut term = terminal(4, 3, &format!("{HIDE_CURSOR}a\r\nb\r\nc"));
        term.select(1, 0, SelectionKind::Cells);
        let mut frames = Frames::new();
        frames.build(&mut term, CELL, true);
        // The selection changes its color with the focus, so its row is
        // laid out again, once.
        assert_eq!(frames.build(&mut term, CELL, false), [false, true, false]);
        assert_eq!(frames.build(&mut term, CELL, false), [false; 3]);
        assert_eq!(frames.build(&mut term, CELL, true), [false, true, false]);
    }

    // Exercises the marks of a search: the matches lie on the accent at
    // 30%, and the current one takes the colors of the block cursor.
    // Simulates "ab" searched in two rows that hold it three times, with
    // the cursor hidden.
    #[test]
    fn marks_the_matches_of_a_search() {
        let mut term = terminal(6, 2, &format!("{HIDE_CURSOR}ab ab\r\nab"));
        term.search(Query::new("ab", SearchOptions::default()).unwrap());
        while term.continue_search() == SearchState::Searching {}
        let marks: String = dump(&mut term, true)
            .lines()
            .filter(|line| !line.starts_with("text") || line.contains("\"a\""))
            .map(|line| format!("{line}\n"))
            .collect();
        insta::assert_snapshot!(marks, @r#"
        background #1d1d20
        fill 0,0 20x20 #243c5b
        fill 30,0 20x20 #243c5b
        fill 0,20 20x20 #81d0ff
        text 0:0 at 0,15 "a" Regular #ffffff
        text 0:3 at 30,15 "a" Regular #ffffff
        text 1:0 at 0,35 "a" Regular #1d1d20
        "#);
    }

    // Exercises the mark of a failed command: a bar of the palette's red,
    // twice as thick as an underline, over the left edge of the first cell
    // of its prompt row, laid out again when the command ends.
    // Simulates a shell that marks its prompts with OSC 133, runs a command
    // that fails and one that succeeds, with the cursor hidden.
    #[test]
    fn marks_the_prompt_of_a_failed_command() {
        let prompt = "\x1b]133;A\x07$ \x1b]133;B\x07";
        let mut term = terminal(
            10,
            3,
            &format!("{HIDE_CURSOR}{prompt}false\r\n\x1b]133;C\x07"),
        );
        let mut frames = Frames::new();
        frames.build(&mut term, CELL, true);
        // The end of the command lays out its prompt row again.
        term.advance(b"\x1b]133;D;1\x07");
        assert_eq!(frames.build(&mut term, CELL, true), [true, false, false]);
        // A command that succeeds leaves its prompt unmarked.
        term.advance(format!("\r{prompt}true\r\n\x1b]133;C\x07\x1b]133;D;0\x07").as_bytes());
        let fills: String = dump(&mut term, true)
            .lines()
            .filter(|line| line.starts_with("fill"))
            .map(|line| format!("{line}\n"))
            .collect();
        insta::assert_snapshot!(fills, @"fill 0,0 2x20 #ed333b");
    }

    // Exercises the labels of quick pick: each letter covers a cell from
    // the first cell of its text, in bold, in the colors of the block
    // cursor, without the decorations of the cell; a label past the end of
    // its row is cut there.
    // Simulates two labels over the text of two rows, one of them at the
    // end of its row over an underlined cell, with the cursor hidden.
    #[test]
    fn draws_the_labels_of_quick_pick() {
        let mut term = terminal(4, 2, &format!("{HIDE_CURSOR}abcd\r\nef\x1b[4mg\x1b[24m"));
        let snap = snapshot(&mut term);
        let labels = [
            Label {
                row: 0,
                col: 1,
                text: "as".to_owned(),
            },
            Label {
                row: 1,
                col: 2,
                text: "dfg".to_owned(),
            },
        ];
        let mut layout = Layout::default();
        let focus = (true, true);
        layout.build(&snap, (0, CELL, STROKES), (0, 0), &theme(), focus, &labels);
        let mut out = String::new();
        for (r, row) in layout.rows.iter().enumerate() {
            for rect in &row.backgrounds {
                writeln!(
                    out,
                    "fill {},{} {}x{} {}",
                    rect.x,
                    row.top,
                    rect.width,
                    rect.height,
                    hex(rect.color)
                )
                .unwrap();
            }
            for line in &row.decorations {
                writeln!(out, "line {},{}", line.x, row.top + line.y).unwrap();
            }
            for text in &row.texts {
                let mut content = String::new();
                push_drawn(&snap.rows()[r], text, &mut content);
                writeln!(
                    out,
                    "text {r}:{} at {} \"{content}\" {:?} {}",
                    text.col,
                    text.x,
                    text.style,
                    hex(text.color)
                )
                .unwrap();
            }
        }
        insta::assert_snapshot!(out, @r#"
        fill 10,0 20x20 #81d0ff
        text 0:0 at 0 "a" Regular #ffffff
        text 0:1 at 10 "a" Bold #1d1d20
        text 0:2 at 20 "s" Bold #1d1d20
        text 0:3 at 30 "d" Regular #ffffff
        fill 20,20 20x20 #81d0ff
        text 1:0 at 0 "e" Regular #ffffff
        text 1:1 at 10 "f" Regular #ffffff
        text 1:2 at 20 "d" Bold #1d1d20
        text 1:3 at 30 "f" Bold #1d1d20
        "#);
    }

    // Exercises the link under the pointer while Ctrl is held: its cells
    // are underlined in the color of their text, once over a cell that
    // has a single underline already.
    // Simulates an OSC 8 link, one cell of it underlined by SGR 4,
    // hovered, with the cursor hidden.
    #[test]
    fn underlines_the_hovered_link() {
        let link = "\x1b]8;;https://gnome.org\x1b\\a\x1b[4mb\x1b[24mc\x1b]8;;\x1b\\d";
        let mut term = terminal(6, 1, &format!("{HIDE_CURSOR}{link}"));
        term.hover_link(Some((0, 0)));
        let lines: String = dump(&mut term, true)
            .lines()
            .filter(|line| line.starts_with("line"))
            .map(|line| format!("{line}\n"))
            .collect();
        insta::assert_snapshot!(lines, @r"
        line 0,17 10x1 by 1 Single #ffffff
        line 10,17 10x1 by 1 Single #ffffff
        line 20,17 10x1 by 1 Single #ffffff
        ");
    }

    // Exercises the rows that a search lays out again: those whose marks
    // change, and no others.
    // Simulates "b" searched in three rows, then Enter pressed to go to
    // the older match.
    #[test]
    fn lays_out_the_rows_whose_marks_change() {
        let mut term = terminal(4, 3, &format!("{HIDE_CURSOR}b\r\na\r\nb"));
        let mut frames = Frames::new();
        frames.build(&mut term, CELL, true);
        // The search marks the first and the last row, the last one as
        // the current match.
        term.search(Query::new("b", SearchOptions::default()).unwrap());
        while term.continue_search() == SearchState::Searching {}
        assert_eq!(frames.build(&mut term, CELL, true), [true, false, true]);
        assert_eq!(frames.build(&mut term, CELL, true), [false; 3]);
        // The current match moves to the first row.
        term.search_older();
        while term.continue_search() == SearchState::Searching {}
        assert_eq!(frames.build(&mut term, CELL, true), [true, false, true]);
        // Ending the search clears both marks.
        term.end_search();
        assert_eq!(frames.build(&mut term, CELL, true), [true, false, true]);
    }

    // Exercises the changes that lay out every row.
    // Simulates DECSCNM, which swaps the default colors, and cells of
    // another size, as at another scale.
    #[test]
    fn lays_out_every_row_after_a_change_of_colors_or_size() {
        let mut term = terminal(4, 3, &format!("{HIDE_CURSOR}a\r\nb\r\nc"));
        let mut frames = Frames::new();
        frames.build(&mut term, CELL, true);
        // Reverse video lays out every row.
        term.advance(b"\x1b[?5h");
        assert_eq!(frames.build(&mut term, CELL, true), [true; 3]);
        assert_eq!(frames.build(&mut term, CELL, true), [false; 3]);
        // So do larger cells, whose rows lie lower.
        let large = CellMetrics {
            width: 20,
            height: 40,
            ascent: 30,
        };
        assert_eq!(frames.build(&mut term, large, true), [true; 3]);
        assert_eq!(frames.layout.rows[2].top, 80);
    }

    // Exercises a terminal placed below a strip and right of a margin.
    // Simulates a shell that printed a word in red on a white background
    // and left the cursor on the second row, laid out 5 px from the left
    // and 37 px from the top.
    #[test]
    fn lays_out_the_terminal_at_its_place() {
        let mut term = terminal(4, 2, "\x1b[31;47mab\x1b[m\r\n");
        insta::assert_snapshot!(dump_at(&mut term, false, (5, 37)), @r#"
        background #1d1d20
        fill 5,37 20x20 #deddda
        cursor 5,57 10x1 #81d0ff
        cursor 5,76 10x1 #81d0ff
        cursor 5,58 1x18 #81d0ff
        cursor 14,58 1x18 #81d0ff
        text 0:0 at 5,52 "a" Regular #ed333b
        text 0:1 at 15,52 "b" Regular #ed333b
        "#);
    }

    // Exercises the changes of place that lay out every row.
    // Simulates a terminal that moves down, as below a strip, and then to
    // the side, as inside a margin.
    #[test]
    fn lays_out_every_row_only_when_the_terminal_moves_to_the_side() {
        let mut term = terminal(4, 2, &format!("{HIDE_CURSOR}a\r\nb"));
        let mut frames = Frames::new();
        frames.build(&mut term, CELL, true);
        // Moving down moves the tops of the rows, and lays out none.
        frames.origin = (0, 37);
        assert_eq!(frames.build(&mut term, CELL, true), [false; 2]);
        assert_eq!(frames.layout.rows[1].top, 57);
        // Moving to the side lays out every row, whose cells move with it.
        frames.origin = (12, 37);
        assert_eq!(frames.build(&mut term, CELL, true), [true; 2]);
        assert_eq!(frames.layout.rows[0].texts[0].x, 12);
    }

    // Exercises the offset of a view scrolled by pixels.
    // Simulates a shell that printed five lines on three rows, scrolled
    // back a quarter of a row: the view holds four rows that move up by
    // three quarters of a row, which the cells 20 px tall make 15 px.
    #[test]
    fn moves_the_rows_up_by_the_fraction_of_the_view() {
        let mut term = terminal(4, 3, &format!("{HIDE_CURSOR}a\r\nb\r\nc\r\nd\r\ne"));
        term.scroll_view_by(0.25);
        insta::assert_snapshot!(dump(&mut term, true), @r#"
        background #1d1d20
        offset 15
        text 0:0 at 0,15 "b" Regular #ffffff
        text 1:0 at 0,35 "c" Regular #ffffff
        text 2:0 at 0,55 "d" Regular #ffffff
        text 3:0 at 0,75 "e" Regular #ffffff
        "#);
    }

    // Exercises the rounding of the offset to whole pixels.
    // Simulates cells 20 px and 17 px tall, fractions that round down and
    // up, and fractions out of range, which take the nearest end.
    #[test]
    fn rounds_the_offset_to_whole_pixels() {
        assert_eq!(row_offset(0.0, 20), 0);
        assert_eq!(row_offset(0.74, 20), 15);
        assert_eq!(row_offset(0.5, 17), 9);
        assert_eq!(row_offset(0.47, 17), 8);
        assert_eq!(row_offset(-1.0, 20), 0);
        assert_eq!(row_offset(2.0, 20), 20);
        assert_eq!(row_offset(f32::NAN, 20), 0);
    }

    // Exercises the area that the scene clips to.
    // Simulates a band 100 px wide and 50 px tall, which holds two rows of
    // cells 20 px tall, a band shorter than a row, and cells without a
    // height.
    #[test]
    fn clips_the_scene_to_the_rows_that_fit() {
        // The area takes the whole width and the two rows, not the 10 px
        // below them.
        let band = |width, height| Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        assert_eq!(area(band(100, 50), CELL), band(100, 40));
        // A band shorter than a row keeps its one row, which the band
        // cuts.
        assert_eq!(area(band(100, 15), CELL).height, 20);
        // Cells without a height cut nothing.
        let flat = CellMetrics { height: 0, ..CELL };
        assert_eq!(area(band(100, 50), flat).height, 50);
        // A terminal placed below a strip keeps its place.
        let placed = Area {
            x: 5,
            y: 37,
            ..band(100, 50)
        };
        assert_eq!(
            area(placed, CELL),
            Area {
                height: 40,
                ..placed
            }
        );
    }

    // Exercises the scene with real glyphs.
    // Simulates two red letters and a space at 13 pt in the machine's
    // monospace font, at scale 1; skipped when fontconfig is missing.
    #[test]
    fn places_the_glyphs_of_the_text() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts =
            Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap();
        let cell = fonts.cell(1.0).unwrap();
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[31ma b"));
        let mut snap = snapshot(&mut term);
        let mut view = TerminalView::new(theme());
        let scene = view
            .scene(&snap, &mut fonts, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        // The scene has the given size and the palette's background.
        assert_eq!((scene.width, scene.height), (400, 300));
        assert_eq!(scene.background, theme().palette.background);
        // One row, at the top. One glyph per letter, in red, each near its
        // own cell; the space draws none.
        let red = theme().palette.colors[1];
        assert_eq!(scene.terminals[0].rows.len(), 1);
        let row = scene.terminals[0].rows[0];
        assert_eq!((row.id, row.y), (snap.rows()[0].id(), 0));
        assert_eq!(row.glyphs.len(), 2);
        for (glyph, col) in row.glyphs.iter().zip([0, 2]) {
            assert_eq!(glyph.color, red);
            let left = col * cell.width as i32;
            assert!((left - 1..left + cell.width as i32).contains(&glyph.x));
            assert!((0..cell.height as i32).contains(&glyph.y));
        }
        // The next frame keeps the glyphs of the row, which is not
        // damaged.
        term.snapshot(&mut snap);
        let scene = view
            .scene(&snap, &mut fonts, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        assert!(!scene.terminals[0].rows[0].damaged);
        assert_eq!(scene.terminals[0].rows[0].glyphs.len(), 2);
        let height = scene.terminals[0].rows[0].glyphs[0].bitmap.height;
        // At another scale, the row is placed again with larger glyphs.
        let scene = view
            .scene(&snap, &mut fonts, 2.0, (800, 600), whole(800, 600))
            .unwrap();
        assert!(scene.terminals[0].rows[0].damaged);
        assert!(scene.terminals[0].rows[0].glyphs[0].bitmap.height > height);
    }

    // Exercises a change of the theme.
    // Simulates the desktop switching to the light style while a word in
    // red shows, then a theme change that changes nothing.
    #[test]
    fn lays_out_every_row_in_the_colors_of_a_new_theme() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let mut fonts =
            Fonts::new(&FontSpec::new("monospace", 13.0), RasterKind::default()).unwrap();
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}\x1b[31ma"));
        let mut snap = snapshot(&mut term);
        let mut view = TerminalView::new(theme());
        view.scene(&snap, &mut fonts, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        // The light theme lays out the row again, in its own colors.
        let light = Theme::gnome(ColorScheme::Light, None, false);
        view.set_theme(light.clone());
        term.snapshot(&mut snap);
        let scene = view
            .scene(&snap, &mut fonts, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        assert_eq!(scene.background, light.palette.background);
        assert!(scene.terminals[0].rows[0].damaged);
        assert_eq!(
            scene.terminals[0].rows[0].glyphs[0].color,
            light.palette.colors[1]
        );
        // The same theme again lays out nothing.
        view.set_theme(light);
        term.snapshot(&mut snap);
        let scene = view
            .scene(&snap, &mut fonts, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        assert!(!scene.terminals[0].rows[0].damaged);
    }

    // Exercises the key that each terminal view gives its terminal.
    // Simulates the views of two panes, made one after the other, whose
    // rows share their ids.
    #[test]
    fn gives_each_view_a_key_of_its_own() {
        // Make two views with the same theme.
        let first = TerminalView::new(theme());
        let second = TerminalView::new(theme());
        // Each takes a key that the other does not have.
        assert_ne!(first.key, second.key);
    }

    // Exercises a change of the fonts.
    // Simulates the desktop changing a font setting that leaves the size
    // of the cells as it is, such as the hint style, while a word shows.
    #[test]
    fn lays_out_every_row_with_new_fonts() {
        if Discovery::new().is_err() {
            eprintln!("skipped: fontconfig is not available");
            return;
        }
        let spec = FontSpec::new("monospace", 13.0);
        let mut fonts = Fonts::new(&spec, RasterKind::default()).unwrap();
        let mut term = terminal(4, 1, &format!("{HIDE_CURSOR}a"));
        let mut snap = snapshot(&mut term);
        let mut view = TerminalView::new(theme());
        view.scene(&snap, &mut fonts, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        // New fonts with cells of the same size lay out the row again.
        let mut renewed = Fonts::new(&spec, RasterKind::default()).unwrap();
        assert_eq!(renewed.cell(1.0).unwrap(), fonts.cell(1.0).unwrap());
        term.snapshot(&mut snap);
        let scene = view
            .scene(&snap, &mut renewed, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        assert!(scene.terminals[0].rows[0].damaged);
        // The same fonts again lay out nothing.
        term.snapshot(&mut snap);
        let scene = view
            .scene(&snap, &mut renewed, 1.0, (400, 300), whole(400, 300))
            .unwrap();
        assert!(!scene.terminals[0].rows[0].damaged);
    }
}
