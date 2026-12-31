use super::{AccessoryKind, EarShape, Eyes, Pose, QuadrupedSpec, Rgb, Tail};
use crate::{math::*, Act, State, ORIGIN};
use bytemuck::{Pod, Zeroable};

/// 着色器一次最多能画多少段骨头。
pub const MAX_PRIMS: usize = 100;

/// 一段圆头骨头，已投影到画布上。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Prim {
    /// 两端的 x、y、深度、半径。
    pub a: [f32; 4],
    pub b: [f32; 4],
    /// 影子两端在地面上的位置。
    pub sh: [f32; 4],
    /// 背部朝向（视图空间）；w 是与别的骨头融合的圆滑程度。
    pub up: [f32; 4],
    /// 部位、t0、t1、哪一侧的耳朵（1 或 -1）。
    pub info: [f32; 4],
}

/// 着色器要的其他数据。布局与 `cat.wgsl` 里的 `U` 一致。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Uniforms {
    /// 每单位像素数、图高（由渲染器填写）、骨头数、时钟。
    pub view: [f32; 4],
    /// 头的位置和半径，以及头的前、左、上三个方向。
    pub head_c: [f32; 4],
    pub head_f: [f32; 4],
    pub head_l: [f32; 4],
    pub head_u: [f32; 4],
    pub fur: [f32; 4],
    pub fur2: [f32; 4],
    pub eye: [f32; 4],
    pub pupil: [f32; 4],
    pub outline: [f32; 4],
    pub line: [f32; 4],
    /// w：是否画耳朵内侧。
    pub inner: [f32; 4],
    pub acc: [f32; 4],
    /// w：是否用这个颜色，否则跟着花纹走。
    pub socks: [f32; 4],
    pub muzzle: [f32; 4],
    /// w：伸出多远，0 表示没有鼻头。
    pub nose: [f32; 4],
    /// 花纹、描边宽、眼睛样式、睁眼程度。
    pub p1: [f32; 4],
    /// 张嘴程度、等待圆圈（-1 为无）、瞳孔大小、眼睛大小。
    pub p2: [f32; 4],
    /// 影子浓度、耳朵内侧是否画满、额头白道、两只耳朵都染花纹。
    pub p3: [f32; 4],
    /// 鼻头的宽、高、下移。
    pub p4: [f32; 4],
}

/// 部位编号，与着色器一致。
#[derive(Clone, Copy)]
enum Part {
    Body = 0,
    Neck,
    Head,
    Foreleg,
    Forelow,
    Hindleg,
    Hindlow,
    Paw,
    Ear,
    Tail,
    Accessory,
    White,
    Muzzle,
}

/// 一帧四足角色。
#[derive(Clone, Debug)]
pub struct RigFrame {
    pub prims: Vec<Prim>,
    pub uniforms: Uniforms,
    /// 头、耳尖和落爪点在画布上的位置，供特效定位。
    pub head: V2,
    pub ear_top: V2,
    pub paw: V2,
}

struct Rig<'a> {
    pose: &'a Pose,
    heading: (f32, f32),
    roll_x: (f32, f32),
    roll_y: (f32, f32),
    rolling: bool,
    f: V3,
    l: V3,
    u: V3,
    hs: f32,
    prims: Vec<Prim>,
}

fn sin_cos(a: f32) -> (f32, f32) {
    (sin(a), cos(a))
}
fn project(w: V3) -> V3 {
    v3(w.x + ORIGIN.0, w.y * CAM_SIN + w.z * CAM_COS + ORIGIN.1, -w.y * CAM_COS + w.z * CAM_SIN)
}
fn ground(w: V3) -> V2 {
    v2(w.x + w.z * 0.24 + ORIGIN.0, (w.y - w.z * 0.02) * CAM_SIN + ORIGIN.1 - 1.0)
}

/// 添加一段骨头时可省略的细节。
#[derive(Clone, Copy)]
struct Extra {
    up: V3,
    t0: f32,
    t1: f32,
    side: f32,
}
const UP: Extra = Extra { up: v3(0.0, 0.0, 1.0), t0: 0.0, t1: 1.0, side: 0.0 };

