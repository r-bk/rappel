mod common;

use std::{f64::consts::PI, ops::Range, path::Path, rc::Rc};

use rappel_render::{Correction, Frame, Painter, Renderer, RendererOptions, errors::kind::*};
use rappel_text::{
    Antialias, Bitmap, Face, Format, GlyphKey, HintStyle, LcdFilter, Rasterizer, RenderOptions,
    Shaper, Skrifa, SubpixelOrder,
};
use rappel_ui::{
    Area, Clip, Corner, Decoration, Glyph, Graph, GraphBase, GraphStyle, LineStyle, Popup,
    Quadrant, Rect, Rgba, Ring, Row, Scene, Shadow, Terminal, WindowFrame,
};

const ADWAITA_MONO: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../rappel-text/fixtures/fonts/AdwaitaMono-Regular.ttf"
);
const WIDTH: u32 = 64;
const HEIGHT: u32 = 32;
const DARK: Rgba = Rgba::opaque(0x30, 0x30, 0x30);
const WHITE: Rgba = Rgba::opaque(255, 255, 255);
const LIGHT: Rgba = Rgba::opaque(0xf0, 0xf0, 0xf0);
const BLACK: Rgba = Rgba::opaque(0, 0, 0);
const DIRECTWRITE_RATIOS: [f64; 4] = [0.148_054_421, -0.894_594_550, 1.475_908_04, -0.324_668_258];

struct Blend {
    contrast: f64,
    ratios: [f64; 4],
}

const PLAIN: Blend = Blend {
    contrast: 0.0,
    ratios: [0.0; 4],
};

fn renderer() -> Renderer {
    renderer_with(Correction::NONE)
}

fn renderer_with(correction: Correction) -> Renderer {
    let renderer = Renderer::new(RendererOptions {
        software: true,
        correction,
    })
    .unwrap();
    assert!(renderer.is_software());
    renderer
}

struct Drawing {
    width: u32,
    height: u32,
    background: Rgba,
    opacity: f32,
    backgrounds: Vec<Rect>,
    corners: Vec<Corner>,
    rings: Vec<Ring>,
    glyphs: Vec<Glyph>,
    decorations: Vec<Decoration>,
    cursor: Vec<Rect>,
}

impl Drawing {
    fn scene(&self) -> Scene<'_> {
        Scene {
            width: self.width,
            height: self.height,
            background: self.background,
            body: None,
            frame: None,
            opacity: self.opacity,
            zoom: 1.0,
            terminals: vec![Terminal {
                key: 0,
                area: whole(self.width, self.height),
                offset: 0,
                rows: vec![Row {
                    id: 0,
                    y: 0,
                    damaged: true,
                    backgrounds: &self.backgrounds,
                    corners: &self.corners,
                    rings: &self.rings,
                    glyphs: &self.glyphs,
                    decorations: &self.decorations,
                    graphs: &[],
                    samples: &[],
                }],
                images: &[],
                cursor: &self.cursor,
            }],
            strips: Vec::new(),
            popup: None,
        }
    }
}

struct Content {
    id: u64,
    y: i32,
    damaged: bool,
    backgrounds: Vec<Rect>,
    glyphs: Vec<Glyph>,
}

fn band(rows: &[Content]) -> Scene<'_> {
    Scene {
        width: WIDTH,
        height: HEIGHT,
        background: DARK,
        body: None,
        frame: None,
        opacity: 1.0,
        zoom: 1.0,
        terminals: vec![terminal(rows)],
        strips: Vec::new(),
        popup: None,
    }
}

fn terminal(rows: &[Content]) -> Terminal<'_> {
    Terminal {
        key: 0,
        area: whole(WIDTH, HEIGHT),
        offset: 0,
        rows: rows
            .iter()
            .map(|row| Row {
                id: row.id,
                y: row.y,
                damaged: row.damaged,
                backgrounds: &row.backgrounds,
                corners: &[],
                rings: &[],
                glyphs: &row.glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            })
            .collect(),
        images: &[],
        cursor: &[],
    }
}

fn whole(width: u32, height: u32) -> Area {
    Area {
        x: 0,
        y: 0,
        width,
        height,
    }
}

fn content(id: u64, y: i32, fill: Rgba, glyphs: Vec<Glyph>) -> Content {
    Content {
        id,
        y,
        damaged: true,
        backgrounds: vec![rect(0, 0, (WIDTH, 10), fill)],
        glyphs,
    }
}

fn kept(content: Content) -> Content {
    Content {
        damaged: false,
        ..content
    }
}

fn bitmaps(text: &str, antialias: Antialias) -> Vec<Rc<Bitmap>> {
    let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
    let mut skrifa = Skrifa::new(
        &face,
        &RenderOptions {
            pixels: 17.0,
            antialias,
            hint_style: HintStyle::Slight,
            lcd_filter: LcdFilter::Default,
            autohint: false,
            bitmaps: true,
        },
    )
    .unwrap();
    let mut shaper = Shaper::default();
    text.chars()
        .flat_map(|ch| shaper.shape(&face, &ch.to_string()).unwrap().to_vec())
        .map(|glyph| Rc::new(skrifa.render(glyph.glyph, 0).unwrap()))
        .collect()
}

fn line(bitmaps: &[Rc<Bitmap>], x: i32, color: Rgba) -> Vec<Glyph> {
    bitmaps
        .iter()
        .enumerate()
        .map(|(i, bitmap)| Glyph {
            x: x + 10 * i as i32 + bitmap.left,
            y: 22 - bitmap.top,
            key: None,
            bitmap: bitmap.clone(),
            color,
        })
        .collect()
}

fn keys(count: u32) -> Vec<GlyphKey> {
    let face = Face::load(Path::new(ADWAITA_MONO), 0).unwrap();
    let options = RenderOptions {
        pixels: 17.0,
        antialias: Antialias::Gray,
        hint_style: HintStyle::Slight,
        lcd_filter: LcdFilter::Default,
        autohint: false,
        bitmaps: true,
    };
    (0..count)
        .map(|glyph| GlyphKey::new(&face, glyph, &options, 0))
        .collect()
}

fn square(size: u32, fill: impl Fn(u32, u32) -> u8) -> Rc<Bitmap> {
    Rc::new(Bitmap {
        format: Format::Gray,
        width: size,
        height: size,
        left: 0,
        top: 0,
        data: (0..size * size).map(|i| fill(i % size, i / size)).collect(),
    })
}

fn lcd_square(size: u32, fill: impl Fn(u32, u32) -> u8) -> Rc<Bitmap> {
    let row = size * 3;
    Rc::new(Bitmap {
        format: Format::Lcd,
        width: size,
        height: size,
        left: 0,
        top: 0,
        data: (0..row * size).map(|i| fill(i % row, i / row)).collect(),
    })
}

fn color_square(size: u32, fill: impl Fn(u32, u32) -> [u8; 4]) -> Rc<Bitmap> {
    Rc::new(Bitmap {
        format: Format::Color,
        width: size,
        height: size,
        left: 0,
        top: 0,
        data: (0..size * size)
            .flat_map(|i| fill(i % size, i / size))
            .collect(),
    })
}

fn at(x: i32, y: i32, key: Option<GlyphKey>, bitmap: &Rc<Bitmap>) -> Glyph {
    Glyph {
        x,
        y,
        key,
        bitmap: bitmap.clone(),
        color: WHITE,
    }
}

fn drawing(glyphs: Vec<Glyph>, background: Rgba) -> Drawing {
    Drawing {
        width: WIDTH,
        height: HEIGHT,
        background,
        opacity: 1.0,
        backgrounds: Vec::new(),
        corners: Vec::new(),
        rings: Vec::new(),
        glyphs,
        decorations: Vec::new(),
        cursor: Vec::new(),
    }
}

fn premultiplied(color: Rgba) -> [f64; 4] {
    let a = f64::from(color.a) / 255.0;
    [
        f64::from(color.r) / 255.0 * a,
        f64::from(color.g) / 255.0 * a,
        f64::from(color.b) / 255.0 * a,
        a,
    ]
}

fn corrected(coverage: [f64; 3], color: Rgba, format: Format, blend: &Blend) -> [f64; 3] {
    let straight = [color.r, color.g, color.b].map(|v| f64::from(v) / 255.0);
    let lightness = 0.30 * straight[0] + 0.59 * straight[1] + 0.11 * straight[2];
    let contrast = blend.contrast * (3.0 - 4.0 * lightness).clamp(0.0, 1.0);
    let intensity = match format {
        Format::Gray => [0.25 * straight[0] + 0.5 * straight[1] + 0.25 * straight[2]; 3],
        Format::Lcd | Format::Color => straight,
    };
    let [x, y, z, w] = blend.ratios;
    [0, 1, 2].map(|c| {
        let a = coverage[c] * (contrast + 1.0) / (coverage[c] * contrast + 1.0);
        a + a * (1.0 - a) * ((x * intensity[c] + y) * a + (z * intensity[c] + w))
    })
}

fn in_parts(x: i64, width: i64, parts: i64, length: i64) -> f64 {
    let k = ((2 * x + 1) * parts / (2 * width)).min(parts - 1);
    let start = (2 * k * width + width - length * parts + parts).max(0) / (2 * parts);
    if x >= start && x < start + length {
        1.0
    } else {
        0.0
    }
}

fn line_coverage(line: &Decoration, column: i64, y: f64) -> f64 {
    let (width, height) = (f64::from(line.width), f64::from(line.height));
    let strokes = i64::from(line.thickness.max(1));
    let thickness = strokes as f64;
    let x = column as f64 + 0.5;
    match line.style {
        LineStyle::Single => 1.0,
        LineStyle::Double if y < thickness || y > height - thickness => 1.0,
        LineStyle::Double => 0.0,
        LineStyle::Curly => {
            let amplitude = (height - thickness).max(0.0);
            let phase = 2.0 * PI * x / width;
            let center = thickness / 2.0 + amplitude * (1.0 + phase.cos()) / 2.0;
            let slope = -amplitude * PI / width * phase.sin();
            let distance = (y - center).abs() / (1.0 + slope * slope).sqrt();
            (thickness / 2.0 + 0.5 - distance).clamp(0.0, 1.0)
        }
        LineStyle::Dotted => {
            let cells = i64::from(line.width);
            in_parts(column, cells, (cells / (2 * strokes)).max(1), strokes)
        }
        LineStyle::Dashed => {
            let cells = i64::from(line.width);
            in_parts(column, cells, 2, ((cells + 2) / 4).max(1))
        }
    }
}

fn fill(rect: &Rect, top: i32) -> Decoration {
    Decoration {
        x: rect.x,
        y: top + rect.y,
        width: rect.width,
        height: rect.height,
        thickness: 0,
        style: LineStyle::Single,
        color: rect.color,
    }
}

fn faded(color: Rgba, scene: &Scene) -> [f64; 4] {
    premultiplied(color).map(|channel| channel * f64::from(scene.opacity))
}

