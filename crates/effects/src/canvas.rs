//! 反复使用同一块内存画小图，并记下哪里有内容，上传时只传这一块。
use tiny_skia::Pixmap;

use crate::effects::paint_effect;
use crate::food::paint_food;
use crate::keyboard::paint_keyboard;
use crate::toy::paint_toy_frame;
use crate::{EffectInput, FontSet, KeyboardInput, RenderTarget, ToyInput};

/// 一块可以反复画的画布。每种同时出现的小图各用一块。
#[derive(Default)]
pub struct Canvas {
    pixmap: Option<Pixmap>,
    toy_mask: Option<tiny_skia::Mask>,
    painted: Option<[u32; 4]>,
}

/// 画好的小图：预乘透明度的 RGBA，从上到下。
pub struct Painted<'a> {
    pub data: &'a [u8],
    /// 整张画布的宽，像素。
    pub width: u32,
    /// 有内容的区域：左、上、宽、高。
    pub rect: [u32; 4],
}

impl Canvas {
    /// 与 [`crate::render_effect`] 的画面相同。没有内容时返回 `None`。
    pub fn effect(&mut self, input: &EffectInput<'_>, fonts: &FontSet, target: RenderTarget) -> Option<Painted<'_>> {
        self.paint(target.resolved_dimensions(), |p, _| paint_effect(p, input, fonts, target))
    }

    /// 与 [`crate::render_toy`] 的画面相同。
    pub fn toy(&mut self, input: &ToyInput, target: RenderTarget) -> Option<Painted<'_>> {
        self.paint(target.resolved_dimensions(), |p, mask| paint_toy_frame(p, input, target, mask))
    }

    /// 与 [`crate::render_keyboard`] 的画面相同。
    pub fn keyboard(&mut self, input: &KeyboardInput, target: RenderTarget) -> Option<Painted<'_>> {
        self.paint(target.resolved_dimensions(), |p, _| paint_keyboard(p, input, target))
    }

    /// 与 [`crate::render_food`] 的画面相同。
    pub fn food(&mut self, age: f32, eating: Option<f32>, target: RenderTarget) -> Option<Painted<'_>> {
        self.paint(target.resolved_dimensions(), |p, _| paint_food(p, age, eating, target))
    }

    /// 在透明的画布上画。新的小图在这里接入。
    pub(crate) fn paint(
        &mut self,
        (width, height): (u32, u32),
        draw: impl FnOnce(&mut Pixmap, &mut Option<tiny_skia::Mask>),
    ) -> Option<Painted<'_>> {
        if self.pixmap.as_ref().is_none_or(|p| (p.width(), p.height()) != (width, height)) {
            self.toy_mask = None;
            self.pixmap = Some(Pixmap::new(width, height)?);
        } else if let Some([_, y, _, h]) = self.painted {
            let row = width as usize * 4;
            let pixels = self.pixmap.as_mut()?.data_mut();
            pixels[y as usize * row..(y + h) as usize * row].fill(0);
        }
        let pixmap = self.pixmap.as_mut()?;
        draw(pixmap, &mut self.toy_mask);
        self.painted = painted(pixmap.data(), width as usize);
        let rect = self.painted?;
        Some(Painted { data: pixmap.data(), width, rect })
    }
}

/// 有内容的最小区域。
fn painted(data: &[u8], width: usize) -> Option<[u32; 4]> {
    let row = |y: usize| &data[y * width * 4..(y + 1) * width * 4];
    let height = data.len() / (width * 4);
    let top = (0..height).find(|y| !blank(row(*y)))?;
    let bottom = (top..height).rev().find(|y| !blank(row(*y)))?;
    let (mut left, mut right) = (width, 0);
    for y in top..=bottom {
        let row = row(y);
        let filled = |p: &[u8]| p != [0; 4];
        // 只看还没有算进来的两边
        left = row[..left * 4].chunks_exact(4).position(filled).unwrap_or(left);
        right += row[right * 4..].chunks_exact(4).rposition(filled).map_or(0, |x| x + 1);
    }
    Some([left, top, right - left, bottom + 1 - top].map(|v| v as u32))
}

fn blank(row: &[u8]) -> bool {
    row.chunks(64).all(|part| part.iter().fold(0, |a, b| a | b) == 0)
}
