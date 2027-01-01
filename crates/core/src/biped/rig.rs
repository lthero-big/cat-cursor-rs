use super::{
    dress::{CloakHull, Dressed},
    ArmStyle, BipedPose, BipedSpec, BipedTail, FootStyle,
};
use crate::{
    math::*,
    quadruped::{EarShape, Eyes, Prim, Rgb, RigFrame, Uniforms, MAX_PRIMS},
    Act, Slot, State, ORIGIN,
};

/// 两足裸体最大图元数：躯干 1 + 脖子 1 + 头 2 + 扁嘴 4 + 口鼻 1 + 耳朵 4 + 双臂/翅 4 + 双腿脚 8 + 尾巴 2 = 27。
const BARE_PRIMS: usize = 27;
// 穿满全部 7 个部位（含两只脚鞋子）也不会超过着色器上限 MAX_PRIMS = 128。
const _: () = {
    let (mut most, mut i) = (BARE_PRIMS, 0);
    while i < Slot::ALL.len() {
        let feet = if matches!(Slot::ALL[i], Slot::Feet) { 2 } else { 1 };
        most += Slot::ALL[i].budget() * feet;
        i += 1;
    }
    assert!(most <= MAX_PRIMS);
};

/// 部位编号，与 `cat.wgsl` 完全一致。
#[derive(Clone, Copy)]
pub(super) enum Part {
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
    Cloth,
    Trim,
    Muzzle,
}

const WHITE: Rgb = [0.985, 0.98, 0.96];
/// 眼睛投影球面的固定俯视补偿角：抵消镜头 25° 俯视带来的正面眼倾斜，保持单位正交基不变形。
pub(super) const EYE_PITCH_COMP: f32 = 0.35;
/// 眼睛投影球面半径（与已确认的柯尔鸭脸部比例一致，配合单位正交基保持宽眼距竖直豆豆眼不变形、无拖影）。
pub(super) const EYE_SPHERE_R: f32 = 18.0;

#[derive(Clone, Copy)]
pub(super) struct Extra {
    pub up: V3,
    pub t0: f32,
    pub t1: f32,
    pub side: f32,
    pub color: Rgb,
}
pub(super) const UP: Extra = Extra { up: v3(0.0, 0.0, 1.0), t0: 0.0, t1: 1.0, side: 0.0, color: [0.0; 3] };

pub(super) struct Rig<'a> {
    pub pose: &'a BipedPose,
    heading: (f32, f32),
    roll_x: (f32, f32),
    roll_y: (f32, f32),
    body_roll: (f32, f32),
    body_pitch: (f32, f32),
    pub rolling: bool,
    waddling: bool,
    pub f: V3,
    pub l: V3,
    pub u: V3,
    /// 眼睛投影球面的正交基（在头基上叠加固定微仰角，保证正面眼睛严格竖直、不随动作跳变）。
    pub eye_f: V3,
    pub eye_l: V3,
    pub eye_u: V3,
    pub hs: f32,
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