fn blend_line(pixels: &mut [u8], scene: &Scene, line: &Decoration) {
    let color = faded(line.color, scene);
    for y in 0..line.height as i32 {
        for x in 0..line.width as i32 {
            let (tx, ty) = (line.x + x, line.y + y);
            if tx < 0 || ty < 0 || tx >= scene.width as i32 || ty >= scene.height as i32 {
                continue;
            }
            let coverage = line_coverage(line, i64::from(x), f64::from(y) + 0.5);
            let dst = ((ty as u32 * scene.width + tx as u32) * 4) as usize;
            for c in 0..4 {
                let old = f64::from(pixels[dst + c]) / 255.0;
                let new = color[c] * coverage + old * (1.0 - color[3] * coverage);
                pixels[dst + c] = (new * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn blend_ring(pixels: &mut [u8], scene: &Scene, ring: &Ring, top: i32) {
    let color = faded(ring.color, scene);
    let radius = f64::from(ring.size) / 2.0;
    let thickness = f64::from(ring.thickness);
    let span = 2.0 * PI * (radius - thickness / 2.0).max(1.0);
    // The GPU takes the turns in steps of 1/4095.
    let turns = |share: f32| f64::from((share * 4095.0).round()) / 4095.0;
    let (start, sweep) = (turns(ring.start), turns(ring.sweep));
    for y in 0..ring.size as i32 {
        for x in 0..ring.size as i32 {
            let (tx, ty) = (ring.x + x, top + ring.y + y);
            if tx < 0 || ty < 0 || tx >= scene.width as i32 || ty >= scene.height as i32 {
                continue;
            }
            let (dx, dy) = (f64::from(x) + 0.5 - radius, f64::from(y) + 0.5 - radius);
            let d = (dx * dx + dy * dy).sqrt();
            let band = (radius - d + 0.5).clamp(0.0, 1.0)
                * (d - (radius - thickness) + 0.5).clamp(0.0, 1.0);
            let coverage = if sweep >= 1.0 {
                band
            } else {
                let mut t = (dx.atan2(-dy) / (2.0 * PI) - start).rem_euclid(1.0);
                if t > (sweep + 1.0) / 2.0 {
                    t -= 1.0;
                }
                band * (t * span + 0.5).clamp(0.0, 1.0) * ((sweep - t) * span + 0.5).clamp(0.0, 1.0)
            };
            let dst = ((ty as u32 * scene.width + tx as u32) * 4) as usize;
            for c in 0..4 {
                let old = f64::from(pixels[dst + c]) / 255.0;
                let new = color[c] * coverage + old * (1.0 - color[3] * coverage);
                pixels[dst + c] = (new * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn blend_corner(pixels: &mut [u8], scene: &Scene, corner: &Corner, top: i32) {
    let color = faded(corner.color, scene);
    let radius = f64::from(corner.radius);
    let (right, bottom) = match corner.center {
        Quadrant::TopLeft => (false, false),
        Quadrant::TopRight => (true, false),
        Quadrant::BottomLeft => (false, true),
        Quadrant::BottomRight => (true, true),
    };
    let center = (
        if right { radius } else { 0.0 },
        if bottom { radius } else { 0.0 },
    );
    for y in 0..corner.radius as i32 {
        for x in 0..corner.radius as i32 {
            let (tx, ty) = (corner.x + x, top + corner.y + y);
            if tx < 0 || ty < 0 || tx >= scene.width as i32 || ty >= scene.height as i32 {
                continue;
            }
            let (dx, dy) = (f64::from(x) + 0.5 - center.0, f64::from(y) + 0.5 - center.1);
            let inside = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let coverage = if corner.outside { 1.0 - inside } else { inside };
            let dst = ((ty as u32 * scene.width + tx as u32) * 4) as usize;
            for c in 0..4 {
                let old = f64::from(pixels[dst + c]) / 255.0;
                let new = color[c] * coverage + old * (1.0 - color[3] * coverage);
                pixels[dst + c] = (new * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn share(value: f32) -> f64 {
    if value > 0.0 {
        f64::from(value.min(1.0))
    } else {
        0.0
    }
}

fn positive(value: f32) -> f64 {
    if value > 0.0 { f64::from(value) } else { 0.0 }
}

fn to_segment((x, y): (f64, f64), (ax, ay): (f64, f64), (bx, by): (f64, f64)) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    (x - ax - t * dx).hypot(y - ay - t * dy)
}

fn area_coverage(
    graph: &Graph,
    samples: &[f32],
    span: u32,
    [line, glow, fill_at_line, fill_at_base]: [f32; 4],
    (x, rise): (f64, f64),
) -> f64 {
    let span = span.max(2);
    let shown = &samples[samples.len().saturating_sub(span as usize)..];
    let (width, height) = (f64::from(graph.width), f64::from(graph.height));
    let step = width / f64::from(span - 1);
    let points: Vec<(f64, f64)> = (shown.iter().rev().enumerate())
        .map(|(back, &sample)| (width - back as f64 * step, share(sample) * height))
        .collect();
    let Some(&newest) = points.first() else {
        return 0.0;
    };
    let (line, glow) = (positive(line), positive(glow));
    let nearest = (points.windows(2))
        .map(|pair| to_segment((x, rise), pair[0], pair[1]))
        .fold((x - newest.0).hypot(rise - newest.1), f64::min);
    let last = points.len() - 1;
    let behind = (width - x) / step;
    let fill = if behind <= last as f64 {
        let back = (behind.floor() as usize).min(last);
        let next = (back + 1).min(last);
        let t = behind - back as f64;
        let top = points[back].1 + (points[next].1 - points[back].1) * t;
        let toward = (rise / top.max(1e-3)).clamp(0.0, 1.0);
        let alpha = share(fill_at_base) + (share(fill_at_line) - share(fill_at_base)) * toward;
        alpha * (top - rise + 0.5).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let stroke = (line / 2.0 + 0.5 - nearest).clamp(0.0, 1.0);
    let halo = if glow > 0.0 {
        let fade = (1.0 - (nearest - line / 2.0).max(0.0) / glow).clamp(0.0, 1.0);
        0.5 * fade * fade
    } else {
        0.0
    };
    1.0 - (1.0 - fill) * (1.0 - halo) * (1.0 - stroke)
}

fn cell_at(
    graph: &Graph,
    samples: &[f32],
    ([width, height, gap], above_zero): ([u32; 3], bool),
    (x, y): (u32, u32),
) -> Option<(f64, bool)> {
    let (width, height) = (width.max(1), height.max(1));
    let (pitch_x, pitch_y) = (width + gap, height + gap);
    let (columns, rows) = (
        (graph.width + gap) / pitch_x,
        (graph.height + gap) / pitch_y,
    );
    let from_right = graph.width - 1 - x;
    let from_base = match graph.base {
        GraphBase::Bottom => graph.height - 1 - y,
        GraphBase::Top => y,
    };
    let (column, row) = (from_right / pitch_x, from_base / pitch_y);
    let inside = from_right % pitch_x < width && from_base % pitch_y < height;
    if column >= columns || row >= rows || !inside {
        return None;
    }
    let middle = (f64::from(row) + 0.5) / f64::from(rows);
    let lit = (samples.len())
        .checked_sub(column as usize + 1)
        .is_some_and(|newest| {
            let sample = share(samples[newest]);
            middle < sample || (above_zero && row == 0 && sample > 0.0)
        });
    Some((middle, lit))
}

fn graph_pixel(graph: &Graph, samples: &[f32], (x, y): (u32, u32)) -> (f64, f64) {
    let height = f64::from(graph.height);
    let rise = match graph.base {
        GraphBase::Bottom => height - f64::from(y) - 0.5,
        GraphBase::Top => f64::from(y) + 0.5,
    };
    match graph.style {
        GraphStyle::Area {
            span,
            line,
            glow,
            fill_at_line,
            fill_at_base,
        } => {
            let style = [line, glow, fill_at_line, fill_at_base];
            let coverage = area_coverage(graph, samples, span, style, (f64::from(x) + 0.5, rise));
            (rise / height, coverage)
        }
        GraphStyle::Cells {
            cell_width,
            cell_height,
            gap,
            unlit,
            lit_above_zero,
        } => match cell_at(
            graph,
            samples,
            ([cell_width, cell_height, gap], lit_above_zero),
            (x, y),
        ) {
            Some((middle, true)) => (middle, 1.0),
            Some((middle, false)) => (middle, share(unlit)),
            None => (0.0, 0.0),
        },
    }
}

fn clip_coverage(clip: Option<Clip>, (x, y): (f64, f64)) -> f64 {
    let Some(clip) = clip else {
        return 1.0;
    };
    let half = (f64::from(clip.width) / 2.0, f64::from(clip.height) / 2.0);
    let radius = f64::from(clip.radius).min(half.0).min(half.1);
    let q = (
        (x - f64::from(clip.x) - half.0).abs() - half.0 + radius,
        (y - f64::from(clip.y) - half.1).abs() - half.1 + radius,
    );
    let outside = q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - radius;
    (0.5 - outside).clamp(0.0, 1.0)
}

fn blend_graph(pixels: &mut [u8], scene: &Scene, (graph, samples): (&Graph, &[f32]), top: i32) {
    let samples = samples.get(graph.samples.clone()).unwrap_or_default();
    for y in 0..graph.height as i32 {
        for x in 0..graph.width as i32 {
            let (tx, ty) = (graph.x + x, top + graph.y + y);
            if tx < 0 || ty < 0 || tx >= scene.width as i32 || ty >= scene.height as i32 {
                continue;
            }
            let (level, coverage) = graph_pixel(graph, samples, (x as u32, y as u32));
            let center = (f64::from(graph.x + x) + 0.5, f64::from(graph.y + y) + 0.5);
            let coverage = coverage * clip_coverage(graph.clip, center);
            let band = if level >= f64::from(graph.levels[1]) {
                2
            } else if level >= f64::from(graph.levels[0]) {
                1
            } else {
                0
            };
            let color = faded(graph.colors[band], scene);
            let dst = ((ty as u32 * scene.width + tx as u32) * 4) as usize;
            for c in 0..4 {
                let old = f64::from(pixels[dst + c]) / 255.0;
                let new = color[c] * coverage + old * (1.0 - color[3] * coverage);
                pixels[dst + c] = (new * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

fn reference(scene: &Scene, blend: &Blend) -> Vec<u8> {
    let background = faded(scene.background, scene).map(|v| (v * 255.0).round() as u8);
    let clear = if scene.body.is_some() {
        [0; 4]
    } else {
        background
    };
    let mut base: Vec<u8> = (0..scene.width * scene.height)
        .flat_map(|_| clear)
        .collect();
    if let Some(body) = scene.body {
        let color = scene.background;
        let rect = Rect {
            x: body.x,
            y: body.y,
            width: body.width,
            height: body.height,
            color,
        };
        blend_line(&mut base, scene, &fill(&rect, 0));
    }
    let mut pixels = base;
    for terminal in &scene.terminals {
        let before = pixels.clone();
        let shift = -(terminal.offset as i32);
        paint(&mut pixels, scene, &terminal.rows, shift, blend);
        for rect in terminal.cursor {
            blend_line(&mut pixels, scene, &fill(rect, shift));
        }
        let area = terminal.area;
        let inside = |at: u32, start: i32, length: u32| {
            let at = i64::from(at);
            at >= i64::from(start) && at < i64::from(start) + i64::from(length)
        };
        let below = before.as_chunks::<4>().0;
        for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % scene.width, i as u32 / scene.width);
            if !inside(x, area.x, area.width) || !inside(y, area.y, area.height) {
                *pixel = below[i];
            }
        }
    }
    paint(&mut pixels, scene, &scene.strips, 0, blend);
    if let Some(popup) = &scene.popup {
        frame_reference(&mut pixels, scene, &popup.frame, false);
        paint(&mut pixels, scene, &popup.rows, 0, blend);
    }
    if let Some(frame) = &scene.frame {
        frame_reference(&mut pixels, scene, frame, true);
    }
    pixels
}

fn distance_to((x, y): (f64, f64), [left, top, width, height]: [f64; 4], radius: f64) -> f64 {
    let (half_x, half_y) = (width / 2.0, height / 2.0);
    let r = radius.min(half_x).min(half_y);
    let qx = (x - left - half_x).abs() - half_x + r;
    let qy = (y - top - half_y).abs() - half_y + r;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn erf(x: f64) -> f64 {
    let a = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * a);
    let poly = ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736)
        * t
        + 0.254_829_592)
        * t;
    x.signum() * (1.0 - poly * (-a * a).exp())
}

fn frame_reference(pixels: &mut [u8], scene: &Scene, frame: &WindowFrame, cut: bool) {
    let area = frame.area;
    let bounds = [area.x, area.y, area.width as i32, area.height as i32].map(f64::from);
    let radius = f64::from(frame.radius.min(area.width / 2).min(area.height / 2));
    let grown = |by: f64, down: f64| {
        [
            bounds[0] - by,
            bounds[1] + down - by,
            bounds[2] + 2.0 * by,
            bounds[3] + 2.0 * by,
        ]
    };
    let blend = |pixel: &mut [u8], color: [f64; 4], coverage: f64| {
        for c in 0..4 {
            let old = f64::from(pixel[c]) / 255.0;
            let new = color[c] * coverage + old * (1.0 - color[3] * coverage);
            pixel[c] = (new * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    };
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (i as u32 % scene.width, i as u32 / scene.width);
        let p = (f64::from(x) + 0.5, f64::from(y) + 0.5);
        let inside = (0.5 - distance_to(p, bounds, radius)).clamp(0.0, 1.0);
        let near =
            |at: f64, start: f64, length: f64| at < start + radius || at >= start + length - radius;
        if cut && near(p.0, bounds[0], bounds[2]) && near(p.1, bounds[1], bounds[3]) {
            for channel in pixel.iter_mut() {
                *channel = (f64::from(*channel) * inside).round() as u8;
            }
        }
        for shadow in frame.shadows.iter().rev() {
            let sigma = f64::from(shadow.blur) / 2.0;
            let spread = f64::from(shadow.spread);
            let corner = if radius > 0.0 { radius + spread } else { 0.0 };
            let d = distance_to(p, grown(spread, f64::from(shadow.down)), corner);
            let cast = if sigma > 0.0 {
                0.5 - 0.5 * erf(d / (sigma * 2f64.sqrt()))
            } else {
                (0.5 - d).clamp(0.0, 1.0)
            };
            blend(pixel, faded(shadow.color, scene), cast * (1.0 - inside));
        }
        if let Some((width, color)) = frame.outline {
            let width = f64::from(width);
            let inner = distance_to(p, grown(-width, 0.0), (radius - width).max(0.0));
            let ring = inside - (0.5 - inner).clamp(0.0, 1.0);
            blend(pixel, faded(color, scene), ring);
        }
    }
}

fn paint(pixels: &mut [u8], scene: &Scene, rows: &[Row], shift: i32, blend: &Blend) {
    for row in rows {
        for rect in row.backgrounds {
            blend_line(pixels, scene, &fill(rect, row.y + shift));
        }
        for corner in row.corners {
            blend_corner(pixels, scene, corner, row.y + shift);
        }
        for ring in row.rings {
            blend_ring(pixels, scene, ring, row.y + shift);
        }
    }
    for row in rows {
        for graph in row.graphs {
            blend_graph(pixels, scene, (graph, row.samples), row.y + shift);
        }
    }
    for (row, glyph) in rows
        .iter()
        .flat_map(|row| row.glyphs.iter().map(move |glyph| (row, glyph)))
    {
        let color = faded(glyph.color, scene);
        let bitmap = &*glyph.bitmap;
        let channels = bitmap.format.bytes_per_pixel();
        for y in 0..bitmap.height as i32 {
            for x in 0..bitmap.width as i32 {
                let (tx, ty) = (glyph.x + x, row.y + shift + glyph.y + y);
                if tx < 0 || ty < 0 || tx >= scene.width as i32 || ty >= scene.height as i32 {
                    continue;
                }
                let src = ((y * bitmap.width as i32 + x) as usize) * channels;
                let raw: [f64; 3] = match bitmap.format {
                    Format::Gray => [f64::from(bitmap.data[src]) / 255.0; 3],
                    Format::Lcd | Format::Color => {
                        [0, 1, 2].map(|c| f64::from(bitmap.data[src + c]) / 255.0)
                    }
                };
                let (color, mask) = match bitmap.format {
                    Format::Color => (
                        std::array::from_fn(|c| f64::from(bitmap.data[src + c]) / 255.0 * color[3]),
                        [1.0; 4],
                    ),
                    Format::Gray | Format::Lcd => {
                        let coverage = corrected(raw, glyph.color, bitmap.format, blend);
                        (color, [coverage[0], coverage[1], coverage[2], coverage[1]])
                    }
                };
                let dst = ((ty as u32 * scene.width + tx as u32) * 4) as usize;
                for c in 0..4 {
                    let old = f64::from(pixels[dst + c]) / 255.0;
                    let new = color[c] * mask[c] + old * (1.0 - color[3] * mask[c]);
                    pixels[dst + c] = (new * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    for row in rows {
        for line in row.decorations {
            let line = Decoration {
                y: row.y + shift + line.y,
                ..*line
            };
            blend_line(pixels, scene, &line);
        }
    }
}

fn pixel(frame: &Frame, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * frame.width + x) * 4) as usize;
    frame.pixels[at..at + 4].try_into().unwrap()
}

fn rect(x: i32, y: i32, (width, height): (u32, u32), color: Rgba) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
        color,
    }
}

fn underline(
    x: i32,
    y: i32,
    (width, height): (u32, u32),
    thickness: u32,
    style: LineStyle,
) -> Decoration {
    Decoration {
        x,
        y,
        width,
        height,
        thickness,
        style,
        color: WHITE,
    }
}

fn assert_close(frame: &Frame, scene: &Scene) {
    assert_blended(frame, scene, &PLAIN);
}

fn assert_blended(frame: &Frame, scene: &Scene, blend: &Blend) {
    let expected = reference(scene, blend);
    assert_eq!((frame.width, frame.height), (scene.width, scene.height));
    assert_eq!(frame.pixels.len(), expected.len());
    let worst = frame
        .pixels
        .iter()
        .zip(&expected)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap();
    assert!(worst <= 1, "largest difference {worst}");
}

// Exercises grayscale glyphs through the GPU.
// Simulates white text on an opaque dark background, as Ptyxis draws it,
// on lavapipe, compared with the same blend computed on the CPU.
#[test]
fn draws_grayscale_text_like_the_reference() {
    let _gpu = common::lock_gpu();
    // Draw a few letters.
    let bitmaps = bitmaps("Ag|", Antialias::Gray);
    let drawing = drawing(line(&bitmaps, 4, WHITE), DARK);
    let scene = drawing.scene();
    // Every channel is within one step of the reference.
    assert_close(&renderer().draw(&scene).unwrap(), &scene);
}

// Exercises subpixel glyphs through dual-source blending.
// Simulates Guake's white subpixel text on an opaque dark background.
#[test]
fn draws_subpixel_text_like_the_reference() {
    let _gpu = common::lock_gpu();
    // lavapipe offers dual-source blending.
    let mut renderer = renderer();
    assert!(renderer.draws_subpixel());
    // Draw a few letters.
    let bitmaps = bitmaps("Ag|", Antialias::Subpixel(SubpixelOrder::Rgb));
    let drawing = drawing(line(&bitmaps, 4, WHITE), DARK);
    let scene = drawing.scene();
    // Every channel is within one step of the reference.
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
}

// Exercises colored and translucent text in both modes.
// Simulates green text from a palette, opaque and at 78 percent, which
// shows swapped channels or a missed premultiplication.
#[test]
fn draws_colored_and_translucent_text() {
    let _gpu = common::lock_gpu();
    let green = Rgba::opaque(0x4e, 0x9a, 0x06);
    let faded = Rgba {
        r: 0xc4,
        g: 0xa0,
        b: 0x00,
        a: 200,
    };
    for antialias in [Antialias::Gray, Antialias::Subpixel(SubpixelOrder::Rgb)] {
        // Draw an opaque and a translucent word next to each other.
        let bitmaps = bitmaps("Ag", antialias);
        let mut glyphs = line(&bitmaps, 2, green);
        glyphs.extend(line(&bitmaps, 30, faded));
        let drawing = drawing(glyphs, DARK);
        let scene = drawing.scene();
        // Every channel is within one step of the reference.
        assert_close(&renderer().draw(&scene).unwrap(), &scene);
    }
}

// Exercises subpixel glyphs over a translucent background.
// Simulates Guake at transparency 73: the coverage of each subpixel
// blends into the window's premultiplied pixels, alpha included.
#[test]
fn keeps_subpixel_text_over_a_translucent_background() {
    let _gpu = common::lock_gpu();
    // Draw the letters over a background at 73 percent opacity.
    let bitmaps = bitmaps("Ag|", Antialias::Subpixel(SubpixelOrder::Rgb));
    let background = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 186,
    };
    let drawing = drawing(line(&bitmaps, 4, WHITE), background);
    let scene = drawing.scene();
    let frame = renderer().draw(&scene).unwrap();
    // Color and alpha follow the reference, and a covered pixel turns
    // more opaque than the background.
    assert_close(&frame, &scene);
    assert!(frame.pixels.chunks(4).any(|p| p[3] > 186));
}

// Exercises contrast and gamma correction in both modes.
// Simulates DirectWrite's defaults, gamma 1.8 with contrast 1.0 for
// grayscale and 0.5 for subpixel text, on dark text over a light
// background, where the contrast applies in full; on Guake's white text
// over an opaque and a translucent dark background, where only the gamma
// does; on mid-gray text, where the contrast applies in part; and on
// translucent dark text; compared with Windows Terminal's formulas
// computed on the CPU.
#[test]
fn corrects_contrast_and_gamma_like_the_reference() {
    let _gpu = common::lock_gpu();
    let dark_glass = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 186,
    };
    let faded = Rgba {
        r: 0x30,
        g: 0x30,
        b: 0x30,
        a: 0x80,
    };
    let gray = Rgba::opaque(0xa0, 0xa0, 0xa0);
    for (antialias, contrast) in [
        (Antialias::Gray, 1.0),
        (Antialias::Subpixel(SubpixelOrder::Rgb), 0.5),
    ] {
        let mut renderer = renderer_with(Correction {
            gamma: 1.8,
            contrast,
        });
        let blend = Blend {
            contrast: f64::from(contrast),
            ratios: DIRECTWRITE_RATIOS,
        };
        let bitmaps = bitmaps("Ag|", antialias);
        for (foreground, background) in [
            (DARK, LIGHT),
            (WHITE, DARK),
            (WHITE, dark_glass),
            (gray, DARK),
            (faded, LIGHT),
        ] {
            // Draw the letters with the correction on.
            let drawing = drawing(line(&bitmaps, 4, foreground), background);
            let scene = drawing.scene();
            let frame = renderer.draw(&scene).unwrap();
            // Every channel is within one step of the corrected reference,
            // and the correction changed the text.
            assert_blended(&frame, &scene, &blend);
            assert_ne!(frame.pixels, reference(&scene, &PLAIN));
        }
    }
}

// Exercises a correction the renderer cannot apply.
// Simulates a gamma past the end of DirectWrite's table.
#[test]
fn refuses_a_correction_out_of_range() {
    let _gpu = common::lock_gpu();
    // The renderer is not created.
    let options = RendererOptions {
        software: true,
        correction: Correction {
            gamma: 3.0,
            contrast: 0.0,
        },
    };
    let error = Renderer::new(options).err().unwrap();
    assert_eq!(error.kind(), BAD_CORRECTION);
}

// Exercises the order of a scene that mixes both formats.
// Simulates grayscale and subpixel glyphs drawn over each other, which
// must blend in scene order as cairo blends them.
#[test]
fn keeps_scene_order_across_formats() {
    let _gpu = common::lock_gpu();
    // A grayscale A, a subpixel A on top of it, and a grayscale A again.
    let gray = bitmaps("A", Antialias::Gray);
    let lcd = bitmaps("A", Antialias::Subpixel(SubpixelOrder::Rgb));
    let mut glyphs = line(&gray, 10, Rgba::opaque(255, 0, 0));
    glyphs.extend(line(&lcd, 11, Rgba::opaque(0, 255, 0)));
    glyphs.extend(line(&gray, 12, Rgba::opaque(0, 0, 255)));
    let drawing = drawing(glyphs, DARK);
    let scene = drawing.scene();
    // The result matches blending them one after the other.
    assert_close(&renderer().draw(&scene).unwrap(), &scene);
}

// Exercises color glyphs, as emoji fonts give them: they keep their own
// premultiplied colors, fade with the alpha of the text, blend in scene
// order with the text around them, and keep the alpha of a translucent
// background.
// Simulates an emoji of 8 by 8 px with soft edges, drawn opaque, at 78
// percent, under a grayscale glyph, and over a background at 73 percent.
#[test]
fn draws_color_glyphs_in_their_own_colors() {
    let _gpu = common::lock_gpu();
    // A square of colors whose alpha falls off toward its right edge.
    let emoji = color_square(8, |x, y| {
        let alpha = 255 - 30 * x;
        let premultiply = |value: u32| (value * alpha / 255) as u8;
        [
            premultiply(255),
            premultiply(32 * y),
            premultiply(40),
            alpha as u8,
        ]
    });
    let faded = Rgba { a: 200, ..WHITE };
    let gray = bitmaps("A", Antialias::Gray);
    for background in [DARK, Rgba { a: 186, ..DARK }] {
        // Draw it opaque, faded, and under a red letter.
        let mut glyphs = vec![
            at(4, 4, None, &emoji),
            Glyph {
                color: faded,
                ..at(20, 4, None, &emoji)
            },
            at(36, 4, None, &emoji),
        ];
        glyphs.extend(line(&gray, 36, Rgba::opaque(255, 0, 0)));
        let drawing = drawing(glyphs, background);
        let scene = drawing.scene();
        // Every channel is within one step of the reference.
        assert_close(&renderer().draw(&scene).unwrap(), &scene);
    }
}

// Exercises glyphs at the edges of the frame and empty glyphs.
// Simulates a line scrolled partly out of view and the space glyph.
#[test]
fn clips_glyphs_at_the_edges() {
    let _gpu = common::lock_gpu();
    // Letters cut by the left, top and right edges, and an empty bitmap.
    let bitmaps = bitmaps("Ag|", Antialias::Gray);
    let empty = Rc::new(Bitmap::empty(Format::Gray));
    let mut glyphs = line(&bitmaps, -6, WHITE);
    glyphs.extend(line(&bitmaps, WIDTH as i32 - 12, WHITE));
    glyphs.push(Glyph {
        x: 20,
        y: -10,
        key: None,
        bitmap: bitmaps[0].clone(),
        color: WHITE,
    });
    glyphs.push(Glyph {
        x: 5,
        y: 5,
        key: None,
        bitmap: empty,
        color: WHITE,
    });
    let drawing = drawing(glyphs, DARK);
    let scene = drawing.scene();
    // Only the visible parts are drawn.
    assert_close(&renderer().draw(&scene).unwrap(), &scene);
}

// Exercises cell backgrounds under the glyphs.
// Simulates grayscale and subpixel letters on a red cell and on a
// translucent blue one, a fill cut by the top and right edges of the
// frame, and two fills without an area, over an opaque and a translucent
// background.
#[test]
fn draws_cell_backgrounds_under_the_glyphs() {
    let _gpu = common::lock_gpu();
    let red = Rgba::opaque(0xcc, 0x66, 0x66);
    let blue = Rgba {
        r: 0x81,
        g: 0xa2,
        b: 0xbe,
        a: 128,
    };
    let glass = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 186,
    };
    for antialias in [Antialias::Gray, Antialias::Subpixel(SubpixelOrder::Rgb)] {
        for background in [DARK, glass] {
            // Draw the letters over the fills.
            let bitmaps = bitmaps("Ag", antialias);
            let mut drawing = drawing(line(&bitmaps, 4, WHITE), background);
            drawing.backgrounds = vec![
                rect(4, 4, (10, 20), red),
                rect(14, 4, (10, 20), blue),
                rect(WIDTH as i32 - 6, -4, (10, 10), WHITE),
                rect(30, 4, (0, 20), red),
                rect(30, 4, (10, 0), red),
            ];
            let scene = drawing.scene();
            let frame = renderer().draw(&scene).unwrap();
            // The frame matches the reference, where the glyphs cover the
            // fills; a fill shows in full where no glyph covers it, and the
            // fills without an area draw nothing.
            assert_close(&frame, &scene);
            assert_eq!(pixel(&frame, 5, 5), [0xcc, 0x66, 0x66, 255]);
            assert_eq!(pixel(&frame, WIDTH - 1, 0), [255; 4]);
            assert_eq!(pixel(&frame, 30, 10), pixel(&frame, 40, 10));
        }
    }
}

// Exercises the corners of a row, which round the edges of the tab bar.
// Simulates a quarter disc of 12 px with its center at each corner of its
// box, and the rest of each box, over a fill and over a translucent
// background, under a letter.
#[test]
fn draws_the_corners_of_a_row_under_the_glyphs() {
    let _gpu = common::lock_gpu();
    let red = Rgba::opaque(0xcc, 0x66, 0x66);
    let glass = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 186,
    };
    let centers = [
        Quadrant::TopLeft,
        Quadrant::TopRight,
        Quadrant::BottomLeft,
        Quadrant::BottomRight,
    ];
    for background in [DARK, glass] {
        // Draw a disc and the rest of its box for every center, the second
        // row of them over a fill, and a letter over the first disc.
        let bitmaps = bitmaps("A", Antialias::Gray);
        let mut drawing = drawing(line(&bitmaps, 2, WHITE), background);
        drawing.backgrounds = vec![rect(0, 16, (WIDTH, 12), red)];
        drawing.corners = centers
            .iter()
            .enumerate()
            .flat_map(|(i, &center)| {
                [false, true].map(|outside| Corner {
                    x: 14 * i as i32,
                    y: if outside { 16 } else { 2 },
                    radius: 12,
                    center,
                    outside,
                    color: WHITE,
                })
            })
            .collect();
        let scene = drawing.scene();
        let frame = renderer().draw(&scene).unwrap();
        // The frame matches the reference. A disc covers the pixel at its
        // center and leaves the opposite corner of its box, and the rest of
        // the box does the other way round.
        assert_close(&frame, &scene);
        assert_eq!(pixel(&frame, 42, 2), pixel(&frame, 60, 30));
        assert_eq!(pixel(&frame, 53, 13), [255; 4]);
        assert_eq!(pixel(&frame, 42, 16), [255; 4]);
        assert_eq!(pixel(&frame, 53, 27), [0xcc, 0x66, 0x66, 255]);
    }
}

// Exercises the rings of a row, which draw the dials of the system
// monitor.
// Simulates a whole ring, the part of a ring that starts at the top and
// runs 42 percent of a turn clockwise, and inside it a part that runs
// across the top, over a dark background.
#[test]
fn draws_the_rings_of_a_row() {
    let _gpu = common::lock_gpu();
    let red = Rgba::opaque(0xcc, 0x66, 0x66);
    let ring = |x, size, thickness, (start, sweep), color| Ring {
        x,
        y: 2,
        size,
        thickness,
        start,
        sweep,
        color,
    };
    let mut drawing = drawing(Vec::new(), DARK);
    drawing.rings = vec![
        ring(2, 28, 5, (0.0, 1.0), WHITE),
        ring(34, 28, 5, (0.0, 0.42), red),
        Ring {
            y: 7,
            ..ring(39, 18, 4, (0.9, 0.2), WHITE)
        },
    ];
    let scene = drawing.scene();
    let frame = renderer().draw(&scene).unwrap();
    // The frame matches the reference.
    assert_close(&frame, &scene);
    // The whole ring covers its band and leaves its center.
    assert_eq!(pixel(&frame, 16, 4), [255; 4]);
    assert_eq!(pixel(&frame, 16, 16), [0x30, 0x30, 0x30, 255]);
    // The part covers its band at the right, a quarter of a turn from
    // the top, and leaves it at the left.
    assert_eq!(pixel(&frame, 58, 16), [0xcc, 0x66, 0x66, 255]);
    assert_eq!(pixel(&frame, 36, 16), [0x30, 0x30, 0x30, 255]);
    // The inner part covers the top and leaves the bottom.
    assert_eq!(pixel(&frame, 48, 9), [255; 4]);
    assert_eq!(pixel(&frame, 48, 23), [0x30, 0x30, 0x30, 255]);
}

// Exercises the five styles of lines over the glyphs.
// Simulates the underlines that the terminal view gives cells 10 px wide
// at scale 1, 1 px thick, and cells 13 px wide at scale 2, 2 px thick, an
// opaque one and a faint one of each style, under letters with descenders.
#[test]
fn draws_decorations_over_the_glyphs() {
    let _gpu = common::lock_gpu();
    let faint = Rgba {
        r: 0xb5,
        g: 0xbd,
        b: 0x68,
        a: 128,
    };
    let styles = [
        (LineStyle::Single, 1),
        (LineStyle::Double, 3),
        (LineStyle::Curly, 0),
        (LineStyle::Dotted, 1),
        (LineStyle::Dashed, 1),
    ];
    for (width, thickness) in [(10, 1), (13, 2)] {
        // A row of letters, and under each one a line of the next style,
        // half of them faint.
        let bitmaps = bitmaps("Agjy|", Antialias::Gray);
        let mut drawing = Drawing {
            width: 72,
            ..drawing(line(&bitmaps, 2, WHITE), DARK)
        };
        let curly = (f64::from(width) / PI).ceil() as u32 + thickness;
        for (i, &(style, strokes)) in styles.iter().enumerate() {
            let height = if strokes == 0 {
                curly
            } else {
                strokes * thickness
            };
            let x = 2 + width as i32 * i as i32;
            let mut line = underline(x, 22, (width, height), thickness, style);
            if i % 2 == 1 {
                line.color = faint;
            }
            drawing.decorations.push(line);
        }
        let scene = drawing.scene();
        // Every channel is within one step of the reference.
        assert_close(&renderer().draw(&scene).unwrap(), &scene);
    }
}

// Exercises the patterns of the lines pixel by pixel.
// Simulates white dotted, dashed, double and curly underlines, 1 px
// thick, in cells 10 px wide on black, whose pixels follow from the rules
// rather than from the reference.
#[test]
fn draws_the_patterns_of_the_lines() {
    let _gpu = common::lock_gpu();
    let mut drawing = drawing(Vec::new(), BLACK);
    drawing.decorations = vec![
        underline(0, 0, (10, 1), 1, LineStyle::Dotted),
        underline(10, 0, (10, 1), 1, LineStyle::Dashed),
        underline(20, 0, (10, 3), 1, LineStyle::Double),
        underline(30, 0, (10, 5), 1, LineStyle::Curly),
    ];
    let scene = drawing.scene();
    let frame = renderer().draw(&scene).unwrap();
    let lit = |x, y| pixel(&frame, x, y)[1] > 200;
    // Five dots, one in each pair of pixels.
    let dots: Vec<u32> = (0..10).filter(|&x| lit(x, 0)).collect();
    assert_eq!(dots, [1, 3, 5, 7, 9]);
    // Two dashes, each a quarter of the cell long, with even gaps.
    let dashes: Vec<u32> = (10..20).filter(|&x| lit(x, 0)).collect();
    assert_eq!(dashes, [11, 12, 13, 16, 17, 18]);
    // Two strokes with a gap of one stroke between them.
    assert!((20..30).all(|x| lit(x, 0) && !lit(x, 1) && lit(x, 2)));
    // One wave, at the bottom at both ends and at the top in the middle.
    assert!(lit(30, 4) && lit(39, 4) && !lit(30, 0));
    assert!(lit(34, 0) && lit(35, 0) && !lit(34, 4));
}

// Exercises cursor shapes over the glyphs and the decorations.
// Simulates a bar cursor on an underlined letter, and the hollow box of a
// window without the focus around another letter.
#[test]
fn draws_cursor_shapes_over_the_decorations() {
    let _gpu = common::lock_gpu();
    let cursor = Rgba::opaque(0xc5, 0xc8, 0xc6);
    let green = Rgba::opaque(0x4e, 0x9a, 0x06);
    // Draw two letters, the first one underlined in green.
    let bitmaps = bitmaps("Ag", Antialias::Gray);
    let mut drawing = drawing(line(&bitmaps, 4, WHITE), DARK);
    let mut green_line = underline(4, 24, (10, 1), 1, LineStyle::Single);
    green_line.color = green;
    drawing.decorations.push(green_line);
    drawing.cursor = vec![
        rect(4, 6, (1, 20), cursor),
        rect(14, 6, (10, 1), cursor),
        rect(14, 25, (10, 1), cursor),
        rect(14, 7, (1, 18), cursor),
        rect(23, 7, (1, 18), cursor),
    ];
    let scene = drawing.scene();
    let frame = renderer().draw(&scene).unwrap();
    // The frame matches the reference, and the bar covers the underline.
    assert_close(&frame, &scene);
    assert_eq!(pixel(&frame, 4, 24), [0xc5, 0xc8, 0xc6, 255]);
    assert_eq!(pixel(&frame, 5, 24), [0x4e, 0x9a, 0x06, 255]);
}

// Exercises rows placed at their own tops.
// Simulates two terminal rows that hold the same letters, fills and
// underlines from their own tops, the second one 16 px lower, and a cursor
// placed in the frame.
#[test]
fn draws_each_row_from_its_top() {
    let _gpu = common::lock_gpu();
    let bitmaps = bitmaps("Ag", Antialias::Gray);
    let mut drawing = drawing(line(&bitmaps, 4, WHITE), DARK);
    drawing.glyphs.iter_mut().for_each(|glyph| glyph.y -= 10);
    drawing.backgrounds = vec![rect(4, 0, (10, 16), Rgba::opaque(0xcc, 0x66, 0x66))];
    drawing.decorations = vec![underline(14, 14, (10, 1), 1, LineStyle::Dotted)];
    drawing.cursor = vec![rect(24, 18, (1, 14), LIGHT)];
    let mut scene = drawing.scene();
    let first = scene.terminals[0].rows[0];
    scene.terminals[0].rows.push(Row {
        id: 1,
        y: 16,
        ..first
    });
    let frame = renderer().draw(&scene).unwrap();
    // The frame matches the reference, and the fill of the second row
    // starts 16 px below the first one.
    assert_close(&frame, &scene);
    assert_eq!(pixel(&frame, 5, 16), [0xcc, 0x66, 0x66, 255]);
}

// Exercises the opacity of a scene.
// Simulates a step of the band's fade: a frame of a fill, grayscale and
// subpixel letters, a decoration and a cursor over a translucent
// background, then the same rows kept at 40 percent opacity, which scales
// every color, the background included, without placing a row again.
#[test]
fn fades_the_whole_scene_by_its_opacity() {
    let _gpu = common::lock_gpu();
    let keys = keys(4);
    let mut glyphs = line(&bitmaps("Ag", Antialias::Gray), 4, WHITE);
    glyphs.extend(line(
        &bitmaps("Ag", Antialias::Subpixel(SubpixelOrder::Rgb)),
        30,
        LIGHT,
    ));
    for (glyph, &key) in glyphs.iter_mut().zip(&keys) {
        glyph.key = Some(key);
    }
    let background = Rgba {
        r: 0x28,
        g: 0x2c,
        b: 0x34,
        a: 204,
    };
    let mut drawing = drawing(glyphs, background);
    drawing.backgrounds = vec![rect(58, 4, (6, 24), Rgba::opaque(0xcc, 0x66, 0x66))];
    drawing.decorations = vec![underline(4, 24, (20, 1), 1, LineStyle::Single)];
    drawing.cursor = vec![rect(50, 6, (8, 20), LIGHT)];
    let mut renderer = renderer();
    // The first frame draws the scene at full opacity.
    let scene = drawing.scene();
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
    // The next frame keeps the row and fades all of it.
    drawing.opacity = 0.4;
    let mut faded = drawing.scene();
    faded.terminals[0].rows[0].damaged = false;
    let frame = renderer.draw(&faded).unwrap();
    assert_close(&frame, &drawing.scene());
    // The background keeps 40 percent of its alpha.
    assert_eq!(pixel(&frame, WIDTH - 1, HEIGHT - 1)[3], 82);
}

// Exercises rows that the renderer keeps from one frame to the next.
// Simulates two rows of keyed letters on fills, and a next frame where
// the first row is not damaged but comes with other colors, which a kept
// row does not take, while the damaged second row takes them.
#[test]
fn keeps_the_rows_that_are_not_damaged() {
    let _gpu = common::lock_gpu();
    let red = Rgba::opaque(0xcc, 0x66, 0x66);
    let green = Rgba::opaque(0x4e, 0x9a, 0x06);
    let keys = keys(2);
    let letters = |color| {
        let mut glyphs = line(&bitmaps("Ag", Antialias::Gray), 4, color);
        for (glyph, &key) in glyphs.iter_mut().zip(&keys) {
            glyph.key = Some(key);
            glyph.y -= 14;
        }
        glyphs
    };
    let mut renderer = renderer();
    // The first frame draws both rows.
    let first = [
        content(1, 0, red, letters(WHITE)),
        content(2, 16, red, letters(WHITE)),
    ];
    assert_close(&renderer.draw(&band(&first)).unwrap(), &band(&first));
    // The next frame keeps the first row as it was.
    let given = [
        kept(content(1, 0, green, letters(LIGHT))),
        content(2, 16, green, letters(LIGHT)),
    ];
    let shown = [
        content(1, 0, red, letters(WHITE)),
        content(2, 16, green, letters(LIGHT)),
    ];
    assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&shown));
}

// Exercises kept rows of both formats.
// Simulates three rows of keyed letters, in grayscale, subpixel and
// grayscale, and a next frame that keeps the first two and damages the
// third, so that it draws ranges of both buffers placed in two frames.
#[test]
fn keeps_rows_of_both_formats() {
    let _gpu = common::lock_gpu();
    let keys = keys(2);
    let letters = |antialias, color| {
        let mut glyphs = line(&bitmaps("Ag", antialias), 4, color);
        for (glyph, &key) in glyphs.iter_mut().zip(&keys) {
            glyph.key = Some(key);
            glyph.y -= 14;
        }
        glyphs
    };
    let row =
        |id, antialias, color| content(id, 10 * (id as i32 - 1), DARK, letters(antialias, color));
    let mut renderer = renderer();
    let modes = [
        Antialias::Gray,
        Antialias::Subpixel(SubpixelOrder::Rgb),
        Antialias::Gray,
    ];
    // The first frame draws the three rows.
    let first: Vec<Content> = modes
        .iter()
        .zip(1..)
        .map(|(&mode, id)| row(id, mode, WHITE))
        .collect();
    assert_close(&renderer.draw(&band(&first)).unwrap(), &band(&first));
    // The next frame keeps the first two rows as they were.
    let given = [
        kept(row(1, modes[0], LIGHT)),
        kept(row(2, modes[1], LIGHT)),
        row(3, modes[2], LIGHT),
    ];
    let shown = [
        row(1, modes[0], WHITE),
        row(2, modes[1], WHITE),
        row(3, modes[2], LIGHT),
    ];
    assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&shown));
}

// Exercises more rows than the first table of row tops holds.
// Simulates 300 rows, each a one-pixel fill of its own color, drawn in
// full, then kept, then kept one pixel lower, which makes the renderer
// replace its table of tops and the bind groups that point to it.
#[test]
fn keeps_more_rows_than_the_first_table_of_tops() {
    let _gpu = common::lock_gpu();
    let rows = |damaged, down| -> Vec<Content> {
        (0..300u64)
            .map(|i| Content {
                id: i,
                y: (i / 64) as i32 + down,
                damaged,
                backgrounds: vec![rect(
                    (i % 64) as i32,
                    0,
                    (1, 1),
                    Rgba::opaque((i * 37 % 256) as u8, (i * 91 % 256) as u8, 0x80),
                )],
                glyphs: Vec::new(),
            })
            .collect()
    };
    let mut renderer = renderer();
    for (damaged, down) in [(true, 0), (false, 0), (false, 1)] {
        // Every frame matches the reference.
        let given = rows(damaged, down);
        let shown = rows(true, down);
        assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&shown));
    }
}

// Exercises a frame that fails after some of its rows were placed.
// Simulates a row with a fill and a keyed letter, and a second row with a
// glyph wider than the largest atlas, which fails the frame, and then the
// first row alone, not damaged.
#[test]
fn places_every_row_again_after_a_failed_frame() {
    let _gpu = common::lock_gpu();
    let red = Rgba::opaque(0xcc, 0x66, 0x66);
    let key = keys(1)[0];
    let letter = square(12, |x, y| (x * 20 + y) as u8);
    let wide = Rc::new(Bitmap {
        format: Format::Gray,
        width: 4097,
        height: 1,
        left: 0,
        top: 0,
        data: vec![255; 4097],
    });
    let top = || content(1, 0, red, vec![at(4, 0, Some(key), &letter)]);
    let mut renderer = renderer();
    // The frame with the wide glyph fails.
    let first = [top(), content(2, 16, DARK, vec![at(0, 0, None, &wide)])];
    let error = renderer.draw(&band(&first)).err().unwrap();
    assert_eq!(error.kind(), ATLAS_FULL);
    // The next frame draws the first row in full, though it is not
    // damaged.
    let given = [kept(top())];
    assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&[top()]));
}

// Exercises kept rows that move.
// Simulates a line feed: of three rows 10 px tall, the last two move up
// one row without damage, and a new row comes in at the bottom. The moved
// rows come with other colors, which they do not take.
#[test]
fn moves_kept_rows_to_their_new_tops() {
    let _gpu = common::lock_gpu();
    let colors = [
        Rgba::opaque(0xcc, 0x66, 0x66),
        Rgba::opaque(0x4e, 0x9a, 0x06),
        Rgba::opaque(0x81, 0xa2, 0xbe),
        Rgba::opaque(0xf0, 0xc6, 0x74),
    ];
    let mut renderer = renderer();
    // The first frame draws three rows.
    let first: Vec<Content> = (0..3)
        .map(|i| content(i + 1, 10 * i as i32, colors[i as usize], Vec::new()))
        .collect();
    renderer.draw(&band(&first)).unwrap();
    // The next frame shows the second and third rows one row higher, in
    // their first colors, and the new row below them.
    let given = [
        kept(content(2, 0, WHITE, Vec::new())),
        kept(content(3, 10, WHITE, Vec::new())),
        content(4, 20, colors[3], Vec::new()),
    ];
    let shown = [
        content(2, 0, colors[1], Vec::new()),
        content(3, 10, colors[2], Vec::new()),
        content(4, 20, colors[3], Vec::new()),
    ];
    assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&shown));
}

// Exercises the offset and the area of a scene.
// Simulates a view scrolled by pixels: three rows 10 px tall that the
// renderer keeps, moved up 4 px and cut at 24 px with the cursor in the
// second row, then cut by an area below the frame. The kept rows come
// with other colors, which they do not take.
#[test]
fn moves_kept_rows_by_the_offset_and_clips_them_to_the_area() {
    let _gpu = common::lock_gpu();
    let colors = [
        Rgba::opaque(0xcc, 0x66, 0x66),
        Rgba::opaque(0x4e, 0x9a, 0x06),
        Rgba::opaque(0x81, 0xa2, 0xbe),
    ];
    let rgba = |color: Rgba| [color.r, color.g, color.b, color.a];
    let rows = |fills: [Rgba; 3]| -> Vec<Content> {
        (0..3)
            .map(|i| content(i as u64 + 1, 10 * i as i32, fills[i], Vec::new()))
            .collect()
    };
    let cursor = [rect(10, 10, (2, 10), LIGHT)];
    fn moved<'a>(rows: &'a [Content], cursor: &'a [Rect], area: Area) -> Scene<'a> {
        let terminal = Terminal {
            offset: 4,
            area,
            cursor,
            ..terminal(rows)
        };
        Scene {
            terminals: vec![terminal],
            ..band(&[])
        }
    }
    let cut = Area {
        x: 0,
        y: 0,
        width: WIDTH,
        height: 24,
    };
    let mut renderer = renderer();
    // The first frame draws the three rows where they are.
    let first = rows(colors);
    renderer.draw(&band(&first)).unwrap();
    // The next frame moves the kept rows and the cursor up and cuts them
    // at the area.
    let given: Vec<Content> = rows([WHITE; 3]).into_iter().map(kept).collect();
    let frame = renderer.draw(&moved(&given, &cursor, cut)).unwrap();
    assert_close(&frame, &moved(&first, &cursor, cut));
    assert_eq!(pixel(&frame, 0, 0), rgba(colors[0]));
    assert_eq!(pixel(&frame, 0, 6), rgba(colors[1]));
    assert_eq!(pixel(&frame, 0, 23), rgba(colors[2]));
    assert_eq!(pixel(&frame, 0, 24), rgba(DARK));
    assert_eq!(pixel(&frame, 10, 6), rgba(LIGHT));
    // An area below the frame leaves only the background.
    let below = Area { y: 40, ..cut };
    let frame = renderer.draw(&moved(&given, &cursor, below)).unwrap();
    assert!(
        frame
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .all(|pixel| *pixel == rgba(DARK))
    );
}

// Exercises several terminals in one frame.
// Simulates two panes side by side whose rows share their ids: the left
// one draws where it is, the right one is scrolled by 4 px, and the fills
// of both reach into the other half. A next frame keeps every row but
// comes with other colors, which kept rows do not take.
#[test]
fn draws_each_terminal_in_its_own_area_with_its_own_rows() {
    let _gpu = common::lock_gpu();
    let left = [
        Rgba::opaque(0xcc, 0x66, 0x66),
        Rgba::opaque(0x4e, 0x9a, 0x06),
    ];
    let right = [
        Rgba::opaque(0x81, 0xa2, 0xbe),
        Rgba::opaque(0xf0, 0xc6, 0x74),
    ];
    let rgba = |color: Rgba| [color.r, color.g, color.b, color.a];
    let rows = |fills: [Rgba; 2]| -> Vec<Content> {
        (0..2)
            .map(|i| content(i as u64 + 1, 10 * i as i32, fills[i], Vec::new()))
            .collect()
    };
    let cursors = [rect(4, 2, (2, 8), LIGHT), rect(40, 12, (2, 8), LIGHT)];
    fn split<'a>(panes: &'a [Vec<Content>; 2], cursors: &'a [Rect; 2]) -> Scene<'a> {
        let half = |x: i32| Area {
            x,
            y: 0,
            width: WIDTH / 2,
            height: HEIGHT,
        };
        let left = Terminal {
            key: 1,
            area: half(0),
            cursor: &cursors[..1],
            ..terminal(&panes[0])
        };
        let right = Terminal {
            key: 2,
            area: half(WIDTH as i32 / 2),
            offset: 4,
            cursor: &cursors[1..],
            ..terminal(&panes[1])
        };
        Scene {
            terminals: vec![left, right],
            ..band(&[])
        }
    }
    let mut renderer = renderer();
    // The first frame draws each pane inside its half, the right one with
    // its rows and its cursor 4 px higher.
    let first = [rows(left), rows(right)];
    let frame = renderer.draw(&split(&first, &cursors)).unwrap();
    assert_close(&frame, &split(&first, &cursors));
    assert_eq!(pixel(&frame, 31, 0), rgba(left[0]));
    assert_eq!(pixel(&frame, 32, 0), rgba(right[0]));
    assert_eq!(pixel(&frame, 31, 10), rgba(left[1]));
    assert_eq!(pixel(&frame, 32, 6), rgba(right[1]));
    assert_eq!(pixel(&frame, 32, 16), rgba(DARK));
    assert_eq!(pixel(&frame, 4, 2), rgba(LIGHT));
    assert_eq!(pixel(&frame, 40, 8), rgba(LIGHT));
    assert_eq!(pixel(&frame, 40, 17), rgba(DARK));
    // The next frame keeps the rows of each pane apart.
    let given = [
        rows([WHITE; 2]).into_iter().map(kept).collect(),
        rows([WHITE; 2]).into_iter().map(kept).collect(),
    ];
    let frame = renderer.draw(&split(&given, &cursors)).unwrap();
    assert_close(&frame, &split(&first, &cursors));
}

// Exercises a terminal that leaves the scene and comes back.
// Simulates a switch to another tab, whose rows share their ids with
// those of the first, and back, with no row of the first tab changed
// while it was hidden.
#[test]
fn draws_a_terminal_that_comes_back_with_its_own_rows() {
    let _gpu = common::lock_gpu();
    let colors = [
        Rgba::opaque(0xcc, 0x66, 0x66),
        Rgba::opaque(0x4e, 0x9a, 0x06),
    ];
    let others = [
        Rgba::opaque(0x81, 0xa2, 0xbe),
        Rgba::opaque(0xf0, 0xc6, 0x74),
    ];
    let rows = |fills: [Rgba; 2]| -> Vec<Content> {
        (0..2)
            .map(|i| content(i as u64 + 1, 10 * i as i32, fills[i], Vec::new()))
            .collect()
    };
    fn tab(key: u64, rows: &[Content]) -> Scene<'_> {
        Scene {
            terminals: vec![Terminal {
                key,
                ..terminal(rows)
            }],
            ..band(&[])
        }
    }
    let mut renderer = renderer();
    // The first tab shows, then the second one.
    let first = rows(colors);
    renderer.draw(&tab(1, &first)).unwrap();
    let second = rows(others);
    renderer.draw(&tab(2, &second)).unwrap();
    // The first tab shows again with no row damaged, and draws its own.
    let again: Vec<Content> = rows(colors).into_iter().map(kept).collect();
    let frame = renderer.draw(&tab(1, &again)).unwrap();
    assert_close(&frame, &tab(1, &first));
    assert_eq!(pixel(&frame, 0, 0), [0xcc, 0x66, 0x66, 0xff]);
    assert_eq!(pixel(&frame, 0, 10), [0x4e, 0x9a, 0x06, 0xff]);
}

// Exercises the strips of a scene.
// Simulates the strip of window mode over a terminal scrolled by pixels:
// the strip stays where it is while the offset moves the rows of the
// terminal up, is not cut by the area of the terminal, and keeps its
// instances from frame to frame under the same id as a row of the
// terminal.
#[test]
fn draws_strips_where_they_are_over_the_whole_frame() {
    let _gpu = common::lock_gpu();
    let colors = [
        Rgba::opaque(0xcc, 0x66, 0x66),
        Rgba::opaque(0x4e, 0x9a, 0x06),
    ];
    let strip_color = Rgba::opaque(0x2e, 0x2e, 0x32);
    let rgba = |color: Rgba| [color.r, color.g, color.b, color.a];
    let glyph = square(6, |x, y| (x * 40 + y * 10) as u8);
    let key = keys(1)[0];
    let strip = |fill: Rgba| Content {
        id: 1,
        y: 0,
        damaged: true,
        backgrounds: vec![rect(0, 0, (WIDTH, 10), fill)],
        glyphs: vec![at(2, 2, Some(key), &glyph)],
    };
    fn scene<'a>(rows: &'a [Content], strip: &'a Content) -> Scene<'a> {
        let as_row = |row: &'a Content| Row {
            id: row.id,
            y: row.y,
            damaged: row.damaged,
            backgrounds: &row.backgrounds,
            corners: &[],
            rings: &[],
            glyphs: &row.glyphs,
            decorations: &[],
            graphs: &[],
            samples: &[],
        };
        let terminal = Terminal {
            offset: 4,
            area: Area {
                x: 0,
                y: 10,
                width: WIDTH,
                height: 20,
            },
            ..terminal(rows)
        };
        Scene {
            terminals: vec![terminal],
            strips: vec![as_row(strip)],
            ..band(&[])
        }
    }
    let rows = |fills: [Rgba; 2]| -> Vec<Content> {
        (0..2)
            .map(|i| content(i as u64 + 1, 10 + 10 * i as i32, fills[i], Vec::new()))
            .collect()
    };
    let mut renderer = renderer();
    // The first frame draws the strip at the top, over the part of the
    // first row that the offset moves under it.
    let first = rows(colors);
    let drawn = strip(strip_color);
    let frame = renderer.draw(&scene(&first, &drawn)).unwrap();
    assert_close(&frame, &scene(&first, &drawn));
    assert_eq!(pixel(&frame, 30, 0), rgba(strip_color));
    assert_eq!(pixel(&frame, 30, 9), rgba(strip_color));
    assert_eq!(pixel(&frame, 30, 10), rgba(colors[0]));
    assert_eq!(pixel(&frame, 30, 16), rgba(colors[1]));
    // The next frame keeps the strip and the rows that it holds.
    let given: Vec<Content> = rows([WHITE; 2]).into_iter().map(kept).collect();
    let frame = renderer.draw(&scene(&given, &kept(strip(WHITE)))).unwrap();
    assert_close(&frame, &scene(&first, &drawn));
}

// Exercises the body of a scene.
// Simulates the window of window mode inside its transparent margin of
// 8 px: the background covers only the body, a row of the terminal and a
// strip are drawn over it, and the margin stays clear, also when the next
// frame keeps every row; then the body grows and goes away.
#[test]
fn draws_the_background_only_inside_the_body() {
    let _gpu = common::lock_gpu();
    let body = Area {
        x: 8,
        y: 8,
        width: WIDTH - 16,
        height: HEIGHT - 16,
    };
    let fills = [rect(8, 0, (10, 4), LIGHT)];
    fn scene<'a>(body: Area, fills: &'a [Rect], damaged: bool) -> Scene<'a> {
        let row = Row {
            id: 1,
            y: 12,
            damaged,
            backgrounds: fills,
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        };
        let terminal = Terminal {
            rows: vec![row],
            ..terminal(&[])
        };
        Scene {
            body: Some(body),
            terminals: vec![terminal],
            strips: vec![Row { y: 8, ..row }],
            ..band(&[])
        }
    }
    let mut renderer = renderer();
    for damaged in [true, false] {
        let frame = renderer.draw(&scene(body, &fills, damaged)).unwrap();
        assert_close(&frame, &scene(body, &fills, true));
        // The margin is clear, the body has the background, and the fills
        // of the row and of the strip lie over it.
        assert_eq!(pixel(&frame, 2, 2), [0; 4]);
        assert_eq!(pixel(&frame, WIDTH - 3, HEIGHT - 3), [0; 4]);
        assert_eq!(pixel(&frame, 30, 20), [DARK.r, DARK.g, DARK.b, 255]);
        assert_eq!(pixel(&frame, 9, 9), [LIGHT.r, LIGHT.g, LIGHT.b, 255]);
        assert_eq!(pixel(&frame, 9, 13), [LIGHT.r, LIGHT.g, LIGHT.b, 255]);
    }
    // A body that grows, as in a resize, takes its new size, and a scene
    // without one, as a maximized window, has the background everywhere,
    // with no fill of the body left over.
    let grown = Area {
        width: WIDTH - 8,
        height: HEIGHT - 8,
        ..body
    };
    let frame = renderer.draw(&scene(grown, &fills, false)).unwrap();
    assert_close(&frame, &scene(grown, &fills, true));
    assert_eq!(
        pixel(&frame, WIDTH - 3, HEIGHT - 3),
        [DARK.r, DARK.g, DARK.b, 255]
    );
    let whole = |damaged| Scene {
        body: None,
        ..scene(body, &fills, damaged)
    };
    let frame = renderer.draw(&whole(false)).unwrap();
    assert_close(&frame, &whole(true));
    assert_eq!(pixel(&frame, 2, 2), [DARK.r, DARK.g, DARK.b, 255]);
}

