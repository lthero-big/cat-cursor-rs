//! 两足角色玩耍四种闲置玩具及追扑毛线球时的目标姿势。

use super::BipedPose;
use crate::{math::*, toy::bat, Toy};

pub(super) fn pose(p: &mut BipedPose, toy: Toy, t: f32) {
    let spot = toy.spot(t).p;
    let (y, z) = (spot.y, spot.z);
    p.tail_wag = sin(t * 7.0) * 0.45;

    match toy {
        Toy::Mouse => {
            let u = t.rem_euclid(5.6);
            if u < 2.8 {
                // 压低身子、摇晃圆屁股准备扑
                let w = if u > 1.7 { 1.0 } else { 0.35 };
                p.pelvis = v3(-6.0, sin(t * 16.0) * 2.8 * w, 24.0);
                p.chest = v3(5.5, 0.0, 30.0);
                p.head = v3(10.5, y * 0.2, 52.0);
                p.body_pitch = 0.22;
                p.head_pitch = -0.05;
                p.head_yaw = (y * 0.032).clamp(-0.55, 0.55);
                p.wing_l_mid = v3(-3.0, 26.0, 34.0);
                p.wing_l_tip = v3(-12.0, 28.0, 32.0);
                p.wing_r_mid = v3(-3.0, -26.0, 34.0);
                p.wing_r_tip = v3(-12.0, -28.0, 32.0);
                p.tail_wag = sin(t * 11.0) * 0.65;
            } else if u < 3.1 {
                // 扑翅前扑
                p.lift = 14.0 * sin((u - 2.8) / 0.3 * PI);
                p.squash = 0.07;
                p.body_pitch = 0.16;
                p.pelvis = v3(-2.0, 0.0, 28.0);
                p.chest = v3(8.5, 0.0, 36.0);
                p.head = v3(13.0, 0.0, 58.0);
                p.head_pitch = -0.10;
                p.wing_l_mid = v3(12.0, 20.0, 36.0);
                p.wing_l_tip = v3(25.0, 11.0, 24.0);
                p.wing_r_mid = v3(12.0, -20.0, 36.0);
                p.wing_r_tip = v3(25.0, -11.0, 24.0);
            } else if u < 4.6 {
                // 压低身子按住小老鼠
                let b = sin(t * 12.0) * 1.2;
                p.pelvis = v3(-5.0, 0.0, 23.0);
                p.chest = v3(7.0, 0.0, 29.0);
                p.head = v3(12.0, 0.0, 50.0 + b);
                p.body_pitch = 0.24;
                p.head_pitch = -0.18 + b * 0.04;
                p.head_roll = sin(t * 6.0) * 0.12;
                p.wing_l_mid = v3(14.0, 16.0, 24.0);
                p.wing_l_tip = v3(29.0, 8.0, 10.0);
                p.wing_r_mid = v3(14.0, -16.0, 24.0);
                p.wing_r_tip = v3(29.0, -8.0, 10.0);
                p.squash = if u < 3.25 { -0.10 } else { 0.0 };
                p.tail_wag = sin(t * 12.0) * 0.6;
            } else {
                // 放开它歪头看
                p.pelvis = v3(-6.0, 0.0, 26.0);
                p.chest = v3(4.5, 0.0, 34.5);
                p.head = v3(7.5, 0.0, 58.0);
                p.head_roll = 0.18;
                p.head_pitch = 0.05;
            }
        }
        Toy::Feather => {
            let c = t / 0.7;
            let q = frac(c);
            let jump = (c.floor() as i32).rem_euclid(4) == 3;
            let left = y > 0.0;
            crouch(p);
            p.head.y = y * 0.16;
            p.head_yaw = (y * 0.028).clamp(-0.5, 0.5);
            p.head_pitch = 0.16 + ((z - 47.0) * 0.018).clamp(-0.2, 0.35);
            p.head_roll = (y * 0.008).clamp(-0.18, 0.18);
            if jump && q < 0.6 {
                let k = sin(q / 0.6 * PI);
                p.lift = 10.0 * k;
                p.squash = 0.06 * k;
                p.wing_l_mid = v3(10.0, 21.0, 36.0 + 6.0 * k);
                p.wing_l_tip = v3(22.0, y * 0.5 + 10.0, (z - 6.0).clamp(24.0, 56.0));
                p.wing_r_mid = v3(10.0, -21.0, 36.0 + 6.0 * k);
                p.wing_r_tip = v3(22.0, y * 0.5 - 10.0, (z - 6.0).clamp(24.0, 56.0));
            } else {
                let mid = if q < 0.45 {
                    v3(10.0, if left { 20.0 } else { -20.0 }, 34.0 + 4.0 * cos(q / 0.45 * PI))
                } else {
                    v3(4.0, if left { 22.0 } else { -22.0 }, 29.0)
                };
                let tip = if q < 0.45 {
                    v3(24.0, y.clamp(-14.0, 14.0), (z - 6.0 + 5.0 * cos(q / 0.45 * PI)).clamp(20.0, 54.0))
                } else {
                    v3(14.0, if left { 16.0 } else { -16.0 }, 26.0)
                };
                if left {
                    p.wing_l_mid = mid;
                    p.wing_l_tip = tip;
                } else {
                    p.wing_r_mid = mid;
                    p.wing_r_tip = tip;
                }
            }
        }
        Toy::Fish => {
            let u = t.rem_euclid(6.4);
            if u < 2.1 {
                let q = frac(u / 0.7);
                let left = ((u / 0.7).floor() as i32).rem_euclid(2) == 0;
                crouch(p);
                p.head.z += ((z - 6.0) * 0.25).clamp(-4.0, 8.0);
                p.head_pitch = -0.10 + ((z - 6.0) * 0.02).clamp(-0.2, 0.25);
                let (mid, tip) = if q < 0.25 {
                    (v3(12.0, if left { 17.0 } else { -17.0 }, 24.0), v3(28.0, if left { 5.0 } else { -5.0 }, 11.0))
                } else {
                    let lift = 12.0 * smooth((q - 0.6) / 0.3);
                    (
                        v3(8.0, if left { 20.0 } else { -20.0 }, 26.0 + lift * 0.4),
                        v3(18.0, if left { 13.0 } else { -13.0 }, 13.0 + lift),
                    )
                };
                if left {
                    p.wing_l_mid = mid;
                    p.wing_l_tip = tip;
                } else {
                    p.wing_r_mid = mid;
                    p.wing_r_tip = tip;
                }
            } else if u < 5.4 {
                // 仰面抱着小鱼，两条橙色鸭蹼欢快蹬腿
                let k = sin(t * 14.0) * 5.5;
                p.roll_x = PI * 0.88;
                p.lift = 7.0;
                p.pelvis = v3(-5.0, 0.0, 27.0);
                p.chest = v3(5.0, 0.0, 35.0);
                p.head = v3(11.0, 0.0, 56.0);
                p.head_pitch = -0.25;
                p.head_yaw = 0.25;
                p.wing_l_mid = v3(10.0, 17.0, 28.0);
                p.wing_l_tip = v3(18.0, 10.0, 16.0);
                p.wing_r_mid = v3(10.0, -17.0, 28.0);
                p.wing_r_tip = v3(18.0, -10.0, 16.0);
                p.foot_l = v3(-4.0 + k, 10.0, 3.0);
                p.foot_r = v3(-4.0 - k, -10.0, 3.0);
                p.foot_l_pitch = 0.35;
                p.foot_r_pitch = -0.35;
            } else {
                crouch(p);
            }
        }
        Toy::Yarn => {
            let (a, q, high) = bat(t);
            crouch(p);
            p.head.y = y * 0.25;
            p.head_yaw = (y * 0.03).clamp(-0.5, 0.5);
            p.head_roll = (-y * 0.008).clamp(-0.18, 0.18);
            if high {
                p.head.z += ((z - 8.0) * 0.22).clamp(-3.0, 8.0);
                p.head_pitch += ((z - 8.0) * 0.018).clamp(-0.15, 0.25);
            }
            let hit_mid = v3(12.0, a * 18.0, 25.0);
            let hit_tip = v3(28.0, a * (12.0 - 9.0 * (q / 0.25).min(1.0)), 13.0);
            let wait_mid = v3(8.0, -a * 20.0, 25.0 + 4.0 * smooth((q - 0.45) / 0.3));
            let wait_tip = v3(19.0, -a * 16.0, 12.0 + 10.0 * smooth((q - 0.45) / 0.3));
            if q < 0.35 {
                if a > 0.0 {
                    p.wing_l_mid = hit_mid;
                    p.wing_l_tip = hit_tip;
                } else {
                    p.wing_r_mid = hit_mid;
                    p.wing_r_tip = hit_tip;
                }
            }
            if q > 0.45 {
                if a > 0.0 {
                    p.wing_r_mid = wait_mid;
                    p.wing_r_tip = wait_tip;
                } else {
                    p.wing_l_mid = wait_mid;
                    p.wing_l_tip = wait_tip;
                }
            }
        }
    }
}

