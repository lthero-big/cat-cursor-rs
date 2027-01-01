//! 真正画出来检查。需要显卡或软件渲染器（Linux 上是 `mesa-vulkan-drivers`）。

use cat_core::{builtins, math::*, Act, Character, Drawing, Look, Outfit, Slot, State, Toy, Wardrobe, Worn};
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
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    for c in builtins() {
        for act in Act::ALL {
            for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                let what = format!("{} {act:?} {t} {heading}", c.id);
                let i = tile(gpu, &c, &State::still(act, t, heading, 1.6));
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
    let mut lock = one_at_a_time();
    let a = lock.fast();
    let b = Offscreen::new().unwrap();
    for c in builtins() {
        let s = State::still(Act::Walk, 0.3, -2.3, 1.6);
        assert!(tile(a, &c, &s) == tile(&b, &c, &s), "{}", c.id);
    }
}

#[test]
fn every_character_and_toy_fits_inside_canvas() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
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
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let bad = Character {
        id: "broken-picture".into(),
        name: "Broken".into(),
        category: cat_core::Category::Custom,
        word: "POP!".into(),
        accent: [0.9, 0.7, 0.2],
        anchor: cat_core::Anchor { reach: 33.0, scale: 1.0 },
        look: Look::Picture(cat_core::PictureSpec {
            file: "broken.png".into(),
            png: b"\x89PNG\r\n\x1a\ncorrupt".to_vec(),
            placement: cat_core::Placement::Centered,
            outline: [1.0; 3],
            outline_width: 1.0,
        }),
        outfit: Outfit::default(),
    };
    assert!(gpu.load(&bad).err().unwrap().contains("图片打不开"));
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
    let mut lock = one_at_a_time();
    let (outfits, all) = (full_outfits(), builtins());
    let check_frame = |gpu: &Offscreen, c: &Character, outfit: &Outfit, act: Act, t: f32, heading: f32| {
        let what = format!("{} {act:?} {t} {heading} {outfit:?}", c.id);
        let s = State::still(act, t, heading, 1.6);
        let (i, _) = gpu.dressed(c, outfit, Wardrobe::builtin(), &s, 1.0).unwrap();
        let (w, h) = i.dimensions();
        let edge = |x, y| x == 0 || y == 0 || x == w - 1 || y == h - 1;
        let cut = i.enumerate_pixels().any(|(x, y, p)| edge(x, y) && p[3] >= 128);
        assert!(!cut, "{what}：被画布切掉");
        assert_eq!(pieces(&i), 1, "{what}：有东西脱落");
    };
    let gpu = lock.fast();
    // 六种原代表体型全 4 套 × 全 22 动作
    for id in ["marmalade", "fox", "bunny", "bear", "puppy", "hamster"] {
        let c = all.iter().find(|c| c.id == id).unwrap();
        for outfit in &outfits {
            for act in Act::ALL {
                for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                    check_frame(gpu, c, outfit, act, t, heading);
                }
            }
        }
    }
    // 8 只新狗：每只穿满 1 套轮换服装跑全 22 动作，其余 3 套跑关键大跨度动作
    for (idx, id) in ["shiba", "corgi", "golden", "husky", "border-collie", "samoyed", "frenchie", "poodle"].into_iter().enumerate() {
        let c = all.iter().find(|c| c.id == id).unwrap();
        let primary = idx % outfits.len();
        for act in Act::ALL {
            for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                check_frame(gpu, c, &outfits[primary], act, t, heading);
            }
        }
        for (oi, outfit) in outfits.iter().enumerate() {
            if oi == primary {
                continue;
            }
            for (act, t, heading) in [
                (Act::Idle, 0.6, -0.85),
                (Act::Run, 0.1, -2.3),
                (Act::Sit, 0.6, PI / 2.0),
                (Act::Fall, 1.4, PI / 2.0),
            ] {
                check_frame(gpu, c, outfit, act, t, heading);
            }
        }
    }
}