// Exercises a row with a glyph that has no key.
// Simulates a row of the sample's full blocks, which the renderer places
// again on every frame, and in the next frame a damaged row whose glyph
// without a key may take the atlas space that the first one had.
#[test]
fn places_rows_with_glyphs_without_a_key_on_every_frame() {
    let _gpu = common::lock_gpu();
    let block = square(10, |x, y| (x * 20 + y * 3) as u8);
    let other = square(10, |x, y| 255 - (x * 7 + y * 11) as u8);
    let mut renderer = renderer();
    let blocks = content(1, 0, DARK, vec![at(2, 0, None, &block)]);
    renderer.draw(&band(&[blocks])).unwrap();
    // The kept row still shows its own block.
    let given = [
        kept(content(1, 0, DARK, vec![at(2, 0, None, &block)])),
        content(2, 16, DARK, vec![at(2, 0, None, &other)]),
    ];
    assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&given));
}

// Exercises full instance buffers.
// Simulates a kept row, and a row of 300 fills that changes color on each
// of 12 frames, more than the first buffers hold, so that the renderer
// places every row again in larger ones.
#[test]
fn places_every_row_again_when_its_buffers_are_full() {
    let _gpu = common::lock_gpu();
    let mut renderer = renderer();
    let top = || content(1, 0, Rgba::opaque(0xcc, 0x66, 0x66), Vec::new());
    for frame in 0..12u8 {
        let color = Rgba::opaque(frame * 20, 255 - frame * 20, 0x80);
        let fills: Vec<Rect> = (0..300)
            .map(|i| rect(i % WIDTH as i32, 12 + i / WIDTH as i32, (1, 1), color))
            .collect();
        let dots = || Content {
            id: 2,
            y: 0,
            damaged: true,
            backgrounds: fills.clone(),
            glyphs: Vec::new(),
        };
        // Every frame matches the reference, the kept row included.
        let given = [if frame == 0 { top() } else { kept(top()) }, dots()];
        let shown = [top(), dots()];
        assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&shown));
    }
}

