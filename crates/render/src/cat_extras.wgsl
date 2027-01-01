// 扩展四足着色器：仅在角色使用新形状服装（头套、连续上衣、3D 垂坠面）或新身体部件（浅腹/熊猫花纹、桨尾、波浪阔叶）时按需编译使用。
// 未用到扩展能力时完全走 cat.wgsl，不产生任何额外编译与内存开销。

struct Prim { a: vec4f, b: vec4f, sh: vec4f, up: vec4f, info: vec4f, color: vec4f }
struct Paint { color: vec4f, stripe: vec4f, range: vec4f }
struct HoodPaint { color: vec4f, trim: vec4f, open: vec4f, extra: vec4f }
struct CoatPaint { color: vec4f, trim: vec4f, range: vec4f }
struct Drape {
    top: vec4f, bot: vec4f, fwd: vec4f, left: vec4f,
    color: vec4f, trim: vec4f, style: vec4f, sh: vec4f,
}
struct U {
    view: vec4f, head_c: vec4f, head_f: vec4f, head_l: vec4f, head_u: vec4f,
    fur: vec4f, fur2: vec4f, eye: vec4f, pupil: vec4f, outline: vec4f, line: vec4f,
    inner: vec4f, socks: vec4f, muzzle: vec4f, nose: vec4f,
    p1: vec4f, p2: vec4f, p3: vec4f, p4: vec4f, butt: vec4f, butt_d1: vec4f, butt_d2: vec4f,
    paint: array<Paint, 14>,
    hood: HoodPaint,
    coat: array<CoatPaint, 2>,
    drapes: array<Drape, 2>,
}
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<uniform> pr: array<Prim, 128>;

override CULL: bool = true;

const BODY = 0; const NECK = 1; const HEAD = 2; const FORELEG = 3; const FORELOW = 4; const HINDLEG = 5; const HINDLOW = 6;
const PAW = 7; const EAR = 8; const TAIL = 9; const CLOTH = 10; const TRIM = 11; const MUZZLE = 12;
const TABBY = 1; const TUXEDO = 2; const PATCHES = 3; const POINTS = 4; const SPOTS = 5;
const URAJIRO = 6; const HUSKY = 7; const MASK = 8; const FEATHER = 9;
const BELLY = 10; const PANDA = 11;
const TURN = 6.28318;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let p = vec2f(f32(i & 2u), f32((i << 1u) & 2u));
    return vec4f(p * 2 - 1, 0, 1);
}

fn ramp(a: f32, b: f32, x: f32) -> f32 { let t = clamp((x - a) / (b - a), 0.0, 1.0); return t * t * (3 - 2 * t); }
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
fn sd_inter(a: f32, b: f32) -> f32 {
    return length(max(vec2f(a, b), vec2f(0.0))) + min(max(a, b), 0.0);
}
fn cover(d: f32, aa: f32) -> f32 { return clamp(0.5 - d / aa, 0.0, 1.0); }
fn hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(41.3, 289.1))) * 43758.5); }
fn stripes(x: f32) -> f32 { return abs(fract(x) - 0.5) * 2; }

// 通用波浪阔叶（ExtraStyle::Leaf）：沿叶轴向叶冠展开，上缘与外缘向内雕刻柔和波浪起伏。
// 始终满足 d >= d0（严格内缩于原胶囊包络），不扩大包围盒，确保裁剪与无裁剪逐像素一致。
fn leaf_axis(q: Prim) -> vec2f {
    let ba = q.b.xy - q.a.xy;
    let l = length(ba);
    if l > 0.5 { return ba / l; }
    let ul = length(q.up.xy);
    if ul > 0.05 { return q.up.xy / ul; }
    return vec2f(0.0, 1.0);
}
fn leaf_ruffle(d0: f32, p: vec2f, q: Prim) -> f32 {
    let ax = leaf_axis(q);
    let perp = vec2f(-ax.y, ax.x);
    let rel = p - q.b.xy;
    let rb = max(q.b.w, 1.0);
    let lx = dot(rel, perp);
    let ly = dot(rel, ax);
    let ang = atan2(lx, ly);
    // 圆润起伏的波浪叶边（柔和大波浪，避免尖刺感），且严格向内微收以保证包围盒裁剪精确。
    let wave = 0.68 * cos(ang * 6.0) + 0.32 * cos(ang * 2.0);
    let valley = clamp(0.5 - 0.5 * wave, 0.0, 1.0);
    let upper = ramp(-0.42, 0.25, ly / rb);
    let amp = rb * 0.145 * q.info.z * upper;
    return d0 + amp * valley;
}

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
        case URAJIRO, HUSKY: {
            let husky = i32(u.p1.x) == HUSKY;
            let blaze = u.p3.z > 0.5;
            if part == BODY { m = ramp(-0.04, 0.18, -dorsal); }
            if part == NECK {
                let collar = select(0.0, ramp(0.08, 0.26, 1.0 - abs(t - 0.50) * 1.6), blaze);
                m = max(ramp(-0.05, 0.20, -dorsal + 0.18), collar);
            }
            if part == PAW { m = 1.0; }
            if part == FORELOW || part == HINDLOW { m = ramp(0.24, 0.60, t); }
            if (part == FORELEG || part == HINDLEG) && husky != blaze { m = ramp(0.36, 0.78, t); }
            if part == TAIL { m = select(ramp(-0.05, 0.26, -dorsal), ramp(0.68, 0.78, t), husky && blaze); }
            if part == MUZZLE { m = select(1.0, ramp(-0.1, 0.2, -dorsal + 0.35), husky && blaze); }
            if on_face && f > 0 {
                let al = abs(l);
                let c0 = max(1.0 - l * l * 14.0, 0.0);
                let c1 = max(1.0 - (al - 0.38) * (al - 0.38) * 15.0, 0.0);
                let e = max(al - 0.60, 0.0);
                let mask_h = ramp(0.05, -0.05, up - (0.26 - 0.21 * c0 * c0 + 0.17 * c1 * c1 - 0.55 * e * (e + 0.25)));
                let cheek = ramp(0.0, 0.08, select(0.56, 0.48, husky) - length(vec2f(l * select(0.84, 1.0, husky), up + 0.46)));
                let top = select(
                    1.0 - ramp(0.085, 0.135, length(vec2f((al - 0.32) * 0.9, (up - 0.34) * 1.25))),
                    ramp(0.0, 0.04, 0.125 - al - max(0.0, up) * 0.08) * step(up, 0.74) * step(-0.5, up),
                    blaze,
                );
                m = select(max(cheek, top), mask_h, husky && !blaze);
            }
        }
        case MASK: {
            if part == EAR || part == MUZZLE { m = 1.0; }
            if on_face && f > 0 { m = 1.0 - ramp(0.24, 0.40, length(vec2f(l * 1.05, up + 0.34))); }
        }
        case FEATHER: {
            if part == BODY || part == NECK || part == TAIL { m = ramp(-0.2, 0.45, -dorsal + 0.12) * 0.75; }
            if part == FORELOW || part == HINDLOW || part == PAW { m = 0.45; }
            if part == FORELEG { m = 0.45 * u.head_u.w; }
            if part == MUZZLE { m = 0.30; }
        }
        case BELLY: {
            // 严格收敛在腹面/喉底/尾腹，避免在背面腰侧、侧脸后方或睡姿折腿处渗出浅色碎片。
            if part == BODY { m = ramp(0.18, 0.44, -dorsal); }
            if part == NECK { m = ramp(0.24, 0.50, -dorsal); }
            if part == TAIL { m = ramp(0.22, 0.46, -dorsal); }
            if part == MUZZLE { m = ramp(0.18, 0.44, -dorsal); }
            if on_face && f > 0 {
                let chin = ramp(0.0, 0.14, 0.36 - length(vec2f(l * 1.08, up + 0.58)));
                m = chin * ramp(0.32, 0.62, f);
            }
        }
        case PANDA: {
            if part == BODY { m = ramp(0.50, 0.74, t); }
            if part == NECK { m = ramp(0.32, 0.08, t); }
            if part >= FORELEG && part <= EAR { m = 1.0; }
            if on_face && f > 0 {
                let pe = vec2f(abs(l) - 0.46, up + 0.05);
                let minor = pe.x * 0.92 + pe.y * 0.39;
                let major = -pe.x * 0.39 + pe.y * 0.92;
                m = 1.0 - ramp(0.88, 1.02, length(vec2f(minor / 0.31, major / 0.41)));
            }
        }
        default: {}
    }
    return clamp(m, 0.0, 1.0);
}

