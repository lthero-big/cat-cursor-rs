//! 真正画出来检查。需要显卡或软件渲染器（Linux 上是 `mesa-vulkan-drivers`）。

use cat_core::{builtins, math::*, Act, Character, Look, Outfit, Slot, State, Toy, Wardrobe, Worn};
use cat_effects::{render_keyboard, render_toy, KeyboardInput, RenderTarget, Rgb, ToyInput, ToyKind};
use cat_render::Offscreen;
use image::RgbaImage;

mod common;
use common::one_at_a_time;

fn tile(gpu: &Offscreen, c: &Character, state: &State) -> RgbaImage {
    let skin = gpu.load(c).unwrap();
    gpu.still(c, &skin, state, 1.0).unwrap()
}

/// 不透明的部分有几块，忽略零星像素。
fn pieces(i: &RgbaImage) -> usize {
    let (w, h) = i.dimensions();
    let mut seen = vec![false; (w * h) as usize];
    let mut count = 0;
    for start in 0..w * h {
        let mut stack = vec![(start % w, start / w)];
        let mut area = 0;
        while let Some((x, y)) = stack.pop() {
            let at = (y * w + x) as usize;
            if seen[at] || i.get_pixel(x, y)[3] < 200 {
                continue;
            }
            seen[at] = true;
            area += 1;
            stack.extend([(x.max(1) - 1, y), (x, y.max(1) - 1), ((x + 1).min(w - 1), y), (x, (y + 1).min(h - 1))]);
        }
        count += (area > 8) as usize;
    }
    count
}

#[test]
fn every_character_and_move_is_whole_and_inside_the_canvas() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
    for c in builtins() {
        for act in Act::ALL {
            for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                let what = format!("{} {act:?} {t} {heading}", c.id);
                let i = tile(&gpu, &c, &State::still(act, t, heading, 1.6));
                let (w, h) = i.dimensions();
                for (x, y, p) in i.enumerate_pixels() {
                    let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                    assert!(!border || p[3] < 128, "{what}：角色在 {x},{y} 被画布切掉");
                }
                assert_eq!(i.get_pixel(0, 0)[3], 0, "{what}：背景应透明");
                assert_eq!(pieces(&i), 1, "{what}：身体断开或没有画出来");
            }
        }
    }
}

#[test]
fn same_state_gives_the_same_picture() {
    let _gpu = one_at_a_time();
    let (a, b) = (Offscreen::new().unwrap(), Offscreen::new().unwrap());
    for c in builtins() {
        let s = State::still(Act::Walk, 0.3, -2.3, 1.6);
        assert!(tile(&a, &c, &s) == tile(&b, &c, &s), "{}", c.id);
    }
}

#[test]
fn every_character_and_toy_fits_inside_canvas() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
    let samples: [(Toy, ToyKind, &[f32]); 4] = [
        (Toy::Yarn, ToyKind::Yarn, &[0.15, 0.55, 3.25, 3.55]),
        (Toy::Mouse, ToyKind::Mouse, &[0.8, 2.95, 3.8, 5.1]),
        (Toy::Feather, ToyKind::Feather, &[0.3, 1.1, 2.25, 2.55]),
        (Toy::Fish, ToyKind::Fish, &[0.35, 2.3, 3.8, 5.7]),
    ];

    let mut issues = Vec::new();
    for c in builtins() {
        let skin = gpu.load(&c).unwrap();
        for (toy, kind, times) in samples {
            for &t in times {
                for heading in [-2.35f32, -0.8f32] {
                    let s = State::still_play(toy, t, heading);
                    let what = format!("{} {toy:?} t={t} h={heading}", c.id);
                    let body = gpu.still(&c, &skin, &s, 1.0).unwrap();
                    let (w, h) = body.dimensions();
                    let mut bad = Vec::new();
                    for (x, y, p) in body.enumerate_pixels() {
                        let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                        if border && p[3] >= 128 {
                            bad.push((x, y, p[3]));
                        }
                    }
                    if !bad.is_empty() {
                        issues.push(format!(
                            "{what} body border hits={} first={:?} last={:?}",
                            bad.len(),
                            bad[0],
                            bad[bad.len() - 1]
                        ));
                    }
                    if pieces(&body) != 1 {
                        issues.push(format!("{what} pieces={}", pieces(&body)));
                    }

                    let spot = s.toy_spot();
                    let toy_img = render_toy(
                        &ToyInput {
                            toy: kind,
                            pos: [spot.p.x, spot.p.y, spot.p.z],
                            turn: spot.turn,
                            back: spot.back,
                            elapsed: s.toy_time,
                            heading: s.heading,
                            show: s.toy_show,
                            ..Default::default()
                        },
                        RenderTarget::new(1.0),
                    );
                    if let Some((min_x, min_y, max_x, max_y)) = toy_img.opaque_bounds() {
                        if min_x == 0 || min_y == 0 || max_x >= toy_img.width - 1 || max_y >= toy_img.height - 1 {
                            issues.push(format!("{what} toy bounds=({min_x},{min_y})..=({max_x},{max_y})"));
                        }
                    }
                }
            }
        }
    }
    assert!(issues.is_empty(), "边界/完整性问题：\n{}", issues.join("\n"));
}