// Exercises a strip that fills the instance buffers.
// Simulates a strip that turns from one fill into 3000, more than twice
// the first buffers hold, over a kept row of the terminal, so that the
// renderer places every row and strip again in buffers large enough for
// both.
#[test]
fn places_strips_again_with_the_rows_in_larger_buffers() {
    let _gpu = common::lock_gpu();
    let mut renderer = renderer();
    let top = || content(1, 16, Rgba::opaque(0xcc, 0x66, 0x66), Vec::new());
    let strip = |fills: Vec<Rect>| Content {
        id: 1,
        y: 0,
        damaged: true,
        backgrounds: fills,
        glyphs: Vec::new(),
    };
    fn scene<'a>(rows: &'a [Content], strip: &'a Content) -> Scene<'a> {
        Scene {
            strips: vec![Row {
                id: strip.id,
                y: strip.y,
                damaged: strip.damaged,
                backgrounds: &strip.backgrounds,
                corners: &[],
                rings: &[],
                glyphs: &strip.glyphs,
                decorations: &[],
                graphs: &[],
                samples: &[],
            }],
            ..band(rows)
        }
    }
    // The first frame draws the row and a strip of one fill.
    let one = strip(vec![rect(0, 0, (WIDTH, 10), LIGHT)]);
    let first = [top()];
    assert_close(
        &renderer.draw(&scene(&first, &one)).unwrap(),
        &scene(&first, &one),
    );
    // The next frame keeps the row under a strip of 3000 dots.
    let color = Rgba::opaque(0x4e, 0x9a, 0x06);
    let dots: Vec<Rect> = (0..3000)
        .map(|i| rect(i % WIDTH as i32, i / WIDTH as i32 % 10, (1, 1), color))
        .collect();
    let many = strip(dots);
    let frame = renderer.draw(&scene(&[kept(top())], &many)).unwrap();
    assert_close(&frame, &scene(&first, &many));
}

