//! 四足角色玩耍四种闲置玩具时的目标姿势。
//!
//! 独立成文件以减少与换装改造的合并冲突；公式与上游 `windows/Toys.cs`（`f4417f81`）一致。

use super::Pose;
use crate::{math::*, toy::bat, Toy};

pub(super) fn pose(p: &mut Pose, toy: Toy, t: f32, extra_outline: f32) {
    let spot = toy.spot(t).p;
    let (y, z) = (spot.y, spot.z);
    p.tail_base = v3(-13.0, 0.0, -4.0);
    p.tail_up = 0.35;
    p.tail_curl = 0.1;
    p.tail_side = sin(t * 5.0) * 0.6;
    p.tail_side_curl = sin(t * 5.0 - 0.9) * 0.12;

    match toy {
        Toy::Mouse => {
            let u = t.rem_euclid(5.6);
            p.tail_base = v3(-11.0, 0.0, 5.0);
            p.tail_up = 1.0;
            if u < 2.8 {
                // 压低前身，屁股左右扭动准备扑
                let w = if u > 1.7 { 1.0 } else { 0.3 };
                p.hip = v3(-15.0, sin(t * 17.0) * 2.6 * w, 33.0);
                p.chest = v3(9.0, 0.0, 20.0);
                p.head = v3(20.0, y * 0.22, 35.0);
                p.head_pitch = -0.12;
                p.head_yaw = y * 0.034;
                p.fl = v3(25.0, 6.0, 5.0);
                p.fr = v3(25.0, -6.0, 5.0);
                p.tail_side = sin(t * 9.0) * 0.5;
            } else if u < 3.1 {
                // 扑跳
                p.lift = 15.0 * sin((u - 2.8) / 0.3 * PI);
                p.squash = 0.07;
                p.hip = v3(-10.0, 0.0, 35.0);
                p.chest = v3(15.0, 0.0, 33.0);
                p.head = v3(28.0, 0.0, 49.0);
                p.head_pitch = -0.25;
                p.fl = v3(36.0, 6.0, 20.0);
                p.fr = v3(36.0, -6.0, 20.0);
            } else if u < 4.6 {
                // 按住了
                let b = sin(t * 12.0) * 1.3;
                p.hip = v3(-13.0, 0.0, 36.0);
                p.chest = v3(15.0, 0.0, 21.0);
                p.head = v3(25.0, 0.0, 38.0 + b);
                p.head_pitch = -0.3 + b * 0.04;
                p.head_roll = sin(t * 6.0) * 0.12;
                p.fl = v3(42.0, 6.0, 7.0);
                p.fr = v3(42.0, -6.0, 7.0);
                p.squash = if u < 3.25 { -0.1 } else { 0.0 };
                p.tail_side = sin(t * 11.0) * 0.5;
            } else {
                // 放开它
                p.hip = v3(-14.0, 0.0, 28.0);
                p.chest = v3(6.0, 0.0, 29.0);
                p.head = v3(17.0, 0.0, 51.0);
                p.head_roll = 0.2;
                p.head_pitch = -0.1;
                p.fl = v3(24.0, 7.0, 5.0);
                p.fr = v3(20.0, -7.0, 5.0);
            }
        }
        Toy::Feather => {
            let c = t / 0.7;
            let q = frac(c);
            let jump = (c.floor() as i32).rem_euclid(4) == 3;
            let left = y > 0.0;
            p.hip = v3(-9.0, 0.0, 18.0);
            p.chest = v3(3.0, 0.0, 38.0);
            p.head = v3(9.0, y * 0.18, 63.0);
            p.hip_r = 18.0;
            p.chest_r = 14.0;
            p.fl = v3(13.0, 6.0, 5.0);
            p.fr = v3(13.0, -6.0, 5.0);
            p.hl = v3(3.0, 11.0, 5.0);
            p.hr = v3(3.0, -11.0, 5.0);
            p.head_yaw = y * 0.03;
            p.head_pitch = 0.1 + (z - 47.0) * 0.02;
            p.head_roll = y * 0.01;
            if jump && q < 0.6 {
                let k = sin(q / 0.6 * PI);
                p.lift = 9.0 * k;
                p.hip.z += 8.0 * k;
                p.squash = 0.06 * k;
                p.fl = v3(31.0, y + 5.0, z - 8.0);
                p.fr = v3(31.0, y - 5.0, z - 8.0);
            } else {
                let to = if q < 0.45 {
                    v3(30.0, y, z - 6.0 + 6.0 * cos(q / 0.45 * PI))
                } else {
                    v3(23.0, if left { 8.0 } else { -8.0 }, 27.0)
                };
                if left {
                    p.fl = to;
                } else {
                    p.fr = to;
                }
            }
        }
        Toy::Fish => {
            let u = t.rem_euclid(6.4);
            if u < 2.1 {
                let q = frac(u / 0.7);
                let left = ((u / 0.7).floor() as i32).rem_euclid(2) == 0;
                crouch(p);
                p.head.z += (z - 6.0) * 0.35;
                p.head_pitch = -0.3 + (z - 6.0) * 0.025;
                let paw = if q < 0.25 {
                    v3(38.0, if left { 3.0 } else { -3.0 }, 9.0)
                } else {
                    v3(28.0, if left { 7.0 } else { -7.0 }, 5.0 + 14.0 * smooth((q - 0.6) / 0.3))
                };
                if left {
                    p.fl = paw;
                } else {
                    p.fr = paw;
                }
            } else if u < 5.4 {
                // 仰面抱着小鱼蹬腿
                let k = sin(t * 15.0) * 6.0;
                p.roll_x = PI * 0.92;
                // 相对上游（lift=2, ear_back=0）微调抬高与耳后折，避免兔子长耳在 240×220 画布底边被裁切；
                // 描边加粗时按多出的宽度同步抬高，保证 200% 描边下也不被底边切掉（默认描边 extra_outline=0 不变）。
                p.lift = 6.0 + extra_outline * 5.5;
                p.hip = v3(-16.0, 0.0, 33.0);
                p.chest = v3(12.0, 0.0, 34.0);
                p.head = v3(31.0, 0.0, 33.0);
                p.head_pitch = -0.6;
                p.head_yaw = 0.3;
                p.ear_back = 0.65;
                p.fl = v3(13.0, 9.0, -4.0);
                p.fr = v3(13.0, -9.0, -4.0);
                p.hl = v3(-15.0 + k, 7.0, -2.0);
                p.hr = v3(-15.0 - k, -7.0, -2.0);
                p.tail_up = 0.0;
                p.tail_curl = 0.03;
                p.tail_base = v3(-13.0, 0.0, 0.0);
            } else {
                crouch(p);
            }
        }
        Toy::Yarn => {
            let (a, q, high) = bat(t);
            crouch(p);
            p.head.y = y * 0.3;
            p.head_yaw = y * 0.035;
            p.head_roll = -y * 0.008;
            if high {
                p.head.z += (z - 8.0) * 0.3;
                p.head_pitch += (z - 8.0) * 0.022;
            }
            let hit = v3(36.0, a * (12.0 - 10.0 * (q / 0.25).min(1.0)), 11.0);
            let wait = v3(30.0, -a * 13.0, 7.0 + 11.0 * smooth((q - 0.45) / 0.3));
            if q < 0.35 {
                if a > 0.0 {
                    p.fl = hit;
                } else {
                    p.fr = hit;
                }
            }
            if q > 0.45 {
                if a > 0.0 {
                    p.fr = wait;
                } else {
                    p.fl = wait;
                }
            }
        }
    }
}

