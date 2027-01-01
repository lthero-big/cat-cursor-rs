use cat_core::{math::*, *};
use std::collections::HashMap;

const DT: f64 = 1.0 / 60.0;

fn at(x: f64, y: f64) -> MouseSample {
    MouseSample { p: p2(x, y), ..Default::default() }
}

fn new_enabled(char_id: &str, seed: u64) -> (Follower, Puppet) {
    let c = builtins().into_iter().find(|c| c.id == char_id).unwrap();
    let mut f = Follower::new(c.anchor, seed);
    f.size = 0.72;
    f.allow_sleep = false;
    f.bat_cursor = false;
    f.idle_moves = true;
    f.jump(p2(500.0, 500.0));
    let mut body = Puppet::new(&c);
    body.snap(&f.state);
    (f, body)
}

#[test]
fn random_triggers_cover_all_moves_without_consecutive_repeats_and_prefer_calm() {
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut total = 0usize;

    for seed in 1..=12u64 {
        let (mut f, mut body) = new_enabled("midnight", seed);
        let still = at(500.0, 500.0);
        let mut active: Option<String> = None;
        let mut last_started: Option<String> = None;

        // 模拟约 240 秒静置
        for _ in 0..14_400 {
            f.step(DT, &still, &mut body);
            let now = f.state.idle_move.as_ref().map(|m| m.id().to_owned());
            if let Some(m) = &now {
                if active.as_ref() != Some(m) {
                    assert_ne!(last_started.as_ref(), Some(m), "seed={seed} 不应连续重复同一个闲置动作 {m}");
                    *counts.entry(m.clone()).or_default() += 1;
                    last_started = Some(m.clone());
                    total += 1;
                }
            }
            active = now;
        }
    }

    assert!(total >= 80, "应有足够次数的随机触发，实际 {total}");
    for m in MoveLibrary::builtin().items() {
        assert!(counts.get(m.id()).copied().unwrap_or(0) > 0, "动作 {} 未曾出现：{counts:?}", m.id());
    }
    let loaf = counts["loaf"];
    let hop = counts["hop"];
    assert!(loaf > hop, "安静的揣手趴着 ({loaf}) 应比剧烈的蹦跳 ({hop}) 更常见");
}

#[test]
fn toggle_off_suppresses_idle_moves_and_stops_running_move() {
    // 1. 关闭时长期静置绝不触发闲置动作
    let c = &builtins()[0];
    let mut f = Follower::new(c.anchor, 3);
    f.allow_sleep = false;
    f.bat_cursor = false;
    f.idle_moves = false;
    f.jump(p2(500.0, 500.0));
    let still = at(500.0, 500.0);
    for _ in 0..6000 {
        f.step(DT, &still, &mut ());
        assert_eq!(f.state.idle_move, None);
    }

    // 2. 进行中关闭开关，下一帧立即让位收起
    let (mut f, mut body) = new_enabled("midnight", 5);
    let mut triggered = false;
    for _ in 0..1200 {
        f.step(DT, &still, &mut body);
        if f.state.idle_move.is_some() {
            triggered = true;
            break;
        }
    }
    assert!(triggered);
    f.idle_moves = false;
    f.step(DT, &still, &mut body);
    assert_eq!(f.state.idle_move, None);
}