// Exercises a full atlas while the renderer keeps rows.
// Simulates a kept row with a keyed letter, and 40 frames that each add a
// damaged row with a 200x200 glyph of its own, more than a 1024x1024 atlas
// holds, so that some frames must evict glyphs.
#[test]
fn keeps_the_glyphs_of_kept_rows_when_the_atlas_is_full() {
    let _gpu = common::lock_gpu();
    let keys = keys(41);
    let letter = square(12, |x, y| (x * 20 + y) as u8);
    let large: Vec<Rc<Bitmap>> = (0..40)
        .map(|i| square(200, move |x, y| ((i * 5 + x + y) % 256) as u8))
        .collect();
    let mut renderer = renderer();
    for (frame, (&key, bitmap)) in keys[1..].iter().zip(&large).enumerate() {
        let top = content(1, 0, DARK, vec![at(4, 0, Some(keys[0]), &letter)]);
        let below = content(2, 16, DARK, vec![at(0, 0, Some(key), bitmap)]);
        let given = [if frame == 0 { top } else { kept(top) }, below];
        let shown = [
            content(1, 0, DARK, vec![at(4, 0, Some(keys[0]), &letter)]),
            content(2, 16, DARK, vec![at(0, 0, Some(key), bitmap)]),
        ];
        // Every frame matches the reference, the kept letter included.
        assert_close(&renderer.draw(&band(&given)).unwrap(), &band(&shown));
    }
}

