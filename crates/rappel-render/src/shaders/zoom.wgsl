@group(0) @binding(0) var<uniform> zoom: vec4<f32>;
@group(0) @binding(1) var frame: texture_2d<f32>;
@group(0) @binding(2) var filtered: sampler;

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32) -> Varyings {
    let corner = vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
    var out: Varyings;
    out.position = vec4<f32>(
        (corner.x * 2.0 - 1.0) * zoom.x,
        (1.0 - corner.y * 2.0) * zoom.x,
        0.0,
        1.0,
    );
    out.uv = corner;
    return out;
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    return textureSample(frame, filtered, in.uv);
}