/// 扑向毛线球：压低身子扭屁股，扑翅跃起，双翅按向毛线球。
pub(super) fn pounce(p: &mut BipedPose, t: f32) {
    p.tail_wag = sin(t * 14.0) * 0.55;
    if t < 0.3 {
        p.pelvis = v3(-6.0, sin(t * 26.0) * 2.5, 23.0);
        p.chest = v3(5.5, 0.0, 29.0);
        p.head = v3(9.5, 0.0, 52.0);
        p.body_pitch = 0.20;
        p.head_pitch = 0.02;
        p.wing_l_mid = v3(-2.0, 25.5, 32.0);
        p.wing_l_tip = v3(-11.0, 27.5, 30.0);
        p.wing_r_mid = v3(-2.0, -25.5, 32.0);
        p.wing_r_tip = v3(-11.0, -27.5, 30.0);
    } else if t < 0.5 {
        p.lift = 13.0 * sin((t - 0.3) / 0.2 * PI);
        p.squash = 0.06;
        p.body_pitch = 0.14;
        p.pelvis = v3(-3.0, 0.0, 28.0);
        p.chest = v3(7.5, 0.0, 36.5);
        p.head = v3(12.0, 0.0, 59.0);
        p.wing_l_mid = v3(10.0, 21.0, 38.0);
        p.wing_l_tip = v3(24.0, 12.0, 25.0);
        p.wing_r_mid = v3(10.0, -21.0, 38.0);
        p.wing_r_tip = v3(24.0, -12.0, 25.0);
    } else {
        p.pelvis = v3(-5.0, 0.0, 25.0);
        p.chest = v3(6.5, 0.0, 32.0);
        p.head = v3(10.5, 0.0, 55.0);
        p.body_pitch = 0.18;
        p.head_pitch = -0.05;
        p.wing_l_mid = v3(12.0, 17.5, 28.0);
        p.wing_l_tip = v3(27.0, 9.0, 17.0);
        p.wing_r_mid = v3(12.0, -17.5, 28.0);
        p.wing_r_tip = v3(27.0, -9.0, 17.0);
        p.squash = if t < 0.6 { -0.07 } else { 0.0 };
    }
}

