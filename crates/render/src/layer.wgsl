// 把一张小图原样盖在画面上，不缩放。预乘透明度。
@group(0) @binding(0) var art: texture_2d<f32>;
@group(0) @binding(1) var<uniform> corner: vec4i; // 小图左上角在画面上的位置

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32(i & 2u), f32((i << 1u) & 2u));
    return vec4f(p * 2 - 1, 0, 1);
}

@fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return textureLoad(art, vec2i(pos.xy) - corner.xy, 0);
}
