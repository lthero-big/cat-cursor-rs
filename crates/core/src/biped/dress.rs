//! 把服装挂接到两足骨骼上（含两脚鞋子方案 A、宽眼距眼镜精确对准与披风防穿模）。

use super::{
    rig::{rgb, Extra, Part, Rig, EYE_PITCH_COMP, EYE_SPHERE_R, UP},
    BipedSpec,
};
use crate::{
    math::*,
    quadruped::{Paint, Rgb},
    Facing, Garment, Limb, Shape, Slot,
};

/// 身上的服装和选定的颜色，按部位顺序排列。
#[derive(Clone, Debug, Default)]
pub(super) struct Dressed(pub(super) Vec<(Slot, Vec<Shape>, [Rgb; 2])>);

impl Dressed {
    pub fn new(on: &[(&Garment, [Rgb; 2])]) -> Self {
        Dressed(on.iter().map(|(g, colors)| (g.slot, g.shapes.clone(), *colors)).collect())
    }
    pub fn has(&self, slot: Slot) -> bool {
        self.0.iter().any(|(s, _, _)| *s == slot)
    }
}

struct Mount {
    origin: V3,
    center: V3,
    axes: [V3; 3],
    scale: f32,
    thick: f32,
    ring: f32,
    from_left: bool,
    /// 用于眼镜：镜片沿圆头表面弧形包裹（f_wrap），刚性平移至眼心不拉扯爱心瓣；背向镜头一侧平滑收入头内防穿出头廓。
    lens_l_shift: f32,
    temple_l_back: f32,
    f_wrap: f32,
    occlude_back: bool,
    apply_waddle: bool,
}

impl Mount {
    fn offset(&self, [f, l, u]: [f32; 3], scale: f32) -> V3 {
        (self.axes[0] * f + self.axes[1] * l + self.axes[2] * u) * scale
    }
    fn at(&self, [f, l, u]: [f32; 3]) -> V3 {
        let mut f = f;
        let mut l = l;
        let mut u = u;
        if self.lens_l_shift.abs() > 1e-4 || self.temple_l_back > 0.0 {
            if f < 10.0 {
                // 镜腿后端贴合圆脸颊外侧、收拢至耳位（f=0）并微降高度：正面平顺不翘浅 V，正侧面保持接近水平
                f = 0.0;
                l = l.signum() * self.temple_l_back;
                u -= 0.4;
            } else {
                if l.abs() > 0.5 {
                    // 镜片与鼻梁端点同步外移至宽眼距位置，既保持爱心瓣间距不变，也让鼻梁与左右镜框自然相连不断开
                    l += l.signum() * self.lens_l_shift;
                }
                // 随横向距离沿圆球面自然向后弯曲，既不让镜桥/上缘埋进额头，也不让外缘在正侧/背面翘出头廓
                f -= self.f_wrap * l * l;
            }
        }
        self.origin + self.offset([f, l, u], self.scale)
    }
}

