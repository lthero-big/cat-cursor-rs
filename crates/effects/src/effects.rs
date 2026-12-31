//! 角色周围特效绘制：左/右/双爪点击痕迹、睡觉 Zzz、说话气泡、呼噜爱心与震动线、晕倒星星。
//!
//! 坐标系与上游 `brocketdesign/cat-cursor` (`f4417f81`) `windows/Effects.cs` 一致：
//! 画布 240 × 220，Y 轴向上，脚下原点 (120, 58)。

use std::f32::consts::{FRAC_PI_2, TAU};

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Rect, Stroke, Transform,
};

use crate::font::FontSet;
use crate::types::{
    EffectInput, EffectKind, RenderTarget, Rgb, RgbaImage, CANVAS, HALO_WHITE, ORIGIN,
};

/// 呼噜特效总时长（秒），与上游 `Acts.Duration(Act.purr)` 一致。
const PURR_DURATION: f32 = 2.0;
/// 呼噜震动线首尾淡入淡出时长（秒）。
const PURR_FADE_EDGE: f32 = 0.1;

/// 渲染单帧角色特效到透明背景的预乘 RGBA 图像。
pub fn render_effect(input: &EffectInput<'_>, fonts: &FontSet, target: RenderTarget) -> RgbaImage {
    let (width, height) = target.resolved_dimensions();
    let Some(mut pixmap) = Pixmap::new(width, height) else {
        return RgbaImage::transparent(width, height);
    };
    paint_effect(&mut pixmap, input, fonts, target);
    pixmap_to_rgba(pixmap)
}

/// 画到已有的透明画布上。
pub(crate) fn paint_effect(pixmap: &mut Pixmap, input: &EffectInput<'_>, fonts: &FontSet, target: RenderTarget) {
    if !is_effect_visible(input) {
        return;
    }
    let scale = if target.scale.is_finite() && target.scale > 0.0 {
        target.scale
    } else {
        1.0
    };
    let base_tx = canvas_transform(pixmap.height(), scale, target.offset.x, target.offset.y);
    draw_effect(pixmap, input, fonts, base_tx, scale);
}

/// 判断给定输入在当前时刻是否会产生可见像素（便于调用方做早退优化）。
pub fn is_effect_visible(input: &EffectInput<'_>) -> bool {
    let t = input.elapsed;
    if !t.is_finite() {
        return false;
    }
    match input.kind {
        EffectKind::None => false,
        EffectKind::LeftPaw | EffectKind::RightPaw | EffectKind::BothPaws => t > 0.09 && t < 0.39,
        EffectKind::Sleep => t > 1.2,
        EffectKind::Meow => {
            if t <= 0.0 || input.text.is_empty() {
                return false;
            }
            let (size, alpha) = meow_size_alpha(t, input.loudness);
            size > 0.05 && alpha > 0.001
        }
        EffectKind::Purr => t > 0.0 && t < PURR_DURATION,
        EffectKind::Fall => t > 0.8 && t < 2.6,
    }
}

/// 画布坐标（Y 向上）→ 像素坐标（Y 向下）的仿射变换。
pub(crate) fn canvas_transform(height: u32, scale: f32, ox: f32, oy: f32) -> Transform {
    Transform::from_row(
        scale,
        0.0,
        0.0,
        -scale,
        -ox * scale,
        height as f32 + oy * scale,
    )
}

/// 画布坐标系（Y 向上）中的逆时针旋转矩阵。
pub(crate) fn rotate_ccw(radians: f32) -> Transform {
    let c = libm::cosf(radians);
    let s = libm::sinf(radians);
    // tiny_skia: x' = sx*x + kx*y + tx, y' = ky*x + sy*y + ty
    Transform::from_row(c, s, -s, c, 0.0, 0.0)
}

pub(crate) fn pixmap_to_rgba(pixmap: Pixmap) -> RgbaImage {
    RgbaImage {
        width: pixmap.width(),
        height: pixmap.height(),
        data: pixmap.take(),
    }
}

