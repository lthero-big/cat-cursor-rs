// 画四足角色：每个像素算出到各段圆头骨头的距离，再上色。移植自上游的 cat.hlsl。
// 这里没有物种判断，不同动物的差别都来自 U 里的参数。

struct Prim { a: vec4f, b: vec4f, sh: vec4f, up: vec4f, info: vec4f, color: vec4f }
struct Paint { color: vec4f, stripe: vec4f, range: vec4f }
// 布局与 cat-core 的 Uniforms 一致，字段含义见那里。
struct U {
    view: vec4f, head_c: vec4f, head_f: vec4f, head_l: vec4f, head_u: vec4f,
    fur: vec4f, fur2: vec4f, eye: vec4f, pupil: vec4f, outline: vec4f, line: vec4f,
    inner: vec4f, socks: vec4f, muzzle: vec4f, nose: vec4f,
    p1: vec4f, p2: vec4f, p3: vec4f, p4: vec4f, butt: vec4f, butt_d1: vec4f, butt_d2: vec4f,
    paint: array<Paint, 14>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<uniform> pr: array<Prim, 128>;

// 跳过离得远、不影响这个像素的骨头。测试里关掉它来核对画面。
override CULL: bool = true;

const BODY = 0; const NECK = 1; const HEAD = 2; const FORELEG = 3; const FORELOW = 4; const HINDLEG = 5; const HINDLOW = 6;
const PAW = 7; const EAR = 8; const TAIL = 9; const CLOTH = 10; const TRIM = 11; const MUZZLE = 12;
const TABBY = 1; const TUXEDO = 2; const PATCHES = 3; const POINTS = 4; const SPOTS = 5;
const URAJIRO = 6; const HUSKY = 7; const MASK = 8; const FEATHER = 9;
const TURN = 6.28318;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32(i & 2u), f32((i << 1u) & 2u));
    return vec4f(p * 2 - 1, 0, 1);
}

// 与 smoothstep 相同，但允许 a > b（WGSL 自带的不保证）。
fn ramp(a: f32, b: f32, x: f32) -> f32 { let t = clamp((x - a) / (b - a), 0.0, 1.0); return t * t * (3 - 2 * t); }
// 到两端半径不同的圆头骨头的精确距离。
fn cone(p: vec2f, a: vec2f, b: vec2f, ra: f32, rb: f32) -> f32 {
    let ba = b - a; let l2 = dot(ba, ba); let dr = ra - rb;
    if l2 <= dr * dr + 1e-4 { return min(length(p - a) - ra, length(p - b) - rb); }
    let l = sqrt(l2); let d = ba / l; let q = p - a;
    let w = vec2f(abs(d.x * q.y - d.y * q.x), dot(d, q));
    let s = dr / l; let c = sqrt(1 - s * s); let k = dot(w, vec2f(-s, c));
    if k < 0 { return length(w) - ra; }
    if k > c * l { return length(w - vec2f(0, l)) - rb; }
    return dot(w, vec2f(c, s)) - ra;
}
fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k < 0.01 { return min(a, b); }
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}
fn cover(d: f32, aa: f32) -> f32 { return clamp(0.5 - d / aa, 0.0, 1.0); }
fn hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(41.3, 289.1))) * 43758.5); }
fn stripes(x: f32) -> f32 { return abs(fract(x) - 0.5) * 2; }

