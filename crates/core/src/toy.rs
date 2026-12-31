//! 闲置玩具：四种玩具的选项、轨迹与表情判定。
//!
//! 坐标在猫空间（x 向前，y 向左，z 向上），与上游 `windows/Toys.cs`（`f4417f81`）一致。

use crate::{math::*, Rng};

/// 用户选择的闲置玩具偏好。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Plaything {
    /// 不玩。
    None,
    /// 每次开玩随机挑一种。
    Any,
    /// 毛线球（默认）。
    #[default]
    Yarn,
    /// 发条老鼠。
    Mouse,
    /// 羽毛。
    Feather,
    /// 毛绒小鱼。
    Fish,
}

/// 实际拿出来玩的四种玩具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Toy {
    #[default]
    Yarn,
    Mouse,
    Feather,
    Fish,
}

impl Toy {
    pub const ALL: [Toy; 4] = [Toy::Yarn, Toy::Mouse, Toy::Feather, Toy::Fish];

    /// 玩耍开始第 `t` 秒时玩具在猫空间的位置与朝向。角色姿势使用同一时钟。
    pub fn spot(self, t: f32) -> ToySpot {
        match self {
            Toy::Mouse => {
                let u = t.rem_euclid(5.6);
                let g = 2.0 * PI * smooth(u / 2.8);
                let mut p = v3(48.0 + 7.0 * sin(2.0 * g), 22.0 * sin(g), 5.0);
                let back = u < 2.8 && cos(g) < 0.0;
                let mut turn = 0.0;
                if u > 3.1 && u < 4.6 {
                    p.y = sin(t * 42.0) * 0.7;
                    turn = sin(t * 31.0) * 0.05;
                }
                ToySpot { p, turn, back }
            }
            Toy::Feather => {
                let p = v3(
                    37.0 + 3.0 * sin(t * 2.3),
                    15.0 * sin(t * 1.9),
                    47.0 + 9.0 * sin(t * 3.1),
                );
                let turn = 0.45 * sin(t * 1.9 + 1.2) + 0.12 * sin(t * 9.0);
                ToySpot { p, turn, back: false }
            }
            Toy::Fish => {
                let u = t.rem_euclid(6.4);
                let floor = v3(42.0, 0.0, 6.0);
                let held = v3(-1.0, 0.0, 53.0);
                let (p, turn) = if u < 2.1 {
                    let q = frac(u / 0.7);
                    let hop = 4.0 * q * (1.0 - q);
                    (floor + v3(0.0, 0.0, 13.0 * hop), sin(q * 2.0 * PI) * 0.5)
                } else if u < 5.4 {
                    let k = smooth((u - 2.1) / 0.4);
                    let p = V3::mix(floor, held, k)
                        + v3(0.0, sin(t * 15.0) * 0.8 * k, sin(t * 15.0) * 1.2 * k + 10.0 * sin(k * PI));
                    let turn = k * (0.25 + sin(t * 15.0) * 0.09);
                    (p, turn)
                } else {
                    let k = smooth((u - 5.4) / 0.5);
                    let p = V3::mix(held, floor, k) + v3(0.0, 0.0, 10.0 * sin(k * PI));
                    let turn = (1.0 - k) * 0.25;
                    (p, turn)
                };
                ToySpot { p, turn, back: false }
            }
            Toy::Yarn => {
                let (a, q, high) = bat(t);
                let e = 1.0 - (1.0 - q) * (1.0 - q);
                let p = v3(
                    42.0,
                    a * 12.0 * (1.0 - 2.0 * e),
                    8.5 + (if high { 34.0 } else { 4.0 }) * 4.0 * q * (1.0 - q),
                );
                let turn = -p.y / 8.5;
                ToySpot { p, turn, back: false }
            }
        }
    }

    /// 这一刻角色是否眯起开心的眼睛。
    pub fn happy(self, t: f32) -> bool {
        match self {
            Toy::Mouse => {
                let u = t.rem_euclid(5.6);
                u > 3.2 && u < 4.6
            }
            Toy::Fish => {
                let u = t.rem_euclid(6.4);
                u > 2.6 && u < 5.3
            }
            Toy::Yarn | Toy::Feather => false,
        }
    }
}

impl Plaything {
    /// 根据偏好选出本次要玩的玩具。`Any` 从核心可控随机源中均匀挑选。
    pub fn pick(self, rng: &mut Rng) -> Toy {
        match self {
            Plaything::Any => Toy::ALL[(rng.range(0.0, 4.0) as usize).min(3)],
            Plaything::None | Plaything::Yarn => Toy::Yarn,
            Plaything::Mouse => Toy::Mouse,
            Plaything::Feather => Toy::Feather,
            Plaything::Fish => Toy::Fish,
        }
    }
}

impl From<Toy> for Plaything {
    fn from(toy: Toy) -> Self {
        match toy {
            Toy::Yarn => Plaything::Yarn,
            Toy::Mouse => Plaything::Mouse,
            Toy::Feather => Plaything::Feather,
            Toy::Fish => Plaything::Fish,
        }
    }
}

/// 玩具在猫空间的即时姿态。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ToySpot {
    /// 猫空间三维坐标：x 向前，y 向左，z 向上。
    pub p: V3,
    /// 局部旋转弧度。
    pub turn: f32,
    /// 是否水平镜像（发条老鼠折返时为 `true`）。
    pub back: bool,
}

/// 毛线球单次拍打节拍：从哪侧拍（1/-1）、当前进度（0..1）、是否高弹。
pub(crate) fn bat(t: f32) -> (f32, f32, bool) {
    let c = t / 0.75;
    let n = c.floor() as i32;
    let side = if n.rem_euclid(2) == 0 { 1.0 } else { -1.0 };
    let q = frac(c);
    let high = n.rem_euclid(5) == 4;
    (side, q, high)
}
