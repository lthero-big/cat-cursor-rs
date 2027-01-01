//! 只画角色所在的范围、跳过远处的骨头之后，画面必须与逐个计算时完全相同；
//! 每帧做的事也不能悄悄变多。
use cat_core::{builtins, Act, Character, Drawing, IdleMove, Look, Outfit, Puppet, Slot, State, Toy, Wardrobe, Worn};
use cat_effects::{render_toy, Canvas, EffectInput, EffectKind, FontSet, RenderTarget, ToyInput, ToyKind};
use cat_render::{Layer, Layers};

mod common;
use common::one_at_a_time;

fn animals() -> Vec<Character> {
    builtins().into_iter().filter(|c| matches!(c.look, Look::Quadruped(_))).collect()
}

/// 每个部位里占骨头最多的一件，包括最大的帽子。
fn heaviest() -> Outfit {
    let mut o = Outfit::default();
    for s in Slot::ALL {
        let most = Wardrobe::builtin().in_slot(s).max_by_key(|g| g.shapes.iter().map(|s| s.cost()).sum::<usize>());
        o.set(s, most.map(|g| Worn::new(&g.id)));
    }
    o
}

fn posed(c: &Character, outfit: &Outfit, state: &State) -> Drawing {
    let mut puppet = Puppet::new(c);
    puppet.wear(outfit, Wardrobe::builtin());
    puppet.snap(state);
    puppet.draw(state)
}

/// 每个动作换一个角色、搭配、朝向和缩放，合起来覆盖所有动作 × 多套搭配。
#[test]
fn shortcuts_do_not_change_a_single_pixel() {
    let mut lock = one_at_a_time();
    let animals = animals();
    let states: Vec<State> = Act::ALL
        .into_iter()
        .flat_map(|act| [(0.15, -2.3), (0.55, -0.8), (1.3, 1.5), (2.1, 3.0)].map(|(t, h)| State::still(act, t, h, 1.6)))
        .chain([Toy::Yarn, Toy::Mouse, Toy::Feather, Toy::Fish].into_iter().flat_map(|toy| {
            [(0.4, -2.3), (2.6, -0.8), (3.6, -2.3), (5.2, -0.8)].map(|(t, h)| State::still_play(toy, t, h))
        }))
        .chain(IdleMove::ALL.into_iter().flat_map(|m| {
            [(0.22, -2.35), (0.38, -0.8), (0.55, 0.0), (0.82, -1.57)].map(move |(u, h)| {
                let mut s = State::still(Act::Idle, m.duration() * u, h, 1.6);
                s.idle_move = Some(m);
                s
            })
        }))
        .collect();
    let (fast, slow) = lock.pair();
    for (i, state) in states.iter().enumerate() {
        let outfits = [
            Outfit::default(),
            heaviest(),
            Outfit::random(Wardrobe::builtin(), i as u64),
            Outfit::random(Wardrobe::builtin(), 1000 + i as u64),
        ];
        for (j, outfit) in outfits.iter().enumerate() {
            let c = &animals[(i * 5 + j * 3) % animals.len()];
            let scale = [0.72, 1.0, 0.5, 1.44][(i / 2 + j) % 4];
            let drawing = posed(c, outfit, state);
            let skin = fast.load(c).unwrap();
            let (a, b) = (fast.image(&drawing, &skin, scale), slow.image(&drawing, &skin, scale));
            assert!(a.unwrap() == b.unwrap(), "{} {:?} {scale} {outfit:?}", c.id, state.act);
        }
    }
}

