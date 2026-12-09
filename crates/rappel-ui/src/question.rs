use rappel_text::{CellMetrics, Error};

use crate::{
    Area, FontStyle, Fonts, Glyph, Placed, Popup, QuestionColors, Rect, Rgba, Row, Shadow,
    WindowFrame,
    shapes::{Layer, Line, device, measure_in},
};

const MIN_WIDTH: f64 = 300.0;
const MAX_WIDTH: f64 = 372.0;
const RADIUS: f64 = 18.0;
const SIDE: f64 = 24.0;
const TOP: f64 = 32.0;
const BELOW_HEADING: f64 = 10.0;
const ABOVE_LIST: f64 = 18.0;
const BELOW_MESSAGE: f64 = 9.0;
const ABOVE_BUTTONS: f64 = 12.0;
const BUTTON: f64 = 44.0;
const BUTTON_GAP: f64 = 12.0;
const BUTTON_RADIUS: f64 = 12.0;
const BOTTOM: f64 = 24.0;
const CARD_RADIUS: f64 = 12.0;
const ROW: f64 = 50.0;
const ROW_SIDE: f64 = 12.0;
const ROW_PADDING: f64 = 6.0;
const ROW_GAP: f64 = 3.0;
const LINE: f64 = 1.0;
const FOCUS: f64 = 2.0;
const HEADING: f64 = 1.36;
const SMALLER: f64 = 1.0 / 1.2;
const BODY_LINE: f64 = 1.4;
const FADE: f64 = 18.0;
const ROOM: f64 = 1024.0;
const DPI: f64 = 96.0;
const PADDING_X: [f64; 4] = [720.0, 30.0, 1440.0, 120.0];
const PADDING_Y: [f64; 4] = [720.0, 20.0, 1440.0, 120.0];
const CANCEL: &str = "Cancel";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuestionRow {
    pub title: String,
    pub subtitle: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Question {
    pub heading: String,
    pub body: String,
    pub confirm: String,
    pub rows: Vec<QuestionRow>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    Cancel,
    Confirm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuestionHit {
    Response(Response),
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Metrics {
    sp: f64,
    heading: CellMetrics,
    body: CellMetrics,
    small: CellMetrics,
    widths: [i32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Geometry {
    scale: f64,
    dialog: Area,
    heading: i32,
    body: i32,
    body_height: i32,
    list: i32,
    row: i32,
    shown: usize,
    cut: bool,
    cancel: Area,
    confirm: Area,
}

impl Geometry {
    fn new(scale: f64, bounds: Area, metrics: &Metrics, rows: usize) -> Geometry {
        let px = |logical: f64| device(logical, scale);
        let side = px(SIDE);
        let pad = |[from, low, to, high]: [f64; 4], size: u32| {
            let logical = f64::from(size) / scale;
            px(low + (high - low) * ((logical - from) / (to - from)).max(0.0))
        };
        let wanted = (metrics.widths[0] + 2 * side)
            .max(px(MIN_WIDTH * metrics.sp))
            .min(px(MAX_WIDTH * metrics.sp));
        let room = bounds.width as i32 - 2 * pad(PADDING_X, bounds.width);
        let width = wanted.min(room).max(0);
        let body_height = (BODY_LINE * f64::from(metrics.body.height)).ceil() as i32;
        let text = metrics.body.height as i32 + px(ROW_GAP) + metrics.small.height as i32;
        let row = px(ROW).max(text + 2 * px(ROW_PADDING));
        let line = px(LINE).max(1);
        let base = px(TOP)
            + metrics.heading.height as i32
            + px(BELOW_HEADING)
            + body_height
            + px(BELOW_MESSAGE)
            + px(ABOVE_BUTTONS)
            + px(BUTTON)
            + px(BOTTOM);
        let list = |count: usize| match i32::try_from(count) {
            Ok(0) => 0,
            Ok(count) => px(ABOVE_LIST) + count * row + (count - 1) * line,
            Err(_) => i32::MAX / 2,
        };
        let limit = bounds.height as i32 - 2 * pad(PADDING_Y, bounds.height);
        let shown = (0..=rows)
            .rev()
            .find(|&count| base + list(count) <= limit)
            .unwrap_or(0);
        let height = base + list(shown);
        let x = bounds.x + (bounds.width as i32 - width) / 2;
        let y = bounds.y + ((bounds.height as i32 - height) / 2).max(0);
        let heading = y + px(TOP);
        let body = heading + metrics.heading.height as i32 + px(BELOW_HEADING);
        let top = y + height - px(BOTTOM) - px(BUTTON);
        let inner = width - 2 * side;
        let first = (inner - px(BUTTON_GAP)) / 2;
        let area = |x: i32, width: i32| Area {
            x,
            y: top,
            width: width.max(0) as u32,
            height: px(BUTTON).max(0) as u32,
        };
        Geometry {
            scale,
            dialog: Area {
                x,
                y,
                width: width as u32,
                height: height.max(0) as u32,
            },
            heading,
            body,
            body_height,
            list: body + body_height + px(ABOVE_LIST),
            row,
            shown,
            cut: shown < rows,
            cancel: area(x + side, first),
            confirm: area(
                x + side + first + px(BUTTON_GAP),
                inner - first - px(BUTTON_GAP),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct State {
    focus: Option<Response>,
    keyed: bool,
    hover: Option<Response>,
    pressed: Option<Response>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Heading,
    Body,
    Button(Response),
    Title(usize),
    Subtitle(usize),
    More,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Text {
    kind: Kind,
    x: i32,
    baseline: i32,
    end: i32,
}

#[derive(Default)]
struct Layout {
    shapes: Layer,
    texts: Vec<Text>,
}

impl Layout {
    fn build(
        &mut self,
        colors: &QuestionColors,
        state: State,
        geometry: &Geometry,
        metrics: &Metrics,
    ) {
        self.shapes.clear();
        self.texts.clear();
        let scale = geometry.scale;
        let px = |logical: f64| device(logical, scale);
        let dialog = geometry.dialog;
        let (x, y) = (dialog.x, dialog.y);
        let (width, height) = (dialog.width as i32, dialog.height as i32);
        self.shapes
            .rounded((x, y), (width, height), px(RADIUS), colors.background);
        let side = px(SIDE);
        let (left, right) = (x + side, x + width - side);
        let centered = |kind: Kind, width: i32, (left, right): (i32, i32), baseline: i32| Text {
            kind,
            x: left + ((right - left - width) / 2).max(0),
            baseline,
            end: right,
        };
        let heading = geometry.heading + metrics.heading.ascent as i32;
        self.texts.push(centered(
            Kind::Heading,
            metrics.widths[0],
            (left, right),
            heading,
        ));
        let leading = (geometry.body_height - metrics.body.height as i32) / 2;
        let body = geometry.body + leading + metrics.body.ascent as i32;
        self.texts
            .push(centered(Kind::Body, metrics.widths[1], (left, right), body));
        if geometry.shown > 0 {
            self.card(colors, geometry, metrics, (left, right));
        }
        for (response, area, width) in [
            (Response::Cancel, geometry.cancel, metrics.widths[2]),
            (Response::Confirm, geometry.confirm, metrics.widths[3]),
        ] {
            let buttons = match response {
                Response::Cancel => colors.button,
                Response::Confirm => colors.destructive_button,
            };
            let fill = if state.pressed == Some(response) {
                buttons.active
            } else if state.hover == Some(response) {
                buttons.hover
            } else {
                buttons.rest
            };
            let ring = match (state.keyed && state.focus == Some(response), response) {
                (true, Response::Cancel) => Some((px(FOCUS), colors.focus)),
                (true, Response::Confirm) => Some((px(FOCUS), colors.destructive_focus)),
                (false, _) => Some((px(LINE).max(1), buttons.ring)),
            };
            let at = (area.x, area.y);
            let size = (area.width as i32, area.height as i32);
            ringed(
                &mut self.shapes,
                (at, size),
                px(BUTTON_RADIUS),
                [fill, colors.background],
                ring,
            );
            let middle = (size.1 - metrics.body.height as i32) / 2 + metrics.body.ascent as i32;
            self.texts.push(centered(
                Kind::Button(response),
                width,
                (area.x, area.x + size.0),
                area.y + middle,
            ));
        }
    }

    fn card(
        &mut self,
        colors: &QuestionColors,
        geometry: &Geometry,
        metrics: &Metrics,
        (left, right): (i32, i32),
    ) {
        let px = |logical: f64| device(logical, geometry.scale);
        let line = px(LINE).max(1);
        let count = i32::try_from(geometry.shown).unwrap_or(i32::MAX);
        let height = count * geometry.row + (count - 1) * line;
        let top = geometry.list;
        let radius = px(CARD_RADIUS);
        let width = right - left;
        self.shapes.rounded(
            (left - line, top - line),
            (width + 2 * line, height + 2 * line),
            radius + line,
            colors.card_ring,
        );
        self.shapes
            .rounded((left, top), (width, height), radius, colors.background);
        self.shapes
            .rounded((left, top), (width, height), radius, colors.card);
        let text = metrics.body.height as i32 + px(ROW_GAP) + metrics.small.height as i32;
        let (start, end) = (left + px(ROW_SIDE), right - px(ROW_SIDE));
        for place in 0..geometry.shown {
            let row_top = top + i32::try_from(place).unwrap_or(i32::MAX) * (geometry.row + line);
            if place > 0 {
                self.shapes
                    .fill((left, row_top - line), (width, line), colors.separator);
            }
            let first = row_top + (geometry.row - text) / 2;
            let title = first + metrics.body.ascent as i32;
            if geometry.cut && place + 1 == geometry.shown {
                let middle = row_top + (geometry.row - metrics.body.height as i32) / 2;
                self.texts.push(Text {
                    kind: Kind::More,
                    x: start,
                    baseline: middle + metrics.body.ascent as i32,
                    end,
                });
                continue;
            }
            self.texts.push(Text {
                kind: Kind::Title(place),
                x: start,
                baseline: title,
                end,
            });
            let below = first + metrics.body.height as i32 + px(ROW_GAP);
            self.texts.push(Text {
                kind: Kind::Subtitle(place),
                x: start,
                baseline: below + metrics.small.ascent as i32,
                end,
            });
        }
    }
}

pub struct QuestionView {
    question: Question,
    colors: QuestionColors,
    state: State,
    geometry: Option<Geometry>,
    measured: Option<(u64, f64, Metrics)>,
    shown: Option<u64>,
    damaged: bool,
    fresh: bool,
    layout: Layout,
    glyphs: Vec<Glyph>,
    placed: Vec<Placed>,
    dimming: [Rect; 1],
    shadows: [Shadow; 3],
}

impl QuestionView {
    pub fn new(colors: QuestionColors) -> Self {
        QuestionView {
            question: Question::default(),
            colors,
            state: State::default(),
            geometry: None,
            measured: None,
            shown: None,
            damaged: true,
            fresh: true,
            layout: Layout::default(),
            glyphs: Vec::new(),
            placed: Vec::new(),
            dimming: [Rect {
                x: 0,
                y: 0,
                width: 0,
                height: 0,
                color: colors.dimming,
            }],
            shadows: shadows(1.0, &colors),
        }
    }

    pub fn open(&mut self, question: Question, keyed: bool) {
        self.question = question;
        self.state = State {
            focus: Some(Response::Cancel),
            keyed,
            hover: None,
            pressed: None,
        };
        self.geometry = None;
        self.measured = None;
        self.damaged = true;
    }

    pub fn set_colors(&mut self, colors: QuestionColors) {
        self.damaged |= self.colors != colors;
        self.colors = colors;
    }

    pub fn move_focus(&mut self) {
        let focus = match self.state.focus {
            Some(Response::Cancel) => Response::Confirm,
            Some(Response::Confirm) | None => Response::Cancel,
        };
        self.set_state(State {
            focus: Some(focus),
            keyed: true,
            ..self.state
        });
    }

    pub fn focused(&self) -> Option<Response> {
        self.state.focus
    }

    pub fn set_keyed(&mut self, keyed: bool) {
        self.set_state(State {
            keyed,
            ..self.state
        });
    }

    pub fn set_hover(&mut self, hover: Option<Response>) {
        self.set_state(State {
            hover,
            ..self.state
        });
    }

    pub fn set_pressed(&mut self, pressed: Option<Response>) {
        self.set_state(State {
            pressed,
            focus: pressed.or(self.state.focus),
            ..self.state
        });
    }

    pub fn pressed(&self) -> Option<Response> {
        self.state.pressed
    }

    pub fn hit(&self, (x, y): (i32, i32)) -> Option<QuestionHit> {
        let geometry = self.geometry?;
        let inside = |area: Area| {
            x >= area.x
                && x < area.x + area.width as i32
                && y >= area.y
                && y < area.y + area.height as i32
        };
        if inside(geometry.cancel) {
            Some(QuestionHit::Response(Response::Cancel))
        } else if inside(geometry.confirm) {
            Some(QuestionHit::Response(Response::Confirm))
        } else {
            inside(geometry.dialog).then_some(QuestionHit::Inside)
        }
    }

    pub fn lay_out(&mut self, fonts: &mut Fonts, scale: f64, bounds: Area) -> Result<(), Error> {
        let metrics = self.measure(fonts, scale)?;
        let geometry = Geometry::new(scale, bounds, &metrics, self.question.rows.len());
        self.damaged |= self.geometry != Some(geometry) || self.shown != Some(fonts.id());
        self.geometry = Some(geometry);
        self.dimming[0] = Rect {
            x: bounds.x,
            y: bounds.y,
            width: bounds.width,
            height: bounds.height,
            color: self.colors.dimming,
        };
        self.shadows = shadows(scale, &self.colors);
        self.fresh = self.damaged;
        if self.damaged {
            self.damaged = false;
            self.shown = Some(fonts.id());
            self.layout
                .build(&self.colors, self.state, &geometry, &metrics);
            self.place(fonts, scale);
        }
        Ok(())
    }

    pub fn dimming(&self) -> Row<'_> {
        Row {
            id: 14,
            y: 0,
            damaged: self.fresh,
            backgrounds: &self.dimming,
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        }
    }

    pub fn popup(&self) -> Popup<'_> {
        let scale = self.geometry.map_or(1.0, |geometry| geometry.scale);
        Popup {
            frame: WindowFrame {
                area: self
                    .geometry
                    .map_or(Area::default(), |geometry| geometry.dialog),
                radius: device(RADIUS, scale).max(0) as u32,
                shadows: &self.shadows,
                outline: Some((device(LINE, scale).max(1) as u32, self.colors.outline)),
            },
            rows: vec![
                Row {
                    id: 12,
                    y: 0,
                    damaged: self.fresh,
                    backgrounds: &self.layout.shapes.fills,
                    corners: &self.layout.shapes.corners,
                    rings: &self.layout.shapes.rings,
                    glyphs: &[],
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
                Row {
                    id: 13,
                    y: 0,
                    damaged: self.fresh,
                    backgrounds: &[],
                    corners: &[],
                    rings: &[],
                    glyphs: &self.glyphs,
                    decorations: &[],
                    graphs: &[],
                    samples: &[],
                },
            ],
        }
    }

    fn set_state(&mut self, state: State) {
        self.damaged |= self.state != state;
        self.state = state;
    }

    fn measure(&mut self, fonts: &mut Fonts, scale: f64) -> Result<Metrics, Error> {
        let id = fonts.id();
        if let Some((kept, at, metrics)) = self.measured
            && kept == id
            && at == scale
        {
            return Ok(metrics);
        }
        let mut width = |scale: f64, style: FontStyle, text: &str| {
            measure_in(fonts, scale, style, text, ROOM, &mut self.placed).ceil() as i32
        };
        let widths = [
            width(scale * HEADING, FontStyle::Bold, &self.question.heading),
            width(scale, FontStyle::Regular, &self.question.body),
            width(scale, FontStyle::Bold, CANCEL),
            width(scale, FontStyle::Bold, &self.question.confirm),
        ];
        let metrics = Metrics {
            sp: fonts.spec().dpi / DPI,
            heading: fonts.cell(scale * HEADING)?,
            body: fonts.cell(scale)?,
            small: fonts.cell(scale * SMALLER)?,
            widths,
        };
        self.measured = Some((id, scale, metrics));
        Ok(metrics)
    }

    fn place(&mut self, fonts: &mut Fonts, scale: f64) {
        self.glyphs.clear();
        let fade = device(FADE, scale).max(1);
        let hidden = self.question.rows.len() + 1
            - self
                .geometry
                .map_or(self.question.rows.len() + 1, |geometry| geometry.shown);
        let more = format!("and {hidden} more");
        for text in &self.layout.texts {
            let row = |place: usize| self.question.rows.get(place);
            let (words, color, at, style) = match text.kind {
                Kind::Heading => (
                    self.question.heading.as_str(),
                    self.colors.foreground,
                    scale * HEADING,
                    FontStyle::Bold,
                ),
                Kind::Body => (
                    self.question.body.as_str(),
                    self.colors.foreground,
                    scale,
                    FontStyle::Regular,
                ),
                Kind::Button(Response::Cancel) => {
                    (CANCEL, self.colors.foreground, scale, FontStyle::Bold)
                }
                Kind::Button(Response::Confirm) => (
                    self.question.confirm.as_str(),
                    self.colors.destructive,
                    scale,
                    FontStyle::Bold,
                ),
                Kind::Title(place) => (
                    row(place).map_or("", |row| row.title.as_str()),
                    self.colors.foreground,
                    scale,
                    FontStyle::Regular,
                ),
                Kind::Subtitle(place) => (
                    row(place).map_or("", |row| row.subtitle.as_str()),
                    self.colors.subtitle,
                    scale * SMALLER,
                    FontStyle::Regular,
                ),
                Kind::More => (
                    more.as_str(),
                    self.colors.subtitle,
                    scale,
                    FontStyle::Regular,
                ),
            };
            let line = Line {
                x: text.x,
                baseline: text.baseline,
                end: text.end,
                color,
                fade,
            };
            line.place_in(fonts, at, style, words, &mut self.placed, &mut self.glyphs);
        }
    }
}

fn ringed(
    layer: &mut Layer,
    (at, size): ((i32, i32), (i32, i32)),
    radius: i32,
    [fill, background]: [Rgba; 2],
    ring: Option<(i32, Rgba)>,
) {
    layer.rounded(at, size, radius, fill);
    let Some((width, color)) = ring.filter(|(width, color)| *width > 0 && color.a > 0) else {
        return;
    };
    layer.rounded(at, size, radius, color);
    let inner = (at.0 + width, at.1 + width);
    let within = (size.0 - 2 * width, size.1 - 2 * width);
    layer.rounded(inner, within, radius - width, background);
    layer.rounded(inner, within, radius - width, fill);
}

fn shadows(scale: f64, colors: &QuestionColors) -> [Shadow; 3] {
    let shade = |blur: f64, spread: f64, color: Rgba| Shadow {
        down: 0.0,
        blur: (blur * scale) as f32,
        spread: (spread * scale) as f32,
        color,
    };
    let dark = |alpha: f64| Rgba {
        a: (alpha * 255.0).round() as u8,
        ..Rgba::opaque(0, 0, 6)
    };
    [
        shade(14.0, 2.0, dark(0.03)),
        shade(5.0, 2.0, dark(0.1)),
        shade(0.0, 1.0, colors.edge),
    ]
}

#[cfg(test)]
mod tests {
    use std::fmt::Write;

    use rappel_text::{Discovery, RasterKind};
    use rappel_vt::ColorScheme;

    use super::*;
    use crate::{FontSpec, Theme};

    const METRICS: Metrics = Metrics {
        sp: 1.0,
        heading: CellMetrics {
            width: 11,
            height: 24,
            ascent: 19,
        },
        body: CellMetrics {
            width: 8,
            height: 18,
            ascent: 14,
        },
        small: CellMetrics {
            width: 7,
            height: 15,
            ascent: 12,
        },
        widths: [120, 220, 50, 45],
    };
    const BAND: Area = Area {
        x: 0,
        y: 0,
        width: 800,
        height: 441,
    };

    fn colors(high_contrast: bool) -> QuestionColors {
        Theme::gnome(ColorScheme::Dark, None, high_contrast).question
    }

    fn question(rows: usize) -> Question {
        Question {
            heading: "Close Tab?".to_owned(),
            body: "Some processes are still running.".to_owned(),
            confirm: "Close".to_owned(),
            rows: (0..rows)
                .map(|row| QuestionRow {
                    title: format!("sleep {row}"),
                    subtitle: format!("Process {row}"),
                })
                .collect(),
        }
    }

    fn view(rows: usize, keyed: bool) -> QuestionView {
        let mut view = QuestionView::new(colors(false));
        view.open(question(rows), keyed);
        view
    }

    fn hex(color: Rgba) -> String {
        let mut out = format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b);
        if color.a != u8::MAX {
            write!(out, "/{:02x}", color.a).unwrap();
        }
        out
    }

    fn lay_out(view: &mut QuestionView) -> Layout {
        let geometry = Geometry::new(1.0, BAND, &METRICS, view.question.rows.len());
        view.geometry = Some(geometry);
        let mut layout = Layout::default();
        layout.build(&view.colors, view.state, &geometry, &METRICS);
        layout
    }

    fn dump(view: &mut QuestionView) -> String {
        let layout = lay_out(view);
        let mut out = String::new();
        for rect in &layout.shapes.fills {
            let (x, y, color) = (rect.x, rect.y, hex(rect.color));
            writeln!(out, "fill {x},{y} {}x{} {color}", rect.width, rect.height).unwrap();
        }
        for corner in &layout.shapes.corners {
            let (x, y, color) = (corner.x, corner.y, hex(corner.color));
            let (radius, center) = (corner.radius, corner.center);
            writeln!(out, "corner {x},{y} r{radius} {center:?} {color}").unwrap();
        }
        for text in &layout.texts {
            let (kind, x, baseline, end) = (text.kind, text.x, text.baseline, text.end);
            writeln!(out, "text {kind:?} at {x},{baseline} until {end}").unwrap();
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

    // Exercises the layout of the question.
    // Simulates a question about one busy tab in a band of 800 by 441 px,
    // with a heading 120 px wide, opened by the pointer.
    #[test]
    fn lays_out_the_question_in_the_middle_of_the_band() {
        let mut view = view(1, false);
        // The question takes the 300 px of an alert dialog, since its
        // heading needs less, in the middle of the band. Below the heading
        // and the body, 18 px down, a card holds a row of 50 px, and below
        // it two buttons of 44 px share the width, 12 px apart, 24 px from
        // the edges. The labels are centered in the buttons, and the rows
        // start 12 px into the card. No focus ring shows without a key.
        insta::assert_snapshot!(dump(&mut view), @r"
        fill 268,96 264x249 #36363a
        fill 250,114 18x213 #36363a
        fill 532,114 18x213 #36363a
        fill 286,205 228x52 #000006/08
        fill 273,218 13x26 #000006/08
        fill 514,218 13x26 #000006/08
        fill 286,206 228x50 #36363a
        fill 274,218 12x26 #36363a
        fill 514,218 12x26 #36363a
        fill 286,206 228x50 #ffffff/14
        fill 274,218 12x26 #ffffff/14
        fill 514,218 12x26 #ffffff/14
        fill 286,277 96x44 #ffffff/1a
        fill 274,289 12x20 #ffffff/1a
        fill 382,289 12x20 #ffffff/1a
        fill 418,277 96x44 #ff938c/26
        fill 406,289 12x20 #ff938c/26
        fill 514,289 12x20 #ff938c/26
        corner 250,96 r18 BottomRight #36363a
        corner 532,96 r18 BottomLeft #36363a
        corner 250,327 r18 TopRight #36363a
        corner 532,327 r18 TopLeft #36363a
        corner 273,205 r13 BottomRight #000006/08
        corner 514,205 r13 BottomLeft #000006/08
        corner 273,244 r13 TopRight #000006/08
        corner 514,244 r13 TopLeft #000006/08
        corner 274,206 r12 BottomRight #36363a
        corner 514,206 r12 BottomLeft #36363a
        corner 274,244 r12 TopRight #36363a
        corner 514,244 r12 TopLeft #36363a
        corner 274,206 r12 BottomRight #ffffff/14
        corner 514,206 r12 BottomLeft #ffffff/14
        corner 274,244 r12 TopRight #ffffff/14
        corner 514,244 r12 TopLeft #ffffff/14
        corner 274,277 r12 BottomRight #ffffff/1a
        corner 382,277 r12 BottomLeft #ffffff/1a
        corner 274,309 r12 TopRight #ffffff/1a
        corner 382,309 r12 TopLeft #ffffff/1a
        corner 406,277 r12 BottomRight #ff938c/26
        corner 514,277 r12 BottomLeft #ff938c/26
        corner 406,309 r12 TopRight #ff938c/26
        corner 514,309 r12 TopLeft #ff938c/26
        text Heading at 340,147 until 526
        text Body at 290,180 until 526
        text Title(0) at 286,227 until 514
        text Subtitle(0) at 286,246 until 514
        text Button(Cancel) at 309,304 until 394
        text Button(Confirm) at 443,304 until 526
        ");
    }

    // Exercises a question about more busy tabs than the band can hold.
    // Simulates four busy tabs, whose card leaves the band less than 20 px
    // above and below the question, and three, which fit.
    #[test]
    fn leaves_out_the_rows_that_do_not_fit() {
        // Four rows leave out one, and the last row shown counts the two
        // rows that it stands for.
        let mut four = view(4, false);
        let layout = lay_out(&mut four);
        let geometry = four.geometry.unwrap();
        assert_eq!((geometry.shown, geometry.cut), (3, true));
        let kinds: Vec<Kind> = layout.texts.iter().map(|text| text.kind).collect();
        assert!(kinds.contains(&Kind::Title(1)));
        assert!(!kinds.contains(&Kind::Title(2)));
        assert!(kinds.contains(&Kind::More));
        // Three rows fit whole.
        let mut three = view(3, false);
        lay_out(&mut three);
        let geometry = three.geometry.unwrap();
        assert_eq!((geometry.shown, geometry.cut), (3, false));
        assert_eq!(geometry.dialog.height, 181 + 18 + 3 * 50 + 2);
    }

    // Exercises what the pointer hits.
    // Simulates the pointer over each button, over the card, and over the
    // band outside the question.
    #[test]
    fn finds_the_button_under_the_pointer() {
        let mut view = view(1, false);
        lay_out(&mut view);
        let cancel = Some(QuestionHit::Response(Response::Cancel));
        let confirm = Some(QuestionHit::Response(Response::Confirm));
        assert_eq!(view.hit((300, 300)), cancel);
        assert_eq!(view.hit((450, 300)), confirm);
        assert_eq!(view.hit((300, 230)), Some(QuestionHit::Inside));
        assert_eq!(view.hit((240, 230)), None);
        assert_eq!(view.hit((300, 40)), None);
    }

    // Exercises the focus of the buttons.
    // Simulates the question opened by a key, Tab pressed twice, and a
    // press of the pointer on Close.
    #[test]
    fn moves_the_focus_between_the_buttons() {
        let ringed = |view: &mut QuestionView, color: Rgba| {
            lay_out(view)
                .shapes
                .fills
                .iter()
                .any(|fill| fill.color == color)
        };
        let colors = colors(false);
        // The focus starts on Cancel, ringed since a key opened the
        // question.
        let mut view = view(1, true);
        assert_eq!(view.focused(), Some(Response::Cancel));
        assert!(ringed(&mut view, colors.focus));
        // Tab moves it to Close, ringed in its own color, and back.
        view.move_focus();
        assert_eq!(view.focused(), Some(Response::Confirm));
        assert!(ringed(&mut view, colors.destructive_focus));
        assert!(!ringed(&mut view, colors.focus));
        view.move_focus();
        assert_eq!(view.focused(), Some(Response::Cancel));
        // A press takes the focus to its button, and without a key since,
        // no ring shows.
        view.set_keyed(false);
        view.set_pressed(Some(Response::Confirm));
        assert_eq!(view.focused(), Some(Response::Confirm));
        assert!(!ringed(&mut view, colors.destructive_focus));
        assert!(ringed(&mut view, colors.destructive_button.active));
    }

    // Exercises the glyphs, the frame and the dimming of the question.
    // Simulates the question laid out in the interface font; skipped when
    // fontconfig is missing.
    #[test]
    fn places_the_text_over_a_dimmed_band() {
        let Some(mut fonts) = fonts() else {
            return;
        };
        let mut view = view(1, false);
        view.lay_out(&mut fonts, 1.0, BAND).unwrap();
        // The dimming covers the band, under the frame of an alert dialog
        // with its corners, shadows and outline.
        let dimming = view.dimming();
        assert_eq!(dimming.backgrounds[0].width, BAND.width);
        assert_eq!(dimming.backgrounds[0].color, colors(false).dimming);
        let popup = view.popup();
        assert_eq!(popup.frame.radius, 18);
        assert_eq!(popup.frame.shadows.len(), 3);
        assert_eq!(popup.frame.outline, Some((1, colors(false).outline)));
        // Close takes the destructive color, the subtitle the dimmed one,
        // and the rest the foreground.
        let [_, content] = popup.rows.as_slice() else {
            panic!("the question has {} rows", popup.rows.len());
        };
        let count = |color: Rgba| {
            content
                .glyphs
                .iter()
                .filter(|glyph| glyph.color == color)
                .count()
        };
        assert_eq!(count(colors(false).destructive), "Close".len());
        assert_eq!(count(colors(false).subtitle), "Process 0".len());
        assert_eq!(
            count(colors(false).foreground),
            "Close Tab?Some processes are still running.Cancelsleep 0".len()
        );
    }
}
