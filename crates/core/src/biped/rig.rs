use super::{dress::Dressed, ArmStyle, BipedPose, BipedSpec, BipedTail, FootStyle};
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
/// 嘴部与眼平面的固定俯视补偿角：抵消镜头 25° 俯视在球面经线上带来的内倾，让正面豆豆眼保持竖直圆润。
const EYE_PITCH_COMP: f32 = 0.25;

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
    fn view_dir(&self, d: V3, apply_waddle: bool) -> V3 {
        let w = self.turn(self.rot(self.rot_vec_body(d, apply_waddle)));
        v3(w.x, w.y * CAM_SIN + w.z * CAM_COS, -w.y * CAM_COS + w.z * CAM_SIN)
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
            }
        }
    }

    fn feet(&mut self, style: FootStyle, wearing_shoes: bool) {
        let p = self.pose;
        for (side_sign, fpos, fpitch) in [(1.0f32, p.foot_l, p.foot_l_pitch), (-1.0, p.foot_r, p.foot_r_pitch)] {
            let hip_anchor = p.pelvis + v3(2.0, side_sign * 9.5, -10.5);
            let ankle = fpos + v3(-1.2, 0.0, 4.6);
            // 短腿与脚蹼同属橙色（Part::Paw 使用 socks 配色）；穿鞋时收拢脚蹼宽度防止从鞋侧穿模。
            self.add_with((hip_anchor, 5.2), (ankle, 3.8), Part::Paw, 2.2, UP, false);
            let heel = fpos + v3(-1.5, 0.0, 0.2);
            let (sp, cp) = sin_cos(fpitch);
            match style {
                FootStyle::Webbed { width, length } => {
                    // 固定输出 3 根脚趾图元，穿鞋时收拢至鞋腔内部，保持图元数恒定且零穿模。
                    let (w_scale, l_scale, r_scale) = if wearing_shoes { (0.18, 0.48, 0.80) } else { (1.0, 1.0, 1.0) };
                    let toes = [
                        (-4.8 * width * w_scale, 9.4 * length * l_scale, 3.6 * r_scale),
                        (0.0, 11.0 * length * l_scale, 3.8 * r_scale),
                        (4.8 * width * w_scale, 9.4 * length * l_scale, 3.6 * r_scale),
                    ];
                    for (ty, tx, tr) in toes {
                        let y_off = if wearing_shoes { 0.0 } else { side_sign * 0.7 };
                        let tip = heel + v3(tx * cp, ty + y_off, -tx * sp);
                        self.add_with((heel, 3.9 * r_scale), (tip, tr), Part::Paw, 2.8 * r_scale, UP, false);
                    }
                }
                FootStyle::Paw { length, radius } => {
                    let tip = heel + v3(length * cp, 0.0, -length * sp);
                    self.add_with((heel, radius), (tip, radius * 0.95), Part::Paw, 2.0, UP, false);
                }
            }
        }
    }

    fn arms(&mut self, style: ArmStyle, is_sleep: bool, view_side: f32) {
        let p = self.pose;
        let sh_l = p.chest + v3(-1.0, 15.8, 1.0);
        let sh_r = p.chest + v3(-1.0, -15.8, 1.0);
        for (side_sign, sh, mid, tip) in
            [(1.0f32, sh_l, p.wing_l_mid, p.wing_l_tip), (-1.0, sh_r, p.wing_r_mid, p.wing_r_tip)]
        {
            match style {
                ArmStyle::Wing { span: _, width } => {
                    // 睡姿护嘴侧的翅膀略微饱满，完整包住藏进去的嘴尖；正常姿势保持清晰贴身折线。
                    let pillow = is_sleep && side_sign * view_side > 0.0;
                    let r0 = (if pillow { 8.4 } else { 7.6 }) * width;
                    let r1 = (if pillow { 9.5 } else { 8.4 }) * width;
                    let r2 = (if pillow { 6.2 } else { 5.2 }) * width;
                    let e0 = Extra { t0: 0.0, t1: 0.5, side: side_sign, ..UP };
                    let e1 = Extra { t0: 0.5, t1: 1.0, side: side_sign, ..UP };
                    self.add((sh, r0), (mid, r1), Part::Forelow, 2.4, e0);
                    self.add((mid, r1), (tip, r2), Part::Forelow, 2.8, e1);
                }
                ArmStyle::Arm { length: _, thickness } => {
                    let e0 = Extra { t0: 0.0, t1: 0.5, side: side_sign, ..UP };
                    let e1 = Extra { t0: 0.5, t1: 1.0, side: side_sign, ..UP };
                    self.add((sh, 6.4 * thickness), (mid, 5.6 * thickness), Part::Foreleg, 4.5, e0);
                    self.add((mid, 5.6 * thickness), (tip, 5.2 * thickness), Part::Forelow, 3.0, e1);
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

pub(super) fn build(pose: &BipedPose, spec: &BipedSpec, worn: &Dressed, state: &State, eyes: Eyes) -> RigFrame {
    let time = state.time;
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
    let view_side = if cos(state.heading) <= 0.0 { 1.0 } else { -1.0 };
    let is_sleep = state.act == Act::Sleep && state.t >= 0.45;

    // 1. 躯干（pr[0]）
    let axis = (pose.chest - pose.pelvis).unit();
    let back = Extra { up: (v3(-axis.z, 0.0, axis.x) + v3(0.0, 0.0, 0.001)).unit(), ..UP };
    let pelvis_r = pose.pelvis_r * spec.chub * spec.belly;
    let chest_r = pose.chest_r * spec.chub;
    r.add((pose.pelvis, pelvis_r), (pose.chest, chest_r), Part::Body, 0.0, back);

    // 2. 双腿与脚蹼（固定 8 段）
    r.feet(spec.feet, wearing_shoes);

    // 3. 尾巴
    r.tail(spec.tail, pelvis_r, wearing_cape);

    // 4. 短而有收窄感的脖子（区分圆头与胖身体）
    let neck_bot = pose.chest + v3(1.5, 0.0, 6.0);
    let neck_top = pose.head + v3(-1.0, 0.0, -10.0);
    let neck_r = pose.neck_r * spec.chub.min(spec.head);
    r.add((neck_bot, neck_r + 1.8), (neck_top, neck_r), Part::Neck, 3.6, back);

    // 5. 圆脸颊雪球头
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

    // 6. 扁嘴（由平滑横置胶囊与中央厚桥融合而成，正面/斜侧/侧面均无锯齿、不脱节；张嘴时下嘴平滑张开）
    if let Some(bill) = &spec.bill {
        let be = Extra { up: r.u, color: bill.color, ..UP };
        let w_root = bill.width * 0.92;
        let w_tip = bill.width * 0.66;
        let f_root = 10.5;
        let f_tip = bill.length;
        let u_root = -bill.drop;
        let u_tip = -bill.drop - 1.5;
        let r_root = bill.thickness * 1.24 * hs;
        let r_tip = bill.thickness * 1.02 * hs;
        // 嘴根深入脸颊内侧 + 横向圆润嘴尖 + 中央过渡桥，任何角度（含斜侧面）都是单一光滑凸曲面
        r.add(
            (r.on_head(f_root, w_root, u_root), r_root),
            (r.on_head(f_root, -w_root, u_root), r_root),
            Part::Trim,
            2.2,
            be,
        );
        r.add((r.on_head(f_tip, w_tip, u_tip), r_tip), (r.on_head(f_tip, -w_tip, u_tip), r_tip), Part::Trim, 4.8, be);
        r.add(
            (r.on_head(f_root + 0.8, 0.0, u_root), r_root),
            (r.on_head(f_tip + 0.8, 0.0, u_tip), r_tip),
            Part::Trim,
            4.6,
            be,
        );

        // 下嘴：闭嘴时缩进上嘴内部，叫声/进食时平滑张开（恒定图元数，过渡零跳变）
        let open = pose.mouth.clamp(0.0, 1.0);
        let lower_col = bill.lower_color.unwrap_or(bill.color);
        let le = Extra { up: r.u, color: lower_col, ..UP };
        let drop = open * 4.8;
        let l_r = (bill.thickness * (0.68 + 0.14 * open)) * hs;
        let l_tip = r.on_head(f_tip - 1.8 - open * 1.0, 0.0, u_tip - 0.8 - drop);
        let l_base = r.on_head(f_root + 2.5, 0.0, u_root - 1.0 - drop * 0.25);
        r.add((l_base, l_r), (l_tip, l_r * 0.9), Part::Cloth, 1.5 * (1.0 - open * 0.6), le);
    }

    if let Some(m) = &spec.muzzle {
        let (a, b) = (r.on_head(8.0, 0.0, -6.0), r.on_head(m.length, 0.0, -m.drop));
        r.add((a, m.base_radius * hs), (b, m.tip_radius * hs), Part::Muzzle, m.blend, crown);
    }
    if let Some(ears) = &spec.ears {
        r.ears(ears.shape, ears.size);
    }

    // 7. 翅膀/手臂
    r.arms(spec.arms, is_sleep, view_side);

    // 8. 换装
    let paint = r.dress(worn, spec, pelvis_r, chest_r, time);
    debug_assert!(r.prims.len() <= MAX_PRIMS);

    // 9. Uniforms：复用现有 cat.wgsl，不加任何着色器分支！
    //    通过 CPU 端按 eye_sep 缩放 head_l / head_u 与 eyes.size，实现宽眼距竖直豆豆眼。
    let hc = project(r.world(r.eye_center_local(), true));
    let coat = &spec.coat;
    let lum = coat.fur[0] * 0.3 + coat.fur[1] * 0.59 + coat.fur[2] * 0.11;
    let line = coat.fur.map(|x| if lum < 0.25 { x + (1.0 - x) * 0.26 } else { x * 0.72 });
    let nose = spec.nose.as_ref();
    let spinner = if state.act == Act::Loading { frac(time * 1.1) } else { -1.0 };

    let l_scale = 0.43 / spec.eye_sep.clamp(0.35, 0.72);
    // 略微拉长竖向比例，使正面豆豆眼圆润竖直
    let u_scale = l_scale * 0.94;
    let eye_f_v = r.view_dir(r.eye_f, true);
    let eye_l_v = r.view_dir(r.eye_l, true) * l_scale;
    let eye_u_v = r.view_dir(r.eye_u, true) * u_scale;

    // 有扁嘴的角色使用 3D 下嘴开合，关闭 2D 猫嘴尖牙绘制（p2.x = 0）。
    let mouth_2d = if spec.bill.is_some() { 0.0 } else { pose.mouth };

    let uniforms = Uniforms {
        view: [0.0, 0.0, r.prims.len() as f32, time],
        head_c: hc.with(18.0 * hs),
        head_f: eye_f_v.with(0.0),
        head_l: eye_l_v.with(0.0),
        head_u: eye_u_v.with(0.0),
        fur: rgb(coat.fur, 1.0),
        fur2: rgb(coat.fur2, 1.0),
        eye: rgb(spec.eyes.color, 1.0),
        pupil: rgb(spec.eyes.pupil, 1.0),
        outline: rgb(spec.outline, 1.0),
        line: rgb(line, 1.0),
        inner: maybe(spec.ears.as_ref().and_then(|e| e.inner)),
        socks: maybe(coat.socks),
        muzzle: maybe(spec.muzzle.as_ref().and_then(|m| m.color)),
        nose: nose.map_or([0.0; 4], |n| rgb(n.color, n.reach)),
        p1: [coat.pattern as u8 as f32, 3.4 * spec.outline_width, eyes as u8 as f32, pose.eye_open],
        p2: [mouth_2d, spinner, spec.eyes.pupil_size, spec.eyes.size * l_scale],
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
        paint,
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