fn draw_face(base: vec3f, l: f32, up: f32, f: f32, hv: vec3f, hq: vec2f, aa: f32) -> vec3f {
    var col = base;
    let radius = u.head_c.w; let pupil = u.p2.z; let size = 0.245 * u.p2.w;
    if abs(l) < 1 {
        let e = vec2f(abs(l) - u.head_l.w, up - 0.03) / size;
        let lid = u.head_f.w;
        let lid_on = step(0.01, lid);
        let sgn = select(-1.0, 1.0, l >= 0.0);
        let sep = u.head_l.w;
        let ef0 = sqrt(max(1.0 - sep * sep - 0.0009, 0.05));
        let ec = normalize(u.head_f.xyz * ef0 + u.head_l.xyz * (sgn * sep) + u.head_u.xyz * 0.03);
        let q = hv - ec;
        let ex_axis = normalize(u.head_l.xyz * sgn - ec * dot(u.head_l.xyz * sgn, ec));
        let ex = dot(q, ex_axis) / size;
        let up_2d = normalize(vec2f(u.head_u.x, max(u.head_u.y, 0.45)));
        let ey = dot(hq - ec.xy, up_2d) / size;
        let eye_vis = select(1.0, ramp(0.10, 0.20, ec.z), lid > 0.01);
        let fw = max(aa / radius / size * 1.1 / select(max(0.3, abs(f)), max(ec.z, 0.42), lid > 0.01), 0.02);
        let open = u.p1.w;
        var mode = i32(u.p1.z);
        if mode == 0 && open < 0.25 { mode = 2; }
        if mode == 0 {
            let g0 = vec2f(e.x, e.y / mix(0.4, 1.0, open));
            let r = select(length(g0), length(q) / size, lid > 0.01);
            let lid_eff = clamp(lid + (1.0 - open) * 0.65, 0.0, 0.95);
            let lid_y = select(9.0, (1.0 - lid_eff * 1.14) - 0.06 * ex - 0.12 * ex * ex, lid > 0.01);
            let cut = ey - lid_y;
            let shine_pos = select(g0 - vec2f(-0.24, 0.30), vec2f(ex + 0.22, ey + 0.02), lid > 0.01);
            col = mix(col, u.eye.rgb, cover(max(r - 1.0, cut), fw) * eye_vis);
            col = mix(col, u.pupil.rgb, cover(max(r - pupil, cut), fw) * eye_vis);
            col = mix(col, vec3f(1), cover(max(length(shine_pos) - select(0.15, 0.24, pupil > 0.8), cut), fw) * eye_vis);
            let lid_col = base * vec3f(0.92, 0.85, 0.72);
            col = mix(col, lid_col, cover(r - 1.0, fw) * cover(-cut, fw) * eye_vis * lid_on);
        } else if mode == 3 {
            let p_d = select(e, vec2f(ex, ey), lid > 0.01);
            let r = select(length(e), length(q) / size, lid > 0.01);
            let a = atan2(p_d.y, p_d.x) / TURN * select(-1.0, 1.0, l > 0);
            let spiral = stripes(r * 2.1 - a - u.view.w * 1.5);
            col = mix(col, u.eye.rgb, cover(r - 1.05, fw) * ramp(0.35, 0.6, spiral) * eye_vis);
        } else {
            let g = select(
                vec2f(e.x, e.y * select(-1.0, 1.0, mode == 1) + 0.45),
                vec2f(ex, ey * select(-1.0, 1.0, mode == 1) + 0.48),
                lid > 0.01,
            );
            let arc = max(abs(length(g) - select(1.0, 0.92, lid > 0.01)) - select(0.17, 0.16, lid > 0.01), -(g.y - select(0.25, 0.28, lid > 0.01)));
            var c = u.pupil.rgb;
            if dot(abs(u.eye.rgb - u.fur.rgb), vec3f(1)) > 0.5 && pupil < 0.8 { c = u.eye.rgb; }
            if dot(abs(c - u.fur.rgb), vec3f(1)) < 0.3 { c = u.eye.rgb; }
            if i32(u.p1.x) == PANDA { c = u.eye.rgb; }
            col = mix(col, c, cover(arc, fw) * eye_vis);
        }
    }
    let fa = aa / radius * 1.2;
    let k = u.p2.x;
    if k > 0.03 {
        let g = vec2f(l, up + 0.42);
        let mouth = max(length(g / vec2f(0.20, 0.30 * k)) - 1, (g.y - 0.12 * k) / 0.2) * 0.2;
        col = mix(col, vec3f(0.66, 0.13, 0.18), cover(mouth, fa));
        let tongue = (length((g + vec2f(0, 0.22 * k)) / vec2f(0.13, 0.12)) - 1) * 0.12;
        col = mix(col, vec3f(0.95, 0.50, 0.52), cover(max(mouth, tongue), fa));
        let tooth = max(abs(abs(l) - 0.09) - 0.035 * clamp((g.y + 0.02) / (0.12 * k), 0.0, 1.0), -g.y - 0.02);
        col = mix(col, vec3f(1), cover(max(tooth, mouth), fa) * step(0.4, k));
    } else if u.p4.w > 0.5 {
        let sg = vec2f(abs(l) - 0.125, up + 0.43);
        let arc = max(abs(length(sg) - 0.13) - 0.022, sg.y - 0.03);
        let show = ramp(0.30, 0.60, u.head_f.z) * step(abs(l), 0.28);
        col = mix(col, u.nose.rgb, cover(arc, fa * 1.15) * show);
    }
    if u.p2.y >= 0 {
        let g = vec2f(l, up - 0.52);
        let cell = floor(atan2(g.x, g.y) / TURN * 8 + 0.5); let a = cell / 8 * TURN;
        let on = fract(cell / 8 - u.p2.y);
        let ink = select(vec3f(1), vec3f(0.1), dot(u.fur.rgb, vec3f(0.33)) > 0.5);
        let dot_ = cover(length(g - vec2f(sin(a), cos(a)) * 0.155) - 0.036, fa);
        col = mix(col, ink, dot_ * mix(0.15, 1.0, on * on) * step(length(g), 0.3));
    }
    return col;
}