/// 图片角色也只画贴纸和影子所在的范围，画面不变。
#[test]
fn picture_characters_skip_the_empty_part() {
    let mut lock = one_at_a_time();
    let (fast, slow) = lock.pair();
    let mut png = Vec::new();
    let img = image::RgbaImage::from_pixel(64, 64, image::Rgba([90, 180, 95, 255]));
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let sticker = Character {
        id: "custom-picture".into(),
        name: "Sticker".into(),
        word: "POP!".into(),
        accent: [0.9, 0.7, 0.2],
        anchor: cat_core::Anchor { reach: 33.0, scale: 1.0 },
        look: Look::Picture(cat_core::PictureSpec {
            file: "sticker.png".into(),
            png,
            placement: cat_core::Placement::Centered,
            outline: [0.98, 0.98, 0.97],
            outline_width: 1.0,
        }),
        outfit: Outfit::default(),
    };
    for c in [sticker] {
        let (skin, slow_skin) = (fast.load(&c).unwrap(), slow.load(&c).unwrap());
        fast.renderer().counts();
        for (i, act) in Act::ALL.into_iter().enumerate() {
            let scale = [0.72, 1.0, 0.5, 1.44][i % 4];
            let drawing = posed(&c, &Outfit::default(), &State::still(act, 0.6, -0.8, 1.6));
            let (a, b) =
                (fast.image(&drawing, &skin, scale).unwrap(), slow.image(&drawing, &slow_skin, scale).unwrap());
            assert!(a == b, "{} {act:?} {scale}", c.id);
            let share = fast.renderer().counts().shaded as f64 / f64::from(a.width() * a.height());
            assert!(share <= 0.5, "{} {act:?} 画了 {share:.2}", c.id);
        }
    }
}

/// 防止变慢：画角色的面积和骨头数量。上限略高于现值，超过时先确认是否必要，再改这里。
#[test]
fn characters_stay_within_budget() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let whole = 240.0 * 220.0;
    let (mut bones, mut dressed_bones, mut areas) = (0, 0, Vec::new());
    for c in animals() {
        let skin = gpu.load(&c).unwrap();
        for act in Act::ALL {
            for (outfit, most) in [(Outfit::default(), &mut bones), (heaviest(), &mut dressed_bones)] {
                let drawing = posed(&c, &outfit, &State::still(act, 0.6, -0.8, 1.6));
                let Drawing::Rig(rig) = &drawing else { unreachable!() };
                *most = rig.prims.len().max(*most);
                // 只画一部分角色，其余的面积规律相同
                if ["midnight", "bunny", "fox", "corgi", "frenchie", "samoyed"].contains(&c.id.as_str()) {
                    gpu.renderer().counts();
                    gpu.image(&drawing, &skin, 1.0).unwrap();
                    areas.push(gpu.renderer().counts().shaded as f64 / whole);
                }
            }
        }
        for m in IdleMove::ALL {
            let mut s = State::still(Act::Idle, m.duration() * 0.55, -0.8, 1.6);
            s.idle_move = Some(m);
            for (outfit, most) in [(Outfit::default(), &mut bones), (heaviest(), &mut dressed_bones)] {
                let drawing = posed(&c, &outfit, &s);
                let Drawing::Rig(rig) = &drawing else { unreachable!() };
                *most = rig.prims.len().max(*most);
                if ["midnight", "bunny", "fox", "corgi", "frenchie", "samoyed"].contains(&c.id.as_str()) {
                    gpu.renderer().counts();
                    gpu.image(&drawing, &skin, 1.0).unwrap();
                    areas.push(gpu.renderer().counts().shaded as f64 / whole);
                }
            }
        }
    }
    let (mean, most) = (areas.iter().sum::<f64>() / areas.len() as f64, areas.iter().cloned().fold(0.0, f64::max));
    // 防止裙摆/披风类垂坠形状越加越多：每件服装最多 1 个，单帧最多 2 个（body + back），面积仍在上限内。
    const MAX_DRAPES: usize = 2;
    let mut max_drapes = 0usize;
    let mut drape_combo = heaviest();
    drape_combo.set(Slot::Body, Some(Worn::new("maid-dress")));
    drape_combo.set(Slot::Back, Some(Worn::new("grand-cloak")));
    let mut drape_areas = Vec::new();
    for g in Wardrobe::builtin().items() {
        let n = g.shapes.iter().filter(|s| matches!(s, cat_core::Shape::Drape { .. })).count();
        assert!(n <= 1, "{} 有 {n} 个垂坠形状，单件上限为 1", g.id);
    }
    for c in animals() {
        let skin = gpu.load(&c).unwrap();
        for act in Act::ALL {
            let drawing = posed(&c, &drape_combo, &State::still(act, 0.6, -0.8, 1.6));
            let Drawing::Rig(rig) = &drawing else { unreachable!() };
            let active = rig.uniforms.drapes.iter().filter(|d| d.top[3] > 0.0).count();
            max_drapes = max_drapes.max(active);
            if ["midnight", "bunny", "fox", "corgi", "frenchie", "samoyed"].contains(&c.id.as_str()) {
                gpu.renderer().counts();
                gpu.image(&drawing, &skin, 1.0).unwrap();
                drape_areas.push(gpu.renderer().counts().shaded as f64 / whole);
            }
        }
    }
    let drape_mean = drape_areas.iter().sum::<f64>() / drape_areas.len() as f64;
    let drape_most = drape_areas.iter().cloned().fold(0.0, f64::max);
    println!(
        "骨头 {bones} / 穿满 {dressed_bones}；面积平均 {mean:.3}，最大 {most:.3}；垂坠上限 {max_drapes}/{MAX_DRAPES}（平均 {drape_mean:.3}，最大 {drape_most:.3}）"
    );
    assert!(bones <= 44, "没穿衣服最多用了 {bones} 段骨头");
    // 七个部位各穿最复杂的一件，正好用满 `MAX_PRIMS`；其中耳机占 12 段，不戴时没有这部分开销。
    assert!(dressed_bones <= 128, "穿满最多用了 {dressed_bones} 段骨头");
    assert!(max_drapes <= MAX_DRAPES, "单帧垂坠形状超过上限：{max_drapes} > {MAX_DRAPES}");
    assert!(mean <= 0.38 && most <= 0.52, "画的面积变大了：平均 {mean:.3}，最大 {most:.3}");
    assert!(drape_mean <= 0.38 && drape_most <= 0.52, "垂坠搭配面积超标：平均 {drape_mean:.3}，最大 {drape_most:.3}");
}