/// 真正画出来：六个部位各用一种颜色，每种都看得到；改一个部位只影响它自己的像素。
#[test]
fn colours_do_not_leak_between_slots() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let cat = &builtins()[0];
    let s = State::still(Act::Walk, 0.3, -2.3, 1.6);
    let picture = |paint: Option<Slot>| {
        let mut o = Outfit::default();
        for (slot, item) in
            Slot::ALL.into_iter().zip(["cap", "sunglasses", "headphones", "scarf", "sweater", "cape", "sneakers"])
        {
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
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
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
                    zones: s.key_zones,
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
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let all = builtins();
    let mut sheet = RgbaImage::from_pixel(1200, all.len().div_ceil(2) as u32 * 170, image::Rgba([244, 244, 242, 255]));
    for (row, c) in all.iter().enumerate() {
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
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let outfits = full_outfits();
    let mut headphones = Outfit::default();
    headphones.set(Slot::Ears, Some(Worn::new("headphones")));
    let mut earbuds = Outfit::default();
    earbuds.set(Slot::Ears, Some(Worn::new("earbuds")));
    let samples = [(0.22, -2.35), (0.38, -0.8), (0.55, 0.0), (0.63, PI / 2.0), (0.82, -1.57)];
    for c in builtins() {
        let skin = gpu.load(&c).unwrap();
        let mut puppet = cat_core::Puppet::new(&c);
        // 裸身全角色 + 关键体型全套服装（含高礼帽、披风、背包、雨靴、头戴式/入耳式耳机）+ 其余新狗穿满与耳机
        let check_all_outfits =
            matches!(c.id.as_str(), "midnight" | "bunny" | "puppy" | "fox" | "bear" | "hamster" | "corgi" | "samoyed");
        let is_other_dog =
            matches!(c.id.as_str(), "shiba" | "golden" | "husky" | "border-collie" | "frenchie" | "poodle");
        let variants: Vec<Option<&Outfit>> = if check_all_outfits {
            std::iter::once(None).chain(outfits.iter().map(Some)).chain([Some(&headphones), Some(&earbuds)]).collect()
        } else if is_other_dog {
            vec![None, Some(&outfits[0]), Some(&headphones)]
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

/// 统计两张同尺寸图片不同的像素数及包围盒（左、上、右、下）。
fn diff_box(a: &RgbaImage, b: &RgbaImage) -> (usize, Option<(u32, u32, u32, u32)>) {
    let mut count = 0usize;
    let mut bounds = [u32::MAX, u32::MAX, 0, 0];
    for ((x, y, pa), pb) in a.enumerate_pixels().zip(b.pixels()) {
        if pa != pb {
            count += 1;
            bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x), bounds[3].max(y)];
        }
    }
    (count, (count > 0).then_some((bounds[0], bounds[1], bounds[2], bounds[3])))
}

/// 通过把 `butt[3]` 置 0 与正常帧逐像素对比，精确分离小「x」的像素。
fn butt_mark_diff(gpu: &Offscreen, c: &Character, outfit: &Outfit, state: &State, scale: f32) -> (usize, Option<(u32, u32, u32, u32)>, cat_core::quadruped::RigFrame) {
    let skin = gpu.load(c).unwrap();
    let mut puppet = cat_core::Puppet::new(c);
    puppet.wear(outfit, Wardrobe::builtin());
    puppet.snap(state);
    let Drawing::Rig(rig) = puppet.draw(state) else { unreachable!() };
    let mut no_mark = rig.clone();
    no_mark.uniforms.butt[3] = 0.0;
    let with_x = gpu.image(&Drawing::Rig(rig.clone()), &skin, scale).unwrap();
    let without_x = gpu.image(&Drawing::Rig(no_mark), &skin, scale).unwrap();
    let (count, bounds) = diff_box(&with_x, &without_x);
    (count, bounds, *rig)
}

#[test]
fn butt_x_position_visibility_and_clothing_occlusion() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let quadrupeds: Vec<_> = builtins().into_iter().filter(|c| matches!(c.look, Look::Quadruped(_))).collect();
    assert_eq!(quadrupeds.len(), 20);

    // 1. 全部四足角色：正面与侧面完全看不见（与无「x」逐像素相同）；背面在 1.0 与默认 0.72 缩放下都清晰可见、四象限完整且落在臀部球内。
    for c in &quadrupeds {
        for heading in [-PI / 2.0, 0.0, PI] {
            let s = State::still(Act::Idle, 0.6, heading, 1.6);
            let (diff, _, _) = butt_mark_diff(gpu, c, &Outfit::default(), &s, 1.0);
            assert_eq!(diff, 0, "{} 朝向 {heading} 不应露出屁股小「x」", c.id);
        }
        for scale in [1.0f32, 0.72] {
            let s = State::still(Act::Idle, 0.6, PI / 2.0, 1.6);
            let (diff, bounds, rig) = butt_mark_diff(gpu, c, &Outfit::default(), &s, scale);
            assert!(diff >= 10, "{} scale={scale} 背面应看得到清晰的小「x」，仅 {diff} 像素", c.id);
            let (x0, y0, x1, y1) = bounds.unwrap();
            assert!(
                x1 - x0 >= 3 && y1 - y0 >= 3,
                "{} scale={scale} 小「x」过扁或被截断：{}x{}",
                c.id,
                x1 - x0 + 1,
                y1 - y0 + 1
            );
            let hip = rig.prims[0].a;
            let h = (cat_core::CANVAS.1 * scale).round();
            let (cx, cy) = ((x0 + x1) as f32 * 0.5 / scale, (h - (y0 + y1) as f32 * 0.5) / scale);
            assert!(
                (cx - hip[0]).hypot(cy - hip[1]) <= hip[3] + 1.5,
                "{} scale={scale} 小「x」漂移出臀部：({cx:.1},{cy:.1}) vs hip ({:.1},{:.1}) r={:.1}",
                c.id,
                hip[0],
                hip[1],
                hip[3]
            );
        }
    }

    // 2. 各动作背面：走、跑、坐、趴、扑、伸懒腰、喂食、玩玩具、转圈都紧贴臀部不漂移。
    let cat = quadrupeds.iter().find(|c| c.id == "marmalade").unwrap();
    let mut idle_pounce = State::still(Act::Idle, 0.6, PI / 2.0, 1.6);
    idle_pounce.idle_move = Some(cat_core::IdleMove::Pounce);
    let mut idle_loaf = State::still(Act::Idle, 2.0, PI / 2.0, 1.6);
    idle_loaf.idle_move = Some(cat_core::IdleMove::Loaf);
    let mut idle_spin = State::still(Act::Idle, 0.8, -PI / 2.0, 1.6);
    idle_spin.idle_move = Some(cat_core::IdleMove::Spin);
    let poses = [
        ("walk", State::still(Act::Walk, 0.3, PI / 2.0, 1.6)),
        ("run", State::still(Act::Run, 0.3, PI / 2.0, 1.6)),
        ("sit", State::still(Act::Sit, 0.6, PI / 2.0, 1.6)),
        ("sleep", State::still(Act::Sleep, 1.2, PI / 2.0, 1.6)),
        ("stretch", State::still(Act::Stretch, 0.5, PI / 2.0, 1.6)),
        ("eat", State::still(Act::Eat, 0.5, PI / 2.0, 1.6)),
        ("pounce", State::still(Act::Pounce, 0.15, PI / 2.0, 1.6)),
        ("play_mouse", State::still_play(Toy::Mouse, 0.4, PI / 2.0)),
        ("idle_pounce", idle_pounce),
        ("idle_loaf", idle_loaf),
        ("idle_spin_back", idle_spin),
    ];
    for (name, s) in poses {
        let (diff, bounds, rig) = butt_mark_diff(gpu, cat, &Outfit::default(), &s, 1.0);
        assert!(diff >= 8, "{name} 背面应看得到小「x」，仅 {diff} 像素");
        let (x0, y0, x1, y1) = bounds.unwrap();
        let hip = rig.prims[0].a;
        let (cx, cy) = ((x0 + x1) as f32 * 0.5, cat_core::CANVAS.1 - (y0 + y1) as f32 * 0.5);
        assert!(
            (cx - hip[0]).hypot(cy - hip[1]) <= hip[3] + 1.5,
            "{name} 小「x」漂移：({cx:.1},{cy:.1}) vs hip ({:.1},{:.1}) r={:.1}",
            hip[0],
            hip[1],
            hip[3]
        );
    }
    // 尾巴垂到臀部正中（玩毛线球 t=0 时 tail_side=0、tail_base.z=-4）时，小「x」被尾巴遮挡。
    let (tail_blocked, _, _) = butt_mark_diff(gpu, cat, &Outfit::default(), &State::still_play(Toy::Yarn, 0.0, PI / 2.0), 1.0);
    assert_eq!(tail_blocked, 0, "尾巴挡在臀部正中时小「x」应被尾巴遮挡");

    // 3. 服装遮挡：背带裤盖住臀部时不显示；披风在坐姿下垂盖住臀部时显著遮挡；毛衣不盖臀部时正常显示。
    let back = State::still(Act::Idle, 0.6, PI / 2.0, 1.6);
    let sit_back = State::still(Act::Sit, 0.6, PI / 2.0, 1.6);
    let (bare_sit, _, _) = butt_mark_diff(gpu, cat, &Outfit::default(), &sit_back, 1.0);
    let mut overalls = Outfit::default();
    overalls.set(Slot::Body, Some(Worn::new("overalls")));
    assert_eq!(butt_mark_diff(gpu, cat, &overalls, &back, 1.0).0, 0, "穿背带裤时屁股小「x」应被完全遮挡");

    let mut cape = Outfit::default();
    cape.set(Slot::Back, Some(Worn::new("cape")));
    let (cape_sit, _, _) = butt_mark_diff(gpu, cat, &cape, &sit_back, 1.0);
    assert!(cape_sit < bare_sit / 2, "坐姿穿披风时应遮挡掉大部分小「x」：{cape_sit} vs {bare_sit}");

    let mut sweater = Outfit::default();
    sweater.set(Slot::Body, Some(Worn::new("sweater")));
    assert!(butt_mark_diff(gpu, cat, &sweater, &back, 1.0).0 >= 8, "穿毛衣时臀部下方小「x」应仍可见");

    // 披风与背包绝不穿模到服装像素上：改变服装颜色时，小「x」的可见像素集合不变。
    for (item, state) in [("cape", &back), ("cape", &sit_back), ("backpack", &back)] {
        let mut o1 = Outfit::default();
        o1.set(Slot::Back, Some(Worn { item: item.into(), colors: vec![[1.0, 0.0, 1.0], [0.0, 1.0, 1.0]] }));
        let mut o2 = Outfit::default();
        o2.set(Slot::Back, Some(Worn { item: item.into(), colors: vec![[0.1, 0.2, 0.3], [0.4, 0.5, 0.6]] }));
        let (diff1, bounds1, _) = butt_mark_diff(gpu, cat, &o1, state, 1.0);
        let (diff2, bounds2, _) = butt_mark_diff(gpu, cat, &o2, state, 1.0);
        assert_eq!((diff1, bounds1), (diff2, bounds2), "{item} 换色不应改变被遮挡/露出区域");
    }
}

#[test]
fn outline_width_zero_max_and_custom_color() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let quadrupeds: Vec<_> = builtins().into_iter().filter(|c| matches!(c.look, Look::Quadruped(_))).collect();

    // 1. 描边粗细为 0 时，不同描边颜色应产生逐像素完全相同的画面（证明完全无描边残留）。
    let midnight = quadrupeds.iter().find(|c| c.id == "midnight").unwrap();
    let skin = gpu.load(midnight).unwrap();
    let s = State::still(Act::Idle, 0.6, -0.85, 1.6);
    let mut p_white = cat_core::Puppet::new(midnight);
    p_white.set_outline(0.0, Some([1.0, 1.0, 1.0]));
    p_white.snap(&s);
    let mut p_magenta = cat_core::Puppet::new(midnight);
    p_magenta.set_outline(0.0, Some([1.0, 0.0, 1.0]));
    p_magenta.snap(&s);
    let img_w = gpu.image(&p_white.draw(&s), &skin, 1.0).unwrap();
    let img_m = gpu.image(&p_magenta.draw(&s), &skin, 1.0).unwrap();
    assert!(img_w == img_m, "描边粗细为 0 时不应残留任何描边颜色");

    // 2. 自定义描边颜色在描边区域生效。
    let mut p_cyan = cat_core::Puppet::new(midnight);
    p_cyan.set_outline(1.0, Some([0.0, 0.9, 0.9]));
    p_cyan.snap(&s);
    let img_c = gpu.image(&p_cyan.draw(&s), &skin, 1.0).unwrap();
    let cyan_pixels = img_c.pixels().filter(|p| p[3] > 200 && p[0] < 30 && p[1] > 200 && p[2] > 200).count();
    assert!(cyan_pixels > 200, "自定义描边颜色未生效，仅 {cyan_pixels} 像素");

    // 3. 描边调到最粗（2.0）时，全部四足角色在全动作、闲置小动作、四种玩具（小鱼按 0.1 秒取样）及穿满搭配下仍完整且不出 240×220 画布。
    let check_bounds = |img: &RgbaImage, what: &str| {
        let (w, h) = img.dimensions();
        for (x, y, p) in img.enumerate_pixels() {
            let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            assert!(!border || p[3] < 128, "{what} 最粗描边超出画布 ({x},{y})");
        }
        assert_eq!(pieces(img), 1, "{what} 最粗描边身体断开");
    };
    let outfits = full_outfits();
    let toy_samples: [(Toy, &[f32]); 3] = [
        (Toy::Yarn, &[0.15, 0.55, 3.25, 3.55]),
        (Toy::Mouse, &[0.8, 2.95, 3.8, 5.1]),
        (Toy::Feather, &[0.3, 1.1, 2.25, 2.55]),
    ];
    for c in &quadrupeds {
        let skin = gpu.load(c).unwrap();
        let mut puppet = cat_core::Puppet::new(c);
        puppet.set_outline(2.0, None);
        for act in Act::ALL {
            for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                let s = State::still(act, t, heading, 1.6);
                puppet.snap(&s);
                let img = gpu.image(&puppet.draw(&s), &skin, 1.0).unwrap();
                check_bounds(&img, &format!("{} {act:?} t={t} h={heading}", c.id));
            }
        }
        for m in cat_core::IdleMove::ALL {
            for (u, heading) in [(0.38, -0.8), (0.63, PI / 2.0)] {
                let mut s = State::still(Act::Idle, m.duration() * u, heading, 1.6);
                s.idle_move = Some(m);
                puppet.snap(&s);
                let img = gpu.image(&puppet.draw(&s), &skin, 1.0).unwrap();
                check_bounds(&img, &format!("{} {m:?} u={u} h={heading}", c.id));
            }
        }
        for (toy, times) in toy_samples {
            for &t in times {
                for heading in [-2.35f32, -0.8] {
                    let s = State::still_play(toy, t, heading);
                    puppet.snap(&s);
                    let img = gpu.image(&puppet.draw(&s), &skin, 1.0).unwrap();
                    check_bounds(&img, &format!("{} {toy:?} t={t} h={heading}", c.id));
                }
            }
        }
        // 小鱼周期（代表体型 0.1 秒密采，其余 0.2 秒采样，覆盖仰面蹬腿阶段）。
        let fish_step = if matches!(
            c.id.as_str(),
            "midnight" | "bunny" | "fox" | "bear" | "puppy" | "hamster" | "corgi" | "frenchie" | "samoyed" | "husky"
        ) {
            1
        } else {
            2
        };
        for step in (0..=64).step_by(fish_step) {
            let t = step as f32 * 0.1;
            let heading = if (step / fish_step) % 2 == 0 { -2.35 } else { -0.8 };
            let s = State::still_play(Toy::Fish, t, heading);
            puppet.snap(&s);
            let img = gpu.image(&puppet.draw(&s), &skin, 1.0).unwrap();
            check_bounds(&img, &format!("{} Fish t={t:.1} h={heading}", c.id));
        }
    }
    // 穿满衣服的代表体型（含兔子长耳、狐狸蓬尾、熊/仓鼠胖体型及柯基/法斗/萨摩耶/泰迪等代表新狗）在最粗描边下也不出画布。
    for id in ["midnight", "bunny", "fox", "bear", "puppy", "hamster", "corgi", "frenchie", "samoyed", "poodle"] {
        let c = quadrupeds.iter().find(|c| c.id == id).unwrap();
        let skin = gpu.load(c).unwrap();
        for (oi, outfit) in outfits.iter().enumerate() {
            let mut puppet = cat_core::Puppet::new(c);
            puppet.set_outline(2.0, None);
            assert!(puppet.wear(outfit, Wardrobe::builtin()).is_empty());
            for (label, s) in [
                ("idle", State::still(Act::Idle, 0.6, -0.85, 1.6)),
                ("run", State::still(Act::Run, 0.3, -2.3, 1.6)),
                ("sit", State::still(Act::Sit, 0.6, PI / 2.0, 1.6)),
                ("fall", State::still(Act::Fall, 1.4, PI / 2.0, 1.6)),
                ("yarn", State::still_play(Toy::Yarn, 0.55, -0.8)),
                ("mouse", State::still_play(Toy::Mouse, 2.95, -2.35)),
                ("fish_roll", State::still_play(Toy::Fish, 3.2, -2.35)),
                ("fish_roll2", State::still_play(Toy::Fish, 4.1, -0.8)),
                ("feather", State::still_play(Toy::Feather, 2.25, -0.8)),
            ] {
                puppet.snap(&s);
                let img = gpu.image(&puppet.draw(&s), &skin, 1.0).unwrap();
                check_bounds(&img, &format!("{id} outfit#{oi} {label}"));
            }
        }
    }
}

