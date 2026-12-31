//! 可抛掷、滚动、反弹、抓起甩出与被鼠标推动的毛线球物理模拟及纯矢量绘制。
//!
//! 参数对齐上游 `brocketdesign/cat-cursor` (`f4417f81`) `windows/Overlay.cs` 中的 `Yarn` 类，
//! 并将摩擦滚动与抓取速度平滑改进为帧间隔无关（dt-invariant）实现，且不依赖隐式全局随机数。

use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

use crate::effects::{canvas_transform, pixmap_to_rgba, rgb_alpha, rotate_ccw};
use crate::types::{Rgb, RgbaImage};

/// 毛线球逻辑碰撞半径（对应上游 `const double R = 17`）。
pub const YARN_RADIUS: f64 = 17.0;
/// 毛线球逻辑点击命中半径（对应上游 macOS `hitTest < 20`）。
pub const YARN_HIT_RADIUS: f64 = 20.0;
/// 毛线球逻辑绘制画布边长（对应上游 `64 × 64`）。
pub const YARN_CANVAS_SIZE: f32 = 64.0;
/// 指数阻尼系数（对应上游 `exp(-1.5 * dt)`）。
pub const YARN_DAMPING: f64 = 1.5;
/// 边缘反弹能量保留系数（对应上游 `0.7`）。
pub const YARN_RESTITUTION: f64 = 0.7;
/// 甩出速度上限系数（实际像素上限为 `1600 * scale`）。
pub const YARN_MAX_THROW_SPEED: f64 = 1600.0;
/// 快速鼠标经过触发推动的最低速度（实际像素阈值为 `420 * scale`）。
pub const YARN_PUSH_MIN_SPEED: f64 = 420.0;
/// 快速鼠标推动速度上限（实际像素上限为 `700 * scale`）。
pub const YARN_PUSH_MAX_SPEED: f64 = 700.0;
/// 低于此速度（`3 * scale`）则完全停下。
pub const YARN_STOP_SPEED: f64 = 3.0;

/// 上游抓取平滑 `0.35` 在 60fps 下对应的连续时间率 `-ln(1 - 0.35) * 60`。
const GRAB_SMOOTH_RATE: f64 = 25.846_974_5;
/// 物理自由滚动最大子步长（秒），保证跨帧率碰撞反弹行为一致。
const MAX_SUBSTEP: f64 = 1.0 / 240.0;

/// 屏幕工作区（屏幕像素坐标，Y 轴向下）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkArea {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl WorkArea {
    pub const fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }
}

/// 毛线球单帧更新输入。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YarnInput {
    /// 鼠标在屏幕坐标系下的 X（像素，Y 向下）。
    pub cursor_x: f64,
    /// 鼠标在屏幕坐标系下的 Y（像素，Y 向下）。
    pub cursor_y: f64,
    /// 鼠标左键当前是否按住。
    pub held: bool,
    /// 本帧是否刚按下左键（若光标落在命中半径内会自动抓起毛线球）。
    pub just_pressed: bool,
    /// 帧间隔（秒）。
    pub dt: f64,
    /// 当前屏幕缩放比（如 1.0、1.5、2.0）。
    pub scale: f64,
    /// 当前所在屏幕的工作区矩形。
    pub work_area: WorkArea,
}

/// 毛线球配色（默认对应上游金色或红色毛线球）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YarnStyle {
    pub main_color: Rgb,
    pub dark_color: Rgb,
}

impl YarnStyle {
    /// 上游默认金黄色毛线球（`E5B437` / `B98A1E`）。
    pub const GOLD: Self = Self {
        main_color: Rgb::from_hex(0xE5B437),
        dark_color: Rgb::from_hex(0xB98A1E),
    };

    /// 上游红色毛线球主题（`C23A54` / `8E2239`）。
    pub const RED: Self = Self {
        main_color: Rgb::from_hex(0xC23A54),
        dark_color: Rgb::from_hex(0x8E2239),
    };

    pub const fn custom(main_color: Rgb, dark_color: Rgb) -> Self {
        Self {
            main_color,
            dark_color,
        }
    }
}

impl Default for YarnStyle {
    fn default() -> Self {
        Self::GOLD
    }
}

/// 毛线球物理状态机（不持有窗口，纯 CPU 可测）。
#[derive(Clone, Debug, PartialEq)]
pub struct Yarn {
    present: bool,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    spin: f64,
    grabbed: bool,
    last_cursor: Option<(f64, f64)>,
    scale: f64,
}

impl Default for Yarn {
    fn default() -> Self {
        Self::new()
    }
}

