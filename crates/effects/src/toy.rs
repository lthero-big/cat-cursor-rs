//! 闲置玩具矢量绘制：毛线球、发条老鼠、羽毛、毛绒小鱼。
//!
//! 坐标系与上游 `brocketdesign/cat-cursor` (`f4417f81`) `windows/Toys.cs` 一致：
//! 画布 240 × 220，Y 轴向上，脚下原点 (120, 58)。
//! 本模块保持独立于 `cat-core`，仅接收猫空间坐标与动画时钟，不改动 `yarn.rs`。

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect, Stroke,
    Transform,
};

use crate::effects::{canvas_transform, fill_path, pixmap_to_rgba, rgb_alpha, rotate_ccw, stroke_path};
use crate::types::{RenderTarget, Rgb, RgbaImage, CANVAS, HALO_WHITE, ORIGIN};

/// 闲置毛线球默认强调色（上游 `Model.Accent` 默认绯红 `#C23A54`，与 `docs/toys.png` 一致）。
pub const DEFAULT_TOY_ACCENT: Rgb = Rgb::from_hex(0xC23A54);

/// 玩具显现比例的可见阈值，低于该值直接跳过绘制（与上游 `Effects.Active` / `Toys.Draw` 一致）。
pub const TOY_SHOW_EPSILON: f32 = 0.02;

/// 四种可绘制的闲置玩具。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToyKind {
    #[default]
    Yarn,
    Mouse,
    Feather,
    Fish,
}

impl ToyKind {
    pub const ALL: [ToyKind; 4] = [
        ToyKind::Yarn,
        ToyKind::Mouse,
        ToyKind::Feather,
        ToyKind::Fish,
    ];
}

/// 单帧闲置玩具渲染输入。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToyInput {
    /// 玩具种类。
    pub toy: ToyKind,
    /// 玩具在猫空间的三维坐标 `[x, y, z]`（x 向前，y 向左，z 向上）。
    pub pos: [f32; 3],
    /// 玩具局部旋转弧度（由轨迹给出）。
    pub turn: f32,
    /// 是否水平翻转（发条老鼠折返时为 `true`）。
    pub back: bool,
    /// 玩具动画时钟（秒），用于老鼠尾巴/发条、羽毛微颤、鱼尾摆动。
    pub elapsed: f32,
    /// 角色朝向（弧度，0 向右，-PI/2 朝向屏幕前）。
    pub heading: f32,
    /// 显现缩放比例（`0.0..=1.0`），控制出现和消失时的缩放过渡。
    pub show: f32,
    /// 毛线球颜色（默认 `#C23A54`，可按主题覆盖）。
    pub accent: Rgb,
}

impl Default for ToyInput {
    fn default() -> Self {
        Self {
            toy: ToyKind::Yarn,
            pos: [42.0, 0.0, 8.5],
            turn: 0.0,
            back: false,
            elapsed: 0.0,
            heading: -2.35,
            show: 1.0,
            accent: DEFAULT_TOY_ACCENT,
        }
    }
}

/// 判断该帧闲置玩具是否会产生可见像素。
pub fn is_toy_visible(input: &ToyInput) -> bool {
    input.show.is_finite()
        && input.show > TOY_SHOW_EPSILON
        && input.elapsed.is_finite()
        && input.heading.is_finite()
        && input.turn.is_finite()
        && input.pos.iter().all(|v| v.is_finite())
}

/// 渲染单帧闲置玩具（含地面投影、羽毛挂绳与玩具本体）到透明背景预乘 RGBA 图像。
pub fn render_toy(input: &ToyInput, target: RenderTarget) -> RgbaImage {
    let (width, height) = target.resolved_dimensions();
    let Some(mut pixmap) = Pixmap::new(width, height) else {
        return RgbaImage::transparent(width, height);
    };
    paint_toy_frame(&mut pixmap, input, target);
    pixmap_to_rgba(pixmap)
}

/// 画到已有的透明画布上。
pub(crate) fn paint_toy_frame(pixmap: &mut Pixmap, input: &ToyInput, target: RenderTarget) {
    if !is_toy_visible(input) {
        return;
    }
    let scale = if target.scale.is_finite() && target.scale > 0.0 {
        target.scale
    } else {
        1.0
    };
    let base_tx = canvas_transform(pixmap.height(), scale, target.offset.x, target.offset.y);
    draw_toy(pixmap, input, base_tx);
}