// Exercises rows that leave the scene and rows that share an id.
// Simulates two rows, a next frame with the second row only, and a third
// frame that gives that row twice, the second time higher.
#[test]
fn draws_only_the_rows_of_the_scene() {
    let _gpu = common::lock_gpu();
    let red = Rgba::opaque(0xcc, 0x66, 0x66);
    let green = Rgba::opaque(0x4e, 0x9a, 0x06);
    let mut renderer = renderer();
    let first = [
        content(1, 0, red, Vec::new()),
        content(2, 16, green, Vec::new()),
    ];
    renderer.draw(&band(&first)).unwrap();
    // The row that left is not drawn.
    let second = [kept(content(2, 16, green, Vec::new()))];
    let frame = renderer.draw(&band(&second)).unwrap();
    assert_close(&frame, &band(&[content(2, 16, green, Vec::new())]));
    // A row given twice is drawn twice.
    let third = [
        kept(content(2, 16, green, Vec::new())),
        kept(content(2, 2, green, Vec::new())),
    ];
    let shown = [
        content(2, 16, green, Vec::new()),
        content(2, 2, green, Vec::new()),
    ];
    assert_close(&renderer.draw(&band(&third)).unwrap(), &band(&shown));
}

// Exercises a glyph that the atlas keeps from one frame to the next.
// Simulates, in grayscale and in subpixel, a frame that draws a glyph with
// a key and one without, and a next frame that gives other bytes for both:
// only the glyph without a key is uploaded again, so the other one keeps
// the bytes of the first frame.
#[test]
fn uploads_only_the_glyphs_missing_from_the_atlas() {
    let _gpu = common::lock_gpu();
    let key = keys(1)[0];
    let firsts = [
        square(12, |x, y| (x * 20 + y) as u8),
        lcd_square(12, |x, y| (x * 7 + y) as u8),
    ];
    let others = [
        square(12, |x, y| 255 - (x * 20 + y) as u8),
        lcd_square(12, |x, y| 255 - (x * 7 + y) as u8),
    ];
    for (first, other) in firsts.iter().zip(&others) {
        let mut renderer = renderer();
        // The first frame draws both glyphs from the first bytes.
        let drawn = drawing(
            vec![at(4, 10, Some(key), first), at(30, 10, None, first)],
            DARK,
        );
        let drawn = drawn.scene();
        assert_close(&renderer.draw(&drawn).unwrap(), &drawn);
        // The next frame draws the glyph with the key from the first
        // bytes, and the other one from the new bytes.
        let given = drawing(
            vec![at(4, 10, Some(key), other), at(30, 10, None, other)],
            DARK,
        );
        let shown = drawing(
            vec![at(4, 10, Some(key), first), at(30, 10, None, other)],
            DARK,
        );
        assert_close(&renderer.draw(&given.scene()).unwrap(), &shown.scene());
    }
}

// Exercises a glyph that the atlas evicted and a glyph that it kept.
// Simulates 40 frames that each draw a 200x200 glyph of their own, more
// than a 1024x1024 atlas holds, then a frame that gives other bytes for the
// last glyph and the first one.
#[test]
fn uploads_an_evicted_glyph_again() {
    let _gpu = common::lock_gpu();
    let keys = keys(40);
    let glyphs: Vec<Rc<Bitmap>> = (0..40)
        .map(|i| square(200, move |x, y| ((i * 5 + x + y) % 256) as u8))
        .collect();
    let mut renderer = renderer();
    // Each frame draws its own glyph.
    for (&key, bitmap) in keys.iter().zip(&glyphs) {
        renderer
            .draw(&drawing(vec![at(0, 0, Some(key), bitmap)], DARK).scene())
            .unwrap();
    }
    // The last glyph is still in the atlas and keeps its first bytes; the
    // first one was evicted, so its new bytes are uploaded. Each shows in
    // its own half of the frame.
    let other = square(200, |x, y| ((x * 3 + y * 7) % 256) as u8);
    let given = drawing(
        vec![
            at(-168, 0, Some(keys[39]), &other),
            at(32, 0, Some(keys[0]), &other),
        ],
        DARK,
    );
    let shown = drawing(
        vec![
            at(-168, 0, Some(keys[39]), &glyphs[39]),
            at(32, 0, Some(keys[0]), &other),
        ],
        DARK,
    );
    assert_close(&renderer.draw(&given.scene()).unwrap(), &shown.scene());
}

// Exercises a frame whose glyphs do not fit in the first atlas.
// Simulates a subpixel glyph with a key and one without, then 40 distinct
// 200x200 grayscale glyphs, more than a 1024x1024 atlas holds, each showing
// its top-left corner next to the others, in one frame drawn twice. The
// subpixel glyphs are placed again when the grayscale atlas grows.
#[test]
fn grows_the_atlas_for_a_frame_that_fills_it() {
    let _gpu = common::lock_gpu();
    let keys = keys(41);
    let lcd = lcd_square(8, |x, y| (x * 9 + y * 5) as u8);
    let glyphs: Vec<Rc<Bitmap>> = (0..40)
        .map(|i| {
            square(200, move |x, y| {
                if x < 8 && y < 8 {
                    ((i * 4 + x * 8 + y) % 255 + 1) as u8
                } else {
                    0
                }
            })
        })
        .collect();
    let subpixel = [at(320, 0, Some(keys[40]), &lcd), at(328, 0, None, &lcd)];
    let grayscale = keys
        .iter()
        .zip(&glyphs)
        .enumerate()
        .map(|(i, (&key, bitmap))| at(8 * i as i32, 0, Some(key), bitmap));
    let drawing = Drawing {
        width: 336,
        height: 8,
        ..drawing(subpixel.into_iter().chain(grayscale).collect(), DARK)
    };
    let scene = drawing.scene();
    let mut renderer = renderer();
    // Both frames match the reference.
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
}

// Exercises the limit of the largest atlas.
// Simulates a frame of 17 distinct 1000x1000 glyphs, more than a 4096x4096
// atlas holds, a glyph wider than that atlas, and then ordinary text.
#[test]
fn reports_a_full_atlas() {
    let _gpu = common::lock_gpu();
    let large: Vec<Rc<Bitmap>> = (0..17).map(|i| square(1000, move |_, _| i)).collect();
    let wide = Rc::new(Bitmap {
        format: Format::Gray,
        width: 4097,
        height: 1,
        left: 0,
        top: 0,
        data: vec![255; 4097],
    });
    let mut renderer = renderer();
    // The frame of large glyphs is refused.
    let glyphs = large.iter().map(|bitmap| at(0, 0, None, bitmap)).collect();
    let error = renderer.draw(&drawing(glyphs, DARK).scene()).err().unwrap();
    assert_eq!(error.kind(), ATLAS_FULL);
    // So is the wide glyph.
    let error = renderer
        .draw(&drawing(vec![at(0, 0, None, &wide)], DARK).scene())
        .err()
        .unwrap();
    assert_eq!(error.kind(), ATLAS_FULL);
    // The renderer still draws text afterwards.
    let text = bitmaps("Ag|", Antialias::Gray);
    let drawing = drawing(line(&text, 4, WHITE), DARK);
    let scene = drawing.scene();
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
}

// Exercises scenes the GPU cannot hold.
// Simulates a window without a size yet, and one wider than the GPU's
// largest texture.
#[test]
fn refuses_scenes_it_cannot_draw() {
    let _gpu = common::lock_gpu();
    let mut renderer = renderer();
    // A zero-sized scene is an error, not a crash.
    let empty = Scene {
        width: 0,
        height: 10,
        background: DARK,
        ..Default::default()
    };
    let error = renderer.draw(&empty).err().unwrap();
    assert_eq!(error.kind(), EMPTY_SCENE);
    // So is one past the device's limit.
    let wide = Scene {
        width: renderer.max_size() + 1,
        height: 10,
        background: DARK,
        ..Default::default()
    };
    let error = renderer.draw(&wide).err().unwrap();
    assert_eq!(error.kind(), TOO_LARGE);
}

// Exercises a scene wider than wgpu's lowest default limit.
// Simulates a band across a 2560 px wide monitor.
#[test]
fn draws_a_scene_as_wide_as_a_monitor() {
    let _gpu = common::lock_gpu();
    let mut renderer = renderer();
    let bitmaps = bitmaps("A", Antialias::Gray);
    let drawing = Drawing {
        width: 2560,
        height: 24,
        ..drawing(line(&bitmaps, 2500, WHITE), DARK)
    };
    let frame = renderer.draw(&drawing.scene()).unwrap();
    assert_eq!(frame.pixels.len(), 2560 * 24 * 4);
}

// Exercises the zoom of a scene, which shrinks the whole frame around its
// middle.
// Simulates a band through a hide: a frame of two fills, green on the left
// half and blue on the right one, drawn at full size, at half its size,
// at half its size and half its opacity, and then smaller as a frame of
// another size, as after a resize.
#[test]
fn draws_the_frame_smaller_around_its_middle_at_a_zoom() {
    let _gpu = common::lock_gpu();
    let mut renderer = renderer();
    let green = Rgba::opaque(0, 255, 0);
    let blue = Rgba::opaque(0, 0, 255);
    let backgrounds = [rect(0, 0, (32, 32), green), rect(32, 0, (32, 32), blue)];
    let sized = |width, height, zoom| Scene {
        width,
        height,
        zoom,
        terminals: vec![Terminal {
            area: whole(width, height),
            rows: vec![Row {
                id: 0,
                y: 0,
                damaged: true,
                backgrounds: &backgrounds,
                corners: &[],
                rings: &[],
                glyphs: &[],
                decorations: &[],
                graphs: &[],
                samples: &[],
            }],
            ..terminal(&[])
        }],
        ..Default::default()
    };
    let scene = |zoom| sized(64, 32, zoom);
    // At full size the fills cover the frame to its corners.
    let frame = renderer.draw(&scene(1.0)).unwrap();
    assert_eq!(pixel(&frame, 0, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 63, 31), [0, 0, 255, 255]);
    // At half size they cover the middle of the frame, each on its own
    // side.
    let frame = renderer.draw(&scene(0.5)).unwrap();
    assert_eq!(pixel(&frame, 20, 16), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 44, 16), [0, 0, 255, 255]);
    // Around them the frame is clear.
    for (x, y) in [(0, 0), (10, 16), (54, 16), (32, 4), (32, 28), (63, 31)] {
        assert_eq!(pixel(&frame, x, y), [0, 0, 0, 0], "at {x}, {y}");
    }
    // At half its opacity too, the fills keep their place at half their
    // alpha.
    let frame = renderer
        .draw(&Scene {
            opacity: 0.5,
            ..scene(0.5)
        })
        .unwrap();
    let half = pixel(&frame, 20, 16);
    assert!(
        half.iter()
            .zip([0, 128, 0, 128])
            .all(|(&a, b)| a.abs_diff(b) <= 1),
        "{half:?}"
    );
    assert_eq!(pixel(&frame, 0, 0), [0, 0, 0, 0]);
    // A frame of another size shrinks around its own middle.
    let frame = renderer.draw(&sized(32, 16, 0.5)).unwrap();
    assert_eq!(pixel(&frame, 16, 8), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 2, 2), [0, 0, 0, 0]);
    assert_eq!(pixel(&frame, 29, 13), [0, 0, 0, 0]);
}

const BODY: Area = Area {
    x: 12,
    y: 6,
    width: 40,
    height: 20,
};
const SHADOWS: [Shadow; 2] = [
    Shadow {
        down: 0.0,
        blur: 8.0,
        spread: 2.0,
        color: Rgba { a: 38, ..BLACK },
    },
    Shadow {
        down: 0.0,
        blur: 0.0,
        spread: 1.0,
        color: Rgba { a: 13, ..BLACK },
    },
];
const LINE: [Shadow; 1] = [Shadow {
    down: 0.0,
    blur: 0.0,
    spread: 1.0,
    color: Rgba { a: 38, ..WHITE },
}];

fn framed(fills: &[Rect]) -> Scene<'_> {
    Scene {
        body: Some(BODY),
        frame: Some(WindowFrame {
            area: BODY,
            radius: 6,
            shadows: &SHADOWS,
            outline: Some((1, Rgba { a: 77, ..WHITE })),
        }),
        strips: vec![Row {
            id: 1,
            y: 6,
            damaged: true,
            backgrounds: fills,
            corners: &[],
            rings: &[],
            glyphs: &[],
            decorations: &[],
            graphs: &[],
            samples: &[],
        }],
        ..band(&[])
    }
}

fn tiled(fills: &[Rect]) -> Scene<'_> {
    Scene {
        frame: Some(WindowFrame {
            area: BODY,
            radius: 0,
            shadows: &LINE,
            outline: None,
        }),
        ..framed(fills)
    }
}

