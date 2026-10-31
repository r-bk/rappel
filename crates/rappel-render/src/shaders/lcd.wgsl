
struct Blend {
    @location(0) @blend_src(0) color: vec4<f32>,
    @location(0) @blend_src(1) mask: vec4<f32>,
};

@fragment
fn fs_main(in: Varyings) -> Blend {
    let raw = textureLoad(atlas, vec2<i32>(floor(in.texel)), 0).rgb;
    let color = straight(in.color);
    let coverage = corrected(raw, enhanced_contrast(color), color);
    var out: Blend;
    out.color = vec4<f32>(in.color.rgb * coverage, in.color.a * coverage.g);
    out.mask = vec4<f32>(coverage * in.color.a, coverage.g * in.color.a);
    return out;
}
