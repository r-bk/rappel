
@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let raw = textureLoad(atlas, vec2<i32>(floor(in.texel)), 0).r;
    let color = straight(in.color);
    let intensity = dot(color, vec3<f32>(0.25, 0.5, 0.25));
    let coverage = corrected(vec3<f32>(raw), enhanced_contrast(color), vec3<f32>(intensity)).x;
    return in.color * coverage;
}
