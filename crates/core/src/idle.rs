//! 闲置动作只采样姿势，并集中存放各动作的时长、权重与适用场景。
//! 时间来自 State，打断时沿用骨骼弹簧、图片限速和 spin_offset。
use crate::{biped::BipedPose, math::*, quadruped::Pose, PictureFrame, Rng};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdleMove {
    Sway,
    Pounce,
    Nod,
    Hop,
    Spin,
    Loaf,
}

/// 单个闲置动作的参数描述；新增动作时只需在 [`IdleMove::SPECS`] 补一条并写曲线。
#[derive(Clone, Copy, Debug)]
pub struct IdleSpec {
    pub kind: IdleMove,
    pub duration: f32,
    /// 随机权重：安静动作更常见，剧烈动作更少。
    pub weight: f64,
    /// 晕倒起身后的缓冲期是否适合出现（避免刚转晕又立刻原地转圈或剧烈蹦跳）。
    pub after_fall: bool,
}

// 两种画法共用起跳、落地、节拍和后退步态。
#[derive(Default)]
struct Motion {
    sway: f32,
    crouch: f32,
    reach: f32,
    forward: f32,
    beat: f32,
    lift: f32,
    compress: f32,
    step: f32,
    retreat_x: f32,
    loaf: f32,
}

impl IdleMove {
    /// 全部闲置动作的参数表：新增动作只改这里与对应的姿态曲线。
    pub const SPECS: [IdleSpec; 6] = [
        IdleSpec { kind: Self::Sway, duration: 2.4, weight: 2.0, after_fall: true },
        IdleSpec { kind: Self::Pounce, duration: 2.2, weight: 1.0, after_fall: false },
        IdleSpec { kind: Self::Nod, duration: 2.0, weight: 2.0, after_fall: true },
        IdleSpec { kind: Self::Hop, duration: 1.8, weight: 1.0, after_fall: false },
        IdleSpec { kind: Self::Spin, duration: 1.6, weight: 1.0, after_fall: false },
        IdleSpec { kind: Self::Loaf, duration: 4.0, weight: 3.0, after_fall: true },
    ];

    pub const ALL: [Self; 6] = [Self::Sway, Self::Pounce, Self::Nod, Self::Hop, Self::Spin, Self::Loaf];

    pub const fn spec(self) -> IdleSpec {
        match self {
            Self::Sway => Self::SPECS[0],
            Self::Pounce => Self::SPECS[1],
            Self::Nod => Self::SPECS[2],
            Self::Hop => Self::SPECS[3],
            Self::Spin => Self::SPECS[4],
            Self::Loaf => Self::SPECS[5],
        }
    }

    pub const fn duration(self) -> f32 {
        self.spec().duration
    }

    /// 按权重随机抽取一个闲置动作，避开上一次 `last`；`max_secs` 为 `Some` 时仅选能放进该时长的动作。
    pub fn pick(rng: &mut Rng, last: Option<Self>, after_fall: bool, max_secs: Option<f64>) -> Option<Self> {
        let mut total = 0.0;
        let mut candidates = [Self::Sway; 6];
        let mut weights = [0.0; 6];
        let mut count = 0usize;
        for spec in Self::SPECS {
            if Some(spec.kind) == last {
                continue;
            }
            if after_fall && !spec.after_fall {
                continue;
            }
            if let Some(limit) = max_secs {
                if f64::from(spec.duration) > limit + 1e-6 {
                    continue;
                }
            }
            candidates[count] = spec.kind;
            weights[count] = spec.weight;
            total += spec.weight;
            count += 1;
        }
        if count == 0 {
            return None;
        }
        let mut roll = rng.range(0.0, total);
        for i in 0..count {
            roll -= weights[i];
            if roll <= 0.0 {
                return Some(candidates[i]);
            }
        }
        Some(candidates[count - 1])
    }

    pub(crate) fn turn(self, t: f32) -> f32 {
        if self == Self::Spin {
            2.0 * PI * smooth(t / self.duration())
        } else {
            0.0
        }
    }

