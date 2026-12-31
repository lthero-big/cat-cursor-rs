//! 只画角色所在的范围、跳过远处的骨头之后，画面必须与逐个计算时完全相同；
//! 每帧做的事也不能悄悄变多。
use cat_core::{builtins, Act, Character, Drawing, IdleMove, Look, Outfit, Puppet, Slot, State, Toy, Wardrobe, Worn};
use cat_effects::{render_toy, Canvas, EffectInput, EffectKind, FontSet, RenderTarget, ToyInput, ToyKind};
use cat_render::{Layer, Layers, Offscreen};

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
    let _gpu = one_at_a_time();
    let animals = animals();
    let states = samples();
    let (fast, slow) = (Offscreen::new().unwrap(), Offscreen::with_culling(false).unwrap());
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
    let _gpu = one_at_a_time();
    let (fast, slow) = (Offscreen::new().unwrap(), Offscreen::with_culling(false).unwrap());
    for c in builtins().into_iter().filter(|c| matches!(c.look, Look::Picture(_))) {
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
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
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
                if ["midnight", "bunny", "fox"].contains(&c.id.as_str()) {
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
                if ["midnight", "bunny", "fox"].contains(&c.id.as_str()) {
                    gpu.renderer().counts();
                    gpu.image(&drawing, &skin, 1.0).unwrap();
                    areas.push(gpu.renderer().counts().shaded as f64 / whole);
                }
            }
        }
    }
    let (mean, most) = (areas.iter().sum::<f64>() / areas.len() as f64, areas.iter().cloned().fold(0.0, f64::max));
    println!("骨头 {bones} / 穿满 {dressed_bones}；面积平均 {mean:.3}，最大 {most:.3}");
    assert!(bones <= 44, "没穿衣服最多用了 {bones} 段骨头");
    // 七个部位各穿最复杂的一件，正好用满 `MAX_PRIMS`；其中耳机占 12 段，不戴时没有这部分开销。
    assert!(dressed_bones <= 128, "穿满最多用了 {dressed_bones} 段骨头");
    assert!(mean <= 0.38 && most <= 0.52, "画的面积变大了：平均 {mean:.3}，最大 {most:.3}");
}

/// 玩具和特效与角色一起提交一次，只上传有内容的区域；重复使用贴图。
#[test]
fn small_pictures_share_one_submit_and_upload_only_what_is_visible() {
    let _gpu = one_at_a_time();
    let gpu = Offscreen::new().unwrap();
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

fn samples() -> Vec<State> {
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
    states
}

#[test]
fn compare_sampling() {
    use std::io::Write;
    let _gpu = one_at_a_time();
    let (old, new) = (Offscreen::baseline().unwrap(), Offscreen::new().unwrap());
    let mut total = 0u64;
    let (mut frames, mut changed_frames, mut changed, mut max) = (0, 0, 0u64, 0);
    let mut worst = None;
    let animals = builtins();
    let mut seen = std::collections::BTreeSet::new();
    for (i, state) in samples().iter().enumerate() {
        for (j, outfit) in [
            Outfit::default(),
            heaviest(),
            Outfit::random(Wardrobe::builtin(), i as u64),
            Outfit::random(Wardrobe::builtin(), 1000 + i as u64),
        ]
        .iter()
        .enumerate()
        {
            let c = &animals[(i * 5 + j * 3) % animals.len()];
            seen.insert(&c.id);
            let scale = [0.72, 1.0, 0.5, 1.44][(i / 2 + j) % 4];
            let drawing = posed(c, outfit, state);
            let a = old.image(&drawing, &old.load(c).unwrap(), scale).unwrap();
            let b = new.image(&drawing, &new.load(c).unwrap(), scale).unwrap();
            assert_eq!(a.dimensions(), b.dimensions());
            frames += 1;
            total += u64::from(a.width() * a.height());
            if a == b {
                continue;
            }
            changed_frames += 1;
            let mut peak = 0;
            let mut n = 0;
            for (p, q) in a.pixels().zip(b.pixels()).filter(|(p, q)| p != q) {
                n += 1;
                for k in 0..4 {
                    peak = peak.max(p[k].abs_diff(q[k]));
                }
            }
            changed += n;
            if peak > max {
                max = peak;
                worst = Some((a, b, format!("{} {:?} i={i} outfit={j} scale={scale} pixels={n}", c.id, state.act)));
            }
        }
    }
    writeln!(std::io::stdout(),"sampling {:?} {seen:?} frames={frames} changed_frames={changed_frames} pixels={total} changed={changed} max={max}",new.adapter).unwrap();
    assert_eq!(seen.len(), animals.len());
    if let Some((a, b, label)) = worst {
        let path = std::env::var("DESKPAW_SHOTS")
            .or_else(|_| std::env::var("STUDIO_SHOTS"))
            .unwrap_or_else(|_| "target".into());
        std::fs::create_dir_all(&path).unwrap();
        a.save(format!("{path}/old.png")).unwrap();
        b.save(format!("{path}/new.png")).unwrap();
        panic!("{label}");
    }
}
