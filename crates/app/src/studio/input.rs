//! 设置窗口共用的文本/数值/颜色输入控件。
//!
//! 滑动条和步进器共用同一个数值输入框，新增滑动条只要登记到 [`NUMERIC_SPECS`] 并使用
//! [`slider_row`] 即可自动获得点击输入、单位解析、边界夹紧、Esc 取消和 Tab 跳转。
use super::{paint::*, Action, Field};
use cat_settings::Settings;

/// 错误提示色与底色，与现有暖红主题保持协调且醒目。
pub const ERROR: u32 = 0xc9352b;
pub const ERROR_BG: u32 = 0xfff1ef;
pub const SELECT_BG: u32 = 0xffd9c6;
pub const OK_GREEN: u32 = 0x488b70;

/// 平台无关的键盘控制键，由窗口消息转换而来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Escape,
    Tab { shift: bool },
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    SelectAll,
}

/// 共用的单行文本输入状态，支持全选、光标移动、复制、粘贴与剪切。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextInput {
    pub text: String,
    /// 光标所在字符序号（按 `char` 计，范围为 `0..=len`）。
    pub caret: usize,
    /// 整个内容是否处于选中状态（例如刚点开编辑或按 Ctrl+A）。
    pub selected_all: bool,
    pub max_chars: usize,
}

impl TextInput {
    pub fn new(initial: String, max_chars: usize, select_all: bool) -> Self {
        let text: String = initial.chars().take(max_chars).collect();
        let caret = text.chars().count();
        let selected_all = select_all && !text.is_empty();
        Self { text, caret, selected_all, max_chars }
    }

    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    fn byte_index(&self, char_pos: usize) -> usize {
        self.text.char_indices().nth(char_pos).map_or(self.text.len(), |(i, _)| i)
    }

    pub fn select_all(&mut self) {
        self.caret = self.char_len();
        self.selected_all = !self.text.is_empty();
    }

    pub fn clear_selection(&mut self) {
        self.selected_all = false;
    }

    pub fn insert_char(&mut self, ch: char) -> bool {
        if ch.is_control() {
            return false;
        }
        if self.selected_all {
            self.text.clear();
            self.caret = 0;
            self.selected_all = false;
        }
        if self.char_len() >= self.max_chars {
            return false;
        }
        let idx = self.byte_index(self.caret);
        self.text.insert(idx, ch);
        self.caret += 1;
        true
    }

    pub fn paste(&mut self, raw: &str) -> bool {
        let clean: String = raw.chars().filter(|c| !c.is_control()).collect();
        if clean.is_empty() {
            return false;
        }
        if self.selected_all {
            self.text.clear();
            self.caret = 0;
            self.selected_all = false;
        }
        let room = self.max_chars.saturating_sub(self.char_len());
        if room == 0 {
            return false;
        }
        let insert: String = clean.chars().take(room).collect();
        let added = insert.chars().count();
        if added == 0 {
            return false;
        }
        let idx = self.byte_index(self.caret);
        self.text.insert_str(idx, &insert);
        self.caret += added;
        true
    }

    pub fn backspace(&mut self) -> bool {
        if self.selected_all {
            self.text.clear();
            self.caret = 0;
            self.selected_all = false;
            return true;
        }
        if self.caret == 0 {
            return false;
        }
        let end = self.byte_index(self.caret);
        let start = self.byte_index(self.caret - 1);
        self.text.drain(start..end);
        self.caret -= 1;
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.selected_all {
            self.text.clear();
            self.caret = 0;
            self.selected_all = false;
            return true;
        }
        if self.caret >= self.char_len() {
            return false;
        }
        let start = self.byte_index(self.caret);
        let end = self.byte_index(self.caret + 1);
        self.text.drain(start..end);
        true
    }

    pub fn move_left(&mut self) {
        if self.selected_all {
            self.caret = 0;
            self.selected_all = false;
        } else {
            self.caret = self.caret.saturating_sub(1);
        }
    }

    pub fn move_right(&mut self) {
        if self.selected_all {
            self.caret = self.char_len();
            self.selected_all = false;
        } else {
            self.caret = (self.caret + 1).min(self.char_len());
        }
    }

    pub fn move_home(&mut self) {
        self.caret = 0;
        self.selected_all = false;
    }

    pub fn move_end(&mut self) {
        self.caret = self.char_len();
        self.selected_all = false;
    }

    pub fn copy(&self) -> String {
        self.text.clone()
    }

    pub fn cut(&mut self) -> Option<String> {
        if self.text.is_empty() {
            return None;
        }
        let taken = std::mem::take(&mut self.text);
        self.caret = 0;
        self.selected_all = false;
        Some(taken)
    }

