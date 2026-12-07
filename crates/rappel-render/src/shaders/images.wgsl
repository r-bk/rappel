@group(0) @binding(1) var image: texture_2d<f32>;
@group(0) @binding(2) var filtered: sampler;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) source: vec4<f32>,
};

struct Varyings {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) bounds: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) index: u32, instance: Instance) -> Varyings {
    let corner = corner_of(index);
    var out: Varyings;
    out.position = clip_position(instance.rect.xy + corner * instance.rect.zw);
    out.uv = mix(instance.source.xy, instance.source.zw, corner);
    out.bounds = instance.source;
    return out;
}

@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let half = 0.5 / vec2<f32>(textureDimensions(image));
    let uv = clamp(in.uv, in.bounds.xy + half, max(in.bounds.zw - half, in.bounds.xy + half));
    return textureSample(image, filtered, uv) * globals.opacity;
}