#[test]
fn yields_immediately_on_move_click_typing_feed_ball_and_bat() {
    let start_active = |seed: u64| {
        let (mut f, mut body) = new_enabled("midnight", seed);
        f.keyboard_interact = true;
        let still = at(500.0, 500.0);
        for _ in 0..1500 {
            f.step(DT, &still, &mut body);
            if f.state.idle_move.is_some() {
                return (f, body);
            }
        }
        panic!("未能在预期时间内触发闲置动作");
    };

    // 1. 鼠标移动
    let (mut f, mut body) = start_active(1);
    f.step(DT, &at(680.0, 500.0), &mut body);
    assert_eq!(f.state.idle_move, None);
    assert!(matches!(f.state.act, Act::Walk | Act::Run));

    // 2. 鼠标点击
    let (mut f, mut body) = start_active(2);
    f.step(DT, &MouseSample { left: true, left_clicks: 1, ..at(500.0, 500.0) }, &mut body);
    assert_eq!(f.state.idle_move, None);
    assert_eq!(f.state.act, Act::LeftPaw);

    // 3. 打字（连续两次触发打字）
    let (mut f, mut body) = start_active(3);
    f.step(DT, &MouseSample { typed: true, ..at(500.0, 500.0) }, &mut body);
    f.step(DT, &MouseSample { typed: true, ..at(500.0, 500.0) }, &mut body);
    assert_eq!(f.state.idle_move, None);
    assert_eq!(f.state.act, Act::Type);

    // 4. 喂食
    let (mut f, mut body) = start_active(4);
    assert!(f.feed(p2(520.0, 500.0)));
    f.step(DT, &at(500.0, 500.0), &mut body);
    assert_eq!(f.state.idle_move, None);
    assert_eq!(f.state.act, Act::Eat);

    // 5. 扔出毛线球（不改变追球逻辑且立即可让位）
    let (mut f, mut body) = start_active(5);
    let area = Screen { min: p2(0.0, 0.0), max: p2(1400.0, 900.0) };
    f.ball = Some(Ball { pos: p2(650.0, 500.0), vel: p2(280.0, 0.0), grabbed: false, area: Some(area) });
    f.step(DT, &at(500.0, 500.0), &mut body);
    assert_eq!(f.state.idle_move, None);
    let mut chased_ball = false;
    for _ in 0..90 {
        f.step(DT, &at(500.0, 500.0), &mut body);
        assert_eq!(f.state.idle_move, None);
        chased_ball |= f.playing_ball();
    }
    assert!(chased_ball, "扔球后应切入追球");

    // 6. 扒拉光标优先于闲置小动作
    let (mut f, mut body) = new_enabled("midnight", 7);
    f.bat_cursor = true;
    let still = at(500.0, 500.0);
    let mut saw_bat = false;
    for _ in 0..1800 {
        f.step(DT, &still, &mut body);
        if f.state.bat.is_some() {
            saw_bat = true;
            assert_eq!(f.state.idle_move, None, "扒拉光标期间不应同时播放闲置小动作");
        }
    }
    assert!(saw_bat);
}

#[test]
fn desktop_pet_mode_plays_idle_moves_and_stays_at_home() {
    let (mut f, mut body) = new_enabled("puppy", 9);
    let home = p2(420.0, 320.0);
    f.set_home(Some(home));
    let far = at(1200.0, 700.0);
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..4800 {
        f.step(DT, &far, &mut body);
        assert_eq!(f.pos, home, "桌面宠物做闲置动作后必须仍在原位");
        if let Some(m) = &f.state.idle_move {
            if seen.last().map(String::as_str) != Some(m.id()) {
                seen.push(m.id().to_owned());
            }
        }
    }
    assert!(seen.len() >= 3, "桌面宠物模式应出现多个闲置动作：{seen:?}");
}

#[test]
fn wake_and_fall_waits_reuse_scheduler_with_idle_moves() {
    for (from, fall, wait) in [(Act::Sleep, false, 3.5), (Act::Fall, true, 3.5), (Act::Sleep, false, 5.0)] {
        let mut f = Follower::new(builtins()[0].anchor, 7);
        f.idle_moves = true;
        f.bat_cursor = false;
        f.sleep_wait = wait;
        f.fall_wait = wait;
        let mut saw_move: Vec<String> = Vec::new();
        for round in 0..16 {
            let target = if round % 2 == 0 { p2(1100.0, 500.0) } else { p2(100.0, 200.0) };
            f.jump(p2(500.0, 400.0));
            f.state.play(from, true);
            f.state.t = 4.0;
            for _ in 0..((wait + 1.2) * 60.0) as usize {
                f.step(DT, &at(target.x, target.y), &mut ());
                if let Some(m) = &f.state.idle_move {
                    if fall {
                        assert!(m.after_fall(), "晕倒起身等待期不应抽到剧烈动作 {}", m.id());
                    }
                    if !saw_move.iter().any(|id| id == m.id()) {
                        saw_move.push(m.id().to_owned());
                    }
                }
            }
        }
        assert!(!saw_move.is_empty(), "from={from:?} wait={wait} 应能用闲置小动作填充等待时间");
    }
}