/// 穿新形状（头套、连续上衣、裙摆、披风）时，省略计算前后的画面逐像素一致。
#[test]
fn new_shape_outfits_cull_pixel_identical() {
    let mut lock = one_at_a_time();
    let (fast, slow) = lock.pair();
    let all = animals();
    let combo = |ids: &[&str]| {
        let mut o = Outfit::default();
        for id in ids {
            let g = Wardrobe::builtin().get(id).unwrap();
            o.set(g.slot, Some(Worn::new(&g.id)));
        }
        o
    };
    let outfits = [
        combo(&["bear-hood", "grand-cloak"]),
        combo(&["shark-hood", "wizard-cloak"]),
        combo(&["maid-headband", "maid-collar", "maid-dress", "maid-apron", "maid-shoes"]),
        combo(&["knight-helm", "knight-armor"]),
        combo(&["pirate-hat", "eyepatch", "pirate-coat"]),
        combo(&["merchant-cap", "merchant-vest", "merchant-pack"]),
        combo(&["pearl-turban", "maid-apron"]),
    ];
    let breeds = ["marmalade", "bunny", "corgi", "samoyed", "frenchie", "poodle", "golden"];
    let states = [
        State::still(Act::Idle, 0.6, -std::f32::consts::FRAC_PI_2, 1.6),
        State::still(Act::Idle, 0.6, -0.06, 1.6),
        State::still(Act::Sit, 0.6, -0.9, 1.6),
        State::still(Act::Sleep, 1.2, -0.8, 1.6),
        State::still(Act::Run, 0.35, -0.2, 1.6),
        State::still(Act::Roll, 0.45, -0.5, 1.6),
        State::still(Act::Pounce, 0.35, -0.35, 1.6),
        State::still(Act::Stretch, 0.6, -0.2, 1.6),
    ];
    for (i, outfit) in outfits.iter().enumerate() {
        for (j, st) in states.iter().enumerate() {
            let pid = breeds[(i + j) % breeds.len()];
            let c = all.iter().find(|c| c.id == pid).unwrap();
            let drawing = posed(c, outfit, st);
            let skin = fast.load(c).unwrap();
            assert!(
                fast.image(&drawing, &skin, 1.0).unwrap() == slow.image(&drawing, &skin, 1.0).unwrap(),
                "{pid} {:?} outfit #{i}",
                st.act
            );
        }
    }
}

