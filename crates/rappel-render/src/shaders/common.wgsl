struct Globals {
    size: vec2<f32>,
    pad: vec2<f32>,
};

@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var atlas: texture_2d<f32>;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) texel: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32, instance: Instance) -> Varyings {
    let corner = vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
    let p = instance.rect.xy + corner * instance.rect.zw;
    var out: Varyings;
    out.position = vec4<f32>(
        p.x / globals.size.x * 2.0 - 1.0,
        1.0 - p.y / globals.size.y * 2.0,
        0.0,
        1.0,
    );
    out.texel = instance.texel + corner * instance.rect.zw;
    out.color = instance.color;
    return out;
}