impl Rig<'_> {
    fn rot(&self, v: V3) -> V3 {
        if !self.rolling {
            return v;
        }
        let ((sx, cx), (sy, cy)) = (self.roll_x, self.roll_y);
        let a = v3(v.x * cy + v.z * sy, v.y, -v.x * sy + v.z * cy);
        v3(a.x, a.y * cx - a.z * sx, a.y * sx + a.z * cx)
    }
    fn turn(&self, q: V3) -> V3 {
        let (sh, ch) = self.heading;
        v3(q.x * ch - q.y * sh, q.x * sh + q.y * ch, q.z)
    }
    fn world(&self, mut q: V3) -> V3 {
        const PIVOT: f32 = 23.0;
        let squash = self.pose.squash;
        q.z -= PIVOT;
        q = self.rot(q);
        q.z += PIVOT;
        q.x *= 1.0 - squash * 0.5;
        q.y *= 1.0 - squash * 0.5;
        q.z = q.z * (1.0 + squash) + self.pose.lift;
        self.turn(q)
    }
    fn view_dir(&self, d: V3) -> V3 {
        let w = self.turn(self.rot(d));
        v3(w.x, w.y * CAM_SIN + w.z * CAM_COS, -w.y * CAM_COS + w.z * CAM_SIN)
    }
    fn flat(&self, p: V3) -> V2 {
        let q = project(self.world(p));
        v2(q.x, q.y)
    }
    /// 头上的一点：前、左、上。
    fn on_head(&self, f: f32, l: f32, u: f32) -> V3 {
        self.pose.head + (self.f * f + self.l * l + self.u * u) * self.hs
    }
    fn add(&mut self, (a, ra): (V3, f32), (b, rb): (V3, f32), part: Part, blend: f32, e: Extra) {
        let (wa, wb) = (self.world(a), self.world(b));
        let (ga, gb) = (ground(wa), ground(wb));
        self.prims.push(Prim {
            a: project(wa).with(ra),
            b: project(wb).with(rb),
            sh: [ga.x, ga.y, gb.x, gb.y],
            up: self.view_dir(e.up).with(blend),
            info: [part as u8 as f32, e.t0, e.t1, e.side],
        });
    }
    fn leg(&mut self, root: V3, paw: V3, front: bool) {
        let knee = V3::mix(root, paw, 0.52) + v3(if front { -2.0 } else { 4.0 }, 0.0, 0.0);
        let foot = paw + v3(3.2, 0.0, 0.0);
        let (r, upper, lower) =
            if front { (8.0, Part::Foreleg, Part::Forelow) } else { (9.4, Part::Hindleg, Part::Hindlow) };
        self.add((root, r), (knee, 6.7), upper, 6.0, Extra { t1: 0.5, ..UP });
        self.add((knee, 6.7), (paw, 6.0), lower, 4.0, Extra { t0: 0.5, ..UP });
        self.add((paw, 6.2), (foot, 6.0), Part::Paw, 2.0, UP);
    }

    fn ears(&mut self, shape: EarShape, e: f32) {
        let back = self.pose.ear_back;
        for side in [1.0f32, -1.0] {
            let whole = Extra { up: self.f, side, ..UP };
            let (low, high) = (Extra { t1: 0.5, ..whole }, Extra { t0: 0.5, ..whole });
            match shape {
                EarShape::Long => {
                    let flop = 0.12 + back * 0.7;
                    let base = self.on_head(-1.0, side * 7.0, 11.0);
                    let mid = self.on_head(-3.0 - 18.0 * flop, side * 9.0, 12.0 + 22.0 * e);
                    let tip = self.on_head(
                        -4.0 - 46.0 * flop,
                        side * (11.0 + 6.0 * flop),
                        10.0 + 46.0 * e * (1.0 - flop * 0.5),
                    );
                    self.add((base, 6.0), (mid, 7.2), Part::Ear, 5.0, low);
                    self.add((mid, 7.2), (tip, 3.6), Part::Ear, 3.0, high);
                }
                EarShape::Round => {
                    let base = self.on_head(-2.0, side * 12.0, 12.0);
                    let tip = self.on_head(-3.0 - 4.0 * back, side * 14.0, 17.0);
                    self.add((base, 7.0 * e), (tip, 7.0 * e), Part::Ear, 2.0, whole);
                }
                EarShape::Floppy => {
                    let base = self.on_head(-2.0, side * 13.0, 12.0);
                    let mid = self.on_head(-3.0 - 6.0 * back, side * 20.0, 6.0);
                    let tip = self.on_head(-2.0 - 12.0 * back, side * 21.0, 6.0 - 15.0 * e);
                    self.add((base, 6.0), (mid, 7.5 * e), Part::Ear, 3.0, low);
                    self.add((mid, 7.5 * e), (tip, 6.0 * e), Part::Ear, 2.0, high);
                }
                EarShape::Pointed => {
                    // 两段骨头，中间宽，像叶子而不是尖刺。
                    let tuck = self.pose.tuck;
                    let tall = (24.0 - 6.0 * back) * e * (1.0 - tuck * 0.55);
                    let base = self.on_head(-2.0, side * 9.0, 7.0);
                    let mid = self.on_head(-2.5 - 4.0 * back, side * (11.0 + 2.0 * back), 9.0 + tall * 0.5);
                    let tip = self.on_head(-4.0 - 11.0 * back, side * (13.0 + 6.0 * back), 9.0 + tall);
                    self.add((base, 10.5), (mid, 6.9), Part::Ear, 6.0, low);
                    self.add((mid, 6.9), (tip, 1.5 + tuck * 3.0), Part::Ear, 5.0, high);
                }
            }
        }
    }

    fn tail(&mut self, tail: &Tail, hip_r: f32, time: f32) {
        let pose = self.pose;
        let (length, fluff) = match *tail {
            Tail::Puff { size, white } => {
                let n = pose.hip + v3(-hip_r * 0.95, 0.0, 4.0);
                let part = if white { Part::White } else { Part::Tail };
                self.add((n, 7.0 * size), (n + v3(-1.0, 0.0, 1.0), 7.0 * size), part, 1.0, UP);
                return;
            }
            Tail::Long { length, fluff } => (length, fluff),
        };
        const N: usize = 18;
        let n = N as f32;
        let seg = 60.0 * length * (1.0 - pose.tuck * 0.55) / n;
        let radius = |t: f32| {
            5.2 - 2.2 * t
                + (fluff - 1.0) * 4.2 * sin(PI * (0.12 + t * 0.86).min(1.0))
                + if t == 0.0 { 0.8 } else { 0.0 }
        };
        let mut p = pose.hip + pose.tail_base;
        let (mut el, mut sd) = (pose.tail_up, pose.tail_side);
        for i in 0..N {
            let mut q = p + v3(-cos(el) * cos(sd), cos(el) * sin(sd), sin(el)) * seg;
            if !self.rolling {
                q.z = q.z.max(4.5);
            }
            let (t0, t1) = (i as f32 / n, (i + 1) as f32 / n);
            let e = Extra { up: v3(-1.0, 0.0, 0.0), t0, t1, side: 0.0 };
            self.add((p, radius(t0)), (q, radius(t1)), Part::Tail, if i == 0 { 7.0 } else { 1.5 }, e);
            p = q;
            // 越靠近尾尖卷得越多，并有一道慢波传过去。
            let w = i as f32 / (n - 1.0);
            let share = 7.0 / n * (0.55 + 0.9 * w);
            el += pose.tail_curl * 1.16 * share;
            sd += (pose.tail_side_curl + pose.tail_wave * sin(time * 3.2 - w * 3.4)) * share;
        }
    }

    fn accessory(&mut self, kind: AccessoryKind, chub: f32, time: f32) {
        let pose = self.pose;
        let ring = |i: i32| i as f32 / 10.0 * 2.0 * PI;
        if kind == AccessoryKind::Santa {
            let tilt = sin(time * 2.0) * 2.0;
            let mut prev = self.on_head(1.0, 12.5, 14.5);
            for i in 1..=10 {
                let a = ring(i);
                let q = self.on_head(1.0 + 10.0 * -sin(a), 12.5 * cos(a), 14.5);
                self.add((prev, 3.6), (q, 3.6), Part::White, 0.0, UP);
                prev = q;
            }
            let (low, bend) = (self.on_head(0.0, 0.0, 17.0), self.on_head(-5.0, 4.0, 33.0));
            let end = self.on_head(-12.0, 14.0 + tilt, 34.0);
            self.add((low, 11.5), (bend, 5.5), Part::Accessory, 0.0, UP);
            self.add((bend, 5.5), (end, 2.6), Part::Accessory, 1.0, UP);
            let (a, b) = (self.on_head(-13.0, 18.0 + tilt, 30.0), self.on_head(-13.0, 18.0 + tilt, 30.1));
            self.add((a, 4.8), (b, 4.8), Part::White, 0.0, UP);
            return;
        }
        // 项圈和领结都绕脖子一圈
        let n = V3::mix(pose.chest, pose.head, 0.42);
        let f = (pose.head - pose.chest).unit();
        let fw = (v3(f.z, 0.0, -f.x) + v3(0.001, 0.0, 0.0)).unit();
        let r = 12.6 * chub.max(self.hs);
        let mut prev = n + fw * (r * 0.9);
        for i in 1..=10 {
            let a = ring(i);
            let q = n + (fw * (cos(a) * 0.9) + v3(0.0, 1.0, 0.0) * sin(a)) * r;
            self.add((prev, 2.6), (q, 2.6), Part::Accessory, 0.0, UP);
            prev = q;
        }
        let c = n + fw * (r + 2.5) - f;
        if kind == AccessoryKind::Collar {
            self.add((c - f * 2.5, 4.0), (c - f * 3.0, 4.0), Part::White, 0.0, UP);
        } else {
            for y in [1.0, -1.0] {
                let end = c + v3(0.0, y * 8.5, 0.0) + f * 0.5;
                self.add((c + v3(0.0, y, 0.0), 1.6), (end, 5.0), Part::Accessory, 0.0, UP);
            }
            self.add((c + fw * 2.0, 2.6), (c + fw * 2.0, 2.5), Part::White, 0.0, UP);
        }
    }
}