fn draw_effect(
    pixmap: &mut Pixmap,
    input: &EffectInput<'_>,
    fonts: &FontSet,
    base_tx: Transform,
    _scale: f32,
) {
    match input.kind {
        EffectKind::None => {}
        EffectKind::LeftPaw | EffectKind::RightPaw | EffectKind::BothPaws => {
            draw_tap(pixmap, input, base_tx);
        }
        EffectKind::Sleep => draw_sleep(pixmap, input, fonts, base_tx),
        EffectKind::Meow => draw_meow(pixmap, input, fonts, base_tx),
        EffectKind::Purr => draw_purr(pixmap, input, base_tx),
        EffectKind::Fall => draw_fall(pixmap, input, base_tx),
    }
}

fn draw_tap(pixmap: &mut Pixmap, input: &EffectInput<'_>, base_tx: Transform) {
    let t = input.elapsed;
    if !(t > 0.09 && t < 0.39) {
        return;
    }
    let k = ((t - 0.09) / 0.3).clamp(0.0, 1.0);

    let way = libm::atan2f(libm::sinf(input.heading) * 0.42, libm::cosf(input.heading));
    let paw = input.anchors.paw;
    let core_color = grey_color(0.1, 1.0 - k);
    let halo_color = rgb_alpha(HALO_WHITE, 0.8 * (1.0 - k));

    for i in -2..=2 {
        let q = way + (i as f32) * 0.5;
        let r0 = 9.0 + 7.0 * k;
        let r1 = r0 + 7.0 * (1.0 - k * 0.6);
        let ux = libm::cosf(q);
        let uy = libm::sinf(q) * 0.75;

        let mut pb = PathBuilder::new();
        pb.move_to(paw.x + ux * r0, paw.y + uy * r0);
        pb.line_to(paw.x + ux * r1, paw.y + uy * r1);
        if let Some(path) = pb.finish() {
            stroke_line(pixmap, &path, core_color, 1.7, Some(halo_color), base_tx);
        }
    }
}

fn draw_sleep(pixmap: &mut Pixmap, input: &EffectInput<'_>, fonts: &FontSet, base_tx: Transform) {
    let t = input.elapsed;
    if !t.is_finite() || t <= 1.2 {
        return;
    }

    let hx = input.anchors.head.x;
    let top = input.anchors.ear_top.y;

    for i in 0..3 {
        let k = ((t - 1.2) / 2.7 + (i as f32) / 3.0).rem_euclid(1.0);
        let alpha = (k * 6.0).min(1.0) * (1.0 - k);
        if alpha <= 0.001 {
            continue;
        }
        let x = hx + 12.0 + 17.0 * k + libm::sinf(k * 7.0) * 2.0;
        let y = top + 2.0 + 36.0 * k;
        let font_size = 9.0 + 9.0 * k;

        draw_text(
            pixmap,
            fonts,
            "Z",
            x,
            y,
            font_size,
            grey_color(0.15, alpha),
            Some(rgb_alpha(HALO_WHITE, alpha * 0.9)),
            0.15,
            base_tx,
        );
    }
}

fn meow_size_alpha(t: f32, loudness: f32) -> (f32, f32) {
    let loud = if loudness.is_finite() {
        loudness.clamp(0.0, 1.0)
    } else {
        0.7
    };
    let pop = (t / 0.13).min(1.0);
    let fade = ((t - 0.88) / 0.22).clamp(0.0, 1.0);
    let pop_scale = if pop < 1.0 { pop * 1.12 } else { 1.0 };
    let size = (0.62 + 0.5 * loud) * pop_scale * (1.0 - fade * 0.35);
    let alpha = 1.0 - fade;
    (size, alpha)
}