/// 半蹲着拨球；伸哪只翅膀、伸到哪里由 `State::bat` 决定。
pub(super) fn swat(p: &mut BipedPose, t: f32) {
    p.pelvis = v3(-6.0, 0.0, 24.5);
    p.chest = v3(5.0, 0.0, 32.5);
    p.head = v3(8.5, 0.0, 56.5);
    p.body_pitch = 0.10;
    p.head_pitch = 0.04;
    p.tail_wag = sin(t * 12.0) * 0.5;
}

fn crouch(p: &mut BipedPose) {
    p.pelvis = v3(-6.5, 0.0, 18.0);
    p.chest = v3(4.5, 0.0, 26.0);
    p.head = v3(8.0, 0.0, 50.5);
    p.pelvis_r = 23.0;
    p.chest_r = 18.5;
    p.body_pitch = 0.08;
    p.head_pitch = 0.06;
    p.foot_l = v3(9.0, 10.5, 3.4);
    p.foot_r = v3(9.0, -10.5, 3.4);
    p.wing_l_mid = v3(-4.0, 23.5, 20.5);
    p.wing_l_tip = v3(-14.5, 19.5, 17.5);
    p.wing_r_mid = v3(-4.0, -23.5, 20.5);
    p.wing_r_tip = v3(-14.5, -19.5, 17.5);
}
