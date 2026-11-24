use skrifa::{
    DrawMemory, GlyphId, PathSink, ScalerFont,
    font::glyph::color::{
        Brush, Color, ColorGlyph, ColorStop, CompositeMode, Extend, PaintSink, Palette, PaletteType,
    },
    raw::types::{BoundingBox, Matrix, Point},
};
use zeno::{Command, Mask, Vector};

use crate::{
    Bitmap, Error, Face, Format,
    color::{self, MAX_SIDE},
    errors::kind::*,
    raster::Room,
};

const MAX_PIXELS: f64 = 131_072.0;
const MAX_LAYERS: usize = 16;
const BUDGET: u64 = 1 << 26;
const LIMIT: f64 = 8192.0;
const OPAQUE: u8 = u8::MAX;
const FLAT: f64 = 1e-9;

type Pixel = [f32; 4];

pub(crate) fn render(
    face: &Face,
    glyph: u32,
    pixels: f64,
    room: Option<Room>,
) -> Option<Result<Bitmap, Error>> {
    if !face.has_color_layers() {
        return None;
    }
    let glyphs = face.font().color_glyphs();
    let color = glyphs.get(GlyphId::new(glyph))?;
    Some(paint(face, &color, pixels, room))
}

fn paint(
    face: &Face,
    glyph: &ColorGlyph,
    pixels: f64,
    room: Option<Room>,
) -> Result<Bitmap, Error> {
    let id = glyph.glyph().to_u32();
    let extents = glyph.extents().map_err(|error| {
        tracing::trace!(%error, glyph = id, "a color glyph cannot be measured");
        BAD_PAINT
    })?;
    let ink = [
        extents.x_bearing,
        extents.y_bearing,
        extents.width,
        extents.height,
    ]
    .map(f64::from);
    let units = f64::from(face.font().units_per_em().max(1));
    let Some(frame) = Frame::new(ink, pixels / units, room) else {
        return Ok(Bitmap::empty(Format::Color));
    };
    let palette = face.font().palettes().get(0);
    let mut painter = Painter::new(face, palette, &frame);
    if let Err(error) = glyph.paint(&mut painter) {
        tracing::trace!(%error, glyph = id, "a color glyph cannot be painted");
        return BAD_PAINT.into();
    }
    if painter.failed {
        tracing::trace!(glyph = id, "a color glyph asks for more than rappel paints");
        return BAD_PAINT.into();
    }
    let (left, top) = match room {
        Some(room) => color::within(frame.width, frame.height, frame.left, frame.top, room),
        None => (frame.left, frame.top),
    };
    Ok(Bitmap {
        format: Format::Color,
        width: frame.width,
        height: frame.height,
        left: left.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        top: top.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
        data: painter.finish(),
    })
}

#[derive(Debug, PartialEq)]
struct Frame {
    width: u32,
    height: u32,
    left: i64,
    top: i64,
    root: Affine,
}