fn wear(cloth: Paint, base: vec3f, along: f32, len: f32, light: f32, aa: f32, grad: f32) -> vec3f {
    if cloth.color.w == 0 { return base; }
    let low = select(cloth.range.x * len - along, -99.0, cloth.range.x <= 0);
    let high = select(along - cloth.range.y * len, -99.0, cloth.range.y >= 1);
    let d = max(low, high);
    var col = cloth.color.rgb;
    if cloth.stripe.w > 0 {
        let gap = len / cloth.stripe.w;
        let s_aa = aa * max(grad, 1.0);
        let raw = cover((0.5 - stripes(along / gap)) * gap * 0.5, s_aa);
        let fade = select(0.0, ramp(0.42, 0.88, s_aa / gap), grad > 1.05);
        col = mix(col, cloth.stripe.rgb, mix(raw, 0.5, fade));
    }
    col *= mix(0.86, 1.0, clamp(light + 0.7, 0.0, 1.0));
    col *= mix(1.0, 0.8, cover(-d - 1.1, aa));
    return mix(base, col, cover(d, aa));
}

fn apply_hood(base: vec3f, hv: vec3f, nrm: vec3f, aa: f32) -> vec3f {
    // 使用与画脸一致的头部球面方向（hh < 0 时在赤道归一化），避免短胶囊远端 h=0 时 best 骤降误判为脸前方。
    let dir = hv / max(length(hv), 1e-3);
    let hl = dot(dir, u.head_l.xyz);
    let hu = dot(dir, u.head_u.xyz);
    let hf = dot(dir, u.head_f.xyz);
    let fe = (vec2f(hl, hu) - u.hood.open.xy) / u.hood.open.zw;
    let hood_d = max((length(fe) - 1.0) * min(u.hood.open.z, u.hood.open.w), u.hood.extra.x - hf);
    let ha = aa / u.head_c.w;
    var hcol = u.hood.color.rgb;
    if u.hood.trim.w > 0.0 {
        hcol = mix(hcol, u.hood.trim.rgb, cover(hood_d - u.hood.trim.w, ha));
    }
    hcol *= mix(0.86, 1.0, clamp(nrm.y + 0.7, 0.0, 1.0)) * mix(1.0, 0.78, cover(hood_d - 0.055, ha));
    return mix(base, hcol, cover(-hood_d, ha));
}

fn coat_shade(col_in: vec3f, d: f32, ny: f32, aa: f32) -> vec3f {
    let lum = dot(col_in, vec3f(0.3, 0.59, 0.11));
    return col_in
        * mix(select(0.86, 0.92, lum > 0.7), 1.0, clamp(ny + 0.7, 0.0, 1.0))
        * mix(1.0, select(0.78, 0.80, lum > 0.7), cover(-d - 1.1, aa));
}

fn apply_coats(base: vec3f, part: i32, sp: vec3f, nrm: vec3f, w: Prim, aa: f32) -> vec3f {
    let b0 = pr[0];
    let b_vec = b0.b.xyz - b0.a.xyz;
    let b_len = max(length(b_vec), 1e-3);
    let b_fwd = b_vec / b_len;
    let b_up = normalize(b0.up.xyz);
    let b_left = normalize(cross(b_up, b_fwd));
    let rel = sp - b0.a.xyz;
    let s_along = dot(rel, b_fwd) / b_len;
    let r_ref = mix(b0.a.w, b0.b.w, clamp(s_along, 0.0, 1.0));
    let s_up = dot(rel, b_up) / r_ref;
    let s_left = dot(rel, b_left) / r_ref;
    var out = base;

    // 0: 身体上衣（连衣裙/罩衣/板甲/背心，共用同一组脊柱坐标）
    let c0 = u.coat[0];
    if c0.color.w > 0.0 {
        let nb = w.b.xyz - w.a.xyz;
        let nl = max(length(nb), 1e-3);
        // 颈部仅排除正对下巴前方的一小段（防侧面下巴冒碎块），睡觉蜷身时肩颈后侧保持完整覆盖
        let head_front = dot(sp - u.head_c.xyz, u.head_f.xyz);
        let d_neck = max(dot(sp - w.a.xyz, nb) / nl - 0.85 * nl, head_front - 0.28 * u.head_c.w);
        let dx_lo = select((c0.range.x - s_along) * b_len, -99.0, c0.range.x <= -0.5);
        var d = 99.0;
        if c0.range.y >= 1.4 {
            if part == FORELEG {
                // 两足角色（u.head_u.w > 0.5）统一走短袖：只覆盖翅根 0..0.44，袖口留给第二层，杜绝肘部圆球断袖
                if u.head_u.w > 0.5 {
                    let arm_along = dot(sp - w.a.xyz, nb) / nl;
                    d = arm_along - 0.44 * nl;
                } else {
                    d = -99.0;
                }
            } else if part == NECK {
                d = d_neck;
            } else if part == BODY || part == HINDLEG {
                // 全袖上衣不截断躯干前帽，避免睡觉/打滚蜷身时肩胸露毛
                d = max(dx_lo, max((c0.range.z - s_up) * r_ref, (s_up - c0.range.w) * r_ref));
            }
        } else {
            // 背心在背部/肩顶（s_up 较高）略向前延展，保证背面两侧不露衬衫白角；前胸（s_up 较低）保持原切线露出衬衫。
            let vest_to = c0.range.y + clamp(s_up + 0.25, 0.0, 1.0) * 0.38;
            var d_shirt = 99.0;
            if part == NECK {
                d_shirt = d_neck;
            } else if part == BODY {
                d_shirt = max((vest_to - 0.12 - s_along) * b_len, -99.0);
            }
            out = mix(out, coat_shade(c0.trim.rgb, d_shirt, nrm.y, aa), cover(d_shirt, aa));
            if part == BODY || part == HINDLEG || part == NECK {
                d = max(
                    max(dx_lo, (s_along - vest_to) * b_len),
                    max((c0.range.z - s_up) * r_ref, (s_up - c0.range.w) * r_ref)
                );
                if part == NECK {
                    d = max(d, d_neck);
                }
            } else if part == FORELEG {
                let arm_along = dot(sp - w.a.xyz, nb) / nl;
                d = max(arm_along - 0.44 * nl, (s_along - vest_to) * b_len);
            }
        }
        var col = c0.color.rgb;
        if c0.trim.w > 0.0 {
            col = mix(col, c0.trim.rgb, cover(-d - c0.trim.w, aa));
        }
        out = mix(out, coat_shade(col, d, nrm.y, aa), cover(d, aa));
    }

    // 1: 围裙腰带（仅贴合躯干 BODY 一圈，不切割前腿、不画易断开的肩带）
    let c1 = u.coat[1];
    if c1.color.w > 0.0 && part == BODY {
        let d = max((c1.range.x - s_along) * b_len, (s_along - c1.range.y) * b_len);
        out = mix(out, coat_shade(c1.color.rgb, d, nrm.y, aa), cover(d, aa));
    }
    return out;
}

struct DrapeHit { dist: f32, rim_d: f32, z: f32, col: vec3f, sh: f32 }