// 花纹颜色在这一点占多少。
// t：沿骨头的位置；dorsal：朝背部的程度；face：头上的左、上、前坐标；on_face：在头的圆内。
fn marking(part: i32, ear_side: f32, t: f32, dorsal: f32, face: vec3f, on_face: bool) -> f32 {
    let l = face.x; let up = face.y; let f = face.z;
    var m = 0.0;
    switch i32(u.p1.x) {
        case TABBY: {
            if part == BODY || part == NECK {
                let b = stripes((t + select(0.0, 0.1, part == NECK) + 0.04 * sin(dorsal * 5)) * 3.4);
                m = ramp(0.0, 0.12, b - mix(1.02, 0.60, clamp(dorsal * 0.75 + 0.55, 0.0, 1.0)));
            } else if part == TAIL {
                m = ramp(0.0, 0.15, stripes(t * 5.5) - 0.5);
            } else if part >= 3 && part <= 6 {
                m = ramp(0.0, 0.15, stripes(t * 4 + 0.2) - 0.72) * step(0.2, t);
            } else if on_face {
                for (var k = -1; k <= 1; k++) {
                    let len = select(0.42, 0.30, k == 0);
                    m = max(m, (1 - ramp(0.03, 0.065, abs(l - f32(k) * 0.2))) * ramp(len, len + 0.08, up));
                }
                if abs(l) > 0.72 { m = max(m, 1 - ramp(0.03, 0.06, min(abs(up - 0.02), abs(up + 0.24)))); }
            }
        }
        case TUXEDO: {
            if part == BODY { m = ramp(0.12, 0.2, -dorsal - 0.1); }
            if part == NECK { m = ramp(0.0, 0.1, -dorsal - 0.15); }
            if part == PAW { m = 1.0; }
            if part == FORELOW || part == HINDLOW { m = ramp(0.72, 0.76, t); }
            if part == TAIL { m = ramp(0.74, 0.76, t); }
            if on_face && f > 0 {
                let blaze = ramp(0.0, 0.03, 0.10 - abs(l) - max(0.0, up) * 0.12) * step(up, 0.7) * step(-0.5, up);
                m = max(ramp(0.0, 0.06, 0.50 - length(vec2f(l * 0.95, up + 0.52))), blaze * u.p3.z);
            }
            if part == MUZZLE { m = step(dorsal, 0.25); }
        }
        case PATCHES: {
            if part == BODY { m = step(0.42, sin(t * 6.5 + 1.2) * 0.7 + dorsal * 0.75); }
            if on_face { m = step(0.0, l * 1.1 + up * 0.55 - 0.28 + 0.06 * sin(up * 9)); }
            if part == EAR { m = select(u.p3.w, 1.0, ear_side > 0); }
            if part == TAIL { m = step(0.35, t); }
            if part == HINDLEG { m = step(t, 0.3); }
        }
        case POINTS: {
            if part >= PAW && part <= TAIL { m = 1.0; }
            if part == FORELOW || part == HINDLOW { m = ramp(0.45, 1.0, t); }
            if on_face { m = 1 - ramp(0.45, 0.95, length(vec2f(l, up + 0.22)) + select(0.0, 1.0, f < 0)); }
            if part == MUZZLE { m = 1.0; }
        }
        case SPOTS: {
            var g = vec2f(t * 4 + f32(part) * 3.1, dorsal * 2.1 + 9);
            if part == HEAD { g = vec2f(l, up) * 2.6 + 7; }
            let r = hash(floor(g));
            if r > 0.3 { m = 1 - ramp(0.2, 0.28, length(fract(g) - 0.5 - (r - 0.5) * 0.3)); }
            if part == PAW || (part == HEAD && f > 0.3 && up < 0.25) { m = 0.0; }
        }
        case URAJIRO: {
            if part == BODY { m = ramp(-0.08, 0.16, -dorsal + 0.04); }
            if part == NECK {
                m = ramp(-0.05, 0.20, -dorsal + 0.14);
                if u.p3.z > 0.5 { m = max(m, ramp(0.08, 0.26, 1.0 - abs(t - 0.50) * 1.55)); }
            }
            if part == PAW { m = 1.0; }
            if part == FORELOW || part == HINDLOW { m = ramp(0.20, 0.56, t); }
            if (part == FORELEG || part == HINDLEG) && u.p3.z > 0.5 { m = ramp(0.32, 0.72, t); }
            if part == TAIL { m = ramp(-0.05, 0.28, -dorsal); }
            if part == MUZZLE { m = select(ramp(-0.15, 0.30, -dorsal + 0.18), 1.0, u.p3.z > 0.5); }
            if on_face && f > 0 {
                let cheek = ramp(0.0, 0.08, 0.56 - length(vec2f(l * 0.82, up + 0.44)));
                if u.p3.z > 0.5 {
                    let blaze = ramp(0.0, 0.04, 0.13 - abs(l) - max(0.0, up) * 0.09) * step(up, 0.74) * step(-0.5, up);
                    m = max(cheek, blaze);
                } else {
                    let brow = 1.0 - ramp(0.085, 0.135, length(vec2f((abs(l) - 0.32) * 0.9, (up - 0.34) * 1.25)));
                    m = max(cheek, brow);
                }
            }
        }
        case HUSKY: {
            if part == BODY { m = ramp(0.02, 0.22, -dorsal - 0.04); }
            if part == PAW { m = 1.0; }
            if part == FORELOW || part == HINDLOW { m = ramp(0.28, 0.62, t); }
            if u.p3.z > 0.5 {
                // 边牧：环绕白领、白鼻道、白尾尖
                if part == NECK { m = max(ramp(0.0, 0.18, -dorsal + 0.15), ramp(0.08, 0.26, 1.0 - abs(t - 0.52) * 1.65)); }
                if part == TAIL { m = ramp(0.68, 0.78, t); }
                if part == MUZZLE { m = ramp(-0.1, 0.2, -dorsal + 0.35); }
                if on_face && f > 0 {
                    let jaw = ramp(0.0, 0.06, 0.44 - length(vec2f(l * 1.05, up + 0.48)));
                    let blaze = ramp(0.0, 0.035, 0.12 - abs(l) - max(0.0, up) * 0.06) * step(up, 0.74) * step(-0.5, up);
                    m = max(jaw, blaze);
                }
            } else {
                // 哈士奇：白面罩 + M 形额纹 + 白四肢 + 白尾底
                if part == NECK { m = ramp(-0.1, 0.18, -dorsal + 0.24); }
                if part == FORELEG || part == HINDLEG { m = ramp(0.42, 0.84, t); }
                if part == TAIL { m = ramp(-0.05, 0.26, -dorsal); }
                if part == MUZZLE { m = 1.0; }
                if on_face && f > 0 {
                    let al = abs(l);
                    let peak = 0.26 - 0.21 * exp(-l * l * 26.0) + 0.17 * exp(-(al - 0.38) * (al - 0.38) * 28.0)
                        - 0.45 * pow(max(al - 0.60, 0.0), 1.6);
                    m = ramp(0.05, -0.05, up - peak);
                }
            }
        }
        case MASK: {
            if part == EAR { m = 1.0; }
            if part == MUZZLE { m = 1.0; }
            if on_face && f > 0 {
                let snout = 1.0 - ramp(0.30, 0.48, length(vec2f(l * 0.95, up + 0.30)));
                let eyes = 1.0 - ramp(0.20, 0.34, length(vec2f(abs(l) - 0.42, up - 0.02)));
                m = max(snout, eyes * 0.72);
            }
        }
        case FEATHER: {
            if u.p3.z > 0.5 {
                // 卷毛纹理（泰迪）：各向同性柔和毛团，避免出现条纹感
                var g = vec2f(t * 5.2 + f32(part) * 1.7, dorsal * 3.2 + 4.0);
                if part == HEAD { g = vec2f(l, up) * 4.4 + 3.0; }
                let cell = floor(g);
                let r = hash(cell);
                let puff = 1.0 - ramp(0.18, 0.46, length(fract(g) - 0.5 - (r - 0.5) * 0.22));
                let g2 = g * 1.35 + vec2f(2.7, 5.1);
                let r2 = hash(floor(g2));
                let puff2 = 1.0 - ramp(0.20, 0.48, length(fract(g2) - 0.5 - (r2 - 0.5) * 0.20));
                m = max(puff, puff2 * 0.75) * 0.32;
                if part == HEAD && f > 0 {
                    m = max(m, 0.26 * (1.0 - ramp(0.22, 0.52, length(vec2f(l * 0.9, up + 0.30)))));
                } else if part == MUZZLE {
                    m = max(m, 0.28);
                }
            } else {
                // 羽状浅色饰毛（金毛、萨摩耶）
                if part == BODY { m = ramp(-0.25, 0.45, -dorsal) * 0.65; }
                if part == NECK { m = ramp(-0.20, 0.40, -dorsal + 0.2) * 0.75; }
                if part == TAIL { m = ramp(-0.15, 0.45, -dorsal + 0.15) * 0.80; }
                if part == FORELOW || part == HINDLOW || part == PAW { m = 0.50; }
                if part == MUZZLE { m = 0.35; }
                if on_face && f > 0 {
                    m = 0.24 * ramp(0.0, 0.4, 0.55 - length(vec2f(l * 0.9, up + 0.32)));
                }
            }
        }
        default: {}
    }
    return clamp(m, 0.0, 1.0);
}