/// 桌宠抬头看上方：各种服装都不断开、不出画布，脸也看得见。可用 GAZE_PREVIEW 存图。
#[test]
fn looking_up_stays_whole_and_in_bounds() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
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

#[test]
fn batch2_sets_and_garments_stay_whole_and_in_bounds() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let all = builtins();
    let wdb = Wardrobe::builtin();
    let check = |c: &Character, o: &Outfit, s: &State, label: &str| {
        let (img, problems) = gpu.dressed(c, o, wdb, s, 1.0).unwrap();
        assert!(problems.is_empty(), "{label}: {problems:?}");
        let (w, h) = img.dimensions();
        for (x, y, p) in img.enumerate_pixels() {
            if (x == 0 || y == 0 || x + 1 == w || y + 1 == h) && p[3] >= 128 {
                panic!("{label} 超出画布 ({x},{y})");
            }
        }
        assert_eq!(pieces(&img), 1, "{label} 身体或服装断开");
    };

    let poses = [
        ("idle_front", State::still(Act::Idle, 0.6, -PI / 2.0, 1.6)),
        ("walk", State::still(Act::Walk, 0.3, -0.4, 1.6)),
        ("run", State::still(Act::Run, 0.2, -2.3, 1.6)),
        ("sit", State::still(Act::Sit, 0.8, -0.95, 1.6)),
        ("sleep", State::still(Act::Sleep, 1.5, -0.8, 1.6)),
        ("pounce", State::still(Act::Pounce, 0.25, -0.5, 1.6)),
        ("stretch", State::still(Act::Stretch, 0.6, -0.3, 1.6)),
        ("eat", State::still(Act::Eat, 0.55, -0.8, 1.6)),
        ("fall", State::still(Act::Fall, 1.4, PI / 2.0, 1.6)),
        ("roll", State::still(Act::Roll, 1.05, -2.3, 1.6)),
        ("yarn", State::still_play(Toy::Yarn, 0.55, -0.8)),
        ("spin", {
            let mut s = State::still(Act::Idle, cat_core::IdleMove::Spin.duration() * 0.45, -PI / 2.0, 1.6);
            s.idle_move = Some(cat_core::IdleMove::Spin);
            s
        }),
    ];

    // 全部 6 套主题套装在猫、兔、柯基、法斗、萨摩耶、泰迪、金毛上覆盖走跑坐趴睡转圈扑伸懒腰喂食追球
    for id in ["marmalade", "bunny", "corgi", "frenchie", "samoyed", "poodle", "golden"] {
        let c = all.iter().find(|c| c.id == id).unwrap();
        for set in cat_core::builtin_sets() {
            for (pname, state) in &poses {
                check(c, &set.outfit, state, &format!("{id} set:{} {pname}", set.id));
            }
        }
    }

    // 全部第二批单品（含 5 款动物头套、大披风、耳包、少女头巾、贝雷帽等）在代表体型上覆盖关键动作
    let batch2_ids = [
        "beret",
        "pearl-turban",
        "maid-headband",
        "bear-hood",
        "bunny-hood",
        "shark-hood",
        "dino-hood",
        "frog-hood",
        "wizard-hat",
        "pirate-hat",
        "musketeer-hat",
        "knight-helm",
        "merchant-cap",
        "eyepatch",
        "earmuffs",
        "maid-collar",
        "maid-dress",
        "pirate-coat",
        "musketeer-tabard",
        "knight-armor",
        "merchant-vest",
        "grand-cloak",
        "wizard-cloak",
        "maid-apron",
        "merchant-pack",
        "maid-shoes",
    ];
    for id in batch2_ids {
        let g = wdb.get(id).unwrap();
        let mut o = Outfit::default();
        o.wear_slot(g.slot, Some(Worn::new(&g.id)), wdb);
        for pid in ["marmalade", "bunny", "corgi", "frenchie", "samoyed", "poodle"] {
            let c = all.iter().find(|c| c.id == pid).unwrap();
            for (pname, state) in [
                ("front", &poses[0].1),
                ("run", &poses[2].1),
                ("sit", &poses[3].1),
                ("sleep", &poses[4].1),
                ("fall", &poses[8].1),
            ] {
                check(c, &o, state, &format!("{pid} item:{id} {pname}"));
            }
        }
    }
}