impl Rig<'_> {
    pub fn dress(&mut self, worn: &Dressed, spec: &BipedSpec, pelvis_r: f32, chest_r: f32, time: f32) -> [Paint; 14] {
        let mut paint = [Paint::default(); 14];
        for (slot, shapes, colors) in &worn.0 {
            for m in self.mounts(*slot, spec, pelvis_r, chest_r) {
                for s in shapes {
                    self.shape(&m, s, colors, *slot == Slot::Back, time);
                }
            }
            let has_cuff =
                *slot == Slot::Body && shapes.iter().any(|s| matches!(s, Shape::Paint { on: Limb::Forearm, .. }));
            for s in shapes {
                let Shape::Paint { on, from, to, stripes, color } = *s else { continue };
                // 两足角色的鞋只穿在两只脚上，绝不把雨靴的前腿染色涂到翅膀上！
                if *slot == Slot::Feet && matches!(on, Limb::UpperArm | Limb::Forearm) {
                    continue;
                }
                let layer = if *slot == Slot::Feet { 7 } else { 0 };
                match on {
                    Limb::Torso => {
                        let to = if from == 0.0 && to <= 0.65 { 0.72 } else { to };
                        paint[Part::Body as usize + layer] = Paint {
                            color: rgb(colors[color], 1.0),
                            stripe: rgb(colors[1], stripes),
                            range: [from, to, 0.0, 0.0],
                        };
                    }
                    Limb::Neck => {
                        // 毛衣（color != 0 为米色领口）在两足背面只露窄边，改为衣身主色并上延贴齐头部；
                        // 条纹衫（color == 0）保持原短领范围，不外延覆盖胸口条纹。
                        let (c, to) = if *slot == Slot::Body && color != 0 {
                            (colors[0], to.max(0.75))
                        } else {
                            (colors[color], to)
                        };
                        paint[Part::Neck as usize + layer] = Paint {
                            color: rgb(c, 1.0),
                            stripe: rgb(colors[1], stripes),
                            range: [from, to, 0.0, 0.0],
                        };
                    }
                    Limb::UpperArm => {
                        // 短袖方案：仅盖住翅根段（Foreleg），绝不延伸到 mid 关节与翅尖（Forelow），彻底消除断袖与飞块
                        let to = if has_cuff { 0.44 } else { 0.56 };
                        paint[Part::Foreleg as usize] = Paint {
                            color: rgb(colors[color], 1.0),
                            stripe: rgb(colors[1], stripes),
                            range: [0.0, to, 0.0, 0.0],
                        };
                    }
                    Limb::Forearm => {
                        // 整只翅膀只保留一圈袖口收边，紧贴短袖外缘画在 Foreleg 第二染色层；Forelow 翅尖全露羽毛
                        if *slot == Slot::Body {
                            paint[Part::Foreleg as usize + 7] = Paint {
                                color: rgb(colors[color], 1.0),
                                stripe: rgb(colors[1], stripes),
                                range: [0.42, 0.62, 0.0, 0.0],
                            };
                        }
                    }
                    Limb::Thigh => {
                        paint[Part::Hindleg as usize + layer] = Paint {
                            color: rgb(colors[color], 1.0),
                            stripe: rgb(colors[1], stripes),
                            range: [from, to, 0.0, 0.0],
                        };
                    }
                    Limb::Shin => {
                        paint[Part::Hindlow as usize + layer] = Paint {
                            color: rgb(colors[color], 1.0),
                            stripe: rgb(colors[1], stripes),
                            range: [from, to, 0.0, 0.0],
                        };
                    }
                }
            }
        }
        paint
    }

    fn mounts(&self, slot: Slot, spec: &BipedSpec, pelvis_r: f32, chest_r: f32) -> Vec<Mount> {
        let pose = self.pose;
        let left = v3(0.0, 1.0, 0.0);
        match slot {
            Slot::Head => {
                // 圆润无耳头顶：帽檐贴合头顶圆弧，高礼帽也在 240×220 画布内
                let shift = self.u * (-1.0 * self.hs) + self.f * (-0.4 * self.hs);
                vec![Mount {
                    origin: pose.head + shift,
                    center: pose.head + shift,
                    axes: [self.f, self.l, self.u],
                    scale: self.hs * 0.96,
                    thick: spec.head * 0.98,
                    ring: self.hs * 0.96,
                    from_left: true,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Eyes => {
                // 使用真实头部水平正交基 [f, l, u] 并沿圆头球面弧形包裹（f_wrap），
                // 对齐恢复后的已确认眼位（eye_center = (-2.6, 0, 0.6), R = 18.0, eye_sep = 0.58）；
                // 背向镜头的一侧镜片平滑收入头内由头部自然遮挡，正侧/背斜侧/背面绝不翘出头顶或头廓。
                let l_unit = spec.eye_sep.clamp(0.35, 0.65);
                let u_unit = 0.03;
                let f_unit = (1.0 - l_unit * l_unit - u_unit * u_unit).max(0.05).sqrt();
                let (ec_s, ec_c) = (sin(EYE_PITCH_COMP), cos(EYE_PITCH_COMP));
                let eye_l = EYE_SPHERE_R * l_unit;
                let eye_u = 0.6 + EYE_SPHERE_R * (f_unit * ec_s + u_unit * ec_c);
                let cheek = 4.6 * spec.head_width;

                let scale_factor = 0.84;
                let f_wrap = 0.015;
                let l_eye_json = eye_l / scale_factor;
                let f_eye_front = 13.8;
                let origin = pose.head
                    + self.f * ((f_eye_front - (18.0 - f_wrap * l_eye_json * l_eye_json) * scale_factor) * self.hs)
                    + self.u * ((eye_u - 0.35 - 0.6 * scale_factor) * self.hs);
                let lens_l_shift = l_eye_json - 8.2;
                let temple_l_back = (cheek + 14.1) / scale_factor;
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [self.f, self.l, self.u],
                    scale: self.hs * scale_factor,
                    thick: spec.head * 1.08,
                    ring: self.hs * 0.77,
                    from_left: true,
                    lens_l_shift,
                    temple_l_back,
                    f_wrap,
                    occlude_back: true,
                    apply_waddle: true,
                }]
            }
            Slot::Ears => {
                // 头戴式/入耳式耳机贴合圆脸颊两侧，头梁紧贴圆头顶外侧且入耳式耳机不悬空
                let hw = 1.0 + (spec.head_width - 1.0) * 0.5;
                let origin = pose.head + self.f * (-1.0 * self.hs) + self.u * (-0.3 * self.hs);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [self.f, self.l * hw, self.u],
                    scale: self.hs * 1.03,
                    thick: spec.head,
                    ring: self.hs * 1.03,
                    from_left: true,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Neck => {
                // 挂在清晰收窄的短脖子上，围巾/领结/项圈贴合在短嘴下方；
                // 低头进食时脖子前伸变平，适当外扩环径防胸腔和头球吞没围巾/领结/项圈，且嘴仍不穿过。
                let up = (pose.head - pose.chest).unit();
                let front = (v3(up.z, 0.0, -up.x) + v3(0.001, 0.0, 0.0)).unit();
                let bend = smooth((up.x - 0.15) / 0.65);
                let center = V3::mix(pose.chest, pose.head, 0.46 + 0.06 * bend);
                let r = (13.6 + 4.4 * bend) * spec.chub.max(self.hs * 0.96);
                vec![Mount {
                    origin: center + front * r,
                    center,
                    axes: [front, left, up],
                    scale: 1.0,
                    thick: 1.0,
                    ring: r,
                    from_left: false,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Body => {
                let front = (pose.chest - pose.pelvis).unit();
                let up = V3::cross(front, left).unit();
                let origin = V3::mix(pose.pelvis, pose.chest, 0.52) + up * ((pelvis_r + chest_r) * 0.5);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [front, left, up],
                    scale: spec.chub,
                    thick: spec.chub,
                    ring: spec.chub,
                    from_left: false,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            Slot::Back => {
                // 背饰（披风/小背包）沿圆背轮廓向后上抬出，保证披风完整垂落不穿模
                let front = (pose.chest - pose.pelvis).unit();
                let up = V3::cross(front, left).unit();
                let origin =
                    V3::mix(pose.pelvis, pose.chest, 0.58) + up * ((pelvis_r + chest_r) * 0.54) + front * (-1.5);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [front, left * 1.12, up],
                    scale: spec.chub * 1.06,
                    thick: spec.chub * 1.08,
                    ring: spec.chub * 1.06,
                    from_left: false,
                    lens_l_shift: 0.0,
                    temple_l_back: 0.0,
                    f_wrap: 0.0,
                    occlude_back: false,
                    apply_waddle: true,
                }]
            }
            // 方案 A：两只脚都能穿鞋，鞋挂在左右脚掌上并随脚掌角度微倾
            Slot::Feet => [(pose.foot_l, pose.foot_l_pitch), (pose.foot_r, pose.foot_r_pitch)]
                .map(|(foot, pitch)| {
                    let (sp, cp) = (sin(pitch), cos(pitch));
                    let fwd = v3(cp, 0.0, -sp);
                    let up = v3(sp, 0.0, cp);
                    let origin = foot + v3(0.8, 0.0, 1.4);
                    Mount {
                        origin,
                        center: origin,
                        axes: [fwd, left, up],
                        scale: 1.04,
                        thick: 1.04,
                        ring: 1.04,
                        from_left: false,
                        lens_l_shift: 0.0,
                        temple_l_back: 0.0,
                        f_wrap: 0.0,
                        occlude_back: false,
                        apply_waddle: false,
                    }
                })
                .into(),
        }
    }

    /// 按左右镜片各自对应眼球的朝向平滑决定遮挡：
    /// 只要该侧眼球仍可见（eye_facing >= -0.26，覆盖朝向 0..0.9 整个区间），该侧镜片与镜腿就保持完整可见；
    /// 居中鼻梁（side == 0）随正脸转向正侧面时平滑收拢，避免一端收拢一端外露拉出斜角；
    /// 一旦该侧眼球转入头后（正侧远侧眼 -0.525、背面双眼 -0.734），平滑收入头球内，正侧与背面零冒头。
    fn tuck_backfacing(&self, p: V3, r: f32, m: &Mount, side: f32) -> (V3, f32) {
        if !m.occlude_back {
            return (p, r);
        }
        let head_c = self.pose.head + self.u * (-0.5 * self.hs);
        let rel = p - head_c;
        let len = rel.length();
        if len < 1e-3 {
            return (p, r);
        }
        let dir = rel * (1.0 / len);
        let hide = if side.abs() < 0.1 {
            let face_facing = self.view_dir(self.f, m.apply_waddle).z;
            smooth((0.36 - face_facing) / 0.14)
        } else {
            let eye_dir = (self.f * 0.81 + self.l * (side * 0.58)).unit();
            let eye_facing = self.view_dir(eye_dir, m.apply_waddle).z;
            smooth((-0.14 - eye_facing) / 0.12)
        };
        if hide <= 1e-4 {
            return (p, r);
        }
        let tucked = V3::mix(p, head_c + dir * (len * 0.35), hide);
        (tucked, r * (1.0 - 0.65 * hide))
    }

    fn shape(&mut self, m: &Mount, s: &Shape, colors: &[Rgb; 2], trails: bool, time: f32) {
        let look =
            |color: usize| (if color == 0 { Part::Cloth } else { Part::Trim }, Extra { color: colors[color], ..UP });
        let sides = |mirror: bool| if mirror { &[1.0f32, -1.0][..] } else { &[1.0][..] };
        match *s {
            Shape::Capsule { from, to, radii, sway, blend, mirror, color } => {
                let (part, e) = look(color);
                let wave = sin(time * 2.0);
                for side in sides(mirror) {
                    let end = |[f, l, u]: [f32; 3], sway: f32, r: f32| {
                        let r = r * m.thick;
                        let eye_side = if mirror { *side } else { 0.0 };
                        let mut p = m.at([f, l * side + sway * wave, u]);
                        if trails && !self.rolling {
                            p.z = p.z.max(r * 0.65 + 1.5);
                        }
                        self.tuck_backfacing(p, r, m, eye_side)
                    };
                    let (a, b) = (end(from, sway[0], radii[0]), end(to, sway[1], radii[1]));
                    self.add_with(a, b, part, blend, e, m.apply_waddle);
                }
            }
            Shape::Ring { at: [f, l, u], size, thickness, segments, facing, mirror, color } => {
                let (part, e) = look(color);
                let r = thickness * m.thick;
                for side in sides(mirror) {
                    let l_raw = l * side;
                    let l_center = if l_raw.abs() > 3.5 { l_raw + l_raw.signum() * m.lens_l_shift } else { l_raw };
                    let point = |i: usize| {
                        let a = i as f32 / segments as f32 * 2.0 * PI;
                        let (x, y) = if m.from_left { (-sin(a), cos(a)) } else { (cos(a), sin(a)) };
                        let (x, y) = (x * size[0], y * size[1]);
                        let ring = match facing {
                            Facing::Up => [x, y, 0.0],
                            Facing::Front => [0.0, y, x],
                        };
                        let l_pt = l_center + ring[1] * (m.ring / m.scale.max(1e-4));
                        let f_pt = f - m.f_wrap * l_pt * l_pt;
                        m.center + m.offset([f_pt, l_center, u], m.scale) + m.offset(ring, m.ring)
                    };
                    for i in 0..segments {
                        let a = self.tuck_backfacing(point(i), r, m, *side);
                        let b = self.tuck_backfacing(point(i + 1), r, m, *side);
                        self.add_with(a, b, part, 0.0, e, m.apply_waddle);
                    }
                }
            }
            Shape::Paint { .. } => {}
        }
    }
}
