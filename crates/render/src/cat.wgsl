// 画四足角色：每个像素算出到各段圆头骨头的距离，再上色。移植自上游的 cat.hlsl。
// 这里没有物种判断，不同动物的差别都来自 U 里的参数。

struct Prim { a: vec4f, b: vec4f, sh: vec4f, up: vec4f, info: vec4f, color: vec4f }
struct Paint { color: vec4f, stripe: vec4f, range: vec4f }
struct HoodPaint { color: vec4f, trim: vec4f, open: vec4f, extra: vec4f }
struct CoatPaint { color: vec4f, trim: vec4f, range: vec4f }
struct Drape {
    top: vec4f, bot: vec4f, fwd: vec4f, left: vec4f,
    color: vec4f, trim: vec4f, style: vec4f, sh: vec4f,
}
// 布局与 cat-core 的 Uniforms 一致，字段含义见那里。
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

// 跳过离得远、不影响这个像素的骨头。测试里关掉它来核对画面。
override CULL: bool = true;
// 未穿新形状服装（头套、连续上衣、垂坠裙/披风）时关闭，避免给旧服装增加着色器寄存器压力。
override EXTRAS: bool = true;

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
            if part == MUZZLE { m = 0.30; }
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
    } else if u.p4.w > 0.5 { // 微笑嘴角：转到侧面时平滑淡出，避免边缘碎成黑点
        let sg = vec2f(abs(l) - 0.125, up + 0.43);
        let arc = max(abs(length(sg) - 0.13) - 0.022, sg.y - 0.03);
        let show = ramp(0.30, 0.60, u.head_f.z) * step(abs(l), 0.28);
        col = mix(col, u.nose.rgb, cover(arc, fa * 1.15) * show);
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

// 给头部整片上头套色，按头部单位方向 (head_f, head_l, head_u) 留出圆滑脸部开口（宽脸无折角）。
fn apply_hood(base: vec3f, p: vec2f, surf_z: f32, nrm: vec3f, aa: f32) -> vec3f {
    let radius = u.head_c.w;
    let raw = vec3f(p, surf_z) - u.head_c.xyz;
    let dir = raw / max(length(raw), 1e-3);
    let hl = dot(dir, u.head_l.xyz);
    let hu = dot(dir, u.head_u.xyz);
    let hf = dot(dir, u.head_f.xyz);
    let fe = (vec2f(hl, hu) - u.hood.open.xy) / u.hood.open.zw;
    let face_d = (length(fe) - 1.0) * min(u.hood.open.z, u.hood.open.w);
    let front_d = u.hood.extra.x - hf;
    let hood_d = max(face_d, front_d); // > 0 为头套，< 0 为露脸
    let ha = aa / radius;
    let hk = cover(-hood_d, ha);
    var hcol = u.hood.color.rgb;
    if u.hood.trim.w > 0.0 {
        hcol = mix(hcol, u.hood.trim.rgb, cover(hood_d - u.hood.trim.w, ha));
    }
    hcol *= mix(0.86, 1.0, clamp(nrm.y + 0.7, 0.0, 1.0));
    hcol *= mix(1.0, 0.78, cover(hood_d - 0.055, ha));
    return mix(base, hcol, hk);
}

// 按连续躯干脊柱空间给上衣或围裙上色，让躯干、肩、腿共享连续衣边。
fn apply_coat(c: CoatPaint, base: vec3f, part: i32, sp: vec3f, nrm: vec3f, w: Prim, aa: f32) -> vec3f {
    if c.color.w < 0.5 { return base; }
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
    var d = 99.0;
    if c.color.w < 1.5 {
        // 连续上衣：有袖款（to >= 1.4）全姿势完整覆盖上臂/肩部与下胸颈口，无袖马甲款（to < 1.4）只染躯干与大腿，
        // 留出上臂给对比色衬衫袖，避免肩部三角交错；同时距头中心留足安全距，绝不产生下巴前碎块。
        if part == FORELEG && c.range.y >= 1.4 {
            d = -99.0;
        } else if part == NECK && c.range.y >= 1.4 {
            let nb = w.b.xyz - w.a.xyz;
            let nl = max(length(nb), 1e-3);
            let na = dot(sp - w.a.xyz, nb) / nl;
            let from_head = length(sp - u.head_c.xyz) - (u.head_c.w + 2.2);
            d = max(na - 0.42 * nl, -from_head);
        } else if part == BODY || part == HINDLEG {
            let dx = max((c.range.x - s_along) * b_len, (s_along - c.range.y) * b_len);
            let du = max((c.range.z - s_up) * r_ref, (s_up - c.range.w) * r_ref);
            d = max(dx, du);
        }
    } else {
        // 围裙模式：前胸片 + 下胸连接 + 双肩带 + 360°腰带
        if part == BODY || part == NECK || part == FORELEG || part == HINDLEG {
            let w0 = c.range.x;
            let w1 = c.range.y;
            let bib_lo = c.range.z;
            let bib_hi = c.range.w;
            var d_waist = 99.0;
            if part != NECK {
                d_waist = max((w0 - s_along) * b_len, (s_along - w1) * b_len);
            }
            let d_bib = max(
                max((0.72 - s_along) * b_len, (abs(s_left) - 0.64) * r_ref),
                max((s_up - bib_hi) * r_ref, (bib_lo - s_up) * r_ref)
            );
            var d_bridge = 99.0;
            if part != NECK {
                d_bridge = max(
                    max((w0 - s_along) * b_len, (abs(s_left) - 0.62) * r_ref),
                    (s_up - 0.10) * r_ref
                );
            }
            let u_t = clamp((s_along - w1) / max(1.05 - w1, 0.2), 0.0, 1.0);
            let l_mid = mix(0.38, 0.50, u_t);
            let strap_x = max((w0 - s_along) * b_len, (s_along - 1.38) * b_len);
            let strap_l = (abs(abs(s_left) - l_mid) - 0.16) * r_ref;
            let strap_u = max((-0.05 - s_up) * r_ref, select(-99.0, (s_up - 0.68) * r_ref, part == NECK));
            let d_strap = max(max(strap_x, strap_l), strap_u);
            d = min(min(d_waist, d_bib), min(d_bridge, d_strap));
        }
    }
    var col = c.color.rgb;
    if c.trim.w > 0.0 {
        col = mix(col, c.trim.rgb, cover(-d - c.trim.w, aa));
    }
    let lum = dot(col, vec3f(0.3, 0.59, 0.11));
    col *= mix(select(0.86, 0.92, lum > 0.7), 1.0, clamp(nrm.y + 0.7, 0.0, 1.0));
    col *= mix(1.0, select(0.78, 0.80, lum > 0.7), cover(-d - 1.1, aa));
    return mix(base, col, cover(d, aa));
}

fn sd_inter(a: f32, b: f32) -> f32 {
    return length(max(vec2f(a, b), vec2f(0.0))) + min(max(a, b), 0.0);
}

struct DrapeHit {
    dist: f32,
    z: f32,
    col: vec3f,
    sh: f32,
}

// 解析 3D 斜椭圆柱/圆台垂坠面：支持百褶花边裙摆、颈部连扣大披风、半围裙。
fn eval_drape(d: Drape, p: vec2f, aa: f32) -> DrapeHit {
    let r_top = d.top.w;
    let r_bot = d.bot.w;
    let aspect = max(d.fwd.w, 0.5);
    let sh_a = max(aspect, 1.0);
    let g = vec2f(1.0, 2.1);
    let ds = cone(p * g, d.sh.xy * g, d.sh.zw * g, r_top * 0.85, r_bot * 0.85);
    if cone(p, d.top.xy, d.bot.xy, r_top * sh_a, r_bot * sh_a) > 16.0 {
        return DrapeHit(1e3, -1e4, vec3f(0.0), ds);
    }
    let top = d.top.xyz;
    let bot = d.bot.xyz;
    let F = normalize(d.fwd.xyz);
    let L = normalize(d.left.xyz);
    let N = normalize(cross(F, L));
    let axis = bot - top;
    let H = dot(axis, N);
    if abs(H) < 0.5 {
        return DrapeHit(1e3, -1e4, vec3f(0.0), ds);
    }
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
    let open = d.left.w;
    let pleats = d.color.w;
    let scallop = d.style.x;
    let collar_close = d.style.y;
    let apron_span = clamp(mix(3.14159, 0.35, -open), 0.35, 3.14159);

    var best_d = 1e3;
    var has_solid = false;
    var best_fringe_d = 1e3;
    var win_z = -1e4;
    var win_is_cap = false;
    var win_inner = false;
    var win_v = 0.0;
    var win_ang = 0.0;
    var win_q = vec2f(0.0);
    var win_rh = r_top;
    var win_vmax = 1.0;
    var win_dopen = -99.0;

    if disc >= 0.0 {
        var n_roots = 0;
        var roots = vec2f(-1e4, -1e4);
        var d_sil = 1e3;
        if abs(c2) > 1e-4 {
            let sd = sqrt(disc);
            let inv2 = 0.5 / c2;
            let za = (-c1 + sd) * inv2;
            let zb = (-c1 - sd) * inv2;
            roots = vec2f(max(za, zb), min(za, zb));
            n_roots = 2;
            let zm = 0.5 * (za + zb);
            let d_raw = length(vec2f(f0 + fz * zm, l0 + lz * zm)) - (r0 + rz * zm);
            d_sil = select(-abs(d_raw), d_raw, c2 > 0.0);
        } else if abs(c1) > 1e-4 {
            roots.x = -c0 / c1;
            n_roots = 1;
            d_sil = -2.0;
        }
        for (var k = 0; k < n_roots; k++) {
            let zh = select(roots.y, roots.x, k == 0);
            let v = v0 + vz * zh;
            let qf = f0 + fz * zh;
            let ql = l0 + lz * zh;
            let ang = atan2(ql, qf);
            let abs_a = abs(ang);
            let rh = max(r0 + rz * zh, 0.5);
            var v_max = select(
                1.0,
                1.0 - scallop * (0.5 - 0.5 * abs(sin(ang * pleats * 0.5))),
                scallop > 0.0 && pleats > 0.0 && collar_close <= 0.0
            );
            var d_open = -99.0;
            if open > 0.01 {
                let kk = clamp((v - collar_close) / max(1.0 - collar_close, 0.05), 0.0, 1.0);
                let open_ang = open * 2.2 * pow(kk, 0.65);
                d_open = select(-99.0, (open_ang - abs_a) * rh, v > collar_close);
            } else if open < -0.01 {
                // 圆弧半围裙：前片自然下垂，向两侧圆润收高接入腰带，背面不拖细条
                let u_a = clamp(abs_a / apron_span, 0.0, 1.0);
                let arch = sqrt(max(1.0 - u_a * u_a * 0.92, 0.0));
                v_max = v_max * arch;
                d_open = (abs_a - apron_span) * rh;
            }
            let dv = max(-v, v - v_max) * scale_v;
            let d_surf = sd_inter(sd_inter(d_sil, dv), d_open);
            best_d = min(best_d, d_surf);
            let solid = d_surf <= 0.0;
            if (solid && (!has_solid || zh > win_z)) || (!has_solid && d_surf < best_fringe_d) {
                if solid { has_solid = true; } else { best_fringe_d = d_surf; }
                win_z = zh;
                win_is_cap = false;
                win_inner = k == 1;
                win_v = v;
                win_ang = ang;
                win_q = vec2f(qf, ql);
                win_rh = rh;
                win_vmax = v_max;
                win_dopen = d_open;
            }
        }
    } else if c2 > 1e-4 {
        var zc = -c1 / (2.0 * c2);
        let vc = v0 + vz * zc;
        let vcl = clamp(vc, 0.0, 1.0);
        if abs(vz) > 1e-4 && (vc < 0.0 || vc > 1.0) {
            zc = (vcl - v0) / vz;
        }
        let qf = f0 + fz * zc;
        let ql = l0 + lz * zc;
        let qlen = max(length(vec2f(qf, ql)), 1e-4);
        let ang = atan2(ql, qf);
        let abs_a = abs(ang);
        let rh = max(r0 + rz * zc, 0.5);
        let rad_d = qlen - rh;
        var v_max = select(
            1.0,
            1.0 - scallop * (0.5 - 0.5 * abs(sin(ang * pleats * 0.5))),
            scallop > 0.0 && pleats > 0.0 && collar_close <= 0.0
        );
        var d_open = -99.0;
        if open > 0.01 {
            let kk = clamp((vcl - collar_close) / max(1.0 - collar_close, 0.05), 0.0, 1.0);
            let open_ang = open * 2.2 * pow(kk, 0.65);
            d_open = select(-99.0, (open_ang - abs_a) * rh, vcl > collar_close);
        } else if open < -0.01 {
            let u_a = clamp(abs_a / apron_span, 0.0, 1.0);
            v_max = v_max * sqrt(max(1.0 - u_a * u_a * 0.92, 0.0));
            d_open = (abs_a - apron_span) * rh;
        }
        let dv = max(-vc, vc - v_max) * scale_v;
        best_d = sd_inter(sd_inter(rad_d, dv), d_open);
    }

    // 披风顶盖：无缝包覆肩背到臀部上方，避免从俯视角度看到空心管或背部破洞。
    if collar_close > 0.0 && abs(vz) > 1e-4 && N.z > 0.0 {
        let zc = -v0 / vz;
        let qfc = f0 + fz * zc;
        let qlc = l0 + lz * zc;
        let d_cap = length(vec2f(qfc, qlc)) - r_top;
        best_d = min(best_d, d_cap);
        let solid = d_cap <= 0.0;
        if (solid && (!has_solid || zc > win_z)) || (!has_solid && d_cap < best_fringe_d) {
            if solid { has_solid = true; } else { best_fringe_d = d_cap; }
            win_z = zc;
            win_is_cap = true;
            win_inner = false;
            win_v = 0.0;
            win_ang = atan2(qlc, qfc);
            win_q = vec2f(qfc, qlc);
            win_rh = r_top;
            win_vmax = 1.0;
            win_dopen = -99.0;
        }
    }

    if !has_solid && best_d > aa * 2.0 {
        return DrapeHit(best_d, -1e4, vec3f(0.0), ds);
    }

    var col = d.color.rgb;
    let base_lum = dot(d.color.rgb, vec3f(0.3, 0.59, 0.11));
    let is_light = base_lum > 0.72;
    if win_is_cap {
        col *= mix(0.90, 1.02, clamp(N.y + 0.7, 0.0, 1.0));
    } else {
        let rn0 = normalize(F * (win_q.x * invA) + L * win_q.y - N * (dr * win_rh / max(abs(H), 1.0)));
        let rn = select(rn0, -rn0, win_inner);
        let light = mix(select(0.82, 0.91, is_light), 1.03, clamp(rn.y + 0.65, 0.0, 1.0));
        if pleats > 0.0 {
            let pw = sin(win_ang * pleats);
            let pf = ramp(0.08, 0.85, win_v);
            let amp = select(0.13, 0.06, is_light);
            let val_dark = select(0.16, 0.09, is_light);
            col = col * (1.0 + pw * amp * pf) + vec3f(max(pw, 0.0) * select(0.055, 0.02, is_light) * pf);
            col *= 1.0 - ramp(0.75, 1.0, -pw) * val_dark * pf;
        }
        // 星星斗篷纹样（披风启用 scallop > 0 时在外表面绘制对称四芒星，不占形状配额）
        if collar_close > 0.0 && scallop > 0.0 && !win_inner && win_v > 0.16 && win_v < 0.84 {
            let gy = win_v * 3.0;
            let row = floor(gy);
            let gx = (win_ang / 3.14159 + 1.0) * 6.0 + row * 0.5;
            let cell = vec2f((fract(gx) - 0.5) * 1.45, fract(gy) - 0.5);
            let ax = abs(cell.x);
            let ay = abs(cell.y);
            let star = min(ax * 2.6 + ay * 0.75, ay * 2.6 + ax * 0.75) - scallop * 2.1;
            let sk = cover(star, aa / max(win_rh * 0.25, 1.0)) * ramp(0.0, 0.12, -win_dopen / max(win_rh, 1.0));
            col = mix(col, d.trim.rgb * 1.06, sk * 0.94);
        }
        let tw = d.trim.w;
        if tw > 0.0 {
            let from_bot = (win_vmax - win_v) * scale_v;
            let edge_w = tw * scale_v;
            var trim_d = from_bot - edge_w;
            if open > 0.01 && !win_inner && win_v > collar_close * 0.88 {
                trim_d = min(trim_d, -win_dopen - edge_w * 0.48);
            } else if open < -0.01 && !win_inner {
                trim_d = min(trim_d, -win_dopen - edge_w * 0.42);
            }
            let tk = cover(trim_d, aa);
            col *= mix(1.0, 0.78, cover(abs(trim_d) - 0.7, aa) * 0.55);
            col = mix(col, d.trim.rgb, tk);
        }
        let ct = d.style.z;
        if ct > 0.0 && !win_inner {
            // 领口金边沿颈前向下弧形汇入扣子，不在背后画横圈
            let ca = cos(win_ang);
            let v_collar = collar_close * 0.86 * ramp(-0.05, 0.95, ca);
            let c_band = abs(win_v - v_collar) * scale_v - ct * scale_v * 0.42;
            let c_mask = ramp(0.05, 0.30, ca);
            col = mix(col, d.trim.rgb, cover(c_band, aa) * c_mask);
        }
        let cs = d.style.w;
        if cs > 0.0 && !win_inner && cos(win_ang) > 0.35 {
            let v_clasp = collar_close * 0.86;
            let cd = length(vec2f(win_ang * win_rh, (win_v - v_clasp) * scale_v));
            let cr = cs * 10.0;
            let rim_k = cover(cd - (cr + 0.9), aa);
            let gem_k = cover(cd - cr, aa);
            let hi_k = cover(
                length(vec2f(win_ang * win_rh + cr * 0.22, (win_v - v_clasp) * scale_v - cr * 0.22)) - cr * 0.36,
                aa
            );
            col = mix(col, d.trim.rgb * 0.55, rim_k);
            col = mix(col, d.trim.rgb * 1.06, gem_k);
            col = mix(col, vec3f(1.0, 0.98, 0.86), hi_k * 0.65);
        }
        col *= light * select(1.0, select(0.72, 0.88, is_light), win_inner);
    }
    col *= mix(1.0, select(0.82, 0.84, is_light), cover(-best_d - 1.1, aa));
    return DrapeHit(best_d, win_z, col, ds);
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
        if part == EAR { // 耳朵内侧；FEATHER/MASK 且 both_marked 时染整只耳面以与头部区分
            let d = select(ear_b, ear_a, w.info.w > 0);
            let low = max(u.p3.y, ramp(0.12, 0.5, T));
            let k = select(cover(d + 2.9, aa * 2) * ramp(0.15, 0.4, F.z) * low, 1.0, u.p3.w > 0.5 && u.p1.x >= 8.0);
            col = mix(col, u.inner.rgb, k * u.inner.w);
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
        if EXTRAS && part == HEAD && u.hood.color.w > 0.0 {
            let surf_z = select(best, mix(w.a.z, w.b.z, win_t), best < -9e3);
            col = apply_hood(col, p, surf_z, nrm, aa);
        }
        if part < PAW && part != HEAD { // 染在身上的衣服，然后是连续上衣/围裙与鞋子
            // 用立体的位置计算，骨头正对镜头时边缘也不会乱
            let bone = w.b.xyz - w.a.xyz; let len = max(length(bone), 1e-3);
            let along = dot(vec3f(p, best) - w.a.xyz, bone) / len;
            col = wear(u.paint[part], col, along, len, nrm.y, aa);
            if EXTRAS && (u.coat[0].color.w > 0.0 || u.coat[1].color.w > 0.0) {
                let surf_z = select(best, mix(w.a.z, w.b.z, win_t), best < -9e3);
                let sp = vec3f(p, surf_z);
                if u.coat[0].color.w > 0.0 { col = apply_coat(u.coat[0], col, part, sp, nrm, w, aa); }
                if u.coat[1].color.w > 0.0 { col = apply_coat(u.coat[1], col, part, sp, nrm, w, aa); }
            }
            col = wear(u.paint[part + 7], col, along, len, nrm.y, aa);
        }
    }

    // 越靠近地面略暗，浅色的毛才有体积感
    let ground_tint = mix(vec3f(0.945, 0.925, 0.90), vec3f(1), ramp(-3.0, -0.6, (p.y - u.head_c.y) / radius));
    col *= ground_tint;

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

    // 解析 3D 垂坠面（裙摆、披风、半围裙）：按真实 3D 深度与角色/服装互相遮挡
    if EXTRAS {
        for (var di = 0; di < 2; di++) {
            let dr = u.drapes[di];
            if dr.top.w <= 0.0 { continue; }
            let hit = eval_drape(dr, p, aa);
            S = smin(S, hit.sh, 6.0);
            D = min(D, hit.dist);
            if hit.z > best {
                let dk = cover(hit.dist, aa);
                if best < -9e3 {
                    col = hit.col * ground_tint;
                    if hit.dist <= 0.0 { best = hit.z; }
                } else if dk > 0.0 {
                    col = mix(col, hit.col * ground_tint, dk);
                    if hit.dist <= 0.0 { best = hit.z; }
                }
            }
        }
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
    // 复用一份采样代码，避免软件驱动为四个位置分别编译整个 shade。
    let offsets = array<vec2f, 4>(vec2f(-0.125, -0.375), vec2f(0.375, -0.125),
                                  vec2f(-0.375, 0.125), vec2f(0.125, 0.375));
    var sum = vec4f(0);
    for (var i = 0; i < 4; i++) {
        sum += shade(pos.xy + offsets[i]);
    }
    return sum * 0.25;
}
