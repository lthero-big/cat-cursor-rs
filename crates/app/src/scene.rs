//! 把猫的状态变成一组粗细可变的线段。原型用的简化图形，之后由共用核心的角色渲染取代。
//!
//! 单位是 100% 缩放下的像素；原点是猫的脚，x 向右，y 向下。
use crate::follow::{Follower, Mark, MARK_SECONDS};

pub const WIDTH: f64 = 136.0;
pub const HEIGHT: f64 = 112.0;
/// 脚在画布中的位置。
pub const FEET: (f64, f64) = (68.0, 100.0);
/// 着色器里数组的长度，需与 `cat.wgsl` 一致。
pub const MAX_SHAPES: usize = 40;

type Point = (f64, f64);
type Color = [f32; 4];

/// 从 `a` 到 `b` 的线段，两端半径分别为 `ra`、`rb`。
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub a: Point,
    pub b: Point,
    pub ra: f64,
    pub rb: f64,
    /// 大于 0 时只画这么粗的空心圈。
    pub ring: f64,
    /// 是否参与身体外圈的白边。
    pub body: bool,
    pub color: Color,
}

const FUR: Color = [0.09, 0.09, 0.11, 1.0];
const FUR_FAR: Color = [0.16, 0.16, 0.19, 1.0];
const EYE: Color = [1.0, 0.82, 0.25, 1.0];
const NOSE: Color = [0.95, 0.55, 0.60, 1.0];
/// 项圈颜色用来区分两种显示方式。
pub const COLLAR_WGPU: Color = [0.90, 0.20, 0.25, 1.0];
pub const COLLAR_LAYERED: Color = [0.15, 0.70, 0.45, 1.0];

fn mark_color(mark: Mark) -> Color {
    match mark {
        Mark::Left => [0.16, 0.50, 1.0, 1.0],
        Mark::Right => [1.0, 0.50, 0.10, 1.0],
        Mark::Middle => [0.10, 0.75, 0.40, 1.0],
        Mark::ScrollUp | Mark::ScrollDown => [0.62, 0.35, 0.95, 1.0],
    }
}