#[test]
fn per_move_subset_and_all_disabled_behave_safely() {
    // 1. 只开启一个动作时，只会出现该动作，且能再次触发不卡死
    let (mut f, mut body) = new_enabled("midnight", 11);
    let mut only_loaf = IdleMoveSet::none();
    only_loaf.set("loaf", true);
    f.enabled_idle_moves = only_loaf;
    let still = at(500.0, 500.0);
    let mut loaf_starts = 0usize;
    let mut active: Option<String> = None;
    for _ in 0..7200 {
        f.step(DT, &still, &mut body);
        if let Some(m) = &f.state.idle_move {
            assert_eq!(m.id(), "loaf", "已关闭的动作不应触发");
            if active.as_deref() != Some(m.id()) {
                loaf_starts += 1;
            }
        }
        active = f.state.idle_move.as_ref().map(|m| m.id().to_owned());
    }
    assert!(loaf_starts >= 2, "仅开一个动作时也应能正常多次触发，实际 {loaf_starts}");

    // 2. 运行中单独关掉当前动作，下一帧立即让位收起
    let (mut f, mut body) = new_enabled("midnight", 13);
    let mut playing: Option<String> = None;
    for _ in 0..1500 {
        f.step(DT, &still, &mut body);
        if let Some(m) = &f.state.idle_move {
            playing = Some(m.id().to_owned());
            break;
        }
    }
    let m = playing.expect("应触发一个闲置动作");
    f.enabled_idle_moves.set(&m, false);
    f.step(DT, &still, &mut body);
    assert_eq!(f.state.idle_move, None);

    // 3. 所有动作全部关掉时，等同关闭闲置小动作，静置和醒后等待都不触发且不报错
    let (mut f, mut body) = new_enabled("midnight", 17);
    f.enabled_idle_moves = IdleMoveSet::none();
    assert!(!f.has_idle_moves());
    for _ in 0..6000 {
        f.step(DT, &still, &mut body);
        assert_eq!(f.state.idle_move, None);
    }
    f.sleep_wait = 4.0;
    f.state.play(Act::Sleep, true);
    f.state.t = 4.0;
    for _ in 0..400 {
        f.step(DT, &at(900.0, 500.0), &mut body);
        assert_eq!(f.state.idle_move, None);
    }
}

#[test]
fn try_idle_move_runs_smoothly_even_when_toggled_off() {
    for desktop in [false, true] {
        for m in MoveLibrary::builtin().items() {
            let (mut f, mut body) = new_enabled("marmalade", 23);
            f.idle_moves = false;
            f.enabled_idle_moves = IdleMoveSet::none();
            if desktop {
                f.set_home(Some(p2(500.0, 500.0)));
            }
            // 桌面宠物模式下设置窗口按钮在宠物之外；跟随模式下光标与宠物相邻。
            let click_at = if desktop { at(900.0, 500.0) } else { at(500.0, 500.0) };
            f.try_idle_move(m.clone());
            assert_eq!(f.state.idle_move.as_ref().map(|x| x.id()), Some(m.id()));

            // 模拟点击「试一下」按钮时同帧传来的左键点击，不应把刚触发的演示立刻打断
            f.step(DT, &MouseSample { left: true, left_clicks: 1, ..click_at }, &mut body);
            assert_eq!(f.state.idle_move.as_ref().map(|x| x.id()), Some(m.id()), "desktop={desktop} {} 被触发按钮的点击误打断", m.id());

            let mut played_frames = 0usize;
            let total = ((m.duration() + 0.6) * 60.0).ceil() as usize;
            for _ in 0..total {
                f.step(DT, &click_at, &mut body);
                if f.state.idle_move.as_ref().map(|x| x.id()) == Some(m.id()) {
                    played_frames += 1;
                }
            }
            assert!(
                played_frames as f32 / 60.0 >= m.duration() - 0.1,
                "desktop={desktop} {} 应完整播放，仅播了 {played_frames} 帧",
                m.id()
            );
            assert_eq!(f.state.idle_move, None, "desktop={desktop} {} 播完后应恢复待机", m.id());
        }
    }
}

/// 测试专用新动作 1：打哈欠（验证表达力：嘴张开、闭眼、仰头、挺胸、折耳，不进入正式列表）。
const TEST_YAWN_JSON: &str = r#"{
  "schema_version": 1,
  "id": "test-yawn",
  "name": "打哈欠",
  "name_en": "Yawn",
  "group": "calm",
  "duration": 2.6,
  "weight": 2.0,
  "after_fall": true,
  "preview_at": 1.2,
  "signals": {
    "yawn": {
      "type": "keys",
      "points": [
        { "t": 0.0, "v": 0.0, "ease": "smooth" },
        { "t": 0.65, "v": 1.0, "ease": "hold" },
        { "t": 1.75, "v": 1.0, "ease": "smooth" },
        { "t": 2.6, "v": 0.0 }
      ]
    },
    "shiver": {
      "type": "wave",
      "shape": "sin",
      "period": 0.35,
      "amp": 0.15,
      "envelope": "yawn"
    }
  },
  "quadruped": [
    { "target": "mouth", "signal": "yawn", "scale": 0.95 },
    { "target": "eye_open", "signal": "yawn", "scale": -0.9 },
    { "target": "head_pitch", "signal": "yawn", "scale": 0.42 },
    { "target": "head.z", "signal": "yawn", "scale": 4.0 },
    { "target": "head.x", "signal": "yawn", "scale": -3.0 },
    { "target": "chest.z", "signal": "yawn", "scale": 3.0 },
    { "target": "ear_back", "signal": "yawn", "scale": 0.35 },
    { "target": "squash", "signal": "yawn", "scale": 0.08 },
    { "target": "head_roll", "signal": "shiver", "scale": 0.5 }
  ],
  "biped": [
    { "target": "mouth", "signal": "yawn", "scale": 0.95 },
    { "target": "eye_open", "signal": "yawn", "scale": -0.9 },
    { "target": "head_pitch", "signal": "yawn", "scale": 0.38 },
    { "target": "head.z", "signal": "yawn", "scale": 3.5 },
    { "target": "chest.z", "signal": "yawn", "scale": 2.5 },
    { "target": "squash", "signal": "yawn", "scale": 0.06 },
    { "target": "wing_l_mid.y", "signal": "yawn", "scale": 3.0 },
    { "target": "wing_l_tip.y", "signal": "yawn", "scale": 5.0 },
    { "target": "wing_r_mid.y", "signal": "yawn", "scale": -3.0 },
    { "target": "wing_r_tip.y", "signal": "yawn", "scale": -5.0 },
    { "target": "head_roll", "signal": "shiver", "scale": 0.4 }
  ],
  "picture": [
    { "target": "squash", "signal": "yawn", "scale": -0.14 },
    { "target": "rotation", "signal": "shiver", "scale": 0.2 }
  ]
}"#;

