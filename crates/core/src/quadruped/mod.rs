//! 四足骨骼角色：猫、狐狸、兔子、熊、狗，以及只靠参数就能描述的其他动物。

mod dress;
mod play;
mod pose;
mod rig;
mod spec;

pub use pose::{Pose, Quadruped};
pub use rig::{CoatPaint, Drape, HoodPaint, Paint, Prim, RigFrame, Uniforms, MAX_PRIMS};
pub use spec::*;

/// 眼睛画成什么样。数值与着色器一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eyes {
    Open = 0,
    Happy = 1,
    Closed = 2,
    Dizzy = 3,
}
