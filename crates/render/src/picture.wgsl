// 画图片角色：地面影子加一张贴纸。输出为预乘透明度。

struct U {
    view: vec4f,    // 每单位像素数、图高、贴图层级
    at: vec4f,      // 旋转中心、旋转的 cos 与 sin
    size: vec4f,    // 宽、高（已含压扁）、旋转中心离底边的比例、影子浓度
    shadow: vec4f,  // 左、下、宽、高
}
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var art: texture_2d<f32>;
@group(1) @binding(1) var smooth_: sampler;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32(i & 2u), f32((i << 1u) & 2u));
    return vec4f(p * 2 - 1, 0, 1);
}

@fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = vec2f(pos.x, u.view.y - pos.y) / u.view.x;
    let half_ = u.shadow.zw * 0.5;
    let q = (p - u.shadow.xy - half_) / half_;
    let d = (length(q) - 1) * min(half_.x, half_.y);
    let shade = vec4f(0, 0, 0, u.size.w * clamp(0.5 - d * u.view.x, 0.0, 1.0));

    let v = p - u.at.xy;
    let r = vec2f(v.x * u.at.z + v.y * u.at.w, v.y * u.at.z - v.x * u.at.w) / u.size.xy;
    let uv = vec2f(r.x + 0.5, 1 - u.size.z - r.y);
    let c = textureSampleLevel(art, smooth_, uv, u.view.z);
    return c + shade * (1 - c.a);
}