/// 改毛色验证：未改过及恢复默认逐像素一致；极端深浅毛色下眼睛、闭眼线、张嘴和微笑嘴角仍看得清；
/// 设置 COAT_PREVIEW=<dir> 可输出猫、狗、仓鼠改前改后对比图与深浅毛色对比度检查图。
#[test]
fn coat_customization_pixel_identity_and_extreme_contrast() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let all = builtins();
    let by_id = |id: &str| all.iter().find(|c| c.id == id).unwrap();

    let render_coat = |c: &Character, coat: &[(&str, [f32; 3])], state: &State, scale: f32| {
        let mut puppet = cat_core::Puppet::new(c);
        puppet.set_coat(coat.iter().copied());
        puppet.snap(state);
        let skin = gpu.load(c).unwrap();
        gpu.image(&puppet.draw(state), &skin, scale).unwrap()
    };

    // 1. 未改过毛色以及改后再恢复默认，与直接 still 渲染逐像素完全一致
    let idle = State::still(Act::Idle, 0.6, -0.85, 1.6);
    for id in ["marmalade", "shiba", "hamster", "midnight"] {
        let c = by_id(id);
        let skin = gpu.load(c).unwrap();
        let baseline = gpu.still(c, &skin, &idle, 1.0).unwrap();
        let untouched = render_coat(c, &[], &idle, 1.0);
        assert!(baseline == untouched, "{id} 未改毛色必须与原画面逐像素一致");

        let mut puppet = cat_core::Puppet::new(c);
        puppet.set_coat([("fur", [0.2, 0.4, 0.9])]);
        puppet.set_coat(std::iter::empty());
        puppet.snap(&idle);
        let restored = gpu.image(&puppet.draw(&idle), &skin, 1.0).unwrap();
        assert!(baseline == restored, "{id} 恢复默认后必须与原画面逐像素一致");
    }

    // 2. 极端纯黑与纯白毛色下，面部区域像素与纯底毛色之间有足够多的高对比度五官像素（睁眼/闭眼/开心/晕倒/张嘴）
    let hex_rgb = |h: u32| [((h >> 16) & 255) as f32 / 255., ((h >> 8) & 255) as f32 / 255., (h & 255) as f32 / 255.];
    for (id, coat_hex) in [
        ("marmalade", 0x050505u32),
        ("marmalade", 0xffffffu32),
        ("shiba", 0x050505u32),
        ("shiba", 0xffffffu32),
        ("hamster", 0x050505u32),
        ("hamster", 0xffffffu32),
    ] {
        let c = by_id(id);
        let bg = hex_rgb(coat_hex);
        let overrides = [("fur", bg), ("fur2", bg), ("inner", bg)];
        for (act_name, act, t) in [
            ("open", Act::Idle, 0.6),
            ("closed", Act::Sleep, 1.4),
            ("happy", Act::Purr, 0.5),
            ("dizzy", Act::Fall, 1.2),
            ("meow", Act::Meow, 0.45),
        ] {
            let st = State::still(act, t, -PI / 2.0, 1.6);
            let img = render_coat(c, &overrides, &st, 1.0);
            let fur_px = [
                (bg[0] * 255.).round() as i32,
                (bg[1] * 255.).round() as i32,
                (bg[2] * 255.).round() as i32,
            ];
            let mut puppet = cat_core::Puppet::new(c);
            puppet.set_coat(overrides.iter().copied());
            puppet.snap(&st);
            let Drawing::Rig(rig) = puppet.draw(&st) else { panic!() };
            let cx = rig.head.x.round() as i32;
            let cy = (220.0 - rig.head.y).round() as i32;
            let r = (rig.uniforms.head_c[3] * 0.78).round() as i32;
            let mut contrast_px = 0usize;
            for y in (cy - r).max(0)..(cy + r).min(img.height() as i32) {
                for x in (cx - r).max(0)..(cx + r).min(img.width() as i32) {
                    if (x - cx).pow(2) + (y - cy).pow(2) > r * r {
                        continue;
                    }
                    let p = img.get_pixel(x as u32, y as u32);
                    if p[3] < 240 {
                        continue;
                    }
                    let diff = (p[0] as i32 - fur_px[0]).abs()
                        + (p[1] as i32 - fur_px[1]).abs()
                        + (p[2] as i32 - fur_px[2]).abs();
                    if diff > 140 {
                        contrast_px += 1;
                    }
                }
            }
            assert!(
                contrast_px >= 25,
                "{id} 毛色 #{coat_hex:06X} {act_name} 面部高对比像素过少：{contrast_px}"
            );
        }
    }

    // 3. 可选导出高清真实对比图（猫、狗、仓鼠改前改后 + 极深/极浅毛色面部对比度）
    if let Some(dir) = std::env::var_os("COAT_PREVIEW") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bg_tile = |w: u32, h: u32| RgbaImage::from_pixel(w, h, image::Rgba([250, 245, 238, 255]));
        let scale = 2.0f32;
        let cell_w = (240. * scale) as u32;
        let cell_h = (220. * scale) as u32;

        // 改前改后对比：猫（橘猫->蓝灰美短）、狗（柴犬->黑柴、柯基->奶油柯基）、仓鼠（仓鼠->银狐奶茶）
        let pairs: [(&str, &str, Vec<(&str, u32)>); 4] = [
            ("cat-marmalade", "marmalade", vec![("fur", 0x8F99A6), ("fur2", 0x3F444F), ("inner", 0xF2B3B8)]),
            ("dog-shiba", "shiba", vec![("fur", 0x262930), ("fur2", 0xF2DFC4), ("inner", 0xD9A396)]),
            ("dog-corgi", "corgi", vec![("fur", 0xD9B48C), ("fur2", 0xFBF8F2), ("inner", 0xF6B8BE)]),
            ("hamster", "hamster", vec![("fur", 0xC8B8A8), ("fur2", 0xFBF8F2), ("socks", 0xF6B8BE), ("inner", 0xED808C)]),
        ];
        let mut overview = bg_tile(cell_w * 2, cell_h * pairs.len() as u32);
        let front_pose = State::still(Act::Idle, 0.6, -0.95, 1.6);
        for (row, (tag, id, overrides_hex)) in pairs.iter().enumerate() {
            let c = by_id(id);
            let before = render_coat(c, &[], &front_pose, scale);
            let overrides: Vec<(&str, [f32; 3])> = overrides_hex.iter().map(|&(k, h)| (k, hex_rgb(h))).collect();
            let after = render_coat(c, &overrides, &front_pose, scale);

            let mut pair_img = bg_tile(cell_w * 2, cell_h);
            image::imageops::overlay(&mut pair_img, &before, 0, 0);
            image::imageops::overlay(&mut pair_img, &after, cell_w as i64, 0);
            pair_img.save(dir.join(format!("compare-{tag}.png"))).unwrap();

            image::imageops::overlay(&mut overview, &before, 0, (row as u32 * cell_h) as i64);
            image::imageops::overlay(&mut overview, &after, cell_w as i64, (row as u32 * cell_h) as i64);
        }
        overview.save(dir.join("compare-all.png")).unwrap();

        // 极黑与极白毛色下：睁眼、闭眼、开心、张嘴 4x4 检查图（猫/狗/仓鼠）
        let cases: [(&str, u32); 4] = [
            ("shiba", 0x08080A),
            ("shiba", 0xFFFFFF),
            ("hamster", 0x08080A),
            ("marmalade", 0xFFFFFF),
        ];
        let poses = [
            State::still(Act::Idle, 0.6, -PI / 2.0, 1.6),
            State::still(Act::Sleep, 1.4, -PI / 2.0, 1.6),
            State::still(Act::Purr, 0.5, -PI / 2.0, 1.6),
            State::still(Act::Meow, 0.45, -PI / 2.0, 1.6),
        ];
        let mut contrast_sheet = bg_tile(cell_w * 4, cell_h * cases.len() as u32);
        for (row, &(id, col_hex)) in cases.iter().enumerate() {
            let c = by_id(id);
            let col = hex_rgb(col_hex);
            let ov = [("fur", col), ("fur2", col)];
            for (col_i, st) in poses.iter().enumerate() {
                let tile = render_coat(c, &ov, st, scale);
                image::imageops::overlay(
                    &mut contrast_sheet,
                    &tile,
                    (col_i as u32 * cell_w) as i64,
                    (row as u32 * cell_h) as i64,
                );
            }
        }
        contrast_sheet.save(dir.join("extreme-contrast.png")).unwrap();
    }
}

