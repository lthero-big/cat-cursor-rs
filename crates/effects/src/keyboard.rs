//! 键盘互动小键盘矢量绘制：出现、左右键区按下与收起。
//!
//! 使用与 `crates/core/src/quadruped/rig.rs` 和 `toy.rs` 相同的 2.5D 地面投影坐标系
//! （画布 240 × 220，Y 轴向上，脚下原点 (120, 58)），使小键盘稳稳落在角色前爪下方。

use tiny_skia::{Color, Path, PathBuilder, Pixmap, Transform};

use crate::effects::{canvas_transform, fill_path, pixmap_to_rgba, rgb_alpha, stroke_path};
use crate::types::{RenderTarget, Rgb, RgbaImage, DEFAULT_ACCENT, HALO_WHITE, ORIGIN};

/// 小键盘显现比例的可见阈值，低于该值跳过绘制。
pub const KEYBOARD_SHOW_EPSILON: f32 = 0.02;

/// 键盘中心在猫空间的前向距离（前爪落点约 x = 35.0）。
const KB_CENTER_X: f32 = 37.0;
const KB_HALF_W: f32 = 29.0; // y_left 方向半宽，总宽 58（保证背面朝向也清晰可见）
const KB_HALF_D: f32 = 11.5; // x_fwd 方向半深，总深 23（x ∈ [25.5, 48.5]）

/// 单帧小键盘渲染输入。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyboardInput {
    /// 角色朝向（弧度，0 向右，-PI/2 朝向屏幕前）。
    pub heading: f32,
    /// 显现缩放比例（`0.0..=1.0`），控制出现和收起的平滑过渡。
    pub show: f32,
    /// 左前爪按压强度（`0.0..=1.0`），驱动左侧键帽下陷与反馈。
    pub left_press: f32,
    /// 右前爪按压强度（`0.0..=1.0`），驱动右侧键帽下陷与反馈。
    pub right_press: f32,
    /// 累计落爪拍数，用于在左右键区轮换高亮键帽（纯视觉，不对应真实按键）。
    pub taps: u32,
    /// 强调色（用于按下键帽微亮与指示灯）。
    pub accent: Rgb,
}

impl Default for KeyboardInput {
    fn default() -> Self {
        Self {
            heading: -2.35,
            show: 1.0,
            left_press: 0.0,
            right_press: 0.0,
            taps: 0,
            accent: DEFAULT_ACCENT,
        }
    }
}

/// 判断该帧小键盘是否会产生可见像素（供调用方早退，避免无用分配和上传）。
pub fn is_keyboard_visible(input: &KeyboardInput) -> bool {
    input.show.is_finite()
        && input.show > KEYBOARD_SHOW_EPSILON
        && input.heading.is_finite()
        && input.left_press.is_finite()
        && input.right_press.is_finite()
}

/// 渲染单帧迷你小键盘到透明背景的预乘 RGBA 图像。
pub fn render_keyboard(input: &KeyboardInput, target: RenderTarget) -> RgbaImage {
    let (width, height) = target.resolved_dimensions();
    let Some(mut pixmap) = Pixmap::new(width, height) else {
        return RgbaImage::transparent(width, height);
    };
    paint_keyboard(&mut pixmap, input, target);
    pixmap_to_rgba(pixmap)
}

/// 画到已有的透明画布上。
pub(crate) fn paint_keyboard(pixmap: &mut Pixmap, input: &KeyboardInput, target: RenderTarget) {
    if !is_keyboard_visible(input) {
        return;
    }
    let scale = if target.scale.is_finite() && target.scale > 0.0 {
        target.scale
    } else {
        1.0
    };
    let base_tx = canvas_transform(pixmap.height(), scale, target.offset.x, target.offset.y);
    draw_keyboard(pixmap, input, base_tx);
}

struct Proj {
    ch: f32,
    sh: f32,
    k: f32,
}

impl Proj {
    /// 猫空间 `(x_fwd, y_left, z_up)` -> 画布坐标（以键盘中心为缩放原点）。
    fn pt(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let sx = KB_CENTER_X + (x - KB_CENTER_X) * self.k;
        let sy = y * self.k;
        let sz = z * self.k;
        let wx = sx * self.ch - sy * self.sh;
        let wy = sx * self.sh + sy * self.ch;
        (ORIGIN.0 + wx, ORIGIN.1 + wy * 0.42 + sz * 0.9075)
    }

    /// 按键盘倾角计算顶面高度（靠近角色一侧略低，远侧略高）。
    fn deck_z(x: f32) -> f32 {
        let u = ((x - (KB_CENTER_X - KB_HALF_D)) / (2.0 * KB_HALF_D)).clamp(0.0, 1.0);
        3.2 + 3.0 * u
    }

    /// 投影空间中某点的深度（越小越靠近镜头）。
    fn depth(&self, x: f32, y: f32) -> f32 {
        let sx = KB_CENTER_X + (x - KB_CENTER_X) * self.k;
        let sy = y * self.k;
        sx * self.sh + sy * self.ch
    }
}