pub fn build(cat: &Follower, collar: Color) -> Vec<Shape> {
    let mut out = Vec::with_capacity(MAX_SHAPES);
    let sit = cat.sit;
    let mix = |stand: Point, seated: Point| (stand.0 + (seated.0 - stand.0) * sit, stand.1 + (seated.1 - stand.1) * sit);
    // 转身时把横向压窄，看起来像绕过正面。
    let flip = if cat.facing.abs() < 0.2 { 0.2f64.copysign(cat.facing) } else { cat.facing };
    let mut put = |a: Point, b: Point, ra: f64, rb: f64, body: bool, color: Color| {
        out.push(Shape { a: (a.0 * flip, a.1), b: (b.0 * flip, b.1), ra, rb, ring: 0.0, body, color });
    };

    let bob = (cat.phase * 2.0).sin() * 1.6 * cat.stride;
    let sway = (cat.clock * 2.1).sin() * 3.5 + (cat.phase).sin() * 3.0 * cat.stride;
    let leg = |hip: Point, offset: f64| {
        let swing = (cat.phase + offset).sin() * 11.0 * cat.stride;
        let lift = (cat.phase + offset).cos().max(0.0) * 6.0 * cat.stride;
        (hip, (hip.0 + swing, -3.0 - lift))
    };

    // 尾巴
    let root = mix((-20.0, -22.0 + bob), (-14.0, -6.0));
    let bend = mix((-29.0, -29.0 + bob), (-27.0, -6.0));
    let tip = mix((-31.0 + sway, -44.0 + bob), (-33.0, -16.0 + sway));
    put(root, bend, 3.6, 3.2, true, FUR);
    put(bend, tip, 3.2, 2.6, true, FUR);
    // 远侧的腿、近侧的腿
    for (far, back, front) in [(true, 2.4, 5.5), (false, 0.0, 3.1)] {
        let shift = if far { 5.0 } else { 0.0 };
        let color = if far { FUR_FAR } else { FUR };
        let (hip, foot) = leg((-14.0 + shift, -15.0), back);
        put(mix(hip, (-6.0 + shift, -7.0)), mix(foot, (2.0 + shift, -3.2)), 4.6, 3.2, true, color);
        let (hip, foot) = leg((9.0 + shift, -15.0), front);
        put(mix(hip, (7.0 + shift, -18.0)), mix(foot, (9.0 + shift, -3.0)), 4.2, 3.0, true, color);
    }
    // 身体、头、耳朵
    put(mix((-12.0, -21.0 + bob), (-5.0, -12.0)), mix((10.0, -23.0 + bob), (6.0, -26.0)), 10.0, 9.2, true, FUR);
    let head = mix((20.0, -36.0 + bob * 0.6), (11.0, -43.0));
    let on = |x: f64, y: f64| (head.0 + x, head.1 + y);
    put(on(-7.0, -6.0), on(-9.0, -16.0), 4.6, 0.9, true, FUR);
    put(on(6.0, -7.0), on(9.0, -16.5), 4.6, 0.9, true, FUR);
    put(on(-4.0, 11.0), on(4.5, 12.0), 2.8, 2.8, true, collar);
    put(on(-1.2, 0.5), on(1.8, 0.8), 11.4, 10.8, true, FUR);
    // 脸
    let blink = cat.clock % 3.7 < 0.13;
    for x in [-2.6, 6.2] {
        if blink {
            put(on(x - 2.0, -0.5), on(x + 2.0, -0.5), 0.7, 0.7, false, EYE);
        } else {
            put(on(x, -1.2), on(x, 0.2), 2.7, 2.7, false, EYE);
            put(on(x + 0.6, -1.4), on(x + 0.6, 0.4), 1.1, 1.1, false, FUR);
        }
    }
    put(on(2.0, 4.6), on(3.4, 4.6), 1.2, 1.2, false, NOSE);

    if let Some((mark, age)) = cat.mark {
        let t = (age / MARK_SECONDS).clamp(0.0, 1.0);
        let mut color = mark_color(mark);
        color[3] = (2.0 * (1.0 - t)).min(1.0) as f32;
        let c = (0.0, -80.0);
        let mut line = |a: Point, b: Point, r: f64, ring: f64| {
            out.push(Shape { a, b, ra: r, rb: r, ring, body: false, color });
        };
        match mark {
            Mark::ScrollUp | Mark::ScrollDown => {
                let up = if mark == Mark::ScrollUp { -1.0 } else { 1.0 };
                let y = c.1 + up * 5.0 * t;
                line((c.0, y - up * 8.0), (c.0, y + up * 8.0), 2.0, 0.0);
                line((c.0 - 6.0, y + up * 2.0), (c.0, y + up * 8.0), 2.0, 0.0);
                line((c.0 + 6.0, y + up * 2.0), (c.0, y + up * 8.0), 2.0, 0.0);
            }
            _ => {
                line(c, c, 5.0 + 9.0 * t, 3.0);
                line(c, c, 3.5, 0.0);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::follow::Mouse;

    /// 任何姿势都不能画出画布，否则边缘会被切掉。
    #[test]
    fn every_pose_fits_the_canvas() {
        let mut cat = Follower::new(0.0, 0.0, 1.0, 24.0, 40.0);
        for i in 0..2400 {
            let running = i % 600 < 300;
            let mouse = Mouse {
                x: if running { f64::from(i % 97) * 25.0 } else { 0.0 },
                clicks: [u32::from(i % 50 == 0), 0, 0],
                scroll: if i % 70 == 0 { 1.0 } else if i % 90 == 0 { -1.0 } else { 0.0 },
                ..Default::default()
            };
            cat.step(1.0 / 60.0, &mouse, 1.0);
            let shapes = build(&cat, COLLAR_WGPU);
            assert!(shapes.len() <= MAX_SHAPES);
            for s in shapes {
                for (p, r) in [(s.a, s.ra), (s.b, s.rb)] {
                    let r = r + 2.5; // 白边和抗锯齿
                    assert!(FEET.0 + p.0 - r >= 0.0 && FEET.0 + p.0 + r <= WIDTH, "{s:?}");
                    assert!(FEET.1 + p.1 - r >= 0.0 && FEET.1 + p.1 + r <= HEIGHT, "{s:?}");
                }
            }
        }
    }
}
