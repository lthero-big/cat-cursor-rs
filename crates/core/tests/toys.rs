//! 闲置玩具（RHEA-1001）行为、轨迹、姿势与全角色兼容性测试。

use cat_core::{
    math::*,
    quadruped::{Eyes, MAX_PRIMS},
    *,
};
use std::collections::HashSet;

const DT: f64 = 1.0 / 60.0;

fn at(x: f64, y: f64) -> MouseSample {
    MouseSample { p: p2(x, y), ..Default::default() }
}

fn still() -> MouseSample {
    at(500.0, 500.0)
}

struct Live {
    f: Follower,
    body: Puppet,
}

impl Live {
    fn new(toy: Plaything, seed: u64) -> Self {
        let c = &builtins()[0];
        let mut f = Follower::new(c.anchor, seed);
        f.size = 0.72;
        f.toy = toy;
        f.jump(p2(500.0, 500.0));
        let mut live = Live { f, body: Puppet::new(c) };
        // 先稳定到 Idle，并留出一次动鼠标以触发随机 play_from / play_for 初始化
        live.go(1.5, |_, _| still());
        live
    }

    fn step(&mut self, dt: f64, m: MouseSample) {
        self.f.step(dt, &m, &mut self.body);
    }

    fn go(&mut self, secs: f64, mouse: impl Fn(f64, i32) -> MouseSample) -> HashSet<Act> {
        (0..(secs * 60.0).round() as i32)
            .map(|i| {
                self.step(DT, mouse(i as f64 * DT, i));
                self.f.state.act
            })
            .collect()
    }
}

#[test]
fn start_time_stays_in_11_to_14_seconds_after_activity() {
    let mut direct_starts = Vec::new();
    for seed in 1..=25u64 {
        let mut l = Live::new(Plaything::Yarn, seed);
        // 动一下鼠标触发一次 calm > 0 -> 0 重置，从而使用 11..14s 与 14..20s 随机值
        l.step(DT, at(505.0, 500.0));
        let mut played_at = None;
        let mut prev_act = l.f.state.act;
        let mut after_stretch = false;
        for _ in 0..(20 * 60) {
            l.step(DT, at(505.0, 500.0));
            if l.f.state.act == Act::Play {
                played_at = Some(l.f.calm);
                after_stretch = prev_act == Act::Stretch;
                break;
            }
            prev_act = l.f.state.act;
        }
        let calm = played_at.unwrap_or_else(|| panic!("种子 {seed} 在 20 秒内未开始玩耍"));
        if after_stretch {
            // 上游规则：若在 play_from 前恰好进入 1.3s 伸懒腰，等伸完立即开始玩耍
            assert!(
                (11.0..=15.4).contains(&calm),
                "种子 {seed} 伸懒腰后开始玩耍的 calm={calm:.3} 超出预期"
            );
        } else {
            assert!(
                (11.0..=14.05).contains(&calm),
                "种子 {seed} 开始玩耍的 calm={calm:.3} 超出 11–14 秒"
            );
            direct_starts.push(calm);
        }
    }
    assert!(direct_starts.len() >= 15, "直接进入玩耍的样本不足");
    let min = direct_starts.iter().copied().fold(f64::INFINITY, f64::min);
    let max = direct_starts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(max - min > 1.0, "不同种子应产生不同的开始时间：{min:.2}..{max:.2}");
}

#[test]
fn play_duration_and_rest_cycle_match_upstream() {
    let mut play_durations = Vec::new();
    let mut rest_durations = Vec::new();

    for seed in 1..=10u64 {
        let mut l = Live::new(Plaything::Yarn, seed);
        l.f.allow_sleep = false;
        // 先动一次鼠标以随机化 play_from / play_for
        l.step(DT, at(505.0, 500.0));

        let mut in_play = false;
        let mut seg_start = 0.0;
        let mut saw_first_play = false;

        for _ in 0..(120 * 60) {
            l.step(DT, at(505.0, 500.0));
            let now_play = l.f.state.act == Act::Play;
            if now_play && !in_play {
                if saw_first_play {
                    rest_durations.push(l.f.calm - seg_start);
                }
                saw_first_play = true;
                seg_start = l.f.calm;
                in_play = true;
            } else if !now_play && in_play {
                play_durations.push(l.f.calm - seg_start);
                assert_eq!(l.f.state.act, Act::Sit, "玩完一轮后应坐下休息");
                seg_start = l.f.calm;
                in_play = false;
            }
        }
    }

    assert!(play_durations.len() >= 25, "采样轮次不足：{}", play_durations.len());
    assert!(rest_durations.len() >= 20, "休息后再玩轮次不足：{}", rest_durations.len());

    for &d in &play_durations {
        assert!((13.95..=20.1).contains(&d), "单次玩耍时长 {d:.3} 超出 14–20 秒");
    }
    for &r in &rest_durations {
        assert!((7.95..=14.1).contains(&r), "休息时长 {r:.3} 超出 8–14 秒");
    }
}

