use super::*;
use paint::*;
const GROUPS: &[(&str, &[(Field, &str)])] = &[
    ("显示", &[(Size, "大小"), (Opacity, "不透明度"), (Hide, "隐藏系统鼠标箭头"), (Dot, "点击位置显示小圆点")]),
    ("行为", &[(Speed, "跟随速度"), (Nap, "离开时打盹"), (Toy, "闲置玩具"), (Keys, "键盘互动")]),
    ("声音", &[(Audio, "音效"), (Volume, "音量")]),
];
const TOYS: [&str; 6] = ["不玩", "随机", "毛线球", "发条老鼠", "羽毛", "毛绒小鱼"];
pub fn overflow() -> i32 {
    (GROUPS.iter().map(|(_, rows)| rows.len() as i32 + 1).sum::<i32>() - 10).max(0)
}
fn slot_name(s: Slot) -> &'static str {
    match s.key() {
        "head" => "头饰",
        "eyes" => "眼镜",
        "neck" => "颈饰",
        "body" => "衣服",
        "back" => "背饰",
        "feet" => "鞋子",
        _ => s.key(),
    }
}
impl Studio {
    pub(super) fn paint(&mut self, i: usize, o: &Outfit) {
        let p = &mut self.canvas;
        let s = &self.settings;
        let c = &self.all[i];
        p.hits.clear();
        p.rect(0, 0, 960, 640, 0, PAPER);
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
                        p.dot(x + k, 34 + k, 4, color)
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
                for (j, ch) in self.all.iter().enumerate() {
                    let x = 344 + j as i32 % 5 * 121;
                    let y = 152 + j as i32 / 5 * 141;
                    p.panel(x, y, 108, 128, i == j);
                    p.hit(x, y, 108, 128, Pick(j));
                    p.icon(ch, &ch.outfit, x + 54, y + 51, 85, 73);
                    p.text(-x - 54, y + 104, name(ch), 15, if i == j { RED } else { INK }, i == j);
                    if i == j {
                        p.check(x + 93, y + 15)
                    }
                }
                p.text(346, 595, "青蛙是图片角色，没有可穿戴服饰的部位。", 14, MUTED, false);
            }
            1 if matches!(c.look, Look::Picture(_)) => {
                p.panel(344, 150, 592, 300, false);
                p.icon(c, o, 640, 265, 120, 112);
                p.text(-640, 356, "青蛙是图片角色，没有可穿戴服饰的部位。", 16, MUTED, false);
                p.button(580, 388, 120, "选择角色", Page(0), true);
            }
            1 => wardrobe(p, c, s, o, self.scroll, self.start),
            _ => preferences(p, s, self.scroll),
        }
        if let Some(a) = self.popup {
            let target = if let Delete(index) = a {
                s.presets.get(index).and_then(|v| Outfit::parse("preset", v.to_string().as_bytes()).ok())
            } else {
                None
            };
            popup(p, c, target.as_ref().unwrap_or(o), a)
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
        p.rect(x - 1, y - r, 2, 2 * r, 1, 0xe99452);
        p.rect(x - r, y - 1, 2 * r, 2, 1, 0xe99452);
        p.dot(x, y, 3, 0xe99452)
    }
    for x in 24..312 {
        let h = (x - 130) * (x - 130) / 750;
        p.rect(x, 359 + h, 1, 60, 0, 0xfad5b7);
        p.rect(x, 378 + (x - 188) * (x - 188) / 950, 1, 80, 0, 0xfff3df)
    }
    p.rect(24, 415, 288, 201, 22, 0xfff3df);
    for (x, y) in [(57, 410), (262, 421), (278, 396), (88, 436)] {
        for (a, b) in [(0, 4), (0, -4), (-4, 0), (4, 0)] {
            p.dot(x + a, y + b, 3, WHITE)
        }
        p.dot(x, y, 2, 0xedac48)
    }
    p.rect(44, 112, 86, 28, 14, 0xfffaf3);
    p.dot(59, 126, 4, 0x488b70);
    p.text(70, 126, "实时预览", 12, MUTED, true);
    p.text(-168, 491, name(c), 24, INK, true);
    p.rect(108, 539, 120, 36, 18, 0xffe3c8);
    p.text(-168, 557, if follow { "跟随光标" } else { "桌面宠物" }, 14, 0x994c2c, true)
}
fn bar(p: &mut Canvas, y: i32, h: i32, scroll: i32, max: i32) {
    if max > 0 {
        p.rect(943, y, 4, h, 2, EDGE);
        let len = h * 5 / (5 + max);
        p.rect(943, y + (h - len) * scroll / max, 4, len, 2, 0xb7a69a)
    }
}
fn wardrobe(p: &mut Canvas, c: &Character, s: &Settings, o: &Outfit, scroll: i32, start: usize) {
    p.button(738, 97, 90, "脱下全部", Clear, false);
    p.button(840, 97, 96, "随机换装", Random, true);
    p.panel(344, 150, 592, 300, false);
    bar(p, 150, 300, scroll, Slot::ALL.len() as i32 - 5);
    for (i, slot) in Slot::ALL.into_iter().skip(scroll as usize).take(5).enumerate() {
        let y = 180 + 60 * i as i32;
        if i > 0 {
            p.rect(364, y - 30, 552, 1, 0, EDGE)
        }
        p.text(366, y, slot_name(slot), 15, INK, true);
        p.panel(450, y - 22, 260, 44, false);
        p.hit(450, y - 22, 260, 44, Menu(slot));
        p.line(&[(684, y - 2), (689, y + 3), (694, y - 2)], MUTED);
        let worn = o.get(slot);
        if let Some((item, g)) = worn.and_then(|v| Wardrobe::builtin().get(&v.item).map(|g| (v, g))) {
            let mut one = Outfit::default();
            one.set(slot, Some(item.clone()));
            p.icon(c, &one, 480, y, 48, 38);
            p.text(518, y, &g.name, 15, INK, false);
            p.text(755, y, "配色", 14, MUTED, false);
            for (k, col) in g.colors.iter().enumerate() {
                let [r, b, d] = item.colors.get(k).unwrap_or(col).map(|v| (v * 255.).round() as u32);
                let x = 832 + 45 * k as i32;
                p.dot(x, y, 16, EDGE);
                p.dot(x, y, 14, WHITE);
                p.dot(x, y, 11, r << 16 | b << 8 | d);
                p.hit(x - 18, y - 18, 36, 36, Palette(slot, k))
            }
        } else {
            p.text(467, y, "不穿", 15, MUTED, false)
        }
    }
    p.text(344, 488, "已保存的搭配", 18, INK, true);
    p.button(798, 472, 138, "＋ 保存当前搭配", Save, false);
    if start > 0 {
        p.button(672, 472, 40, "＜", More(-1), false)
    }
    if start + 3 < s.presets.len() {
        p.button(726, 472, 40, "＞", More(1), false)
    }
    if s.presets.is_empty() {
        p.text(346, 559, "保存一套搭配后，可以在这里一键换上。", 15, MUTED, false)
    }
    for (j, v) in s.presets.iter().skip(start).take(3).enumerate() {
        let x = 344 + j as i32 * 201;
        let idx = start + j;
        if let Ok(saved) = Outfit::parse("preset", v.to_string().as_bytes()) {
            p.panel(x, 522, 190, 94, saved == *o);
            p.hit(x, 522, 190, 94, Load(idx));
            p.icon(c, &saved, x + 43, 569, 72, 68);
            p.text(x + 91, 558, &format!("搭配 {}", idx + 1), 15, INK, true);
            p.text(x + 91, 585, "删除", 13, MUTED, false);
            p.hit(x + 79, 572, 74, 32, Delete(idx));
            if saved == *o {
                p.check(x + 174, 538)
            }
        }
    }
}
fn preferences(p: &mut Canvas, s: &Settings, scroll: i32) {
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
    bar(p, 150, 460, scroll, overflow());
    let mut row = -scroll;
    for &(group, fields) in GROUPS {
        if (0..10).contains(&row) {
            p.text(348, 172 + 46 * row, group, 16, INK, true)
        }
        row += 1;
        for &(f, label) in fields {
            let y = 172 + row * 46;
            row += 1;
            if !(150..610).contains(&y) {
                continue;
            }
            let enabled = match f {
                Dot => s.hide_pointer,
                Volume => s.sounds,
                _ => true,
            };
            let col = if enabled { INK } else { 0xb6aca5 };
            p.rect(344, y - 22, 592, 44, 10, WHITE);
            p.text(365, y, label, 15, col, false);
            match f {
                Size | Opacity | Volume => {
                    let (v, t) = match f {
                        Size => ((s.size - 36.) / 114., format!("{:.0}", s.size)),
                        Opacity => ((s.opacity - 0.3) / 0.7, format!("{:.0}%", 100. * s.opacity)),
                        _ => ((s.sound_volume - 0.05) / 0.95, format!("{:.0}%", 100. * s.sound_volume)),
                    };
                    let x = 565 + (242. * v).round() as i32;
                    let color = if enabled { RED } else { EDGE };
                    p.rect(556, y - 3, 260, 6, 3, EDGE);
                    p.rect(556, y - 3, x - 556, 6, 3, color);
                    p.dot(x, y, 9, color);
                    p.dot(x, y, 5, WHITE);
                    p.panel(846, y - 16, 70, 32, false);
                    p.text(-881, y, &t, 15, col, true);
                    if enabled {
                        p.hit(556, y - 21, 260, 42, Slide(f))
                    }
                }
                Speed => {
                    p.button(775, y - 17, 40, "−", Rate(-1), false);
                    p.text(-846, y, &format!("{:.0}", s.follow_speed), 15, INK, true);
                    p.button(876, y - 17, 40, "＋", Rate(1), false)
                }
                Toy => {
                    let i = Plaything::ALL.iter().position(|v| v == &s.toy).unwrap();
                    p.button(755, y - 17, 161, TOYS[i], ToyMenu, false);
                    p.line(&[(892, y - 2), (897, y + 3), (902, y - 2)], MUTED)
                }
                _ => {
                    let on = match f {
                        Nap => s.naps,
                        Hide => s.hide_pointer,
                        Dot => s.show_dot,
                        Keys => s.keyboard_interact,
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
fn popup(p: &mut Canvas, c: &Character, o: &Outfit, a: Action) {
    p.hit(0, 0, 960, 640, Cancel);
    match a {
        Menu(slot) => {
            let items =
                Wardrobe::builtin().items().iter().enumerate().filter(|(_, g)| g.slot == slot).collect::<Vec<_>>();
            let Some(&(r, _)) = p.hits.iter().find(|(_, a)| *a == Menu(slot)) else { return };
            let h = 54 * (items.len() as i32 + 1) + 12;
            let y = (r.y + 46).min(624 - h);
            p.panel(450, y, 260, h, false);
            for j in 0..=items.len() {
                let cy = y + 33 + j as i32 * 54;
                let mut one = Outfit::default();
                let (idx, label) = if j == 0 {
                    (None, "不穿")
                } else {
                    let (k, g) = items[j - 1];
                    one.set(slot, Some(Worn::new(&g.id)));
                    (Some(k), g.name.as_str())
                };
                if o.get(slot).map(|w| &w.item) == one.get(slot).map(|w| &w.item) {
                    p.rect(456, cy - 26, 248, 52, 9, PALE);
                    p.check(684, cy)
                }
                p.icon(c, &one, 483, cy, 50, 48);
                p.text(526, cy, label, 15, INK, false);
                p.hit(456, cy - 26, 248, 52, Wear(slot, idx))
            }
        }
        Palette(slot, k) => {
            p.panel(600, 214, 324, 212, false);
            p.text(620, 243, &format!("{} · 选择颜色", slot_name(slot)), 16, INK, true);
            for (i, color) in [
                0x24212a, 0x70412b, 0xb58a60, 0xf7deba, 0xfafafa, 0xb2bbcb, 0xc5332e, 0xef6c35, 0xf4bf36, 0xfe9eaa,
                0xe24681, 0xa059bd, 0x34568c, 0x509cff, 0x62c7c1, 0x2f8f83, 0x78a64b, 0xb7d889,
            ]
            .into_iter()
            .enumerate()
            {
                let x = 642 + i as i32 % 6 * 48;
                let y = 282 + i as i32 / 6 * 50;
                p.dot(x, y, 18, EDGE);
                p.dot(x, y, 16, color);
                p.hit(x - 21, y - 21, 42, 42, Color(slot, k, color))
            }
        }
        ToyMenu => {
            p.panel(744, 238, 182, 270, false);
            for (i, t) in TOYS.iter().enumerate() {
                p.button(754, 249 + 43 * i as i32, 162, t, ToyPick(i), false)
            }
        }
        Save | Delete(_) => {
            let (title, action, ok) = if let Delete(i) = a {
                (format!("删除搭配 {}？", i + 1), ConfirmDelete(i), "删除")
            } else {
                ("保存当前搭配？".into(), ConfirmSave, "保存")
            };
            p.panel(476, 250, 328, 202, false);
            p.text(-640, 284, &title, 18, INK, true);
            p.icon(c, o, 640, 344, 86, 78);
            p.button(522, 396, 106, "取消", Cancel, false);
            p.button(652, 396, 106, ok, action, true)
        }
        _ => (),
    }
}
