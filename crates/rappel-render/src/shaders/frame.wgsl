const CUT: u32 = 0u;
const SHADOW: u32 = 1u;
const RING: u32 = 2u;

struct Piece {
    @location(0) quad: vec4<f32>,
    @location(1) bounds: vec4<f32>,
    @location(2) mask: vec4<f32>,
    @location(3) shape: vec4<f32>,
    @location(4) color: vec4<f32>,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) bounds: vec4<f32>,
    @location(1) @interpolate(flat) mask: vec4<f32>,
    @location(2) @interpolate(flat) shape: vec4<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32, piece: Piece) -> Varyings {
    var out: Varyings;
    out.position = clip_position(piece.quad.xy + corner_of(index) * piece.quad.zw);
    out.bounds = piece.bounds;
    out.mask = piece.mask;
    out.shape = piece.shape;
    out.color = piece.color * globals.opacity;
    return out;
}

fn distance_to(p: vec2<f32>, bounds: vec4<f32>, radius: f32) -> f32 {
    let half = bounds.zw / 2.0;
    let r = min(radius, min(half.x, half.y));
    let q = abs(p - bounds.xy - half) - half + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn erf(x: f32) -> f32 {
    let a = abs(x);
    let t = 1.0 / (1.0 + 0.3275911 * a);
    let poly = ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t
        + 0.254829592) * t;
    return sign(x) * (1.0 - poly * exp(-a * a));
}

fn grown(bounds: vec4<f32>, by: f32) -> vec4<f32> {
    return vec4<f32>(bounds.xy - vec2<f32>(by), bounds.zw + vec2<f32>(2.0 * by));
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let p = in.position.xy;
    let radius = in.shape.x;
    let kind = u32(in.shape.w);
    let inside = saturate(0.5 - distance_to(p, in.mask, radius));
    if kind == CUT {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0 - inside);
    }
    if kind == RING {
        let width = in.shape.y;
        let inner = distance_to(p, grown(in.bounds, -width), max(radius - width, 0.0));
        return in.color * (inside - saturate(0.5 - inner));
    }
    let spread = in.shape.y;
    let sigma = in.shape.z;
    let corner = select(0.0, radius + spread, radius > 0.0);
    let d = distance_to(p, grown(in.bounds, spread), corner);
    var falloff = saturate(0.5 - d);
    if sigma > 0.0 {
        falloff = 0.5 - 0.5 * erf(d / (sigma * 1.41421356));
    }
    return in.color * falloff * (1.0 - inside);
}