/// 角色改毛色后，新服装（头套、大披风、女仆裙、围裙、骑士板甲、贝雷帽）自身颜色不跟着变化，
/// 仅露出的毛发部分随之变化。
#[test]
fn custom_coat_color_does_not_tint_batch2_garments() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let cat = builtins().into_iter().find(|c| c.id == "marmalade").unwrap();
    let skin = gpu.load(&cat).unwrap();
    let wdb = Wardrobe::builtin();
    let st = State::still(Act::Idle, 0.6, -0.55, 1.6);
    let render_with = |o: &Outfit, coat: &[(&str, [f32; 3])]| {
        let mut p = cat_core::Puppet::new(&cat);
        p.set_coat(coat.iter().copied());
        assert!(p.wear(o, wdb).is_empty());
        p.snap(&st);
        gpu.image(&p.draw(&st), &skin, 1.5).unwrap()
    };
    let cyan = [("fur", [0.05, 0.85, 0.95]), ("fur2", [0.02, 0.55, 0.75])];
    let mut outfit = Outfit::default();
    outfit.set(Slot::Head, Some(Worn::new("bear-hood")));
    outfit.set(Slot::Body, Some(Worn::new("maid-dress")));
    outfit.set(Slot::Back, Some(Worn::new("grand-cloak")));
    let base = render_with(&outfit, &[]);
    let tinted = render_with(&outfit, &cyan);
    // 深红大披风像素（高红低蓝）与深棕头套像素在改毛色前后应完全一致；而脸部露出的毛发应明显变青。
    let (mut cloak_same, mut cloak_total, mut fur_changed) = (0usize, 0usize, 0usize);
    for (a, b) in base.pixels().zip(tinted.pixels()) {
        if a[3] < 240 || b[3] < 240 {
            continue;
        }
        // 大披风深红（R>110, G<45, B<45）
        if a[0] > 110 && a[1] < 45 && a[2] < 45 {
            cloak_total += 1;
            if a == b {
                cloak_same += 1;
            }
        }
        // 橘毛变青（原 R>200, B<70 -> 现 B>160）
        if a[0] > 200 && a[2] < 70 && b[2] > 160 {
            fur_changed += 1;
        }
    }
    assert!(cloak_total > 200, "未采样到大披风像素：{cloak_total}");
    assert!(
        cloak_same * 100 >= cloak_total * 99,
        "改毛色后新服装自身颜色发生变化：{cloak_same}/{cloak_total}"
    );
    assert!(fur_changed > 200, "改毛色后露出的毛发未变化：{fur_changed}");
}