// Exercises the frame of a window.
// Simulates a window of 40 by 20 px inside a margin, with corners of 6 px,
// two shadows, one blurred and spread and one a line of 1 px, an outline
// of 1 px inside its edge, and strips over its top and bottom edges that
// the corners cut; then the frame of a tiled window, a line outside its
// square corners.
#[test]
fn draws_the_frame_of_a_window() {
    let _gpu = common::lock_gpu();
    let fills = [rect(12, 0, (40, 4), LIGHT), rect(12, 16, (40, 4), LIGHT)];
    let scene = framed(&fills);
    let mut renderer = renderer();
    for _ in 0..2 {
        let frame = renderer.draw(&scene).unwrap();
        assert_close(&frame, &scene);
        // The corners cut the strips, so the pixel at the corner of the
        // body holds only the shadows, and the middle of the body keeps
        // its background under the outline of white at 30%.
        let corner = pixel(&frame, 12, 6);
        assert!(corner[3] < 40, "{corner:?}");
        assert_eq!(pixel(&frame, 32, 16), [DARK.r, DARK.g, DARK.b, 255]);
        let edge = pixel(&frame, 32, 6);
        assert!(edge[0] > LIGHT.r && edge[3] == 255, "{edge:?}");
        // Above the body only black shadows lie, darkest at the edge, and
        // the far corner of the margin stays clear.
        let above = pixel(&frame, 32, 5);
        assert_eq!(above[..3], [0, 0, 0]);
        assert!(above[3] > pixel(&frame, 32, 1)[3], "{above:?}");
        assert_eq!(pixel(&frame, 0, 0), [0; 4]);
    }
    // A tiled window has square corners and a line of 1 px in the border
    // color outside its edge.
    let tiled = tiled(&fills);
    let frame = renderer.draw(&tiled).unwrap();
    assert_close(&frame, &tiled);
    assert_eq!(pixel(&frame, 11, 16), [38, 38, 38, 38]);
    assert_eq!(pixel(&frame, 11, 5), [38, 38, 38, 38]);
    assert_eq!(pixel(&frame, 10, 16), [0; 4]);
    assert_eq!(pixel(&frame, 12, 6), [LIGHT.r, LIGHT.g, LIGHT.b, 255]);
}

// Exercises the frame of a window painted on the CPU, as the About window
// paints its own.
// Simulates the window and the tiled window of the test above, painted
// into premultiplied BGRA and compared with the reference that the GPU
// matches.
#[test]
fn paints_the_frame_of_a_window_on_the_cpu_like_the_reference() {
    let fills = [rect(12, 0, (40, 4), LIGHT), rect(12, 16, (40, 4), LIGHT)];
    for scene in [&framed(&fills), &tiled(&fills)] {
        let mut canvas = vec![0; (WIDTH * HEIGHT * 4) as usize];
        let frame = scene.frame.as_ref();
        Painter::default().paint(&mut canvas, (WIDTH, HEIGHT), DARK, frame, &scene.strips);
        // The painted pixels, turned to RGBA, match the reference.
        let painted: Vec<u8> = canvas
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|&[b, g, r, a]| [r, g, b, a])
            .collect();
        let expected = reference(scene, &PLAIN);
        let worst = painted
            .iter()
            .zip(&expected)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 1, "largest difference {worst}");
        // The margin far from the window stays clear, and the middle of
        // the body takes the background.
        assert_eq!(painted[..4], [0; 4]);
        let middle = ((16 * WIDTH + 32) * 4) as usize;
        assert_eq!(painted[middle..middle + 4], [DARK.r, DARK.g, DARK.b, 255]);
    }
}

// Exercises a popup over the strips.
// Simulates a strip of 8 px across the top of the band, as a tab bar, and
// a popup of 32 by 16 px below it with corners of 4 px, whose shadow falls
// 2 px down as a libadwaita popover's does, over the strip and the band,
// and whose row fills its box and holds a glyph.
#[test]
fn draws_a_popup_over_the_strips_with_its_shadow() {
    let _gpu = common::lock_gpu();
    let area = Area {
        x: 16,
        y: 10,
        width: 32,
        height: 16,
    };
    let shadows = [Shadow {
        down: 2.0,
        blur: 6.0,
        spread: 1.0,
        color: Rgba { a: 128, ..BLACK },
    }];
    let bar = [rect(0, 0, (WIDTH, 8), LIGHT)];
    let strip = Row {
        id: 1,
        y: 0,
        damaged: true,
        backgrounds: &bar,
        corners: &[],
        rings: &[],
        glyphs: &[],
        decorations: &[],
        graphs: &[],
        samples: &[],
    };
    let gray = Rgba::opaque(0x80, 0x80, 0x80);
    let fills = [rect(area.x, area.y, (area.width, area.height), gray)];
    let glyph = [at(30, 14, None, &square(4, |_, _| 255))];
    let scene = Scene {
        strips: vec![strip],
        popup: Some(Popup {
            frame: WindowFrame {
                area,
                radius: 4,
                shadows: &shadows,
                outline: None,
            },
            rows: vec![Row {
                id: 1,
                y: 0,
                damaged: true,
                backgrounds: &fills,
                corners: &[],
                rings: &[],
                glyphs: &glyph,
                decorations: &[],
                graphs: &[],
                samples: &[],
            }],
        }),
        ..band(&[])
    };
    let mut renderer = renderer();
    for _ in 0..2 {
        let frame = renderer.draw(&scene).unwrap();
        assert_close(&frame, &scene);
        // The row of the popup covers its shadow, and its glyph the row.
        assert_eq!(pixel(&frame, 20, 20), [gray.r, gray.g, gray.b, 255]);
        assert_eq!(pixel(&frame, 31, 15), [255, 255, 255, 255]);
        // The shadow darkens the strip above the popup, and falls further
        // below it than above it.
        assert!(pixel(&frame, 32, 7)[0] < LIGHT.r);
        assert_eq!(pixel(&frame, 32, 1), [LIGHT.r, LIGHT.g, LIGHT.b, 255]);
        assert!(pixel(&frame, 32, 27)[0] < pixel(&frame, 32, 8)[0]);
        // The band away from the popup keeps its background.
        assert_eq!(pixel(&frame, 2, 30), [DARK.r, DARK.g, DARK.b, 255]);
    }
}

const TEAL: Rgba = Rgba::opaque(0x2e, 0xc2, 0xb4);
const AMBER: Rgba = Rgba::opaque(0xf5, 0xa6, 0x23);
const RED: Rgba = Rgba::opaque(0xe0, 0x1b, 0x24);
const BLUE: Rgba = Rgba::opaque(0x35, 0x84, 0xe4);
const ORANGE: Rgba = Rgba::opaque(0xff, 0x78, 0x00);
fn glow(span: u32) -> GraphStyle {
    GraphStyle::Area {
        span,
        line: 1.5,
        glow: 4.0,
        fill_at_line: 0.5,
        fill_at_base: 0.1,
    }
}

fn graph(
    (x, y, width, height): (i32, i32, u32, u32),
    samples: Range<usize>,
    span: u32,
    color: Rgba,
) -> Graph {
    Graph {
        x,
        y,
        width,
        height,
        samples,
        base: GraphBase::Bottom,
        colors: [color; 3],
        levels: [2.0, 2.0],
        style: glow(span),
        clip: None,
    }
}

fn charted<'a>((width, height): (u32, u32), background: Rgba, rows: Vec<Row<'a>>) -> Scene<'a> {
    Scene {
        width,
        height,
        background,
        terminals: vec![Terminal {
            area: whole(width, height),
            rows,
            ..terminal(&[])
        }],
        ..Default::default()
    }
}

fn graph_row<'a>(id: u64, y: i32, damaged: bool, (graphs, samples): Graphed<'a>) -> Row<'a> {
    Row {
        id,
        y,
        damaged,
        backgrounds: &[],
        corners: &[],
        rings: &[],
        glyphs: &[],
        decorations: &[],
        graphs,
        samples,
    }
}

type Graphed<'a> = (&'a [Graph], &'a [f32]);

fn joined(series: &[&[f32]]) -> (Vec<f32>, Vec<Range<usize>>) {
    let mut samples = Vec::new();
    let ranges = series
        .iter()
        .map(|one| {
            let start = samples.len();
            samples.extend_from_slice(one);
            start..samples.len()
        })
        .collect();
    (samples, ranges)
}

// Exercises graphs drawn as areas through the GPU.
// Simulates the cards of the system monitor: a CPU graph that turns amber
// and red above its levels, the two halves of a network card, one that
// grows up to the middle and one that grows down from it, a graph with
// fewer samples than it spans, one with a single sample, and a faint one
// without a glow, compared with the same graphs computed on the CPU, at
// full opacity and faded.
#[test]
fn draws_graphs_as_areas_like_the_reference() {
    let _gpu = common::lock_gpu();
    let cpu_samples = [0.1, 0.35, 0.8, 0.95, 0.6, 0.72, 0.4];
    let received = [0.2, 0.9, 0.5, 0.05];
    let sent = [0.6, 0.1, 0.3, 0.0];
    let wave: Vec<f32> = (0..40)
        .map(|i| 0.5 + 0.4 * (i as f32 / 3.0).sin())
        .collect();
    let (samples, series) = joined(&[&cpu_samples, &received, &sent, &[0.5], &wave]);
    let mut cpu = graph((2, 2, 60, 28), series[0].clone(), 7, TEAL);
    cpu.colors = [TEAL, AMBER, RED];
    cpu.levels = [0.7, 0.9];
    let mut down = graph((64, 16, 30, 14), series[2].clone(), 6, ORANGE);
    down.base = GraphBase::Top;
    let mut faint = graph((2, 34, 60, 28), series[4].clone(), 30, TEAL);
    faint.style = GraphStyle::Area {
        span: 30,
        line: 1.0,
        glow: 0.0,
        fill_at_line: 0.3,
        fill_at_base: 0.3,
    };
    let graphs = [
        cpu,
        graph((64, 2, 30, 14), series[1].clone(), 6, BLUE),
        down,
        graph((64, 34, 30, 14), series[3].clone(), 10, BLUE),
        faint,
    ];
    for opacity in [1.0, 0.5] {
        // Draw every graph in one row over a dark background.
        let row = graph_row(0, 0, true, (&graphs, &samples));
        let mut scene = charted((96, 64), DARK, vec![row]);
        scene.opacity = opacity;
        // Every channel is within one step of the reference.
        assert_close(&renderer().draw(&scene).unwrap(), &scene);
    }
}

// Exercises the parts of a graph drawn as an area, pixel by pixel.
// Simulates white graphs 40 by 20 px on black, whose pixels follow from
// the rules rather than from the reference: a flat series at half the
// height with a line 2 px wide, the same with a glow 4 px wide, a full
// series in three colors, and a series at a quarter of the height that
// grows down from the top.
#[test]
fn draws_an_area_under_its_line() {
    let _gpu = common::lock_gpu();
    let half = [0.5; 3];
    let full = [1.0; 3];
    let quarter = [0.25; 3];
    let area = |glow, fill_at_base| GraphStyle::Area {
        span: 5,
        line: 2.0,
        glow,
        fill_at_line: 1.0,
        fill_at_base,
    };
    let (samples, series) = joined(&[&half, &full, &quarter]);
    let mut flat = graph((0, 0, 40, 20), series[0].clone(), 5, WHITE);
    flat.style = area(0.0, 0.0);
    let glowing = Graph {
        x: 40,
        style: area(4.0, 0.0),
        ..flat.clone()
    };
    let banded = Graph {
        x: 80,
        samples: series[1].clone(),
        colors: [RED, Rgba::opaque(0, 255, 0), Rgba::opaque(0, 0, 255)],
        levels: [0.25, 0.75],
        style: area(0.0, 1.0),
        ..flat.clone()
    };
    let hanging = Graph {
        x: 120,
        samples: series[2].clone(),
        base: GraphBase::Top,
        ..flat.clone()
    };
    let graphs = [flat, glowing, banded, hanging];
    let row = graph_row(0, 0, true, (&graphs, &samples));
    let scene = charted((160, 20), BLACK, vec![row]);
    let frame = renderer().draw(&scene).unwrap();
    let value = |x, y| pixel(&frame, x, y)[1];
    // The line covers the two rows around half the height, from the
    // oldest of the three samples at x = 20 to the right edge, and
    // nothing lies above it.
    assert_eq!((value(30, 9), value(30, 10), value(39, 9)), (255, 255, 255));
    assert_eq!((value(30, 8), value(30, 0)), (0, 0));
    // The fill under it fades from the line to the base.
    assert!(value(30, 11) > value(30, 15) && value(30, 15) > value(30, 19));
    assert!(value(30, 19) > 0);
    // Nothing is drawn left of the oldest sample but the round end of
    // the line.
    assert_eq!((value(10, 9), value(10, 19)), (0, 0));
    assert!(value(19, 9) > 0 && value(19, 9) < 255);
    // A glow lights the rows above the line, less and less up to its
    // width.
    assert!(value(70, 8) > value(70, 7) && value(70, 7) > value(70, 6));
    assert!(value(70, 6) > 0 && value(70, 8) < 128);
    assert_eq!(value(70, 3), 0);
    // A full series takes its colors by the height of each pixel.
    assert_eq!(pixel(&frame, 100, 19), [0xe0, 0x1b, 0x24, 255]);
    assert_eq!(pixel(&frame, 100, 10), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 100, 2), [0, 0, 255, 255]);
    // A series that grows down from the top has its line a quarter of
    // the way down and its fill above it.
    assert_eq!((value(150, 4), value(150, 5)), (255, 255));
    assert!(value(150, 1) > 0);
    assert_eq!((value(150, 7), value(150, 19)), (0, 0));
}

// Exercises the clip of a graph.
// Simulates two solid graphs in a row 10 px down the scene: one clipped
// to its own box with corners of 8 px, as a graph that fills a card, and
// one clipped to a smaller box without corners, compared with the
// reference.
#[test]
fn clips_a_graph_to_a_rounded_box() {
    let _gpu = common::lock_gpu();
    let full = [1.0; 3];
    let solid = GraphStyle::Area {
        span: 3,
        line: 0.0,
        glow: 0.0,
        fill_at_line: 1.0,
        fill_at_base: 1.0,
    };
    let card = Graph {
        style: solid,
        clip: Some(Clip {
            x: 0,
            y: 0,
            width: 40,
            height: 20,
            radius: 8,
        }),
        ..graph((0, 0, 40, 20), 0..3, 3, WHITE)
    };
    let boxed = Graph {
        x: 40,
        clip: Some(Clip {
            x: 50,
            y: 5,
            width: 20,
            height: 10,
            radius: 0,
        }),
        ..card.clone()
    };
    let graphs = [card, boxed];
    let row = graph_row(0, 10, true, (&graphs, &full));
    let scene = charted((80, 30), BLACK, vec![row]);
    let frame = renderer().draw(&scene).unwrap();
    let value = |x, y| pixel(&frame, x, y)[1];
    // The frame matches the reference.
    assert_close(&frame, &scene);
    // The corners of the first graph are cut round: the pixel in the
    // corner is left out, the next one on the arc is covered in part, and
    // the edges and the middle are covered whole.
    assert_eq!((value(1, 11), value(38, 28)), (0, 0));
    assert!(value(2, 12) > 0 && value(2, 12) < 255);
    assert_eq!(
        (value(0, 20), value(20, 10), value(20, 20)),
        (255, 255, 255)
    );
    // The second graph shows only inside its clip, moved down with its
    // row.
    assert_eq!(
        (value(60, 15), value(60, 24), value(50, 20)),
        (255, 255, 255)
    );
    assert_eq!((value(60, 14), value(60, 25), value(49, 20)), (0, 0, 0));
    assert_eq!(value(70, 20), 0);
}