impl Frame {
    fn new([left, top, width, height]: [f64; 4], scale: f64, room: Option<Room>) -> Option<Self> {
        if ![left, top, width, height, scale]
            .iter()
            .all(|v| v.is_finite())
            || width <= 0.0
            || height <= 0.0
        {
            return None;
        }
        let mut scale = room.map_or(scale, |room| {
            scale
                .min(f64::from(room.width) / width)
                .min(f64::from(room.height) / height)
        });
        let area = width * height * scale * scale;
        if area > MAX_PIXELS {
            scale *= (MAX_PIXELS / area).sqrt();
        }
        let side = f64::from(MAX_SIDE);
        scale = scale.min(side / width).min(side / height);
        if scale <= 0.0 || !scale.is_finite() {
            return None;
        }
        let size = |extent: f64, limit: Option<u32>| {
            let pixels = (extent * scale).ceil().max(1.0) as u32;
            limit.map_or(pixels, |limit| pixels.min(limit))
        };
        let width_px = size(width, room.map(|room| room.width));
        let height_px = size(height, room.map(|room| room.height));
        if width_px == 0 || height_px == 0 {
            return None;
        }
        Some(Frame {
            width: width_px,
            height: height_px,
            left: (left * scale).round() as i64,
            top: (top * scale).round() as i64,
            root: Affine {
                xx: scale,
                yx: 0.0,
                xy: 0.0,
                yy: -scale,
                dx: -left * scale,
                dy: top * scale,
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Affine {
    xx: f64,
    yx: f64,
    xy: f64,
    yy: f64,
    dx: f64,
    dy: f64,
}

impl Affine {
    fn then(self, inner: Affine) -> Affine {
        Affine {
            xx: self.xx * inner.xx + self.xy * inner.yx,
            yx: self.yx * inner.xx + self.yy * inner.yx,
            xy: self.xx * inner.xy + self.xy * inner.yy,
            yy: self.yx * inner.xy + self.yy * inner.yy,
            dx: self.xx * inner.dx + self.xy * inner.dy + self.dx,
            dy: self.yx * inner.dx + self.yy * inner.dy + self.dy,
        }
    }

    fn apply(self, x: f64, y: f64) -> (f64, f64) {
        (
            self.xx * x + self.xy * y + self.dx,
            self.yx * x + self.yy * y + self.dy,
        )
    }
}

impl Affine {
    fn invert(self) -> Option<Affine> {
        let det = self.xx * self.yy - self.xy * self.yx;
        if !det.is_finite() || det.abs() < FLAT {
            return None;
        }
        let (xx, xy, yx, yy) = (self.yy / det, -self.xy / det, -self.yx / det, self.xx / det);
        Some(Affine {
            xx,
            yx,
            xy,
            yy,
            dx: -(xx * self.dx + xy * self.dy),
            dy: -(yx * self.dx + yy * self.dy),
        })
    }
}

impl From<Matrix<f32>> for Affine {
    fn from(matrix: Matrix<f32>) -> Self {
        Affine {
            xx: f64::from(matrix.xx),
            yx: f64::from(matrix.yx),
            xy: f64::from(matrix.xy),
            yy: f64::from(matrix.yy),
            dx: f64::from(matrix.dx),
            dy: f64::from(matrix.dy),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
}

impl Area {
    const EMPTY: Area = Area {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };

    fn around(min: [f64; 2], max: [f64; 2], within: Area) -> Area {
        let low = |v: f64, lo: u32, hi: u32| (v.floor().max(0.0) as u32).clamp(lo, hi);
        let high = |v: f64, lo: u32, hi: u32| (v.ceil().max(0.0) as u32).clamp(lo, hi);
        let area = Area {
            x0: low(min[0], within.x0, within.x1),
            y0: low(min[1], within.y0, within.y1),
            x1: high(max[0], within.x0, within.x1),
            y1: high(max[1], within.y0, within.y1),
        };
        match area.is_empty() {
            true => Area::EMPTY,
            false => area,
        }
    }

    fn is_empty(self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }

    fn width(self) -> u32 {
        self.x1.saturating_sub(self.x0)
    }

    fn height(self) -> u32 {
        self.y1.saturating_sub(self.y0)
    }

    fn size(self) -> u64 {
        u64::from(self.width()) * u64::from(self.height())
    }
}

struct Clip {
    area: Area,
    mask: Vec<u8>,
}

impl Clip {
    fn at(&self, x: u32, y: u32) -> u8 {
        let area = self.area;
        if x < area.x0 || x >= area.x1 || y < area.y0 || y >= area.y1 {
            return 0;
        }
        let at = (y - area.y0) as usize * area.width() as usize + (x - area.x0) as usize;
        self.mask.get(at).copied().unwrap_or(0)
    }
}

struct Path {
    commands: Vec<Command>,
    transform: Affine,
    finite: bool,
    min: [f64; 2],
    max: [f64; 2],
}

impl Path {
    fn new(transform: Affine) -> Self {
        Path {
            commands: Vec::new(),
            transform,
            finite: true,
            min: [f64::MAX; 2],
            max: [f64::MIN; 2],
        }
    }

    fn point(&mut self, x: f32, y: f32) -> Vector {
        let (x, y) = self.transform.apply(f64::from(x), f64::from(y));
        if !(x.is_finite() && y.is_finite() && x.abs() <= LIMIT && y.abs() <= LIMIT) {
            self.finite = false;
            return Vector::ZERO;
        }
        self.min = [self.min[0].min(x), self.min[1].min(y)];
        self.max = [self.max[0].max(x), self.max[1].max(y)];
        Vector::new(x as f32, y as f32)
    }
}

impl PathSink for Path {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.point(x, y);
        self.commands.push(Command::MoveTo(p));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.point(x, y);
        self.commands.push(Command::LineTo(p));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let c = self.point(cx0, cy0);
        let p = self.point(x, y);
        self.commands.push(Command::QuadTo(c, p));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let c0 = self.point(cx0, cy0);
        let c1 = self.point(cx1, cy1);
        let p = self.point(x, y);
        self.commands.push(Command::CurveTo(c0, c1, p));
    }

    fn close(&mut self) {
        self.commands.push(Command::Close);
    }
}

struct Painter<'a> {
    scaler: ScalerFont,
    palette: &'a [Color],
    foreground: Pixel,
    width: u32,
    height: u32,
    transforms: Vec<Affine>,
    clips: Vec<Clip>,
    layers: Vec<Vec<Pixel>>,
    budget: u64,
    failed: bool,
}

impl<'a> Painter<'a> {
    fn new(face: &Face, palette: Option<Palette<'a>>, frame: &Frame) -> Self {
        let dark = palette
            .and_then(|palette| palette.palette_type())
            .is_some_and(|kind| kind.contains(PaletteType::USABLE_WITH_DARK_BACKGROUND));
        let pixels = frame.width as usize * frame.height as usize;
        Painter {
            scaler: ScalerFont::unhinted(face.font().clone(), None),
            palette: palette.map_or(&[], |palette| palette.colors()),
            foreground: if dark { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] },
            width: frame.width,
            height: frame.height,
            transforms: vec![frame.root],
            clips: Vec::new(),
            layers: vec![vec![[0.0; 4]; pixels]],
            budget: BUDGET,
            failed: false,
        }
    }

    fn charge(&mut self, work: u64) -> bool {
        match self.budget.checked_sub(work) {
            Some(left) if !self.failed => {
                self.budget = left;
                true
            }
            _ => {
                self.failed = true;
                false
            }
        }
    }

    fn transform(&self) -> Affine {
        self.transforms.last().copied().unwrap_or(Affine {
            xx: 1.0,
            yx: 0.0,
            xy: 0.0,
            yy: 1.0,
            dx: 0.0,
            dy: 0.0,
        })
    }

    fn area(&self) -> Area {
        self.clips.last().map_or(
            Area {
                x0: 0,
                y0: 0,
                x1: self.width,
                y1: self.height,
            },
            |clip| clip.area,
        )
    }

    fn straight(&self, palette_index: u16, alpha: f32) -> Pixel {
        let [r, g, b, a] = match self.palette.get(usize::from(palette_index)) {
            Some(color) => [color.red, color.green, color.blue, color.alpha]
                .map(|channel| f32::from(channel) / 255.0),
            None => self.foreground,
        };
        [r, g, b, (a * alpha).clamp(0.0, 1.0)]
    }

    fn shader(&self, brush: &Brush<'_>) -> Option<Shader> {
        let stops = |color_stops: &[ColorStop]| -> Vec<Stop> {
            color_stops
                .iter()
                .map(|stop| Stop {
                    offset: stop.offset,
                    color: self.straight(stop.palette_index, stop.alpha),
                })
                .collect()
        };
        let to_paint = || self.transform().invert();
        let point = |p: &Point<f32>| [f64::from(p.x), f64::from(p.y)];
        let kind = match brush {
            Brush::Solid {
                palette_index,
                alpha,
            } => {
                return Some(Shader::Solid(premultiply(
                    self.straight(*palette_index, *alpha),
                )));
            }
            Brush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend,
            } => (
                Kind::linear(point(p0), point(p1))?,
                stops(color_stops),
                *extend,
            ),
            Brush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend,
            } => (
                Kind::radial(point(c0), f64::from(*r0), point(c1), f64::from(*r1))?,
                stops(color_stops),
                *extend,
            ),
            Brush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend,
            } => (
                Kind::Sweep {
                    center: point(c0),
                    start: f64::from(*start_angle),
                    end: f64::from(*end_angle),
                },
                stops(color_stops),
                *extend,
            ),
        };
        let (kind, stops, extend) = kind;
        if stops.is_empty() {
            return None;
        }
        Some(Shader::Gradient(Gradient {
            kind,
            to_paint: to_paint()?,
            stops,
            extend,
        }))
    }

    fn push_path(&mut self, path: Path) {
        if !path.finite || !self.charge(path.commands.len() as u64) {
            self.failed = true;
            return;
        }
        let outer = self.area();
        let area = match path.commands.is_empty() {
            true => Area::EMPTY,
            false => Area::around(path.min, path.max, outer),
        };
        if area.is_empty() || !self.charge(area.size()) {
            self.clips.push(Clip {
                area: Area::EMPTY,
                mask: Vec::new(),
            });
            return;
        }
        let mut mask = vec![0; area.size() as usize];
        Mask::new(&path.commands[..])
            .size(area.width(), area.height())
            .offset([-(area.x0 as f32), -(area.y0 as f32)])
            .render_into(&mut mask, None);
        if let Some(parent) = self.clips.last() {
            for y in area.y0..area.y1 {
                for x in area.x0..area.x1 {
                    let at =
                        (y - area.y0) as usize * area.width() as usize + (x - area.x0) as usize;
                    mask[at] = multiply(mask[at], parent.at(x, y));
                }
            }
        }
        self.clips.push(Clip { area, mask });
    }
}

impl PaintSink for Painter<'_> {
    fn push_transform(&mut self, transform: Matrix<f32>) {
        if self.failed {
            return;
        }
        let next = self.transform().then(Affine::from(transform));
        self.transforms.push(next);
    }