    /// 画出输入框：边框、选中高亮、文本和光标；文字过长时自动缩小字号，绝不截断溢出。
    pub fn paint(
        &self,
        p: &mut Canvas,
        r: Rect,
        focused: bool,
        invalid: bool,
        placeholder: &str,
        font_size: i32,
        bold: bool,
        centered: bool,
    ) {
        let radius = 10;
        let (border_w, border_col, bg_col) = if invalid {
            (2, ERROR, ERROR_BG)
        } else if focused {
            (2, RED, WHITE)
        } else {
            (1, EDGE, WHITE)
        };
        p.rect(r.x, r.y, r.w, r.h, radius, border_col);
        p.rect(
            r.x + border_w,
            r.y + border_w,
            r.w - border_w * 2,
            r.h - border_w * 2,
            (radius - border_w).max(0),
            bg_col,
        );

        let pad = 8;
        let inner_w = (r.w - pad * 2).max(12) as f32;
        let empty = self.text.is_empty();
        let shown = if empty { placeholder } else { self.text.as_str() };
        let measured = measure_with_spaces(p, shown, font_size, bold);
        let size = if measured > inner_w {
            ((font_size as f32 * inner_w / measured).floor() as i32).clamp(10, font_size)
        } else {
            font_size
        };
        let wide = measure_with_spaces(p, shown, size, bold);
        let cy = r.y + r.h / 2;
        let left_x = if centered { r.x as f32 + (r.w as f32 - wide) * 0.5 } else { (r.x + pad) as f32 };
        let left_x = left_x.max((r.x + pad) as f32);

        if focused && self.selected_all && !empty {
            let sel_x = (left_x - 3.).round().max((r.x + 4) as f32) as i32;
            let sel_w = (wide.ceil() as i32 + 6).min(r.x + r.w - 4 - sel_x);
            let sel_h = (r.h - 10).max(16);
            p.rect(sel_x, cy - sel_h / 2, sel_w.max(2), sel_h, 4, SELECT_BG);
        }

        if !shown.is_empty() {
            let text_col = if empty { MUTED } else { INK };
            let draw_x = if centered { -(r.x + r.w / 2) } else { left_x.round() as i32 };
            p.text(draw_x, cy, shown, size, text_col, bold);
        }

        if focused && !self.selected_all {
            let caret_offset = if empty {
                0.0
            } else {
                let prefix: String = self.text.chars().take(self.caret).collect();
                measure_with_spaces(p, &prefix, size, bold)
            };
            let caret_x = if empty && centered {
                r.x + r.w / 2
            } else {
                (left_x + caret_offset + 1.).round() as i32
            };
            let caret_x = caret_x.clamp(r.x + 5, r.x + r.w - 6);
            let caret_h = (r.h - 12).max(14);
            p.rect(caret_x, cy - caret_h / 2, 2, caret_h, 0, if invalid { ERROR } else { RED });
        }
    }
}

/// 估算包含末尾空格的文字宽度，让输入 `3 ` 时光标可见地前进。
fn measure_with_spaces(p: &Canvas, text: &str, font_size: i32, bold: bool) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let trimmed = text.trim_end_matches([' ', '\u{3000}']);
    let trailing = text.chars().count() - trimmed.chars().count();
    let base = if trimmed.is_empty() { 0.0 } else { p.measure(trimmed, font_size, bold) };
    base + trailing as f32 * font_size as f32 * 0.32
}

/// 解析十六进制颜色：支持 `#RRGGBB`、`RRGGBB`、`#RGB`、`RGB`，不分大小写，忽略首尾空白。
pub fn parse_hex_color(raw: &str) -> Option<u32> {
    let s = raw.trim();
    let s = s.strip_prefix('#').or_else(|| s.strip_prefix('＃')).unwrap_or(s);
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match s.len() {
        6 => u32::from_str_radix(s, 16).ok(),
        3 => {
            let v = u32::from_str_radix(s, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            Some((r * 0x11) << 16 | (g * 0x11) << 8 | (b * 0x11))
        }
        _ => None,
    }
}

/// 取色弹窗里的十六进制颜色输入状态。
#[derive(Clone, Debug)]
pub struct ColorEdit {
    pub input: TextInput,
    pub focused: bool,
    pub invalid: bool,
    pub copied: bool,
}

impl ColorEdit {
    pub fn new(color: u32) -> Self {
        Self {
            input: TextInput::new(format!("#{color:06X}"), 12, true),
            focused: true,
            invalid: false,
            copied: false,
        }
    }

    pub fn sync_from_color(&mut self, color: u32) {
        self.input = TextInput::new(format!("#{color:06X}"), 12, false);
        self.invalid = false;
        self.copied = false;
    }
}

/// 数值控件规格：统一定义显示范围、步进、单位、读取、写回与解析。
#[derive(Clone, Copy, Debug)]
pub struct NumericSpec {
    pub field: Field,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub suffix: &'static str,
    pub units: &'static [&'static str],
}

