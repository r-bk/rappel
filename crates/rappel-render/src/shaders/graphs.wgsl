const FROM_TOP: u32 = 1u;
const CELLS: u32 = 2u;
const ABOVE_ZERO: u32 = 4u;

@group(0) @binding(3) var<storage, read> samples: array<f32>;

struct Graph {
    @location(0) rect: vec4<f32>,
    @location(1) low: vec4<f32>,
    @location(2) middle: vec4<f32>,
    @location(3) high: vec4<f32>,
    @location(4) style: vec4<f32>,
    @location(5) levels: vec2<f32>,
    @location(6) clip: vec4<f32>,
    @location(7) radius: f32,
    @location(8) series: vec4<u32>,
    @location(9) slot: u32,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) rect: vec4<f32>,
    @location(1) @interpolate(flat) low: vec4<f32>,
    @location(2) @interpolate(flat) middle: vec4<f32>,
    @location(3) @interpolate(flat) high: vec4<f32>,
    @location(4) @interpolate(flat) style: vec4<f32>,
    @location(5) @interpolate(flat) levels: vec2<f32>,
    @location(6) @interpolate(flat) series: vec4<u32>,
    @location(7) @interpolate(flat) clip: vec4<f32>,
    @location(8) @interpolate(flat) radius: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32, graph: Graph) -> Varyings {
    let rect = vec4<f32>(graph.rect.x, graph.rect.y + tops[graph.slot], graph.rect.zw);
    var out: Varyings;
    out.position = clip_position(rect.xy + corner_of(index) * rect.zw);
    out.rect = rect;
    out.low = graph.low * globals.opacity;
    out.middle = graph.middle * globals.opacity;
    out.high = graph.high * globals.opacity;
    out.style = graph.style;
    out.levels = graph.levels;
    out.series = graph.series;
    out.clip = vec4<f32>(graph.clip.x, graph.clip.y + tops[graph.slot], graph.clip.zw);
    out.radius = graph.radius;
    return out;
}

fn newest(series: vec4<u32>, back: u32) -> f32 {
    return samples[series.x + series.y - 1u - back];
}

fn point(series: vec4<u32>, size: vec2<f32>, step: f32, back: u32) -> vec2<f32> {
    return vec2<f32>(size.x - f32(back) * step, newest(series, back) * size.y);
}

fn to_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let ab = b - a;
    let t = saturate(dot(p - a, ab) / max(dot(ab, ab), 1e-6));
    return distance(p, a + t * ab);
}

fn area(in: Varyings, p: vec2<f32>) -> f32 {
    let size = in.rect.zw;
    let count = in.series.y;
    if count == 0u {
        return 0.0;
    }
    let last = count - 1u;
    let step = size.x / f32(in.series.z - 1u);
    let line = in.style.x;
    let glow = in.style.y;
    let reach = line / 2.0 + glow + 1.0;
    var nearest = distance(p, point(in.series, size, step, 0u));
    let first = u32(max(floor((size.x - p.x - reach) / step), 0.0));
    let end = min(u32(floor((size.x - p.x + reach) / step)) + 1u, last);
    for (var back = first; back < end; back++) {
        let a = point(in.series, size, step, back);
        let b = point(in.series, size, step, back + 1u);
        nearest = min(nearest, to_segment(p, a, b));
    }
    var fill = 0.0;
    let behind = (size.x - p.x) / step;
    if behind <= f32(last) {
        let back = min(u32(floor(behind)), last);
        let next = min(back + 1u, last);
        let t = behind - f32(back);
        let rise = mix(newest(in.series, back), newest(in.series, next), t) * size.y;
        let toward = saturate(p.y / max(rise, 1e-3));
        fill = mix(in.style.w, in.style.z, toward) * saturate(rise - p.y + 0.5);
    }
    let stroke = saturate(line / 2.0 + 0.5 - nearest);
    var halo = 0.0;
    if glow > 0.0 {
        let fade = saturate(1.0 - max(nearest - line / 2.0, 0.0) / glow);
        halo = 0.5 * fade * fade;
    }
    return 1.0 - (1.0 - fill) * (1.0 - halo) * (1.0 - stroke);
}

fn color_at(in: Varyings, share: f32) -> vec4<f32> {
    if share >= in.levels.y {
        return in.high;
    }
    if share >= in.levels.x {
        return in.middle;
    }
    return in.low;
}

fn cells(in: Varyings, local: vec2<f32>) -> vec4<f32> {
    let size = vec2<u32>(in.rect.zw);
    let cell = vec2<u32>(in.style.xy);
    let gap = u32(in.style.z);
    let pitch = cell + vec2<u32>(gap);
    let from_right = size.x - 1u - u32(local.x);
    var from_base = size.y - 1u - u32(local.y);
    if (in.series.w & FROM_TOP) != 0u {
        from_base = u32(local.y);
    }
    let column = from_right / pitch.x;
    let row = from_base / pitch.y;
    let rows = (size.y + gap) / pitch.y;
    let inside = from_right % pitch.x < cell.x && from_base % pitch.y < cell.y;
    if column >= in.series.z || row >= rows || !inside {
        return vec4<f32>(0.0);
    }
    let middle = (f32(row) + 0.5) / f32(rows);
    let color = color_at(in, middle);
    if column < in.series.y {
        let sample = newest(in.series, column);
        let any = (in.series.w & ABOVE_ZERO) != 0u && row == 0u && sample > 0.0;
        if middle < sample || any {
            return color;
        }
    }
    return color * in.style.w;
}

fn clipped(in: Varyings) -> f32 {
    let half = in.clip.zw / 2.0;
    let radius = min(in.radius, min(half.x, half.y));
    let q = abs(in.position.xy - in.clip.xy - half) - half + vec2<f32>(radius);
    let outside = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
    return saturate(0.5 - outside);
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let local = in.position.xy - in.rect.xy;
    let cover = clipped(in);
    if (in.series.w & CELLS) != 0u {
        return cells(in, local) * cover;
    }
    var rise = in.rect.w - local.y;
    if (in.series.w & FROM_TOP) != 0u {
        rise = local.y;
    }
    let p = vec2<f32>(local.x, rise);
    return color_at(in, rise / in.rect.w) * area(in, p) * cover;
}