/// 测试专用新动作 2：挠痒（验证表达力：单侧后腿/翅膀抬起高频挠动 + 歪头，不进入正式列表）。
const TEST_SCRATCH_JSON: &str = r#"{
  "schema_version": 1,
  "id": "test-scratch",
  "name": "挠痒",
  "name_en": "Scratch",
  "group": "lively",
  "duration": 2.2,
  "weight": 1.2,
  "after_fall": false,
  "preview_at": 1.1,
  "signals": {
    "hold": {
      "type": "keys",
      "points": [
        { "t": 0.0, "v": 0.0, "ease": "smooth" },
        { "t": 0.4, "v": 1.0, "ease": "hold" },
        { "t": 1.75, "v": 1.0, "ease": "smooth" },
        { "t": 2.2, "v": 0.0 }
      ]
    },
    "kick": {
      "type": "wave",
      "shape": "sin",
      "period": 0.16,
      "amp": 1.0,
      "envelope": "hold"
    }
  },
  "quadruped": [
    { "target": "hip.z", "signal": "hold", "scale": -4.0 },
    { "target": "head.z", "signal": "hold", "scale": -10.0 },
    { "target": "head.y", "signal": "hold", "scale": 5.0 },
    { "target": "head_roll", "signal": "hold", "scale": 0.34 },
    { "target": "head_yaw", "signal": "hold", "scale": 0.24 },
    { "target": "ear_back", "signal": "hold", "scale": 0.25 },
    { "target": "hl.x", "signal": "hold", "scale": 24.0 },
    { "target": "hl.y", "signal": "hold", "scale": 4.0 },
    { "target": "hl.z", "signal": "hold", "scale": 34.0 },
    { "target": "hl.z", "signal": "kick", "scale": 5.5 },
    { "target": "hl.x", "signal": "kick", "scale": 3.5 }
  ],
  "biped": [
    { "target": "head_roll", "signal": "hold", "scale": 0.26 },
    { "target": "head_yaw", "signal": "hold", "scale": 0.2 },
    { "target": "head.z", "signal": "hold", "scale": -4.0 },
    { "target": "body_roll", "signal": "hold", "scale": -0.10 },
    { "target": "wing_l_mid.x", "signal": "hold", "scale": 10.0 },
    { "target": "wing_l_mid.z", "signal": "hold", "scale": 12.0 },
    { "target": "wing_l_tip.x", "signal": "hold", "scale": 18.0 },
    { "target": "wing_l_tip.y", "signal": "hold", "scale": -6.0 },
    { "target": "wing_l_tip.z", "signal": "hold", "scale": 22.0 },
    { "target": "wing_l_tip.z", "signal": "kick", "scale": 4.5 }
  ],
  "picture": [
    { "target": "rotation", "signal": "hold", "scale": 0.14 },
    { "target": "rotation", "signal": "kick", "scale": 0.08 },
    { "target": "y", "signal": "kick", "rectify": "abs", "scale": 3.0 }
  ]
}"#;

fn sample_picture_char() -> Character {
    Character {
        id: "picture-test".into(),
        name: "Picture".into(),
        category: Category::Custom,
        word: "POP!".into(),
        voice: None,
        purr: None,
        accent: [0.9, 0.7, 0.2],
        anchor: Anchor { reach: 33.0, scale: 1.0 },
        look: Look::Picture(PictureSpec {
            file: "sticker.png".into(),
            png: Vec::new(),
            placement: Placement::Standing,
            outline: [0.98, 0.98, 0.97],
            outline_width: 1.0,
        }),
        outfit: Outfit::default(),
    }
}