impl Yarn {
    pub const fn new() -> Self {
        Self {
            present: false,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            spin: 0.0,
            grabbed: false,
            last_cursor: None,
            scale: 1.0,
        }
    }

    /// 以显式初速度在 `(x, y)` 处抛出毛线球（确定性接口）。
    pub fn toss_with_velocity(&mut self, x: f64, y: f64, vx: f64, vy: f64, scale: f64) {
        let s = sanitize_scale(scale);
        self.present = true;
        self.x = x;
        self.y = y;
        self.vx = vx;
        self.vy = vy;
        self.grabbed = false;
        self.last_cursor = Some((x, y));
        self.scale = s;
    }

    /// 按上游初速度范围（`vx: ±[380..620]*scale`, `vy: [-300..300]*scale`）根据显式种子抛出毛线球。
    pub fn toss_seeded(&mut self, x: f64, y: f64, scale: f64, seed: u64) {
        let s = sanitize_scale(scale);
        let mut st = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let u1 = splitmix_unit(&mut st);
        let u2 = splitmix_unit(&mut st);
        let u3 = splitmix_unit(&mut st);
        let dir = if u2 < 0.5 { 1.0 } else { -1.0 };
        let vx = (380.0 + (620.0 - 380.0) * u1) * dir * s;
        let vy = (-300.0 + 600.0 * u3) * s;
        self.toss_with_velocity(x, y, vx, vy, s);
    }

    /// 收起毛线球。
    pub fn remove(&mut self) {
        self.present = false;
        self.grabbed = false;
        self.vx = 0.0;
        self.vy = 0.0;
    }

    /// 主动抓住毛线球（对应窗口收到鼠标左键按下事件）。
    pub fn grab(&mut self) {
        if self.present {
            self.grabbed = true;
            self.vx = 0.0;
            self.vy = 0.0;
        }
    }

    /// 被角色拨到，改为以 `(vx, vy)` 滚动。用户抓着时不受影响。
    pub fn hit(&mut self, vx: f64, vy: f64) {
        if self.present && !self.grabbed && vx.is_finite() && vy.is_finite() {
            self.vx = vx;
            self.vy = vy;
        }
    }

    /// 命中检测：点 `(px, py)` 是否位于毛线球可抓取范围内。
    pub fn hit_test(&self, px: f64, py: f64) -> bool {
        self.present && libm::hypot(px - self.x, py - self.y) < YARN_HIT_RADIUS * self.scale
    }

    pub const fn is_present(&self) -> bool {
        self.present
    }

    pub const fn is_grabbed(&self) -> bool {
        self.grabbed
    }

    pub fn is_moving(&self) -> bool {
        self.present
            && (self.grabbed || libm::hypot(self.vx, self.vy) > YARN_STOP_SPEED * self.scale)
    }

    pub const fn position(&self) -> (f64, f64) {
        (self.x, self.y)
    }

    pub const fn velocity(&self) -> (f64, f64) {
        (self.vx, self.vy)
    }

    pub const fn spin(&self) -> f64 {
        self.spin
    }

