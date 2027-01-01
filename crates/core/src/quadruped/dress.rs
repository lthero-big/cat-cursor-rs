//! 把服装拼到四足骨骼上。

use super::{
    rig::{rgb, Extra, Paint, Part, Rig, UP},
    QuadrupedSpec, Rgb,
};
use crate::{math::*, Facing, Garment, Limb, Shape, Slot};

/// 身上的服装和选定的颜色，按部位的顺序排列。
#[derive(Clone, Debug, Default)]
pub(super) struct Dressed(Vec<(Slot, Vec<Shape>, [Rgb; 2], bool)>);

impl Dressed {
    pub fn new(on: &[(&Garment, [Rgb; 2])]) -> Self {
        Dressed(on.iter().map(|(g, colors)| (g.slot, g.shapes.clone(), *colors, g.hides_ears)).collect())
    }
    pub fn hides_ears(&self) -> bool {
        self.0.iter().any(|(_, _, _, hides)| *hides)
    }
}

/// 一个部位在身上的位置：服装里的坐标怎么变成骨骼坐标。
struct Mount {
    origin: V3,
    /// 圆环的中心。脖子的坐标从表面算起，圆环却要绕着中间。
    center: V3,
    /// 前、左、上。
    axes: [V3; 3],
    scale: f32,
    /// 形状粗细的比例。
    thick: f32,
    /// 圆环半径的比例。
    ring: f32,
    /// 圆环从左边开始画，而不是从前面。
    from_left: bool,
    /// 宽脸（`head_width > 1`）眼镜腿向耳侧外展的附加宽度；默认 0 时与原公式逐比特一致。
    flare: f32,
}

impl Mount {
    fn offset(&self, [f, l, u]: [f32; 3], scale: f32) -> V3 {
        (self.axes[0] * f + self.axes[1] * l + self.axes[2] * u) * scale
    }
    fn at(&self, [f, l, u]: [f32; 3]) -> V3 {
        let l = if self.flare > 0.0 && l.abs() > 1e-4 {
            let back = ((16.0 - f) / 12.0).clamp(0.0, 1.0);
            l + l.signum() * self.flare * back
        } else {
            l
        };
        self.origin + self.offset([f, l, u], self.scale)
    }
}