#[test]
fn a_damaged_picture_is_an_error() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
    let mut frog = builtins().into_iter().find(|c| c.id == "frog").unwrap();
    let Look::Picture(spec) = &mut frog.look else { unreachable!() };
    spec.png.truncate(200);
    assert!(gpu.load(&frog).err().unwrap().contains("图片打不开"));
}

/// 四套穿满六件的搭配，每件服装至少出现一次。
fn full_outfits() -> Vec<Outfit> {
    let w = Wardrobe::builtin();
    (0..4)
        .map(|i| {
            let mut o = Outfit::default();
            for s in Slot::ALL {
                let items: Vec<_> = w.in_slot(s).collect();
                o.set(s, Some(Worn::new(&items[i % items.len()].id)));
            }
            o
        })
        .collect()
}

#[test]
fn dressed_animals_are_whole_and_inside_the_canvas() {
    let _gpu = one_at_a_time();
    let (outfits, all) = (full_outfits(), builtins());
    let animals =
        ["marmalade", "fox", "bunny", "bear", "puppy", "hamster"].map(|id| all.iter().find(|c| c.id == id).unwrap());
    let gpu = Offscreen::new().unwrap();
    for (c, outfit) in animals.iter().flat_map(|c| outfits.iter().map(move |o| (c, o))) {
        for act in Act::ALL {
            for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                let what = format!("{} {act:?} {t} {heading} {outfit:?}", c.id);
                let s = State::still(act, t, heading, 1.6);
                let (i, _) = gpu.dressed(c, outfit, Wardrobe::builtin(), &s, 1.0).unwrap();
                let (w, h) = i.dimensions();
                let edge = |x, y| x == 0 || y == 0 || x == w - 1 || y == h - 1;
                let cut = i.enumerate_pixels().any(|(x, y, p)| edge(x, y) && p[3] >= 128);
                assert!(!cut, "{what}：被画布切掉");
                assert_eq!(pieces(&i), 1, "{what}：有东西脱落");
            }
        }
    }
}

/// 真正画出来：六个部位各用一种颜色，每种都看得到；改一个部位只影响它自己的像素。
#[test]
fn colours_do_not_leak_between_slots() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
    let cat = &builtins()[0];
    let s = State::still(Act::Walk, 0.3, -2.3, 1.6);
    let picture = |paint: Option<Slot>| {
        let mut o = Outfit::default();
        for (slot, item) in Slot::ALL.into_iter().zip(["cap", "sunglasses", "headphones", "scarf", "sweater", "cape", "sneakers"]) {
            let c = if paint == Some(slot) { [1.0, 0.0, 1.0] } else { [0.5; 3] };
            o.set(slot, Some(Worn { item: item.into(), colors: vec![c, c] }));
        }
        gpu.dressed(cat, &o, Wardrobe::builtin(), &s, 1.0).unwrap().0
    };
    let gray = picture(None);
    let mut owner = vec![None; (gray.width() * gray.height()) as usize];
    for slot in Slot::ALL {
        let mut count = 0;
        for (i, (a, b)) in gray.pixels().zip(picture(Some(slot)).pixels()).enumerate() {
            // 完全变成品红的像素归这个部位；交界处的抗锯齿像素不算
            if a != b && b[1] < 8 && b[0] > 150 {
                assert_eq!(owner[i].replace(slot), None, "同一个像素被两个部位染色");
                count += 1;
            }
        }
        assert!(count > 25, "{slot:?} 只有 {count} 个像素");
    }
}