pub const NUMERIC_SPECS: &[NumericSpec] = &[
    NumericSpec { field: Field::Size, min: 36., max: 150., step: 1., suffix: "", units: &["px"] },
    NumericSpec { field: Field::Opacity, min: 30., max: 100., step: 1., suffix: "%", units: &["%", "％"] },
    NumericSpec { field: Field::OutlineWidth, min: 0., max: 200., step: 1., suffix: "%", units: &["%", "％"] },
    NumericSpec { field: Field::Speed, min: 1., max: 120., step: 1., suffix: "", units: &[] },
    NumericSpec { field: Field::TrackTime, min: 2., max: 30., step: 1., suffix: " 秒", units: &["秒", "sec", "s"] },
    NumericSpec { field: Field::SleepWait, min: 0., max: 5., step: 0.5, suffix: " 秒", units: &["秒", "sec", "s"] },
    NumericSpec { field: Field::FallWait, min: 0., max: 5., step: 0.5, suffix: " 秒", units: &["秒", "sec", "s"] },
    NumericSpec { field: Field::Volume, min: 5., max: 100., step: 1., suffix: "%", units: &["%", "％"] },
];

pub fn numeric_spec(field: Field) -> Option<&'static NumericSpec> {
    NUMERIC_SPECS.iter().find(|s| s.field == field)
}

impl NumericSpec {
    /// 读取用户界面上显示的数值（脚印保留时间按地面样式默认值兜底）。
    pub fn read(&self, s: &Settings) -> f64 {
        self.read_with(s, cat_core::FootprintLibrary::builtin())
    }

    pub fn read_with(&self, s: &Settings, footprints: &cat_core::FootprintLibrary) -> f64 {
        match self.field {
            Field::Size => s.size,
            Field::Opacity => (s.opacity * 100.).round(),
            Field::OutlineWidth => (s.outline_width * 100.).round(),
            Field::Speed => s.follow_speed,
            Field::TrackTime => match &s.track {
                cat_settings::Track::Off => self.min,
                other => footprints
                    .surface(other.as_str())
                    .map_or(self.min, |surf| f64::from(s.track_seconds_for(&surf.id, surf.default_seconds))),
            },
            Field::SleepWait => s.sleep_wait,
            Field::FallWait => s.fall_wait,
            Field::Volume => (s.sound_volume * 100.).round(),
            _ => self.min,
        }
    }

    /// 夹紧到允许范围、按步进对齐后写入设置。
    pub fn write(&self, s: &mut Settings, display_value: f64) {
        let v = self.snap(display_value);
        match self.field {
            Field::Size => s.size = v,
            Field::Opacity => s.opacity = v / 100.,
            Field::OutlineWidth => s.outline_width = v / 100.,
            Field::Speed => s.follow_speed = v,
            Field::TrackTime => s.set_track_seconds(v.round() as u8),
            Field::SleepWait => s.sleep_wait = v,
            Field::FallWait => s.fall_wait = v,
            Field::Volume => s.sound_volume = v / 100.,
            _ => (),
        }
    }

    pub fn snap(&self, display_value: f64) -> f64 {
        let clamped = display_value.clamp(self.min, self.max);
        let steps = ((clamped - self.min) / self.step).round();
        let snapped = (self.min + steps * self.step).clamp(self.min, self.max);
        // 避免浮点尾数，如 2.5000000000000004
        (snapped * 1000.).round() / 1000.
    }

    pub fn fraction(&self, s: &Settings) -> f64 {
        self.fraction_with(s, cat_core::FootprintLibrary::builtin())
    }

    pub fn fraction_with(&self, s: &Settings, footprints: &cat_core::FootprintLibrary) -> f64 {
        ((self.read_with(s, footprints) - self.min) / (self.max - self.min)).clamp(0., 1.)
    }

    pub fn from_fraction(&self, u: f64) -> f64 {
        self.snap(self.min + (self.max - self.min) * u.clamp(0., 1.))
    }

    pub fn format(&self, display_value: f64) -> String {
        let v = self.snap(display_value);
        if self.step >= 1. || (v - v.round()).abs() < 1e-6 {
            format!("{:.0}{}", v.round(), self.suffix)
        } else {
            format!("{v:.1}{}", self.suffix)
        }
    }