fn draw_meow(pixmap: &mut Pixmap, input: &EffectInput<'_>, fonts: &FontSet, base_tx: Transform) {
    let t = input.elapsed;
    if !t.is_finite() || t <= 0.0 || input.text.is_empty() {
        return;
    }

    let (size, alpha) = meow_size_alpha(t, input.loudness);
    if size <= 0.05 || alpha <= 0.001 {
        return;
    }

    let hx = input.anchors.head.x;
    let top = input.anchors.ear_top.y;
    let left: f32 = if libm::cosf(input.heading) > 0.2 {
        1.0
    } else {
        -1.0
    };

    // 长文字单行自动缩字：短词保持上游 23pt 与 max(60, text_w + 28)，超宽时等比缩小字号保证不超出 240×220 画布。
    const BASE_FONT_SIZE: f32 = 23.0;
    const SAFE_MARGIN_X: f32 = 6.0;
    let max_canvas_w = (CANVAS.0 - 2.0 * SAFE_MARGIN_X).max(60.0);
    let max_local_w = (max_canvas_w / size).max(60.0);

    let raw_text_w = fonts.measure_text_width(input.text, BASE_FONT_SIZE);
    let (font_size, bubble_w) = if raw_text_w + 28.0 <= max_local_w {
        (BASE_FONT_SIZE, (raw_text_w + 28.0).max(60.0))
    } else {
        // 椭圆左右两端曲率收窄，按内切可用弦宽（约 82%）缩放字号，避免首尾字符贴到边框
        let inner_chord = ((max_local_w - 6.0) * 0.82).max(32.0);
        let shrink = (inner_chord / raw_text_w.max(1.0)).clamp(0.22, 1.0);
        let fitted_size = BASE_FONT_SIZE * shrink;
        let measured = fonts.measure_text_width(input.text, fitted_size);
        let w = (measured / 0.82 + 6.0).clamp(60.0, max_local_w);
        (fitted_size, w)
    };

    let half_w = bubble_w * 0.5 * size;
    let min_x = (half_w + SAFE_MARGIN_X).min(CANVAS.0 * 0.5);
    let max_x = (CANVAS.0 - half_w - SAFE_MARGIN_X).max(CANVAS.0 * 0.5);
    let cx = (hx + left * 26.0).clamp(min_x, max_x);

    // 旋转 + 描边后的顶边距（短词常规音量下退化为上游的 CANVAS.1 - 21.0；高音量放大时自动防顶裁切）
    let wob = libm::sinf(t * 18.0) * 0.02 + 0.02;
    let half_h_needed = (17.0 + 2.5 + bubble_w * 0.5 * wob.abs()) * size;
    let top_margin = half_h_needed.max(21.0);
    let bottom_margin = (36.0 * size + 4.0).min(CANVAS.1 - top_margin);
    let cy = (top + 24.0).min(CANVAS.1 - top_margin).max(bottom_margin);

    let bubble_tx = base_tx
        .pre_concat(Transform::from_translate(cx, cy))
        .pre_concat(Transform::from_scale(size, size));

    // 当气泡淡出（alpha < 1）时先绘入临时层再整体叠加，避免白底与双层描边透色叠黑。
    if alpha < 0.999 {
        if let Some(mut layer) = Pixmap::new(pixmap.width(), pixmap.height()) {
            draw_meow_geometry(
                &mut layer, fonts, input.text, bubble_w, font_size, left, wob, bubble_tx,
            );
            let paint = PixmapPaint {
                opacity: alpha,
                blend_mode: BlendMode::SourceOver,
                quality: FilterQuality::Nearest,
            };
            pixmap.draw_pixmap(0, 0, layer.as_ref(), &paint, Transform::identity(), None);
            return;
        }
    }

    draw_meow_geometry(
        pixmap, fonts, input.text, bubble_w, font_size, left, wob, bubble_tx,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_meow_geometry(
    pixmap: &mut Pixmap,
    fonts: &FontSet,
    text: &str,
    bubble_w: f32,
    font_size: f32,
    left: f32,
    wob: f32,
    bubble_tx: Transform,
) {
    // 尾随思考/说话小圆点
    for &(dx, dy, r) in &[(-left * 14.0, -24.0f32, 4.2f32), (-left * 18.0, -32.0, 2.6)] {
        draw_bubble_oval(pixmap, dx, dy, r, r * 0.85, 2.0, bubble_tx);
    }

    // 主气泡（带轻微晃动旋转 + 手绘感双描边）
    let body_tx = bubble_tx.pre_concat(rotate_ccw(wob));
    draw_bubble_oval(pixmap, 0.0, 0.0, bubble_w * 0.5, 17.0, 3.0, body_tx);

    // 气泡内文字
    draw_text(
        pixmap,
        fonts,
        text,
        0.0,
        0.0,
        font_size,
        grey_color(0.04, 1.0),
        None,
        0.03,
        body_tx,
    );
}

fn draw_bubble_oval(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    stroke_w: f32,
    tx: Transform,
) {
    let Some(rect) = Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0) else {
        return;
    };
    let Some(path) = PathBuilder::from_oval(rect) else {
        return;
    };

    fill_path(pixmap, &path, Color::WHITE, tx);
    stroke_path(pixmap, &path, grey_color(0.04, 1.0), stroke_w, tx);

    // 上游手绘双线风格：宽 > 30 时额外偏移细描边一圈
    if rx * 2.0 > 30.0 {
        let rx2 = rx + 0.6;
        let ry2 = (ry - 1.0).max(1.0);
        if let Some(rect2) = Rect::from_xywh(cx + 1.1 - rx2, cy - 0.8 - ry2, rx2 * 2.0, ry2 * 2.0) {
            if let Some(path2) = PathBuilder::from_oval(rect2) {
                stroke_path(pixmap, &path2, grey_color(0.04, 1.0), stroke_w * 0.55, tx);
            }
        }
    }
}

fn draw_purr(pixmap: &mut Pixmap, input: &EffectInput<'_>, base_tx: Transform) {
    let t = input.elapsed;
    if !(t > 0.0 && t < PURR_DURATION) {
        return;
    }

    let hx = input.anchors.head.x;
    let top = input.anchors.ear_top.y;
    let end_fade = ((PURR_DURATION - t) / PURR_FADE_EDGE).clamp(0.0, 1.0);

    // 4 颗漂浮爱心
    for i in 0..4 {
        let k = t / 1.5 - (i as f32) * 0.16;
        if !(k > 0.0 && k < 1.0) {
            continue;
        }
        let side: f32 = if i % 2 == 0 { 1.0 } else { -1.0 };
        let x = hx + side * (17.0 + (i as f32) * 4.0) + libm::sinf(k * 8.0) * 2.0;
        let y = top - 8.0 + 34.0 * k;
        let r = 5.5 + ((i % 3) as f32) * 1.6;
        let alpha = (1.0 - k * k) * end_fade;
        if alpha <= 0.001 {
            continue;
        }
        draw_heart(
            pixmap,
            x,
            y,
            r,
            rgb_alpha(input.accent, alpha),
            rgb_alpha(HALO_WHITE, alpha),
            base_tx,
        );
    }

    // 两侧呼噜震动线（限定 0 < t < 2.0s，首尾各 0.1s 淡入淡出）
    let vib_env = (t / PURR_FADE_EDGE)
        .min((PURR_DURATION - t) / PURR_FADE_EDGE)
        .clamp(0.0, 1.0);
    if vib_env <= 0.001 {
        return;
    }
    let v = libm::sinf(t * 45.0);
    for side in [-1.0f32, 1.0f32] {
        for i in 0..2 {
            let offset = if i == 0 { 46.0 } else { 51.0 };
            let x = ORIGIN.0 + side * (offset + v);
            let c = x + side * (10.0 / 3.0);
            let mut pb = PathBuilder::new();
            pb.move_to(x, 82.0);
            pb.cubic_to(c, 89.3, c, 96.7, x, 104.0);
            if let Some(path) = pb.finish() {
                let base_alpha = if i == 0 { 0.75 } else { 0.35 };
                stroke_path(
                    pixmap,
                    &path,
                    grey_color(0.45, base_alpha * vib_env),
                    1.6,
                    base_tx,
                );
            }
        }
    }
}

fn draw_fall(pixmap: &mut Pixmap, input: &EffectInput<'_>, base_tx: Transform) {
    let t = input.elapsed;
    if !(t > 0.8 && t < 2.6) {
        return;
    }

    let fade = ((t - 0.8) * 5.0).clamp(0.0, 1.0) * ((2.6 - t) * 4.0).clamp(0.0, 1.0);
    if fade <= 0.001 {
        return;
    }

    let hx = input.anchors.head.x;
    let hy = input.anchors.head.y;
    let fill = rgb_alpha(input.accent, fade);
    let halo = rgb_alpha(HALO_WHITE, fade);

    for i in 0..5 {
        let q = (i as f32) / 5.0 * TAU + t * 4.0;
        let x = hx + libm::cosf(q) * 23.0;
        let y = hy + 27.0 + libm::sinf(q) * 7.0;
        let r = 4.2 - libm::sinf(q);
        draw_star(pixmap, x, y, r, fill, halo, base_tx);
    }
}

pub(crate) fn draw_heart(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    r: f32,
    fill: Color,
    halo: Color,
    tx: Transform,
) {
    let q = |a: f32, b: f32| (x + a * r, y + b * r);
    let mut pb = PathBuilder::new();
    let (x0, y0) = q(0.0, -0.9);
    let (c1x, c1y) = q(-1.5, 0.1);
    let (c2x, c2y) = q(-0.8, 1.25);
    let (mx, my) = q(0.0, 0.5);
    let (c3x, c3y) = q(0.8, 1.25);
    let (c4x, c4y) = q(1.5, 0.1);

    pb.move_to(x0, y0);
    pb.cubic_to(c1x, c1y, c2x, c2y, mx, my);
    pb.cubic_to(c3x, c3y, c4x, c4y, x0, y0);
    pb.close();

    if let Some(path) = pb.finish() {
        draw_shape_with_halo(pixmap, &path, fill, halo, tx);
    }
}

fn draw_star(pixmap: &mut Pixmap, x: f32, y: f32, r: f32, fill: Color, halo: Color, tx: Transform) {
    let mut pb = PathBuilder::new();
    for i in 0..10 {
        let q = (i as f32) / 10.0 * TAU + FRAC_PI_2;
        let k = if i % 2 == 0 { r } else { r * 0.48 };
        let px = x + libm::cosf(q) * k;
        let py = y + libm::sinf(q) * k;
        if i == 0 {
            pb.move_to(px, py);
        } else {
            pb.line_to(px, py);
        }
    }
    pb.close();

    if let Some(path) = pb.finish() {
        draw_shape_with_halo(pixmap, &path, fill, halo, tx);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text(
    pixmap: &mut Pixmap,
    fonts: &FontSet,
    text: &str,
    x: f32,
    y: f32,
    font_size: f32,
    color: Color,
    halo: Option<Color>,
    tilt: f32,
    base_tx: Transform,
) {
    if text.is_empty() || color.alpha() <= 0.001 {
        return;
    }
    let Some(built) = fonts.build_centered_text_path(text, font_size) else {
        return;
    };

    let tx = base_tx
        .pre_concat(Transform::from_translate(x, y))
        .pre_concat(rotate_ccw(tilt));

    if let Some(halo_color) = halo {
        stroke_path(pixmap, &built.path, halo_color, font_size * 0.2, tx);
    }
    fill_path(pixmap, &built.path, color, tx);
}

fn draw_shape_with_halo(pixmap: &mut Pixmap, path: &Path, fill: Color, halo: Color, tx: Transform) {
    stroke_path(pixmap, path, halo, 2.4, tx);
    fill_path(pixmap, path, fill, tx);
}

fn stroke_line(
    pixmap: &mut Pixmap,
    path: &Path,
    color: Color,
    width: f32,
    halo: Option<Color>,
    tx: Transform,
) {
    if let Some(halo_color) = halo {
        stroke_path(pixmap, path, halo_color, width + 2.4, tx);
    }
    stroke_path(pixmap, path, color, width, tx);
}

pub(crate) fn fill_path(pixmap: &mut Pixmap, path: &Path, color: Color, tx: Transform) {
    if color.alpha() <= 0.0001 {
        return;
    }
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(path, &paint, FillRule::Winding, tx, None);
}

pub(crate) fn stroke_path(
    pixmap: &mut Pixmap,
    path: &Path,
    color: Color,
    width: f32,
    tx: Transform,
) {
    if color.alpha() <= 0.0001 || width <= 0.0 {
        return;
    }
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    pixmap.stroke_path(path, &paint, &stroke, tx, None);
}

pub(crate) fn rgb_alpha(rgb: Rgb, alpha: f32) -> Color {
    Color::from_rgba(
        rgb.r as f32 / 255.0,
        rgb.g as f32 / 255.0,
        rgb.b as f32 / 255.0,
        alpha.clamp(0.0, 1.0),
    )
    .unwrap_or(Color::TRANSPARENT)
}

fn grey_color(w: f32, alpha: f32) -> Color {
    let g = w.clamp(0.0, 1.0);
    Color::from_rgba(g, g, g, alpha.clamp(0.0, 1.0)).unwrap_or(Color::TRANSPARENT)
}
