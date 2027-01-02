//! 闲置玩具矢量绘制：内置四种与内容包新增玩具共用同一套数据驱动绘制管线。
//!
//! 坐标系与上游 `brocketdesign/cat-cursor` (`f4417f81`) `windows/Toys.cs` 一致：
//! 画布 240 × 220，Y 轴向上，脚下原点 (120, 58)。

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect, Stroke,
    Transform,
};

use cat_core::{Toy, ToyColor, ToyGeometry, ToyLibrary, ToyPart, ToyPathCmd, ToySpec};

use crate::effects::{canvas_transform, fill_path, pixmap_to_rgba, rgb_alpha, rotate_ccw, stroke_path};
use crate::types::{RenderTarget, Rgb, RgbaImage, CANVAS, HALO_WHITE, ORIGIN};

/// 闲置毛线球默认强调色（上游 `Model.Accent` 默认绯红 `#C23A54`，与 `docs/toys.png` 一致）。
pub const DEFAULT_TOY_ACCENT: Rgb = Rgb::from_hex(0xC23A54);

/// 玩具显现比例的可见阈值，低于该值直接跳过绘制（与上游 `Effects.Active` / `Toys.Draw` 一致）。
pub const TOY_SHOW_EPSILON: f32 = 0.02;

/// 四种内置可绘制闲置玩具标识（兼容接口，内部同样走 [`ToySpec`] 数据管线）。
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

    pub fn builtin_spec(self) -> &'static ToySpec {
        let behavior = match self {
            ToyKind::Yarn => Toy::Yarn,
            ToyKind::Mouse => Toy::Mouse,
            ToyKind::Feather => Toy::Feather,
            ToyKind::Fish => Toy::Fish,
        };
        ToyLibrary::builtin().for_behavior(behavior)
    }
}

/// 单帧闲置玩具渲染输入。
#[derive(Clone, Debug, PartialEq)]
pub struct ToyInput {
    /// 玩具种类（`spec` 为 `None` 时按内置数据查找）。
    pub toy: ToyKind,
    /// 可选数据驱动玩具规格（内容包与内置玩具统一走此字段）。
    pub spec: Option<ToySpec>,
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
    /// 毛线球或使用 `"accent"` 配色的玩具颜色（默认 `#C23A54`）。
    pub accent: Rgb,
}