fn draw_toy(pixmap: &mut Pixmap, input: &ToyInput, base_tx: Transform) {
    let h = input.heading;
    let k = input.show.clamp(0.0, 1.0);
    if k <= TOY_SHOW_EPSILON {
        return;
    }

    let ch = libm::cosf(h);
    let sh = libm::sinf(h);
    let on = |v: [f32; 3]| -> (f32, f32) {
        (
            ORIGIN.0 + v[0] * ch - v[1] * sh,
            ORIGIN.1 + (v[0] * sh + v[1] * ch) * 0.42 + v[2] * 0.9075,
        )
    };

    let p = on(input.pos);
    let low = on([input.pos[0], input.pos[1], 0.0]);
    let far = (1.0 - input.pos[2] / 90.0).max(0.4);
    let shadow_w = if input.toy == ToyKind::Fish { 26.0 } else { 19.0 };

    // 地面投影
    if let Some(rect) = Rect::from_xywh(
        low.0 - shadow_w * 0.5 * far + 2.0,
        low.1 - 4.0,
        shadow_w * far,
        6.5 * far,
    ) {
        if let Some(path) = PathBuilder::from_oval(rect) {
            let alpha = (0.15 * k * far).clamp(0.0, 1.0);
            fill_path(
                pixmap,
                &path,
                Color::from_rgba(0.0, 0.0, 0.0, alpha).unwrap_or(Color::TRANSPARENT),
                base_tx,
            );
        }
    }

    // 羽毛顶部渐隐挂绳
    if input.toy == ToyKind::Feather {
        let top = (ORIGIN.0 + (p.0 - ORIGIN.0) * 0.45, CANVAS.1 - 4.0);
        let q_pt = |q: f32| -> (f32, f32) {
            (p.0 + (top.0 - p.0) * q * q, p.1 + (top.1 - p.1) * q)
        };
        let rope_rgb = Rgb::from_hex(0x8A6A5A);
        for i in 0..14 {
            let f0 = i as f32 / 14.0;
            let f1 = (i + 1) as f32 / 14.0;
            let (x0, y0) = q_pt(f0);
            let (x1, y1) = q_pt(f1);
            let mut pb = PathBuilder::new();
            pb.move_to(x0, y0);
            pb.line_to(x1, y1);
            if let Some(seg) = pb.finish() {
                let alpha = ((1.0 - f0) * 0.9 * k).clamp(0.0, 1.0);
                stroke_path(pixmap, &seg, rgb_alpha(rope_rgb, alpha), 1.3, base_tx);
            }
        }
    }

    // 玩具本体：局部中心 (0, 0)，宽度约 26 画布单位
    let flip_x = if input.back { -1.0 } else { 1.0 };
    let rot_sign = if ch <= 0.0 { -1.0 } else { 1.0 };
    let toy_tx = base_tx
        .pre_concat(Transform::from_translate(p.0, p.1))
        .pre_concat(Transform::from_scale(k * flip_x, k))
        .pre_concat(rotate_ccw(input.turn * rot_sign));

    paint_toy(pixmap, input.toy, input.elapsed, input.accent, toy_tx);
}

/// 设置页的静态玩具，不带地面投影和羽毛挂绳。保留白边，供高分屏缩放。
pub fn render_toy_icon(toy: ToyKind) -> RgbaImage {
    let mut image = Pixmap::new(192, 144).unwrap();
    let (x, y, scale) = match toy {
        ToyKind::Mouse => (114., 84., 4.),
        ToyKind::Feather => (96., 36., 4.8),
        ToyKind::Fish => (96., 72., 4.),
        ToyKind::Yarn => (80., 72., 5.5),
    };
    let tx = Transform::from_row(scale, 0., 0., -scale, x, y);
    paint_toy(&mut image, toy, 0., DEFAULT_TOY_ACCENT, tx);
    pixmap_to_rgba(image)
}

fn paint_toy(pixmap: &mut Pixmap, toy: ToyKind, t: f32, accent: Rgb, tx: Transform) {
    match toy {
        ToyKind::Mouse => paint_mouse(pixmap, t, tx),
        ToyKind::Feather => paint_feather(pixmap, t, tx),
        ToyKind::Fish => paint_fish(pixmap, t, tx, Rgb::from_hex(0x4FA9D8)),
        ToyKind::Yarn => paint_yarn(pixmap, accent, tx),
    }
}