/// 扑向毛线球：压低身子扭两下，跃起，前爪按在球上。
pub(super) fn pounce(p: &mut Pose, t: f32) {
    p.tail_side = sin(t * 14.0) * 0.5;
    if t < 0.3 {
        p.hip = v3(-15.0, sin(t * 26.0) * 2.4, 32.0);
        p.chest = v3(8.0, 0.0, 21.0);
        p.head = v3(19.0, 0.0, 37.0);
        p.head_pitch = -0.1;
        p.fl = v3(24.0, 6.0, 5.0);
        p.fr = v3(24.0, -6.0, 5.0);
    } else if t < 0.5 {
        p.lift = 13.0 * sin((t - 0.3) / 0.2 * PI);
        p.squash = 0.06;
        p.hip = v3(-10.0, 0.0, 34.0);
        p.chest = v3(14.0, 0.0, 33.0);
        p.head = v3(26.0, 0.0, 50.0);
        p.head_pitch = -0.2;
        p.fl = v3(35.0, 6.0, 22.0);
        p.fr = v3(35.0, -6.0, 22.0);
    } else {
        p.hip = v3(-13.0, 0.0, 34.0);
        p.chest = v3(13.0, 0.0, 27.0);
        p.head = v3(22.0, 0.0, 46.0);
        p.head_pitch = -0.25;
        p.fl = v3(36.0, 6.0, 17.0);
        p.fr = v3(36.0, -6.0, 17.0);
        p.squash = if t < 0.6 { -0.07 } else { 0.0 };
    }
}

/// 半蹲着拨球；伸哪只爪、伸到哪里由 `State::bat` 决定。
pub(super) fn swat(p: &mut Pose, t: f32) {
    p.hip = v3(-15.0, 0.0, 29.0);
    p.chest = v3(8.0, 0.0, 30.0);
    p.head = v3(18.0, 0.0, 51.0);
    p.head_pitch = -0.1;
    p.tail_side = sin(t * 12.0) * 0.5;
}

fn crouch(p: &mut Pose) {
    p.hip = v3(-11.0, 0.0, 18.0);
    p.chest = v3(6.0, 0.0, 30.0);
    p.head = v3(17.0, 0.0, 50.0);
    p.hip_r = 18.0;
    p.chest_r = 14.0;
    p.head_pitch = -0.22;
    p.fl = v3(19.0, 7.0, 5.0);
    p.fr = v3(19.0, -7.0, 5.0);
    p.hl = v3(-1.0, 11.0, 5.0);
    p.hr = v3(-1.0, -11.0, 5.0);
}
