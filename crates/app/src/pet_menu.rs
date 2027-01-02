//! 自绘宠物右键菜单：布局、避让定位、键盘/鼠标状态、过渡动画与矢量渲染。
//!
//! 菜单项和可用条件直接来自 [`crate::menu::Menu::items`]，不另写一套。
//! 不依赖操作系统 API，Linux 上也可以跑单元测试并生成各缩放比例截图。
use crate::menu::{self, Menu};
use cat_effects::FontSet;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

/// 配色与设置窗口（`studio/paint.rs`、`studio/pages.rs`）保持一致。
pub const INK: u32 = 0x362f2c;
pub const MUTED: u32 = 0x786b63;
pub const ACCENT: u32 = 0xd9512c;
pub const PALE: u32 = 0xffeee3;
pub const EDGE: u32 = 0xe9e1da;
pub const PAPER: u32 = 0xfcfaf6;
pub const WHITE: u32 = 0xffffff;
pub const DISABLED: u32 = 0xb6aca5;
pub const SWITCH_OFF: u32 = 0xc3b9b1;

/// 出现与消失过渡时长（秒）。
pub const ANIM_DURATION: f32 = 0.10;

/// 卡片四周为柔和阴影预留的透明边距（逻辑 dp）。
const SHADOW_LEFT: f32 = 14.0;
const SHADOW_RIGHT: f32 = 14.0;
const SHADOW_TOP: f32 = 10.0;
const SHADOW_BOTTOM: f32 = 18.0;

const CARD_PAD_X: f32 = 6.0;
const CARD_PAD_Y: f32 = 6.0;
const CARD_RADIUS: f32 = 14.0;
const MIN_CARD_W: f32 = 184.0;

const ROW_HEIGHT: f32 = 36.0;
const ROW_RADIUS: f32 = 9.0;
const ROW_GAP: f32 = 2.0;
const SEP_HEIGHT: f32 = 9.0;
const FONT_SIZE: f32 = 14.0;

const ICON_OFFSET_X: f32 = 24.0;
const LABEL_OFFSET_X: f32 = 42.0;
const SWITCH_W: f32 = 32.0;
const SWITCH_H: f32 = 18.0;
const SWITCH_KNOB_R: f32 = 6.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub const fn right(self) -> i32 {
        self.x + self.w
    }
    pub const fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    #[cfg(test)]
    pub fn intersects(self, other: Self) -> bool {
        self.x < other.right() && self.right() > other.x && self.y < other.bottom() && self.bottom() > other.y
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Margins {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Right,
    Left,
    Above,
    Below,
    Clamped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// 分层窗口左上角（物理像素，含阴影透明边距）。
    pub window_pos: (i32, i32),
    /// 可见卡片在屏幕上的矩形（物理像素，不含阴影）。
    pub card_rect: Rect,
    /// 相对宠物的弹出方向，也决定轻滑过渡方向。
    pub side: Side,
}

/// 根据脚底坐标和总缩放（角色大小 × DPI），估算宠物在屏幕上的避让范围。
pub fn pet_bounds(feet: (i32, i32), pet_scale: f64) -> Rect {
    let k = pet_scale.max(0.25);
    let half_w = (48.0 * k).round() as i32;
    let above = (92.0 * k).round() as i32;
    let below = (12.0 * k).round() as i32;
    Rect::new(feet.0 - half_w, feet.1 - above, half_w * 2, above + below)
}

/// 把卡片放在宠物旁边且尽量不挡住宠物；靠近屏幕边缘时自动换向并保持完整可见。
pub fn place_menu(
    card_size: (i32, i32),
    shadow: Margins,
    pet_rect: Rect,
    anchor: (i32, i32),
    work_area: Rect,
    dpi_scale: f32,
) -> Placement {
    let (card_w, card_h) = (card_size.0.max(1), card_size.1.max(1));
    let k = dpi_scale.max(0.5);
    let gap = (12.0 * k).round() as i32;
    let pad = (8.0 * k).round() as i32;

    let min_x = work_area.x + pad;
    let max_x = (work_area.right() - pad - card_w).max(work_area.x);
    let min_y = work_area.y + pad;
    let max_y = (work_area.bottom() - pad - card_h).max(work_area.y);

    let clamp_x = |x: i32| {
        if min_x <= max_x {
            x.clamp(min_x, max_x)
        } else {
            work_area.x + (work_area.w - card_w) / 2
        }
    };
    let clamp_y = |y: i32| {
        if min_y <= max_y {
            y.clamp(min_y, max_y)
        } else {
            work_area.y + (work_area.h - card_h) / 2
        }
    };

    let right_x = pet_rect.right() + gap;
    let left_x = pet_rect.x - gap - card_w;
    let can_right = right_x + card_w <= work_area.right() - pad;
    let can_left = left_x >= work_area.x + pad;

    // 垂直方向优先以宠物中点居中，保证视觉均衡且紧邻宠物。
    let pet_mid_y = pet_rect.y + pet_rect.h / 2;
    let preferred_y = clamp_y(pet_mid_y - card_h / 2);

    let (card_x, card_y, side) = if can_right {
        (right_x, preferred_y, Side::Right)
    } else if can_left {
        (left_x, preferred_y, Side::Left)
    } else {
        // 左右都放不下（极窄屏幕或超大宠物）：先尝试宠物上方或下方，再兜底夹在工作区内。
        let cx = clamp_x(anchor.0 - card_w / 2);
        let above_y = pet_rect.y - gap - card_h;
        let below_y = pet_rect.bottom() + gap;
        if above_y >= min_y {
            (cx, above_y, Side::Above)
        } else if below_y + card_h <= work_area.bottom() - pad {
            (cx, below_y, Side::Below)
        } else {
            (cx, clamp_y(anchor.1 - card_h / 2), Side::Clamped)
        }
    };

    let card_rect = Rect::new(card_x, card_y, card_w, card_h);
    let window_pos = (card_x - shadow.left, card_y - shadow.top);
    Placement { window_pos, card_rect, side }
}

/// 出现/消失过渡状态，用于驱动 `UpdateLayeredWindow` 的透明度与轻滑偏移。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub animated: bool,
    pub closing: bool,
    pub progress: f32,
}