    fn pop_transform(&mut self) {
        if self.failed {
            return;
        }
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph: GlyphId) {
        if self.failed {
            return;
        }
        let mut path = Path::new(self.transform());
        if let Some(outline) = self.scaler.outline(glyph)
            && let Err(error) = outline.draw(DrawMemory::Scratch, &mut path)
        {
            tracing::trace!(%error, glyph = glyph.to_u32(), "skrifa failed to draw a layer of a color glyph");
            self.failed = true;
            return;
        }
        self.push_path(path);
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        if self.failed {
            return;
        }
        let mut path = Path::new(self.transform());
        path.move_to(clip_box.x_min, clip_box.y_min);
        path.line_to(clip_box.x_max, clip_box.y_min);
        path.line_to(clip_box.x_max, clip_box.y_max);
        path.line_to(clip_box.x_min, clip_box.y_max);
        path.close();
        self.push_path(path);
    }

    fn pop_clip(&mut self) {
        if self.failed {
            return;
        }
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        if self.failed {
            return;
        }
        let area = self.area();
        if area.is_empty() || !self.charge(area.size()) {
            return;
        }
        let Some(shader) = self.shader(&brush) else {
            return;
        };
        let width = self.width as usize;
        let Painter { clips, layers, .. } = self;
        let Some(layer) = layers.last_mut() else {
            return;
        };
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let coverage = clips.last().map_or(OPAQUE, |clip| clip.at(x, y));
                if coverage == 0 {
                    continue;
                }
                let Some(color) = shader.at(f64::from(x) + 0.5, f64::from(y) + 0.5) else {
                    continue;
                };
                let share = f32::from(coverage) / 255.0;
                let source = color.map(|channel| channel * share);
                let pixel = &mut layer[y as usize * width + x as usize];
                *pixel = composite(CompositeMode::SrcOver, source, *pixel);
            }
        }
    }

    fn push_layer(&mut self, _composite_mode: CompositeMode) {
        if self.failed {
            return;
        }
        if self.layers.len() >= MAX_LAYERS {
            self.failed = true;
            return;
        }
        let pixels = self.width as usize * self.height as usize;
        self.layers.push(vec![[0.0; 4]; pixels]);
    }

    fn pop_layer_with_mode(&mut self, composite_mode: CompositeMode) {
        if self.failed || self.layers.len() < 2 {
            return;
        }
        let pixels = u64::from(self.width) * u64::from(self.height);
        if !self.charge(pixels) {
            return;
        }
        let Some(source) = self.layers.pop() else {
            return;
        };
        let Some(backdrop) = self.layers.last_mut() else {
            return;
        };
        for (pixel, source) in backdrop.iter_mut().zip(source) {
            *pixel = composite(composite_mode, source, *pixel);
        }
    }
}