fn draw_keyboard(pixmap: &mut Pixmap, input: &KeyboardInput, tx: Transform) {
    let k = input.show.clamp(0.0, 1.0);
    let lp = input.left_press.clamp(0.0, 1.0);
    let rp = input.right_press.clamp(0.0, 1.0);
    let p = Proj {
        ch: libm::cosf(input.heading),
        sh: libm::sinf(input.heading),
        k,
    };

    let x0 = KB_CENTER_X - KB_HALF_D;
    let x1 = KB_CENTER_X + KB_HALF_D;
    let y0 = -KB_HALF_W;
    let y1 = KB_HALF_W;
    let z0 = Proj::deck_z(x0);
    let z1 = Proj::deck_z(x1);

    // 1. 地面阴影
    let shadow_quad = [
        p.pt(x0 - 1.5, y0 - 1.5, 0.0),
        p.pt(x0 - 1.5, y1 + 1.5, 0.0),
        p.pt(x1 + 1.5, y1 + 1.5, 0.0),
        p.pt(x1 + 1.5, y0 - 1.5, 0.0),
    ];
    if let Some(path) = quad_path(shadow_quad) {
        let alpha = (0.16 * k).clamp(0.0, 1.0);
        fill_path(
            pixmap,
            &path,
            Color::from_rgba(0.0, 0.0, 0.0, alpha).unwrap_or(Color::TRANSPARENT),
            tx,
        );
    }

    // 键盘底座 8 个顶点（底面 4 点 + 顶面 4 点）
    let b00 = p.pt(x0, y0, 0.0);
    let b01 = p.pt(x0, y1, 0.0);
    let b11 = p.pt(x1, y1, 0.0);
    let b10 = p.pt(x1, y0, 0.0);

    let t00 = p.pt(x0, y0, z0);
    let t01 = p.pt(x0, y1, z0);
    let t11 = p.pt(x1, y1, z1);
    let t10 = p.pt(x1, y0, z1);

    // 四条侧壁，按深度筛选朝向镜头的侧壁
    let walls = [
        ([b00, b01, t01, t00], p.depth(x0, 0.0), Rgb::from_hex(0xAEB6C4)),
        ([b11, b10, t10, t11], p.depth(x1, 0.0), Rgb::from_hex(0x9FA8B8)),
        ([b01, b11, t11, t01], p.depth(KB_CENTER_X, y1), Rgb::from_hex(0xA6AFBE)),
        ([b10, b00, t00, t10], p.depth(KB_CENTER_X, y0), Rgb::from_hex(0xA6AFBE)),
    ];
    let center_depth = p.depth(KB_CENTER_X, 0.0);
    let top_deck = quad_path([t00, t01, t11, t10]);

    // 2. 贴纸白边（底层描边，与玩具风格统一）
    let halo = rgb_alpha(HALO_WHITE, k);
    for (pts, d, _) in &walls {
        if *d <= center_depth + 0.5 {
            if let Some(path) = quad_path(*pts) {
                stroke_path(pixmap, &path, halo, 3.6 * k.max(0.4), tx);
            }
        }
    }
    if let Some(path) = &top_deck {
        stroke_path(pixmap, path, halo, 3.6 * k.max(0.4), tx);
    }

    // 3. 底座可见侧壁与顶面
    let outline = Color::from_rgba(0.11, 0.13, 0.18, 0.34 * k).unwrap_or(Color::TRANSPARENT);
    for (pts, d, col) in &walls {
        if *d <= center_depth + 0.5 {
            if let Some(path) = quad_path(*pts) {
                fill_path(pixmap, &path, rgb_alpha(*col, 1.0), tx);
                stroke_path(pixmap, &path, outline, 0.85, tx);
            }
        }
    }
    if let Some(path) = &top_deck {
        fill_path(pixmap, path, rgb_alpha(Rgb::from_hex(0xEDF0F5), 1.0), tx);
        stroke_path(pixmap, path, outline, 0.9, tx);
    }

    // 内凹键槽底板
    if let Some(well) = quad_path([
        p.pt(x0 + 1.4, y0 + 1.8, Proj::deck_z(x0 + 1.4) + 0.05),
        p.pt(x0 + 1.4, y1 - 1.8, Proj::deck_z(x0 + 1.4) + 0.05),
        p.pt(x1 - 1.4, y1 - 1.8, Proj::deck_z(x1 - 1.4) + 0.05),
        p.pt(x1 - 1.4, y0 + 1.8, Proj::deck_z(x1 - 1.4) + 0.05),
    ]) {
        fill_path(pixmap, &well, rgb_alpha(Rgb::from_hex(0xCBD2DE), 1.0), tx);
    }

    // 4. 键帽（从远离镜头向靠近镜头按深度排序绘制）
    struct KeyDef {
        xa: f32,
        xb: f32,
        ya: f32,
        yb: f32,
        press: f32,
        is_space: bool,
    }

    let mut keys: Vec<KeyDef> = Vec::with_capacity(16);
    // 根据 taps 轮换左右侧最深按下的键位（纯视觉变化，与按键内容无关）
    let left_pick = (input.taps / 2) as usize % 6;
    let right_pick = (input.taps / 2 + 2) as usize % 6;

    // 后排（远侧）与中排（主行）：每排 6 颗键帽（左 3 + 右 3）
    let rows = [(40.5f32, 45.6f32, 0usize), (34.0, 39.1, 1)];
    for (xa, xb, row_idx) in rows {
        for col in 0..6usize {
            let step = (KB_HALF_W - 2.6) * 2.0 / 6.0;
            let ya = y1 - 2.6 - (col as f32 + 1.0) * step + 0.55;
            let yb = y1 - 2.6 - (col as f32) * step - 0.55;
            let is_left = col < 3;
            let idx = row_idx * 3 + if is_left { col } else { col - 3 };
            let press = if is_left {
                if idx == left_pick { lp } else { lp * 0.28 }
            } else if idx == right_pick {
                rp
            } else {
                rp * 0.28
            };
            keys.push(KeyDef { xa, xb, ya, yb, press, is_space: false });
        }
    }
    // 前排（近侧）：左修饰键 + 中间空格键 + 右修饰键
    keys.push(KeyDef { xa: 27.6, xb: 32.4, ya: 14.8, yb: 25.8, press: lp * 0.35, is_space: false });
    keys.push(KeyDef {
        xa: 27.6,
        xb: 32.4,
        ya: -13.6,
        yb: 13.6,
        press: lp.max(rp) * 0.38,
        is_space: true,
    });
    keys.push(KeyDef { xa: 27.6, xb: 32.4, ya: -25.8, yb: -14.8, press: rp * 0.35, is_space: false });

    // 画家算法：先画远键再画近键
    keys.sort_by(|a, b| {
        let da = p.depth((a.xa + a.xb) * 0.5, (a.ya + a.yb) * 0.5);
        let db = p.depth((b.xa + b.xb) * 0.5, (b.ya + b.yb) * 0.5);
        db.total_cmp(&da)
    });

    let key_base = Rgb::from_hex(0xFAFBFD);
    let key_side_col = Rgb::from_hex(0xD2D8E2);
    let space_base = Rgb::from_hex(0xF1F4F9);
    let key_line = Color::from_rgba(0.15, 0.18, 0.25, 0.28 * k).unwrap_or(Color::TRANSPARENT);

    for key in &keys {
        let press = key.press.clamp(0.0, 1.0);
        let dz = 1.65 - 1.15 * press;
        let za_b = Proj::deck_z(key.xa);
        let zb_b = Proj::deck_z(key.xb);
        let za_t = za_b + dz;
        let zb_t = zb_b + dz;

        // 键帽侧面厚度（靠近镜头侧）
        let side_c = lerp_rgb(key_side_col, input.accent, press * 0.35);
        let kb00 = p.pt(key.xa, key.ya, za_b);
        let kb01 = p.pt(key.xa, key.yb, za_b);
        let kb11 = p.pt(key.xb, key.yb, zb_b);
        let kb10 = p.pt(key.xb, key.ya, zb_b);

        let kt00 = p.pt(key.xa, key.ya, za_t);
        let kt01 = p.pt(key.xa, key.yb, za_t);
        let kt11 = p.pt(key.xb, key.yb, zb_t);
        let kt10 = p.pt(key.xb, key.ya, zb_t);

        let cx = (key.xa + key.xb) * 0.5;
        let cy = (key.ya + key.yb) * 0.5;
        let kd = p.depth(cx, cy);
        for (pts, d) in [
            ([kb00, kb01, kt01, kt00], p.depth(key.xa, cy)),
            ([kb11, kb10, kt10, kt11], p.depth(key.xb, cy)),
            ([kb01, kb11, kt11, kt01], p.depth(cx, key.yb)),
            ([kb10, kb00, kt00, kt10], p.depth(cx, key.ya)),
        ] {
            if d <= kd + 0.1 {
                if let Some(path) = quad_path(pts) {
                    fill_path(pixmap, &path, rgb_alpha(side_c, 1.0), tx);
                }
            }
        }

        // 键帽顶面（按下时混合柔和强调色）
        let top_c = lerp_rgb(
            if key.is_space { space_base } else { key_base },
            input.accent,
            press * 0.55,
        );
        if let Some(top) = quad_path([kt00, kt01, kt11, kt10]) {
            fill_path(pixmap, &top, rgb_alpha(top_c, 1.0), tx);
            stroke_path(pixmap, &top, key_line, 0.55, tx);
        }
    }
}

fn quad_path(pts: [(f32, f32); 4]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(pts[0].0, pts[0].1);
    pb.line_to(pts[1].0, pts[1].1);
    pb.line_to(pts[2].0, pts[2].1);
    pb.line_to(pts[3].0, pts[3].1);
    pb.close();
    pb.finish()
}

fn lerp_rgb(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| ((x as f32) * (1.0 - t) + (y as f32) * t).round().clamp(0.0, 255.0) as u8;
    Rgb::new(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b))
}