impl Rig<'_> {
    pub fn dress(&mut self, worn: &Dressed, spec: &QuadrupedSpec, hip_r: f32, chest_r: f32, time: f32) -> [Paint; 14] {
        let mut paint = [Paint::default(); 14];
        for (slot, shapes, colors, hides_ears) in &worn.0 {
            for m in self.mounts(*slot, *hides_ears, spec, hip_r, chest_r) {
                for s in shapes {
                    self.shape(&m, s, colors, *slot == Slot::Back, time);
                }
            }
            for s in shapes {
                let Shape::Paint { on, from, to, stripes, color } = *s else { continue };
                let part = match on {
                    Limb::Torso => Part::Body,
                    Limb::Neck => Part::Neck,
                    Limb::UpperArm => Part::Foreleg,
                    Limb::Forearm => Part::Forelow,
                    Limb::Thigh => Part::Hindleg,
                    Limb::Shin => Part::Hindlow,
                };
                paint[part as usize + if *slot == Slot::Feet { 7 } else { 0 }] = Paint {
                    color: rgb(colors[color], 1.0),
                    stripe: rgb(colors[1], stripes),
                    range: [from, to, 0.0, 0.0],
                };
            }
        }
        paint
    }

    fn mounts(&self, slot: Slot, hides_ears: bool, spec: &QuadrupedSpec, hip_r: f32, chest_r: f32) -> Vec<Mount> {
        let pose = self.pose;
        let left = v3(0.0, 1.0, 0.0);
        match slot {
            Slot::Head if hides_ears => {
                let hw = (spec.head_width - 1.0).max(0.0);
                let s = self.hs * (1.0 + 0.08 * spec.fluff);
                let wide = 1.0 + 0.85 * hw;
                vec![Mount {
                    origin: pose.head,
                    center: pose.head,
                    axes: [self.f, self.l * wide, self.u],
                    scale: s,
                    thick: spec.head * (1.0 + 0.08 * spec.fluff),
                    ring: s,
                    from_left: true,
                    flare: 0.0,
                }]
            }
            Slot::Head => {
                let shift = self.u * ((1.4 * spec.fluff + 5.2 * spec.crown_puff) * self.hs);
                vec![Mount {
                    origin: pose.head + shift,
                    center: pose.head + shift,
                    axes: [self.f, self.l, self.u],
                    scale: self.hs,
                    thick: spec.head,
                    ring: self.hs,
                    from_left: true,
                    flare: 0.0,
                }]
            }
            Slot::Eyes => {
                let hw = (spec.head_width - 1.0).max(0.0);
                let shift = self.f * ((1.2 * spec.fluff + 1.8 * hw) * self.hs);
                let wide = 1.0 + 0.42 * hw;
                vec![Mount {
                    origin: pose.head + shift,
                    center: pose.head + shift,
                    axes: [self.f, self.l * wide, self.u],
                    scale: self.hs,
                    thick: spec.head,
                    ring: self.hs,
                    from_left: true,
                    flare: 4.6 * hw,
                }]
            }
            Slot::Ears => {
                let s = self.hs * (1.0 + 0.09 * spec.fluff + 0.14 * spec.crown_puff);
                let hw = 1.0 + (spec.head_width - 1.0) * 0.95;
                vec![Mount {
                    origin: pose.head,
                    center: pose.head,
                    axes: [self.f, self.l * hw, self.u],
                    scale: s,
                    thick: spec.head,
                    ring: s,
                    from_left: true,
                    flare: 0.0,
                }]
            }
            Slot::Neck => {
                let center = V3::mix(pose.chest, pose.head, 0.42);
                let up = (pose.head - pose.chest).unit();
                let front = (v3(up.z, 0.0, -up.x) + v3(0.001, 0.0, 0.0)).unit();
                let r = 12.6 * spec.chub.max(self.hs * (1.0 + 0.22 * spec.fluff));
                vec![Mount {
                    origin: center + front * r,
                    center,
                    axes: [front, left, up],
                    scale: 1.0,
                    thick: 1.0,
                    ring: r,
                    from_left: false,
                    flare: 0.0,
                }]
            }
            Slot::Body | Slot::Back => {
                let front = (pose.chest - pose.hip).unit();
                let up = V3::cross(front, left).unit();
                let origin = V3::mix(pose.hip, pose.chest, 0.5) + up * ((hip_r + chest_r) * 0.5);
                vec![Mount {
                    origin,
                    center: origin,
                    axes: [front * spec.body_length, left, up],
                    scale: spec.chub,
                    thick: spec.chub,
                    ring: spec.chub,
                    from_left: false,
                    flare: 0.0,
                }]
            }
            Slot::Feet => [pose.fl, pose.fr, pose.hl, pose.hr]
                .map(|paw| Mount {
                    origin: paw,
                    center: paw,
                    axes: [v3(1.0, 0.0, 0.0), left, v3(0.0, 0.0, 1.0)],
                    scale: 1.0,
                    thick: 1.0,
                    ring: 1.0,
                    from_left: false,
                    flare: 0.0,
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
                        // 披风拖到地上时贴着地面，不穿下去
                        if trails && !self.rolling {
                            p.z = p.z.max(r * 0.6);
                        }
                        (p, r)
                    };
                    let (a, b) = (end(from, sway[0], radii[0]), end(to, sway[1], radii[1]));
                    self.add(a, b, part, blend, e);
                }
            }
            Shape::Ring { at: [f, l, u], size, thickness, segments, facing, mirror, color } => {
                let (part, e) = look(color);
                let r = thickness * m.thick;
                for side in sides(mirror) {
                    let point = |i: usize| {
                        let a = i as f32 / segments as f32 * 2.0 * PI;
                        let (x, y) = if m.from_left { (-sin(a), cos(a)) } else { (cos(a), sin(a)) };
                        let (x, y) = (x * size[0], y * size[1]);
                        let ring = match facing {
                            Facing::Up => [x, y, 0.0],
                            Facing::Front => [0.0, y, x],
                        };
                        m.center + m.offset([f, l * side, u], m.scale) + m.offset(ring, m.ring)
                    };
                    for i in 0..segments {
                        self.add((point(i), r), (point(i + 1), r), part, 0.0, e);
                    }
                }
            }
            Shape::Paint { .. } => {}
        }
    }
}
