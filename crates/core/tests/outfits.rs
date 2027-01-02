use cat_core::{math::PI, quadruped::*, *};
use serde_json::{json, Value};

const BEANIE: &str = include_str!("../outfits/14-beanie.json");

fn load(json: &str) -> Result<Garment, String> {
    Garment::parse("test.json", json.as_bytes()).map_err(|e| e.to_string())
}
fn broken(change: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(BEANIE).unwrap();
    change(&mut v);
    load(&v.to_string()).expect_err("应当报错")
}
fn animals() -> Vec<Character> {
    builtins().into_iter().filter(|c| matches!(c.look, Look::Quadruped(_))).collect()
}
fn rig_characters() -> Vec<Character> {
    builtins().into_iter().filter(|c| matches!(c.look, Look::Quadruped(_) | Look::Biped(_))).collect()
}
fn frame(c: &Character, o: &Outfit, s: &State) -> RigFrame {
    let mut p = Puppet::new(c);
    assert_eq!(p.wear(o, Wardrobe::builtin()), Vec::<String>::new());
    p.snap(s);
    let Drawing::Rig(f) = p.draw(s) else { panic!() };
    *f
}
/// 每个部位都穿上占形状最多的一件。
fn fullest() -> Outfit {
    let mut o = Outfit::default();
    for s in Slot::ALL {
        let cost = |g: &&Garment| g.shapes.iter().map(Shape::cost).sum::<usize>();
        o.set(s, Wardrobe::builtin().in_slot(s).max_by_key(cost).map(|g| Worn::new(&g.id)));
    }
    o
}

#[test]
fn every_planned_garment_is_there() {
    let count = Slot::ALL.map(|s| Wardrobe::builtin().in_slot(s).count());
    assert_eq!(count, [17, 4, 3, 4, 8, 6, 4]);
}

#[test]
fn default_outfits_exist() {
    for c in builtins() {
        let problems = Puppet::new(&c).wear(&c.outfit, Wardrobe::builtin());
        assert!(problems.is_empty(), "{}：{problems:?}", c.id);
    }
}

#[test]
fn six_garments_fit_the_limit_in_every_move() {
    let (outfit, mut most) = (fullest(), 0);
    for c in rig_characters() {
        for act in Act::ALL {
            for i in 0..12 {
                let f = frame(&c, &outfit, &State::still(act, i as f32 * 0.21, i as f32 * PI / 6.0, 1.6));
                most = most.max(f.prims.len());
                let numbers: &[f32] = bytemuck::cast_slice(&f.prims);
                assert!(numbers.iter().all(|x| x.is_finite()), "{} {act:?}", c.id);
            }
        }
    }
    assert!(most <= MAX_PRIMS && most > 100, "最多 {most} 个形状");
    let state = State::still(Act::Idle, 0.5, 0.0, 1.6);
    for c in animals() {
        let bare = frame(&c, &Outfit::default(), &state).prims.len();
        let full = frame(&c, &outfit, &state).prims.len();
        let Look::Quadruped(spec) = &c.look else { unreachable!() };
        assert_eq!(spec.bare_prims(), bare, "{} bare_prims 应与实际绘制一致", c.id);
        assert_eq!(c.max_prims(Wardrobe::builtin()), full, "{} max_prims 应与穿满一致", c.id);
    }
}

/// 部位编号，与着色器一致。
const PAW: f32 = 7.0;
const CLOTH: f32 = 10.0;

#[test]
fn shoes_stay_on_all_four_feet() {
    let mut o = Outfit::default();
    o.set(Slot::Feet, Some(Worn::new("sneakers")));
    for mut c in animals() {
        c.outfit = Outfit::default();
        for act in Act::ALL {
            for i in 0..12 {
                let f = frame(&c, &o, &State::still(act, i as f32 * 0.21, i as f32, 1.6));
                let paws: Vec<_> = f.prims.iter().filter(|p| p.info[0] == PAW).collect();
                let shoes: Vec<_> = f.prims.iter().filter(|p| p.info[0] == CLOTH).collect();
                assert_eq!((paws.len(), shoes.len()), (4, 4));
                for (p, s) in paws.iter().zip(shoes) {
                    for (x, y) in [(p.a, s.a), (p.b, s.b)] {
                        let gap = (0..3).map(|k| (x[k] - y[k]).powi(2)).sum::<f32>().sqrt();
                        // 离得够近、又更粗，脚就完全包在鞋里
                        assert!(gap < 2.0 && y[3] > x[3], "{} {act:?}：鞋子离脚 {gap}", c.id);
                    }
                }
            }
        }
    }
}

#[test]
fn each_slot_has_its_own_colour() {
    let c = &animals()[0];
    let s = State::still(Act::Walk, 0.3, -2.3, 1.6);
    let plain = frame(c, &fullest(), &s);
    let mut touched = vec![0; plain.prims.len()];
    for slot in Slot::ALL {
        let mut o = fullest();
        let mut w = o.get(slot).unwrap().clone();
        w.colors = vec![[0.1, 0.2, 0.3], [0.3, 0.2, 0.1]];
        o.set(slot, Some(w));
        let f = frame(c, &o, &s);
        for (i, (a, b)) in plain.prims.iter().zip(&f.prims).enumerate() {
            assert_eq!((a.a, a.b, a.info), (b.a, b.b, b.info), "改颜色不该改变形状");
            touched[i] += (a.color != b.color) as i32;
        }
        let paint = plain.uniforms.paint != f.uniforms.paint;
        assert!(slot != Slot::Body || paint);
        assert!(paint || plain.prims != f.prims, "{slot:?} 的颜色没有变化");
    }
    assert!(touched.iter().all(|t| *t <= 1), "有形状被两个部位同时改了颜色");
    let clothes = plain.prims.iter().zip(&touched).filter(|(p, _)| p.info[0] == 10.0 || p.info[0] == 11.0);
    assert!(clothes.into_iter().all(|(_, t)| *t == 1), "有服装改不了颜色");
}

#[test]
fn boots_go_over_sleeves() {
    let c = &animals()[0];
    let mut o = Outfit::default();
    o.set(Slot::Body, Some(Worn::new("sweater")));
    o.set(Slot::Feet, Some(Worn::new("rain-boots")));
    let paint = frame(c, &o, &State::default()).uniforms.paint;
    let forearm = 4;
    assert!(paint[forearm].color[3] == 1.0 && paint[forearm + 7].color[3] == 1.0, "袖子和靴筒应各自保留");
}

#[test]
fn outfits_survive_saving() {
    for seed in 0..200 {
        let o = Outfit::random(Wardrobe::builtin(), seed);
        assert_eq!(Outfit::parse("x", o.to_json().to_string().as_bytes()).unwrap(), o);
    }
    let empty = Outfit::default();
    assert_eq!(Outfit::parse("x", empty.to_json().to_string().as_bytes()).unwrap(), empty);
}