impl Transition {
    pub fn open(animated: bool) -> Self {
        Self { animated, closing: false, progress: if animated { 0.0 } else { 1.0 } }
    }

    pub fn begin_close(&mut self) {
        if self.closing {
            return;
        }
        self.closing = true;
        if !self.animated {
            self.progress = 0.0;
        }
    }

    /// 推进 `dt` 秒，返回是否仍在动画中。
    pub fn advance(&mut self, dt: f32) -> bool {
        if !self.animated {
            self.progress = if self.closing { 0.0 } else { 1.0 };
            return false;
        }
        let step = (dt.max(0.0)) / ANIM_DURATION;
        if self.closing {
            self.progress = (self.progress - step).max(0.0);
            self.progress > 0.0
        } else {
            self.progress = (self.progress + step).min(1.0);
            self.progress < 1.0
        }
    }

    pub fn is_animating(&self) -> bool {
        if !self.animated {
            return false;
        }
        if self.closing {
            self.progress > 0.0
        } else {
            self.progress < 1.0
        }
    }

    pub fn finished_closing(&self) -> bool {
        self.closing && self.progress <= 0.0
    }

    /// 当前帧整体透明度（0..=255）和窗口偏移（物理像素）。
    pub fn frame(&self, side: Side, dpi_scale: f32) -> (u8, (i32, i32)) {
        let p = self.progress.clamp(0.0, 1.0);
        let eased = if self.closing {
            p * p
        } else {
            let inv = 1.0 - p;
            1.0 - inv * inv * inv
        };
        let alpha = (eased * 255.0).round().clamp(0.0, 255.0) as u8;
        let shift = ((1.0 - eased) * if self.closing { 4.0 } else { 6.0 } * dpi_scale).round() as i32;
        let offset = match side {
            Side::Right => (-shift, 0),
            Side::Left => (shift, 0),
            Side::Above => (0, shift),
            Side::Below => (0, -shift),
            Side::Clamped => (0, -shift / 2),
        };
        (alpha, offset)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemLayout {
    pub id: usize,
    pub label: &'static str,
    pub on: bool,
    pub active: bool,
    pub toggle: bool,
    /// 行在逻辑坐标中的矩形（相对窗口左上角）。
    pub row_dp: [f32; 4],
    /// 行在物理像素中的点击热区（相对窗口左上角）。
    pub hit: Rect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    None,
    Redraw,
    Trigger(usize),
    Dismiss,
}

pub struct PetMenu {
    items: Vec<ItemLayout>,
    separator_y: Option<f32>,
    scale: f32,
    card_dp: [f32; 4],
    card_px: Rect,
    shadow_px: Margins,
    window_size: (u32, u32),
    hovered: Option<usize>,
    pressed: Option<usize>,
    last_mouse: Option<(i32, i32)>,
    cursor_hint: Option<(i32, i32)>,
    font: FontSet,
    bold: FontSet,
}

impl PetMenu {
    pub fn new(menu: Menu, scale: f32) -> Result<Self, String> {
        let font = crate::fonts::ui_font(false)?;
        let bold = crate::fonts::ui_font(true)?;
        Self::with_fonts(menu, scale, font, bold)
    }

    pub fn with_fonts(menu: Menu, scale: f32, font: FontSet, bold: FontSet) -> Result<Self, String> {
        let scale = scale.clamp(0.5, 4.0);
        let raw = menu.items();

        // 按实际字形宽度动态确定卡片宽度，避免不同系统字体或高缩放下文字截断。
        let mut max_w = MIN_CARD_W;
        for &(id, label, _, _) in &raw {
            let text_w = bold.measure_text_width(label, FONT_SIZE).max(font.measure_text_width(label, FONT_SIZE));
            let needed = if menu::is_toggle(id) {
                LABEL_OFFSET_X + text_w + 18.0 + SWITCH_W + CARD_PAD_X + 10.0
            } else {
                LABEL_OFFSET_X + text_w + 22.0 + CARD_PAD_X
            };
            max_w = max_w.max(needed);
        }
        let card_w_dp = max_w.ceil();

        // 在“宠物操作（喂食/毛线球/换装）”和“模式/设置（跟随光标/设置）”之间加一条柔和分隔线。
        let sep_before = if menu.pet {
            raw.iter().position(|(id, ..)| *id == menu::FOLLOW).filter(|&idx| idx > 0)
        } else {
            raw.iter().position(|(id, ..)| *id == menu::EXIT).filter(|&idx| idx > 0)
        };

        let mut y = SHADOW_TOP + CARD_PAD_Y;
        let mut separator_y = None;
        let total = raw.len();
        let mut items = Vec::with_capacity(total);
        let row_w_dp = card_w_dp - CARD_PAD_X * 2.0;

        for (idx, (id, label, on, active)) in raw.into_iter().enumerate() {
            if sep_before == Some(idx) {
                separator_y = Some(y + SEP_HEIGHT * 0.5);
                y += SEP_HEIGHT;
            }
            let row_dp = [SHADOW_LEFT + CARD_PAD_X, y, row_w_dp, ROW_HEIGHT];
            let hit = Rect::new(
                (row_dp[0] * scale).floor() as i32,
                (row_dp[1] * scale).floor() as i32,
                (row_dp[2] * scale).ceil() as i32,
                (row_dp[3] * scale).ceil() as i32,
            );
            items.push(ItemLayout { id, label, on, active, toggle: menu::is_toggle(id), row_dp, hit });
            y += ROW_HEIGHT;
            if idx + 1 < total && sep_before != Some(idx + 1) {
                y += ROW_GAP;
            }
        }

        let card_h_dp = (y + CARD_PAD_Y) - SHADOW_TOP;
        let card_dp = [SHADOW_LEFT, SHADOW_TOP, card_w_dp, card_h_dp];
        let win_w = ((SHADOW_LEFT + card_w_dp + SHADOW_RIGHT) * scale).ceil() as u32;
        let win_h = ((SHADOW_TOP + card_h_dp + SHADOW_BOTTOM) * scale).ceil() as u32;

        let card_x_px = (SHADOW_LEFT * scale).round() as i32;
        let card_y_px = (SHADOW_TOP * scale).round() as i32;
        let card_w_px = (card_w_dp * scale).round() as i32;
        let card_h_px = (card_h_dp * scale).round() as i32;
        let card_px = Rect::new(card_x_px, card_y_px, card_w_px, card_h_px);
        let shadow_px = Margins {
            left: card_x_px,
            top: card_y_px,
            right: (win_w as i32 - card_px.right()).max(0),
            bottom: (win_h as i32 - card_px.bottom()).max(0),
        };

        Ok(Self {
            items,
            separator_y,
            scale,
            card_dp,
            card_px,
            shadow_px,
            window_size: (win_w, win_h),
            hovered: None,
            pressed: None,
            last_mouse: None,
            cursor_hint: None,
            font,
            bold,
        })
    }

    pub fn window_size(&self) -> (u32, u32) {
        self.window_size
    }

    pub fn card_size_px(&self) -> (i32, i32) {
        (self.card_px.w, self.card_px.h)
    }

    pub fn card_rect_local(&self) -> Rect {
        self.card_px
    }

    pub fn shadow_margins(&self) -> Margins {
        self.shadow_px
    }

    #[cfg(test)]
    pub fn items(&self) -> &[ItemLayout] {
        &self.items
    }

    #[cfg(test)]
    pub fn hovered(&self) -> Option<usize> {
        self.hovered
    }

    #[cfg(test)]
    pub fn set_hovered(&mut self, idx: Option<usize>) -> bool {
        let next = idx.filter(|&i| self.items.get(i).is_some_and(|item| item.active));
        if self.hovered != next {
            self.hovered = next;
            true
        } else {
            false
        }
    }

    /// 当系统指针完全不可见时，可在菜单内绘制一个清晰的小圆点提示当前鼠标位置。
    pub fn set_cursor_hint(&mut self, pos: Option<(i32, i32)>) -> bool {
        let next = pos.filter(|&(x, y)| self.card_px.contains(x, y));
        if self.cursor_hint != next {
            self.cursor_hint = next;
            true
        } else {
            false
        }
    }

    /// 返回 `(x, y)` 命中的行索引（不论是否可用）。
    pub fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        self.items.iter().position(|item| item.hit.contains(x, y))
    }

    /// `(x, y)` 是否命中一个可点击的启用项。
    pub fn is_over_active_item(&self, x: i32, y: i32) -> bool {
        self.row_at(x, y).is_some_and(|i| self.items[i].active)
    }

    pub fn on_mouse_move(&mut self, x: i32, y: i32) -> bool {
        if self.last_mouse == Some((x, y)) {
            return false;
        }
        self.last_mouse = Some((x, y));
        let hit = self.row_at(x, y).filter(|&i| self.items[i].active);
        if self.hovered != hit {
            self.hovered = hit;
            true
        } else {
            false
        }
    }

    pub fn on_mouse_leave(&mut self) -> bool {
        self.last_mouse = None;
        self.pressed = None;
        let changed = self.hovered.take().is_some() | self.cursor_hint.take().is_some();
        changed
    }

    pub fn on_mouse_down(&mut self, x: i32, y: i32) -> Event {
        if !self.card_px.contains(x, y) {
            self.pressed = None;
            return Event::Dismiss;
        }
        let hit = self.row_at(x, y).filter(|&i| self.items[i].active);
        self.pressed = hit;
        if self.hovered != hit {
            self.hovered = hit;
            Event::Redraw
        } else {
            Event::None
        }
    }

    pub fn on_mouse_up(&mut self, x: i32, y: i32) -> Event {
        let pressed = self.pressed.take();
        if !self.card_px.contains(x, y) {
            return Event::None;
        }
        let hit = self.row_at(x, y).filter(|&i| self.items[i].active);
        if let Some(i) = hit {
            if pressed.is_none() || pressed == Some(i) {
                return Event::Trigger(self.items[i].id);
            }
        }
        Event::None
    }

    pub fn move_focus(&mut self, step: i32) -> bool {
        let len = self.items.len();
        if len == 0 || !self.items.iter().any(|i| i.active) {
            return false;
        }
        let next = if step >= 0 {
            let start = self.hovered.map_or(0, |i| (i + 1) % len);
            (0..len).map(|o| (start + o) % len).find(|&i| self.items[i].active)
        } else {
            let start = self.hovered.map_or(len - 1, |i| (i + len - 1) % len);
            (0..len).map(|o| (start + len - o) % len).find(|&i| self.items[i].active)
        };
        if self.hovered != next {
            self.hovered = next;
            true
        } else {
            false
        }
    }

    pub fn focus_edge(&mut self, last: bool) -> bool {
        let next =
            if last { self.items.iter().rposition(|i| i.active) } else { self.items.iter().position(|i| i.active) };
        if self.hovered != next {
            self.hovered = next;
            true
        } else {
            false
        }
    }

    pub fn activate_focused(&self) -> Event {
        match self.hovered.and_then(|i| self.items.get(i)) {
            Some(item) if item.active => Event::Trigger(item.id),
            _ => Event::None,
        }
    }

    /// 渲染当前菜单到预乘 RGBA `Pixmap`。
    pub fn render(&self) -> Pixmap {
        let mut pixmap =
            Pixmap::new(self.window_size.0.max(1), self.window_size.1.max(1)).expect("menu pixmap size is valid");
        let ts = Transform::from_scale(self.scale, self.scale);

        // 1. 多层柔和暖色阴影（在浅色和深色桌面上都能自然托起卡片）
        let [cx, cy, cw, ch] = self.card_dp;
        const LAYERS: usize = 8;
        for step in (1..=LAYERS).rev() {
            let t = step as f32 / LAYERS as f32;
            let spread = t * 9.5;
            let dy = 1.8 + t * 2.4;
            let alpha = ((1.0 - t).powf(1.7) * 14.0).round().max(1.0) as u8;
            let path = rounded_rect(
                [cx - spread, cy - spread + dy, cw + spread * 2.0, ch + spread * 2.0],
                CARD_RADIUS + spread * 0.65,
            );
            pixmap.fill_path(&path, &rgba_paint(INK, alpha), FillRule::Winding, ts, None);
        }
        // 贴边接触阴影，保证浅色壁纸下轮廓依然利落
        let contact = rounded_rect([cx - 0.8, cy + 0.8, cw + 1.6, ch + 1.6], CARD_RADIUS + 0.8);
        pixmap.fill_path(&contact, &rgba_paint(INK, 18), FillRule::Winding, ts, None);

        // 2. 卡片主体与 1dp 柔和描边
        let card_path = rounded_rect([cx, cy, cw, ch], CARD_RADIUS);
        pixmap.fill_path(&card_path, &rgb_paint(PAPER), FillRule::Winding, ts, None);
        let border_path = rounded_rect([cx + 0.5, cy + 0.5, cw - 1.0, ch - 1.0], (CARD_RADIUS - 0.5).max(1.0));
        pixmap.stroke_path(&border_path, &rgb_paint(EDGE), &Stroke { width: 1.0, ..Default::default() }, ts, None);

        // 3. 分隔线
        if let Some(sep_y) = self.separator_y {
            let mut pb = PathBuilder::new();
            pb.move_to(cx + 12.0, sep_y);
            pb.line_to(cx + cw - 12.0, sep_y);
            if let Some(line) = pb.finish() {
                pixmap.stroke_path(&line, &rgb_paint(EDGE), &Stroke { width: 1.0, ..Default::default() }, ts, None);
            }
        }

        // 4. 每一项：悬停底色、小图标、文字、开关
        for (idx, item) in self.items.iter().enumerate() {
            let hovered = self.hovered == Some(idx) && item.active;
            let [rx, ry, rw, rh] = item.row_dp;
            let mid_y = ry + rh * 0.5;

            if hovered {
                let pill = rounded_rect([rx, ry, rw, rh], ROW_RADIUS);
                pixmap.fill_path(&pill, &rgb_paint(PALE), FillRule::Winding, ts, None);
            }

            let icon_color = if !item.active {
                DISABLED
            } else if hovered {
                ACCENT
            } else {
                MUTED
            };
            let text_color = if !item.active {
                DISABLED
            } else if hovered {
                ACCENT
            } else {
                INK
            };
            let row_bg = if hovered { PALE } else { PAPER };

            draw_icon(&mut pixmap, ts, item.id, cx + ICON_OFFSET_X, mid_y, icon_color, row_bg);

            let font = if hovered { &self.bold } else { &self.font };
            if let Some(t) = font.build_centered_text_path(item.label, FONT_SIZE) {
                let text_x = cx + LABEL_OFFSET_X + t.width * 0.5;
                let k = self.scale;
                pixmap.fill_path(
                    &t.path,
                    &rgb_paint(text_color),
                    FillRule::Winding,
                    Transform::from_row(k, 0.0, 0.0, -k, text_x * k, mid_y * k),
                    None,
                );
            }

            if item.toggle {
                let sx = cx + cw - CARD_PAD_X - 10.0 - SWITCH_W;
                let sy = mid_y - SWITCH_H * 0.5;
                let track_color = if !item.active {
                    EDGE
                } else if item.on {
                    ACCENT
                } else {
                    SWITCH_OFF
                };
                let track = rounded_rect([sx, sy, SWITCH_W, SWITCH_H], SWITCH_H * 0.5);
                pixmap.fill_path(&track, &rgb_paint(track_color), FillRule::Winding, ts, None);

                let knob_x = if item.on { sx + SWITCH_W - SWITCH_H * 0.5 } else { sx + SWITCH_H * 0.5 };
                if let Some(knob) = PathBuilder::from_circle(knob_x, mid_y, SWITCH_KNOB_R) {
                    pixmap.fill_path(&knob, &rgb_paint(WHITE), FillRule::Winding, ts, None);
                }
            }
        }

        // 5. 隐藏系统指针时的软件位置提示（普通情况下为 None，不画双指针）
        if let Some((mx, my)) = self.cursor_hint {
            let lx = mx as f32 / self.scale;
            let ly = my as f32 / self.scale;
            if let Some(shadow) = PathBuilder::from_circle(lx, ly + 0.8, 5.4) {
                pixmap.fill_path(&shadow, &rgba_paint(INK, 64), FillRule::Winding, ts, None);
            }
            if let Some(rim) = PathBuilder::from_circle(lx, ly, 4.8) {
                pixmap.fill_path(&rim, &rgb_paint(WHITE), FillRule::Winding, ts, None);
            }
            if let Some(core) = PathBuilder::from_circle(lx, ly, 3.0) {
                pixmap.fill_path(&core, &rgb_paint(ACCENT), FillRule::Winding, ts, None);
            }
        }

        pixmap
    }
}

pub(crate) fn rgb_paint(c: u32) -> Paint<'static> {
    rgba_paint(c, 255)
}

