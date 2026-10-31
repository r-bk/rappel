struct Globals {
    size: vec2<f32>,
    contrast: f32,
    pad: f32,
    ratios: vec4<f32>,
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

fn straight(color: vec4<f32>) -> vec3<f32> {
    if color.a > 0.0 {
        return color.rgb / color.a;
    }
    return color.rgb;
}

fn enhanced_contrast(color: vec3<f32>) -> f32 {
    return globals.contrast * saturate(3.0 - 4.0 * dot(color, vec3<f32>(0.30, 0.59, 0.11)));
}

fn corrected(coverage: vec3<f32>, contrast: f32, intensity: vec3<f32>) -> vec3<f32> {
    let a = coverage * (contrast + 1.0) / (coverage * contrast + 1.0);
    let g = globals.ratios;
    return a + a * (1.0 - a) * ((g.x * intensity + g.y) * a + (g.z * intensity + g.w));
}
