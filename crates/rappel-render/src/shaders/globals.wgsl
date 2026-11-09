struct Globals {
    size: vec2<f32>,
    contrast: f32,
    opacity: f32,
    ratios: vec4<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(2) var<storage, read> tops: array<f32>;

fn corner_of(index: u32) -> vec2<f32> {
    return vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
}

fn clip_position(p: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(
        p.x / globals.size.x * 2.0 - 1.0,
        1.0 - p.y / globals.size.y * 2.0,
        0.0,
        1.0,
    );
}