fn draw_face(base: vec3f, l: f32, up: f32, f: f32, aa: f32) -> vec3f {
    var col = base;
    let radius = u.head_c.w; let pupil = u.p2.z; let size = 0.245 * u.p2.w;
    if abs(l) < 1 {
        let e = vec2f(abs(l) - 0.43, up - 0.03) / size;
        let fw = max(aa / radius / size * 1.1 / max(0.3, abs(f)), 0.02);
        let open = u.p1.w;
        var mode = i32(u.p1.z);
        if mode == 0 && open < 0.25 { mode = 2; }
        if mode == 0 {
            let g = vec2f(e.x, e.y / mix(0.4, 1.0, open)); let r = length(g);
            col = mix(col, u.eye.rgb, cover(r - 1, fw));
            col = mix(col, u.pupil.rgb, cover(r - pupil, fw));
            col = mix(col, vec3f(1), cover(length(g - vec2f(-0.24, 0.30)) - select(0.15, 0.24, pupil > 0.8), fw)); // 高光
        } else if mode == 3 {
            let r = length(e); let a = atan2(e.y, e.x) / TURN * select(-1.0, 1.0, l > 0);
            let spiral = stripes(r * 2.1 - a - u.view.w * 1.5);
            col = mix(col, u.eye.rgb, cover(r - 1.05, fw) * ramp(0.35, 0.6, spiral));
        } else {
            let g = vec2f(e.x, e.y * select(-1.0, 1.0, mode == 1) + 0.45);
            let arc = max(abs(length(g) - 1) - 0.17, -(g.y - 0.25));
            // 选一个在毛色上看得清的颜色
            var c = u.pupil.rgb;
            if dot(abs(u.eye.rgb - u.fur.rgb), vec3f(1)) > 0.5 && pupil < 0.8 { c = u.eye.rgb; }
            if dot(abs(c - u.fur.rgb), vec3f(1)) < 0.3 { c = u.eye.rgb; }
            col = mix(col, c, cover(arc, fw));
        }
    }
    let fa = aa / radius * 1.2;
    let k = u.p2.x;
    if k > 0.03 { // 张开的嘴
        let g = vec2f(l, up + 0.42);
        let mouth = max(length(g / vec2f(0.20, 0.30 * k)) - 1, (g.y - 0.12 * k) / 0.2) * 0.2;
        col = mix(col, vec3f(0.66, 0.13, 0.18), cover(mouth, fa));
        let tongue = (length((g + vec2f(0, 0.22 * k)) / vec2f(0.13, 0.12)) - 1) * 0.12;
        col = mix(col, vec3f(0.95, 0.50, 0.52), cover(max(mouth, tongue), fa));
        let tooth = max(abs(abs(l) - 0.09) - 0.035 * clamp((g.y + 0.02) / (0.12 * k), 0.0, 1.0), -g.y - 0.02);
        col = mix(col, vec3f(1), cover(max(tooth, mouth), fa) * step(0.4, k));
    } else if u.p4.w > 0.5 { // 微笑嘴角（如萨摩耶）
        let sg = vec2f(abs(l) - 0.125, up + 0.43);
        let arc = max(abs(length(sg) - 0.13) - 0.022, sg.y - 0.03);
        col = mix(col, u.nose.rgb, cover(arc, fa * 1.15) * step(abs(l), 0.28));
    }
    if u.p2.y >= 0 { // 额头上的等待圆圈
        let g = vec2f(l, up - 0.52);
        let cell = floor(atan2(g.x, g.y) / TURN * 8 + 0.5); let a = cell / 8 * TURN;
        let on = fract(cell / 8 - u.p2.y);
        let ink = select(vec3f(1), vec3f(0.1), dot(u.fur.rgb, vec3f(0.33)) > 0.5);
        let dot_ = cover(length(g - vec2f(sin(a), cos(a)) * 0.155) - 0.036, fa);
        col = mix(col, ink, dot_ * mix(0.15, 1.0, on * on) * step(length(g), 0.3));
    }
    return col;
}

