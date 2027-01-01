//! 动作页：闲置行为开关、按分类展示的闲置小动作卡片与闲置玩具选择。
use super::{paint::*, *};
use cat_core::{IdleGroup, MoveLibrary, ToyLibrary};

/// 滚动内容从这里开始，上面是固定的标题栏与页面标题。
pub const TOP: i32 = 138;
pub const CARD_W: i32 = 188;
pub const CARD_H: i32 = 170;
pub const STAGE_H: i32 = 98;

/// 画出动作页全部可滚动内容，返回 `(max_scroll, active_stage, visible_cards)`。
#[allow(clippy::too_many_arguments)]
pub fn paint(
    p: &mut Canvas,
    c: &Character,
    w: &Wardrobe,
    moves: &MoveLibrary,
    toys: &ToyLibrary,
    s: &Settings,
    o: &Outfit,
    coat: &[(&str, [f32; 3])],
    outline: (f32, Option<[f32; 3]>),
    hovered: Option<&str>,
    selected_move: Option<&str>,
    scroll: &mut i32,
) -> (i32, Option<(String, Rect, i32)>, Vec<(Rect, String)>) {
    let active = hovered.or(selected_move);
    let enabled_total = moves.items().iter().filter(|mv| s.idle_move_enabled(mv.id())).count();

    // 先算出各段内容高度以限制滚动范围（完全数据驱动，内容包新增动作自动排版）。
    let mut y_cursor = 148 + 44 + 14; // 顶部两个并排开关行
    let mut groups_layout: Vec<(IdleGroup, Vec<(usize, &cat_core::IdleMove)>, i32)> = Vec::new();
    for group in IdleGroup::ALL {
        let items: Vec<_> = moves.items().iter().enumerate().filter(|(_, mv)| mv.group() == group).collect();
        if items.is_empty() {
            continue;
        }
        let header_y = y_cursor + 10;
        let rows = items.len().div_ceil(3) as i32;
        groups_layout.push((group, items, header_y));
        y_cursor = header_y + 18 + rows * (CARD_H + 12) + 8;
    }
    let toy_header_y = y_cursor + 10;
    let toy_card_y = toy_header_y + 18;
    let toy_total = 2 + toys.items().len();
    let toy_rows = toy_total.div_ceil(6) as i32;
    let toy_box_h = 14 + toy_rows * 78 + (toy_rows - 1).max(0) * 10;
    let content_bottom = toy_card_y + toy_box_h + 16;
    let max = (content_bottom - 640).max(0);
    *scroll = (*scroll).clamp(0, max);

    // 1. 顶部两个高频行为开关并排显示：闲置小动作总开关、闲时扒拉光标
    let top_y = 148 - *scroll;
    if top_y + 44 > TOP && top_y < 640 {
        // 闲置小动作总开关
        p.rect(344, top_y, 290, 44, 10, WHITE);
        p.text(362, top_y + 22, "闲置小动作", 15, INK, false);
        if s.idle_moves && enabled_total == 0 {
            p.text(468, top_y + 22, "已全关", 12, MUTED, false);
        }
        toggle_switch(p, 574, top_y + 10, s.idle_moves, true);
        p.hit(344, top_y, 290, 44, Toggle(Field::IdleMoves));

        // 闲时扒拉光标
        p.rect(646, top_y, 290, 44, 10, WHITE);
        p.text(664, top_y + 22, "闲时扒拉光标", 15, INK, false);
        toggle_switch(p, 876, top_y + 10, s.bat_cursor, true);
        p.hit(646, top_y, 290, 44, Toggle(Field::Bat));
    }

    // 2. 分组展示所有闲置小动作卡片（来自 MoveLibrary）
    let mut active_stage = None;
    let mut visible_cards = Vec::new();
    for (group, items, raw_header_y) in groups_layout {
        let header_y = raw_header_y - *scroll;
        if header_y + 14 > TOP && header_y - 14 < 640 {
            let on_in_group = items.iter().filter(|(_, mv)| s.idle_move_enabled(mv.id())).count();
            p.text(348, header_y, group.name(), 16, INK, true);
            p.text(392, header_y + 1, &format!("{on_in_group}/{} 已开", items.len()), 13, MUTED, false);
        }
        let grid_y = header_y + 18;
        for (idx, (move_idx, mv)) in items.iter().enumerate() {
            let col = (idx % 3) as i32;
            let row = (idx / 3) as i32;
            let x = 344 + col * (CARD_W + 14);
            let y = grid_y + row * (CARD_H + 12);
            if y + CARD_H <= TOP || y >= 640 {
                continue;
            }
            let id = mv.id();
            let is_selected = selected_move == Some(id);
            let is_hovered = hovered == Some(id);
            let is_playing = active == Some(id);
            let enabled = s.idle_move_enabled(id);
            let effective_on = s.idle_moves && enabled;

            let border_w = if is_selected { 2 } else { 1 };
            let border_col = if is_selected {
                RED
            } else if is_hovered {
                0xdca292
            } else {
                EDGE
            };
            p.rect(x, y, CARD_W, CARD_H, 13, border_col);
            p.rect(
                x + border_w,
                y + border_w,
                CARD_W - border_w * 2,
                CARD_H - border_w * 2,
                13 - border_w,
                WHITE,
            );

            // 上方画面区：展示当前角色（含当前服装与描边），平时静态缓存，悬停或选中时实时播放
            let stage = Rect {
                x: x + border_w,
                y: y + border_w,
                w: CARD_W - border_w * 2,
                h: STAGE_H - border_w,
            };
            let top_r = 13 - border_w;
            if is_playing {
                p.move_stage_bg(stage, top_r);
                active_stage = Some((id.to_owned(), stage, top_r));
            } else {
                p.move_thumb(c, o, w, coat, outline, mv, stage, top_r);
            }

            // 中行：动作名称 + 独立开关
            let name_col = if is_selected {
                RED
            } else if effective_on {
                INK
            } else {
                MUTED
            };
            p.text_fit(x + 12, y + 116, 118, mv.name(), 15, name_col, is_selected || effective_on);
            small_toggle(p, x + 138, y + 106, enabled, s.idle_moves);

            // 底行：状态/时长 + 「试一下」按钮
            let footer_y = y + 148;
            if is_playing {
                p.dot(x + 16, footer_y, 3, input::OK_GREEN);
                p.text(x + 24, footer_y, "播放中", 12, input::OK_GREEN, true);
            } else if !enabled {
                p.text(x + 12, footer_y, "已关闭", 12, MUTED, false);
            } else if !s.idle_moves {
                p.text(x + 12, footer_y, "总开关关", 12, MUTED, false);
            } else {
                p.text(x + 12, footer_y, &format!("{:.1} 秒", mv.duration()), 12, MUTED, false);
            }

            let btn_x = x + 106;
            let btn_y = y + 135;
            let btn_w = 70;
            let btn_h = 26;
            if is_selected {
                p.rect(btn_x, btn_y, btn_w, btn_h, 8, RED);
                p.text(-btn_x - btn_w / 2, btn_y + btn_h / 2, "试一下", 13, WHITE, true);
            } else {
                p.rect(btn_x, btn_y, btn_w, btn_h, 8, 0xf2cfc2);
                p.rect(btn_x + 1, btn_y + 1, btn_w - 2, btn_h - 2, 7, PALE);
                p.text(-btn_x - btn_w / 2, btn_y + btn_h / 2, "试一下", 13, RED, true);
            }

            // 记录可见区域用于悬停检测（裁到 TOP..640 之内）
            let clip_top = y.max(TOP);
            let clip_bottom = (y + CARD_H).min(640);
            if clip_bottom > clip_top {
                visible_cards.push((
                    Rect { x, y: clip_top, w: CARD_W, h: clip_bottom - clip_top },
                    id.to_owned(),
                ));
            }

            // 命中区：卡片整体选中预览；独立开关与「试一下」压在上面优先响应
            p.hit(x, y, CARD_W, CARD_H, SelectIdleMove(*move_idx));
            p.hit(x + 130, y + 100, 54, 32, ToggleIdleMove(*move_idx));
            p.hit(btn_x - 2, btn_y - 2, btn_w + 4, btn_h + 4, TryIdleMove(*move_idx));
        }
    }

    // 3. 闲置玩具（完全数据驱动：不玩、随机 + ToyLibrary 全部玩具，每行 6 个自动换行）
    let th_y = toy_header_y - *scroll;
    if th_y + 14 > TOP && th_y - 14 < 640 {
        p.text(348, th_y, "闲置玩具", 16, INK, true);
    }
    let tc_y = toy_card_y - *scroll;
    if tc_y + toy_box_h > TOP && tc_y < 640 {
        p.rect(344, tc_y, 592, toy_box_h, 10, WHITE);
        for i in 0..toy_total {
            let col = (i % 6) as i32;
            let row = (i / 6) as i32;
            let x = 356 + 96 * col;
            let y = tc_y + 7 + row * 88;
            if y + 78 <= TOP || y >= 640 {
                continue;
            }
            let (label, on) = match i {
                0 => ("不玩", s.toy == Plaything::None),
                1 => ("随机", s.toy == Plaything::Any),
                _ => {
                    let spec = &toys.items()[i - 2];
                    (spec.name(), s.toy.as_str() == spec.id())
                }
            };
            p.panel(x, y, 88, 78, on);
            match i {
                0 => p.none(x + 44, y + 27, 14),
                1 => {
                    p.rect(x + 29, y + 12, 30, 30, 7, RED);
                    for (a, b) in [(37, 20), (51, 20), (44, 27), (37, 34), (51, 34)] {
                        p.dot(x + a, y + b, 2, WHITE);
                    }
                }
                _ => p.toy(&toys.items()[i - 2], x + 44, y + 27),
            }
            let wide = p.measure(label, 13, on);
            let font_size = if wide > 78. { ((13. * 78. / wide).floor() as i32).max(10) } else { 13 };
            p.text(-x - 44, y + 61, label, font_size, if on { RED } else { INK }, on);
            if on {
                p.check(x + 79, y + 9);
            }
            p.hit(x, y, 88, 78, ToyPick(i));
        }
    }

    (max, active_stage, visible_cards)
}

fn toggle_switch(p: &mut Canvas, x: i32, y: i32, on: bool, enabled: bool) {
    let track = if on && enabled {
        RED
    } else if enabled {
        0xc3b9b1
    } else {
        EDGE
    };
    p.rect(x, y, 44, 24, 12, track);
    p.dot(if on { x + 32 } else { x + 12 }, y + 12, 9, WHITE);
}

fn small_toggle(p: &mut Canvas, x: i32, y: i32, on: bool, master_on: bool) {
    let track = if on && master_on {
        RED
    } else if on {
        0xdca292
    } else {
        0xc3b9b1
    };
    p.rect(x, y, 38, 20, 10, track);
    p.dot(if on { x + 28 } else { x + 10 }, y + 10, 7, WHITE);
}