fn test_picture() -> Character {
    Character {
        id: "sticker".into(),
        name: "Sticker".into(),
        category: Category::Custom,
        word: "POP!".into(),
        voice: None,
        purr: None,
        accent: [230.0 / 255.0, 179.0 / 255.0, 51.0 / 255.0],
        anchor: Anchor { reach: 33.0, scale: 1.0 },
        look: Look::Picture(PictureSpec {
            file: "sticker.png".into(),
            png: b"\x89PNG\r\n\x1a\nfake".to_vec(),
            placement: Placement::Centered,
            outline: [250.0 / 255.0, 250.0 / 255.0, 247.0 / 255.0],
            outline_width: 1.0,
        }),
        outfit: Outfit::default(),
    }
}

#[test]
fn characters_survive_saving() {
    let png = b"\x89PNG\r\n\x1a\nfake";
    let mut all = builtins();
    all.push(test_picture());
    for (i, mut c) in all.into_iter().enumerate() {
        for changed in [false, true] {
            if changed {
                c.outfit = Outfit::random(Wardrobe::builtin(), i as u64);
                if let Look::Quadruped(s) = &mut c.look {
                    s.coat.fur = [1.0, 0.2, 0.4];
                    s.coat.fur2 = [0.0, 0.2, 0.6];
                    s.coat.pattern = Pattern::Spots;
                    s.eyes.color = [0.2, 0.8, 0.4];
                    // 正好取到允许范围的两端
                    (s.eyes.pupil_size, s.eyes.size, s.ears.size) = (1.0, 0.3, 0.2);
                } else if let Look::Biped(s) = &mut c.look {
                    s.coat.fur = [1.0, 0.8, 0.2];
                    s.coat.fur2 = [0.8, 0.6, 0.2];
                    s.coat.pattern = Pattern::Feather;
                    s.eyes.color = [0.2, 0.2, 0.2];
                    (s.eyes.pupil_size, s.eyes.size) = (1.0, 0.3);
                }
            }
            let text = c.to_json().to_string();
            let back = Character::parse("x", text.as_bytes(), |_| Ok(png.to_vec())).unwrap();
            assert_eq!(back, c, "{text}");
        }
    }
}

#[test]
fn random_is_repeatable_varied_and_leaves_the_coat_alone() {
    let w = Wardrobe::builtin();
    let all: Vec<_> = (0..300).map(|s| Outfit::random(w, s)).collect();
    assert!((0..300).all(|s| Outfit::random(w, s) == all[s as usize]));
    assert!(all.iter().all(|o| !o.is_empty()));
    for g in w.items() {
        assert!(all.iter().any(|o| o.get(g.slot).is_some_and(|x| x.item == g.id)), "{} 从没出现", g.id);
    }
    for s in Slot::ALL {
        assert!(all.iter().any(|o| o.get(s).is_none()), "{s:?} 从没空过");
    }
    assert!(Outfit::random(&Wardrobe::default(), 1).is_empty());
}

#[test]
fn unknown_or_misplaced_items_are_reported_and_skipped() {
    let c = &animals()[0];
    let mut o = Outfit::default();
    o.set(Slot::Head, Some(Worn::new("crown")));
    o.set(Slot::Eyes, Some(Worn::new("beanie")));
    o.set(Slot::Neck, Some(Worn::new("collar")));
    let mut p = Puppet::new(c);
    let problems = p.wear(&o, Wardrobe::builtin());
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].contains("crown") && problems[1].contains("eyes"));
    let Drawing::Rig(f) = p.draw(&State::default()) else { panic!() };
    assert_eq!(f.prims.iter().filter(|p| p.info[0] >= CLOTH).count(), 11, "项圈仍应穿上");
    // 图片角色不能换装，也不出错
    assert!(Puppet::new(&test_picture()).wear(&o, Wardrobe::builtin()).is_empty());
}

#[test]
fn errors_name_the_file_and_field() {
    let cases: [(String, &str); 14] = [
        (broken(|v| v["slot"] = json!("tail")), "slot 应为以下之一：head、eyes、ears、neck、body、back、feet"),
        (broken(|v| v["colors"] = json!([])), "colors 应为 1 到 2 个颜色"),
        (broken(|v| v["colors"][1] = json!("red")), "colors[1] 应为六位颜色"),
        (broken(|v| v["colors"] = json!(["D8392F"])), "shapes[0].color 用了辅色"),
        (broken(|v| v["shapes"] = json!([])), "shapes 应为至少有一项的列表"),
        (broken(|v| v["shapes"][0]["color"] = json!(3)), "shapes[0].color 应为"),
        (broken(|v| v["shapes"][0]["color"] = json!(1.5)), "shapes[0].color 应为"),
        (broken(|v| v["shapes"][1]["from"] = json!([1, 2])), "shapes[1].from 应为 3 个数字"),
        (broken(|v| v["shapes"][1]["from"][2] = json!("up")), "shapes[1].from[2] 应为 -60 到 60"),
        (broken(|v| v["shapes"][0]["type"] = json!("cube")), "shapes[0].type 应为以下之一：capsule、ring、paint"),
        (broken(|v| v["shapes"][0]["mirror"] = json!(true)), "最多 15 个"),
        (broken(|v| v["shapes"][0]["colour"] = json!(1)), "shapes[0].colour 是不认识的字段"),
        (
            broken(|v| v["shapes"][0] = json!({"type": "paint", "on": "torso", "from": 0, "to": 1, "color": 1})),
            "slot 只能是 body 或 feet",
        ),
        (broken(|v| v["schema_version"] = json!(2)), "schema_version 应为 1，实际是 2"),
    ];
    for (error, want) in cases {
        assert!(error.contains(want), "“{error}”里没有“{want}”");
        assert!(error.contains("test.json"));
    }
}

#[test]
fn garbage_never_panics() {
    for i in 0..BEANIE.trim_end().len() {
        if BEANIE.is_char_boundary(i) {
            assert!(load(&BEANIE[..i]).is_err());
        }
    }
    let v: Value = serde_json::from_str(BEANIE).unwrap();
    for bad in [json!(null), json!([]), json!({}), json!([{}]), json!(-1e300), json!(true), json!("x")] {
        for key in v.as_object().unwrap().keys() {
            let mut w = v.clone();
            w[key] = bad.clone();
            let _ = load(&w.to_string());
        }
        for key in v["shapes"][0].as_object().unwrap().keys() {
            let mut w = v.clone();
            w["shapes"][0][key] = bad.clone();
            let _ = load(&w.to_string());
        }
        let _ = Outfit::parse("x", json!({"schema_version": 1, "head": bad}).to_string().as_bytes());
    }
}