    fn motion(self, t: f32) -> Motion {
        let mut m = Motion::default();
        if t >= self.duration() {
            return m;
        }
        let fade = |d| smooth(t / d) * smooth((self.duration() - t) / d);
        let wave = |period| sin(2.0 * PI * t / period);
        let arc = |u: f32| (4.0 * u * (1.0 - u)).max(0.0);
        match self {
            Self::Sway => m.sway = wave(0.8) * fade(0.32),
            Self::Pounce => {
                let launch = smooth((t - 0.92) / 0.24);
                m.crouch = smooth(t / 0.32) * (1.0 - launch);
                m.sway = 1.25 * wave(0.30) * m.crouch;
                m.reach = launch * (1.0 - smooth((t - 1.42) / 0.4));
                m.forward = 36.0 * smooth((t - 0.98) / 0.4) * (1.0 - smooth((t - 1.54) / 0.66));
                m.lift = 23.0 * arc((t - 1.0) / 0.4);
                m.compress = 1.35 * arc((t - 1.35) / 0.32);
                // 落地后交替小碎步退回起点：悬空时往后收脚、落地时向前撑地抵消后退，防止脚底打滑。
                let retreat = smooth((t - 1.54) / 0.1) * fade(0.1);
                let phase = (t - 1.54) * 2.0 * PI / 0.26;
                m.step = 1.2 * sin(phase) * retreat;
                m.retreat_x = 4.2 * cos(phase) * retreat;
            }
            Self::Nod => {
                let b = 0.5 * (1.0 - cos(4.0 * PI * t));
                m.beat = b * b.sqrt() * fade(0.12);
                m.sway = 0.35 * wave(1.0) * fade(0.2);
            }
            Self::Hop => {
                let cycle = t % 0.6;
                m.compress = arc(cycle / 0.18) * fade(0.06);
                m.lift = 27.0 * arc((cycle - 0.18) / 0.42) * fade(0.06);
            }
            Self::Spin => m.step = wave(0.32) * fade(0.25),
            Self::Loaf => m.loaf = fade(0.64),
        }
        m
    }

    pub(crate) fn pose(self, t: f32, side: f32, p: &mut Pose) {
        let m = self.motion(t);
        p.hip.y += 10.0 * m.sway;
        p.chest.y += 4.0 * m.sway;
        p.head_roll += 0.16 * m.sway;
        p.tail_side += 0.95 * m.sway;
        p.tail_up -= 0.42 * m.sway.abs() + 0.28 * m.beat;
        if m.loaf > 0.0 {
            // 趴下时直接向固定贴地姿势插值，覆盖待机尾巴摆动，仅保留轻微尾尖动作。
            let mix = |a: f32, b: f32| a + (b - a) * m.loaf;
            p.tail_base = V3::mix(p.tail_base, v3(-13.0, 0.0, -11.5), m.loaf);
            p.tail_up = mix(p.tail_up, -0.20);
            p.tail_curl = mix(p.tail_curl, -0.02);
            p.tail_side = mix(p.tail_side, side * 0.96);
            p.tail_side_curl = mix(p.tail_side_curl, side * 0.36);
            p.tail_wave = mix(p.tail_wave, 0.025);
        }
        p.hip.z += 7.0 * m.crouch - 4.5 * m.beat - 16.0 * m.loaf;
        p.chest.z -= 19.0 * m.crouch + 7.0 * m.beat + 17.0 * m.loaf;
        p.head.x += 4.5 * m.beat;
        p.head.z -= 24.0 * m.crouch + 15.5 * m.beat + 21.0 * m.loaf;
        p.head_pitch -= 0.74 * m.beat + 0.18 * m.loaf;
        p.ear_back += 0.42 * m.reach + 0.34 * m.beat;
        p.eye_open -= 0.48 * m.loaf;
        p.lift += m.lift;
        p.squash -= 0.14 * m.compress + 0.05 * m.beat;
        p.mouth += 0.38 * m.lift / 27.0;
        for joint in [&mut p.hip, &mut p.chest, &mut p.head, &mut p.fl, &mut p.fr, &mut p.hl, &mut p.hr] {
            joint.x += m.forward;
        }
        for foot in [&mut p.fl, &mut p.fr] {
            foot.x += 10.0 * m.crouch + 20.0 * m.reach - 9.0 * m.loaf;
            foot.z += 0.18 * m.lift + 3.0 * m.loaf;
        }
        for foot in [&mut p.hl, &mut p.hr] {
            foot.x += 6.0 * m.loaf - 0.36 * m.lift;
        }
        p.fl.z += 7.0 * m.step.max(0.0);
        p.hr.z += 7.0 * m.step.max(0.0);
        p.fr.z += 7.0 * (-m.step).max(0.0);
        p.hl.z += 7.0 * (-m.step).max(0.0);
        p.fl.x += m.retreat_x;
        p.hr.x += m.retreat_x;
        p.fr.x -= m.retreat_x;
        p.hl.x -= m.retreat_x;
    }