pub(super) fn rgb(c: Rgb, w: f32) -> [f32; 4] {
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

impl Rig<'_> {
    fn rot_body(&self, mut q: V3, apply_waddle: bool) -> V3 {
        if !apply_waddle || !self.waddling {
            return q;
        }
        const BODY_PIVOT_Z: f32 = 14.0;
        q.z -= BODY_PIVOT_Z;
        let (sp, cp) = self.body_pitch;
        q = v3(q.x * cp + q.z * sp, q.y, -q.x * sp + q.z * cp);
        let (sr, cr) = self.body_roll;
        q = v3(q.x, q.y * cr - q.z * sr, q.y * sr + q.z * cr);
        q.z += BODY_PIVOT_Z;
        q
    }
    fn rot_vec_body(&self, mut d: V3, apply_waddle: bool) -> V3 {
        if !apply_waddle || !self.waddling {
            return d;
        }
        let (sp, cp) = self.body_pitch;
        d = v3(d.x * cp + d.z * sp, d.y, -d.x * sp + d.z * cp);
        let (sr, cr) = self.body_roll;
        v3(d.x, d.y * cr - d.z * sr, d.y * sr + d.z * cr)
    }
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
    fn world(&self, q: V3, apply_waddle: bool) -> V3 {
        const PIVOT: f32 = 23.0;
        let mut q = self.rot_body(q, apply_waddle);
        let squash = self.pose.squash;
        q.z -= PIVOT;
        q = self.rot(q);
        q.z += PIVOT;
        q.x *= 1.0 - squash * 0.5;
        q.y *= 1.0 - squash * 0.5;
        q.z = q.z * (1.0 + squash) + self.pose.lift;
        self.turn(q)
    }
    pub(super) fn view_dir(&self, d: V3, apply_waddle: bool) -> V3 {
        let w = self.turn(self.rot(self.rot_vec_body(d, apply_waddle)));
        v3(w.x, w.y * CAM_SIN + w.z * CAM_COS, -w.y * CAM_COS + w.z * CAM_SIN)
    }
    pub(super) fn project_pt(&self, p: V3, apply_waddle: bool) -> V3 {
        project(self.world(p, apply_waddle))
    }
    pub(super) fn project_ground(&self, p: V3, apply_waddle: bool) -> V2 {
        ground(self.world(p, apply_waddle))
    }
    fn flat(&self, p: V3, apply_waddle: bool) -> V2 {
        let q = project(self.world(p, apply_waddle));
        v2(q.x, q.y)
    }
    pub(super) fn on_head(&self, f: f32, l: f32, u: f32) -> V3 {
        self.pose.head + (self.f * f + self.l * l + self.u * u) * self.hs
    }
    pub(super) fn eye_center_local(&self) -> V3 {
        self.on_head(-2.6, 0.0, 0.6)
    }
    pub(super) fn add_with(
        &mut self,
        (a, ra): (V3, f32),
        (b, rb): (V3, f32),
        part: Part,
        blend: f32,
        e: Extra,
        apply_waddle: bool,
    ) {
        let (wa, wb) = (self.world(a, apply_waddle), self.world(b, apply_waddle));
        let (ga, gb) = (ground(wa), ground(wb));
        self.prims.push(Prim {
            a: project(wa).with(ra),
            b: project(wb).with(rb),
            sh: [ga.x, ga.y, gb.x, gb.y],
            up: self.view_dir(e.up, apply_waddle).with(blend),
            info: [part as u8 as f32, e.t0, e.t1, e.side],
            color: rgb(e.color, 1.0),
        });
    }
    fn add(&mut self, a: (V3, f32), b: (V3, f32), part: Part, blend: f32, e: Extra) {
        self.add_with(a, b, part, blend, e, true);
    }

    fn ears(&mut self, shape: EarShape, e: f32) {
        for side in [1.0f32, -1.0] {
            let whole = Extra { up: self.f, side, ..UP };
            let (low, high) = (Extra { t1: 0.5, ..whole }, Extra { t0: 0.5, ..whole });
            match shape {
                EarShape::Round => {
                    let base = self.on_head(-2.0, side * 12.0, 12.0);
                    let tip = self.on_head(-3.0, side * 14.0, 17.0);
                    self.add((base, 7.0 * e), (tip, 7.0 * e), Part::Ear, 2.0, whole);
                }
                EarShape::Long => {
                    let base = self.on_head(-1.0, side * 7.0, 11.0);
                    let mid = self.on_head(-3.5, side * 9.0, 12.0 + 20.0 * e);
                    let tip = self.on_head(-6.0, side * 11.5, 10.0 + 42.0 * e);
                    self.add((base, 6.0), (mid, 7.0), Part::Ear, 5.0, low);
                    self.add((mid, 7.0), (tip, 3.5), Part::Ear, 3.0, high);
                }
                EarShape::Floppy | EarShape::SemiFlop => {
                    let base = self.on_head(-2.0, side * 13.0, 12.0);
                    let mid = self.on_head(-3.0, side * 20.0, 6.0);
                    let tip = self.on_head(-2.0, side * 21.0, 6.0 - 14.0 * e);
                    self.add((base, 6.0), (mid, 7.2 * e), Part::Ear, 3.0, low);
                    self.add((mid, 7.2 * e), (tip, 5.8 * e), Part::Ear, 2.0, high);
                }
                EarShape::Pointed | EarShape::Bat => {
                    let tall = 22.0 * e * (1.0 - self.pose.tuck * 0.55);
                    let base = self.on_head(-2.0, side * 9.0, 7.0);
                    let mid = self.on_head(-2.5, side * 11.0, 9.0 + tall * 0.5);
                    let tip = self.on_head(-4.0, side * 13.0, 9.0 + tall);
                    self.add((base, 10.0), (mid, 6.8), Part::Ear, 6.0, low);
                    self.add((mid, 6.8), (tip, 1.8), Part::Ear, 5.0, high);
                }
                EarShape::None => return,
            }
        }
    }

    fn feet(&mut self, style: FootStyle, spec: &BipedSpec, sleep_hide: f32, wearing_shoes: bool) {
        let p = self.pose;
        let slim = spec.leg_slim < 0.99;
        let leg_s = (0.5 + 0.5 * spec.chub).min(1.0);
        let hide_s = 1.0 - 0.6 * sleep_hide;
        for (side_sign, fpos, fpitch) in [(1.0f32, p.foot_l, p.foot_l_pitch), (-1.0, p.foot_r, p.foot_r_pitch)] {
            let hip_anchor = p.pelvis + v3(2.0, side_sign * 9.5 * leg_s, -10.5);
            let ankle = if slim { fpos + v3(-2.0, 0.0, 3.0) } else { fpos + v3(-1.2, 0.0, 4.6) };
            // 短腿与脚蹼同属橙色（Part::Paw 使用 socks 配色）；leg_slim < 1 时收细小腿以突出扇形脚蹼。
            let r_hip = 5.2 * leg_s * spec.leg_slim * hide_s;
            let r_ankle = 3.8 * leg_s * spec.leg_slim * hide_s;
            let leg_blend = if slim { 1.0 } else { 2.2 };
            self.add_with((hip_anchor, r_hip), (ankle, r_ankle), Part::Paw, leg_blend, UP, false);
            let heel = fpos + v3(if slim { -2.2 } else { -1.5 }, 0.0, 0.2);
            let (sp, cp) = sin_cos(fpitch);
            match style {
                FootStyle::Webbed { width, length } => {
                    // 固定输出 3 根脚趾图元，穿鞋或睡姿收进圆肚时平滑收拢，保持图元数恒定且零穿模。
                    let (w_scale, l_scale, r_scale) = if wearing_shoes {
                        (0.18, 0.48, 0.80)
                    } else if sleep_hide > 0.01 {
                        (1.0 - 0.75 * sleep_hide, 1.0 - 0.70 * sleep_hide, 1.0 - 0.50 * sleep_hide)
                    } else {
                        (1.0, 1.0, 1.0)
                    };
                    let (spread, side_len, mid_len, toe_r, mid_r, heel_r, web_blend) = if slim {
                        (6.3, 9.6, 11.4, 2.35, 2.55, 2.3, 1.35)
                    } else {
                        (4.8, 9.4, 11.0, 3.6, 3.8, 3.9, 2.8)
                    };
                    let toes = [
                        (-spread * width * w_scale, side_len * length * l_scale, toe_r * r_scale),
                        (0.0, mid_len * length * l_scale, mid_r * r_scale),
                        (spread * width * w_scale, side_len * length * l_scale, toe_r * r_scale),
                    ];
                    for (ty, tx, tr) in toes {
                        let y_off = if wearing_shoes { 0.0 } else { side_sign * 0.7 };
                        let tip = heel + v3(tx * cp, ty + y_off, -tx * sp);
                        self.add_with((heel, heel_r * r_scale), (tip, tr), Part::Paw, web_blend * r_scale, UP, false);
                    }
                }
                FootStyle::Paw { length, radius } => {
                    let tip = heel + v3(length * cp, 0.0, -length * sp);
                    self.add_with((heel, radius), (tip, radius * 0.95), Part::Paw, 2.0, UP, false);
                }
            }
        }
    }

    fn arms(&mut self, style: ArmStyle, spec: &BipedSpec, cloak: Option<&CloakHull>) {
        let p = self.pose;
        let sh_y = if cloak.is_some() { 12.6 } else { 15.8 };
        let sh_l = p.chest + v3(-1.0, sh_y, 1.0);
        let sh_r = p.chest + v3(-1.0, -sh_y, 1.0);
        for (side_sign, mut sh, mut mid, mut tip) in
            [(1.0f32, sh_l, p.wing_l_mid, p.wing_l_tip), (-1.0, sh_r, p.wing_r_mid, p.wing_r_tip)]
        {
            // 穿大披风/巫师斗篷时：
            // - 仅当翅膀明显伸到胸前（拖动、打字、伸翅拍打等）时允许外段从披风前开口自然伸出；
            // - 走、跑、坐、睡、伸懒腰、拖起、进食、晕倒、打滚等侧向/后向挥翅动作统一平滑收拢在披风包络内，绝不顶穿。
            let (front_reach, tuck_k, cloak_r) = if cloak.is_some() {
                let reach = smooth((tip.x - (p.chest.x + 7.0)) / 9.0);
                let tuck = 1.0 - reach;
                (reach, tuck, 1.0 - 0.28 * tuck)
            } else {
                (0.0, 0.0, 1.0)
            };
            match style {
                ArmStyle::Wing { span: _, width } => {
                    // 睡姿护嘴侧的翅膀随弹簧平滑加厚包住嘴尖（大嘴体型略增护嘴余量），入睡/醒来绝不单帧跳变粗细
                    let pillow = (p.wing_pillow * side_sign).clamp(0.0, 1.0);
                    let extra = if spec.chub > 1.0 || spec.head > 1.0 { 1.4 * pillow } else { 0.0 };
                    let r0 = (7.6 + 0.8 * pillow + extra) * width * cloak_r;
                    let r1 = (8.4 + 1.1 * pillow + extra) * width * cloak_r;
                    let r2 = (5.2 + 1.0 * pillow + extra) * width * cloak_r;
                    if let Some(hull) = cloak {
                        sh = hull.clamp_inside(sh, r0, 1.8);
                        if tuck_k > 1e-4 {
                            let mid_in = hull.clamp_inside(mid, r1, 2.6);
                            let tip_in = hull.clamp_inside(tip, r2, 2.6);
                            mid = V3::mix(mid, mid_in, tuck_k);
                            tip = V3::mix(tip, tip_in, tuck_k);
                        }
                        if front_reach > 1e-4 {
                            // 从前开口伸出时略微内收翅肘，防止上段蹭穿披风侧边
                            mid.y *= 1.0 - 0.16 * front_reach;
                        }
                    }
                    let e0 = Extra { t0: 0.0, t1: 0.5, side: side_sign, ..UP };
                    let e1 = Extra { t0: 0.5, t1: 1.0, side: side_sign, ..UP };
                    // 上段翅根用 Foreleg、外段翅尖用 Forelow，与毛衣/条纹衫袖子分段严格对应（无断截）；
                    // 两足羽色在着色器中对 Foreleg/Forelow 保持一致，裸身整翅无楔形色块且保留柔和轮廓
                    self.add((sh, r0), (mid, r1), Part::Foreleg, 2.4, e0);
                    self.add((mid, r1), (tip, r2), Part::Forelow, 3.6, e1);
                }
                ArmStyle::Arm { length: _, thickness } => {
                    let r0 = 6.4 * thickness * cloak_r;
                    let r1 = 5.6 * thickness * cloak_r;
                    let r2 = 5.2 * thickness * cloak_r;
                    if let Some(hull) = cloak {
                        sh = hull.clamp_inside(sh, r0, 1.8);
                        if tuck_k > 1e-4 {
                            mid = V3::mix(mid, hull.clamp_inside(mid, r1, 2.4), tuck_k);
                            tip = V3::mix(tip, hull.clamp_inside(tip, r2, 2.4), tuck_k);
                        }
                    }
                    let e0 = Extra { t0: 0.0, t1: 0.5, side: side_sign, ..UP };
                    let e1 = Extra { t0: 0.5, t1: 1.0, side: side_sign, ..UP };
                    self.add((sh, r0), (mid, r1), Part::Foreleg, 4.5, e0);
                    self.add((mid, r1), (tip, r2), Part::Forelow, 3.0, e1);
                }
            }
        }
    }

    fn tail(&mut self, tail: BipedTail, pelvis_r: f32, wearing_cape: bool) {
        let p = self.pose;
        let wag_y = p.tail_wag * 5.2;
        match tail {
            BipedTail::None => {}
            BipedTail::Tuft { size, lift } => {
                // 穿披风时微收翘尾，避免从披风中间穿出
                let cape_drop = if wearing_cape { 7.5 } else { 0.0 };
                let up_dir = v3(-1.0, 0.0, 1.0).unit();
                let base = p.pelvis + v3(-pelvis_r * 0.60, wag_y * 0.25, 0.5 - cape_drop * 0.4);
                let mid = p.pelvis + v3(-pelvis_r * 0.94, wag_y * 0.65, (6.5 * lift) - cape_drop * 0.85);
                let tip = p.pelvis + v3(-pelvis_r * 1.12, wag_y, (12.8 * lift) - cape_drop);
                let r_scale = if wearing_cape { 0.82 } else { 1.0 } * size;
                let e0 = Extra { up: up_dir, t0: 0.0, t1: 0.5, ..UP };
                let e1 = Extra { up: up_dir, t0: 0.5, t1: 1.0, ..UP };
                self.add((base, 13.0 * r_scale), (mid, 8.2 * r_scale), Part::Tail, 7.2, e0);
                self.add((mid, 8.2 * r_scale), (tip, 3.4 * r_scale), Part::Tail, 3.6, e1);
            }
            BipedTail::Puff { size, white } => {
                let n = p.pelvis + v3(-pelvis_r * 0.92, wag_y * 0.3, 3.0);
                let part = if white { Part::Trim } else { Part::Tail };
                self.add(
                    (n, 7.0 * size),
                    (n + v3(-1.0, 0.0, 1.0), 7.0 * size),
                    part,
                    1.0,
                    Extra { color: WHITE, ..UP },
                );
            }
        }
    }
}