    /// 解析用户输入（允许带单位、空格与全角数字）。无效时返回 `None`，超出范围时取最近允许值。
    pub fn parse(&self, raw: &str) -> Option<f64> {
        let normalized: String = raw
            .chars()
            .map(|c| match c {
                '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
                '．' => '.',
                '－' | '−' => '-',
                '＋' => '+',
                '％' => '%',
                '\u{3000}' => ' ',
                _ => c,
            })
            .collect();
        let mut s = normalized.trim();
        if s.is_empty() {
            return None;
        }
        let lower = s.to_ascii_lowercase();
        for unit in self.units {
            let unit_lower = unit.to_ascii_lowercase();
            if lower.ends_with(&unit_lower) {
                let keep = s.len() - unit.len();
                if s.is_char_boundary(keep) {
                    s = s[..keep].trim_end();
                }
                break;
            }
        }
        if s.is_empty() {
            return None;
        }
        let value: f64 = s.parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        Some(self.snap(value))
    }
}

/// 正在编辑的数值输入框状态。
#[derive(Clone, Debug)]
pub struct NumericEdit {
    pub field: Field,
    pub input: TextInput,
    /// 输入框在画布中的位置，用于输入法候选窗定位。
    pub rect: Rect,
}

impl NumericEdit {
    pub fn open(spec: &NumericSpec, s: &Settings, footprints: &cat_core::FootprintLibrary) -> Self {
        let initial = spec.format(spec.read_with(s, footprints));
        Self {
            field: spec.field,
            input: TextInput::new(initial, 14, true),
            rect: Rect { x: 846, y: 200, w: 70, h: 32 },
        }
    }
}

/// 共用的数值显示/输入盒子：滑动条与步进器共用。
pub fn value_box(
    p: &mut Canvas,
    r: Rect,
    spec: &NumericSpec,
    s: &Settings,
    footprints: &cat_core::FootprintLibrary,
    enabled: bool,
    active: Option<&mut NumericEdit>,
) {
    let col = if enabled { INK } else { 0xb6aca5 };
    if enabled {
        if let Some(edit) = active.filter(|e| e.field == spec.field) {
            edit.rect = r;
            edit.input.paint(p, r, true, false, "", 15, true, true);
            p.hit(r.x, r.y, r.w, r.h, Action::EditNumber(spec.field));
            return;
        }
    }
    p.panel(r.x, r.y, r.w, r.h, false);
    let text = if spec.field == Field::TrackTime && !enabled {
        "—".into()
    } else {
        spec.format(spec.read_with(s, footprints))
    };
    p.text(-r.x - r.w / 2, r.y + r.h / 2, &text, 15, col, true);
    if enabled {
        p.hit(r.x, r.y, r.w, r.h, Action::EditNumber(spec.field));
    }
}

/// 共用的滑动条控件：轨道、滑块、右侧可点击输入的数值框。
pub fn slider_row(
    p: &mut Canvas,
    y: i32,
    spec: &NumericSpec,
    s: &Settings,
    footprints: &cat_core::FootprintLibrary,
    enabled: bool,
    active: Option<&mut NumericEdit>,
) {
    let v = if spec.field == Field::TrackTime && !enabled { 0. } else { spec.fraction_with(s, footprints) };
    let x = 565 + (242. * v).round() as i32;
    let color = if enabled { RED } else { EDGE };
    p.rect(556, y - 3, 260, 6, 3, EDGE);
    p.rect(556, y - 3, x - 556, 6, 3, color);
    p.dot(x, y, 9, color);
    p.dot(x, y, 5, WHITE);
    if enabled {
        p.hit(556, y - 21, 260, 42, Action::Slide(spec.field));
    }
    value_box(p, Rect { x: 846, y: y - 16, w: 70, h: 32 }, spec, s, footprints, enabled, active);
}

/// 共用的步进器控件：减号按钮、中间可点击输入的数值框、加号按钮。
pub fn stepper_row(
    p: &mut Canvas,
    y: i32,
    spec: &NumericSpec,
    s: &Settings,
    footprints: &cat_core::FootprintLibrary,
    enabled: bool,
    active: Option<&mut NumericEdit>,
) {
    p.button(764, y - 17, 36, "−", Action::Step(spec.field, -1), false);
    value_box(p, Rect { x: 806, y: y - 16, w: 68, h: 32 }, spec, s, footprints, enabled, active);
    p.button(880, y - 17, 36, "＋", Action::Step(spec.field, 1), false);
}
