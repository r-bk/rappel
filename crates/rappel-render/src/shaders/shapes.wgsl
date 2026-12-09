const DOUBLE: u32 = 1u;
const CURLY: u32 = 2u;
const DOTTED: u32 = 3u;
const DASHED: u32 = 4u;
const CORNER: u32 = 5u;
const RING: u32 = 6u;
const PI: f32 = 3.14159265358979;

struct Shape {
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) style: vec2<u32>,
    @location(3) slot: u32,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) rect: vec4<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    @location(2) @interpolate(flat) style: vec2<u32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32, shape: Shape) -> Varyings {
    let rect = vec4<f32>(shape.rect.x, shape.rect.y + tops[shape.slot], shape.rect.zw);
    var out: Varyings;
    out.position = clip_position(rect.xy + corner_of(index) * rect.zw);
    out.rect = rect;
    out.color = shape.color * globals.opacity;
    out.style = shape.style;
    return out;
}

fn in_parts(x: f32, width: u32, parts: u32, length: u32) -> f32 {
    let i = i32(x);
    let w = i32(width);
    let n = i32(parts);
    let l = i32(length);
    let k = min((2 * i + 1) * n / (2 * w), n - 1);
    let start = max(2 * k * w + w - l * n + n, 0) / (2 * n);
    return select(0.0, 1.0, i >= start && i < start + l);
}

fn corner(local: vec2<f32>, radius: f32, bits: u32) -> f32 {
    let center = vec2<f32>(f32(bits & 1u), f32((bits >> 1u) & 1u)) * radius;
    let inside = saturate(radius - distance(local, center) + 0.5);
    return select(inside, 1.0 - inside, (bits & 4u) != 0u);
}

fn ring(local: vec2<f32>, size: f32, bits: u32) -> f32 {
    let radius = size / 2.0;
    let thickness = f32(bits & 0xffu);
    let start = f32((bits >> 8u) & 0xfffu) / 4095.0;
    let sweep = f32((bits >> 20u) & 0xfffu) / 4095.0;
    let p = local - vec2<f32>(radius, radius);
    let d = length(p);
    let band = saturate(radius - d + 0.5) * saturate(d - (radius - thickness) + 0.5);
    if sweep >= 1.0 {
        return band;
    }
    let span = 2.0 * PI * max(radius - thickness / 2.0, 1.0);
    var t = fract(atan2(p.x, -p.y) / (2.0 * PI) - start + 2.0);
    if t > (sweep + 1.0) / 2.0 {
        t = t - 1.0;
    }
    return band * saturate(t * span + 0.5) * saturate((sweep - t) * span + 0.5);
}

fn coverage(local: vec2<f32>, size: vec2<f32>, style: u32, extra: u32) -> f32 {
    if style == CORNER {
        return corner(local, size.x, extra);
    }
    if style == RING {
        return ring(local, size.x, extra);
    }
    let strokes = max(extra, 1u);
    let thickness = f32(strokes);
    let width = u32(size.x);
    if style == DOUBLE {
        return select(0.0, 1.0, local.y < thickness || local.y > size.y - thickness);
    }
    if style == CURLY {
        let amplitude = max(size.y - thickness, 0.0);
        let phase = 2.0 * PI * local.x / size.x;
        let center = thickness / 2.0 + amplitude * (1.0 + cos(phase)) / 2.0;
        let slope = -amplitude * PI / size.x * sin(phase);
        let distance = abs(local.y - center) / sqrt(1.0 + slope * slope);
        return saturate(thickness / 2.0 + 0.5 - distance);
    }
    if style == DOTTED {
        return in_parts(local.x, width, max(width / (2u * strokes), 1u), strokes);
    }
    if style == DASHED {
        return in_parts(local.x, width, 2u, max((width + 2u) / 4u, 1u));
    }
    return 1.0;
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let local = in.position.xy - in.rect.xy;
    return in.color * coverage(local, in.rect.zw, in.style.x, in.style.y);
}