/// 头套开口以外（背面头部区域）不漏毛色。
#[test]
fn hood_covers_head_without_fur_leak_outside_face() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let cat = animals().into_iter().find(|c| c.id == "marmalade").unwrap();
    let skin = gpu.load(&cat).unwrap();
    let mut o = Outfit::default();
    o.set(Slot::Head, Some(Worn::new("bear-hood")));
    // 纯背面视角：脸部开口完全背向镜头，头顶与后脑应无橘猫毛色渗出。
    let st = State::still(Act::Idle, 0.6, std::f32::consts::FRAC_PI_2, 1.6);
    let drawing = posed(&cat, &o, &st);
    let Drawing::Rig(rig) = &drawing else { unreachable!() };
    let img = gpu.image(&drawing, &skin, 2.0).unwrap();
    // 头部中心以上的上半头区域（避开颈部与竖起尾巴中线 x 居中 14px）
    let head_cy = ((220.0 - rig.head.y) * 2.0) as u32;
    let head_cx = (rig.head.x * 2.0) as u32;
    let mut orange_leaks = 0usize;
    for y in head_cy.saturating_sub(34)..head_cy.saturating_sub(4) {
        for x in head_cx.saturating_sub(40)..(head_cx + 40).min(img.width()) {
            // 跳过中线竖直尾巴区域
            if x.abs_diff(head_cx) <= 14 {
                continue;
            }
            let p = img.get_pixel(x, y).0;
            // 橘猫毛色（高红低蓝、且明显偏橙而非深棕头套）
            if p[3] > 220 && p[0] > 205 && p[1] > 105 && p[2] < 65 {
                orange_leaks += 1;
            }
        }
    }
    assert_eq!(orange_leaks, 0, "小熊头套背面头部漏出 {orange_leaks} 个橘毛像素");
}

/// 上衣在坐姿与斜前视角下应完整覆盖肩部与上臂，胸肩不漏毛。
#[test]
fn coat_covers_shoulders_without_fur_leak() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let cat = animals().into_iter().find(|c| c.id == "marmalade").unwrap();
    let skin = gpu.load(&cat).unwrap();
    let mut dress = Outfit::default();
    dress.set(Slot::Body, Some(Worn::new("maid-dress")));
    // 坐姿：旧版曾在此姿势胸口与肩臂漏出一大片橙色
    let st = State::still(Act::Sit, 0.6, -std::f32::consts::FRAC_PI_2 + 0.45, 1.6);
    let bare_d = posed(&cat, &Outfit::default(), &st);
    let dress_d = posed(&cat, &dress, &st);
    let Drawing::Rig(rig) = &dress_d else { unreachable!() };
    let bare_img = gpu.image(&bare_d, &skin, 2.0).unwrap();
    let dress_img = gpu.image(&dress_d, &skin, 2.0).unwrap();
    // 胸口与上臂带：头底下方 4..34px 区域
    let head_bot = ((220.0 - (rig.head.y - rig.uniforms.head_c[3])) * 2.0) as u32;
    let cx = (rig.head.x * 2.0) as u32;
    let (mut bare_orange, mut still_orange) = (0usize, 0usize);
    let is_orange = |p: [u8; 4]| p[3] > 220 && p[0] > 200 && p[1] > 100 && p[2] < 70;
    for y in (head_bot + 4)..(head_bot + 34).min(bare_img.height()) {
        for x in cx.saturating_sub(26)..(cx + 26).min(bare_img.width()) {
            if is_orange(bare_img.get_pixel(x, y).0) {
                bare_orange += 1;
                if is_orange(dress_img.get_pixel(x, y).0) {
                    still_orange += 1;
                }
            }
        }
    }
    assert!(bare_orange > 100, "采样区域未命中胸肩（bare_orange={bare_orange}）");
    assert!(
        still_orange * 20 <= bare_orange,
        "坐姿女仆连衣裙胸肩区域仍漏毛：{still_orange}/{bare_orange}"
    );
}