#[test]
fn a_new_garment_only_needs_a_file() {
    let dir = std::env::temp_dir().join(format!("cat-core-outfits-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let hat = BEANIE.replace("\"beanie\"", "\"party-hat\"");
    std::fs::write(dir.join("a.json"), &hat).unwrap();
    std::fs::write(dir.join("b.json"), "{").unwrap();
    std::fs::write(dir.join("c.json"), &hat).unwrap();
    std::fs::write(dir.join("d.json"), BEANIE).unwrap();
    let mut w = Wardrobe::builtin().clone();
    let bad = w.load_dir(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let files: Vec<_> = bad.iter().map(|e| e.file.as_str()).collect();
    assert_eq!(files, ["b.json", "c.json", "d.json"], "坏文件和重复的 id 都要报告：{bad:?}");
    let mut o = Outfit::default();
    o.set(Slot::Head, Some(Worn::new("party-hat")));
    assert!(Puppet::new(&animals()[0]).wear(&o, &w).is_empty());
}

#[test]
fn old_outfit_without_ears_loads_as_unworn() {
    let legacy = json!({
        "schema_version": 1,
        "head": { "item": "cap", "colors": ["3E8EDE", "2F4B8F"] },
        "eyes": { "item": "sunglasses" },
        "neck": { "item": "collar" },
        "body": { "item": "sweater" },
        "back": { "item": "cape" },
        "feet": { "item": "sneakers" }
    });
    let o = Outfit::parse("legacy.json", legacy.to_string().as_bytes()).unwrap();
    assert_eq!(o.get(Slot::Ears), None);
    assert_eq!(o.get(Slot::Head).map(|w| w.item.as_str()), Some("cap"));
    assert_eq!(o.get(Slot::Feet).map(|w| w.item.as_str()), Some("sneakers"));
    assert!(Puppet::new(&animals()[0]).wear(&o, Wardrobe::builtin()).is_empty());
}

#[test]
fn earphones_support_independent_primary_and_secondary_colors() {
    let c = &animals()[0];
    let s = State::still(Act::Idle, 0.6, -1.9, 1.6);
    for id in ["headphones", "earbuds"] {
        let g = Wardrobe::builtin().get(id).unwrap();
        assert_eq!(g.slot, Slot::Ears);
        assert_eq!(g.colors.len(), 2, "{id} 应同时具备主色和辅色");

        let mut base = Outfit::default();
        base.set(Slot::Ears, Some(Worn::new(id)));
        let f_base = frame(c, &base, &s);

        let mut p_only = Outfit::default();
        p_only.set(Slot::Ears, Some(Worn { item: id.into(), colors: vec![[0.8, 0.2, 0.4], g.colors[1]] }));
        let f_p = frame(c, &p_only, &s);

        let mut s_only = Outfit::default();
        s_only.set(Slot::Ears, Some(Worn { item: id.into(), colors: vec![g.colors[0], [0.2, 0.8, 0.4]] }));
        let f_s = frame(c, &s_only, &s);

        let changed_p = f_base.prims.iter().zip(&f_p.prims).filter(|(a, b)| a.color != b.color).count();
        let changed_s = f_base.prims.iter().zip(&f_s.prims).filter(|(a, b)| a.color != b.color).count();
        assert!(changed_p > 0, "{id} 修改主色没有生效");
        assert!(changed_s > 0, "{id} 修改辅色没有生效");

        // 存档往返
        let back = Outfit::parse("x", p_only.to_json().to_string().as_bytes()).unwrap();
        assert_eq!(back, p_only);
    }
}

#[test]
fn random_ears_rate_is_modest() {
    let w = Wardrobe::builtin();
    let total = 400u64;
    let all: Vec<_> = (0..total).map(|s| Outfit::random(w, s)).collect();
    let ears_count = all.iter().filter(|o| o.get(Slot::Ears).is_some()).count();
    let head_count = all.iter().filter(|o| o.get(Slot::Head).is_some()).count();
    assert!(ears_count > 0 && ears_count < head_count, "耳机出现 {ears_count}/{total}，头部出现 {head_count}/{total}");
}

/// 点到 3D 胶囊表面的有符号距离（> 0 表示严格在胶囊外部）。
fn capsule_sdf(p: [f32; 3], a: [f32; 4], b: [f32; 4]) -> f32 {
    let ba = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let pa = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let l2 = ba[0] * ba[0] + ba[1] * ba[1] + ba[2] * ba[2];
    let t = if l2 > 1e-6 { ((pa[0] * ba[0] + pa[1] * ba[1] + pa[2] * ba[2]) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let dx = pa[0] - ba[0] * t;
    let dy = pa[1] - ba[1] * t;
    let dz = pa[2] - ba[2] * t;
    let r = a[3] * (1.0 - t) + b[3] * t;
    (dx * dx + dy * dy + dz * dz).sqrt() - r
}

#[test]
fn headphone_band_stays_outside_head_and_ears_for_every_character() {
    const HEAD: f32 = 2.0;
    const EAR: f32 = 8.0;
    let mut o = Outfit::default();
    o.set(Slot::Ears, Some(Worn::new("headphones")));
    let s = State::still(Act::Idle, 0.6, -1.65, 1.6);

    for mut c in animals() {
        c.outfit = Outfit::default();
        let f = frame(&c, &o, &s);
        let head = f.prims.iter().find(|p| p.info[0] == HEAD).expect("应有头部图元");
        let ears: Vec<_> = f.prims.iter().filter(|p| p.info[0] == EAR).collect();
        // 头戴式耳机的 6 段头梁（主色且半径小于耳罩外壳）
        let band: Vec<_> = f.prims.iter().filter(|p| p.info[0] == CLOTH && p.a[3] < 4.0 && p.b[3] < 4.0).collect();
        assert_eq!(band.len(), 6, "{} 头梁段数异常", c.id);

        // 左右两半在头顶相连，且各自与下一段首尾连续
        let gap =
            |u: [f32; 4], v: [f32; 4]| ((u[0] - v[0]).powi(2) + (u[1] - v[1]).powi(2) + (u[2] - v[2]).powi(2)).sqrt();
        assert!(gap(band[0].a, band[1].a) < 1e-2, "{} 头梁顶部左右未闭合", c.id);
        for side in 0..2 {
            assert!(gap(band[side].b, band[2 + side].a) < 1e-2, "{} 头梁第 1-2 段断开", c.id);
            assert!(gap(band[2 + side].b, band[4 + side].a) < 1e-2, "{} 头梁第 2-3 段断开", c.id);
        }

        // 每段头梁的中心线必须全程位于头部表面与耳朵表面之外，防止埋入头内或被耳根截断
        for (idx, seg) in band.iter().enumerate() {
            for k in 0..=16 {
                let t = k as f32 / 16.0;
                let pt = [
                    seg.a[0] + (seg.b[0] - seg.a[0]) * t,
                    seg.a[1] + (seg.b[1] - seg.a[1]) * t,
                    seg.a[2] + (seg.b[2] - seg.a[2]) * t,
                ];
                let dh = capsule_sdf(pt, head.a, head.b);
                assert!(dh > 0.0, "{} 头梁第 {idx} 段 t={t:.2} 埋入头部（距表面 {dh:.2}）", c.id);
                for (ei, ear) in ears.iter().enumerate() {
                    let de = capsule_sdf(pt, ear.a, ear.b);
                    assert!(de > 0.0, "{} 头梁第 {idx} 段 t={t:.2} 埋入耳朵 {ei}（距表面 {de:.2}）", c.id);
                }
            }
        }
    }
}

#[test]
fn glasses_temples_stay_outside_head_for_every_character() {
    const HEAD: f32 = 2.0;
    let s = State::still(Act::Idle, 0.6, -2.35, 1.6);
    let temple_dists = |c: &Character, item: &str| -> (f32, f32, f32) {
        let mut c = c.clone();
        c.outfit = Outfit::default();
        let mut o = Outfit::default();
        o.set(Slot::Eyes, Some(Worn::new(item)));
        let f = frame(&c, &o, &s);
        let head = f.prims.iter().find(|p| p.info[0] == HEAD).expect("应有头部图元");
        // 两侧眼镜腿：细胶囊且长度显著大于鼻梁/镜圈分段
        let temples: Vec<_> = f
            .prims
            .iter()
            .filter(|p| {
                p.info[0] == CLOTH
                    && p.a[3] < 1.5
                    && p.b[3] < 1.5
                    && ((p.b[0] - p.a[0]).powi(2) + (p.b[1] - p.a[1]).powi(2) + (p.b[2] - p.a[2]).powi(2)).sqrt() > 10.0
            })
            .collect();
        assert_eq!(temples.len(), 2, "{} 戴 {item} 应有 2 条眼镜腿", c.id);
        let (mut min_d, mut max_d, mut rear_max_d) = (f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for seg in temples {
            for k in 0..=16 {
                let t = k as f32 / 16.0;
                let pt = [
                    seg.a[0] + (seg.b[0] - seg.a[0]) * t,
                    seg.a[1] + (seg.b[1] - seg.a[1]) * t,
                    seg.a[2] + (seg.b[2] - seg.a[2]) * t,
                ];
                let dh = capsule_sdf(pt, head.a, head.b);
                min_d = min_d.min(dh);
                max_d = max_d.max(dh);
                if k >= 8 {
                    rear_max_d = rear_max_d.max(dh);
                }
            }
        }
        (min_d, max_d, rear_max_d)
    };

    let all = animals();
    let base_ids = ["shiba", "puppy"];
    for item in ["round-glasses", "sunglasses", "heart-glasses"] {
        let mut base_max = 0.0f32;
        let mut base_rear_max = 0.0f32;
        for id in base_ids {
            let c = all.iter().find(|c| c.id == id).unwrap();
            let (_, mx, rmx) = temple_dists(c, item);
            base_max = base_max.max(mx);
            base_rear_max = base_rear_max.max(rmx);
        }
        for c in &all {
            let (min_d, max_d, rear_max_d) = temple_dists(c, item);
            assert!(min_d > 0.0, "{} 戴 {item} 眼镜腿埋入头部（最小距表面 {min_d:.2}）", c.id);
            assert!(
                max_d <= base_max + 0.8,
                "{} 戴 {item} 眼镜腿离头过远（最大 {max_d:.2}，柴犬/小狗基准 {base_max:.2}）",
                c.id
            );
            assert!(
                rear_max_d <= base_rear_max + 0.6,
                "{} 戴 {item} 眼镜腿后端外翘过头（后半段最大 {rear_max_d:.2}，柴犬/小狗基准 {base_rear_max:.2}）",
                c.id
            );
        }
    }
}

#[test]
fn sneakers_follow_the_paw_batting_the_dot() {
    let mut outfit = Outfit::default();
    outfit.set(Slot::Feet, Some(Worn::new("sneakers")));
    for c in animals() {
        for left in [false, true] {
            for w in [0.25, 0.5, 0.75, 1.] {
                let mut s = State::still(Act::Sit, 1., -0.8, 1.1);
                s.bat = Some((cat_core::math::v2(24., -10.), left, w));
                let rig = frame(&c, &outfit, &s);
                let paws = rig.prims.iter().filter(|p| p.info[0] == PAW);
                let shoes = rig.prims.iter().filter(|p| p.info[0] == CLOTH);
                assert_eq!(shoes.clone().count(), 4);
                for (paw, shoe) in paws.zip(shoes) {
                    for (a, b) in [(paw.a, shoe.a), (paw.b, shoe.b)] {
                        assert!((0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>() < 4.);
                    }
                }
            }
        }
    }
}

/// 柯尔鸭（两足体型）换装校验：两脚穿鞋贴合不穿模、三种眼镜镜片对准眼睛且镜腿贴合头部、头戴式耳机不埋头。
#[test]
fn biped_duck_two_foot_shoes_glasses_and_headphones_fit() {
    const HEAD: f32 = 2.0;
    for duck_id in ["duck", "sleepy-duck"] {
        let duck = builtins().into_iter().find(|c| c.id == duck_id).unwrap_or_else(|| panic!("内置应有 {duck_id}"));

    // 1. 方案 A：两只脚鞋子在全部动作下各 2 只，且鸭蹼收拢在鞋腔内不穿模（含第二批女仆小皮鞋）
    let bare_count = frame(&duck, &Outfit::default(), &State::default()).prims.len();
    for shoe_id in ["sneakers", "rain-boots", "ankle-boots", "maid-shoes"] {
        let mut o = Outfit::default();
        o.set(Slot::Feet, Some(Worn::new(shoe_id)));
        for act in Act::ALL {
            for i in 0..8 {
                let f = frame(&duck, &o, &State::still(act, i as f32 * 0.27, i as f32 * 0.8, 1.6));
                let shoes: Vec<_> = f.prims[bare_count..].iter().filter(|p| p.info[0] == CLOTH).collect();
                // 鞋子（尤其是雨靴/女仆小皮鞋）绝不把前腿染色涂到两足角色的翅膀（Part::Forelow = 4）上
                assert_eq!(f.uniforms.paint[4 + 7].color[3], 0.0, "{shoe_id} 不应给两足翅膀染色");
                // sneakers/rain-boots 1 段主色/脚，ankle-boots/maid-shoes 2 段主色/脚
                let per_foot = if matches!(shoe_id, "ankle-boots" | "maid-shoes") { 2 } else { 1 };
                assert_eq!(shoes.len(), per_foot * 2, "{shoe_id} {act:?} 应只穿在两只脚上");
                // 脚蹼 6 段脚趾应全部靠近对应鞋子中心且半径小于鞋面
                let paws: Vec<_> = f.prims[..bare_count].iter().filter(|p| p.info[0] == PAW).collect();
                assert_eq!(paws.len(), 8, "两腿 2 段 + 两脚收拢脚蹼 6 段");
                for foot_idx in 0..2 {
                    let shoe = shoes[foot_idx * per_foot];
                    for toe in &paws[foot_idx * 4 + 1..foot_idx * 4 + 4] {
                        let gap_a = (0..3).map(|k| (toe.a[k] - shoe.a[k]).powi(2)).sum::<f32>().sqrt();
                        let gap_b = (0..3).map(|k| (toe.b[k] - shoe.b[k]).powi(2)).sum::<f32>().sqrt();
                        assert!(
                            gap_a < 4.5 && gap_b < 5.5 && toe.b[3] < shoe.b[3],
                            "{shoe_id} {act:?} foot#{foot_idx} 鸭蹼未收进鞋内: gap=({gap_a:.2},{gap_b:.2}) r=({:.2},{:.2})",
                            toe.b[3],
                            shoe.b[3]
                        );
                    }
                }
            }
        }
    }

    // 2. 三种眼镜：正面镜片中心对准眼睛，侧面镜腿在头部表面外且不夸张外翘
    let front = State::still(Act::Idle, 0.6, -PI / 2.0, 1.6);
    let side = State::still(Act::Idle, 0.6, -2.35, 1.6);
    for item in ["round-glasses", "sunglasses", "heart-glasses"] {
        let mut o = Outfit::default();
        o.set(Slot::Eyes, Some(Worn::new(item)));

        // 正面镜片中心对准眼球投影位置
        let ff = frame(&duck, &o, &front);
        let hc = ff.uniforms.head_c;
        let hl = ff.uniforms.head_l;
        let hu = ff.uniforms.head_u;
        let l_len = (hl[0] * hl[0] + hl[1] * hl[1] + hl[2] * hl[2]).sqrt();
        let u_len = (hu[0] * hu[0] + hu[1] * hu[1] + hu[2] * hu[2]).sqrt();
        assert!((l_len - 1.0).abs() < 1e-3 && (u_len - 1.0).abs() < 1e-3, "两足眼睛正交基应保持单位长度避免拉伸变形");
        let eye_l = if hl[3] > 0.0 { hl[3] } else { 0.43 };
        let eye_u = 0.03;
        let eye_dx = hc[3] * eye_l;
        let eye_dy = hc[3] * eye_u * hu[1];
        // 收集镜片图元（去掉鼻梁和镜腿）
        let lens_pts: Vec<(f32, f32)> = ff.prims[bare_count..]
            .iter()
            .filter(|p| p.info[0] == CLOTH && (p.a[0] - hc[0]).abs() > 3.5 && (p.b[0] - hc[0]).abs() > 3.5)
            .filter(|p| {
                let len = ((p.b[0] - p.a[0]).powi(2) + (p.b[1] - p.a[1]).powi(2) + (p.b[2] - p.a[2]).powi(2)).sqrt();
                !(p.a[3] < 1.2 && p.b[3] < 1.2 && len > 6.5)
            })
            .map(|p| (0.5 * (p.a[0] + p.b[0]), 0.5 * (p.a[1] + p.b[1])))
            .collect();
        assert!(!lens_pts.is_empty(), "柯尔鸭戴 {item} 应有镜片图元");
        for sign in [-1.0f32, 1.0] {
            let side_pts: Vec<_> = lens_pts.iter().copied().filter(|(x, _)| (*x - hc[0]) * sign > 0.0).collect();
            assert!(!side_pts.is_empty());
            let avg_x = side_pts.iter().map(|p| p.0).sum::<f32>() / side_pts.len() as f32;
            let avg_y = side_pts.iter().map(|p| p.1).sum::<f32>() / side_pts.len() as f32;
            let target_x = hc[0] + sign * eye_dx;
            let target_y = hc[1] + eye_dy;
            let err = (avg_x - target_x).hypot(avg_y - target_y);
            assert!(
                err < 4.5,
                "柯尔鸭戴 {item} 正面镜片未对准眼睛：镜片中心 ({avg_x:.1},{avg_y:.1}) vs 眼心 ({target_x:.1},{target_y:.1}) 偏差 {err:.2}"
            );
        }

        // 朝向镜头侧的镜腿不埋入头部且不夸张外翘（背向镜头侧由头部自然遮挡收拢）
        let fs = frame(&duck, &o, &side);
        let heads: Vec<_> = fs.prims[..bare_count].iter().filter(|p| p.info[0] == HEAD).collect();
        let is_temple = |p: &Prim, hc: [f32; 4], hl: [f32; 4]| {
            let len = ((p.b[0] - p.a[0]).powi(2) + (p.b[1] - p.a[1]).powi(2) + (p.b[2] - p.a[2]).powi(2)).sqrt();
            let mx = 0.5 * (p.a[0] + p.b[0]) - hc[0];
            let my = 0.5 * (p.a[1] + p.b[1]) - hc[1];
            let mz = 0.5 * (p.a[2] + p.b[2]) - hc[2];
            // 位于脸颊一侧（横向偏离头心 > 6，排除居中鼻梁）且为细长镜腿
            p.info[0] == CLOTH && p.a[3] < 1.5 && p.b[3] < 1.5 && len > 6.5 && (mx * hl[0] + my * hl[1] + mz * hl[2]).abs() > 6.0
        };
        let temples: Vec<_> =
            fs.prims[bare_count..].iter().filter(|p| is_temple(p, fs.uniforms.head_c, fs.uniforms.head_l)).collect();
        assert!(!temples.is_empty(), "柯尔鸭戴 {item} 应有可见镜腿");
        // 取离镜头更近的可见镜腿检验贴合度
        let near_temple = temples
            .into_iter()
            .max_by(|a, b| (a.a[2] + a.b[2]).total_cmp(&(b.a[2] + b.b[2])))
            .unwrap();
        for k in 0..=16 {
            let t = k as f32 / 16.0;
            let pt = [
                near_temple.a[0] + (near_temple.b[0] - near_temple.a[0]) * t,
                near_temple.a[1] + (near_temple.b[1] - near_temple.a[1]) * t,
                near_temple.a[2] + (near_temple.b[2] - near_temple.a[2]) * t,
            ];
            let d_head = heads.iter().map(|h| capsule_sdf(pt, h.a, h.b)).fold(f32::INFINITY, f32::min);
            assert!(d_head > -0.8, "柯尔鸭戴 {item} 镜腿埋入头部: {d_head:.2}");
            assert!(d_head < 6.5, "柯尔鸭戴 {item} 镜腿外翘过远: {d_head:.2}");
        }

        // 正侧面（heading=0）与斜侧面（heading=-0.5）：近侧镜腿接近水平（倾角 <= 20°），近侧镜片中心对准近侧眼心
        for (hname, h) in [("side", 0.0f32), ("-0.5", -0.5)] {
            let f_side = frame(&duck, &o, &State::still(Act::Idle, 0.6, h, 1.6));
            let s_temples: Vec<_> = f_side.prims[bare_count..]
                .iter()
                .filter(|p| is_temple(p, f_side.uniforms.head_c, f_side.uniforms.head_l))
                .collect();
            let near_t = s_temples
                .into_iter()
                .max_by(|a, b| (a.a[2] + a.b[2]).total_cmp(&(b.a[2] + b.b[2])))
                .unwrap_or_else(|| panic!("柯尔鸭 {item} {hname} 缺少近侧镜腿"));
            let dx = (near_t.a[0] - near_t.b[0]).abs().max(1e-3);
            let dy = (near_t.a[1] - near_t.b[1]).abs();
            let tilt_deg = dy.atan2(dx).to_degrees();
            assert!(
                tilt_deg <= 20.0,
                "柯尔鸭戴 {item} 在 {hname} 视角近侧镜腿倾角过大: {tilt_deg:.1}° (dx={dx:.1}, dy={dy:.1})"
            );

            // 计算近侧眼球在头部表面上的 2D 投影位置，校验近侧镜片中心对准眼睛
            let shc = f_side.uniforms.head_c;
            let shf = f_side.uniforms.head_f;
            let shl = f_side.uniforms.head_l;
            let shu = f_side.uniforms.head_u;
            let sep = if shl[3] > 0.0 { shl[3] } else { 0.43 };
            let up_u = 0.03f32;
            let fwd_u = (1.0 - sep * sep - up_u * up_u).sqrt();
            // heading=0/-0.5 时右侧眼（-l）朝向镜头
            let near_eye_x = shc[0] + shc[3] * (fwd_u * shf[0] - sep * shl[0] + up_u * shu[0]);
            let near_eye_y = shc[1] + shc[3] * (fwd_u * shf[1] - sep * shl[1] + up_u * shu[1]);
            let near_lens: Vec<_> = f_side.prims[bare_count..]
                .iter()
                .filter(|p| p.info[0] == CLOTH)
                .filter(|p| {
                    let len =
                        ((p.b[0] - p.a[0]).powi(2) + (p.b[1] - p.a[1]).powi(2) + (p.b[2] - p.a[2]).powi(2)).sqrt();
                    !(p.a[3] < 1.5 && p.b[3] < 1.5 && len > 6.5)
                })
                // 仅取位于近侧脸颊（沿 -shl 方向偏移 > 6）的镜片图元，排除鼻梁与远侧镜片
                .filter(|p| {
                    let mx = 0.5 * (p.a[0] + p.b[0]) - shc[0];
                    let my = 0.5 * (p.a[1] + p.b[1]) - shc[1];
                    let mz = 0.5 * (p.a[2] + p.b[2]) - shc[2];
                    -(mx * shl[0] + my * shl[1] + mz * shl[2]) > 6.0
                })
                .map(|p| (0.5 * (p.a[0] + p.b[0]), 0.5 * (p.a[1] + p.b[1])))
                .collect();
            assert!(!near_lens.is_empty(), "柯尔鸭戴 {item} 在 {hname} 视角应有近侧镜片");
            let lx = near_lens.iter().map(|p| p.0).sum::<f32>() / near_lens.len() as f32;
            let ly = near_lens.iter().map(|p| p.1).sum::<f32>() / near_lens.len() as f32;
            let err = (lx - near_eye_x).hypot(ly - near_eye_y);
            println!("duck_glasses[{item} {hname}]: temple_tilt={tilt_deg:.1}° near_lens_err={err:.2}");
            assert!(
                err < 4.5,
                "柯尔鸭戴 {item} 在 {hname} 视角近侧镜片未对准眼睛: 镜片 ({lx:.1},{ly:.1}) vs 眼心 ({near_eye_x:.1},{near_eye_y:.1}) 偏差 {err:.2}"
            );
        }
    }

    // 3. 头戴式耳机头梁位于头部外侧
    let mut hp = Outfit::default();
    hp.set(Slot::Ears, Some(Worn::new("headphones")));
    let fh = frame(&duck, &hp, &State::still(Act::Idle, 0.6, -1.65, 1.6));
    let heads: Vec<_> = fh.prims[..bare_count].iter().filter(|p| p.info[0] == HEAD).collect();
    let band: Vec<_> =
        fh.prims[bare_count..].iter().filter(|p| p.info[0] == CLOTH && p.a[3] < 4.0 && p.b[3] < 4.0).collect();
    assert_eq!(band.len(), 6);
    for seg in band {
        for k in 0..=12 {
            let t = k as f32 / 12.0;
            let pt = [
                seg.a[0] + (seg.b[0] - seg.a[0]) * t,
                seg.a[1] + (seg.b[1] - seg.a[1]) * t,
                seg.a[2] + (seg.b[2] - seg.a[2]) * t,
            ];
            let dh = heads.iter().map(|h| capsule_sdf(pt, h.a, h.b)).fold(f32::INFINITY, f32::min);
            assert!(dh > -0.5, "{duck_id} 头戴式耳机头梁埋入头部: {dh:.2}");
        }
    }
    }
}

#[test]
fn builtin_sets_are_complete_and_valid() {
    let sets = builtin_sets();
    let ids: Vec<_> = sets.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["maid", "wizard", "pirate", "musketeer", "knight", "merchant"]);
    let w = Wardrobe::builtin();
    for set in sets {
        assert!(!set.outfit.is_empty(), "{} 不应为空", set.id);
        let back = Outfit::parse("set.json", set.outfit.to_json().to_string().as_bytes()).unwrap();
        assert_eq!(back, set.outfit);
        for c in animals() {
            let problems = Puppet::new(&c).wear(&set.outfit, w);
            assert!(problems.is_empty(), "{} on {}: {problems:?}", set.id, c.id);
        }
    }
    let maid = sets.iter().find(|s| s.id == "maid").unwrap();
    assert_eq!(maid.outfit.get(Slot::Head).map(|w| w.item.as_str()), Some("maid-headband"));
    assert_eq!(maid.outfit.get(Slot::Neck).map(|w| w.item.as_str()), Some("maid-collar"));
    assert_eq!(maid.outfit.get(Slot::Body).map(|w| w.item.as_str()), Some("maid-dress"));
    assert_eq!(maid.outfit.get(Slot::Back).map(|w| w.item.as_str()), Some("maid-apron"));
    assert_eq!(maid.outfit.get(Slot::Feet).map(|w| w.item.as_str()), Some("maid-shoes"));
}

#[test]
fn animal_hoods_hide_original_ears_and_keep_hats_showing_ears() {
    const EAR: f32 = 8.0;
    let w = Wardrobe::builtin();
    let s = State::still(Act::Idle, 0.6, -1.65, 1.6);
    for id in ["bear-hood", "bunny-hood", "shark-hood", "dino-hood", "frog-hood", "pearl-turban", "knight-helm"] {
        assert!(w.get(id).unwrap().hides_ears, "{id} 应隐藏原耳朵");
        let mut o = Outfit::default();
        o.set(Slot::Head, Some(Worn::new(id)));
        for mut c in animals() {
            c.outfit = Outfit::default();
            let f = frame(&c, &o, &s);
            assert!(
                f.prims.iter().all(|p| p.info[0] != EAR),
                "{} 戴 {id} 时不应再画出原来的耳朵",
                c.id
            );
        }
    }
    for id in ["beret", "maid-headband", "wizard-hat", "pirate-hat", "musketeer-hat", "merchant-cap"] {
        assert!(!w.get(id).unwrap().hides_ears, "{id} 不应隐藏原耳朵");
        let mut o = Outfit::default();
        o.set(Slot::Head, Some(Worn::new(id)));
        for mut c in animals() {
            c.outfit = Outfit::default();
            let has_ears = frame(&c, &Outfit::default(), &s).prims.iter().any(|p| p.info[0] == EAR);
            let f = frame(&c, &o, &s);
            assert_eq!(
                f.prims.iter().any(|p| p.info[0] == EAR),
                has_ears,
                "{} 戴 {id} 时应保留原有的耳朵状态",
                c.id
            );
        }
    }
    // 非 head 部位写 hides_ears 应报错
    let err = broken(|v| {
        v["slot"] = json!("back");
        v["hides_ears"] = json!(true);
        v["shapes"] = json!([{ "type": "capsule", "from": [0, 0, 0], "to": [1, 0, 0], "radii": [2, 2], "color": 1 }]);
    });
    assert!(err.contains("hides_ears"), "{err}");
}

#[test]
fn earmuffs_band_stays_outside_head_and_ears_for_every_character() {
    const HEAD: f32 = 2.0;
    const EAR: f32 = 8.0;
    const TRIM: f32 = 11.0;
    let mut o = Outfit::default();
    o.set(Slot::Ears, Some(Worn::new("earmuffs")));
    let s = State::still(Act::Idle, 0.6, -1.65, 1.6);
    for mut c in animals() {
        c.outfit = Outfit::default();
        let f = frame(&c, &o, &s);
        let heads: Vec<_> = f.prims.iter().filter(|p| p.info[0] == HEAD).collect();
        assert!(!heads.is_empty(), "{} 应有头部图元", c.id);
        let ears: Vec<_> = f.prims.iter().filter(|p| p.info[0] == EAR).collect();
        let band: Vec<_> = f.prims.iter().filter(|p| p.info[0] == TRIM && p.a[3] < 3.5).collect();
        assert_eq!(band.len(), 6, "{} 毛绒耳包头带段数异常", c.id);
        for (idx, seg) in band.iter().enumerate() {
            for k in 0..=16 {
                let t = k as f32 / 16.0;
                let pt = [
                    seg.a[0] + (seg.b[0] - seg.a[0]) * t,
                    seg.a[1] + (seg.b[1] - seg.a[1]) * t,
                    seg.a[2] + (seg.b[2] - seg.a[2]) * t,
                ];
                let dh = heads.iter().map(|h| capsule_sdf(pt, h.a, h.b)).fold(f32::INFINITY, f32::min);
                assert!(dh > 0.0, "{} 耳包头带第 {idx} 段 t={t:.2} 埋入头部（{dh:.2}）", c.id);
                for (ei, ear) in ears.iter().enumerate() {
                    let de = capsule_sdf(pt, ear.a, ear.b);
                    assert!(de > 0.0, "{} 耳包头带第 {idx} 段 t={t:.2} 埋入耳朵 {ei}（{de:.2}）", c.id);
                }
            }
        }
    }
}

#[test]
fn maid_shoes_stay_on_all_four_feet() {
    let mut o = Outfit::default();
    o.set(Slot::Feet, Some(Worn::new("maid-shoes")));
    for mut c in animals() {
        c.outfit = Outfit::default();
        let is_biped = matches!(c.look, cat_core::Look::Biped(_));
        for act in Act::ALL {
            let f = frame(&c, &o, &State::still(act, 0.35, -1.2, 1.6));
            let paws: Vec<_> = f.prims.iter().filter(|p| p.info[0] == PAW).collect();
            let shoes: Vec<_> = f.prims.iter().filter(|p| p.info[0] == CLOTH && p.a[3] > 5.0).collect();
            if is_biped {
                assert_eq!(shoes.len(), 2, "{} {act:?} 两足角色应穿 2 只女仆小皮鞋", c.id);
                continue;
            }
            assert_eq!((paws.len(), shoes.len()), (4, 4));
            for (p, s) in paws.iter().zip(shoes) {
                for (x, y) in [(p.a, s.a), (p.b, s.b)] {
                    let gap = (0..3).map(|k| (x[k] - y[k]).powi(2)).sum::<f32>().sqrt();
                    assert!(gap < 2.2 && y[3] > x[3], "{} {act:?}：女仆小皮鞋离脚 {gap}", c.id);
                }
            }
        }
    }
}

#[test]
fn head_groups_come_from_garment_data() {
    let w = Wardrobe::builtin();
    for id in ["bear-hood", "bunny-hood", "shark-hood", "dino-hood", "frog-hood"] {
        assert_eq!(w.get(id).unwrap().group, cat_core::HeadGroup::Hood, "{id}");
    }
    for id in ["wizard-hat", "pirate-hat", "musketeer-hat", "knight-helm", "merchant-cap"] {
        assert_eq!(w.get(id).unwrap().group, cat_core::HeadGroup::Theme, "{id}");
    }
    for id in ["santa-hat", "cap", "top-hat", "beanie", "beret", "pearl-turban", "maid-headband"] {
        assert_eq!(w.get(id).unwrap().group, cat_core::HeadGroup::Hat, "{id}");
    }
    let custom = cat_core::Garment::parse(
        "custom-crown.json",
        r#"{"schema_version":1,"id":"custom-crown","name":"皇冠","slot":"head","group":"theme","colors":["F0C850"],"shapes":[{"type":"capsule","from":[0,0,18],"to":[0,0,22],"radii":[6,5],"color":1}]}"#.as_bytes(),
    )
    .unwrap();
    assert_eq!(custom.group, cat_core::HeadGroup::Theme);
    let bad = cat_core::Garment::parse(
        "bad-group.json",
        r#"{"schema_version":1,"id":"bad","name":"坏","slot":"body","group":"hood","colors":["FFFFFF"],"shapes":[{"type":"paint","on":"torso","from":0.1,"to":0.9,"color":1}]}"#.as_bytes(),
    );
    assert!(bad.is_err(), "非 head 部位不应允许设置 group");
}

#[test]
fn garments_respect_drape_and_shader_slot_limits() {
    for g in Wardrobe::builtin().items() {
        let drapes = g.shapes.iter().filter(|s| matches!(s, cat_core::Shape::Drape { .. })).count();
        let coats = g.shapes.iter().filter(|s| matches!(s, cat_core::Shape::Coat { .. })).count();
        let hoods = g.shapes.iter().filter(|s| matches!(s, cat_core::Shape::Hood { .. })).count();
        assert!(drapes <= 1, "{} 含 {drapes} 个 drape（单件上限 1）", g.id);
        assert!(coats <= 1, "{} 含 {coats} 个 coat（单件上限 1）", g.id);
        assert!(hoods <= 1, "{} 含 {hoods} 个 hood（单件上限 1）", g.id);
    }
}

#[test]
fn coat_trim_requires_two_colors_and_fixed_color_parses() {
    let err = load(
        r#"{"schema_version":1,"id":"one-color-coat","name":"单色上衣","slot":"body","colors":["265496"],"shapes":[{"type":"coat","mode":"tunic","from":-0.2,"to":1.6,"trim_width":1.2,"color":1}]}"#,
    )
    .expect_err("coat 用了 trim_width 但只有 1 种颜色时应报错");
    assert!(err.contains("trim_width") && err.contains("辅色"), "{err}");

    let ok = load(
        r#"{"schema_version":1,"id":"steel-blade","name":"佩剑","slot":"body","colors":["265496"],"shapes":[{"type":"capsule","from":[0,-15,-9],"to":[-15,-16,-13],"radii":[2,1],"color":1,"fixed_color":"DCE3EC"}]}"#,
    )
    .unwrap();
    let cat_core::Shape::Capsule { fixed_color, .. } = &ok.shapes[0] else { panic!() };
    assert!(fixed_color.is_some());
}

#[test]
fn garment_requires_enforced_across_wear_random_presets_and_dress() {
    let w = Wardrobe::builtin();
    let apron = w.get("maid-apron").unwrap();
    assert_eq!(
        apron.requires,
        Some(Requires { slot: Slot::Body, default: Some("maid-dress".into()) }),
        "围裙应在服装数据中声明依赖 body 及默认女仆连衣裙"
    );
    // 所有声明 requires 的内置服装，默认搭配必须存在且属于目标部位
    for g in w.items() {
        if let Some(req) = &g.requires {
            assert_ne!(req.slot, g.slot, "{} 不能依赖自身部位", g.id);
            if let Some(def) = &req.default {
                let target = w.get(def).expect("默认搭配服装必须存在");
                assert_eq!(target.slot, req.slot, "{} 的默认搭配 {def} 部位不对", g.id);
            }
        }
    }
    // 服装 JSON 依赖自身部位应报错
    let self_dep = load(
        r#"{"schema_version":1,"id":"bad-req","name":"坏规则","slot":"back","requires":{"slot":"back"},"colors":["FFFFFF"],"shapes":[{"type":"capsule","from":[0,0,0],"to":[1,0,0],"radii":[2,2],"color":1}]}"#,
    )
    .expect_err("依赖自身部位应报错");
    assert!(self_dep.contains("requires.slot"), "{self_dep}");

    // 1. 没穿衣服时穿围裙 -> 自动一起穿上女仆连衣裙
    let mut o = Outfit::default();
    o.wear_slot(Slot::Back, Some(Worn::new("maid-apron")), w);
    assert_eq!(o.get(Slot::Body).map(|x| x.item.as_str()), Some("maid-dress"));
    assert_eq!(o.get(Slot::Back).map(|x| x.item.as_str()), Some("maid-apron"));

    // 2. 换成另一件衣服时，围裙保留
    o.wear_slot(Slot::Body, Some(Worn::new("sweater")), w);
    assert_eq!(o.get(Slot::Body).map(|x| x.item.as_str()), Some("sweater"));
    assert_eq!(o.get(Slot::Back).map(|x| x.item.as_str()), Some("maid-apron"));

    // 3. 脱掉衣服时，围裙一起脱掉
    o.wear_slot(Slot::Body, None, w);
    assert_eq!(o.get(Slot::Body), None);
    assert_eq!(o.get(Slot::Back), None);

    // 4. 已穿毛衣时穿围裙 -> 保留毛衣不覆盖
    o.wear_slot(Slot::Body, Some(Worn::new("sweater")), w);
    o.wear_slot(Slot::Back, Some(Worn::new("maid-apron")), w);
    assert_eq!(o.get(Slot::Body).map(|x| x.item.as_str()), Some("sweater"));
    assert_eq!(o.get(Slot::Back).map(|x| x.item.as_str()), Some("maid-apron"));

    // 5. 随机搭配 500 次绝不出现单穿围裙，但穿衣服时仍可随机出围裙
    let mut saw_apron = false;
    for seed in 0..500 {
        let r = Outfit::random(w, seed);
        if r.get(Slot::Back).is_some_and(|x| x.item == "maid-apron") {
            assert!(r.get(Slot::Body).is_some(), "seed={seed} 随机搭配出现了单穿围裙");
            saw_apron = true;
        }
        let mut check = r.clone();
        assert!(!check.sanitize(w), "seed={seed} 随机搭配不应包含不合法依赖");
    }
    assert!(saw_apron, "随机搭配里应仍能出现衣服+围裙");

    // 6. 内置主题套装全部合法
    for set in builtin_sets() {
        let mut check = set.outfit.clone();
        assert!(!check.sanitize(w), "内置套装 {} 包含不合法依赖", set.id);
    }

    // 7. 旧配置或手工拼出的单穿围裙：sanitize 清除，直接 Puppet::wear 在四足与两足角色上都会拦截并报告原因
    let mut solo = Outfit::parse("old.json", json!({"schema_version": 1, "back": {"item": "maid-apron"}}).to_string().as_bytes()).unwrap();
    let problems = Puppet::new(&animals()[0]).wear(&solo, w);
    assert!(!problems.is_empty() && problems[0].contains("body"), "单穿围裙应被 dress 拒绝：{problems:?}");
    for duck_id in ["duck", "sleepy-duck"] {
        let duck = builtins().into_iter().find(|c| c.id == duck_id).unwrap();
        let duck_problems = Puppet::new(&duck).wear(&solo, w);
        assert!(
            !duck_problems.is_empty() && duck_problems[0].contains("body"),
            "{duck_id} 单穿围裙也应被拒绝：{duck_problems:?}"
        );
    }
    assert!(solo.sanitize(w));
    assert!(solo.is_empty());
}

#[test]
fn wizard_hat_has_smooth_brim_continuous_band_and_stays_in_budget() {
    let w = Wardrobe::builtin();
    let hat = w.get("wizard-hat").expect("内置应有巫师帽");
    assert!(!hat.hides_ears);
    assert!(!hat.uses_extras(), "巫师帽不应触发扩展着色器管线");
    assert!(hat.cost() <= Slot::Head.budget(), "巫师帽图元超预算：{}", hat.cost());
    let has_smooth_brim = hat.shapes.iter().any(|s| {
        matches!(s, cat_core::Shape::Ring { segments, blend, .. } if *segments >= 11 && *blend > 0.0)
    });
    assert!(has_smooth_brim, "巫师帽帽檐应使用 >=11 段平滑圆环");
    let has_cyl_band = hat.shapes.iter().any(|s| {
        matches!(s, cat_core::Shape::Capsule { from, to, color: 1, .. } if (to[2] - from[2]).abs() >= 2.0)
    });
    assert!(has_cyl_band, "巫师帽黄色帽带应为立体柱带而非单点球");
}
