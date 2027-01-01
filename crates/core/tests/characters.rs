use cat_core::*;
use serde_json::{json, Value};

const FOX: &str = include_str!("../characters/07-fox.json");
const PICTURE: &str = r#"{
  "schema_version": 1,
  "kind": "picture",
  "id": "sticker",
  "name": "Sticker",
  "word": "POP!",
  "accent": "E5B437",
  "anchor": { "reach": 33, "scale": 1 },
  "picture": { "file": "sticker.png", "placement": "centered" },
  "outline": { "color": "FAFAF7", "width": 1 }
}"#;

fn load(json: &str) -> Result<Character, String> {
    Character::parse("test.json", json.as_bytes(), |_| Err("没有这个文件".into())).map_err(|e| e.to_string())
}
/// 改动狐狸文件后读取，返回错误文字。
fn broken(change: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(FOX).unwrap();
    change(&mut v);
    load(&v.to_string()).expect_err("应当报错")
}

#[test]
fn builtins_load() {
    let all = builtins();
    let ids: Vec<_> = all.iter().map(|c| c.id.as_str()).collect();
    let expected = [
        "midnight",
        "marmalade",
        "tuxedo",
        "calico",
        "siamese",
        "smoke",
        "fox",
        "bunny",
        "bear",
        "puppy",
        "santa",
        "hamster",
        "shiba",
        "corgi",
        "golden",
        "husky",
        "border-collie",
        "samoyed",
        "frenchie",
        "poodle",
        "duck",
        "sleepy-duck",
    ];
    assert_eq!(ids, expected);
    assert!(!ids.contains(&"frog"), "内置青蛙应已移除");
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "id 重复");
}

#[test]
fn folder_and_builtins_agree() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("characters");
    let (good, bad) = load_dir(&dir).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(good, builtins());
}

#[test]
fn errors_name_the_field_and_what_is_expected() {
    let cases: [(String, &[&str]); 12] = [
        (broken(|v| drop(v.as_object_mut().unwrap().remove("name"))), &["name 缺少这个字段"]),
        (broken(|v| drop(v["ears"].as_object_mut().unwrap().remove("size"))), &["ears.size 缺少这个字段"]),
        (broken(|v| drop(v.as_object_mut().unwrap().remove("tail"))), &["tail 缺少这个字段"]),
        (broken(|v| v["ears"]["size"] = json!("big")), &["ears.size", "0.2 到 2", "\"big\""]),
        (broken(|v| v["body"]["chub"] = json!(99)), &["body.chub", "0.5 到 2", "99"]),
        (
            broken(|v| v["ears"]["shape"] = json!("square")),
            &["ears.shape", "pointed、long、round、floppy、bat、semi_flop"],
        ),
        (broken(|v| v["coat"]["fur"] = json!("#E2642B")), &["coat.fur", "六位颜色"]),
        (broken(|v| v["eyes"] = json!(3)), &["eyes 应为一组字段"]),
        (broken(|v| v["ears"]["colour"] = json!("000000")), &["ears.colour 是不认识的字段"]),
        (broken(|v| v["kind"] = json!("winged")), &["kind", "quadruped、biped、picture", "winged"]),
        (broken(|v| v["schema_version"] = json!(2)), &["schema_version 应为 1，实际是 2"]),
        (broken(|v| drop(v.as_object_mut().unwrap().remove("schema_version"))), &["schema_version 缺少"]),
    ];
    for (error, wants) in cases {
        for want in wants {
            assert!(error.contains(want), "“{error}”里没有“{want}”");
        }
        assert!(error.contains("test.json"));
    }
}

#[test]
fn reports_every_problem_at_once_without_noise() {
    let e = broken(|v| {
        v["ears"]["size"] = json!(-1);
        v["name"] = json!("");
        v.as_object_mut().unwrap().remove("eyes");
    });
    assert_eq!(e.matches('；').count(), 2, "{e}");
}

#[test]
fn garbage_never_panics() {
    for text in ["", "{", "[]", "null", "\"x\"", "{\"schema_version\":1}", "{\"schema_version\":\"1\"}", "\u{0}"] {
        assert!(load(text).is_err(), "{text:?}");
    }
    assert!(load("{\n  \"kind\": oops\n}").unwrap_err().contains("第 2 行"));
    // 逐个截断和逐个换值
    for i in 0..FOX.trim_end().len() {
        assert!(load(&FOX[..i]).is_err());
    }
    let v: Value = serde_json::from_str(FOX).unwrap();
    for key in v.as_object().unwrap().keys() {
        for bad in [json!(null), json!([]), json!({}), json!(1e300), json!(true)] {
            let mut w = v.clone();
            w[key] = bad;
            let _ = load(&w.to_string());
        }
    }
}