fn paint_mouse(pixmap: &mut Pixmap, t: f32, tx: Transform) {
    let wag = libm::sinf(t * 14.0) * 3.0;
    let w = 1.2 + libm::cosf(t * 9.0).abs() * 3.4;

    let tail = cubic_path((-10.0, -2.0), (-15.0, -5.0), (-18.0, 5.0 - wag), (-23.0, 1.0 + wag));
    let body = {
        let mut pb = PathBuilder::new();
        pb.move_to(13.0, -2.0);
        pb.cubic_to(8.0, 11.0, -11.0, 12.0, -11.0, -4.0);
        pb.cubic_to(-9.0, -6.0, 10.0, -6.0, 13.0, -2.0);
        pb.close();
        pb.finish()
    };
    let key_stem = line_path((-3.0, 6.0), (-3.0, 10.0));
    let key_left = oval_rect(-3.0 - w, 10.0, w, 4.4);
    let key_right = oval_rect(-3.0, 10.0, w, 4.4);
    let ear = oval_center(3.5, 6.0, 3.6, 3.8);

    // 贴纸白边
    for path in [&tail, &body, &ear, &key_stem, &key_left, &key_right]
        .into_iter()
        .flatten()
    {
        stroke_edge(pixmap, path, tx);
    }

    if let Some(p) = &tail {
        stroke_rgb(pixmap, p, Rgb::from_hex(0xE58B98), 1.8, 1.0, tx);
    }
    for path in [&key_stem, &key_left, &key_right].into_iter().flatten() {
        stroke_rgb(pixmap, path, Rgb::from_hex(0xD9A02B), 1.7, 1.0, tx);
    }
    if let Some(p) = &body {
        fill_outlined(pixmap, p, Rgb::from_hex(0x9AA6B5), tx);
    }
    if let Some(p) = &ear {
        fill_outlined(pixmap, p, Rgb::from_hex(0xB9C3CF), tx);
    }
    if let Some(p) = oval_center(3.7, 5.8, 2.0, 2.2) {
        fill_outlined(pixmap, &p, Rgb::from_hex(0xF0A9B4), tx);
    }
    if let Some(p) = oval_center(8.0, 1.6, 1.2, 1.4) {
        fill_outlined(pixmap, &p, Rgb::from_hex(0x1D1D1F), tx);
    }
    if let Some(p) = oval_center(13.0, -1.6, 1.4, 1.3) {
        fill_outlined(pixmap, &p, Rgb::from_hex(0xE58B98), tx);
    }
}

fn paint_feather(pixmap: &mut Pixmap, t: f32, tx: Transform) {
    let f = libm::sinf(t * 11.0) * 0.06;
    let turns = [-0.62 - f, 0.62 + f, 0.0];
    let lengths = [15.0f32, 15.0, 19.0];
    let colors = [
        Rgb::from_hex(0x37A6A0),
        Rgb::from_hex(0xF0A33A),
        Rgb::from_hex(0xE0567A),
    ];

    let mut plumes: Vec<Path> = Vec::with_capacity(3);
    for i in 0..3 {
        let n = lengths[i];
        let mut pb = PathBuilder::new();
        pb.move_to(0.0, 0.0);
        pb.cubic_to(-6.5, -n * 0.35, -4.0, -n * 0.9, 0.0, -n);
        pb.cubic_to(4.0, -n * 0.9, 6.5, -n * 0.35, 0.0, 0.0);
        pb.close();
        if let Some(path) = pb.finish().and_then(|p| p.transform(rotate_ccw(turns[i]))) {
            plumes.push(path);
        }
    }
    let bead = oval_center(0.0, 0.0, 2.8, 2.8);

    // 贴纸白边
    for p in &plumes {
        stroke_edge(pixmap, p, tx);
    }
    if let Some(b) = &bead {
        stroke_edge(pixmap, b, tx);
    }

    // 三片羽毛填色
    for (p, &col) in plumes.iter().zip(colors.iter()) {
        fill_outlined(pixmap, p, col, tx);
    }

    // 羽轴高光线
    let white = Rgb::from_hex(0xFFFFFF);
    for &q in &turns {
        if let Some(quill) = line_path((0.0, 0.0), (libm::sinf(q) * 11.0, -libm::cosf(q) * 11.0)) {
            stroke_rgb(pixmap, &quill, white, 0.9, 0.7, tx);
        }
    }

    // 顶部木珠
    if let Some(b) = &bead {
        fill_outlined(pixmap, b, Rgb::from_hex(0x7A4B2E), tx);
    }
}

pub(crate) fn paint_fish(pixmap: &mut Pixmap, t: f32, tx: Transform, color: Rgb) {
    let w = libm::sinf(t * 13.0) * 2.0;

    let fin = {
        let mut pb = PathBuilder::new();
        pb.move_to(-8.0, 0.0);
        pb.line_to(-16.5, 6.5 + w);
        pb.quad_to(-12.5, w, -16.5, -6.5 + w);
        pb.close();
        pb.finish()
    };
    let body = {
        let mut pb = PathBuilder::new();
        pb.move_to(14.0, 0.0);
        pb.cubic_to(8.0, 10.5, -4.0, 9.0, -10.0, 0.0);
        pb.cubic_to(-4.0, -9.0, 8.0, -10.5, 14.0, 0.0);
        pb.close();
        pb.finish()
    };

    if let Some(p) = &fin {
        stroke_edge(pixmap, p, tx);
    }
    if let Some(p) = &body {
        stroke_edge(pixmap, p, tx);
    }
    if let Some(p) = &fin {
        fill_outlined(pixmap, p, Rgb::from_hex(0xF08A4B), tx);
    }
    if let Some(p) = &body {
        fill_outlined(pixmap, p, color, tx);
    }

    // 鱼身三条白色弧纹
    let white = Rgb::from_hex(0xFFFFFF);
    for x in [-4.5f32, -0.5, 3.5] {
        if let Some(arc) = quad_path((x, 4.6), (x + 2.6, 0.0), (x, -4.6)) {
            stroke_rgb(pixmap, &arc, white, 1.2, 0.75, tx);
        }
    }

    // 叉号小眼睛
    let ink = Rgb::from_hex(0x1D1D1F);
    for (a, b) in [((7.6, 3.0), (10.0, 0.6)), ((10.0, 3.0), (7.6, 0.6))] {
        if let Some(seg) = line_path(a, b) {
            stroke_rgb(pixmap, &seg, ink, 1.1, 1.0, tx);
        }
    }
}

