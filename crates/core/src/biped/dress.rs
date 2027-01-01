//! 把服装挂接到两足骨骼上（含两脚鞋子方案 A、宽眼距眼镜精确对准与披风防穿模）。

use super::{
    rig::{rgb, Extra, Part, Rig, UP},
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
    /// 用于宽眼距眼镜：前镜片按眼距张开、镜腿往后自然收拢贴合脸颊并水平回落，防止陷头或从后脑勺翘出。
    front_l_scale: f32,
    back_l_scale: f32,
    temple_drop: f32,
    apply_waddle: bool,
}

impl Mount {
    fn offset(&self, [f, l, u]: [f32; 3], scale: f32) -> V3 {
        (self.axes[0] * f + self.axes[1] * l + self.axes[2] * u) * scale
    }
    fn at(&self, [f, l, u]: [f32; 3]) -> V3 {
        let (l, u) = if (self.front_l_scale - self.back_l_scale).abs() > 1e-4 || self.temple_drop.abs() > 1e-4 {
            let back = ((15.0 - f) / 11.0).clamp(0.0, 1.0);
            let l_out = l * (self.front_l_scale + (self.back_l_scale - self.front_l_scale) * back);
            let u_out = u - self.temple_drop * (15.0 - f).max(0.0);
            (l_out, u_out)
        } else {
            (l * self.front_l_scale, u)
        };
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
            for s in shapes {
                let Shape::Paint { on, from, to, stripes, color } = *s else { continue };
                // 两足角色的鞋只穿在两只脚上，绝不把雨靴的前腿染色涂到翅膀上！
                if *slot == Slot::Feet && matches!(on, Limb::UpperArm | Limb::Forearm) {
                    continue;
                }
                // 翅膀全部用 Part::Forelow 绘制（自动带轮廓折线与浅色明暗），因此上臂染色映射至 Forelow 根部。
                let (part, from, to) = match on {
                    Limb::Torso => {
                        let to = if from == 0.0 && to <= 0.65 { 0.72 } else { to };
                        (Part::Body, from, to)
                    }
                    Limb::Neck => (Part::Neck, from, to),
                    Limb::UpperArm => (Part::Forelow, from * 0.72, to * 0.72),
                    Limb::Forearm => (Part::Forelow, 0.58 + from * 0.42, 0.58 + to * 0.42),
                    Limb::Thigh => (Part::Hindleg, from, to),
                    Limb::Shin => (Part::Hindlow, from, to),
                };
                let idx = part as usize + if *slot == Slot::Feet { 7 } else { 0 };
                // 同一部位（如毛衣同时染 UpperArm 和 Forearm）保留已写主袖时让后者覆盖对应段
                if *slot == Slot::Body && on == Limb::Forearm && paint[idx].color[3] > 0.0 {
                    continue;
                }
                paint[idx] = Paint {
                    color: rgb(colors[color], 1.0),
                    stripe: rgb(colors[1], stripes),
                    range: [from, to, 0.0, 0.0],
                };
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
                let shift = self.u * (-1.4 * self.hs) + self.f * (-0.8 * self.hs);
                vec![Mount {
                    origin: pose.head + shift,
                    center: pose.head + shift,
                    axes: [self.f, self.l, self.u],
                    scale: self.hs * 0.96,
                    thick: spec.head * 0.98,
                    ring: self.hs * 0.96,
                    from_left: true,
                    front_l_scale: 1.0,
                    back_l_scale: 1.0,
                    temple_drop: 0.0,
                    apply_waddle: true,
                }]
            }
            Slot::Eyes => {
                // 精确按眼睛球面真实 3D 坐标对准：
                // 眼睛在 eye_center + eye_f*(R*f_u) ± eye_l*(R*l_u) + eye_u*(R*u_u)
                // 服装镜片中心固定在 [18.0, ±8.2, 0.6]，据此求解原点与横向倍率，让三种眼镜全部正中眼睛。
                let eye_r = 18.0;
                let l_unit = spec.eye_sep.clamp(0.35, 0.72);
                let u_unit = 0.03 * (l_unit / 0.43) * 1.06;
                let f_unit = (1.0 - l_unit * l_unit - u_unit * u_unit).max(0.05).sqrt();
                let eye_f_dist = eye_r * f_unit;
                let eye_l_dist = eye_r * l_unit;
                let eye_u_dist = eye_r * u_unit;
                let eye_center = self.eye_center_local();
                // 镜片前表面比眼表多留 2.4 骨骼单位，避免墨镜/爱心镜陷进白脸，同时不悬空太远
                let origin = eye_center
                    + self.eye_f * ((eye_f_dist + 2.4 - 18.0) * self.hs)
                    + self.eye_u * ((eye_u_dist - 0.6) * self.hs);
                let front_l = eye_l_dist / 8.2;
                // 镜腿后端（f=4, l=18.5）贴合脸颊外缘，同时抵消 EYE_PITCH_COMP 倾角，沿头侧水平向后不翘到头顶
                let cheek_half = 4.6 * spec.head_width + 15.8;
                let back_l = ((cheek_half + 1.1) / 18.5).clamp(1.0, front_l.max(1.12));
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [self.eye_f, self.eye_l, self.eye_u],
                    scale: self.hs,
                    thick: spec.head,
                    ring: self.hs,
                    from_left: true,
                    front_l_scale: front_l,
                    back_l_scale: back_l,
                    temple_drop: 0.34,
                    apply_waddle: true,
                }]
            }
            Slot::Ears => {
                // 头戴式/入耳式耳机贴合圆脸颊两侧，头梁紧贴圆头顶外侧且入耳式耳机不悬空
                let hw = 1.0 + (spec.head_width - 1.0) * 0.5 + 0.03;
                let origin = pose.head + self.f * (-1.5 * self.hs) + self.u * (-0.5 * self.hs);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [self.f, self.l * hw, self.u],
                    scale: self.hs * 1.02,
                    thick: spec.head,
                    ring: self.hs * 1.02,
                    from_left: true,
                    front_l_scale: 1.0,
                    back_l_scale: 1.0,
                    temple_drop: 0.0,
                    apply_waddle: true,
                }]
            }
            Slot::Neck => {
                // 挂在清晰收窄的短脖子上，围巾/领结/项圈贴合在短嘴下方
                let center = V3::mix(pose.chest, pose.head, 0.46);
                let up = (pose.head - pose.chest).unit();
                let front = (v3(up.z, 0.0, -up.x) + v3(0.001, 0.0, 0.0)).unit();
                let r = 13.6 * spec.chub.max(self.hs * 0.96);
                vec![Mount {
                    origin: center + front * r,
                    center,
                    axes: [front, left, up],
                    scale: 1.0,
                    thick: 1.0,
                    ring: r,
                    from_left: false,
                    front_l_scale: 1.0,
                    back_l_scale: 1.0,
                    temple_drop: 0.0,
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
                    front_l_scale: 1.0,
                    back_l_scale: 1.0,
                    temple_drop: 0.0,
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
                    front_l_scale: 1.0,
                    back_l_scale: 1.0,
                    temple_drop: 0.0,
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
                        front_l_scale: 1.0,
                        back_l_scale: 1.0,
                        temple_drop: 0.0,
                        apply_waddle: false,
                    }
                })
                .into(),
        }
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
                        let mut p = m.at([f, l * side + sway * wave, u]);
                        if trails && !self.rolling {
                            p.z = p.z.max(r * 0.65 + 1.5);
                        }
                        (p, r)
                    };
                    let (a, b) = (end(from, sway[0], radii[0]), end(to, sway[1], radii[1]));
                    self.add_with(a, b, part, blend, e, m.apply_waddle);
                }
            }
            Shape::Ring { at: [f, l, u], size, thickness, segments, facing, mirror, color } => {
                let (part, e) = look(color);
                let r = thickness * m.thick;
                for side in sides(mirror) {
                    let l_center = l * side * m.front_l_scale;
                    let point = |i: usize| {
                        let a = i as f32 / segments as f32 * 2.0 * PI;
                        let (x, y) = if m.from_left { (-sin(a), cos(a)) } else { (cos(a), sin(a)) };
                        let (x, y) = (x * size[0], y * size[1]);
                        let ring = match facing {
                            Facing::Up => [x, y, 0.0],
                            Facing::Front => [0.0, y, x],
                        };
                        m.center + m.offset([f, l_center, u], m.scale) + m.offset(ring, m.ring)
                    };
                    for i in 0..segments {
                        self.add_with((point(i), r), (point(i + 1), r), part, 0.0, e, m.apply_waddle);
                    }
                }
            }
            Shape::Paint { .. } => {}
        }
    }
}