/// 键盘画在角色下层（DST_OVER）时，在左、右、正、背四种朝向下都清晰可见且不越界。
#[test]
fn keyboard_visible_under_character_in_all_four_orientations() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
    let orientations = [
        ("left", PI),
        ("left-front", -2.35),
        ("right", 0.0),
        ("right-front", -0.8),
        ("front", -PI / 2.0),
        ("back", PI / 2.0),
    ];
    for c in builtins() {
        let skin = gpu.load(&c).unwrap();
        let [r, g, b] = c.accent.map(|v| (255.0 * v).round() as u8);
        for (name, heading) in orientations {
            let s = State::still(Act::Type, 0.30, heading, 1.6);
            let body = gpu.still(&c, &skin, &s, 1.0).unwrap();
            let kb = render_keyboard(
                &KeyboardInput {
                    heading: s.heading,
                    show: s.key_show,
                    left_press: s.key_left_press,
                    right_press: s.key_right_press,
                    taps: s.key_taps,
                    accent: Rgb::new(r, g, b),
                },
                RenderTarget::new(1.0),
            );
            let (min_x, min_y, max_x, max_y) = kb.opaque_bounds().unwrap();
            assert!(
                min_x > 0 && min_y > 0 && max_x < kb.width - 1 && max_y < kb.height - 1,
                "{} {name} 小键盘被画布裁切",
                c.id
            );
            // 统计小键盘未被角色完全盖住（body alpha < 220）的可见像素数
            let mut visible_kb_pixels = 0usize;
            for y in 0..kb.height {
                for x in 0..kb.width {
                    if kb.pixel(x, y)[3] >= 128 && body.get_pixel(x, y)[3] < 220 {
                        visible_kb_pixels += 1;
                    }
                }
            }
            assert!(
                visible_kb_pixels >= 120,
                "{} {name} 朝向下小键盘被遮挡过多，仅剩 {visible_kb_pixels} 可见像素",
                c.id
            );
        }
    }
}

/// 可用 BAT_PREVIEW 指定验收图路径，每行依次是收爪、左爪、右爪。
#[test]
fn bat_cursor_fits_canvas_with_shoes() {
    use cat_core::{Puppet, ORIGIN};
    let gpu = Offscreen::new().unwrap();
    let mut sheet = RgbaImage::from_pixel(1200, 7 * 170, image::Rgba([244, 244, 242, 255]));
    for (row, c) in builtins().iter().enumerate() {
        let skin = gpu.load(c).unwrap();
        let mut puppet = Puppet::new(c);
        if matches!(c.look, Look::Quadruped(_)) {
            let mut outfit = Outfit::default();
            outfit.set(Slot::Feet, Some(Worn::new("sneakers")));
            assert!(puppet.wear(&outfit, Wardrobe::builtin()).is_empty());
        }
        let mut state = State::still(Act::Sit, 1., -0.8, 1.1);
        let mut dot = project_ground(cos(state.heading) * c.anchor.reach, sin(state.heading) * c.anchor.reach);
        dot.y -= 1.;
        for col in 0..3 {
            state.bat = Some((dot, col == 1, if col == 0 { 0. } else { 1. }));
            puppet.snap(&state);
            let mut frame = gpu.image(&puppet.draw(&state), &skin, 1.).unwrap();
            for (x, y, p) in frame.enumerate_pixels_mut() {
                if x == 0 || y == 0 || x == 239 || y == 219 {
                    assert!(p[3] < 128, "{}", c.id);
                }
                if (x as f32 - ORIGIN.0 - dot.x).hypot(220. - y as f32 - ORIGIN.1 - dot.y) < 3. {
                    *p = image::Rgba([232, 64, 78, 255]);
                }
            }
            let tile = image::imageops::crop_imm(&frame, 20, 30, 200, 170).to_image();
            image::imageops::overlay(&mut sheet, &tile, (row % 2 * 600 + col * 200) as i64, (row / 2 * 170) as i64);
        }
    }
    if let Some(path) = std::env::var_os("BAT_PREVIEW") {
        sheet.save(path).unwrap();
    }
}