fn feature_pts(d: &Drawing) -> Vec<(f64, f64)> {
    match d {
        Drawing::Rig(r) => [r.head, r.ear_top, r.paw].iter().map(|p| (p.x as f64, p.y as f64)).collect(),
        Drawing::Picture(p) => {
            let (s, c) = (p.rotation.sin(), p.rotation.cos());
            [(-0.5, 0.0), (0.5, 0.0), (-0.5, 1.0), (0.5, 1.0), (0.0, 1.0)]
                .iter()
                .map(|&(x, y): &(f32, f32)| {
                    let (x, y) = (x * p.side * p.scale[0], (y - p.foot) * p.side * p.scale[1]);
                    ((p.at[0] + x * c - y * s) as f64, (p.at[1] + x * s + y * c) as f64)
                })
                .collect()
        }
    }
}

#[test]
fn validation_rejects_bad_data_with_clear_reasons_and_never_panics() {
    let base: serde_json::Value = serde_json::from_str(TEST_YAWN_JSON).unwrap();
    let mutate = |f: &dyn Fn(&mut serde_json::Value)| -> Vec<u8> {
        let mut v = base.clone();
        f(&mut v);
        serde_json::to_vec(&v).unwrap()
    };

    // 1. 版本号高于支持版本 -> 拒绝并明确提示更新软件
    let err = IdleMove::parse("future.json", &mutate(&|v| v["schema_version"] = serde_json::json!(2)))
        .err()
        .expect("更高版本号应拒绝");
    assert!(err.to_string().contains("schema_version") && err.to_string().contains("请更新软件"), "{err}");

    // 2. 不认识的字段 -> 不静默忽略，明确拒绝并提示更新软件
    let err = IdleMove::parse("unknown.json", &mutate(&|v| v["future_feature"] = serde_json::json!(true)))
        .err()
        .expect("未知顶层字段应拒绝");
    assert!(err.to_string().contains("future_feature") && err.to_string().contains("更新软件"), "{err}");

    let err = IdleMove::parse(
        "unknown-track.json",
        &mutate(&|v| v["quadruped"][0]["blend_mode"] = serde_json::json!("add")),
    )
    .err()
    .expect("轨道内未知字段应拒绝");
    assert!(err.to_string().contains("blend_mode") && err.to_string().contains("更新软件"), "{err}");

    // 3. 时长过长 / 过短 / 越界
    for bad_dur in [0.05, -1.0, 15.0, 999.0] {
        let err = IdleMove::parse("dur.json", &mutate(&|v| v["duration"] = serde_json::json!(bad_dur)))
            .err()
            .expect("越界时长应拒绝");
        assert!(err.to_string().contains("duration"), "{err}");
    }
    assert!(IdleMove::parse("preview.json", &mutate(&|v| v["preview_at"] = serde_json::json!(9.9))).is_err());
    assert!(IdleMove::parse("weight.json", &mutate(&|v| v["weight"] = serde_json::json!(0.0))).is_err());

    // 4. 时间倒序或重复时间点
    let err = IdleMove::parse(
        "reverse.json",
        &mutate(&|v| {
            v["signals"]["yawn"]["points"] = serde_json::json!([
                { "t": 0.0, "v": 0.0 },
                { "t": 1.2, "v": 1.0 },
                { "t": 0.8, "v": 0.5 },
                { "t": 2.6, "v": 0.0 }
            ]);
        }),
    )
    .err()
    .expect("时间倒序应拒绝");
    assert!(err.to_string().contains("严格递增"), "{err}");

    let err = IdleMove::parse(
        "dup-time.json",
        &mutate(&|v| {
            v["signals"]["yawn"]["points"] = serde_json::json!([
                { "t": 0.0, "v": 0.0 },
                { "t": 1.0, "v": 1.0 },
                { "t": 1.0, "v": 0.2 },
                { "t": 2.6, "v": 0.0 }
            ]);
        }),
    )
    .err()
    .expect("重复时间点应拒绝");
    assert!(err.to_string().contains("严格递增"), "{err}");

    // 5. 非数值与畸形输入
    for bad in [
        mutate(&|v| v["duration"] = serde_json::json!("long")),
        mutate(&|v| v["quadruped"][0]["scale"] = serde_json::json!("big")),
        mutate(&|v| v["signals"]["yawn"]["points"][1]["v"] = serde_json::json!(null)),
        mutate(&|v| v["signals"]["yawn"]["points"][1]["t"] = serde_json::json!(true)),
        b"".to_vec(),
        b"{".to_vec(),
        b"null".to_vec(),
        b"{\"schema_version\":1}".to_vec(),
        b"{\"schema_version\":1,\"duration\":NaN}".to_vec(),
    ] {
        assert!(IdleMove::parse("bad.json", &bad).is_err());
    }

    // 6. 曲线过多 / 信号过多 / 轨道过多 / 关键帧过多
    let too_many_signals = mutate(&|v| {
        let map = v["signals"].as_object_mut().unwrap();
        map.clear();
        for i in 0..17 {
            map.insert(format!("s{i}"), serde_json::json!({ "type": "arc", "start": 0.0, "length": 0.5, "amp": 1.0 }));
        }
        v["quadruped"] = serde_json::json!([{ "target": "head.z", "signal": "s0", "scale": 1.0 }]);
        v["biped"] = serde_json::json!([]);
        v["picture"] = serde_json::json!([]);
    });
    let err = IdleMove::parse("many-sig.json", &too_many_signals).err().expect("超过 16 个信号应拒绝");
    assert!(err.to_string().contains("signals"), "{err}");

    let too_many_tracks = mutate(&|v| {
        let list: Vec<_> = (0..65).map(|_| serde_json::json!({ "target": "head.z", "signal": "yawn", "scale": 0.01 })).collect();
        v["quadruped"] = serde_json::Value::Array(list);
    });
    assert!(IdleMove::parse("many-tracks.json", &too_many_tracks).is_err());

    let too_many_keys = mutate(&|v| {
        let pts: Vec<_> = (0..33).map(|i| serde_json::json!({ "t": i as f32 * 0.05, "v": 0.0 })).collect();
        v["signals"]["yawn"]["points"] = serde_json::Value::Array(pts);
    });
    assert!(IdleMove::parse("many-keys.json", &too_many_keys).is_err());

    // 7. 循环信号包络
    let cyclic = mutate(&|v| {
        v["signals"] = serde_json::json!({
            "a": { "type": "wave", "shape": "sin", "period": 0.5, "amp": 1.0, "envelope": "b" },
            "b": { "type": "wave", "shape": "sin", "period": 0.5, "amp": 1.0, "envelope": "a" }
        });
        v["quadruped"] = serde_json::json!([{ "target": "head.z", "signal": "a", "scale": 1.0 }]);
        v["biped"] = serde_json::json!([]);
        v["picture"] = serde_json::json!([]);
    });
    let err = IdleMove::parse("cycle.json", &cyclic).err().expect("循环包络应拒绝");
    assert!(err.to_string().contains("循环引用"), "{err}");

    // 8. 穿地、越界画布、起跳过高、转身过快或起步不为 0
    let ground_clip = mutate(&|v| {
        v["quadruped"] = serde_json::json!([{ "target": "fl.z", "signal": "yawn", "scale": -8.0 }]);
    });
    let err = IdleMove::parse("clip.json", &ground_clip).err().expect("穿地动作应拒绝");
    assert!(err.to_string().contains("穿地"), "{err}");

    let high_jump = mutate(&|v| {
        v["quadruped"] = serde_json::json!([{ "target": "lift", "signal": "yawn", "scale": 60.0 }]);
    });
    let err = IdleMove::parse("jump.json", &high_jump).err().expect("过高起跳应拒绝");
    assert!(err.to_string().contains("lift"), "{err}");

    let fast_turn = mutate(&|v| {
        v["turn"] = serde_json::json!({
            "type": "keys",
            "points": [{ "t": 0.0, "v": 0.0 }, { "t": 0.5, "v": 30.0 }]
        });
    });
    let err = IdleMove::parse("fast-turn.json", &fast_turn).err().expect("过快转身应拒绝");
    assert!(err.to_string().contains("角速度"), "{err}");

    let jump_turn = mutate(&|v| {
        v["turn"] = serde_json::json!({
            "type": "keys",
            "points": [{ "t": 0.0, "v": 1.5 }, { "t": 2.6, "v": 3.0 }]
        });
    });
    assert!(IdleMove::parse("jump-turn.json", &jump_turn).is_err());
}