#[test]
fn mouse_move_stops_play_immediately_and_toy_shrinks_away() {
    for toy in Toy::ALL {
        let mut l = Live::new(Plaything::from(toy), 42);
        assert!(!l.go(8.0, |_, _| still()).contains(&Act::Play), "{toy:?} 不应过早开玩");
        l.go(10.0, |_, _| still());
        assert_eq!(l.f.state.act, Act::Play, "{toy:?} 应正在玩");
        assert_eq!(l.f.state.toy, toy);
        assert!(l.f.state.toy_show > 0.95, "{toy:?} 应已完全显现");

        let frozen_time = l.f.state.toy_time;
        // 动鼠标立刻停止玩耍
        l.step(DT, at(560.0, 500.0));
        assert_ne!(l.f.state.act, Act::Play, "动鼠标后应立刻停玩 {toy:?}");
        assert!(
            (l.f.state.toy_time - frozen_time).abs() < 1e-4,
            "停玩后 toy_time 应冻结以便原位缩小消失"
        );
        // 0.4 秒内缩小消失
        l.go(0.4, |_, _| at(560.0, 500.0));
        assert!(l.f.state.toy_show < 0.02, "{toy:?} 应在 0.4s 内缩小消失，当前 {}", l.f.state.toy_show);
    }
}

#[test]
fn typing_prevents_and_immediately_stops_play() {
    // 持续打字时不触发玩耍
    let mut l = Live::new(Plaything::Fish, 7);
    let seen = l.go(60.0, |_, i| MouseSample { typed: i % 60 == 0, ..still() });
    assert!(!seen.contains(&Act::Play), "打字期间不应拿出玩具");

    // 玩耍途中打字立即停下，玩具缩小消失
    let mut l = Live::new(Plaything::Mouse, 7);
    l.go(16.0, |_, _| still());
    assert_eq!(l.f.state.act, Act::Play);
    assert!(l.f.state.toy_show > 0.95);

    l.step(DT, MouseSample { typed: true, ..still() });
    assert_ne!(l.f.state.act, Act::Play, "打字时应立即停下");
    assert_eq!(l.f.calm, 0.0, "打字应重置 calm");

    l.go(0.4, |_, _| still());
    assert!(l.f.state.toy_show < 0.02, "打字停玩后玩具应缩小消失");
}

#[test]
fn none_never_plays_and_any_covers_all_four_toys() {
    // “不玩”不触发
    let mut none = Live::new(Plaything::None, 3);
    let seen = none.go(39.0, |_, _| still());
    assert!(!seen.contains(&Act::Play), "Plaything::None 不应触发玩耍");

    // “随机”多次玩耍后覆盖全部四种玩具
    let mut picked = HashSet::new();
    let mut any = Live::new(Plaything::Any, 11);
    any.f.allow_sleep = false;
    let mut prev_act = any.f.state.act;
    for _ in 0..(600 * 60) {
        any.step(DT, still());
        if any.f.state.act == Act::Play && prev_act != Act::Play {
            picked.insert(any.f.state.toy);
        }
        prev_act = any.f.state.act;
        if picked.len() == Toy::ALL.len() {
            break;
        }
    }
    assert_eq!(picked.len(), 4, "Plaything::Any 应能选到全部四种玩具，实际只选到 {picked:?}");
}

#[test]
fn sleep_thresholds_differ_between_none_and_enabled_toys() {
    // 选“不玩”：40 秒后睡觉（1.5s fresh + 37s = 38.5s 未睡，再过 3s = 41.5s 已睡）
    let mut off = Live::new(Plaything::None, 5);
    let before_40 = off.go(37.0, |_, _| still());
    assert!(!before_40.contains(&Act::Sleep), "不玩模式 38.5 秒不应睡觉");
    off.go(3.5, |_, _| still());
    assert_eq!(off.f.state.act, Act::Sleep, "不玩模式超过 40 秒应睡觉");

    // 开启玩具：40 秒和 76 秒均不睡，80 秒后睡觉
    for choice in [Plaything::Yarn, Plaything::Mouse, Plaything::Feather, Plaything::Fish, Plaything::Any] {
        let mut on = Live::new(choice.clone(), 5);
        let up_to_77 = on.go(75.0, |_, _| still());
        assert!(up_to_77.contains(&Act::Play), "{choice:?} 在 76.5 秒内应玩过");
        assert!(!up_to_77.contains(&Act::Sleep), "{choice:?} 在 76.5 秒时不应睡觉");
        on.go(5.0, |_, _| still());
        assert_eq!(on.f.state.act, Act::Sleep, "{choice:?} 超过 80 秒后应睡觉");
    }
}