fn drape_bounds(v: f32, ang: f32, rh: f32, open: f32, collar_close: f32, pleats: f32, scallop: f32, apron_span: f32) -> vec2f {
    let abs_a = abs(ang);
    var v_max = select(
        1.0,
        1.0 - scallop * (0.5 - 0.5 * abs(sin(ang * pleats * 0.5))),
        scallop > 0.0 && pleats > 0.0 && collar_close <= 0.0
    );
    var d_open = -99.0;
    if open > 0.01 {
        let kk = clamp((v - collar_close) / max(1.0 - collar_close, 0.05), 0.0, 1.0);
        d_open = (mix(-0.08, open * 2.2, sqrt(kk)) - abs_a) * rh;
    } else if open < -0.01 {
        let u_a = clamp(abs_a / apron_span, 0.0, 1.0);
        v_max *= sqrt(max(1.0 - u_a * u_a * 0.92, 0.0));
        d_open = (abs_a - apron_span) * rh;
    }
    return vec2f(v_max, d_open);
}

fn eval_drape(d: Drape, p: vec2f, aa: f32) -> DrapeHit {
    let r_top = d.top.w; let r_bot = d.bot.w;
    let aspect = max(d.fwd.w, 0.5);
    let sh_a = max(aspect, 1.0);
    let g = vec2f(1.0, 2.1);
    let ds = cone(p * g, d.sh.xy * g, d.sh.zw * g, r_top * 0.85, r_bot * 0.85);
    if cone(p, d.top.xy, d.bot.xy, r_top * sh_a, r_bot * sh_a) > 16.0 {
        return DrapeHit(1e3, 1e3, -1e4, vec3f(0.0), ds);
    }
    let top = d.top.xyz; let bot = d.bot.xyz;
    let F = normalize(d.fwd.xyz); let L = normalize(d.left.xyz);
    let N = normalize(cross(F, L));
    let axis = bot - top; let H = dot(axis, N);
    if abs(H) < 0.5 { return DrapeHit(1e3, 1e3, -1e4, vec3f(0.0), ds); }
    let scale_v = abs(H);
    let invH = 1.0 / H;
    let v0 = dot(vec3f(p, 0.0) - top, N) * invH;
    let vz = N.z * invH;
    let Q0 = vec3f(p, 0.0) - top - v0 * axis;
    let Qz = vec3f(0.0, 0.0, 1.0) - vz * axis;
    let invA = 1.0 / aspect;
    let f0 = dot(Q0, F) * invA; let fz = dot(Qz, F) * invA;
    let l0 = dot(Q0, L);        let lz = dot(Qz, L);
    let dr = r_bot - r_top;
    let r0 = r_top + v0 * dr;   let rz = vz * dr;
    let c2 = fz * fz + lz * lz - rz * rz;
    let c1 = 2.0 * (f0 * fz + l0 * lz - r0 * rz);
    let c0 = f0 * f0 + l0 * l0 - r0 * r0;
    let disc = c1 * c1 - 4.0 * c2 * c0;
    let open = d.left.w; let pleats = d.color.w;
    let scallop = d.style.x; let collar_close = d.style.y;
    let apron_span = clamp(mix(3.14159, 0.35, -open), 0.35, 3.14159);

    let has_quad = abs(c2) > 1e-4;
    let zm = select(0.0, -c1 / (2.0 * c2), has_quad);
    let q_mid = vec2f(f0 + fz * zm, l0 + lz * zm);
    let q_len = max(length(q_mid), 1e-4);
    let e_dir = q_mid / q_len;
    let grad_v0 = N.xy * invH;
    let grad_f0 = (F.xy - grad_v0 * dot(axis, F)) * invA;
    let grad_l0 = L.xy - grad_v0 * dot(axis, L);
    let grad_r0 = grad_v0 * dr;
    let g_sil = e_dir.x * grad_f0 + e_dir.y * grad_l0 - grad_r0;
    let d_raw = (q_len - (r0 + rz * zm)) / max(length(g_sil), 0.1);
    let d_sil = select(-2.0, select(-abs(d_raw), d_raw, c2 > 0.0), has_quad);

    var best_d = 1e3;
    var has_solid = false;
    var best_fringe_d = 1e3;
    var win_z = -1e4;
    var win_is_cap = false;
    var win_inner = false;
    var win_v = 0.0; var win_ang = 0.0; var win_q = vec2f(0.0);
    var win_rh = r_top; var win_vmax = 1.0; var win_dopen = -99.0;

    // 统一合并 disc >= 0 与 disc < 0 到同一个循环，只保留一份 drape_bounds，避免编译器展开两份。
    let has_hit = disc >= 0.0;
    let sd = sqrt(max(disc, 0.0));
    let inv2 = select(0.0, 0.5 / c2, has_quad);
    let za = select(select(-1e4, -c0 / c1, abs(c1) > 1e-4), (-c1 + sd) * inv2, has_quad);
    let zb = select(-1e4, (-c1 - sd) * inv2, has_quad);
    let r0_z = select(zm, max(za, zb), has_hit);
    let r1_z = min(za, zb);
    let n_eval = select(select(0, 1, c2 > 1e-4), select(select(0, 1, abs(c1) > 1e-4), 2, has_quad), has_hit);
    for (var k = 0; k < n_eval; k++) {
        let zh = select(r1_z, r0_z, k == 0);
        let v = v0 + vz * zh;
        let q = vec2f(f0 + fz * zh, l0 + lz * zh);
        let ang = atan2(q.y, q.x);
        let rh = max(r0 + rz * zh, 0.5);
        let bd = drape_bounds(v, ang, rh, open, collar_close, pleats, scallop, apron_span);
        let dv = max(-v, v - bd.x) * scale_v;
        let d_surf = sd_inter(sd_inter(d_sil, dv), bd.y);
        best_d = min(best_d, d_surf);
        if has_hit {
            let solid = d_surf <= 0.0;
            if (solid && (!has_solid || zh > win_z)) || (!has_solid && d_surf < best_fringe_d) {
                if solid { has_solid = true; } else { best_fringe_d = d_surf; }
                win_z = zh; win_is_cap = false; win_inner = k == 1;
                win_v = v; win_ang = ang; win_q = q; win_rh = rh; win_vmax = bd.x; win_dopen = bd.y;
            }
        }
    }

    if collar_close > 0.0 && abs(vz) > 1e-4 && N.z > 0.0 {
        let zc = -v0 / vz;
        let qc = vec2f(f0 + fz * zc, l0 + lz * zc);
        let qlc = max(length(qc), 1e-4);
        let ec = qc / qlc;
        let d_cap = (qlc - r_top) * length(vec2f(ec.x * aspect, ec.y));
        best_d = min(best_d, d_cap);
        let solid = d_cap <= 0.0;
        if (solid && (!has_solid || zc > win_z)) || (!has_solid && d_cap < best_fringe_d) {
            if solid { has_solid = true; } else { best_fringe_d = d_cap; }
            win_z = zc; win_is_cap = true; win_inner = false;
            win_v = 0.0; win_ang = atan2(qc.y, qc.x); win_q = qc; win_rh = r_top; win_vmax = 1.0; win_dopen = -99.0;
        }
    }

    // 仅在实体外部补充到上下缘曲线的 2D 欧氏距离，消除倾斜圆台角点与花边处白边台阶，且不改变任何实体像素。
    var out_d = best_d;
    if best_d > 0.0 && abs(N.z) > 0.18 {
        let inv_vz = 1.0 / vz;
        let grad_f_rim = grad_f0 - (fz * inv_vz) * grad_v0;
        let grad_l_rim = grad_l0 - (lz * inv_vz) * grad_v0;
        let vm = v0 + vz * zm;
        var vt = select(1.0, 0.0, vm < 0.5);
        var zr = (vt - v0) * inv_vz;
        var qr = vec2f(f0 + fz * zr, l0 + lz * zr);
        let ang_r = atan2(qr.y, qr.x);
        let b_r = drape_bounds(vt, ang_r, max(r_top + vt * dr, 0.5), open, collar_close, pleats, scallop, apron_span);
        if vt > 0.5 && b_r.x < 0.999 {
            vt = b_r.x;
            zr = (vt - v0) * inv_vz;
            qr = vec2f(f0 + fz * zr, l0 + lz * zr);
        }
        let qrl = max(length(qr), 1e-4);
        let edr = qr / qrl;
        let gr = edr.x * grad_f_rim + edr.y * grad_l_rim;
        let rt = r_top + vt * dr;
        let d_curve = abs(qrl - rt) / max(length(gr), 0.25);
        let d_rim = max(sd_inter(d_curve, b_r.y), d_sil);
        out_d = min(out_d, max(d_rim, 0.001));
    }

    if !has_solid && best_d > aa * 2.0 {
        return DrapeHit(best_d, out_d, -1e4, vec3f(0.0), ds);
    }

    var col = d.color.rgb;
    let is_light = dot(d.color.rgb, vec3f(0.3, 0.59, 0.11)) > 0.72;
    if win_is_cap {
        col *= mix(0.90, 1.02, clamp(N.y + 0.7, 0.0, 1.0));
    } else {
        let rn0 = normalize(F * (win_q.x * invA) + L * win_q.y - N * (dr * win_rh / max(scale_v, 1.0)));
        let rn = select(rn0, -rn0, win_inner);
        let light = mix(select(0.82, 0.91, is_light), 1.03, clamp(rn.y + 0.65, 0.0, 1.0));
        if pleats > 0.0 {
            let pw = sin(win_ang * pleats);
            let pf = ramp(0.08, 0.85, win_v);
            col = col * (1.0 + pw * select(0.13, 0.06, is_light) * pf) + vec3f(max(pw, 0.0) * select(0.055, 0.02, is_light) * pf);
            col *= 1.0 - ramp(0.75, 1.0, -pw) * select(0.16, 0.09, is_light) * pf;
        }
        if collar_close > 0.0 && scallop > 0.0 && !win_inner && win_v > 0.16 && win_v < 0.84 {
            let gy = win_v * 3.0;
            let gx = (win_ang / 3.14159 + 1.0) * 6.0 + floor(gy) * 0.5;
            let cell = vec2f((fract(gx) - 0.5) * 1.45, fract(gy) - 0.5);
            let ax = abs(cell.x); let ay = abs(cell.y);
            let star = min(ax * 2.6 + ay * 0.75, ay * 2.6 + ax * 0.75) - scallop * 2.1;
            let sk = cover(star, aa / max(win_rh * 0.25, 1.0)) * ramp(0.0, 0.12, -win_dopen / max(win_rh, 1.0));
            col = mix(col, d.trim.rgb * 1.06, sk * 0.94);
        }
        let tw = d.trim.w;
        if tw > 0.0 {
            let edge_w = tw * scale_v;
            var trim_d = (win_vmax - win_v) * scale_v - edge_w;
            if open > 0.01 && !win_inner && win_v > collar_close * 0.88 {
                trim_d = min(trim_d, -win_dopen - edge_w * 0.48);
            } else if open < -0.01 && !win_inner {
                trim_d = min(trim_d, -win_dopen - edge_w * 0.42);
            }
            col *= mix(1.0, 0.78, cover(abs(trim_d) - 0.7, aa) * 0.55);
            col = mix(col, d.trim.rgb, cover(trim_d, aa));
        }
        let ct = d.style.z;
        if ct > 0.0 && !win_inner {
            let ca = cos(win_ang);
            let v_collar = collar_close * 0.86 * ramp(-0.05, 0.95, ca);
            col = mix(col, d.trim.rgb, cover(abs(win_v - v_collar) * scale_v - ct * scale_v * 0.42, aa) * ramp(0.05, 0.30, ca));
        }
        let cs = d.style.w;
        if cs > 0.0 && !win_inner && cos(win_ang) > 0.35 {
            let v_clasp = collar_close * 0.86;
            let cd = length(vec2f(win_ang * win_rh, (win_v - v_clasp) * scale_v));
            let cr = cs * 10.0;
            col = mix(col, d.trim.rgb * 0.55, cover(cd - (cr + 0.9), aa));
            col = mix(col, d.trim.rgb * 1.06, cover(cd - cr, aa));
            let hi = cover(length(vec2f(win_ang * win_rh + cr * 0.22, (win_v - v_clasp) * scale_v - cr * 0.22)) - cr * 0.36, aa);
            col = mix(col, vec3f(1.0, 0.98, 0.86), hi * 0.65);
        }
        col *= light * select(1.0, select(0.72, 0.88, is_light), win_inner);
    }
    col *= mix(1.0, select(0.82, 0.84, is_light), cover(-best_d - 1.1, aa));
    return DrapeHit(best_d, out_d, win_z, col, ds);
}

