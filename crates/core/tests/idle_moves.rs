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
    let mut counts: HashMap<IdleMove, usize> = HashMap::new();
    let mut total = 0usize;

    for seed in 1..=12u64 {
        let (mut f, mut body) = new_enabled("midnight", seed);
        let still = at(500.0, 500.0);
        let mut active: Option<IdleMove> = None;
        let mut last_started: Option<IdleMove> = None;

        // 模拟约 240 秒静置
        for _ in 0..14_400 {
            f.step(DT, &still, &mut body);
            let now = f.state.idle_move;
            if let Some(m) = now {
                if active != Some(m) {
                    assert_ne!(last_started, Some(m), "seed={seed} 不应连续重复同一个闲置动作 {m:?}");
                    *counts.entry(m).or_default() += 1;
                    last_started = Some(m);
                    total += 1;
                }
            }
            active = now;
        }
    }

    assert!(total >= 80, "应有足够次数的随机触发，实际 {total}");
    for m in IdleMove::ALL {
        assert!(counts.get(&m).copied().unwrap_or(0) > 0, "动作 {m:?} 未曾出现：{counts:?}");
    }
    let loaf = counts[&IdleMove::Loaf];
    let hop = counts[&IdleMove::Hop];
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
    let mut seen = Vec::new();
    for _ in 0..4800 {
        f.step(DT, &far, &mut body);
        assert_eq!(f.pos, home, "桌面宠物做闲置动作后必须仍在原位");
        if let Some(m) = f.state.idle_move {
            if seen.last() != Some(&m) {
                seen.push(m);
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
        let mut saw_move = Vec::new();
        for round in 0..16 {
            let target = if round % 2 == 0 { p2(1100.0, 500.0) } else { p2(100.0, 200.0) };
            f.jump(p2(500.0, 400.0));
            f.state.play(from, true);
            f.state.t = 4.0;
            for _ in 0..((wait + 1.2) * 60.0) as usize {
                f.step(DT, &at(target.x, target.y), &mut ());
                if let Some(m) = f.state.idle_move {
                    if fall {
                        assert!(m.spec().after_fall, "晕倒起身等待期不应抽到剧烈动作 {m:?}");
                    }
                    if !saw_move.contains(&m) {
                        saw_move.push(m);
                    }
                }
            }
        }
        assert!(!saw_move.is_empty(), "from={from:?} wait={wait} 应能用闲置小动作填充等待时间");
    }
}
