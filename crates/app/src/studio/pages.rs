use super::*;
use paint::*;
const GROUPS: &[(&str, &[(Field, &str)])] = &[
    (
        "显示",
        &[
            (Size, "大小"),
            (Opacity, "不透明度"),
            (OutlineWidth, "描边粗细"),
            (OutlineColor, "描边颜色"),
            (Hide, "隐藏系统鼠标箭头"),
            (Dot, "点击位置显示小圆点"),
        ],
    ),
    (
        "行为",
        &[
            (Speed, "跟随速度"),
            (Nap, "离开时打盹"),
            (Toy, "闲置玩具"),
            (Tracks, "脚印"),
            (TrackTime, "脚印保留时间"),
            (Keys, "键盘互动"),
            (Bat, "闲时扒拉光标"),
            (IdleMoves, "闲置小动作"),
            (SleepWait, "睡醒后多久追光标"),
            (FallWait, "晕倒醒来后多久追光标"),
            (Chase, "醒后追光标速度"),
        ],
    ),
    ("声音", &[(Audio, "音效"), (Volume, "音量"), (ClickSound, "点击声")]),
    ("启动", &[(Startup, "启动时打开设置")]),
    ("更新", &[(AutoUpdate, "自动更新"), (Version, "版本与状态")]),
];
const TOYS: [&str; 6] = ["不玩", "随机", "毛线球", "发条老鼠", "羽毛", "毛绒小鱼"];
fn row_span(f: Field) -> i32 {
    if matches!(f, Toy | Tracks | Version) { 2 } else { 1 }
}
pub fn overflow() -> i32 {
    let total: i32 = GROUPS
        .iter()
        .map(|(_, rows)| 1 + rows.iter().map(|(f, _)| row_span(*f)).sum::<i32>())
        .sum();
    (total - 10).max(0)
}
pub fn field_enabled(f: Field, c: &Character, s: &Settings, info: &crate::update::UpdateInfo) -> bool {
    let dressable = !matches!(c.look, Look::Picture(_));
    match f {
        AutoUpdate => info.enabled(),
        Dot => s.hide_pointer,
        TrackTime => s.track_seconds().is_some(),
        Volume | ClickSound => s.sounds,
        OutlineWidth => dressable,
        OutlineColor => dressable && s.outline_width > 0.,
        _ => true,
    }
}
/// 返回设置项在列表中的逻辑行号，用于 Tab 跳转时自动滚动到可见范围。
pub fn field_row(target: Field) -> Option<i32> {
    let mut row = 0;
    for &(_, fields) in GROUPS {
        row += 1;
        for &(f, _) in fields {
            if f == target {
                return Some(row);
            }
            row += row_span(f);
        }
    }
    None
}
/// 按界面显示顺序返回所有当前可用的数值输入项（滑动条与步进器）。
pub fn numeric_fields(c: &Character, s: &Settings, info: &crate::update::UpdateInfo) -> Vec<Field> {
    GROUPS
        .iter()
        .flat_map(|(_, fields)| fields.iter().map(|(f, _)| *f))
        .filter(|&f| input::numeric_spec(f).is_some() && field_enabled(f, c, s, info))
        .collect()
}
const CHAR_TOP: i32 = 138;
impl Studio {
    pub(super) fn paint(&mut self, i: usize, o: &Outfit) {
        let p = &mut self.canvas;
        let s = &self.settings;
        let c = &self.all[i];
        p.hits.clear();
        p.rect(0, 0, 960, 640, 0, PAPER);
        let dressable = !matches!(c.look, Look::Picture(_));
        if self.page == 0 {
            let rows = self.all.len().div_ceil(5) as i32;
            let max = (152 + rows * 141 - 13 + 16 - 640).max(0);
            self.scroll = self.scroll.clamp(0, max);
            for (j, ch) in self.all.iter().enumerate() {
                let x = 344 + j as i32 % 5 * 121;
                let y = 152 + j as i32 / 5 * 141 - self.scroll;
                if y + 128 <= CHAR_TOP || y >= 640 {
                    continue;
                }
                p.panel(x, y, 108, 128, i == j);
                let hit_h = (640 - y).min(128);
                if hit_h > 0 {
                    p.hit(x, y, 108, hit_h, Pick(j));
                }
                p.icon(ch, &ch.outfit, &self.wardrobe, x + 54, y + 51, 85, 73);
                p.text(-x - 54, y + 104, name(ch), 15, if i == j { RED } else { INK }, i == j);
                if i == j {
                    p.check(x + 93, y + 15)
                }
            }
            p.cover(320, CHAR_TOP);
            wardrobe::bar(p, 150, 616 - 150, self.scroll, max);
        } else if self.page == 1 && dressable {
            // 滚动的内容先画，再用标题栏盖住
            let max = wardrobe::paint(p, c, &self.wardrobe, s, o, self.slot, &mut self.scroll);
            p.cover(320, wardrobe::TOP);
            wardrobe::bar(p, wardrobe::TOP, 616 - wardrobe::TOP, self.scroll, max);
        }
        p.rect(0, 0, 960, 69, 0, EDGE);
        p.rect(0, 0, 960, 68, 0, WHITE);
        logo(p, 25, 16);
        p.text(73, 34, NAME, 18, INK, true);
        for (j, title) in ["角色", "换装", "设置"].iter().enumerate() {
            let x = 318 + j as i32 * 112;
            let on = self.page == j;
            let color = if on { RED } else { MUTED };
            if on {
                p.rect(x, 13, 100, 42, 13, PALE)
            }
            p.hit(x, 13, 100, 42, Page(j));
            p.text(x + 48, 34, title, 16, color, true);
            let x = x + 28;
            match j {
                0 => {
                    p.line(
                        &[
                            (x - 9, 34),
                            (x - 8, 25),
                            (x - 3, 29),
                            (x + 3, 29),
                            (x + 8, 25),
                            (x + 9, 34),
                            (x + 6, 41),
                            (x - 6, 41),
                            (x - 9, 34),
                        ],
                        color,
                    );
                    for k in [-4, 4] {
                        p.dot(x + k, 35, 1, color)
                    }
                }
                1 => p.line(
                    &[
                        (x - 10, 29),
                        (x - 4, 25),
                        (x, 28),
                        (x + 4, 25),
                        (x + 10, 29),
                        (x + 8, 34),
                        (x + 5, 33),
                        (x + 5, 42),
                        (x - 5, 42),
                        (x - 5, 33),
                        (x - 8, 34),
                        (x - 10, 29),
                    ],
                    color,
                ),
                _ => {
                    for k in [-5, 5] {
                        p.rect(x - 9, 33 + k, 18, 2, 1, color);
                        p.dot(x + k, 34 + k, 4, color);
                        p.dot(x + k, 34 + k, 2, if on { PALE } else { WHITE })
                    }
                }
            }
        }
        p.text(-921, 34, "×", 24, INK, false);
        p.hit(896, 8, 52, 52, Close);
        preview(p, c, s.follow_cursor);
        p.text(344, 113, ["选择角色", "我的衣柜", "设置"][self.page], 23, INK, true);
        match self.page {
            0 => {
                p.text(454, 115, &format!("{} 个角色", self.all.len()), 14, MUTED, false);
            }
            1 if dressable => {
                p.button(745, 93, 90, "脱下全部", Clear, false);
                p.button(847, 93, 89, "随机换装", Random, true)
            }
            1 => {
                p.panel(344, 150, 592, 300, false);
                p.icon(c, o, &self.wardrobe, 640, 265, 120, 112);
                p.text(-640, 356, &format!("{}是图片角色，没有可穿戴服饰的部位。", name(c)), 16, MUTED, false);
                p.button(580, 388, 120, "选择角色", Page(0), true);
            }
            _ => preferences(p, c, s, self.scroll, &self.update, self.numeric_edit.as_mut()),
        }
        match self.popup {
            Some(a) => wardrobe::popup(
                p,
                c,
                &self.wardrobe,
                s,
                o,
                a,
                self.hsv,
                (&self.typing, self.fresh),
                self.color_edit.as_ref(),
            ),
            None => (),
        }
    }
}
pub fn logo(p: &mut Canvas, x: i32, y: i32) {
    p.rect(x, y, 36, 36, 12, RED);
    for (a, b, r) in PAW {
        p.dot(x + a, y + b, r, WHITE)
    }
}
fn preview(p: &mut Canvas, c: &Character, follow: bool) {
    p.rect(24, 92, 288, 524, 22, 0xffe9d7);
    for (x, y) in [(65, 195), (245, 242), (216, 173)] {
        for (a, b, r) in [(0, 0, 11), (13, -5, 13), (26, 1, 9)] {
            p.dot(x + a, y + b, r, 0xfff8ed)
        }
        p.rect(x - 5, y, 36, 10, 5, 0xfff8ed)
    }
    for (x, y, r) in [(78, 260, 8), (244, 307, 6), (117, 167, 5), (201, 216, 7), (54, 324, 4)] {
        let [x, y, r] = [x, y, r].map(|v| v as f32);
        let star = |i: usize| {
            let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let r = if i % 2 == 0 { r } else { r * 0.3 };
            (x + r * c, y + r * s)
        };
        p.fill((0..8).map(star), 0xe99452)
    }
    for (top, middle, flat, color) in [(359, 130, 750, 0xfad5b7), (378, 188, 950, 0xfff3df)] {
        let hill = (24..=312).map(|x| (x as f32, top as f32 + ((x - middle) * (x - middle)) as f32 / flat as f32));
        p.fill(hill.chain([(312., 470.), (24., 470.)]), color)
    }
    p.rect(24, 415, 288, 201, 22, 0xfff3df);
    let ground = (0..64).map(|i| (i as f32 * std::f32::consts::TAU / 64.).sin_cos());
    // 图片角色自带影子
    if !matches!(c.look, Look::Picture(_)) {
        p.fill(ground.map(|(s, c)| (168. + 80. * c, 399. + 10. * s)), 0xeed1ac);
    }
    for (x, y) in [(57, 410), (262, 421), (278, 396), (88, 436)] {
        for (a, b) in [(0, 4), (0, -4), (-4, 0), (4, 0)] {
            p.dot(x + a, y + b, 3, WHITE)
        }
        p.dot(x, y, 2, 0xedac48)
    }
    p.rect(44, 112, 86, 28, 14, 0xfffaf3);
    p.dot(59, 126, 4, 0x488b70);
    p.text(70, 126, "实时预览", 12, MUTED, true);
    p.text(-168, 485, name(c), 24, INK, true);
    p.rect(108, 549, 120, 36, 18, 0xffe3c8);
    let brown = 0x994c2c;
    let pointer = [(126, 559), (129, 575), (133, 570), (137, 576), (140, 574), (136, 568), (142, 566), (126, 559)];
    p.line(&pointer, brown);
    p.text(-180, 567, if follow { "跟随光标" } else { "桌面宠物" }, 14, brown, true)
}
fn preferences(
    p: &mut Canvas,
    c: &Character,
    s: &Settings,
    scroll: i32,
    info: &crate::update::UpdateInfo,
    mut active: Option<&mut input::NumericEdit>,
) {
    p.rect(683, 93, 253, 42, 12, EDGE);
    for (j, label) in ["跟随光标", "桌面宠物"].iter().enumerate() {
        let x = 687 + 124 * j as i32;
        let on = s.follow_cursor == (j == 0);
        if on {
            p.rect(x, 97, 121, 34, 9, WHITE)
        }
        p.text(-x - 60, 114, label, 15, if on { RED } else { MUTED }, true);
        p.hit(x, 97, 121, 34, Follow(j == 0))
    }
    wardrobe::bar(p, 150, 460, scroll * 46, overflow() * 46);
    let mut row = -scroll;
    for &(group, fields) in GROUPS {
        if (0..10).contains(&row) {
            p.text(348, 172 + 46 * row, group, 16, INK, true)
        }
        row += 1;
        for &(f, label) in fields {
            let y = 172 + row * 46;
            let tall = row_span(f) == 2;
            // 两行高的卡片只在完整可见时接受点击。
            row += row_span(f);
            if tall && y > 563 {
                continue;
            }
            if !(150..610).contains(&y) {
                continue;
            }
            let enabled = field_enabled(f, c, s, info);
            let col = if enabled { INK } else { 0xb6aca5 };
            let card_h = if tall { 90 } else { 44 };
            let label_y = if tall { y + 23 } else { y };
            p.rect(344, y - 22, 592, card_h, 10, WHITE);
            if f != Version {
                p.text(365, label_y, label, 15, col, false);
            }
            match f {
                Size | Opacity | OutlineWidth | Volume | TrackTime => {
                    input::slider_row(p, y, input::numeric_spec(f).unwrap(), s, enabled, active.as_deref_mut());
                }
                OutlineColor => {
                    const OUTLINE_COLORS: [u32; 8] =
                        [0xfafaf7, 0xd9c6bf, 0x2b2833, 0xf3a6b8, 0x7ab8e8, 0x7fc8a9, 0xf2c53d, 0xb39ddb];
                    let now = s.outline_hex();
                    let is_default = now.is_none();
                    let dim = |hex: u32| -> u32 {
                        if enabled {
                            return hex;
                        }
                        [16, 8, 0].iter().fold(0u32, |acc, &sh| {
                            let ch = ((hex >> sh) & 255) as f32;
                            let v = (ch * 0.35 + 235. * 0.65).round() as u32;
                            acc | (v << sh)
                        })
                    };
                    p.panel(508, y - 15, 58, 30, enabled && is_default);
                    p.text(-537, y, "默认", 14, if enabled && is_default { RED } else { col }, enabled && is_default);
                    if enabled {
                        p.hit(508, y - 15, 58, 30, OutlineColorPick(None));
                    }
                    for (i, color) in OUTLINE_COLORS.into_iter().enumerate() {
                        let x = 596 + 38 * i as i32;
                        wardrobe::swatch(p, x, y, dim(color), enabled && now == Some(color));
                        if enabled {
                            p.hit(x - 18, y - 18, 36, 36, OutlineColorPick(Some(color)));
                        }
                    }
                    let custom = now.is_some_and(|c| !OUTLINE_COLORS.contains(&c));
                    let custom_col = if custom { now.unwrap() } else { WHITE };
                    wardrobe::swatch(p, 900, y, dim(custom_col), enabled && custom);
                    let light = [16, 8, 0].iter().map(|sh| (custom_col >> sh) & 255).sum::<u32>() > 420;
                    let plus_col = if !enabled {
                        0xb6aca5
                    } else if custom && !light {
                        WHITE
                    } else {
                        MUTED
                    };
                    p.text(-900, y, "+", 15, plus_col, true);
                    if enabled {
                        p.hit(882, y - 18, 36, 36, OutlinePalette);
                    }
                }
                Speed | SleepWait | FallWait => {
                    input::stepper_row(p, y, input::numeric_spec(f).unwrap(), s, enabled, active.as_deref_mut());
                }
                Chase => {
                    p.rect(755, y - 17, 161, 34, 10, EDGE);
                    for (i, label) in ["慢", "中", "快"].iter().enumerate() {
                        let x = 758 + 52 * i as i32;
                        let on = s.chase_limit == LIMITS[i];
                        if on {
                            p.rect(x, y - 14, 51, 28, 8, WHITE)
                        }
                        p.text(-x - 25, y, label, 14, if on { RED } else { MUTED }, true);
                        p.hit(x, y - 14, 51, 28, Limit(i))
                    }
                }
                Tracks => {
                    use cat_settings::Track::*;
                    for (i, (mode, name)) in
                        [(Off, "关闭"), (Snow, "雪地"), (Wet, "湿"), (Mud, "泥")].into_iter().enumerate()
                    {
                        let x = 454 + 78 * i as i32;
                        let on = s.track == mode;
                        p.panel(x, y - 16, 72, 78, on);
                        if mode == Off {
                            p.none(x + 36, y + 11, 14)
                        } else {
                            p.track(mode, x + 36, y + 11)
                        }
                        p.text(-x - 36, y + 45, name, 13, if on { RED } else { INK }, on);
                        if on {
                            p.check(x + 63, y - 7)
                        }
                        p.hit(x, y - 16, 72, 78, TrackPick(mode));
                    }
                }
                Toy => {
                    for (i, t) in TOYS.iter().enumerate() {
                        let x = 454 + 78 * i as i32;
                        let on = Plaything::ALL[i] == s.toy;
                        p.panel(x, y - 16, 72, 78, on);
                        match i {
                            0 => p.none(x + 36, y + 11, 14),
                            1 => {
                                p.rect(x + 21, y - 4, 30, 30, 7, RED);
                                for (a, b) in [(29, 4), (43, 4), (36, 11), (29, 18), (43, 18)] {
                                    p.dot(x + a, y + b, 2, WHITE)
                                }
                            }
                            _ => p.toy(i - 2, x + 36, y + 11),
                        }
                        p.text(-x - 36, y + 45, t, 13, if on { RED } else { INK }, on);
                        if on {
                            p.check(x + 63, y - 7)
                        }
                        p.hit(x, y - 16, 72, 78, ToyPick(i));
                    }
                }
                Version => {
                    use crate::update::Tone;
                    let tone_color = |tone: Tone| match tone {
                        Tone::Muted => MUTED,
                        Tone::Accent => RED,
                        Tone::Ok => input::OK_GREEN,
                        Tone::Error => input::ERROR,
                    };
                    let (sw_text, sw_tone) = info.software.row_label();
                    let (ct_text, ct_tone) = info.content.row_label();
                    let content_ver = info.content_version.to_string();
                    p.text(365, y + 2, "软件", 15, INK, false);
                    p.text(456, y + 2, crate::update::VERSION, 14, MUTED, false);
                    p.text_fit(510, y + 2, 234, &sw_text, 13, tone_color(sw_tone), false);
                    p.rect(365, y + 23, 378, 1, 0, EDGE);
                    p.text(365, y + 44, "衣服与动物", 15, INK, false);
                    p.text(456, y + 44, &content_ver, 14, MUTED, false);
                    p.text_fit(510, y + 44, 234, &ct_text, 13, tone_color(ct_tone), false);
                    let (btn_text, active, is_install) = info.button();
                    if active {
                        let action = if is_install { InstallUpdate } else { CheckUpdate };
                        p.button(758, y + 6, 160, &btn_text, action, true);
                    } else {
                        p.rect(758, y + 6, 160, 34, 11, TILE);
                        p.text(-838, y + 23, &btn_text, 13, MUTED, false);
                    }
                }
                _ => {
                    if f == Keys {
                        p.text(565, y, "只看大致区域，不记录按了什么键。", 14, MUTED, false);
                    } else if f == AutoUpdate {
                        p.text(565, y, "同时检查软件与衣服和动物", 14, MUTED, false);
                    }
                    let on = match f {
                        AutoUpdate => s.auto_update,
                        Nap => s.naps,
                        Hide => s.hide_pointer,
                        Dot => s.show_dot,
                        Keys => s.keyboard_interact,
                        Bat => s.bat_cursor,
                        IdleMoves => s.idle_moves,
                        ClickSound => s.click_sound,
                        Startup => s.open_settings_on_start,
                        _ => s.sounds,
                    };
                    p.rect(
                        872,
                        y - 12,
                        44,
                        24,
                        12,
                        if on && enabled {
                            RED
                        } else {
                            if enabled {
                                0xc3b9b1
                            } else {
                                EDGE
                            }
                        },
                    );
                    p.dot(if on { 904 } else { 884 }, y, 9, WHITE);
                    if enabled {
                        p.hit(344, y - 22, 592, 44, Toggle(f))
                    }
                }
            }
        }
    }
}