fn paint_yarn(pixmap: &mut Pixmap, accent: Rgb, tx: Transform) {
    let ball = oval_center(0.0, 0.0, 8.5, 8.5);
    let end = cubic_path((6.0, -6.0), (10.0, -11.0), (12.0, -1.0), (17.0, -5.0));

    if let Some(p) = &ball {
        stroke_edge(pixmap, p, tx);
    }
    if let Some(p) = &end {
        stroke_edge(pixmap, p, tx);
    }
    if let Some(p) = &end {
        stroke_rgb(pixmap, p, accent, 1.5, 1.0, tx);
    }
    if let Some(p) = &ball {
        fill_outlined(pixmap, p, accent, tx);
    }

    // 球面缠绕毛线纹路，裁剪到圆球轮廓内部
    let Some(ball_path) = &ball else {
        return;
    };
    let Some(mut mask) = Mask::new(pixmap.width(), pixmap.height()) else {
        return;
    };
    mask.fill_path(ball_path, FillRule::Winding, true, tx);

    let dark = Color::from_rgba(0.0, 0.0, 0.0, 0.25).unwrap_or(Color::TRANSPARENT);
    let light = Color::from_rgba(1.0, 1.0, 1.0, 0.6).unwrap_or(Color::TRANSPARENT);

    let dark_arcs = [
        ((-2.0, -8.0), (-6.0, -1.0), (-1.0, 8.0)),
        ((2.0, -8.0), (-1.0, -1.0), (4.0, 7.0)),
    ];
    for (a, b, c) in dark_arcs {
        if let Some(arc) = quad_path(a, b, c) {
            stroke_masked(pixmap, &arc, dark, 1.0, tx, &mask);
        }
    }

    let light_arcs = [
        ((-8.0, 3.0), (1.0, 8.0), (8.0, 1.0)),
        ((-8.0, -1.0), (1.0, 4.0), (8.0, -2.0)),
        ((-7.0, -5.0), (1.0, 0.0), (7.0, -5.0)),
    ];
    for (a, b, c) in light_arcs {
        if let Some(arc) = quad_path(a, b, c) {
            stroke_masked(pixmap, &arc, light, 1.0, tx, &mask);
        }
    }
}

fn oval_center(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Path> {
    Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0).and_then(PathBuilder::from_oval)
}

fn oval_rect(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Rect::from_xywh(x, y, w, h).and_then(PathBuilder::from_oval)
}

fn line_path(a: (f32, f32), b: (f32, f32)) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.line_to(b.0, b.1);
    pb.finish()
}

fn quad_path(a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.quad_to(b.0, b.1, c.0, c.1);
    pb.finish()
}

fn cubic_path(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(a.0, a.1);
    pb.cubic_to(b.0, b.1, c.0, c.1, d.0, d.1);
    pb.finish()
}

fn stroke_edge(pixmap: &mut Pixmap, path: &Path, tx: Transform) {
    stroke_path(pixmap, path, rgb_alpha(HALO_WHITE, 1.0), 3.6, tx);
}

fn fill_outlined(pixmap: &mut Pixmap, path: &Path, rgb: Rgb, tx: Transform) {
    fill_path(pixmap, path, rgb_alpha(rgb, 1.0), tx);
    let outline = Color::from_rgba(0.0, 0.0, 0.0, 56.0 / 255.0).unwrap_or(Color::TRANSPARENT);
    stroke_path(pixmap, path, outline, 0.7, tx);
}

fn stroke_rgb(pixmap: &mut Pixmap, path: &Path, rgb: Rgb, width: f32, alpha: f32, tx: Transform) {
    stroke_path(pixmap, path, rgb_alpha(rgb, alpha), width, tx);
}

fn stroke_masked(
    pixmap: &mut Pixmap,
    path: &Path,
    color: Color,
    width: f32,
    tx: Transform,
    mask: &Mask,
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
    pixmap.stroke_path(path, &paint, &stroke, tx, Some(mask));
}
