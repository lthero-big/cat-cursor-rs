//! 两足骨骼角色：柯尔鸭，以及后续同样由“两条腿 + 翅膀/手臂”组成的动物或拟人角色。

mod dress;
mod play;
mod pose;
mod rig;
mod spec;

pub use pose::{Biped, BipedPose};
pub use spec::*;