/// 玩具和特效与角色一起提交一次，只上传有内容的区域；重复使用贴图。
#[test]
fn small_pictures_share_one_submit_and_upload_only_what_is_visible() {
    let mut lock = one_at_a_time();
    let gpu = lock.fast();
    let cat = &builtins()[0];
    let skin = gpu.load(cat).unwrap();
    let drawing = posed(cat, &Outfit::default(), &State::still(Act::LeftPaw, 0.2, -0.8, 1.6));
    let scale = 1.44;
    let target = RenderTarget::new(scale);
    let (mut toy_canvas, mut paw_canvas, mut layers) = (Canvas::default(), Canvas::default(), Layers::default());
    gpu.renderer().counts();
    for n in 0..3 {
        let toy = ToyInput { toy: ToyKind::Feather, elapsed: n as f32, ..Default::default() };
        let paw = EffectInput { kind: EffectKind::LeftPaw, elapsed: 0.2, ..Default::default() };
        layers.clear();
        for p in [toy_canvas.toy(&toy, target), paw_canvas.effect(&paw, &FontSet::new(), target)] {
            let p = p.unwrap();
            layers.add(gpu.renderer(), Layer { data: p.data, width: p.width, rect: p.rect, at: [0, 0], behind: false });
        }
        let picture = gpu.image_with(&drawing, &skin, scale, &layers).unwrap();
        let counts = gpu.renderer().counts();
        println!("{counts:?}");
        assert_eq!((counts.submits, counts.draws), (1, 3), "角色和两张小图应一次提交");
        assert_eq!(counts.textures, if n == 0 { 2 } else { 0 }, "贴图应重复使用");
        let two_wholes = 2 * u64::from(picture.width() * picture.height()) * 4;
        assert!(counts.uploaded * 3 < two_wholes, "上传了 {} 字节", counts.uploaded);

        // 与整张上传的画面相同
        let mut whole = Layers::default();
        for i in [render_toy(&toy, target), cat_effects::render_effect(&paw, &FontSet::new(), target)] {
            let rect = [0, 0, i.width, i.height];
            whole.add(gpu.renderer(), Layer { data: &i.data, width: i.width, rect, at: [0, 0], behind: false });
        }
        assert!(picture == gpu.image_with(&drawing, &skin, scale, &whole).unwrap());
        assert!(picture != gpu.image(&drawing, &skin, scale).unwrap(), "小图应该看得见");
        gpu.renderer().counts();
    }

    // 伸出画面的部分剪掉，完全在外面的不画。
    let red = [255u8, 0, 0, 255].repeat(64);
    let rect = [0, 0, 8, 8];
    layers.clear();
    layers.add(gpu.renderer(), Layer { data: &red, width: 8, rect, at: [-4, -4], behind: false });
    layers.add(gpu.renderer(), Layer { data: &red, width: 8, rect, at: [9999, 0], behind: false });
    let picture = gpu.image_with(&drawing, &skin, scale, &layers).unwrap();
    assert_eq!(picture.pixels().filter(|p| p.0 == [255, 0, 0, 255]).count(), 16);

    // 垫在下面的只出现在角色没有挡住的地方。
    let bare = gpu.image(&drawing, &skin, 1.0).unwrap();
    let red = [255u8, 0, 0, 255].repeat(240 * 220);
    layers.clear();
    layers.add(gpu.renderer(), Layer { data: &red, width: 240, rect: [0, 0, 240, 220], at: [0, 0], behind: true });
    let under = gpu.image_with(&drawing, &skin, 1.0, &layers).unwrap();
    for (a, b) in bare.pixels().zip(under.pixels()).filter(|(a, _)| a[3] == 0 || a[3] == 255) {
        assert_eq!(b.0, if a[3] == 0 { [255, 0, 0, 255] } else { a.0 });
    }
}