#[test]
fn long_cloaks_cover_rump_and_seated_tail() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let cat = builtins().into_iter().find(|c| c.id == "marmalade").unwrap();
    // 橘猫正侧面、原尺寸。按区域统计毛色，容许不同显卡的抗锯齿差异。
    let fur = |img: &RgbaImage, x, y, w, h| {
        image::imageops::crop_imm(img, x, y, w, h)
            .to_image()
            .pixels()
            .filter(|p| {
                let [r, g, b, a] = p.0;
                a > 235 && r > 155 && (66..165).contains(&g) && b < 72 && r > g + 70
            })
            .count()
    };
    for cloak in ["wizard-cloak", "grand-cloak"] {
        let mut outfit = Outfit::default();
        outfit.set(Slot::Back, Some(Worn::new(cloak)));
        let render = |act, t| {
            let state = State::still(act, t, 0., 1.6);
            gpu.dressed(&cat, &outfit, Wardrobe::builtin(), &state, 1.).unwrap().0
        };
        let run = render(Act::Run, 3. / 16. / 1.6);
        assert!(fur(&run, 45, 60, 45, 45) > 150, "{cloak} 应保留竖尾");
        assert!(fur(&run, 93, 108, 17, 17) < 10, "{cloak} 臀部露出");
        for act in [Act::Sit, Act::Type] {
            assert!(fur(&render(act, 0.6), 82, 150, 25, 22) < 20, "{cloak} {act:?} 尾尖穿出");
        }
    }
}
