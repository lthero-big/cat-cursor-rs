//! 向量和小函数。三角函数用 `libm`，各系统算出的结果一致。

use bytemuck::{Pod, Zeroable};
use std::ops::{Add, AddAssign, Mul, Sub};

pub const PI: f32 = std::f32::consts::PI;

/// 屏幕上的一个点。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P2 {
    pub x: f64,
    pub y: f64,
}
pub const fn p2(x: f64, y: f64) -> P2 {
    P2 { x, y }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}
pub const fn v2(x: f32, y: f32) -> V2 {
    V2 { x, y }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}
impl V3 {
    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
    pub fn unit(self) -> V3 {
        self * (1.0 / self.length())
    }
    pub fn cross(a: V3, b: V3) -> V3 {
        v3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
    }
    pub fn mix(a: V3, b: V3, t: f32) -> V3 {
        a + (b - a) * t
    }
    pub(crate) fn with(self, w: f32) -> [f32; 4] {
        [self.x, self.y, self.z, w]
    }
}
impl Add for V3 {
    type Output = V3;
    fn add(self, b: V3) -> V3 {
        v3(self.x + b.x, self.y + b.y, self.z + b.z)
    }
}
impl AddAssign for V3 {
    fn add_assign(&mut self, b: V3) {
        *self = *self + b;
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, b: V3) -> V3 {
        v3(self.x - b.x, self.y - b.y, self.z - b.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, k: f32) -> V3 {
        v3(self.x * k, self.y * k, self.z * k)
    }
}

pub fn sin(a: f32) -> f32 {
    libm::sin(a as f64) as f32
}
pub fn cos(a: f32) -> f32 {
    libm::cos(a as f64) as f32
}
pub fn smooth(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
pub fn frac(x: f32) -> f32 {
    x - x.floor()
}
/// 把角度收回到 -π..π。
pub fn wrap_angle(a: f32) -> f32 {
    let x = a % (2.0 * PI);
    if x > PI {
        x - 2.0 * PI
    } else if x < -PI {
        x + 2.0 * PI
    } else {
        x
    }
}
pub fn hypot(a: f64, b: f64) -> f64 {
    (a * a + b * b).sqrt()
}
/// 每秒靠近目标的速度为 `rate` 时，这一帧应走完的比例。
pub(crate) fn ease(rate: f64, dt: f64) -> f64 {
    1.0 - libm::exp(-rate * dt)
}

/// 镜头约向下俯视 25 度。
pub(crate) const CAM_SIN: f32 = 0.42;
pub(crate) const CAM_COS: f32 = 0.9075;
/// 地面上的一点在屏幕上的位置。
pub fn project_ground(x: f32, y: f32) -> V2 {
    v2(x, y * CAM_SIN)
}