#[test]
fn omitted_rig_derives_safe_fallback_and_plays_smoothly() {
    let base: serde_json::Value = serde_json::from_str(TEST_YAWN_JSON).unwrap();

    // 仅写 quadruped，省略 biped 和 picture
    let mut quad_only = base.clone();
    quad_only.as_object_mut().unwrap().remove("biped");
    quad_only.as_object_mut().unwrap().remove("picture");
    let mv_q = IdleMove::parse("quad-only.json", &serde_json::to_vec(&quad_only).unwrap()).unwrap();
    assert!(mv_q.has_authored_quadruped() && !mv_q.has_authored_biped() && !mv_q.has_authored_picture());

    // 验证在两足角色（柯尔鸭）与图片角色上确实产生了平滑的派生动作（不是静止不动）
    let duck = builtins().into_iter().find(|c| c.id == "duck").unwrap();
    let mut b_rest = Puppet::new(&duck);
    let mut b_mid = Puppet::new(&duck);
    b_rest.snap(&State::still(Act::Idle, 1.2, -0.85, 1.6));
    b_mid.snap(&State::still_idle_move(mv_q.clone(), 1.2, -0.85));
    let (Puppet::Biped(br), Puppet::Biped(bm)) = (&b_rest, &b_mid) else { unreachable!() };
    assert!((bm.pose.mouth - br.pose.mouth).abs() > 0.5, "省略 biped 时应自动映射通用通道");

    // 仅写 biped，省略 quadruped 和 picture
    let mut biped_only = base.clone();
    biped_only.as_object_mut().unwrap().remove("quadruped");
    biped_only.as_object_mut().unwrap().remove("picture");
    let mv_b = IdleMove::parse("biped-only.json", &serde_json::to_vec(&biped_only).unwrap()).unwrap();
    assert!(!mv_b.has_authored_quadruped() && mv_b.has_authored_biped() && !mv_b.has_authored_picture());
    let cat = builtins().into_iter().find(|c| c.id == "midnight").unwrap();
    let mut q_rest = Puppet::new(&cat);
    let mut q_mid = Puppet::new(&cat);
    q_rest.snap(&State::still(Act::Idle, 1.2, -0.85, 1.6));
    q_mid.snap(&State::still_idle_move(mv_b.clone(), 1.2, -0.85));
    let (Puppet::Quadruped(qr), Puppet::Quadruped(qm)) = (&q_rest, &q_mid) else { unreachable!() };
    assert!((qm.pose.mouth - qr.pose.mouth).abs() > 0.5, "省略 quadruped 时应自动映射通用通道");
}