// 给身体染上一段颜色。along 是沿骨头走了多远；从 0 开始或到 1 结束时，把圆头也染上。
fn wear(cloth: Paint, base: vec3f, along: f32, len: f32, light: f32, aa: f32) -> vec3f {
    if cloth.color.w == 0 { return base; }
    let low = select(cloth.range.x * len - along, -99.0, cloth.range.x <= 0);
    let high = select(along - cloth.range.y * len, -99.0, cloth.range.y >= 1);
    let d = max(low, high);
    var col = cloth.color.rgb;
    if cloth.stripe.w > 0 {
        let gap = len / cloth.stripe.w;
        col = mix(col, cloth.stripe.rgb, cover((0.5 - stripes(along / gap)) * gap * 0.5, aa));
    }
    col *= mix(0.86, 1.0, clamp(light + 0.7, 0.0, 1.0));
    col *= mix(1.0, 0.8, cover(-d - 1.1, aa)); // 衣边
    return mix(base, col, cover(d, aa));
}

fn shade(at: vec2f) -> vec4f {
    let s = u.view.x; let aa = 1.3 / s;
    let p = vec2f(at.x, u.view.y - at.y) / s;
    var D = 1e3; var S = 1e3; var contact = 1e3;       // 到身体、影子、脚下的距离
    var best = -1e4; var win = 0; var win_t = 0.0;     // 最靠前的骨头
    var nearest = 1e3; var near_i = 0; var near_t = 0.0;
    var head_d = 1e3; var head_z = -1e4; var leg_d = 1e3; var leg_z = -1e4;
    var ear_a = 1e3; var ear_b = 1e3;
    var nrm = vec3f(0, 0, 1);
    for (var i = 0; i < i32(u.view.z); i++) {
        let q = pr[i];
        let part = i32(q.info.x);
        // 先用包住骨头的圆估计：离得比最近的骨头加融合范围还远，也远到不会画细线，就不影响结果。
        if !CULL || length(p - (q.a.xy + q.b.xy) * 0.5) - q.color.w <= max(nearest + q.up.w, 2.0 + aa) + 0.01 {
            let d = cone(p, q.a.xy, q.b.xy, q.a.w, q.b.w);
            D = smin(D, d, q.up.w);
            let ba = q.b.xy - q.a.xy;
            let t = clamp(dot(p - q.a.xy, ba) / max(dot(ba, ba), 1e-3), 0.0, 1.0);
            let r = mix(q.a.w, q.b.w, t); let z = mix(q.a.z, q.b.z, t);
            if d < nearest { nearest = d; near_i = i; near_t = t; }
            if d < 0 {
                let off = p - mix(q.a.xy, q.b.xy, t); let h = sqrt(max(r * r - dot(off, off), 0.0));
                if z + h > best { best = z + h; win = i; win_t = t; nrm = vec3f(off, h) / r; }
            }
            if part == HEAD && d < head_d { head_d = d; head_z = z; }
            if (part == FORELOW || part == HINDLOW) && d > 0 && d < leg_d { leg_d = d; leg_z = z; }
            if part == EAR { if q.info.w > 0 { ear_a = min(ear_a, d); } else { ear_b = min(ear_b, d); } }
        }
        // 影子贴在地面上，和地面一样被压扁
        let g = vec2f(1, 2.1);
        let away = length((p - (q.sh.xy + q.sh.zw) * 0.5) * g) - length((q.sh.zw - q.sh.xy) * g) * 0.5
            - max(q.a.w, q.b.w) * 0.85;
        if CULL && away > max(S + 6.0, select(0.0, 8.0, part == PAW)) + 0.01 { continue; }
        let ds = cone(p * g, q.sh.xy * g, q.sh.zw * g, q.a.w * 0.85, q.b.w * 0.85);
        S = smin(S, ds, 6.0);
        if part == PAW { contact = min(contact, ds); }
    }
    if best < -9e3 { win = near_i; win_t = near_t; }
    let w = pr[win]; let part = i32(w.info.x);
    let T = mix(w.info.y, w.info.z, win_t); let dorsal = dot(nrm, w.up.xyz);
    let F = u.head_f.xyz; let radius = u.head_c.w;
    let hq = (p - u.head_c.xy) / radius; let hh = 1 - dot(hq, hq);
    let hv = vec3f(hq, sqrt(max(hh, 0.0)));
    let f = dot(hv, F); let l = dot(hv, u.head_l.xyz); let up = dot(hv, u.head_u.xyz);
    let is_head = part == HEAD || part == MUZZLE;

    var col = u.fur.rgb;
    if part == CLOTH {
        col = w.color.rgb * mix(0.86, 1.0, clamp(nrm.y + 0.7, 0.0, 1.0));
    } else if part == TRIM {
        col = w.color.rgb * mix(0.9, 1.0, clamp(nrm.y + 0.8, 0.0, 1.0));
    } else {
        let m = marking(part, w.info.w, T, dorsal, vec3f(l, up, f), part == HEAD && hh > 0);
        col = mix(col, u.fur2.rgb, m);
        if part == PAW { col = mix(col, u.socks.rgb, u.socks.w); }
        if part == MUZZLE { col = mix(col, u.muzzle.rgb, u.muzzle.w); }
        if part == EAR { // 耳朵内侧
            let d = select(ear_b, ear_a, w.info.w > 0);
            let low = max(u.p3.y, ramp(0.12, 0.5, T));
            col = mix(col, u.inner.rgb, cover(d + 2.9, aa * 2) * ramp(0.15, 0.4, F.z) * low * u.inner.w);
        }
        if (part == BODY || part == HINDLEG) && u.butt.w > 0.0 { // 屁股上的小「x」，画在衣服染色之前，穿背带裤时会被盖住
            let b = pr[0]; let bq = (p - b.a.xy) / b.a.w; let bh = 1.0 - dot(bq, bq);
            let bv = vec3f(bq, sqrt(max(bh, 0.0)));
            let q = abs(vec2f(dot(bv, u.butt_d1.xyz), dot(bv, u.butt_d2.xyz)));
            let inv = 1.0 / (s * b.a.w); let arm = max(u.butt.w, 3.6 * inv);
            let dx = length(vec2f(max(max(q.x, q.y) - arm, 0.0), min(q.x, q.y))) - max(arm * 0.17, 0.48 * inv);
            let lum = dot(col, vec3f(0.3, 0.59, 0.11));
            let mark = select(col * mix(0.55, 0.36, ramp(0.65, 0.92, lum)), col + (vec3f(1.0) - col) * 0.34, lum < 0.25);
            col = mix(col, mark, cover(dx, 0.8 * inv) * ramp(0.45, 0.65, dot(bv, u.butt.xyz)) * select(0.0, 1.0, bh > 0.0));
        }
        if part < PAW && part != HEAD { // 染在身上的衣服，然后是鞋子
            // 用立体的位置计算，骨头正对镜头时边缘也不会乱
            let bone = w.b.xyz - w.a.xyz; let len = max(length(bone), 1e-3);
            let along = dot(vec3f(p, best) - w.a.xyz, bone) / len;
            col = wear(u.paint[part], col, along, len, nrm.y, aa);
            col = wear(u.paint[part + 7], col, along, len, nrm.y, aa);
        }
    }

    // 越靠近地面略暗，浅色的毛才有体积感
    col *= mix(vec3f(0.945, 0.925, 0.90), vec3f(1), ramp(-3.0, -0.6, (p.y - u.head_c.y) / radius));

    // 头或腿盖住身体处的细线
    if !is_head && part != EAR && part < CLOTH && head_z > best && head_d > 0 {
        let side = dot(normalize(p - u.head_c.xy), normalize(vec2f(-F.x, -0.45)));
        let k = cover(abs(head_d - 0.5) - 0.3, aa) * 0.85 * ramp(0.12, 0.4, F.z) * ramp(-0.35, 0.75, side);
        col = mix(col, u.line.rgb, k);
    }
    if part < EAR && !is_head && leg_z + 2 > best && leg_d < 2 {
        col = mix(col, u.line.rgb, cover(abs(leg_d - 0.4) - 0.25, aa) * 0.55);
    }

    if is_head && hh > 0 && f > 0 { col = draw_face(col, l, up, f, aa); }
    if u.nose.w > 0 && is_head && F.z > -0.25 { // 鼻头在口鼻的尖端
        let c = u.head_c.xy + (F.xy * u.nose.w - u.head_u.xy * u.p4.z) * radius;
        let size = vec2f(u.p4.x * max(0.55, abs(F.z)), u.p4.y);
        col = mix(col, u.nose.rgb, cover((length((p - c) / radius / size) - 1) * size.y, aa / radius));
    }

    let edge = u.p1.y;
    let inside = cover(D, aa); let rim = select(0.0, cover(D - edge, aa), edge > 0.0);
    let shadow = u.p3.x * (0.85 * ramp(9.0, -12.0, S) + 0.75 * ramp(8.0, -5.0, contact));
    let halo = 0.10 * ramp(edge + 3.5, edge, D); // 白边在白色网页上也看得清
    var c = vec4f(0, 0, 0, max(shadow, halo));
    c = c * (1 - rim) + vec4f(u.outline.rgb, 1) * rim;
    return c * (1 - inside) + vec4f(col, 1) * inside;
}

// 花纹边缘很硬，颜色突变处取四个点平均。输出为预乘透明度。
@fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let c = shade(pos.xy); let e = fwidth(c.rgb);
    if max(e.x, max(e.y, e.z)) < 0.06 { return c; }
    return (shade(pos.xy + vec2f(-0.125, -0.375)) + shade(pos.xy + vec2f(0.375, -0.125))
        + shade(pos.xy + vec2f(-0.375, 0.125)) + shade(pos.xy + vec2f(0.125, 0.375))) * 0.25;
}