// 垂坠面自带解析抗锯齿，每像素只求值一次，避免在 4x 超采样中重复展开 eval_drape 拖慢编译与绘制。
fn eval_drapes(pos: vec2f) -> DrapeHit {
    let s = u.view.x; let aa = 1.3 / s;
    let p = vec2f(pos.x, u.view.y - pos.y) / s;
    var out = DrapeHit(1e3, 1e3, -1e4, vec3f(0.0), 1e3);
    for (var di = 0; di < i32(u.hood.extra.y); di++) {
        let hit = eval_drape(u.drapes[di], p, aa);
        out.sh = smin(out.sh, hit.sh, 6.0);
        out.dist = min(out.dist, hit.dist);
        out.rim_d = min(out.rim_d, hit.rim_d);
        if hit.dist < aa * 2.0 && hit.z > out.z {
            let dk = cover(hit.dist, aa);
            if out.z < -9e3 {
                out.col = hit.col;
                out.z = hit.z;
            } else if dk > 0.0 {
                out.col = mix(out.col, hit.col, dk);
                if hit.dist <= 0.0 { out.z = hit.z; }
            }
        }
    }
    return out;
}

fn shade(at: vec2f, drape: DrapeHit) -> vec4f {
    let s = u.view.x; let aa = 1.3 / s;
    let p = vec2f(at.x, u.view.y - at.y) / s;
    var D = 1e3; var S = 1e3; var contact = 1e3;
    var best = -1e4; var win = 0; var win_t = 0.0; var win_d = 1e3;
    var nearest = 1e3; var near_i = 0; var near_t = 0.0;
    var head_d = 1e3; var head_z = -1e4; var leg_d = 1e3; var leg_z = -1e4;
    var ear_a = 1e3; var ear_b = 1e3;
    var nrm = vec3f(0, 0, 1);
    let has_leaf = u.hood.extra.w > 0.5;
    let is_belly = i32(u.p1.x) == BELLY;
    var belly_body_d = 1e3; var belly_body_z = -1e4; var belly_body_nrm = vec3f(0, 0, 1);
    var belly_limb_d = 1e3; var belly_limb_i = -1;
    var belly_paddle_d = 1e3; var belly_paddle_col = vec3f(0.0);
    for (var i = 0; i < i32(u.view.z); i++) {
        let q = pr[i];
        let part = i32(q.info.x);
        if !CULL || length(p - (q.a.xy + q.b.xy) * 0.5) - q.color.w <= max(nearest + q.up.w, 2.0 + aa) + 0.01 {
            let is_leaf = has_leaf && part == CLOTH && q.info.w > 2.5 && q.info.w < 4.5;
            var d = cone(p, q.a.xy, q.b.xy, q.a.w, q.b.w);
            if is_leaf { d = leaf_ruffle(d, p, q); }
            D = smin(D, d, q.up.w);
            let ba = q.b.xy - q.a.xy;
            let t = clamp(dot(p - q.a.xy, ba) / max(dot(ba, ba), 1e-3), 0.0, 1.0);
            let r = mix(q.a.w, q.b.w, t); let z = mix(q.a.z, q.b.z, t);
            if d < nearest { nearest = d; near_i = i; near_t = t; }
            if d < 0 {
                let off = p - mix(q.a.xy, q.b.xy, t);
                let h = sqrt(max(r * r - dot(off, off), 0.0)) * select(1.0, 0.42, is_leaf);
                if z + h > best { best = z + h; win = i; win_t = t; win_d = d; nrm = vec3f(off, h) / r; }
                if is_belly && part == BODY {
                    belly_body_d = d;
                    belly_body_z = z + h;
                    belly_body_nrm = vec3f(off, h) / r;
                }
            } else if is_belly && part == BODY {
                belly_body_d = d;
            }
            if is_belly {
                if part >= FORELEG && part <= PAW && d < belly_limb_d {
                    belly_limb_d = d; belly_limb_i = i;
                }
                if part == CLOTH && q.info.w > 5.0 && d < belly_paddle_d {
                    belly_paddle_d = d; belly_paddle_col = q.color.rgb;
                }
            }
            if part == HEAD && d < head_d { head_d = d; head_z = z; }
            if (part == FORELOW || part == HINDLOW) && d > 0 && d < leg_d { leg_d = d; leg_z = z; }
            if part == EAR { if q.info.w > 0 { ear_a = min(ear_a, d); } else { ear_b = min(ear_b, d); } }
        }
        let g = vec2f(1, 2.1);
        let away = length((p - (q.sh.xy + q.sh.zw) * 0.5) * g) - length((q.sh.zw - q.sh.xy) * g) * 0.5
            - max(q.a.w, q.b.w) * 0.85;
        if CULL && away > max(S + 6.0, select(0.0, 8.0, part == PAW)) + 0.01 { continue; }
        let ds = cone(p * g, q.sh.xy * g, q.sh.zw * g, q.a.w * 0.85, q.b.w * 0.85);
        S = smin(S, ds, 6.0);
        if part == PAW { contact = min(contact, ds); }
    }
    let in_fillet = best < -9e3;
    if in_fillet { win = near_i; win_t = near_t; win_d = nearest; }
    let w = pr[win];
    var part = i32(w.info.x);
    if in_fillet && D < 0.0 && u.head_f.w > 0.01 && part == TRIM { part = HEAD; }
    let T = mix(w.info.y, w.info.z, win_t);
    var eff_nrm = nrm;
    if is_belly && in_fillet {
        let off_w = p - mix(w.a.xy, w.b.xy, win_t);
        let ol = length(off_w);
        eff_nrm = select(nrm, vec3f(off_w / max(ol, 1e-3), 0.0), ol > 1e-3);
    }
    let dorsal = dot(eff_nrm, w.up.xyz);
    let F = u.head_f.xyz; let radius = u.head_c.w;
    let hq = (p - u.head_c.xy) / radius; let hh = 1 - dot(hq, hq);
    let hv = vec3f(hq, sqrt(max(hh, 0.0)));
    let f = dot(hv, F); let l = dot(hv, u.head_l.xyz); let up = dot(hv, u.head_u.xyz);
    let is_head = part == HEAD || part == MUZZLE;

    var col = u.fur.rgb;
    var belly_m = 0.0;
    if part == CLOTH {
        col = w.color.rgb * mix(0.86, 1.0, clamp(nrm.y + 0.7, 0.0, 1.0));
        if has_leaf && w.info.w > 2.5 && w.info.w < 4.5 {
            // 通用波浪阔叶着色：宽大白帮（u.fur2）由叶基向上自然收窄，仅在上缘与外缘转为嫩黄绿到鲜叶绿（w.color），
            // 并沿起伏叶边画一层清脆叠层轮廓，使多层叶片互相分明且白帮不与浅色毛混成一片。
            let ba = w.b.xy - w.a.xy;
            let l = length(ba);
            let ax = leaf_axis(w);
            let perp = vec2f(-ax.y, ax.x);
            let ra = max(w.a.w, 1.0);
            let rb = max(w.b.w, 1.0);
            let along = dot(p - w.a.xy, ax);
            let v_raw = clamp((along + ra * 0.35) / max(l + rb + ra * 0.35, 1.0), 0.0, 1.0);
            let v = clamp(v_raw + w.info.y * 0.55, 0.0, 1.0);
            let t_proj = clamp(along / max(l, 1e-3), 0.0, 1.0);
            let r_here = mix(ra, rb, t_proj);
            let d_perp = abs(dot(p - w.a.xy, perp)) / max(r_here, 1.0);

            let rel = p - w.b.xy;
            let ang = atan2(dot(rel, perp), dot(rel, ax));
            let wave = 0.68 * cos(ang * 6.0) + 0.32 * cos(ang * 2.0);
            let upper = ramp(-0.42, 0.25, dot(rel, ax) / rb);

            // 宽大白帮：下半叶宽阔饱满，向上柔缓收窄，在上缘波浪绿边前自然融入嫩黄绿。
            let stalk_half_w = mix(0.84, 0.26, ramp(0.14, 0.74, v)) * ramp(0.84, 0.56, v);
            let stalk_edge = stalk_half_w + 0.05 * wave * upper;
            let is_stalk = 1.0 - ramp(stalk_edge - 0.16, stalk_edge + 0.14, d_perp);
            let top_green = ramp(0.56, 0.78, v);
            let stalk_mask = is_stalk * (1.0 - top_green * 0.92);

            // 三阶大白菜配色：清脆奶白叶帮 -> 嫩黄绿过渡 -> 鲜嫩绿叶缘。
            let stalk_c = mix(u.fur2.rgb, mix(u.fur2.rgb, w.color.rgb, 0.18), ramp(0.32, 0.96, d_perp));
            let mid_c = clamp(mix(u.fur2.rgb, w.color.rgb, 0.45) + vec3f(0.06, 0.07, -0.04), vec3f(0.0), vec3f(1.0));
            let outer_green = ramp(0.36, 0.85, max(d_perp * ramp(0.14, 0.54, v), top_green));
            let blade_c = mix(mid_c, w.color.rgb, outer_green);
            var leaf_c = mix(blade_c, stalk_c, stalk_mask);

            // 与起伏叶边同步的柔褶明暗：波峰略亮，波谷略深。
            let crease = (0.5 - 0.5 * wave) * upper * (1.0 - stalk_mask * 0.70);
            leaf_c *= mix(1.04, 0.87, crease);

            // 叠层叶边轮廓：在叶片上中段与外缘压出清脆细边，叶基根部柔化融入整体白帮。
            let contour_w = max(1.30, aa * 1.15);
            let rim_line = ramp(-contour_w, -contour_w * 0.12, win_d);
            let rim_col = mix(w.color.rgb * 0.68, mix(u.fur2.rgb, w.color.rgb, 0.38) * 0.86, stalk_mask);
            let rim_k = mix(0.32, 0.78, ramp(0.08, 0.34, v));
            leaf_c = mix(leaf_c, rim_col, rim_line * rim_k);

            let lit = mix(0.90, 1.03, clamp(nrm.y * 0.65 + 0.62, 0.0, 1.0));
            col = clamp(leaf_c * lit, vec3f(0.0), vec3f(1.0));
        }
        if w.info.w > 5.0 {
            let ba = w.b.xy - w.a.xy;
            let len = max(length(ba), 1e-3);
            let d_perp = abs(dot(p - w.a.xy, vec2f(-ba.y, ba.x) / len)) / max(mix(w.a.w, w.b.w, win_t), 1.0);
            let lat = w.info.w - 10.0;
            let band = 1.0 - ramp(0.08, 0.22, stripes(T * 4.5 - 0.18 * lat * lat));
            let rib = ramp(0.58, 0.88, d_perp);
            let mask = ramp(0.15, 0.55, abs(dorsal)) * ramp(0.06, 0.18, T) * ramp(0.96, 0.82, T);
            col = mix(col, col * 1.28 + vec3f(0.06), max(band, rib * 0.85) * 0.72 * mask);
        }
    } else if part == TRIM {
        col = w.color.rgb * mix(0.9, 1.0, clamp(nrm.y + 0.8, 0.0, 1.0));
    } else {
        let m = marking(part, w.info.w, T, dorsal, vec3f(l, up, f), part == HEAD && hh > 0);
        if is_belly {
            belly_m = m;
        }
        let is_duckling = i32(u.p1.x) == FEATHER && u.p3.z > 0.5;
        let m_eff = select(m, m * select(1.0, 0.15, part == TAIL), is_duckling);
        col = mix(col, u.fur2.rgb, m_eff);
        if is_duckling {
            let d_body = ramp(0.28, 0.74, dorsal) * 0.55;
            let d_neck = ramp(0.28, 0.74, dorsal) * 0.52;
            let d_tail = (0.74 - 0.18 * T) * 0.72;
            let d_wing = ramp(0.46, 0.94, T) * 0.48;
            let cap = ramp(0.12, 0.36, up - 0.48 * f) * (1.0 - ramp(0.32, 0.58, abs(l)));
            let d_head = select(0.0, cap * 0.46, hh > 0);
            let d2 = select(0.0, d_body, part == BODY)
                + select(0.0, d_neck, part == NECK)
                + select(0.0, d_tail, part == TAIL)
                + select(0.0, d_wing, part == FORELOW)
                + select(0.0, d_head, part == HEAD);
            col = mix(col, u.muzzle.rgb, d2 * u.muzzle.w);
        }
        if part == PAW { col = mix(col, u.socks.rgb, u.socks.w); }
        if is_belly {
            if in_fillet && part == BODY {
                // 肚皮与腿脚/桨尾在 smin 过渡区的紧贴接缝处平滑混合目标部件色，既不把开放肚皮染脏，也不留尖刺碎色。
                if belly_limb_i >= 0 && belly_limb_d - nearest < 1.2 {
                    let lpart = i32(pr[belly_limb_i].info.x);
                    let lcol = select(u.fur.rgb, mix(u.fur.rgb, u.socks.rgb, u.socks.w), lpart == PAW);
                    let k = ramp(1.1, 0.0, belly_limb_d - nearest) * 0.5;
                    col = mix(col, lcol, k);
                }
                if belly_paddle_d - nearest < 1.8 {
                    let pk = ramp(1.8, 0.0, belly_paddle_d - nearest);
                    col = mix(col, belly_paddle_col * mix(0.86, 1.0, clamp(nrm.y + 0.7, 0.0, 1.0)), pk);
                }
            } else if in_fillet && part >= FORELEG && part <= PAW && belly_body_d - nearest < 1.2 {
                let off_b = p - mix(pr[0].a.xy, pr[0].b.xy, 0.5);
                let bl = length(off_b);
                let bn = select(vec3f(0.0, -1.0, 0.0), vec3f(off_b / max(bl, 1e-3), 0.0), bl > 1e-3);
                let bm = ramp(0.18, 0.44, -dot(bn, pr[0].up.xyz));
                let k = ramp(1.1, 0.0, belly_body_d - nearest) * 0.5;
                col = mix(col, mix(u.fur.rgb, u.fur2.rgb, bm), k);
                belly_m = max(belly_m, k * bm);
            } else if !in_fillet && part >= FORELEG && part <= PAW && belly_body_d < 0.0 {
                // 睡姿/坐姿下浅腹与四肢的贴近交界处按深度差平滑过渡，消除埋入浅腹中的短腿碎块与锯齿接缝。
                let bm = ramp(0.18, 0.44, -dot(belly_body_nrm, pr[0].up.xyz));
                let deep_in = ramp(-0.2, -1.2, belly_body_d);
                let buried = deep_in * ramp(3.4, 0.9, best - belly_body_z) * bm;
                col = mix(col, mix(u.fur.rgb, u.fur2.rgb, bm), buried);
                belly_m = max(belly_m, buried * bm);
            }
        }
        if part == MUZZLE { col = mix(col, u.muzzle.rgb, u.muzzle.w); }
        if part == EAR {
            let d = select(ear_b, ear_a, w.info.w > 0);
            let low = max(u.p3.y, ramp(0.12, 0.5, T));
            let k = select(cover(d + 2.9, aa * 2) * ramp(0.15, 0.4, F.z) * low, 1.0, u.p3.w > 0.5 && u.p1.x >= 8.0);
            col = mix(col, u.inner.rgb, k * u.inner.w);
        }
        if (part == BODY || part == HINDLEG) && u.butt.w > 0.0 {
            let b = pr[0]; let bq = (p - b.a.xy) / b.a.w; let bh = 1.0 - dot(bq, bq);
            let bv = vec3f(bq, sqrt(max(bh, 0.0)));
            let q = abs(vec2f(dot(bv, u.butt_d1.xyz), dot(bv, u.butt_d2.xyz)));
            let inv = 1.0 / (s * b.a.w); let arm = max(u.butt.w, 3.6 * inv);
            let dx = length(vec2f(max(max(q.x, q.y) - arm, 0.0), min(q.x, q.y))) - max(arm * 0.17, 0.48 * inv);
            let lum = dot(col, vec3f(0.3, 0.59, 0.11));
            let mark = select(col * mix(0.55, 0.36, ramp(0.65, 0.92, lum)), col + (vec3f(1.0) - col) * 0.34, lum < 0.25);
            col = mix(col, mark, cover(dx, 0.8 * inv) * ramp(0.45, 0.65, dot(bv, u.butt.xyz)) * select(0.0, 1.0, bh > 0.0));
        }
        if part == HEAD && u.hood.color.w > 0.0 {
            col = apply_hood(col, hv, nrm, aa);
        }
        if part < PAW && part != HEAD {
            let bone = w.b.xyz - w.a.xyz; let len = max(length(bone), 1e-3);
            var z_pos = select(best, mix(w.a.z, w.b.z, win_t), best < -9e3 && u.head_u.w > 0.5);
            var cloth_light = nrm.y;
            var cloth_grad = 1.0;
            let has_coat = u.coat[0].color.w > 0.0 || u.coat[1].color.w > 0.0;
            if part == BODY && u.head_u.w > 0.5 && (u.paint[part].color.w > 0.0 || u.paint[part + 7].color.w > 0.0 || has_coat) {
                let ba = w.b.xy - w.a.xy;
                let da = p - w.a.xy; let db = p - w.b.xy;
                let ra = w.a.w; let rb = w.b.w; let dr = rb - ra; let dz = w.b.z - w.a.z;
                let q0 = ra * ra - dot(da, da);
                let q1 = ra * dr + dot(da, ba);
                let q2 = dr * dr - dot(ba, ba);
                let denom = q2 - dz * dz;
                let num = dz * dz * (q2 * q0 - q1 * q1);
                var ts = clamp(dot(da, ba) / max(dot(ba, ba), 1e-3), 0.0, 1.0);
                if abs(q2) > 1e-4 && abs(denom) > 1e-4 && num / denom >= 0.0 {
                    let u_s = select(1.0, -1.0, dz >= 0.0) * sqrt(num / denom);
                    ts = clamp((u_s - q1) / q2, 0.0, 1.0);
                } else if abs(q2) <= 1e-4 && abs(dz) > 1e-4 && abs(q1) > 1e-4 {
                    ts = clamp(((q1 / dz) * (q1 / dz) - q0) / (2.0 * q1), 0.0, 1.0);
                }
                let c_s = mix(w.a.xy, w.b.xy, ts);
                let r_s = mix(ra, rb, ts);
                let ds = p - c_s;
                let hs2 = r_s * r_s - dot(ds, ds);
                let zs = select(-1e4, mix(w.a.z, w.b.z, ts) + sqrt(max(hs2, 0.0)), hs2 > 0.0);
                let za = select(-1e4, w.a.z + sqrt(max(q0, 0.0)), q0 > 0.0);
                let hb2 = rb * rb - dot(db, db);
                let zb = select(-1e4, w.b.z + sqrt(max(hb2, 0.0)), hb2 > 0.0);
                var z_true = zs;
                var off_w = ds; var r_w = r_s; var h2_w = hs2;
                if za > z_true { z_true = za; off_w = da; r_w = ra; h2_w = q0; }
                if zb > z_true { z_true = zb; off_w = db; r_w = rb; h2_w = hb2; }
                if z_true > -9e3 {
                    z_pos = z_true;
                    let inv_r = 1.0 / max(r_w, 1e-3);
                    cloth_light = off_w.y * inv_r;
                    let nx = off_w.x * inv_r; let ny = cloth_light; let nz = sqrt(max(h2_w, 0.0)) * inv_r;
                    let ub = bone / len;
                    cloth_grad = length(vec2f(ub.x * nz - ub.z * nx, ub.y * nz - ub.z * ny)) / max(nz, 0.04);
                } else {
                    cloth_grad = 10.0;
                }
            }
            let along = dot(vec3f(p, z_pos) - w.a.xyz, bone) / len;
            col = wear(u.paint[part], col, along, len, cloth_light, aa, cloth_grad);
            if has_coat {
                let surf_z = select(z_pos, select(best, mix(w.a.z, w.b.z, win_t), best < -9e3), part != BODY || u.head_u.w <= 0.5);
                col = apply_coats(col, part, vec3f(p, surf_z), nrm, w, aa);
            }
            col = wear(u.paint[part + 7], col, along, len, cloth_light, aa, cloth_grad);
        }
    }

    let ground_tint = mix(vec3f(0.945, 0.925, 0.90), vec3f(1), ramp(-3.0, -0.6, (p.y - u.head_c.y) / radius));
    col *= ground_tint;

    let duck_neck = i32(u.p1.x) == FEATHER && u.p3.z > 0.5 && part == NECK;
    if !is_head && !duck_neck && part != EAR && part < CLOTH && head_z > best && head_d > 0 {
        let side = dot(normalize(p - u.head_c.xy), normalize(vec2f(-F.x, -0.45)));
        let k = cover(abs(head_d - 0.5) - 0.3, aa) * 0.85 * ramp(0.12, 0.4, F.z) * ramp(-0.35, 0.75, side);
        col = mix(col, u.line.rgb, k);
    }
    if part < EAR && !is_head && !duck_neck && leg_z + 2 > best && leg_d < 2 {
        if !is_belly || !in_fillet {
            let line_col = select(u.line.rgb, mix(u.line.rgb, col * 0.86, belly_m), is_belly);
            let line_k = select(0.55, mix(0.55, 0.22, belly_m), is_belly);
            col = mix(col, line_col, cover(abs(leg_d - 0.4) - 0.25, aa) * line_k);
        }
    }

    if is_head && hh > 0.08 * u.head_u.w && (f > 0 || u.head_f.w > 0.01) { col = draw_face(col, l, up, f, hv, hq, aa); }
    if u.nose.w > 0 && is_head && F.z > -0.25 {
        let c = u.head_c.xy + (F.xy * u.nose.w - u.head_u.xy * u.p4.z) * radius;
        let size = vec2f(u.p4.x * max(0.55, abs(F.z)), u.p4.y);
        col = mix(col, u.nose.rgb, cover((length((p - c) / radius / size) - 1) * size.y, aa / radius));
    }

    var D_rim = D;
    if u.hood.extra.y > 0.0 {
        S = smin(S, drape.sh, 6.0);
        D = min(D, drape.dist);
        D_rim = min(D_rim, drape.rim_d);
        if drape.z > best {
            let dk = cover(drape.dist, aa);
            if best < -9e3 {
                col = drape.col * ground_tint;
                if drape.dist <= 0.0 { best = drape.z; }
            } else if dk > 0.0 {
                col = mix(col, drape.col * ground_tint, dk);
                if drape.dist <= 0.0 { best = drape.z; }
            }
        }
    }

    let edge = u.p1.y;
    let inside = cover(D, aa); let rim = select(0.0, cover(D_rim - edge, aa), edge > 0.0);
    let shadow = u.p3.x * (0.85 * ramp(9.0, -12.0, S) + 0.75 * ramp(8.0, -5.0, contact));
    let halo = 0.10 * ramp(edge + 3.5, edge, D_rim);
    var c = vec4f(0, 0, 0, max(shadow, halo));
    c = c * (1 - rim) + vec4f(u.outline.rgb, 1) * rim;
    return c * (1 - inside) + vec4f(col, 1) * inside;
}

@fragment fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let drape = eval_drapes(pos.xy);
    let c = shade(pos.xy, drape); let e = fwidth(c.rgb);
    if max(e.x, max(e.y, e.z)) < 0.06 { return c; }
    var sum = vec4f(0);
    // 运行时 uniform 次数 + 无数组 select，既阻止 FXC 展开 4 份 shade，也不生成栈上索引数组。
    let n = i32(u.hood.extra.z);
    for (var i = 0; i < n; i++) {
        let ox = select(select(-0.125, 0.375, i == 1), select(-0.375, 0.125, i == 3), i >= 2);
        let oy = select(select(-0.375, -0.125, i == 1), select(0.125, 0.375, i == 3), i >= 2);
        sum += shade(pos.xy + vec2f(ox, oy), drape);
    }
    return sum * 0.25;
}