#[test]
fn picture_problems_are_explained() {
    assert!(load(PICTURE).unwrap_err().contains("picture.file 读不到图片 sticker.png"));
    let not_png = Character::parse("test.json", PICTURE.as_bytes(), |_| Ok(b"GIF89a".to_vec()));
    assert!(not_png.unwrap_err().to_string().contains("应为 PNG 图片"));
    assert!(load(&PICTURE.replace("sticker.png", "../sticker.png")).unwrap_err().contains("只能写文件名"));
    let ok = Character::parse("test.json", PICTURE.as_bytes(), |_| Ok(b"\x89PNG\r\n\x1a\nfake".to_vec())).unwrap();
    assert!(matches!(ok.look, Look::Picture(_)));
}

#[test]
fn a_file_saved_by_notepad_opens() {
    assert_eq!(load(&format!("\u{feff}{FOX}")).unwrap().id, "fox");
}

#[test]
fn a_new_animal_only_needs_a_file() {
    let dir = std::env::temp_dir().join(format!("cat-core-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut tiger: Value = serde_json::from_str(FOX).unwrap();
    tiger["id"] = json!("tiger");
    tiger["footprint"] = json!("cat");
    tiger["coat"]["pattern"] = json!("tabby");
    tiger["ears"]["shape"] = json!("round");
    let tiger = tiger.to_string();
    std::fs::write(dir.join("a.json"), &tiger).unwrap();
    std::fs::write(dir.join("b.json"), "{").unwrap();
    std::fs::write(dir.join("c.json"), &tiger).unwrap();
    let (good, bad) = load_dir(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(good.len(), 1);
    assert_eq!(good[0].id, "tiger");
    assert_eq!(good[0].to_json()["footprint"], "cat");
    assert_eq!(bad.len(), 2, "坏文件和重复的 id 都要报告：{bad:?}");
}

/// 落脚点和大小由角色决定：同一个指针，角色站的位置不同。
#[test]
fn anchor_moves_where_it_stands() {
    let stand = |anchor| {
        let mut f = Follower::new(anchor, 1);
        f.jump(math::p2(0.0, 0.0));
        for _ in 0..240 {
            f.step(1.0 / 60.0, &MouseSample::default(), &mut ());
        }
        (f.pos.x, f.pos.y)
    };
    let (x, y) = stand(Anchor { reach: 0.0, scale: 1.0 });
    assert!(x.abs() < 0.1 && (y - 1.0).abs() < 0.1, "reach 为 0 时脚就在指针下：{x} {y}");
    let (near, far) = (stand(Anchor { reach: 33.0, scale: 1.0 }).0, stand(Anchor { reach: 33.0, scale: 2.0 }).0);
    assert!((far / near - 2.0).abs() < 0.01);
}

#[test]
fn categories_parse_default_and_round_trip() {
    let all = builtins();
    let cats: std::collections::HashMap<_, _> = all.iter().map(|c| (c.id.as_str(), c.category)).collect();
    for id in ["midnight", "marmalade", "tuxedo", "calico", "siamese", "smoke", "santa"] {
        assert_eq!(cats[id], Category::Cat, "{id}");
    }
    for id in ["puppy", "shiba", "corgi", "golden", "husky", "border-collie", "samoyed", "frenchie", "poodle"] {
        assert_eq!(cats[id], Category::Dog, "{id}");
    }
    for id in ["fox", "bunny", "bear", "hamster"] {
        assert_eq!(cats[id], Category::Other, "{id}");
    }
    assert_eq!(cats["duck"], Category::Duck, "duck");
    assert_eq!(cats["sleepy-duck"], Category::Duck, "sleepy-duck");

    // 省略 category 的旧四足文件归为 Other，图片角色归为 Custom
    let mut legacy: Value = serde_json::from_str(FOX).unwrap();
    legacy.as_object_mut().unwrap().remove("category");
    let parsed_legacy = load(&legacy.to_string()).unwrap();
    assert_eq!(parsed_legacy.category, Category::Other);

    let pic = Character::parse("sticker.json", PICTURE.as_bytes(), |_| Ok(b"\x89PNG\r\n\x1a\nfake".to_vec())).unwrap();
    assert_eq!(pic.category, Category::Custom);

    // 显式写 duck / custom 可解析并原样写回
    let mut duck: Value = serde_json::from_str(FOX).unwrap();
    duck["id"] = json!("call-duck");
    duck["category"] = json!("duck");
    let parsed_duck = load(&duck.to_string()).unwrap();
    assert_eq!(parsed_duck.category, Category::Duck);
    assert_eq!(parsed_duck.to_json()["category"], "duck");

    // 写错分类应明确报错
    let err = broken(|v| v["category"] = json!("dragon"));
    assert!(err.contains("category") && err.contains("cat、dog、other、duck、custom"), "{err}");
}

#[test]
fn color_slots_match_actual_character_parts_and_update_in_place() {
    let all = builtins();
    let by_id = |id: &str| all.iter().find(|c| c.id == id).unwrap();

    // 只列出改了看得出变化的项：纯色无 fur2，无内耳无 inner，无鼻无 nose，有脚爪/口鼻色才出现
    let keys = |id: &str| by_id(id).color_slots().into_iter().map(|s| (s.key, s.label)).collect::<Vec<_>>();
    assert_eq!(keys("midnight"), vec![("fur", "主毛色"), ("inner", "耳内")]);
    assert_eq!(keys("marmalade"), vec![("fur", "主毛色"), ("fur2", "花纹"), ("inner", "耳内")]);
    assert_eq!(keys("puppy"), vec![("fur", "主毛色"), ("fur2", "花纹"), ("nose", "鼻子")]);
    assert_eq!(keys("bear"), vec![("fur", "主毛色"), ("muzzle", "口鼻"), ("inner", "耳内"), ("nose", "鼻子")]);
    assert_eq!(
        keys("hamster"),
        vec![("fur", "主毛色"), ("fur2", "浅色毛"), ("socks", "脚爪"), ("inner", "耳内"), ("nose", "鼻子")]
    );
    assert_eq!(
        keys("poodle"),
        vec![("fur", "主毛色"), ("fur2", "浅色毛"), ("muzzle", "口鼻"), ("inner", "耳朵"), ("nose", "鼻子")]
    );
    assert_eq!(
        by_id("duck").color_slots().iter().map(|s| (s.key, s.label)).collect::<Vec<_>>(),
        vec![("fur", "羽毛"), ("fur2", "肚子"), ("bill", "嘴"), ("socks", "脚")]
    );
    assert_eq!(
        by_id("sleepy-duck").color_slots().iter().map(|s| (s.key, s.label)).collect::<Vec<_>>(),
        vec![("fur", "羽毛"), ("fur2", "肚子"), ("mark", "背纹"), ("bill", "嘴"), ("socks", "脚")]
    );

    // 图片角色不支持毛色定制，返回空列表且 set_coat 无副作用
    let pic = Character::parse("sticker.json", PICTURE.as_bytes(), |_| Ok(b"\x89PNG\r\n\x1a\nfake".to_vec())).unwrap();
    assert!(pic.color_slots().is_empty());
    let mut pic_puppet = Puppet::new(&pic);
    pic_puppet.set_coat([("fur", [1.0, 0.0, 0.0])]);

    // 未改过毛色与改后再恢复默认，Uniforms 逐比特一致；未知/被移除的部位键安全忽略（含两足柯尔鸭）
    let state = State::still(Act::Walk, 0.4, -0.85, 1.6);
    for id in ["marmalade", "shiba", "hamster", "midnight", "duck", "sleepy-duck"] {
        let c = by_id(id);
        let mut p = Puppet::new(c);
        p.snap(&state);
        let Drawing::Rig(before) = p.draw(&state) else { panic!() };
        p.set_coat([("fur", [0.1, 0.2, 0.8]), ("nonexistent_slot", [1.0, 0.0, 1.0])]);
        let Drawing::Rig(recolored) = p.draw(&state) else { panic!() };
        assert_eq!(recolored.prims, before.prims, "{id} 改毛色不应重置骨骼姿势");
        assert_ne!(recolored.uniforms.fur, before.uniforms.fur);
        p.set_coat(std::iter::empty());
        let Drawing::Rig(restored) = p.draw(&state) else { panic!() };
        assert_eq!(restored.uniforms, before.uniforms, "{id} 恢复默认应与原始 Uniforms 逐比特一致");
        assert_eq!(restored.prims, before.prims);
    }

    // 极端深毛色下：黑眼角色（含柯尔鸭）睁眼、闭眼、晕倒、默认鼻头/微笑嘴角都自动拉开对比
    for id in ["shiba", "duck", "sleepy-duck"] {
        let c = by_id(id);
        let mut p = Puppet::new(c);
        p.set_coat([("fur", [0.02, 0.02, 0.02]), ("fur2", [0.02, 0.02, 0.02])]);
        for (act, t) in [(Act::Idle, 0.6), (Act::Sleep, 1.4), (Act::Purr, 0.5), (Act::Fall, 1.2)] {
            let st = State::still(act, t, -1.57, 1.6);
            p.snap(&st);
            let Drawing::Rig(rig) = p.draw(&st) else { panic!() };
            let d_eye = (0..3).map(|i| (rig.uniforms.eye[i] - 0.02).abs()).sum::<f32>();
            assert!(d_eye > 0.6, "{id} {act:?} 极暗毛色下眼睛对比度过低：{:?}", rig.uniforms.eye);
            if id == "shiba" {
                let d_nose = (0..3).map(|i| (rig.uniforms.nose[i] - 0.02).abs()).sum::<f32>();
                assert!(d_nose > 0.5, "shiba {act:?} 极暗毛色下默认鼻头/微笑嘴角对比度过低：{:?}", rig.uniforms.nose);
            }
        }
    }
}