impl Default for ToyInput {
    fn default() -> Self {
        Self {
            toy: ToyKind::Yarn,
            spec: None,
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

/// 渲染单帧闲置玩具（含地面投影、可选挂绳与玩具本体）到透明背景预乘 RGBA 图像。
pub fn render_toy(input: &ToyInput, target: RenderTarget) -> RgbaImage {
    let (width, height) = target.resolved_dimensions();
    let Some(mut pixmap) = Pixmap::new(width, height) else {
        return RgbaImage::transparent(width, height);
    };
    paint_toy_frame(&mut pixmap, input, target, &mut None);
    pixmap_to_rgba(pixmap)
}

/// 画到已有的透明画布上。
pub(crate) fn paint_toy_frame(pixmap: &mut Pixmap, input: &ToyInput, target: RenderTarget, scratch: &mut Option<Mask>) {
    if !is_toy_visible(input) {
        return;
    }
    let scale = if target.scale.is_finite() && target.scale > 0.0 {
        target.scale
    } else {
        1.0
    };
    let base_tx = canvas_transform(pixmap.height(), scale, target.offset.x, target.offset.y);
    draw_toy(pixmap, input, base_tx, scratch);
}

fn draw_toy(pixmap: &mut Pixmap, input: &ToyInput, base_tx: Transform, scratch: &mut Option<Mask>) {
    let h = input.heading;
    let k = input.show.clamp(0.0, 1.0);
    if k <= TOY_SHOW_EPSILON {
        return;
    }
    let spec = input.spec.as_ref().unwrap_or_else(|| input.toy.builtin_spec());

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
    let shadow_w = spec.shadow_width * spec.scale;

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

    // 顶部渐隐挂绳（如羽毛或内容包吊绳玩具）
    if let Some(rope) = spec.rope {
        let top = (ORIGIN.0 + (p.0 - ORIGIN.0) * 0.45, CANVAS.1 - 4.0);
        let q_pt = |q: f32| -> (f32, f32) {
            (p.0 + (top.0 - p.0) * q * q, p.1 + (top.1 - p.1) * q)
        };
        let rope_rgb = Rgb::new(rope.color[0], rope.color[1], rope.color[2]);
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
                stroke_path(pixmap, &seg, rgb_alpha(rope_rgb, alpha), rope.width, base_tx);
            }
        }
    }

    // 玩具本体：局部中心 (0, 0)
    let flip_x = if input.back { -1.0 } else { 1.0 };
    let rot_sign = if ch <= 0.0 { -1.0 } else { 1.0 };
    let s = k * spec.scale;
    let toy_tx = base_tx
        .pre_concat(Transform::from_translate(p.0, p.1))
        .pre_concat(Transform::from_scale(s * flip_x, s))
        .pre_concat(rotate_ccw(input.turn * rot_sign));

    paint_toy_spec(pixmap, spec, input.elapsed * spec.speed, input.accent, toy_tx, scratch);
}

/// 设置页的静态玩具，不带地面投影和挂绳。保留白边，供高分屏缩放。
pub fn render_toy_icon(toy: ToyKind) -> RgbaImage {
    render_toy_spec_icon(toy.builtin_spec())
}

/// 按数据驱动玩具规格渲染设置页静态图标（192 × 144）。
pub fn render_toy_spec_icon(spec: &ToySpec) -> RgbaImage {
    let mut image = Pixmap::new(192, 144).unwrap();
    let s = spec.icon.scale * spec.scale;
    let tx = Transform::from_row(s, 0., 0., -s, spec.icon.x, spec.icon.y);
    paint_toy_spec(&mut image, spec, 0.0, DEFAULT_TOY_ACCENT, tx, &mut None);
    pixmap_to_rgba(image)
}

fn resolve_color(c: ToyColor, accent: Rgb) -> Rgb {
    match c {
        ToyColor::Fixed([r, g, b]) => Rgb::new(r, g, b),
        ToyColor::Accent => accent,
    }
}

fn build_part_path(part: &ToyPart, t: f32) -> Option<Path> {
    let path = match &part.geom {
        ToyGeometry::Oval { center, radii } => {
            oval_center(center[0].eval(t), center[1].eval(t), radii[0].eval(t), radii[1].eval(t))
        }
        ToyGeometry::OvalRect { x, y, w, h } => oval_rect(x.eval(t), y.eval(t), w.eval(t), h.eval(t)),
        ToyGeometry::Line { from, to } => line_path((from[0].eval(t), from[1].eval(t)), (to[0].eval(t), to[1].eval(t))),
        ToyGeometry::Quad { a, b, c } => quad_path(
            (a[0].eval(t), a[1].eval(t)),
            (b[0].eval(t), b[1].eval(t)),
            (c[0].eval(t), c[1].eval(t)),
        ),
        ToyGeometry::Cubic { a, b, c, d } => cubic_path(
            (a[0].eval(t), a[1].eval(t)),
            (b[0].eval(t), b[1].eval(t)),
            (c[0].eval(t), c[1].eval(t)),
            (d[0].eval(t), d[1].eval(t)),
        ),
        ToyGeometry::Path(cmds) => {
            let mut pb = PathBuilder::new();
            for cmd in cmds {
                match *cmd {
                    ToyPathCmd::Move(p) => pb.move_to(p[0].eval(t), p[1].eval(t)),
                    ToyPathCmd::Line(p) => pb.line_to(p[0].eval(t), p[1].eval(t)),
                    ToyPathCmd::Quad(c, p) => pb.quad_to(c[0].eval(t), c[1].eval(t), p[0].eval(t), p[1].eval(t)),
                    ToyPathCmd::Cubic(c1, c2, p) => pb.cubic_to(
                        c1[0].eval(t),
                        c1[1].eval(t),
                        c2[0].eval(t),
                        c2[1].eval(t),
                        p[0].eval(t),
                        p[1].eval(t),
                    ),
                    ToyPathCmd::Close => pb.close(),
                }
            }
            pb.finish()
        }
    }?;
    if let Some(rot) = part.rotate {
        path.transform(rotate_ccw(rot.eval(t)))
    } else {
        Some(path)
    }
}

fn paint_toy_spec(pixmap: &mut Pixmap, spec: &ToySpec, t: f32, accent: Rgb, tx: Transform, scratch: &mut Option<Mask>) {
    let mut paths: Vec<Option<Path>> = Vec::with_capacity(spec.parts.len());
    for part in &spec.parts {
        paths.push(build_part_path(part, t));
    }

    // 1. 先统一绘制所有贴纸白边
    for (part, path) in spec.parts.iter().zip(paths.iter()) {
        if part.halo {
            if let Some(p) = path {
                stroke_edge(pixmap, p, tx);
            }
        }
    }

    // 2. 按顺序绘制填色与描边；复用最近一次裁剪遮罩（零 HashMap 分配）
    // 只跨帧复用内存，裁剪路径随动画变化，每帧重新生成。
    let mut cached_idx = None;
    for (part, path) in spec.parts.iter().zip(paths.iter()) {
        let Some(p) = path else { continue };
        let clip_idx = part
            .clip_to
            .as_deref()
            .and_then(|target| spec.parts.iter().position(|other| other.id.as_deref() == Some(target)));
        let mask = if let Some(idx) = clip_idx {
            if cached_idx != Some(idx) {
                cached_idx = paths[idx].as_ref().and_then(|clip_path| {
                    if let Some(m) = scratch.as_mut() {
                        m.clear();
                    } else {
                        *scratch = Mask::new(pixmap.width(), pixmap.height());
                    }
                    scratch.as_mut()?.fill_path(clip_path, FillRule::Winding, true, tx);
                    Some(idx)
                });
            }
            cached_idx.and(scratch.as_ref())
        } else {
            None
        };

        if let Some(fill) = part.fill {
            let rgb = resolve_color(fill, accent);
            if let Some(m) = mask {
                fill_masked(pixmap, p, rgb_alpha(rgb, 1.0), tx, m);
                if part.outline {
                    let outline = Color::from_rgba(0.0, 0.0, 0.0, 56.0 / 255.0).unwrap_or(Color::TRANSPARENT);
                    stroke_masked(pixmap, p, outline, 0.7, tx, m);
                }
            } else if part.outline {
                fill_outlined(pixmap, p, rgb, tx);
            } else {
                fill_path(pixmap, p, rgb_alpha(rgb, 1.0), tx);
            }
        }
        if let Some(st) = part.stroke {
            let rgb = resolve_color(st.color, accent);
            let color = rgb_alpha(rgb, st.alpha);
            if let Some(m) = mask {
                stroke_masked(pixmap, p, color, st.width, tx, m);
            } else {
                stroke_path(pixmap, p, color, st.width, tx);
            }
        }
    }
}

/// 供 `food.rs` 绘制小鱼干食物使用。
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

fn fill_masked(pixmap: &mut Pixmap, path: &Path, color: Color, tx: Transform, mask: &Mask) {
    if color.alpha() <= 0.0001 {
        return;
    }
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_path(path, &paint, FillRule::Winding, tx, Some(mask));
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