#[test]
fn idle_moves_stay_whole_and_in_bounds() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
    let outfits = full_outfits();
    let mut headphones = Outfit::default();
    headphones.set(Slot::Ears, Some(Worn::new("headphones")));
    let mut earbuds = Outfit::default();
    earbuds.set(Slot::Ears, Some(Worn::new("earbuds")));
    let samples = [(0.22, -2.35), (0.38, -0.8), (0.55, 0.0), (0.63, PI / 2.0), (0.82, -1.57)];
    for c in builtins() {
        let skin = gpu.load(&c).unwrap();
        let mut puppet = cat_core::Puppet::new(&c);
        // 裸身全角色 + 关键体型全套服装（含高礼帽、披风、背包、雨靴、头戴式/入耳式耳机）
        let check_all_outfits = matches!(c.id.as_str(), "midnight" | "bunny" | "puppy" | "fox" | "bear" | "hamster");
        let variants: Vec<Option<&Outfit>> = if check_all_outfits {
            std::iter::once(None)
                .chain(outfits.iter().map(Some))
                .chain([Some(&headphones), Some(&earbuds)])
                .collect()
        } else {
            vec![None, Some(&outfits[0])]
        };
        for (vi, outfit) in variants.into_iter().enumerate() {
            if let Some(o) = outfit {
                assert!(puppet.wear(o, Wardrobe::builtin()).is_empty());
            } else {
                puppet.wear(&c.outfit, Wardrobe::builtin());
            }
            for m in cat_core::IdleMove::ALL {
                for (u, h) in samples {
                    let mut s = State::still(Act::Idle, m.duration() * u, h, 1.6);
                    s.idle_move = Some(m);
                    puppet.snap(&s);
                    let img = gpu.image(&puppet.draw(&s), &skin, 1.0).unwrap();
                    let what = format!("{} {m:?} u={u} h={h} variant={vi}", c.id);
                    assert_eq!(pieces(&img), 1, "{what}");
                    for (x, y, p) in img.enumerate_pixels() {
                        if x == 0 || y == 0 || x + 1 == img.width() || y + 1 == img.height() {
                            assert!(p[3] < 128, "{what} {x},{y}");
                        }
                    }
                }
            }
        }
    }
}

/// 桌宠抬头看上方：各种服装都不断开、不出画布，脸也看得见。可用 GAZE_PREVIEW 存图。
#[test]
fn looking_up_stays_whole_and_in_bounds() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
    let mut outfits = vec![Outfit::default()];
    outfits.extend(full_outfits());
    let all = builtins();
    let mut sheet = RgbaImage::from_pixel(240 * 4, 220 * all.len() as u32, image::Rgba([244, 244, 242, 255]));
    for (row, c) in all.iter().enumerate() {
        let skin = gpu.load(c).unwrap();
        for (i, outfit) in outfits.iter().enumerate() {
            let mut puppet = cat_core::Puppet::new(c);
            puppet.wear(outfit, Wardrobe::builtin());
            for (j, (act, side)) in [(Act::Idle, 1.), (Act::Sit, -1.)].into_iter().enumerate() {
                let mut s = State::still(act, 1., -PI / 2. + side * 0.85, 1.6);
                s.gaze = cat_core::Gaze { yaw: 0.5 * side, up: 0.45, weight: 1. };
                puppet.snap(&s);
                let img = gpu.image(&puppet.draw(&s), &skin, 1.).unwrap();
                let what = format!("{} {act:?} 第 {i} 套", c.id);
                assert_eq!(pieces(&img), 1, "{what}");
                for (x, y, p) in img.enumerate_pixels() {
                    if x == 0 || y == 0 || x + 1 == img.width() || y + 1 == img.height() {
                        assert!(p[3] < 128, "{what} {x},{y}");
                    }
                }
                if i < 2 {
                    image::imageops::overlay(&mut sheet, &img, ((i * 2 + j) * 240) as i64, row as i64 * 220);
                }
            }
        }
    }
    if let Some(path) = std::env::var_os("GAZE_PREVIEW") {
        sheet.save(path).unwrap();
    }
}