    /// 推进一帧毛线球物理模拟。
    pub fn step(&mut self, input: &YarnInput) {
        if !self.present {
            return;
        }
        if !input.dt.is_finite() || input.dt <= 0.0 {
            return;
        }

        let s = sanitize_scale(input.scale);
        self.scale = s;
        let r = YARN_RADIUS * s;
        let dt = input.dt;

        let (prev_cx, prev_cy) = self.last_cursor.unwrap_or((input.cursor_x, input.cursor_y));
        let px = (input.cursor_x - prev_cx) / dt;
        let py = (input.cursor_y - prev_cy) / dt;
        self.last_cursor = Some((input.cursor_x, input.cursor_y));

        // 若本帧刚按下且命中球体，进入抓住状态
        if !self.grabbed
            && input.just_pressed
            && input.held
            && libm::hypot(input.cursor_x - self.x, input.cursor_y - self.y) < YARN_HIT_RADIUS * s
        {
            self.grabbed = true;
            self.vx = 0.0;
            self.vy = 0.0;
        }

        if self.grabbed {
            if input.held {
                // 连续时间等效平滑：60fps 时严格等于上游 0.35，其他帧率保持一致时间常数
                let blend = 1.0 - libm::exp(-GRAB_SMOOTH_RATE * dt);
                self.vx += (px - self.vx) * blend;
                self.vy += (py - self.vy) * blend;

                let (nx, ny) =
                    clamp_to_work_area(input.cursor_x, input.cursor_y, r, input.work_area);
                self.spin += (nx - self.x) / r;
                self.x = nx;
                self.y = ny;
            } else {
                // 松手甩出，并限制最大速度
                self.grabbed = false;
                let speed = libm::hypot(self.vx, self.vy);
                let top = YARN_MAX_THROW_SPEED * s;
                if speed > top {
                    let k = top / speed;
                    self.vx *= k;
                    self.vy *= k;
                }
                self.step_free_motion(dt, prev_cx, prev_cy, input, r, s, px, py, false);
            }
        } else {
            self.step_free_motion(dt, prev_cx, prev_cy, input, r, s, px, py, true);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn step_free_motion(
        &mut self,
        dt: f64,
        prev_cx: f64,
        prev_cy: f64,
        input: &YarnInput,
        r: f64,
        s: f64,
        px: f64,
        py: f64,
        allow_push: bool,
    ) {
        let steps = libm::ceil(dt / MAX_SUBSTEP).max(1.0) as usize;
        let sub_dt = dt / (steps as f64);
        let cursor_speed = libm::hypot(px, py);
        let mut pushed = false;

        for step_idx in 0..steps {
            // 按子步插值鼠标位置，避免低帧率时快速划过发生穿透，同时每帧最多推动一次
            if allow_push && !pushed && !input.held && cursor_speed > YARN_PUSH_MIN_SPEED * s {
                let frac = (step_idx as f64 + 1.0) / (steps as f64);
                let cx = prev_cx + (input.cursor_x - prev_cx) * frac;
                let cy = prev_cy + (input.cursor_y - prev_cy) * frac;
                let ox = self.x - cx;
                let oy = self.y - cy;
                let d = libm::hypot(ox, oy);
                if d < r + 4.0 * s {
                    let n = d.max(1.0);
                    let push = (YARN_PUSH_MAX_SPEED * s).min(cursor_speed * 0.45);
                    self.vx = ox / n * push * 0.4 + px / cursor_speed * push;
                    self.vy = oy / n * push * 0.4 + py / cursor_speed * push;
                    pushed = true;
                }
            }

            // 指数阻尼解析积分：x(t) = x0 + v0 * (1 - exp(-k*dt)) / k，跨步长零离散漂移
            let decay = libm::exp(-YARN_DAMPING * sub_dt);
            let integral = (1.0 - decay) / YARN_DAMPING;
            let dx = self.vx * integral;
            let dy = self.vy * integral;
            self.x += dx;
            self.y += dy;
            self.spin += dx / r;
            self.vx *= decay;
            self.vy *= decay;

            // 工作区四边碰撞反弹
            let b = input.work_area;
            if b.left + r <= b.right - r {
                if self.x < b.left + r {
                    self.x = b.left + r;
                    self.vx = self.vx.abs() * YARN_RESTITUTION;
                } else if self.x > b.right - r {
                    self.x = b.right - r;
                    self.vx = -self.vx.abs() * YARN_RESTITUTION;
                }
            } else {
                self.x = (b.left + b.right) * 0.5;
                self.vx = 0.0;
            }

            if b.top + r <= b.bottom - r {
                if self.y < b.top + r {
                    self.y = b.top + r;
                    self.vy = self.vy.abs() * YARN_RESTITUTION;
                } else if self.y > b.bottom - r {
                    self.y = b.bottom - r;
                    self.vy = -self.vy.abs() * YARN_RESTITUTION;
                }
            } else {
                self.y = (b.top + b.bottom) * 0.5;
                self.vy = 0.0;
            }
        }

        if libm::hypot(self.vx, self.vy) < YARN_STOP_SPEED * s {
            self.vx = 0.0;
            self.vy = 0.0;
        }
    }

    /// 渲染当前毛线球图像（透明背景预乘 RGBA，尺寸为 `round(64 * scale)` 正方形）。
    pub fn render(&self, scale: f32, style: YarnStyle) -> RgbaImage {
        render_yarn(self.spin as f32, scale, style)
    }
}

/// 根据给定旋转角与缩放比绘制毛线球（逻辑画布 64 × 64，Y 轴向上）。
pub fn render_yarn(spin: f32, scale: f32, style: YarnStyle) -> RgbaImage {
    let s = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let n = (YARN_CANVAS_SIZE * s).round().max(1.0) as u32;
    let mut pixmap = match Pixmap::new(n, n) {
        Some(p) => p,
        None => return RgbaImage::transparent(n, n),
    };

    let base_tx = canvas_transform(n, s, 0.0, 0.0);
    const R: f32 = 16.0;

    // 1. 地面影子椭圆 (20, 11, 34, 11)
    if let Some(rect) = Rect::from_xywh(20.0, 11.0, 34.0, 11.0) {
        if let Some(path) = PathBuilder::from_oval(rect) {
            let mut paint = Paint::default();
            paint.set_color(Color::from_rgba8(0, 0, 0, 36));
            paint.anti_alias = true;
            pixmap.fill_path(&path, &paint, FillRule::Winding, base_tx, None);
        }
    }

    // 2. 拖尾毛线路径（上游末端为 x=61，配 4.6 宽白边圆帽会擦到 64 画布右边缘，微收至 x=60 避免裁切）
    let mut tail_pb = PathBuilder::new();
    tail_pb.move_to(38.0, 18.0);
    tail_pb.cubic_to(48.0, 8.0, 52.0, 22.0, 60.0, 15.0);
    let tail_path = tail_pb.finish();

    let round_stroke = |width: f32| Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };

    // 白色光晕：先画拖尾白边，再画球体白底
    let mut white_paint = Paint::default();
    white_paint.set_color(Color::WHITE);
    white_paint.anti_alias = true;

    if let Some(ref tail) = tail_path {
        pixmap.stroke_path(tail, &white_paint, &round_stroke(4.6), base_tx, None);
    }
    if let Some(halo_rect) =
        Rect::from_xywh(32.0 - R - 1.8, 32.0 - R - 1.8, 2.0 * R + 3.6, 2.0 * R + 3.6)
    {
        if let Some(halo_circle) = PathBuilder::from_oval(halo_rect) {
            pixmap.fill_path(&halo_circle, &white_paint, FillRule::Winding, base_tx, None);
        }
    }

    // 彩色拖尾毛线 + 球体主体填充
    let mut main_paint = Paint::default();
    main_paint.set_color(rgb_alpha(style.main_color, 1.0));
    main_paint.anti_alias = true;

    if let Some(ref tail) = tail_path {
        pixmap.stroke_path(tail, &main_paint, &round_stroke(2.0), base_tx, None);
    }
    if let Some(body_rect) = Rect::from_xywh(32.0 - R, 32.0 - R, 2.0 * R, 2.0 * R) {
        if let Some(body_circle) = PathBuilder::from_oval(body_rect) {
            pixmap.fill_path(&body_circle, &main_paint, FillRule::Winding, base_tx, None);
        }
    }

    // 3. 球体内裁剪蒙版 + 3 组旋转暗色缠绕线
    let mut clip_mask = Mask::new(n, n);
    if let Some(ref mut mask) = clip_mask {
        if let Some(clip_rect) =
            Rect::from_xywh(32.0 - R + 0.4, 32.0 - R + 0.4, 2.0 * R - 0.8, 2.0 * R - 0.8)
        {
            if let Some(clip_path) = PathBuilder::from_oval(clip_rect) {
                mask.fill_path(&clip_path, FillRule::Winding, true, base_tx);
            }
        }
    }

    let mut dark_paint = Paint::default();
    dark_paint.set_color(rgb_alpha(style.dark_color, 1.0));
    dark_paint.anti_alias = true;
    let dark_stroke = round_stroke(1.1);

    for &(turn, lines) in &[(0.5f32, 5usize), (-1.0, 4), (2.2, 4)] {
        let tx = base_tx
            .pre_concat(Transform::from_translate(32.0, 32.0))
            .pre_concat(rotate_ccw(turn - spin));
        for i in 0..lines {
            let q = 3.0 + (i as f32) * 3.2;
            let mut pb = PathBuilder::new();
            pb.move_to(-R, q - 5.0);
            pb.cubic_to(-R / 3.0, q + 3.0, R * 0.23, q + 3.7, R * 0.7, q - 3.0);
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &dark_paint, &dark_stroke, tx, clip_mask.as_ref());
            }
        }
    }

    pixmap_to_rgba(pixmap)
}

fn sanitize_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

fn clamp_to_work_area(x: f64, y: f64, r: f64, b: WorkArea) -> (f64, f64) {
    let cx = if b.left + r <= b.right - r {
        x.clamp(b.left + r, b.right - r)
    } else {
        (b.left + b.right) * 0.5
    };
    let cy = if b.top + r <= b.bottom - r {
        y.clamp(b.top + r, b.bottom - r)
    } else {
        (b.top + b.bottom) * 0.5
    };
    (cx, cy)
}

/// 确定性 SplitMix64，返回 `[0.0, 1.0)` 浮点数。
fn splitmix_unit(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // 取高 53 位转为 [0, 1)
    ((z >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
}