fn rgb(c: Rgb, w: f32) -> [f32; 4] {
    [c[0], c[1], c[2], w]
}
fn maybe(c: Option<Rgb>) -> [f32; 4] {
    c.map_or([0.0; 4], |c| rgb(c, 1.0))
}
fn flag(on: bool) -> f32 {
    if on {
        1.0
    } else {
        0.0
    }
}

pub(super) fn build(pose: &Pose, spec: &QuadrupedSpec, state: &State, eyes: Eyes) -> RigFrame {
    let time = state.time;
    // 头的三个方向
    let ((syaw, cyaw), (sp, cp), (sr, cr)) =
        (sin_cos(pose.head_yaw), sin_cos(pose.head_pitch), sin_cos(pose.head_roll));
    let f = v3(cyaw * cp, syaw * cp, sp);
    let l0 = v3(-syaw, cyaw, 0.0);
    let u0 = V3::cross(f, l0);
    let hs = spec.head * 1.1;
    let mut r = Rig {
        pose,
        heading: sin_cos(state.heading + state.spin()),
        roll_x: sin_cos(pose.roll_x),
        roll_y: sin_cos(pose.roll_y),
        rolling: pose.roll_x.abs() > 0.01 || pose.roll_y.abs() > 0.01,
        f,
        l: l0 * cr + u0 * sr,
        u: u0 * cr - l0 * sr,
        hs,
        prims: Vec::with_capacity(64),
    };

    // 躯干和头
    let axis = (pose.chest - pose.hip).unit();
    let back = Extra { up: (v3(-axis.z, 0.0, axis.x) + v3(0.0, 0.0, 0.001)).unit(), ..UP };
    let (hip_r, chest_r) = (pose.hip_r * spec.chub, pose.chest_r * spec.chub);
    r.add((pose.hip, hip_r), (pose.chest, chest_r), Part::Body, 0.0, back);
    let neck = V3::mix(pose.chest, pose.head, 0.6);
    r.add((pose.chest, chest_r * 0.92), (neck, 13.0 * hs), Part::Neck, 9.0, back);
    let crown = Extra { up: r.u, ..UP };
    let (a, b) = (r.on_head(-1.5, 0.0, 2.0), r.on_head(3.0, 0.0, -3.0));
    r.add((a, 18.0 * hs), (b, 16.0 * hs), Part::Head, 8.0, crown);
    if let Some(m) = &spec.muzzle {
        let (a, b) = (r.on_head(8.0, 0.0, -6.0), r.on_head(m.length, 0.0, -m.drop));
        r.add((a, m.base_radius * hs), (b, m.tip_radius * hs), Part::Muzzle, m.blend, crown);
    }
    r.ears(spec.ears.shape, spec.ears.size);

    r.leg(pose.chest + v3(0.0, 6.0, -3.0), pose.fl, true);
    r.leg(pose.chest + v3(0.0, -6.0, -3.0), pose.fr, true);
    r.leg(pose.hip + v3(-1.0, 7.0, -3.0), pose.hl, false);
    r.leg(pose.hip + v3(-1.0, -7.0, -3.0), pose.hr, false);
    r.tail(&spec.tail, hip_r, time);
    if let Some(a) = &spec.accessory {
        r.accessory(a.kind, spec.chub, time);
    }
    debug_assert!(r.prims.len() <= MAX_PRIMS);

    // 脸的方位、颜色和开关
    let hc = project(r.world(r.on_head(1.2, 0.0, 0.0)));
    let coat = &spec.coat;
    let lum = coat.fur[0] * 0.3 + coat.fur[1] * 0.59 + coat.fur[2] * 0.11;
    let line = coat.fur.map(|x| if lum < 0.25 { x + (1.0 - x) * 0.26 } else { x * 0.72 });
    let nose = spec.nose.as_ref();
    let spinner = if state.act == Act::Loading { frac(time * 1.1) } else { -1.0 };
    let uniforms = Uniforms {
        view: [0.0, 0.0, r.prims.len() as f32, time],
        head_c: hc.with(19.0 * hs),
        head_f: r.view_dir(r.f).with(0.0),
        head_l: r.view_dir(r.l).with(0.0),
        head_u: r.view_dir(r.u).with(0.0),
        fur: rgb(coat.fur, 1.0),
        fur2: rgb(coat.fur2, 1.0),
        eye: rgb(spec.eyes.color, 1.0),
        pupil: rgb(spec.eyes.pupil, 1.0),
        outline: rgb(spec.outline, 1.0),
        line: rgb(line, 1.0),
        inner: maybe(spec.ears.inner),
        acc: maybe(spec.accessory.as_ref().map(|a| a.color)),
        socks: maybe(coat.socks),
        muzzle: maybe(spec.muzzle.as_ref().and_then(|m| m.color)),
        nose: nose.map_or([0.0; 4], |n| rgb(n.color, n.reach)),
        p1: [coat.pattern as u8 as f32, 3.4 * spec.outline_width, eyes as u8 as f32, pose.eye_open],
        p2: [pose.mouth, spinner, spec.eyes.pupil_size, spec.eyes.size],
        p3: [0.17, flag(spec.ears.shape == EarShape::Round), flag(coat.blaze), flag(spec.ears.both_marked)],
        p4: nose.map_or([0.0; 4], |n| [n.width, n.height, n.drop, 0.0]),
    };
    let tips = [13.0, -13.0].map(|l| r.flat(r.on_head(-4.0, l, 38.0)).y);
    let lead = ((pose.fr.x - pose.fl.x) / 12.0 + 0.5).clamp(0.0, 1.0);
    RigFrame {
        uniforms,
        head: v2(hc.x, hc.y),
        ear_top: v2(hc.x, tips[0].max(tips[1])),
        paw: r.flat(V3::mix(pose.fl, pose.fr, lead) + v3(5.0, 0.0, -4.0)),
        prims: r.prims,
    }
}