#[test]
fn two_new_test_moves_prove_format_expressiveness_without_hard_cuts_or_ground_clip() {
    let builtin = MoveLibrary::builtin();
    assert!(builtin.get("test-yawn").is_none(), "测试新动作不应放进正式内置列表");
    assert!(builtin.get("test-scratch").is_none(), "测试新动作不应放进正式内置列表");

    let yawn = IdleMove::parse("test-yawn.json", TEST_YAWN_JSON.as_bytes()).unwrap();
    let scratch = IdleMove::parse("test-scratch.json", TEST_SCRATCH_JSON.as_bytes()).unwrap();
    assert_eq!((yawn.id(), yawn.name(), yawn.name_en()), ("test-yawn", "打哈欠", "Yawn"));
    assert_eq!((scratch.id(), scratch.name(), scratch.name_en()), ("test-scratch", "挠痒", "Scratch"));

    let mut chars: Vec<Character> = builtins()
        .into_iter()
        .filter(|c| matches!(c.id.as_str(), "midnight" | "bunny" | "corgi" | "duck"))
        .collect();
    chars.push(sample_picture_char());

    // 检查：所有内置 6 动作 + 2 个新动作在四足、两足、图片上进入/自然结束/打断均无硬切，且脚底无穿地、无无故打滑
    let all_moves: Vec<IdleMove> = builtin.items().iter().cloned().chain([yawn.clone(), scratch.clone()]).collect();
    for c in &chars {
        for mv in &all_moves {
            for (cut, next) in [(1.0, Act::Idle), (0.5, Act::Run), (0.45, Act::BothPaws), (0.6, Act::Sit)] {
                let mut s = State::still(Act::Idle, 1.0, -2.3, 1.6);
                let mut body = Puppet::new(c);
                body.snap(&s);
                let mut rng = Rng::new(7);
                let end = (cut * mv.duration() * 60.0).round() as usize;
                let mut prev_planted_q: Option<[V3; 4]> = None;
                let mut prev_planted_b: Option<[V3; 2]> = None;

                for n in 0..end + 36 {
                    let before = body.draw(&s);
                    let prev_heading = s.heading + s.spin();
                    if n == 0 {
                        s.play(Act::Idle, true);
                        s.idle_move = Some(mv.clone());
                    }
                    if n == end {
                        s.play(next, true);
                    }
                    s.step(DT as f32, &mut rng);
                    body.tick(&s, DT as f32);
                    let after = body.draw(&s);

                    // 1. 逐帧连续性检查（无硬切）
                    let dist = feature_pts(&before)
                        .iter()
                        .zip(feature_pts(&after))
                        .map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1))
                        .fold(0.0, f64::max);
                    let (limit, max_turn) = match (&before, &after) {
                        (Drawing::Picture(a), Drawing::Picture(b)) => {
                            let turn = wrap_angle(b.rotation - a.rotation).abs();
                            assert!(turn <= 16.01 / 60.0, "{} {} #{n} picture turn={turn}", c.id, mv.id());
                            (15.01, 16.01 / 60.0)
                        }
                        _ => (17.5, 0.251),
                    };
                    let turn = wrap_angle(s.heading + s.spin() - prev_heading).abs();
                    assert!(
                        dist <= limit && turn <= max_turn,
                        "{} {} cut={cut}->{next:?} #{n} dist={dist:.2} turn={turn:.3}",
                        c.id,
                        mv.id()
                    );

                    // 2. 动作播放期间检查不穿地、支撑脚不在地面无故横向/纵向打滑
                    if s.idle_move.as_ref().is_some_and(|m| m.id() == mv.id()) {
                        match &body {
                            Puppet::Quadruped(q) => {
                                let feet = [q.pose.fl, q.pose.fr, q.pose.hl, q.pose.hr];
                                for f in feet {
                                    assert!(f.z + q.pose.lift >= 0.8, "{} {} 穿地 z={}", c.id, mv.id(), f.z + q.pose.lift);
                                }
                                if let Some(prev) = prev_planted_q {
                                    // 仅对未抬离地面（z <= 5.5 且 lift < 0.5）且非整体前移/收腿的支撑脚检查打滑速度
                                    if mv.id() != "pounce" && mv.id() != "loaf" {
                                        for (a, b) in prev.iter().zip(feet.iter()) {
                                            if a.z <= 5.5 && b.z <= 5.5 && q.pose.lift < 0.5 {
                                                let slip = (b.x - a.x).hypot(b.y - a.y);
                                                assert!(slip < 0.6, "{} {} 支撑脚打滑 slip={slip:.2}", c.id, mv.id());
                                            }
                                        }
                                    }
                                }
                                prev_planted_q = Some(feet);
                            }
                            Puppet::Biped(b) => {
                                let feet = [b.pose.foot_l, b.pose.foot_r];
                                for f in feet {
                                    assert!(f.z + b.pose.lift >= 0.4, "{} {} 两足穿地 z={}", c.id, mv.id(), f.z + b.pose.lift);
                                }
                                if let Some(prev) = prev_planted_b {
                                    if mv.id() != "pounce" && mv.id() != "loaf" {
                                        for (a, b_f) in prev.iter().zip(feet.iter()) {
                                            if a.z <= 4.0 && b_f.z <= 4.0 && b.pose.lift < 0.5 {
                                                let slip = (b_f.x - a.x).hypot(b_f.y - a.y);
                                                assert!(slip < 0.6, "{} {} 两足支撑脚打滑 slip={slip:.2}", c.id, mv.id());
                                            }
                                        }
                                    }
                                }
                                prev_planted_b = Some(feet);
                            }
                            Puppet::Picture(..) => {}
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn removing_active_move_from_library_finishes_smoothly_without_crash() {
    let mut custom_spin_json: serde_json::Value =
        serde_json::from_str(include_str!("../moves/05-spin.json")).unwrap();
    custom_spin_json["id"] = "pack-spin".into();
    let pack_spin = IdleMove::parse("pack-spin.json", &serde_json::to_vec(&custom_spin_json).unwrap()).unwrap();

    for c in [
        builtins().into_iter().find(|c| c.id == "midnight").unwrap(),
        builtins().into_iter().find(|c| c.id == "duck").unwrap(),
        sample_picture_char(),
    ] {
        let mut with_pack = MoveLibrary::builtin().clone();
        with_pack.overlay(pack_spin.clone(), true);

        let mut f = Follower::new(c.anchor, 31);
        f.size = 0.72;
        f.allow_sleep = false;
        f.bat_cursor = false;
        f.idle_moves = true;
        f.set_moves(with_pack);
        f.jump(p2(500.0, 500.0));
        let mut body = Puppet::new(&c);
        body.snap(&f.state);

        // 正在播放扩展转圈动作到一半时，内容包移除该动作
        f.try_idle_move(pack_spin.clone());
        let still = at(500.0, 500.0);
        for _ in 0..45 {
            f.step(DT, &still, &mut body);
        }
        assert_eq!(f.state.idle_move.as_ref().map(|m| m.id()), Some("pack-spin"));

        // 热替换为只含内置动作的库：立即平滑收尾（spin_offset 与弹簧接管），无硬切不崩溃
        f.set_moves(MoveLibrary::builtin().clone());
        assert_eq!(f.state.idle_move, None);
        for n in 0..45 {
            let before = body.draw(&f.state);
            let prev_heading = f.state.heading + f.state.spin();
            f.step(DT, &still, &mut body);
            let after = body.draw(&f.state);
            let dist = feature_pts(&before)
                .iter()
                .zip(feature_pts(&after))
                .map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1))
                .fold(0.0, f64::max);
            let turn = wrap_angle(f.state.heading + f.state.spin() - prev_heading).abs();
            assert!(dist <= 17.5 && turn <= 0.28, "{} 移除动作收尾 #{n} dist={dist:.2} turn={turn:.3}", c.id);
        }
    }
}
