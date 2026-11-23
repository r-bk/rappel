@fragment
fn fs_main(in: Varyings) -> @location(0) vec4<f32> {
    let texel = textureLoad(atlas, vec2<i32>(floor(in.texel)), 0);
    return texel * in.color.a;
}
