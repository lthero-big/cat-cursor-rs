//! 单张图片角色：图片本身不变，靠跳、转、压扁来表现动作。

use crate::{math::PI, Act, State, ORIGIN};

#[derive(Clone, Debug, PartialEq)]
pub struct PictureSpec {
    /// 图片的文件名。
    pub file: String,
    /// 图片文件的内容（PNG）。
    pub png: Vec<u8>,
    pub placement: Placement,
    /// 贴纸边的颜色。
    pub outline: [f32; 3],
    /// 贴纸边的粗细，1 为标准。
    pub outline_width: f32,
}

/// 图片在方形贴纸里怎么放。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// 居中，适合 emoji 这类只有头的图。
    Centered,
    /// 脚踩底边，适合全身像。
    Standing,
}

/// 贴纸怎么摆：先缩放，再绕脚下的点旋转，再移动。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PictureFrame {
    /// 旋转中心在画布上的位置。
    pub at: [f32; 2],
    /// 逆时针弧度。
    pub rotation: f32,
    pub scale: [f32; 2],
    /// 贴纸边长。
    pub side: f32,
    /// 旋转中心离贴纸底边多高，占边长的比例。
    pub foot: f32,
    /// 地面影子的左、下、宽、高。
    pub shadow: [f32; 4],
    pub shadow_alpha: f32,
}

pub(crate) fn draw(spec: &PictureSpec, s: &State) -> PictureFrame {
    // 按 f64 计算，与上游一致。
    let (t, time, w) = (s.t as f64, s.time as f64, s.phase as f64 * 2.0 * std::f64::consts::PI);
    let left = if libm::cos(s.heading as f64) <= 0.0 { 1.0 } else { -1.0 };
    let sin = libm::sin;
    let pi = std::f64::consts::PI;
    let (mut x, mut y, mut rot) = (0.0, 0.0, 0.0);
    // 压扁和拉长：高变化多少，宽就反着变化多少。
    let tall = |sy: f64| (2.0 - sy, sy);
    let (sx, sy) = match s.act {
        Act::Walk | Act::Drag => {
            y = sin(w).abs() * 9.0;
            rot = sin(w) * 0.12;
            tall(1.0 + sin(w * 2.0) * 0.05)
        }
        Act::Run => {
            y = sin(w).abs() * 16.0;
            rot = left * 0.2 + sin(w) * 0.08;
            tall(1.0 + sin(w).abs() * 0.1)
        }
        Act::LeftPaw | Act::RightPaw | Act::BothPaws => {
            let k = if t < 0.07 { t / 0.07 } else { (1.0 - (t - 0.07) / 0.3).max(0.0) };
            rot = left * 0.18 * k;
            (1.0 + 0.2 * k, 1.0 - 0.25 * k)
        }
        Act::Fall => {
            if t < 0.8 {
                rot = t / 0.8 * 4.0 * pi;
                y = 8.0;
            } else {
                rot = pi * 0.5 * left * ((2.6 - t) * 3.0).clamp(0.0, 1.0);
            }
            (1.0, 1.0)
        }
        Act::Purr => {
            rot = sin(time * 12.0) * 0.12;
            x = sin(time * 40.0) * 0.8;
            (1.0, 1.0)
        }
        Act::Roll => {
            rot = s.roll_angle as f64 * left;
            (1.0, 1.0)
        }
        Act::Sleep => {
            let k = (t * 2.0).min(1.0);
            (1.0 + 0.14 * k, 1.0 - 0.28 * k + sin(time * 1.6) * 0.03)
        }
        Act::Meow => tall(1.0 + sin(t.min(1.0) * pi) * 0.14),
        Act::Stretch | Act::Wake => {
            let sx = 1.0 + sin(t.min(1.0) * pi) * 0.22;
            (sx, 2.0 - sx)
        }
        Act::Loading => {
            rot = sin(time * 3.0) * 0.15;
            (1.0, 1.0)
        }
        Act::Lift => {
            y = 16.0;
            rot = sin(t * 5.0) * 0.13;
            tall(1.08)
        }
        Act::Eat => tall(1.0 - (0.16 + 0.07 * sin(t * 16.0)) * ((1.2 - t) * 4.0).clamp(0.0, 1.0)),
        Act::Play => {
            rot = left * 0.08 + sin(time * 8.0) * 0.1;
            y = sin(time * 4.0).abs() * 7.0;
            tall(1.0 + sin(time * 8.0) * 0.05)
        }
        Act::Idle | Act::Sit => tall(1.0 + sin(time * 2.4) * 0.025),
    };
    const SIDE: f32 = 78.0;
    let spinning = matches!(s.act, Act::Roll | Act::Fall);
    let foot = match (spinning, spec.placement) {
        (true, _) => 0.5,
        (_, Placement::Centered) => 0.2,
        (_, Placement::Standing) => 0.08,
    };
    let (sx, sy) = (sx as f32, sy as f32);
    PictureFrame {
        at: [ORIGIN.0 + x as f32, ORIGIN.1 + y as f32 + if spinning { SIDE * 0.42 } else { 0.0 }],
        rotation: rot as f32 % (2.0 * PI),
        scale: [sx, sy],
        side: SIDE,
        foot,
        shadow: [122.0 - 28.0 * sx, 50.0, 60.0 * sx, 16.0],
        shadow_alpha: 33.0 / 255.0,
    }
}
