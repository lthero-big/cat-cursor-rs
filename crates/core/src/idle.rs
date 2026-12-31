//! 闲置动作只采样姿势。时间来自 State，打断时沿用骨骼弹簧、图片限速和 spin_offset。
use crate::{math::*, quadruped::Pose, PictureFrame};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleMove {
    Sway,
    Pounce,
    Nod,
    Hop,
    Spin,
    Loaf,
}

// 两种画法共用起跳、落地和节拍。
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
    loaf: f32,
}

impl IdleMove {
    pub const ALL: [Self; 6] = [Self::Sway, Self::Pounce, Self::Nod, Self::Hop, Self::Spin, Self::Loaf];

    pub fn duration(self) -> f32 {
        match self {
            Self::Sway => 2.4,
            Self::Pounce => 2.2,
            Self::Nod => 2.0,
            Self::Hop => 1.8,
            Self::Spin => 1.6,
            Self::Loaf => 4.0,
        }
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
                m.sway = wave(0.31) * m.crouch;
                m.reach = launch * (1.0 - smooth((t - 1.42) / 0.4));
                m.forward = 24.0 * smooth((t - 0.98) / 0.4) * (1.0 - smooth((t - 1.56) / 0.64));
                m.lift = 15.0 * arc((t - 1.0) / 0.4);
                m.compress = arc((t - 1.35) / 0.32);
                // 落地后交替收脚，退回起点。
                m.step = sin((t - 1.56) * 2.0 * PI / 0.32) * smooth((t - 1.56) / 0.1) * fade(0.1);
            }
            Self::Nod => {
                let b = 0.5 * (1.0 - cos(4.0 * PI * t));
                m.beat = b * b * fade(0.12);
                m.sway = 0.25 * wave(1.0) * fade(0.2);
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
        p.tail_up -= 0.42 * m.sway.abs() + 0.16 * m.beat;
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
        p.hip.z += 4.0 * m.crouch - 2.5 * m.beat - 16.0 * m.loaf;
        p.chest.z -= 15.0 * m.crouch + 4.0 * m.beat + 17.0 * m.loaf;
        p.head.z -= 18.0 * m.crouch + 10.0 * m.beat + 21.0 * m.loaf;
        p.head_pitch -= 0.51 * m.beat + 0.18 * m.loaf;
        p.ear_back += 0.35 * m.reach + 0.22 * m.beat;
        p.eye_open -= 0.48 * m.loaf;
        p.lift += m.lift;
        p.squash -= 0.14 * m.compress;
        p.mouth += 0.38 * m.lift / 27.0;
        for joint in [&mut p.hip, &mut p.chest, &mut p.head, &mut p.fl, &mut p.fr, &mut p.hl, &mut p.hr] {
            joint.x += m.forward;
        }
        for foot in [&mut p.fl, &mut p.fr] {
            foot.x += 8.0 * m.crouch + 16.0 * m.reach - 9.0 * m.loaf;
            foot.z += 0.18 * m.lift + 3.0 * m.loaf;
        }
        for foot in [&mut p.hl, &mut p.hr] {
            foot.x += 6.0 * m.loaf - 0.36 * m.lift;
        }
        p.fl.z += 7.0 * m.step.max(0.0);
        p.hr.z += 7.0 * m.step.max(0.0);
        p.fr.z += 7.0 * (-m.step).max(0.0);
        p.hl.z += 7.0 * (-m.step).max(0.0);
    }

    pub(crate) fn picture(self, t: f32, dir: f32, p: &mut PictureFrame) {
        let m = self.motion(t);
        let squash = 0.22 * m.crouch + 0.16 * m.beat + 0.2 * m.compress + 0.28 * m.loaf - 0.004 * m.lift;
        p.scale[0] += squash;
        p.scale[1] -= squash;
        p.at[0] += dir * m.forward;
        p.at[1] += m.lift;
        p.shadow[0] += dir * m.forward;
        p.rotation += 0.24 * m.sway - dir * (0.1 * m.beat + 0.22 * m.reach);
        if self == Self::Spin {
            // 绕贴纸中心转，起止仍锚定在脚下。
            let dy = (0.5 - p.foot) * p.side * p.scale[1];
            p.at[1] += dy;
            p.foot = 0.5;
            p.rotation = self.turn(t);
        }
    }
}
