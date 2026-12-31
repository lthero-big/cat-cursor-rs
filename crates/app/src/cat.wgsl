// 输出预乘透明度的颜色；缓冲区不是 sRGB 格式，所以颜色值原样写入。
struct Shape {
    ends: vec4<f32>,   // a.xy, b.xy
    look: vec4<f32>,   // ra, rb, 空心圈粗细, 是否身体
    color: vec4<f32>,
}
struct Scene {
    view: vec4<f32>,   // 缩放, 图形数量, 脚的 x, 脚的 y
    shapes: array<Shape, 40>,
}
@group(0) @binding(0) var<uniform> scene: Scene;

const OUTLINE = 1.7;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn distance_to(s: Shape, p: vec2<f32>) -> f32 {
    let pa = p - s.ends.xy;
    let ba = s.ends.zw - s.ends.xy;
    let t = clamp(dot(pa, ba) / max(dot(ba, ba), 0.0001), 0.0, 1.0);
    let d = length(pa - ba * t) - mix(s.look.x, s.look.y, t);
    return select(d, abs(d) - s.look.z * 0.5, s.look.z > 0.0);
}

fn cover(d: f32) -> f32 {
    return clamp(0.5 - d * scene.view.x, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let p = at.xy / scene.view.x - scene.view.zw;
    let n = u32(scene.view.y);
    var body = 1000.0;
    for (var i = 0u; i < n; i++) {
        if (scene.shapes[i].look.w > 0.5) { body = min(body, distance_to(scene.shapes[i], p)); }
    }
    var out = vec4<f32>(cover(body - OUTLINE));
    for (var i = 0u; i < n; i++) {
        let s = scene.shapes[i];
        let a = cover(distance_to(s, p)) * s.color.a;
        out = vec4<f32>(s.color.rgb * a, a) + out * (1.0 - a);
    }
    return out;
}