    pub(crate) fn biped_pose(self, t: f32, p: &mut BipedPose) {
        let m = self.motion(t);
        p.body_roll += 0.16 * m.sway;
        p.pelvis.y += 4.5 * m.sway;
        p.chest.y += 3.0 * m.sway;
        p.head.y += 2.2 * m.sway;
        p.head_roll += 0.14 * m.sway;
        p.tail_wag += 0.85 * m.sway;

        // 压低蓄力 / 点头 / 浮水揣翅趴着
        p.pelvis.z -= 7.0 * m.crouch + 3.0 * m.beat + 11.5 * m.loaf;
        p.chest.z -= 9.0 * m.crouch + 5.0 * m.beat + 13.5 * m.loaf;
        p.head.x += 4.0 * m.beat + 1.0 * m.loaf;
        p.head.z -= 11.0 * m.crouch + 11.0 * m.beat + 15.0 * m.loaf;
        p.body_pitch += 0.22 * m.crouch + 0.12 * m.beat + 0.08 * m.loaf;
        p.head_pitch -= 0.58 * m.beat + 0.06 * m.loaf;
        p.eye_open -= 0.48 * m.loaf;
        p.lift += m.lift * 0.9;
        p.squash -= 0.12 * m.compress + 0.05 * m.beat;
        p.mouth += 0.35 * m.lift / 27.0;

        // 翅膀跟着扭动、扑跳、蹦跳与转圈展开，趴着时贴身收拢
        let spread = m.reach * 8.0
            + (m.lift / 27.0) * 9.0
            + m.sway.abs() * 3.0
            + (self == Self::Spin) as u8 as f32 * 5.0 * m.step.abs();
        let wing_up = m.reach * 6.0 + (m.lift / 27.0) * 10.0 - 11.5 * m.loaf - 5.0 * m.crouch;
        p.wing_l_mid.y += spread * 0.7;
        p.wing_l_tip.y += spread;
        p.wing_l_mid.z += wing_up * 0.8;
        p.wing_l_tip.z += wing_up;
        p.wing_r_mid.y -= spread * 0.7;
        p.wing_r_tip.y -= spread;
        p.wing_r_mid.z += wing_up * 0.8;
        p.wing_r_tip.z += wing_up;
        if m.reach > 0.0 {
            p.wing_l_mid.x += 10.0 * m.reach;
            p.wing_r_mid.x += 10.0 * m.reach;
            p.wing_l_tip.x += 16.0 * m.reach;
            p.wing_r_tip.x += 16.0 * m.reach;
            p.wing_l_tip.y += 6.0 * m.reach;
            p.wing_r_tip.y -= 6.0 * m.reach;
        }

        // 扑跳整体前移（收在画布安全范围内），落地后交替小碎步退回防打滑
        let fwd = m.forward * 0.72;
        for joint in [
            &mut p.pelvis,
            &mut p.chest,
            &mut p.head,
            &mut p.wing_l_mid,
            &mut p.wing_l_tip,
            &mut p.wing_r_mid,
            &mut p.wing_r_tip,
            &mut p.foot_l,
            &mut p.foot_r,
        ] {
            joint.x += fwd;
        }
        p.foot_l.z += 6.5 * m.step.max(0.0);
        p.foot_r.z += 6.5 * (-m.step).max(0.0);
        p.foot_l.x += m.retreat_x + 4.0 * m.loaf;
        p.foot_r.x -= m.retreat_x - 4.0 * m.loaf;
    }

    pub(crate) fn picture(self, t: f32, dir: f32, p: &mut PictureFrame) {
        let m = self.motion(t);
        let squash = 0.30 * m.crouch + 0.26 * m.beat + 0.20 * m.compress + 0.28 * m.loaf - 0.004 * m.lift;
        p.scale[0] += squash;
        p.scale[1] -= squash;
        p.at[0] += dir * m.forward;
        p.at[1] += m.lift;
        p.shadow[0] += dir * m.forward;
        p.rotation += 0.24 * m.sway - dir * (0.18 * m.beat + 0.30 * m.reach);
        if self == Self::Spin {
            // 绕贴纸中心转，起止仍锚定在脚下。
            let dy = (0.5 - p.foot) * p.side * p.scale[1];
            p.at[1] += dy;
            p.foot = 0.5;
            p.rotation = self.turn(t);
        }
    }
}