impl BipedSpec {
    /// 不穿衣服时这只两足角色固定使用的图元数量，与 `build` 一一对应。
    pub fn bare_prims(&self) -> usize {
        let mut n = 1 + 1 + 2 + 4; // 躯干 1、脖子 1、头 2、双翅/双臂 4
        n += match self.feet {
            FootStyle::Webbed { .. } => 8, // 左右脚各 1 段腿 + 3 根脚趾
            FootStyle::Paw { .. } => 4,    // 左右脚各 1 段腿 + 1 段脚掌
        };
        n += match self.tail {
            BipedTail::None => 0,
            BipedTail::Tuft { .. } => 2,
            BipedTail::Puff { .. } => 1,
        };
        if self.bill.is_some() {
            n += 4; // 上嘴 3 + 下嘴 1
        }
        if self.muzzle.is_some() {
            n += 1;
        }
        if let Some(ears) = &self.ears {
            n += match ears.shape {
                EarShape::None => 0,
                EarShape::Round => 2,
                _ => 4,
            };
        }
        n
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct CoatFlags {
    pub customized: bool,
    pub nose_customized: bool,
}

fn color_dist(a: Rgb, b: Rgb) -> f32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

fn luma(c: Rgb) -> f32 {
    c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11
}

fn mix_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn pick_contrast(bgs: [Rgb; 2]) -> Rgb {
    const CANDIDATES: [Rgb; 3] = [[0.12, 0.09, 0.08], [0.90, 0.86, 0.80], [0.68, 0.50, 0.34]];
    let mut best = CANDIDATES[0];
    let mut best_d = -1.0f32;
    for c in CANDIDATES {
        let d = color_dist(c, bgs[0]).min(color_dist(c, bgs[1]));
        if d > best_d {
            best_d = d;
            best = c;
        }
    }
    best
}

/// 仅在用户自定义毛色时保障纯黑/纯白等极端羽毛颜色下眼睛、闭眼线与晕倒眼仍清晰可辨；未改毛色时逐比特不变。
fn face_colors(
    spec: &BipedSpec,
    eyes: Eyes,
    eye_open: f32,
    coat_flags: CoatFlags,
) -> (Rgb, Rgb, f32, Option<Rgb>) {
    let mut eye_col = spec.eyes.color;
    let mut pupil_col = spec.eyes.pupil;
    let mut pupil_size = spec.eyes.pupil_size;
    let mut nose_col = spec.nose.as_ref().map(|n| n.color);
    if !coat_flags.customized {
        return (eye_col, pupil_col, pupil_size, nose_col);
    }
    let coat = &spec.coat;
    let eye_bgs = match coat.pattern {
        crate::quadruped::Pattern::Panda => [coat.fur2, coat.fur2],
        _ => [coat.fur, coat.fur],
    };
    let min_dist = |c: Rgb| color_dist(c, eye_bgs[0]).min(color_dist(c, eye_bgs[1]));

    let closed_or_happy =
        matches!(eyes, Eyes::Closed | Eyes::Happy) || (eyes == Eyes::Open && eye_open < 0.25);
    if closed_or_happy {
        let mut wgsl_c = spec.eyes.pupil;
        if color_dist(spec.eyes.color, coat.fur) > 0.5 && spec.eyes.pupil_size < 0.8 {
            wgsl_c = spec.eyes.color;
        }
        if color_dist(wgsl_c, coat.fur) < 0.3 {
            wgsl_c = spec.eyes.color;
        }
        if min_dist(wgsl_c) < 0.55 {
            let chosen = if min_dist(spec.eyes.pupil) >= 0.65 {
                spec.eyes.pupil
            } else if min_dist(spec.eyes.color) >= 0.65 {
                spec.eyes.color
            } else {
                pick_contrast(eye_bgs)
            };
            eye_col = chosen;
            pupil_col = chosen;
        }
    } else if eyes == Eyes::Dizzy {
        if min_dist(eye_col) < 0.55 {
            eye_col = if min_dist(spec.eyes.pupil) >= 0.65 { spec.eyes.pupil } else { pick_contrast(eye_bgs) };
        }
    } else {
        let hidden = eye_bgs
            .iter()
            .any(|&bg| color_dist(eye_col, bg) < 0.48 && color_dist(pupil_col, bg) < 0.48);
        if hidden {
            eye_col = pick_contrast(eye_bgs);
            pupil_size = pupil_size.min(0.74);
        } else if pupil_size < 0.65 && min_dist(eye_col) < 0.35 {
            eye_col = mix_rgb(eye_col, pick_contrast(eye_bgs), 0.35);
        }
    }
    if !coat_flags.nose_customized {
        if let Some(nc) = nose_col {
            if color_dist(nc, coat.fur) < 0.38 {
                nose_col = Some(if luma(coat.fur) < 0.35 { [0.42, 0.38, 0.36] } else { [0.16, 0.13, 0.12] });
            }
        }
    }
    (eye_col, pupil_col, pupil_size, nose_col)
}

pub(super) fn build(
    pose: &BipedPose,
    spec: &BipedSpec,
    worn: &Dressed,
    state: &State,
    eyes: Eyes,
    coat_flags: CoatFlags,
) -> RigFrame {
    let time = state.time;
    let mut eff = *pose;
    // 略长颈部：睡姿转头埋进翅膀时平滑收回，保证嘴尖完整藏入翅膀；neck_length == 1 时零改动。
    if (spec.neck_length - 1.0).abs() > 1e-4 {
        let tuck = smooth((eff.head_yaw.abs() - 0.8) / 0.8);
        let extra = (spec.neck_length - 1.0) * 18.0 * (1.0 - tuck);
        let dir = (eff.head - eff.chest).unit();
        eff.head += dir * extra;
    }
    // 胖圆肚 + 细腿角色：坐姿双脚平滑前移以完整露出脚蹼（与鞋子同步），睡姿沿 wing_pillow 平滑收进圆肚下方，避免被圆肚切碎。
    let mut sleep_hide = 0.0f32;
    let plump_belly = (spec.chub * spec.belly - 0.95).max(0.0);
    if spec.leg_slim < 0.99 && plump_belly > 0.05 {
        let low_body = smooth((20.5 - eff.pelvis.z) / 3.5);
        let pillow_k = eff.wing_pillow.abs().clamp(0.0, 1.0);
        let sit_k = low_body * (1.0 - pillow_k) * smooth((eff.foot_l.x - 5.5) / 3.5);
        let sit_fwd = plump_belly * 22.0 * sit_k;
        eff.foot_l.x += sit_fwd;
        eff.foot_r.x += sit_fwd;
        sleep_hide = low_body * pillow_k;
        if sleep_hide > 1e-4 {
            eff.foot_l = V3::mix(eff.foot_l, v3(-2.0, 5.0, 9.0), sleep_hide);
            eff.foot_r = V3::mix(eff.foot_r, v3(-2.0, -5.0, 9.0), sleep_hide);
        }
    }
    let pose = &eff;
    let ((syaw, cyaw), (sp, cp), (sr, cr)) =
        (sin_cos(pose.head_yaw), sin_cos(pose.head_pitch), sin_cos(pose.head_roll));
    let f = v3(cyaw * cp, syaw * cp, sp);
    let l0 = v3(-syaw, cyaw, 0.0);
    let u0 = V3::cross(f, l0);
    let l = l0 * cr + u0 * sr;
    let u = u0 * cr - l0 * sr;

    // 眼平面固定微仰角，抵消镜头 25° 俯视带来的正面眼倾斜，让正面两眼严格竖直
    let (ec_s, ec_c) = sin_cos(EYE_PITCH_COMP);
    let eye_f = (f * ec_c + u * ec_s).unit();
    let eye_u = (u * ec_c - f * ec_s).unit();
    let eye_l = l;

    let hs = spec.head * 1.12;
    let mut r = Rig {
        pose,
        heading: sin_cos(state.heading + state.spin()),
        roll_x: sin_cos(pose.roll_x),
        roll_y: sin_cos(pose.roll_y),
        body_roll: sin_cos(pose.body_roll),
        body_pitch: sin_cos(pose.body_pitch),
        rolling: pose.roll_x.abs() > 0.01 || pose.roll_y.abs() > 0.01,
        waddling: pose.body_roll.abs() > 1e-4 || pose.body_pitch.abs() > 1e-4,
        f,
        l,
        u,
        eye_f,
        eye_l,
        eye_u,
        hs,
        prims: Vec::with_capacity(MAX_PRIMS),
    };

    let wearing_shoes = worn.has(Slot::Feet);
    let wearing_cape = worn.has(Slot::Back);

    // 1. 躯干（pr[0]）
    let axis = (pose.chest - pose.pelvis).unit();
    let back = Extra { up: (v3(-axis.z, 0.0, axis.x) + v3(0.0, 0.0, 0.001)).unit(), ..UP };
    let pelvis_r = pose.pelvis_r * spec.chub * spec.belly;
    let chest_r = pose.chest_r * spec.chub;
    r.add((pose.pelvis, pelvis_r), (pose.chest, chest_r), Part::Body, 0.0, back);

    // 2. 双腿与脚蹼（固定 8 段）
    r.feet(spec.feet, spec, sleep_hide, wearing_shoes);

    // 3. 尾巴
    r.tail(spec.tail, pelvis_r, wearing_cape);

    // 4. 短而有收窄感的脖子：站立时维持原位，低头吃东西时沿胸腔到头部真实轴线布置，
    //    防止斜插胸腔造成毛衣/条纹衫靠头侧领口锯齿或切掉条纹（不改动动作姿势）
    let neck_vec = pose.head - pose.chest;
    let neck_lean = smooth((neck_vec.x / neck_vec.length().max(1.0) - 0.25) / 0.55);
    let neck_bot = V3::mix(pose.chest + v3(-1.2, 0.0, 11.0), V3::mix(pose.chest, pose.head, 0.38), neck_lean);
    let neck_top = V3::mix(pose.head + v3(-1.0, 0.0, -10.0), V3::mix(pose.chest, pose.head, 0.62), neck_lean);
    let neck_r = pose.neck_r * spec.chub.min(spec.head);
    r.add((neck_bot, neck_r + 0.6), (neck_top, neck_r), Part::Neck, 3.6, back);

    // 5. 圆脸颊雪球头（恢复已确认比例，圆润饱满且眼嘴留白清晰）
    let crown = Extra { up: r.u, ..UP };
    let cheek = 4.6 * spec.head_width;
    r.add(
        (r.on_head(-0.5, cheek, -2.0), 15.8 * hs),
        (r.on_head(-0.5, -cheek, -2.0), 15.8 * hs),
        Part::Head,
        4.2,
        crown,
    );
    r.add((r.on_head(-1.5, 0.0, 1.5), 16.5 * hs), (r.on_head(1.0, 0.0, -1.5), 16.0 * hs), Part::Head, 5.5, crown);

    // 6. 扁嘴（柯尔鸭薄嘴维持原序逐像素不变；困困鸭厚圆嘴置于翅膀之后，使全部躯干/头/翅 smin 融合已结算，避免颈翅过渡区误染嘴色）
    if let Some(bill) = &spec.bill {
        if bill.thickness <= 3.9 {
            let be = Extra { up: r.u, color: bill.color, ..UP };
            let f_base = bill.length - 4.8;
            let f_tip = bill.length - 0.5;
            let w_base = bill.width * 0.96;
            let w_tip = bill.width * 0.52;
            let u_base = -bill.drop;
            let u_tip = -bill.drop - 1.0;
            let r_base = bill.thickness * 1.02 * hs;
            let r_tip = bill.thickness * 0.88 * hs;
            for side in [1.0f32, 0.0, -1.0] {
                r.add(
                    (r.on_head(f_base, side * w_base, u_base), r_base),
                    (r.on_head(f_tip, side * w_tip, u_tip), r_tip),
                    Part::Trim,
                    0.0,
                    be,
                );
            }

            // 下嘴：闭嘴时严格缩进上嘴内部（零露像素、零 Z-fighting），张嘴叫声/进食时平滑探出
            let open = pose.mouth.clamp(0.0, 1.0);
            let lower_col = bill.lower_color.unwrap_or(bill.color);
            let le = Extra { up: r.u, color: lower_col, ..UP };
            let l_f = f_tip - 2.2 + 0.9 * open;
            let l_w = w_tip * (0.45 + 0.45 * open);
            let l_u = u_tip - 4.2 * open;
            let l_r = bill.thickness * (0.36 + 0.36 * open) * hs;
            r.add((r.on_head(l_f, l_w, l_u), l_r), (r.on_head(l_f, -l_w, l_u), l_r), Part::Cloth, 0.0, le);
        }
    }

    if let Some(m) = &spec.muzzle {
        let (a, b) = (r.on_head(8.0, 0.0, -6.0), r.on_head(m.length, 0.0, -m.drop));
        r.add((a, m.base_radius * hs), (b, m.tip_radius * hs), Part::Muzzle, m.blend, crown);
    }
    if let Some(ears) = &spec.ears {
        if !worn.hides_ears() {
            r.ears(ears.shape, ears.size);
        }
    }

    // 7. 翅膀/手臂（穿披风时共用同一份精确圆台包络，避免走/跑/伸懒腰/拖起等动作顶穿披风）
    let cloak_hull = worn.cloak_params().map(|(top, bot, radii, aspect, sway)| {
        r.compute_cloak_hull(top, bot, radii, aspect, sway, spec, pelvis_r, chest_r, time)
    });
    r.arms(spec.arms, spec, cloak_hull.as_ref());

    // 7b. 困困鸭厚圆嘴（选定 B 版）：单一前横圆角胶囊 + 居中藏入脸内的嘴根汇聚（3 条胶囊，blend=0）：
    //     - 正面（-1.57）：嘴根与两翼斜桥严格藏于前横胶囊投影之内，轮廓为纯数学圆角长方形（零凹口、零折角）；
    //     - 任意斜侧（-1.2/-0.8/-0.3）与侧面（0.0/0.3）：无外露方角、无台阶与波浪，外轮廓为连续光滑凸弧。
    if let Some(bill) = &spec.bill {
        if bill.thickness > 3.9 {
            let be = Extra { up: r.u, color: bill.color, ..UP };
            let f_tip = bill.length - 0.6;
            let f_root = bill.length - 4.4;
            let w_tip = bill.width * 0.65;
            let u_tip = -bill.drop - 1.1;
            let u_root = -bill.drop - 1.5;
            let r_tip = bill.thickness * 1.02 * hs;
            let r_root = bill.thickness * 0.78 * hs;
            let fl = r.on_head(f_tip, w_tip, u_tip);
            let fr = r.on_head(f_tip, -w_tip, u_tip);
            let root = r.on_head(f_root, 0.0, u_root);
            r.add((fl, r_tip), (fr, r_tip), Part::Trim, 0.0, be);
            r.add((root, r_root), (fl, r_tip), Part::Trim, 0.0, be);
            r.add((root, r_root), (fr, r_tip), Part::Trim, 0.0, be);

            // 下嘴：闭嘴时严格缩进上嘴内部，张嘴叫声/进食/打哈欠时从圆嘴下方平滑张开
            let open = pose.mouth.clamp(0.0, 1.0);
            let lower_col = bill.lower_color.unwrap_or(bill.color);
            let le = Extra { up: r.u, color: lower_col, ..UP };
            let l_f = f_tip - 2.0 + 0.8 * open;
            let l_w = w_tip * (0.50 + 0.38 * open);
            let l_u = u_tip - 4.3 * open;
            let l_r = bill.thickness * (0.40 + 0.36 * open) * hs;
            r.add((r.on_head(l_f, l_w, l_u), l_r), (r.on_head(l_f, -l_w, l_u), l_r), Part::Cloth, 0.0, le);
        }
    }

    // 8. 换装
    let dressed_out = r.dress(worn, spec, pelvis_r, chest_r, time);
    debug_assert!(r.prims.len() <= MAX_PRIMS);

    // 9. Uniforms：保持 head_f / head_l / head_u 严格单位正交，用 head_l.w 传眼距、head_f.w 传上眼皮遮盖比例（零缩放畸变、零边缘发糊）
    let hc = project(r.world(r.eye_center_local(), true));
    let coat = &spec.coat;
    let lum = coat.fur[0] * 0.3 + coat.fur[1] * 0.59 + coat.fur[2] * 0.11;
    let line_mul = if spec.mark_color.is_some() { 0.84 } else { 0.72 };
    let line = coat.fur.map(|x| if lum < 0.25 { x + (1.0 - x) * 0.26 } else { x * line_mul });
    let nose = spec.nose.as_ref();
    let (eye_col, pupil_col, pupil_size, nose_col) = face_colors(spec, eyes, pose.eye_open, coat_flags);
    let spinner = if state.act == Act::Loading { frac(time * 1.1) } else { -1.0 };

    let eye_sep = spec.eye_sep.clamp(0.35, 0.65);
    let eye_f_v = r.view_dir(r.eye_f, true);
    let eye_l_v = r.view_dir(r.eye_l, true);
    let eye_u_v = r.view_dir(r.eye_u, true);

    // 有扁嘴的角色使用 3D 下嘴开合，关闭 2D 猫嘴尖牙绘制（p2.x = 0）。
    let mouth_2d = if spec.bill.is_some() { 0.0 } else { pose.mouth };

    let uniforms = Uniforms {
        view: [0.0, 0.0, r.prims.len() as f32, time],
        head_c: hc.with(EYE_SPHERE_R * hs),
        head_f: eye_f_v.with(spec.eyelid),
        head_l: eye_l_v.with(eye_sep),
        head_u: eye_u_v.with(1.0),
        fur: rgb(coat.fur, 1.0),
        fur2: rgb(coat.fur2, 1.0),
        eye: rgb(eye_col, 1.0),
        pupil: rgb(pupil_col, 1.0),
        outline: rgb(spec.outline, 1.0),
        line: rgb(line, 1.0),
        inner: maybe(spec.ears.as_ref().and_then(|e| e.inner)),
        socks: maybe(coat.socks),
        muzzle: maybe(spec.muzzle.as_ref().and_then(|m| m.color).or(spec.mark_color)),
        nose: nose.map_or([0.0; 4], |n| rgb(nose_col.unwrap_or(n.color), n.reach)),
        p1: [coat.pattern as u8 as f32, 3.4 * spec.outline_width, eyes as u8 as f32, pose.eye_open],
        p2: [mouth_2d, spinner, pupil_size, spec.eyes.size],
        p3: [
            0.17,
            flag(spec.ears.as_ref().is_some_and(|e| e.shape == EarShape::Round)),
            flag(coat.blaze),
            flag(spec.ears.as_ref().is_some_and(|e| e.both_marked)),
        ],
        p4: nose.map_or([0.0; 4], |n| [n.width, n.height, n.drop, flag(n.smile)]),
        // 四足角色专属屁股「x」，两足鸭子不画
        butt: [0.0; 4],
        butt_d1: [0.0; 4],
        butt_d2: [0.0; 4],
        paint: dressed_out.paint,
        hood: dressed_out.hood,
        coat: dressed_out.coat,
        drapes: dressed_out.drapes,
    };

    let crown_top = r.flat(r.on_head(-1.0, 0.0, 22.0), true);
    let active_tip = V3::mix(pose.wing_l_tip, pose.wing_r_tip, pose.paw_lead.clamp(0.0, 1.0));
    RigFrame {
        uniforms,
        head: v2(hc.x, hc.y),
        ear_top: v2(hc.x, crown_top.y),
        paw: r.flat(active_tip, true),
        prims: r.prims,
    }
}

impl super::Biped {
    /// 左脚、右脚：相对 ORIGIN 的画布偏移与离地高度，用于雪地/湿/泥脚印落点。
    pub fn contacts(&self, state: &State) -> [[f32; 3]; 2] {
        let pose = &self.pose;
        let hs = self.spec.head * 1.12;
        let r = Rig {
            pose,
            heading: sin_cos(state.heading + state.spin()),
            roll_x: sin_cos(pose.roll_x),
            roll_y: sin_cos(pose.roll_y),
            body_roll: sin_cos(pose.body_roll),
            body_pitch: sin_cos(pose.body_pitch),
            rolling: pose.roll_x.abs() > 0.01 || pose.roll_y.abs() > 0.01,
            waddling: pose.body_roll.abs() > 1e-4 || pose.body_pitch.abs() > 1e-4,
            f: v3(1.0, 0.0, 0.0),
            l: v3(0.0, 1.0, 0.0),
            u: v3(0.0, 0.0, 1.0),
            eye_f: v3(1.0, 0.0, 0.0),
            eye_l: v3(0.0, 1.0, 0.0),
            eye_u: v3(0.0, 0.0, 1.0),
            hs,
            prims: Vec::new(),
        };
        let wearing_shoes = self.footwear.is_some();
        let slim = self.spec.leg_slim < 0.99;
        [(1.0f32, pose.foot_l, pose.foot_l_pitch), (-1.0, pose.foot_r, pose.foot_r_pitch)].map(
            |(side_sign, fpos, fpitch)| {
                let heel = fpos + v3(if slim { -2.2 } else { -1.5 }, 0.0, 0.2);
                let (sp, cp) = sin_cos(fpitch);
                let tip = match self.spec.feet {
                    FootStyle::Webbed { length, .. } => {
                        let l_scale = if wearing_shoes { 0.48 } else { 1.0 };
                        let mid_len = if slim { 11.4 } else { 11.0 };
                        let tx = mid_len * length * l_scale;
                        let y_off = if wearing_shoes { 0.0 } else { side_sign * 0.7 };
                        heel + v3(tx * cp, y_off, -tx * sp)
                    }
                    FootStyle::Paw { length, .. } => heel + v3(length * cp, 0.0, -length * sp),
                };
                let mid = (heel + tip) * 0.5;
                let w = r.world(mid, false);
                [w.x, w.y * CAM_SIN, (fpos.z - 3.6) + pose.lift * 0.22]
            },
        )
    }
}