fn rgba_paint(c: u32, a: u8) -> Paint<'static> {
    let mut p = Paint { anti_alias: true, ..Default::default() };
    p.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a);
    p
}

pub(crate) fn rounded_rect([l, t, w, h]: [f32; 4], radius: f32) -> Path {
    let r = radius.min(w * 0.5).min(h * 0.5).max(0.0);
    let (right, bottom) = (l + w, t + h);
    let mut pb = PathBuilder::new();
    pb.move_to(l + r, t);
    pb.line_to(right - r, t);
    pb.quad_to(right, t, right, t + r);
    pb.line_to(right, bottom - r);
    pb.quad_to(right, bottom, right - r, bottom);
    pb.line_to(l + r, bottom);
    pb.quad_to(l, bottom, l, bottom - r);
    pb.line_to(l, t + r);
    pb.quad_to(l, t, l + r, t);
    pb.close();
    pb.finish().unwrap()
}

fn stroke_style(width: f32) -> Stroke {
    Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }
}

/// 自绘 16×16dp 菜单图标，线条风格与设置窗口顶部图标一致。
fn draw_icon(pixmap: &mut Pixmap, ts: Transform, id: usize, cx: f32, cy: f32, color: u32, bg: u32) {
    let p = rgb_paint(color);
    let stroke = stroke_style(1.65);

    match id {
        menu::FEED => {
            // 小鱼干：流线鱼身 + 三角鱼尾 + 眼睛小点
            let mut body = PathBuilder::new();
            body.move_to(cx - 6.8, cy);
            body.cubic_to(cx - 4.8, cy - 4.8, cx + 0.6, cy - 4.6, cx + 3.0, cy - 0.5);
            body.line_to(cx + 6.8, cy - 3.6);
            body.line_to(cx + 6.8, cy + 3.6);
            body.line_to(cx + 3.0, cy + 0.5);
            body.cubic_to(cx + 0.6, cy + 4.6, cx - 4.8, cy + 4.8, cx - 6.8, cy);
            body.close();
            if let Some(path) = body.finish() {
                pixmap.stroke_path(&path, &p, &stroke, ts, None);
            }
            if let Some(eye) = PathBuilder::from_circle(cx - 3.3, cy - 0.5, 1.05) {
                pixmap.fill_path(&eye, &p, FillRule::Winding, ts, None);
            }
        }
        menu::BALL => {
            // 毛线球：圆球 + 交叉缠绕纹理 + 小尾巴
            let (bx, by, r) = (cx - 0.6, cy - 0.4, 5.6);
            if let Some(circle) = PathBuilder::from_circle(bx, by, r) {
                pixmap.stroke_path(&circle, &p, &stroke, ts, None);
            }
            let thin = stroke_style(1.3);
            let mut strands = PathBuilder::new();
            strands.move_to(bx - 4.5, by - 2.0);
            strands.quad_to(bx, by - 3.6, bx + 4.8, by + 1.0);
            strands.move_to(bx - 4.6, by + 1.8);
            strands.quad_to(bx + 0.2, by - 0.6, bx + 3.6, by - 4.0);
            strands.move_to(bx - 1.5, by + 5.0);
            strands.quad_to(bx + 1.5, by + 2.2, bx + 4.1, by + 2.6);
            if let Some(path) = strands.finish() {
                pixmap.stroke_path(&path, &p, &thin, ts, None);
            }
            let mut tail = PathBuilder::new();
            tail.move_to(bx + 4.0, by + 4.1);
            tail.quad_to(cx + 5.6, cy + 5.6, cx + 7.2, cy + 4.2);
            if let Some(path) = tail.finish() {
                pixmap.stroke_path(&path, &p, &stroke_style(1.45), ts, None);
            }
        }
        menu::RANDOM => {
            // 小衣服（沿用设置窗口“换装”图标轮廓）+ 右上小星芒
            let sx_off = -0.6;
            let pts = [
                (cx + sx_off - 6.4, cy - 2.2),
                (cx + sx_off - 2.5, cy - 5.1),
                (cx + sx_off - 0.1, cy - 3.2),
                (cx + sx_off + 2.3, cy - 5.1),
                (cx + sx_off + 6.0, cy - 2.2),
                (cx + sx_off + 4.7, cy + 1.1),
                (cx + sx_off + 3.0, cy + 0.5),
                (cx + sx_off + 3.0, cy + 6.0),
                (cx + sx_off - 3.3, cy + 6.0),
                (cx + sx_off - 3.3, cy + 0.5),
                (cx + sx_off - 5.0, cy + 1.1),
                (cx + sx_off - 6.4, cy - 2.2),
            ];
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0].0, pts[0].1);
            for &(x, y) in &pts[1..] {
                pb.line_to(x, y);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &p, &stroke, ts, None);
            }
            // 右上小四角星，体现“随机”
            let (sx, sy) = (cx + 6.0, cy - 5.6);
            let mut star = PathBuilder::new();
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let r = if i % 2 == 0 { 2.5 } else { 0.85 };
                let (px, py) = (sx + r * a.cos(), sy + r * a.sin());
                if i == 0 {
                    star.move_to(px, py);
                } else {
                    star.line_to(px, py);
                }
            }
            star.close();
            if let Some(path) = star.finish() {
                pixmap.fill_path(&path, &p, FillRule::Winding, ts, None);
            }
        }
        menu::FOLLOW => {
            // 光标箭头（沿用设置窗口预览栏中的光标图标）
            let pts = [
                (cx - 4.4, cy - 6.2),
                (cx - 2.2, cy + 5.4),
                (cx + 0.6, cy + 1.8),
                (cx + 3.4, cy + 6.0),
                (cx + 5.4, cy + 4.7),
                (cx + 2.6, cy + 0.5),
                (cx + 6.4, cy - 0.8),
                (cx - 4.4, cy - 6.2),
            ];
            let mut pb = PathBuilder::new();
            pb.move_to(pts[0].0, pts[0].1);
            for &(x, y) in &pts[1..] {
                pb.line_to(x, y);
            }
            pb.close();
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &p, &stroke_style(1.55), ts, None);
            }
        }
        menu::STUDIO => {
            // 两条滑块调节图标（沿用设置窗口“设置”标签图标）
            let bg_paint = rgb_paint(bg);
            for &(dy, kx) in &[(-3.6_f32, -2.6_f32), (3.6_f32, 2.6_f32)] {
                let mut bar = PathBuilder::new();
                bar.move_to(cx - 6.5, cy + dy);
                bar.line_to(cx + 6.5, cy + dy);
                if let Some(path) = bar.finish() {
                    pixmap.stroke_path(&path, &p, &stroke, ts, None);
                }
                if let Some(outer) = PathBuilder::from_circle(cx + kx, cy + dy, 2.8) {
                    pixmap.fill_path(&outer, &p, FillRule::Winding, ts, None);
                }
                if let Some(inner) = PathBuilder::from_circle(cx + kx, cy + dy, 1.3) {
                    pixmap.fill_path(&inner, &bg_paint, FillRule::Winding, ts, None);
                }
            }
        }
        menu::ENABLE => {
            // 小肉垫（用于启用桌宠）
            for &(ox, oy, r) in
                &[(-4.2, -2.0, 1.6), (-1.5, -4.6, 1.6), (1.5, -4.6, 1.6), (4.2, -2.0, 1.6), (0.0, 2.0, 3.3)]
            {
                if let Some(c) = PathBuilder::from_circle(cx + ox, cy + oy, r) {
                    pixmap.fill_path(&c, &p, FillRule::Winding, ts, None);
                }
            }
        }
        menu::UPDATE => {
            let mut pb = PathBuilder::new();
            pb.move_to(cx, cy + 5.5);
            pb.line_to(cx, cy - 5.5);
            pb.move_to(cx - 4.0, cy - 1.5);
            pb.line_to(cx, cy - 5.5);
            pb.line_to(cx + 4.0, cy - 1.5);
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &p, &stroke, ts, None);
            }
        }
        _ => {
            // 退出图标
            let mut pb = PathBuilder::new();
            pb.move_to(cx - 4.5, cy - 4.5);
            pb.line_to(cx + 4.5, cy + 4.5);
            pb.move_to(cx + 4.5, cy - 4.5);
            pb.line_to(cx - 4.5, cy + 4.5);
            if let Some(path) = pb.finish() {
                pixmap.stroke_path(&path, &p, &stroke, ts, None);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::{Color, FilterQuality, PixmapPaint};

    fn sample_menu() -> Menu {
        Menu { pet: true, enabled: true, follow: false, ball: false, feeding: false, dress: true, ready: false }
    }

    fn build(menu: Menu, scale: f32) -> Option<PetMenu> {
        match PetMenu::new(menu, scale) {
            Ok(m) => Some(m),
            Err(e) if e.contains("字体") && std::env::var_os("STUDIO_SHOTS").is_none() => None,
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn items_match_shared_menu_definition() {
        let m = Menu { pet: true, enabled: true, follow: true, ball: true, feeding: true, dress: false, ready: false };
        let Some(ui) = build(m, 1.0) else { return };
        let expected = m.items();
        assert_eq!(ui.items().len(), expected.len());
        for (item, &(id, label, on, active)) in ui.items().iter().zip(&expected) {
            assert_eq!((item.id, item.label, item.on, item.active), (id, label, on, active));
            assert_eq!(item.toggle, menu::is_toggle(id));
        }
    }

    #[test]
    fn keyboard_navigation_skips_disabled_items_and_wraps() {
        // FEED (0) disabled, BALL (1) enabled, RANDOM (2) disabled, FOLLOW (3) enabled, STUDIO (4) enabled
        let m =
            Menu { pet: true, enabled: true, follow: false, ball: false, feeding: true, dress: false, ready: false };
        let Some(mut ui) = build(m, 1.0) else { return };
        assert_eq!(ui.hovered(), None);
        assert_eq!(ui.activate_focused(), Event::None);

        assert!(ui.move_focus(1));
        assert_eq!(ui.hovered(), Some(1)); // BALL
        assert_eq!(ui.activate_focused(), Event::Trigger(menu::BALL));

        assert!(ui.move_focus(1));
        assert_eq!(ui.hovered(), Some(3)); // skips disabled RANDOM -> FOLLOW

        assert!(ui.move_focus(1));
        assert_eq!(ui.hovered(), Some(4)); // STUDIO

        assert!(ui.move_focus(1));
        assert_eq!(ui.hovered(), Some(1)); // wraps past disabled FEED -> BALL

        assert!(ui.move_focus(-1));
        assert_eq!(ui.hovered(), Some(4)); // wraps backwards -> STUDIO

        assert!(ui.focus_edge(false));
        assert_eq!(ui.hovered(), Some(1));
        assert!(ui.focus_edge(true));
        assert_eq!(ui.hovered(), Some(4));
    }

    #[test]
    fn mouse_hover_click_and_outside_dismiss() {
        let m = Menu { pet: true, enabled: true, follow: false, ball: false, feeding: true, dress: true, ready: false };
        let Some(mut ui) = build(m, 1.5) else { return };

        // 悬停不可用项（第 0 项 FEED）不高亮，点击不触发也不关闭
        let feed = ui.items()[0].hit;
        assert!(!ui.on_mouse_move(feed.x + 10, feed.y + 10));
        assert_eq!(ui.hovered(), None);
        assert_eq!(ui.on_mouse_down(feed.x + 10, feed.y + 10), Event::None);
        assert_eq!(ui.on_mouse_up(feed.x + 10, feed.y + 10), Event::None);

        // 悬停并点击可用项（第 1 项 BALL）
        let ball = ui.items()[1].hit;
        assert!(ui.on_mouse_move(ball.x + 20, ball.y + 15));
        assert_eq!(ui.hovered(), Some(1));
        // 相同坐标不重复触发重绘
        assert!(!ui.on_mouse_move(ball.x + 20, ball.y + 15));
        assert_eq!(ui.on_mouse_down(ball.x + 20, ball.y + 15), Event::None);
        assert_eq!(ui.on_mouse_up(ball.x + 20, ball.y + 15), Event::Trigger(menu::BALL));

        // 点在阴影透明边距（卡片外）时关闭菜单
        assert_eq!(ui.on_mouse_down(1, 1), Event::Dismiss);
    }

    #[test]
    fn placement_avoids_pet_and_flips_near_screen_edges() {
        let shadow = Margins { left: 14, top: 10, right: 14, bottom: 18 };
        let work = Rect::new(0, 0, 1920, 1040);
        let card = (190, 206);

        // 屏幕中央：放在宠物右侧且不重叠
        let center_pet = pet_bounds((900, 520), 0.72);
        let p = place_menu(card, shadow, center_pet, (900, 500), work, 1.0);
        assert_eq!(p.side, Side::Right);
        assert!(!p.card_rect.intersects(center_pet));
        assert!(p.card_rect.x >= work.x && p.card_rect.right() <= work.right());
        assert!(p.card_rect.y >= work.y && p.card_rect.bottom() <= work.bottom());

        // 贴右边缘：自动翻转到宠物左侧且不重叠、不越界
        let right_pet = pet_bounds((1860, 520), 0.72);
        let p = place_menu(card, shadow, right_pet, (1860, 500), work, 1.0);
        assert_eq!(p.side, Side::Left);
        assert!(!p.card_rect.intersects(right_pet));
        assert!(p.card_rect.right() <= right_pet.x);
        assert!(p.card_rect.x >= work.x && p.card_rect.right() <= work.right());

        // 贴右下角（例如坐在任务栏上）：翻转到左侧并向上避开底边
        let br_pet = pet_bounds((1860, 1020), 0.72);
        let p = place_menu(card, shadow, br_pet, (1860, 990), work, 1.0);
        assert_eq!(p.side, Side::Left);
        assert!(!p.card_rect.intersects(br_pet));
        assert!(p.card_rect.bottom() <= work.bottom() - 8);
        assert!(p.card_rect.y >= work.y);

        // 贴左上角：放在右侧并向下避开顶边
        let tl_pet = pet_bounds((50, 90), 0.72);
        let p = place_menu(card, shadow, tl_pet, (50, 60), work, 1.0);
        assert_eq!(p.side, Side::Right);
        assert!(!p.card_rect.intersects(tl_pet));
        assert!(p.card_rect.y >= work.y + 8);

        // 多屏负坐标（副屏在主屏左侧，200% 缩放）
        let left_monitor = Rect::new(-3840, 0, 3840, 2080);
        let card2x = (380, 412);
        let shadow2x = Margins { left: 28, top: 20, right: 28, bottom: 36 };
        let near_seam = pet_bounds((-100, 1000), 1.44);
        let p = place_menu(card2x, shadow2x, near_seam, (-100, 960), left_monitor, 2.0);
        assert_eq!(p.side, Side::Left);
        assert!(!p.card_rect.intersects(near_seam));
        assert!(p.card_rect.x >= left_monitor.x && p.card_rect.right() <= left_monitor.right());
    }

    #[test]
    fn transition_respects_animation_preference() {
        let mut animated = Transition::open(true);
        assert!(animated.is_animating());
        assert_eq!(animated.frame(Side::Right, 1.0).0, 0);
        assert!(animated.advance(0.05));
        let mid_alpha = animated.frame(Side::Right, 1.0).0;
        assert!(mid_alpha > 150 && mid_alpha < 255);
        assert!(!animated.advance(0.06));
        assert_eq!(animated.frame(Side::Right, 1.0), (255, (0, 0)));

        animated.begin_close();
        assert!(animated.is_animating());
        assert!(animated.advance(0.05));
        assert!(!animated.advance(0.06));
        assert!(animated.finished_closing());
        assert_eq!(animated.frame(Side::Right, 1.0).0, 0);

        // 关闭系统动画时直接完整显示、直接结束
        let mut instant = Transition::open(false);
        assert!(!instant.is_animating());
        assert_eq!(instant.frame(Side::Right, 1.0), (255, (0, 0)));
        instant.begin_close();
        assert!(instant.finished_closing());
    }

    #[test]
    fn renders_cleanly_at_all_scales_without_truncation() {
        for scale in [1.0_f32, 1.5, 2.0] {
            let Some(mut ui) = build(sample_menu(), scale) else { return };
            // 文字留白检查：每项文本宽度加上左偏移必须严格小于卡片右边距
            for item in ui.items() {
                let text_w = ui.bold.measure_text_width(item.label, FONT_SIZE);
                let right_limit = if item.toggle {
                    ui.card_dp[2] - CARD_PAD_X - 10.0 - SWITCH_W - 10.0
                } else {
                    ui.card_dp[2] - CARD_PAD_X - 10.0
                };
                assert!(
                    LABEL_OFFSET_X + text_w <= right_limit,
                    "scale {scale}: '{}' overflows ({} > {})",
                    item.label,
                    LABEL_OFFSET_X + text_w,
                    right_limit
                );
            }
            let normal = ui.render();
            assert_eq!((normal.width(), normal.height()), ui.window_size());
            // 卡片四个角落之外的阴影最外角应透明，卡片中心应为不透明浅色
            assert_eq!(normal.pixel(0, 0).unwrap().alpha(), 0);
            let center = normal.pixel(normal.width() / 2, normal.height() / 2).unwrap();
            assert_eq!(center.alpha(), 255);

            // 悬停变化应实际改变渲染像素
            ui.set_hovered(Some(1));
            let hovered = ui.render();
            assert_ne!(normal.data(), hovered.data());
        }
    }

    /// 渲染辅助：把透明菜单叠放到模拟桌面背景上，方便肉眼审图（含圆角和柔和阴影）。
    fn composite_on_backdrop(menu: &Pixmap, pad: u32, bg: u32) -> Pixmap {
        let mut out = Pixmap::new(menu.width() + pad * 2, menu.height() + pad * 2).unwrap();
        out.fill(Color::from_rgba8((bg >> 16) as u8, (bg >> 8) as u8, bg as u8, 255));
        out.draw_pixmap(pad as i32, pad as i32, menu.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        out
    }

    /// 生成 100%、150%、200% 缩放的四态截图与贴边定位示意截图（设置 `STUDIO_SHOTS` 时运行）。
    #[test]
    fn screenshots() {
        let Some(dir) = std::env::var_os("STUDIO_SHOTS") else { return };
        let dir = std::path::PathBuf::from(dir).join("pet-menu");
        std::fs::create_dir_all(&dir).unwrap();

        let font = crate::fonts::ui_font(true).unwrap();
        let regular = crate::fonts::ui_font(false).unwrap();

        for pct in [100_u32, 150, 200] {
            let scale = pct as f32 / 100.0;
            let normal_m = sample_menu();
            let hover_m = sample_menu();
            let on_m = Menu { follow: true, ball: true, ..sample_menu() };
            let disabled_m = Menu { feeding: true, dress: false, ..sample_menu() };

            let states: [(&str, &str, Menu, Option<usize>); 4] = [
                ("normal", "普通", normal_m, None),
                ("hover", "悬停", hover_m, Some(1)),
                ("toggle-on", "开关打开", on_m, None),
                ("disabled", "不可用", disabled_m, None),
            ];

            let mut rendered = Vec::new();
            for (slug, title, m, hov) in states {
                let mut ui = PetMenu::with_fonts(m, scale, regular.clone(), font.clone()).unwrap();
                ui.set_hovered(hov);
                let px = ui.render();
                let shot = composite_on_backdrop(&px, (16.0 * scale).round() as u32, 0xeae5df);
                crate::studio::save_pixmap_png(&shot, dir.join(format!("pet-menu-{slug}-{pct}.png")));
                rendered.push((title, px));
            }

            // 四态并排总览图
            let cell_w = rendered[0].1.width();
            let cell_h = rendered[0].1.height();
            let gap = (18.0 * scale).round() as u32;
            let header = (40.0 * scale).round() as u32;
            let sheet_w = gap + (cell_w + gap) * 4;
            let sheet_h = header + cell_h + gap;
            let mut sheet = Pixmap::new(sheet_w, sheet_h).unwrap();
            sheet.fill(Color::from_rgba8(0xee, 0xe9, 0xe3, 255));
            for (i, (title, px)) in rendered.iter().enumerate() {
                let x = (gap + i as u32 * (cell_w + gap)) as i32;
                if let Some(t) = font.build_centered_text_path(&format!("{title} ({pct}%)"), 13.0) {
                    let cx = x as f32 + cell_w as f32 * 0.5;
                    let cy = header as f32 * 0.6;
                    sheet.fill_path(
                        &t.path,
                        &rgb_paint(MUTED),
                        FillRule::Winding,
                        Transform::from_row(scale, 0.0, 0.0, -scale, cx, cy),
                        None,
                    );
                }
                sheet.draw_pixmap(x, header as i32, px.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
            }
            crate::studio::save_pixmap_png(&sheet, dir.join(format!("pet-menu-states-{pct}.png")));
        }

        // 贴屏幕边缘定位示意（100% 和 200%）：使用真实 place_menu() 与真实宠物占位框
        for pct in [100_u32, 200] {
            let scale = pct as f32 / 100.0;
            let mut ui = PetMenu::with_fonts(sample_menu(), scale, regular.clone(), font.clone()).unwrap();
            ui.set_hovered(Some(0));
            let menu_px = ui.render();

            let work = Rect::new(0, 0, (620.0 * scale).round() as i32, (380.0 * scale).round() as i32);
            let cases: [(&str, (i32, i32)); 4] = [
                ("居中（右侧展开）", ((240.0 * scale).round() as i32, (215.0 * scale).round() as i32)),
                ("贴右边缘（自动翻到左侧）", ((560.0 * scale).round() as i32, (215.0 * scale).round() as i32)),
                ("贴右下角（左翻并避开底边）", ((560.0 * scale).round() as i32, (365.0 * scale).round() as i32)),
                ("贴左上角（右展开并避开顶边）", ((60.0 * scale).round() as i32, (105.0 * scale).round() as i32)),
            ];

            let pad = (18.0 * scale).round() as i32;
            let title_h = (32.0 * scale).round() as i32;
            let cell_w = work.w;
            let cell_h = work.h + title_h;
            let total_w = (pad * 3 + cell_w * 2) as u32;
            let total_h = (pad * 3 + cell_h * 2) as u32;
            let mut board = Pixmap::new(total_w, total_h).unwrap();
            board.fill(Color::from_rgba8(0xe7, 0xe1, 0xda, 255));

            let ts = Transform::from_scale(scale, scale);
            for (idx, (caption, feet)) in cases.iter().enumerate() {
                let col = (idx % 2) as i32;
                let row = (idx / 2) as i32;
                let ox = pad + col * (cell_w + pad);
                let oy = pad + row * (cell_h + pad);

                if let Some(t) = font.build_centered_text_path(&format!("{caption} ({pct}%)"), 13.0) {
                    board.fill_path(
                        &t.path,
                        &rgb_paint(INK),
                        FillRule::Winding,
                        Transform::from_row(
                            scale,
                            0.0,
                            0.0,
                            -scale,
                            ox as f32 + (t.width * 0.5 + 4.0) * scale,
                            oy as f32 + title_h as f32 * 0.5,
                        ),
                        None,
                    );
                }

                let screen_y = oy + title_h;
                // 模拟屏幕工作区背景（淡暖灰桌面 + 底部任务栏条）
                let scr = rounded_rect(
                    [ox as f32 / scale, screen_y as f32 / scale, work.w as f32 / scale, work.h as f32 / scale],
                    8.0,
                );
                board.fill_path(&scr, &rgb_paint(0xdde6ee), FillRule::Winding, ts, None);
                board.stroke_path(&scr, &rgb_paint(0xbfcad4), &stroke_style(1.2), ts, None);

                let pet_rect = pet_bounds(*feet, 0.72 * scale as f64);
                let placed = place_menu(ui.card_size_px(), ui.shadow_margins(), pet_rect, *feet, work, scale);
                assert!(!placed.card_rect.intersects(pet_rect), "{caption} 不应遮挡宠物");
                assert!(
                    placed.card_rect.x >= work.x
                        && placed.card_rect.right() <= work.right()
                        && placed.card_rect.y >= work.y
                        && placed.card_rect.bottom() <= work.bottom(),
                    "{caption} 超出工作区: {:?}",
                    placed.card_rect
                );

                // 绘制宠物位置示意（肉垫徽章 + 虚线避让区）
                let pr_dp = [
                    (ox + pet_rect.x) as f32 / scale,
                    (screen_y + pet_rect.y) as f32 / scale,
                    pet_rect.w as f32 / scale,
                    pet_rect.h as f32 / scale,
                ];
                let pet_box = rounded_rect(pr_dp, 12.0);
                board.fill_path(&pet_box, &rgba_paint(ACCENT, 30), FillRule::Winding, ts, None);
                board.stroke_path(&pet_box, &rgba_paint(ACCENT, 150), &stroke_style(1.2), ts, None);
                draw_icon(
                    &mut board,
                    ts,
                    menu::ENABLE,
                    pr_dp[0] + pr_dp[2] * 0.5,
                    pr_dp[1] + pr_dp[3] * 0.5,
                    ACCENT,
                    0xdde6ee,
                );

                // 叠放真实自绘菜单
                board.draw_pixmap(
                    ox + placed.window_pos.0,
                    screen_y + placed.window_pos.1,
                    menu_px.as_ref(),
                    &PixmapPaint { quality: FilterQuality::Nearest, ..Default::default() },
                    Transform::identity(),
                    None,
                );
            }
            crate::studio::save_pixmap_png(&board, dir.join(format!("pet-menu-edges-{pct}.png")));
        }
    }
}