impl Painter<'_> {
    fn finish(self) -> Vec<u8> {
        let mut data = Vec::with_capacity(self.width as usize * self.height as usize * 4);
        for [r, g, b, a] in self.layers.into_iter().next().unwrap_or_default() {
            let alpha = to_byte(a);
            data.extend([r, g, b].map(|channel| to_byte(channel).min(alpha)));
            data.push(alpha);
        }
        data
    }
}

enum Shader {
    Solid(Pixel),
    Gradient(Gradient),
}

impl Shader {
    fn at(&self, x: f64, y: f64) -> Option<Pixel> {
        match self {
            Shader::Solid(color) => Some(*color),
            Shader::Gradient(gradient) => gradient.at(x, y),
        }
    }
}

struct Gradient {
    kind: Kind,
    to_paint: Affine,
    stops: Vec<Stop>,
    extend: Extend,
}

impl Gradient {
    fn at(&self, x: f64, y: f64) -> Option<Pixel> {
        let (x, y) = self.to_paint.apply(x, y);
        let t = self.kind.offset(x, y)?;
        Some(premultiply(color_at(&self.stops, extend(t, self.extend))))
    }
}

#[derive(Clone, Copy, Debug)]
struct Stop {
    offset: f32,
    color: Pixel,
}

#[derive(Debug, PartialEq)]
enum Kind {
    Linear {
        start: [f64; 2],
        step: [f64; 2],
    },
    Radial {
        c0: [f64; 2],
        r0: f64,
        towards: [f64; 2],
        grows: f64,
        a: f64,
    },
    Sweep {
        center: [f64; 2],
        start: f64,
        end: f64,
    },
}

impl Kind {
    fn linear(p0: [f64; 2], p1: [f64; 2]) -> Option<Kind> {
        let d = [p1[0] - p0[0], p1[1] - p0[1]];
        let length = d[0] * d[0] + d[1] * d[1];
        if !length.is_finite() || length < FLAT {
            return None;
        }
        Some(Kind::Linear {
            start: p0,
            step: [d[0] / length, d[1] / length],
        })
    }

    fn radial(c0: [f64; 2], r0: f64, c1: [f64; 2], r1: f64) -> Option<Kind> {
        let towards = [c1[0] - c0[0], c1[1] - c0[1]];
        let grows = r1 - r0;
        let a = towards[0] * towards[0] + towards[1] * towards[1] - grows * grows;
        let same = towards[0].abs() < FLAT && towards[1].abs() < FLAT && grows.abs() < FLAT;
        if same || ![a, r0, grows].iter().all(|v| v.is_finite()) {
            return None;
        }
        Some(Kind::Radial {
            c0,
            r0,
            towards,
            grows,
            a,
        })
    }

    fn offset(&self, x: f64, y: f64) -> Option<f32> {
        let t = match *self {
            Kind::Linear { start, step } => (x - start[0]) * step[0] + (y - start[1]) * step[1],
            Kind::Radial {
                c0,
                r0,
                towards,
                grows,
                a,
            } => {
                let p = [x - c0[0], y - c0[1]];
                let b = p[0] * towards[0] + p[1] * towards[1] + r0 * grows;
                let c = p[0] * p[0] + p[1] * p[1] - r0 * r0;
                let radius = |t: f64| r0 + t * grows >= 0.0;
                if a.abs() < FLAT {
                    if b.abs() < FLAT {
                        return None;
                    }
                    let t = c / (2.0 * b);
                    radius(t).then_some(t)?
                } else {
                    let discriminant = b * b - a * c;
                    if discriminant < 0.0 {
                        return None;
                    }
                    let root = discriminant.sqrt();
                    let (low, high) = {
                        let (t1, t2) = ((b + root) / a, (b - root) / a);
                        (t1.min(t2), t1.max(t2))
                    };
                    match (radius(high), radius(low)) {
                        (true, _) => high,
                        (false, true) => low,
                        (false, false) => return None,
                    }
                }
            }
            Kind::Sweep { center, start, end } => {
                let angle = (-(y - center[1])).atan2(x - center[0]).to_degrees();
                let angle = if angle < 0.0 { angle + 360.0 } else { angle };
                if (end - start).abs() < FLAT {
                    if angle < start { -1.0 } else { 2.0 }
                } else {
                    (angle - start) / (end - start)
                }
            }
        };
        t.is_finite().then_some(t as f32)
    }
}

fn extend(t: f32, extend: Extend) -> f32 {
    match extend {
        Extend::Repeat => t - t.floor(),
        Extend::Reflect => {
            let t = t.rem_euclid(2.0);
            if t > 1.0 { 2.0 - t } else { t }
        }
        Extend::Pad | Extend::Unknown => t.clamp(0.0, 1.0),
    }
}

fn color_at(stops: &[Stop], t: f32) -> Pixel {
    let Some(last) = stops.last() else {
        return [0.0; 4];
    };
    match stops.iter().position(|stop| stop.offset > t) {
        None => last.color,
        Some(0) => stops[0].color,
        Some(next) => {
            let (a, b) = (stops[next - 1], stops[next]);
            let share = (t - a.offset) / (b.offset - a.offset);
            [0, 1, 2, 3].map(|i| a.color[i] + (b.color[i] - a.color[i]) * share)
        }
    }
}

fn premultiply([r, g, b, a]: Pixel) -> Pixel {
    [r * a, g * a, b * a, a]
}

fn to_byte(value: f32) -> u8 {
    (value * 255.0).round().clamp(0.0, 255.0) as u8
}

fn multiply(a: u8, b: u8) -> u8 {
    ((u32::from(a) * u32::from(b) + 127) / 255) as u8
}

