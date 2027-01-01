//! 独立特效模块：角色周围点击痕迹、说话气泡、睡觉 Zzz、呼噜爱心与震动线、晕倒星星，以及可互动毛线球。
//!
//! 特点：
//! - 纯 CPU 矢量绘制（`tiny-skia` + `ttf-parser`），不依赖任何操作系统 API；
//! - 输出透明背景的预乘 RGBA8888 像素，任意缩放比例均保持锐利边缘；
//! - 确定性计算（`libm` + 显式输入），同样输入保证逐字节相同输出。

mod canvas;
mod effects;
mod font;
mod food;
pub use food::render_food;
mod keyboard;
mod toy;
mod types;
mod yarn;

pub use canvas::{Canvas, Painted};
pub use effects::{is_effect_visible, render_effect};
pub use font::{FontData, FontError, FontSet, TextPath};
pub use keyboard::{is_keyboard_visible, render_keyboard, KeyboardInput, KEYBOARD_SHOW_EPSILON};
pub use toy::{
    is_toy_visible, render_toy, render_toy_icon, render_toy_spec_icon, ToyInput, ToyKind, DEFAULT_TOY_ACCENT,
    TOY_SHOW_EPSILON,
};
pub use types::{
    Anchors, EffectInput, EffectKind, PngError, RenderTarget, Rgb, RgbaImage, Vec2, CANVAS,
    DEFAULT_ACCENT, HALO_WHITE, ORIGIN,
};
pub use yarn::{
    render_yarn, WorkArea, Yarn, YarnInput, YarnStyle, YARN_CANVAS_SIZE, YARN_DAMPING,
    YARN_HIT_RADIUS, YARN_MAX_THROW_SPEED, YARN_PUSH_MAX_SPEED, YARN_PUSH_MIN_SPEED, YARN_RADIUS,
    YARN_RESTITUTION, YARN_STOP_SPEED,
};