// Exercises the place of graphs among the shapes and the glyphs of a row.
// Simulates a card of the system monitor: a fill under a graph, letters
// over it and an underline over both, compared with the reference, which
// draws them in that order.
#[test]
fn draws_graphs_between_the_fills_and_the_glyphs() {
    let _gpu = common::lock_gpu();
    let samples = [0.2, 0.3, 0.25, 0.2];
    let card = Rgba::opaque(0x24, 0x24, 0x28);
    let fills = [rect(0, 0, (WIDTH, HEIGHT), card)];
    let glyphs = line(&bitmaps("Ag", Antialias::Gray), 10, WHITE);
    let lines = [underline(4, 26, (40, 2), 1, LineStyle::Single)];
    let graphs = [graph((2, 2, 60, 28), 0..samples.len(), 4, TEAL)];
    let row = Row {
        glyphs: &glyphs,
        decorations: &lines,
        backgrounds: &fills,
        ..graph_row(0, 0, true, (&graphs, &samples))
    };
    let scene = charted((WIDTH, HEIGHT), DARK, vec![row]);
    let frame = renderer().draw(&scene).unwrap();
    // The frame matches the reference.
    assert_close(&frame, &scene);
    // The fill shows where the graph covers nothing, and the underline
    // covers the graph.
    assert_eq!(pixel(&frame, 50, 4), [0x24, 0x24, 0x28, 255]);
    assert_eq!(pixel(&frame, 30, 27), [255, 255, 255, 255]);
}

// Exercises samples outside the shares that a graph shows.
// Simulates samples that are not a number, below 0 and above 1, which
// draw as 0, 0 and 1, in a graph drawn as an area and in one drawn as
// cells.
#[test]
fn draws_samples_out_of_range_as_the_nearest_share() {
    let _gpu = common::lock_gpu();
    let cells = GraphStyle::Cells {
        cell_width: 3,
        cell_height: 2,
        gap: 1,
        unlit: 0.15,
        lit_above_zero: false,
    };
    for style in [glow(4), cells] {
        let draw = |samples: &[f32]| {
            let graphs = [Graph {
                style,
                ..graph((2, 2, 60, 28), 0..samples.len(), 4, TEAL)
            }];
            let row = graph_row(0, 0, true, (&graphs, samples));
            let scene = charted((WIDTH, HEIGHT), DARK, vec![row]);
            renderer().draw(&scene).unwrap()
        };
        // Both series draw the same pixels.
        assert_eq!(
            draw(&[f32::NAN, -0.5, 1.5, 0.4]),
            draw(&[0.0, 0.0, 1.0, 0.4])
        );
    }
}

// Exercises graphs in rows that the renderer keeps.
// Simulates the system monitor next to the terminal: a frame that places
// two rows with graphs, then one that damages the first row with a new
// sample and keeps the second one at a new top, whose samples stay where
// the first frame placed them.
#[test]
fn keeps_the_samples_of_kept_rows() {
    let _gpu = common::lock_gpu();
    let older = [0.2, 0.6, 0.4, 0.8];
    let newer = [0.6, 0.4, 0.8, 0.3];
    let other = [0.9, 0.1, 0.5];
    let mut renderer = renderer();
    // The first frame places both rows.
    let first = [graph((2, 2, 40, 12), 0..4, 4, TEAL)];
    let second = [graph((2, 2, 40, 12), 0..3, 4, BLUE)];
    let rows = vec![
        graph_row(1, 0, true, (&first, &older)),
        graph_row(2, 16, true, (&second, &other)),
    ];
    let scene = charted((48, 48), DARK, rows);
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
    // The next frame places the first row again and moves the second.
    let rows = vec![
        graph_row(1, 0, true, (&first, &newer)),
        graph_row(2, 30, false, (&second, &other)),
    ];
    let scene = charted((48, 48), DARK, rows);
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
}

// Exercises a row of graphs placed again on every sample, beside a kept
// row of graphs.
// Simulates the panel of the system monitor taking 40 samples, each of
// which places its row again with every sample of its graphs, until the
// buffer of samples is full and the renderer places every row again in
// buffers of the same size, while the other row keeps its samples.
#[test]
fn places_graphs_again_on_every_sample() {
    let _gpu = common::lock_gpu();
    let still: Vec<f32> = (0..10).map(|i| i as f32 / 10.0).collect();
    let series: Vec<f32> = (0..640).map(|i| ((i * 37) % 101) as f32 / 100.0).collect();
    let kept = [graph((2, 2, 40, 10), 0..10, 10, BLUE)];
    let mut renderer = renderer();
    for sample in 0..40 {
        // The panel shows the newest 600 samples, one more each time.
        let window = &series[sample..sample + 600];
        let moving = [
            graph((2, 2, 20, 10), 0..600, 600, TEAL),
            graph((24, 2, 20, 10), 0..600, 600, ORANGE),
        ];
        let rows = vec![
            graph_row(1, 0, sample == 0, (&kept, &still)),
            graph_row(2, 14, true, (&moving, window)),
        ];
        let scene = charted((48, 28), DARK, rows);
        // Every frame matches the reference, the kept row included.
        assert_close(&renderer.draw(&scene).unwrap(), &scene);
    }
}

// Exercises graphs with more samples than the first buffer of samples
// holds.
// Simulates three graphs of 600 samples, the most that `history` allows,
// which make the renderer place the row again in larger buffers, and a
// next frame that keeps it.
#[test]
fn draws_more_samples_than_the_first_buffer_holds() {
    let _gpu = common::lock_gpu();
    let samples: Vec<f32> = (0..600).map(|i| ((i * 37) % 101) as f32 / 100.0).collect();
    let graphs = [
        graph((0, 0, 30, 20), 0..600, 600, TEAL),
        graph((32, 0, 30, 20), 0..600, 600, BLUE),
        graph((64, 0, 30, 20), 0..600, 600, ORANGE),
    ];
    let mut renderer = renderer();
    // The first frame places the row in larger buffers.
    let row = graph_row(0, 0, true, (&graphs, &samples));
    let scene = charted((96, 20), DARK, vec![row]);
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
    // The next frame keeps it.
    let row = graph_row(0, 0, false, (&graphs, &samples));
    let scene = charted((96, 20), DARK, vec![row]);
    assert_close(&renderer.draw(&scene).unwrap(), &scene);
}

// Exercises graphs drawn as cells through the GPU.
// Simulates the cards of the led theme: a CPU graph that turns amber and
// red above its levels, the two halves of a network card, one that grows
// up to the middle and one that grows down from it, a graph with fewer
// samples than columns, and one whose samples above zero light its lowest
// cells, compared with the same graphs computed on the CPU, at full
// opacity and faded.
#[test]
fn draws_graphs_as_cells_like_the_reference() {
    let _gpu = common::lock_gpu();
    let cells = |lit_above_zero| GraphStyle::Cells {
        cell_width: 3,
        cell_height: 2,
        gap: 1,
        unlit: 0.15,
        lit_above_zero,
    };
    let led = cells(false);
    let load: Vec<f32> = (0..30).map(|i| ((i * 37) % 101) as f32 / 100.0).collect();
    let received = [0.2, 0.85, 0.55, 0.05, 0.75];
    let sent = [0.6, 0.15, 0.35, 0.0, 0.45];
    let trickle = [0.01, 0.0, 0.08, 0.35, 0.004, -0.2];
    let (samples, series) = joined(&[&load, &received, &sent, &trickle]);
    let mut cpu = graph((2, 2, 60, 28), series[0].clone(), 0, TEAL);
    cpu.colors = [TEAL, AMBER, RED];
    cpu.levels = [0.7, 0.9];
    let mut up = graph((64, 2, 30, 14), series[1].clone(), 0, BLUE);
    let mut down = graph((64, 16, 30, 14), series[2].clone(), 0, ORANGE);
    down.base = GraphBase::Top;
    let mut few = graph((2, 34, 60, 28), series[1].clone(), 0, TEAL);
    for graph in [&mut cpu, &mut up, &mut down, &mut few] {
        graph.style = led;
    }
    let mut low = graph((64, 34, 30, 14), series[3].clone(), 0, BLUE);
    low.style = cells(true);
    let graphs = [cpu, up, down, few, low];
    for opacity in [1.0, 0.5] {
        // Draw every graph in one row over a dark background.
        let row = graph_row(0, 0, true, (&graphs, &samples));
        let mut scene = charted((96, 64), DARK, vec![row]);
        scene.opacity = opacity;
        // Every channel is within one step of the reference.
        assert_close(&renderer().draw(&scene).unwrap(), &scene);
    }
}

// Exercises the lowest cells that samples above zero light.
// Simulates white cells 3 by 2 px with gaps of 1 px in graphs 20 by 11 px
// on black, five columns of four rows, whose pixels follow from the rules
// rather than from the reference: samples of 0.6, below 0, not a number,
// 0 and 0.01, with the lowest cells lit above zero and without, and 0.01
// in a graph that grows down from the top.
#[test]
fn lights_the_lowest_cell_of_every_sample_above_zero() {
    let _gpu = common::lock_gpu();
    let trickle = [0.6, -0.5, f32::NAN, 0.0, 0.01];
    let cells = |lit_above_zero| GraphStyle::Cells {
        cell_width: 3,
        cell_height: 2,
        gap: 1,
        unlit: 0.25,
        lit_above_zero,
    };
    let (samples, series) = joined(&[&trickle, &[0.01]]);
    let mut lit = graph((0, 0, 20, 11), series[0].clone(), 0, WHITE);
    lit.style = cells(true);
    let plain = Graph {
        x: 20,
        style: cells(false),
        ..lit.clone()
    };
    let hanging = Graph {
        x: 40,
        samples: series[1].clone(),
        base: GraphBase::Top,
        ..lit.clone()
    };
    let graphs = [lit, plain, hanging];
    let row = graph_row(0, 0, true, (&graphs, &samples));
    let scene = charted((60, 11), BLACK, vec![row]);
    let frame = renderer().draw(&scene).unwrap();
    let value = |x, y| pixel(&frame, x, y)[1];
    let column = |x| [10, 9, 7, 6, 4, 3, 1, 0].map(|y| value(x, y));
    // 0.01, under the middle of the lowest row, lights it.
    assert_eq!(column(18), [255, 255, 64, 64, 64, 64, 64, 64]);
    // 0, NaN and a sample below 0 light nothing.
    assert_eq!(column(14), [64; 8]);
    assert_eq!(column(10), [64; 8]);
    assert_eq!(column(6), [64; 8]);
    // 0.6 lights the rows under it, as without the option.
    assert_eq!(column(2), [255, 255, 255, 255, 64, 64, 64, 64]);
    // Without the option 0.01 lights nothing.
    assert_eq!(column(38), [64; 8]);
    assert_eq!(column(22), [255, 255, 255, 255, 64, 64, 64, 64]);
    // A graph that grows down from the top lights its top row.
    assert_eq!((value(58, 0), value(58, 1), value(58, 3)), (255, 255, 64));
}

// Exercises the cells of a graph, pixel by pixel.
// Simulates white cells 3 by 2 px with gaps of 1 px in graphs 20 by 11
// px on black, five columns of four rows, whose pixels follow from the
// rules rather than from the reference: four samples, from 0 at the
// oldest to 1 at the newest, the same in three colors, and one sample in
// a graph that grows down from the top.
#[test]
fn lights_the_cells_under_each_value() {
    let _gpu = common::lock_gpu();
    let rising = [0.0, 0.3, 0.6, 1.0];
    let led = GraphStyle::Cells {
        cell_width: 3,
        cell_height: 2,
        gap: 1,
        unlit: 0.25,
        lit_above_zero: false,
    };
    let (samples, series) = joined(&[&rising, &[0.3]]);
    let mut plain = graph((0, 0, 20, 11), series[0].clone(), 0, WHITE);
    plain.style = led;
    let banded = Graph {
        x: 20,
        colors: [RED, Rgba::opaque(0, 255, 0), Rgba::opaque(0, 0, 255)],
        levels: [0.25, 0.75],
        ..plain.clone()
    };
    let hanging = Graph {
        x: 40,
        samples: series[1].clone(),
        base: GraphBase::Top,
        ..plain.clone()
    };
    let graphs = [plain, banded, hanging];
    let row = graph_row(0, 0, true, (&graphs, &samples));
    let scene = charted((60, 11), BLACK, vec![row]);
    let frame = renderer().draw(&scene).unwrap();
    let value = |x, y| pixel(&frame, x, y)[1];
    let column = |x| [10, 9, 7, 6, 4, 3, 1, 0].map(|y| value(x, y));
    // The newest sample, 1, lights the whole column at the right edge.
    assert_eq!(column(19), [255; 8]);
    assert_eq!(column(17), [255; 8]);
    // 0.6 lights the two lower rows, and the rows above stay faint.
    assert_eq!(column(14), [255, 255, 255, 255, 64, 64, 64, 64]);
    // 0.3 lights the lowest row, and 0 none.
    assert_eq!(column(10), [255, 255, 64, 64, 64, 64, 64, 64]);
    assert_eq!(column(6), [64; 8]);
    // The column left of the oldest sample stays faint.
    assert_eq!(column(2), [64; 8]);
    // Nothing is drawn in the gaps, nor left of the last whole column.
    assert!((0..11).all(|y| [0, 4, 8, 12, 16].iter().all(|&x| value(x, y) == 0)));
    assert!((0..20).all(|x| [2, 5, 8].iter().all(|&y| value(x, y) == 0)));
    // Each cell takes the color of its middle.
    assert_eq!(pixel(&frame, 38, 10), [0xe0, 0x1b, 0x24, 255]);
    assert_eq!(pixel(&frame, 38, 7), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 38, 4), [0, 255, 0, 255]);
    assert_eq!(pixel(&frame, 38, 0), [0, 0, 255, 255]);
    // A graph that grows down from the top lights its top row.
    assert_eq!((value(58, 0), value(58, 1), value(58, 3)), (255, 255, 64));
}