#[test]
fn toy_trajectories_are_smooth_and_poses_match_upstream_happy_eyes() {
    let cat = &builtins()[0];
    for toy in Toy::ALL {
        // 轨迹平滑性（与上游 SelfTest.cs 一致：120Hz 采样步长 < 5）
        let mut old = toy.spot(0.0).p;
        let mut max_jump = 0.0f32;
        for i in 1..3000 {
            let here = toy.spot(i as f32 / 120.0).p;
            max_jump = max_jump.max((here - old).length());
            old = here;
        }
        assert!(max_jump < 5.0, "{toy:?} 轨迹跳变过大：{max_jump}");

        // 真实弹簧下关节不发散
        let mut state = State::default();
        state.play_toy(toy, true);
        let mut body = Puppet::new(cat);
        let mut rng = Rng::new(9);
        let mut max_reach = 0.0f32;
        for _ in 0..1500 {
            state.step(1.0 / 60.0, &mut rng);
            body.tick(&state, 1.0 / 60.0);
            let Puppet::Quadruped(q) = &body else { unreachable!() };
            let p = &q.pose;
            for v in [p.head, p.hip, p.chest, p.fl, p.fr, p.hl, p.hr] {
                assert!(v.length().is_finite());
                max_reach = max_reach.max(v.length());
            }
        }
        assert!(max_reach < 95.0, "{toy:?} 关节伸展过大：{max_reach}");
    }

    // 开心眼睛时机：老鼠按住（3.2..4.6）、小鱼抱踢（2.6..5.3）
    let mut puppet = Puppet::new(cat);
    let eye_mode = |toy: Toy, t: f32, puppet: &mut Puppet| -> u8 {
        let s = State::still_play(toy, t, -2.35);
        puppet.snap(&s);
        let Drawing::Rig(f) = puppet.draw(&s) else { unreachable!() };
        f.uniforms.p1[2] as u8
    };
    assert_eq!(eye_mode(Toy::Mouse, 1.0, &mut puppet), Eyes::Open as u8);
    assert_eq!(eye_mode(Toy::Mouse, 3.8, &mut puppet), Eyes::Happy as u8);
    assert_eq!(eye_mode(Toy::Fish, 1.0, &mut puppet), Eyes::Open as u8);
    assert_eq!(eye_mode(Toy::Fish, 3.5, &mut puppet), Eyes::Happy as u8);
    assert_eq!(eye_mode(Toy::Yarn, 2.0, &mut puppet), Eyes::Open as u8);
    assert_eq!(eye_mode(Toy::Feather, 2.0, &mut puppet), Eyes::Open as u8);
}

#[test]
fn all_characters_including_picture_play_within_prim_limit() {
    let mut all = builtins();
    let ids: HashSet<&str> = all.iter().map(|c| c.id.as_str()).collect();
    for required in [
        "midnight",
        "marmalade",
        "fox",
        "bunny",
        "bear",
        "puppy",
        "hamster",
        "shiba",
        "corgi",
        "golden",
        "husky",
        "border-collie",
        "samoyed",
        "frenchie",
        "poodle",
    ] {
        assert!(ids.contains(required), "缺少内置角色 {required}");
    }
    all.push(Character {
        id: "sticker".into(),
        name: "Sticker".into(),
        category: Category::Custom,
        word: "POP!".into(),
        voice: None,
        purr: None,
        accent: [0.9, 0.7, 0.2],
        anchor: Anchor { reach: 33.0, scale: 1.0 },
        look: Look::Picture(PictureSpec {
            file: "sticker.png".into(),
            png: Vec::new(),
            placement: Placement::Centered,
            outline: [0.98, 0.98, 0.97],
            outline_width: 1.0,
        }),
        outfit: Outfit::default(),
    });

    for c in &all {
        for toy in Toy::ALL {
            let mut state = State::default();
            state.play_toy(toy, true);
            let mut puppet = Puppet::new(c);
            let mut rng = Rng::new(13);
            let mut saw_pic_hop = false;
            let mut saw_pic_tilt = false;

            for step in 0..420 {
                state.step(1.0 / 60.0, &mut rng);
                puppet.tick(&state, 1.0 / 60.0);
                if step % 15 != 0 {
                    continue;
                }
                match puppet.draw(&state) {
                    Drawing::Rig(f) => {
                        assert!(
                            f.prims.len() <= MAX_PRIMS,
                            "{} 玩 {toy:?} 形状数 {} 超出上限 {MAX_PRIMS}",
                            c.id,
                            f.prims.len()
                        );
                        assert!(f.head.x.is_finite() && f.head.y.is_finite());
                    }
                    Drawing::Picture(pf) => {
                        assert!(pf.at[0].is_finite() && pf.at[1].is_finite() && pf.rotation.is_finite());
                        if pf.at[1] > ORIGIN.1 + 1.0 {
                            saw_pic_hop = true;
                        }
                        if pf.rotation.abs() > 0.05 {
                            saw_pic_tilt = true;
                        }
                    }
                }
            }
            if matches!(c.look, Look::Picture(_)) {
                assert!(saw_pic_hop && saw_pic_tilt, "{} 玩耍时应摇摆跳动", c.id);
            }
        }
    }
}