fn composite(mode: CompositeMode, source: Pixel, backdrop: Pixel) -> Pixel {
    let (s, d) = (source, backdrop);
    let (sa, da) = (s[3], d[3]);
    let porter_duff = |fs: f32, fd: f32| -> Pixel { [0, 1, 2, 3].map(|i| s[i] * fs + d[i] * fd) };
    match mode {
        CompositeMode::Clear | CompositeMode::Unknown => [0.0; 4],
        CompositeMode::Src => s,
        CompositeMode::Dest => d,
        CompositeMode::SrcOver => porter_duff(1.0, 1.0 - sa),
        CompositeMode::DestOver => porter_duff(1.0 - da, 1.0),
        CompositeMode::SrcIn => porter_duff(da, 0.0),
        CompositeMode::DestIn => porter_duff(0.0, sa),
        CompositeMode::SrcOut => porter_duff(1.0 - da, 0.0),
        CompositeMode::DestOut => porter_duff(0.0, 1.0 - sa),
        CompositeMode::SrcAtop => porter_duff(da, 1.0 - sa),
        CompositeMode::DestAtop => porter_duff(1.0 - da, sa),
        CompositeMode::Xor => porter_duff(1.0 - da, 1.0 - sa),
        CompositeMode::Plus => [0, 1, 2, 3].map(|i| (s[i] + d[i]).min(1.0)),
        _ => blend(mode, s, d),
    }
}

fn blend(mode: CompositeMode, s: Pixel, d: Pixel) -> Pixel {
    let (sa, da) = (s[3], d[3]);
    let straight = |p: Pixel| -> [f32; 3] {
        match p[3] > 0.0 {
            true => [p[0] / p[3], p[1] / p[3], p[2] / p[3]].map(|c| c.clamp(0.0, 1.0)),
            false => [0.0; 3],
        }
    };
    let (cs, cb) = (straight(s), straight(d));
    let mixed = match mode {
        CompositeMode::HslHue => set_lum(set_sat(cs, sat(cb)), lum(cb)),
        CompositeMode::HslSaturation => set_lum(set_sat(cb, sat(cs)), lum(cb)),
        CompositeMode::HslColor => set_lum(cs, lum(cb)),
        CompositeMode::HslLuminosity => set_lum(cb, lum(cs)),
        _ => [0, 1, 2].map(|i| separable(mode, cs[i], cb[i])),
    };
    let alpha = sa + da - sa * da;
    let c = |i: usize| s[i] * (1.0 - da) + d[i] * (1.0 - sa) + sa * da * mixed[i];
    [c(0), c(1), c(2), alpha]
}

fn separable(mode: CompositeMode, cs: f32, cb: f32) -> f32 {
    let hard_light = |cb: f32, cs: f32| match cs <= 0.5 {
        true => cb * 2.0 * cs,
        false => {
            let cs = 2.0 * cs - 1.0;
            cb + cs - cb * cs
        }
    };
    match mode {
        CompositeMode::Multiply => cs * cb,
        CompositeMode::Screen => cb + cs - cb * cs,
        CompositeMode::Overlay => hard_light(cs, cb),
        CompositeMode::Darken => cs.min(cb),
        CompositeMode::Lighten => cs.max(cb),
        CompositeMode::ColorDodge => match (cb, cs) {
            (cb, _) if cb <= 0.0 => 0.0,
            (_, cs) if cs >= 1.0 => 1.0,
            _ => (cb / (1.0 - cs)).min(1.0),
        },
        CompositeMode::ColorBurn => match (cb, cs) {
            (cb, _) if cb >= 1.0 => 1.0,
            (_, cs) if cs <= 0.0 => 0.0,
            _ => 1.0 - ((1.0 - cb) / cs).min(1.0),
        },
        CompositeMode::HardLight => hard_light(cb, cs),
        CompositeMode::SoftLight => match cs <= 0.5 {
            true => cb - (1.0 - 2.0 * cs) * cb * (1.0 - cb),
            false => {
                let d = match cb <= 0.25 {
                    true => ((16.0 * cb - 12.0) * cb + 4.0) * cb,
                    false => cb.sqrt(),
                };
                cb + (2.0 * cs - 1.0) * (d - cb)
            }
        },
        CompositeMode::Difference => (cb - cs).abs(),
        CompositeMode::Exclusion => cb + cs - 2.0 * cb * cs,
        _ => cs,
    }
}

fn lum([r, g, b]: [f32; 3]) -> f32 {
    0.3 * r + 0.59 * g + 0.11 * b
}

fn clip_color(c: [f32; 3]) -> [f32; 3] {
    let l = lum(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    c.map(|channel| {
        let mut channel = channel;
        if n < 0.0 && l - n > 0.0 {
            channel = l + (channel - l) * l / (l - n);
        }
        if x > 1.0 && x - l > 0.0 {
            channel = l + (channel - l) * (1.0 - l) / (x - l);
        }
        channel
    })
}

fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    clip_color(c.map(|channel| channel + d))
}

fn sat([r, g, b]: [f32; 3]) -> f32 {
    r.max(g).max(b) - r.min(g).min(b)
}

fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    if max <= min {
        return [0.0; 3];
    }
    c.map(|channel| (channel - min) * s / (max - min))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Pixel = [1.0, 0.0, 0.0, 1.0];
    const HALF_BLUE: Pixel = [0.0, 0.0, 0.5, 0.5];
    const FOREGROUND: u16 = 0xffff;
    const NOTO_COLRV1: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/fixtures/fonts/Noto-COLRv1-Subset.ttf"
    );

    fn near(a: Pixel, b: Pixel) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    fn face() -> Face {
        Face::load(std::path::Path::new(NOTO_COLRV1), 0).unwrap()
    }

    fn painter(face: &Face, width: u32, height: u32) -> Painter<'_> {
        let frame = Frame {
            width,
            height,
            left: 0,
            top: 0,
            root: Affine {
                xx: 1.0,
                yx: 0.0,
                xy: 0.0,
                yy: 1.0,
                dx: 0.0,
                dy: 0.0,
            },
        };
        Painter::new(face, face.font().palettes().get(0), &frame)
    }

    fn square(x_min: f32, y_min: f32, x_max: f32, y_max: f32) -> BoundingBox<f32> {
        BoundingBox {
            x_min,
            y_min,
            x_max,
            y_max,
        }
    }

    fn alphas(data: &[u8]) -> Vec<u8> {
        data.as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[3])
            .collect()
    }

    // Exercises clips and fills in the pixels of the canvas: a fill covers
    // what its clips leave, and two clips leave only where they overlap.
    // Simulates a glyph that fills the left half of a 4 by 2 canvas in
    // the color of the text, then a square in the middle that two boxes
    // cut out of a fill of the palette.
    #[test]
    fn fills_what_its_clips_leave() {
        let face = face();
        // Fill the left half in the color of the text, which is black
        // since the palette is not for dark backgrounds.
        let mut left = painter(&face, 4, 2);
        left.push_clip_box(square(0.0, 0.0, 2.0, 2.0));
        left.fill(Brush::Solid {
            palette_index: FOREGROUND,
            alpha: 1.0,
        });
        left.pop_clip();
        assert!(!left.failed);
        let data = left.finish();
        assert_eq!(alphas(&data), [255, 255, 0, 0, 255, 255, 0, 0]);
        assert_eq!(data[..4], [0, 0, 0, 255]);
        // Two boxes that overlap in the middle two columns leave only
        // those, in palette color 2, #0038B8.
        let mut both = painter(&face, 4, 2);
        both.push_clip_box(square(0.0, 0.0, 3.0, 2.0));
        both.push_clip_box(square(1.0, 0.0, 4.0, 2.0));
        both.fill(Brush::Solid {
            palette_index: 2,
            alpha: 1.0,
        });
        let data = both.finish();
        assert_eq!(alphas(&data), [0, 255, 255, 0, 0, 255, 255, 0]);
        assert_eq!(data[4..8], [0x00, 0x38, 0xb8, 255]);
    }

    // Exercises the layers of a paint graph: a layer composites onto the
    // one below it when it is popped, with its own mode.
    // Simulates PaintComposite with DestOut: a source over the right half
    // erases that half of a backdrop that fills the canvas.
    #[test]
    fn composites_a_layer_when_it_is_popped() {
        let face = face();
        let mut layers = painter(&face, 2, 1);
        let black = Brush::Solid {
            palette_index: FOREGROUND,
            alpha: 1.0,
        };
        // The backdrop fills the canvas.
        layers.push_layer(CompositeMode::SrcOver);
        layers.fill(black.clone());
        // The source fills the right pixel and erases it from the backdrop.
        layers.push_layer(CompositeMode::DestOut);
        layers.push_clip_box(square(1.0, 0.0, 2.0, 1.0));
        layers.fill(black);
        layers.pop_clip();
        layers.pop_layer_with_mode(CompositeMode::DestOut);
        layers.pop_layer_with_mode(CompositeMode::SrcOver);
        assert!(!layers.failed);
        assert_eq!(alphas(&layers.finish()), [255, 0]);
    }

    fn stop(offset: f32, palette_index: u16) -> ColorStop {
        ColorStop {
            offset,
            palette_index,
            alpha: 1.0,
        }
    }

    fn reds(data: &[u8]) -> Vec<u8> {
        data.as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| pixel[0])
            .collect()
    }

    // Exercises the color line of a gradient: the colors between two stops
    // mix on straight values, as pixman mixes them for cairo, two stops at
    // one offset split the line there, and each extend mode fills the line
    // past its stops.
    // Simulates opaque red fading to transparent blue, and a line with a
    // sharp step from red to blue in its middle.
    #[test]
    fn reads_a_color_line_as_cairo_does() {
        let fade = [
            Stop {
                offset: 0.0,
                color: RED,
            },
            Stop {
                offset: 1.0,
                color: [0.0, 0.0, 1.0, 0.0],
            },
        ];
        // Halfway the straight colors mix into a half transparent purple.
        let half = premultiply(color_at(&fade, 0.5));
        assert!(near(half, [0.25, 0.0, 0.25, 0.5]), "{half:?}");
        // Below a step the first of its stops counts, at the step the last.
        let black = [0.0, 0.0, 0.0, 1.0];
        let blue = [0.0, 0.0, 1.0, 1.0];
        let step = [
            Stop {
                offset: 0.0,
                color: black,
            },
            Stop {
                offset: 0.5,
                color: RED,
            },
            Stop {
                offset: 0.5,
                color: blue,
            },
            Stop {
                offset: 1.0,
                color: [1.0; 4],
            },
        ];
        assert!(near(color_at(&step, 0.49999), RED));
        assert_eq!(color_at(&step, 0.5), blue);
        // Pad holds the end colors, repeat starts the line again, reflect
        // runs it backward, and an unknown mode pads.
        for (mode, t, expected) in [
            (Extend::Pad, 1.25, 1.0),
            (Extend::Pad, -0.5, 0.0),
            (Extend::Repeat, 1.25, 0.25),
            (Extend::Repeat, -0.25, 0.75),
            (Extend::Reflect, 1.25, 0.75),
            (Extend::Reflect, -0.25, 0.25),
            (Extend::Unknown, 2.5, 1.0),
        ] {
            assert!((extend(t, mode) - expected).abs() < 1e-6, "{mode:?} {t}");
        }
    }

    // Exercises linear and radial gradients in the pixels they color.
    // Simulates a gradient from black to white across a row of 4 pixels,
    // circles around the start of a row of 5 pixels, and a strip between
    // two circles of one radius that leaves the rows above and below it.
    #[test]
    fn paints_linear_and_radial_gradients() {
        let face = face();
        // Palette colors 0 and 30 of the fixture are black and white.
        let stops = [stop(0.0, 0), stop(1.0, 30)];
        // The centers of the pixels sit at an eighth, three eighths, five
        // eighths and seven eighths of the line.
        let mut linear = painter(&face, 4, 1);
        linear.fill(Brush::LinearGradient {
            p0: Point::new(0.0, 0.0),
            p1: Point::new(4.0, 0.0),
            color_stops: &stops,
            extend: Extend::Pad,
        });
        assert_eq!(reds(&linear.finish()), [32, 96, 159, 223]);
        // Circles from the left edge reach the same shades, and pad white
        // past the outer circle.
        let mut radial = painter(&face, 5, 1);
        radial.fill(Brush::RadialGradient {
            c0: Point::new(0.0, 0.5),
            r0: 0.0,
            c1: Point::new(0.0, 0.5),
            r1: 4.0,
            color_stops: &stops,
            extend: Extend::Pad,
        });
        assert_eq!(reds(&radial.finish()), [32, 96, 159, 223, 255]);
        // Two circles of radius 0.5 far apart paint only the strip
        // between them, the middle row of 3.
        let mut strip = painter(&face, 3, 3);
        strip.fill(Brush::RadialGradient {
            c0: Point::new(-10.0, 1.5),
            r0: 0.5,
            c1: Point::new(10.0, 1.5),
            r1: 0.5,
            color_stops: &stops,
            extend: Extend::Pad,
        });
        assert_eq!(alphas(&strip.finish()), [0, 0, 0, 255, 255, 255, 0, 0, 0]);
    }

    // Exercises a sweep gradient in the angles of the spec: counter
    // clockwise from the positive x axis of the font, where y grows up.
    // skrifa hands the angles clockwise and the stops reversed, so a sweep
    // from black at 0 degrees to white at 90 comes as one from white at
    // 270 to black at 360.
    // Simulates that sweep around the middle of a 4 by 4 canvas whose root
    // turns y up, as the frame of a glyph does.
    #[test]
    fn paints_a_sweep_gradient_counter_clockwise() {
        let face = face();
        let mut sweep = painter(&face, 4, 4);
        sweep.transforms = vec![Affine {
            xx: 1.0,
            yx: 0.0,
            xy: 0.0,
            yy: -1.0,
            dx: 0.0,
            dy: 4.0,
        }];
        let stops = [stop(0.0, 30), stop(1.0, 0)];
        sweep.fill(Brush::SweepGradient {
            c0: Point::new(2.0, 2.0),
            start_angle: 270.0,
            end_angle: 360.0,
            color_stops: &stops,
            extend: Extend::Pad,
        });
        let reds = reds(&sweep.finish());
        // At 18.4 degrees the line is a fifth of the way to white, at 71.6
        // degrees four fifths, and past 90 degrees on either side it pads
        // white.
        assert_eq!(reds[4 + 3], 52);
        assert_eq!(reds[2], 203);
        assert_eq!(reds[0], 255);
        assert_eq!(reds[12 + 3], 255);
    }

    // Exercises the limits that keep a crafted font from taking memory
    // and time: too many layers, a transform that is not a number, and
    // more work than the budget, in pixels or in points, all fail the
    // glyph.
    // Simulates a paint graph of nested PaintComposite, a PaintTransform
    // with a NaN, and a font whose fills or clips would take seconds.
    #[test]
    fn fails_a_glyph_past_its_limits() {
        let face = face();
        // One layer more than the limit fails.
        let mut deep = painter(&face, 2, 2);
        for _ in 0..MAX_LAYERS {
            deep.push_layer(CompositeMode::SrcOver);
        }
        assert!(deep.failed);
        // A clip under a transform that is not a number fails.
        let mut nan = painter(&face, 2, 2);
        nan.push_transform(Matrix {
            xx: f32::NAN,
            ..Matrix::IDENTITY
        });
        nan.push_clip_box(square(0.0, 0.0, 1.0, 1.0));
        assert!(nan.failed);
        // A fill of more pixels than the budget has left fails.
        let mut busy = painter(&face, 4, 4);
        busy.budget = 3;
        busy.fill(Brush::Solid {
            palette_index: 0,
            alpha: 1.0,
        });
        assert!(busy.failed);
        // So does a clip of more points than the budget has left, even
        // one that lies outside the canvas and covers no pixel.
        let mut far = painter(&face, 4, 4);
        far.budget = 4;
        far.push_clip_box(square(10.0, 10.0, 20.0, 20.0));
        assert!(far.failed);
    }

    // Exercises the frame that a color glyph is painted into: the ink
    // box of the glyph scaled to the text, shrunk to the cells, with the
    // canvas starting at the top left corner of the ink.
    // Simulates the clip box of the grinning face of Noto Color Emoji,
    // 1120 by 1088 units from (64, 896), drawn at 17.33 px into two cells
    // of 10 px by 22 px.
    #[test]
    fn frames_the_ink_of_a_glyph_in_its_cells() {
        let ink = [64.0, 896.0, 1120.0, 1088.0];
        let scale = 17.333 / 1024.0;
        // Without cells the ink keeps the scale of the text.
        let free = Frame::new(ink, scale, None).unwrap();
        assert_eq!((free.width, free.height), (19, 19));
        assert_eq!((free.left, free.top), (1, 15));
        // The root transform puts the top left corner of the ink at the
        // origin of the canvas, with y downward.
        assert_eq!(free.root.apply(64.0, 896.0), (0.0, 0.0));
        let (_, below) = free.root.apply(64.0, 0.0);
        assert!((below - 896.0 * scale).abs() < 1e-9);
        // Two cells of 10 by 22 px shrink it to 20 px wide.
        let room = Room {
            width: 20,
            height: 22,
            ascent: 17,
        };
        let fitted = Frame::new(ink, 32.0 / 1024.0, Some(room)).unwrap();
        assert_eq!(fitted.width, 20);
        assert!(fitted.height <= 22);
        // A box without ink or without room gives no frame.
        assert_eq!(Frame::new([0.0, 0.0, 0.0, 10.0], scale, None), None);
        let none = Room { width: 0, ..room };
        assert_eq!(Frame::new(ink, scale, Some(none)), None);
        // A box that would take more pixels than the limit shrinks.
        let huge = Frame::new(ink, 1.0, None).unwrap();
        assert!(f64::from(huge.width) * f64::from(huge.height) <= MAX_PIXELS * 1.01);
    }

    // Exercises the Porter-Duff modes of COLRv1 on premultiplied colors.
    // Simulates an opaque red source over a half transparent blue
    // backdrop.
    #[test]
    fn composites_with_the_porter_duff_modes() {
        let (s, d) = (RED, HALF_BLUE);
        // Each row: a mode and its result.
        for (mode, expected) in [
            (CompositeMode::Clear, [0.0; 4]),
            (CompositeMode::Src, s),
            (CompositeMode::Dest, d),
            (CompositeMode::SrcOver, s),
            (CompositeMode::DestOver, [0.5, 0.0, 0.5, 1.0]),
            (CompositeMode::SrcIn, [0.5, 0.0, 0.0, 0.5]),
            (CompositeMode::DestIn, d),
            (CompositeMode::SrcOut, [0.5, 0.0, 0.0, 0.5]),
            (CompositeMode::DestOut, [0.0; 4]),
            (CompositeMode::SrcAtop, [0.5, 0.0, 0.0, 0.5]),
            (CompositeMode::DestAtop, [0.5, 0.0, 0.5, 1.0]),
            (CompositeMode::Xor, [0.5, 0.0, 0.0, 0.5]),
            (CompositeMode::Plus, [1.0, 0.0, 0.5, 1.0]),
        ] {
            assert!(near(composite(mode, s, d), expected), "{mode:?}");
        }
        // An unknown mode clears, as the spec asks.
        assert_eq!(composite(CompositeMode::Unknown, s, d), [0.0; 4]);
    }

    // Exercises the blend modes of COLRv1 against the formulas of W3C
    // Compositing and Blending Level 1, on opaque colors, where the
    // result is the blend function itself.
    // Simulates a gray source of 0.25 or 0.75 over a gray backdrop of 0.5.
    #[test]
    fn blends_with_the_separable_modes() {
        let gray = |v: f32| [v, v, v, 1.0];
        let blended = |mode, s: f32| composite(mode, gray(s), gray(0.5))[0];
        // Each row: a mode, the result for a source of 0.25 and of 0.75.
        for (mode, low, high) in [
            (CompositeMode::Multiply, 0.125, 0.375),
            (CompositeMode::Screen, 0.625, 0.875),
            (CompositeMode::Overlay, 0.25, 0.75),
            (CompositeMode::Darken, 0.25, 0.5),
            (CompositeMode::Lighten, 0.5, 0.75),
            (CompositeMode::ColorDodge, 0.5 / 0.75, 1.0),
            (CompositeMode::ColorBurn, 0.0, 1.0 - 0.5 / 0.75),
            (CompositeMode::HardLight, 0.25, 0.75),
            (
                CompositeMode::SoftLight,
                0.375,
                0.5 + 0.5 * (0.5f32.sqrt() - 0.5),
            ),
            (CompositeMode::Difference, 0.25, 0.25),
            (CompositeMode::Exclusion, 0.5, 0.5),
        ] {
            assert!((blended(mode, 0.25) - low).abs() < 1e-4, "{mode:?} low");
            assert!((blended(mode, 0.75) - high).abs() < 1e-4, "{mode:?} high");
        }
        // Over a transparent backdrop a blend leaves the source.
        let alone = composite(CompositeMode::Multiply, RED, [0.0; 4]);
        assert!(near(alone, RED));
    }

    // Exercises the non-separable blend modes, which mix hue, saturation
    // and luminosity.
    // Simulates a pure red source over a mid gray backdrop.
    #[test]
    fn blends_with_the_hsl_modes() {
        let gray = [0.5, 0.5, 0.5, 1.0];
        // Hue and color take red at the luminosity of the gray; a gray has
        // no saturation, so hue keeps it gray.
        let hue = composite(CompositeMode::HslHue, RED, gray);
        assert!(near(hue, gray), "{hue:?}");
        let color = composite(CompositeMode::HslColor, RED, gray);
        assert!((lum([color[0], color[1], color[2]]) - 0.5).abs() < 1e-4);
        assert!(color[0] > color[1] && color[1] == color[2]);
        // Saturation of a gray backdrop by red stays gray at its own
        // luminosity.
        let saturation = composite(CompositeMode::HslSaturation, gray, RED);
        assert!((lum([saturation[0], saturation[1], saturation[2]]) - 0.3).abs() < 1e-4);
        // Luminosity takes the gray backdrop to the luminosity of red.
        let luminosity = composite(CompositeMode::HslLuminosity, RED, gray);
        assert!(near(luminosity, [0.3, 0.3, 0.3, 1.0]), "{luminosity:?}");
    }
}
