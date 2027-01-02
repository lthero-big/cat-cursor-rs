//! 上游 `SelfTest.cs` 里与跟随、动作有关的检查。没有移植的检查及原因见 `docs/porting.md`。

use cat_core::{math::*, *};
use std::{collections::HashSet, f64::consts::PI as PI64};

const DT: f64 = 1.0 / 60.0;

struct Live {
    f: Follower,
    body: Puppet,
}
fn at(x: f64, y: f64) -> MouseSample {
    MouseSample { p: p2(x, y), ..Default::default() }
}
fn still() -> MouseSample {
    at(500.0, 500.0)
}
impl Live {
    fn seeded(seed: u64) -> Live {
        let c = &builtins()[0];
        let mut f = Follower::new(c.anchor, seed);
        f.size = 0.72;
        f.jump(p2(500.0, 500.0));
        Live { f, body: Puppet::new(c) }
    }
    /// 已经安静下来的角色。
    fn fresh() -> Live {
        let mut l = Live::seeded(1);
        l.go(1.5, |_, _| still());
        l
    }
    fn step(&mut self, dt: f64, m: MouseSample) {
        self.f.step(dt, &m, &mut self.body);
    }
    /// 跑一段时间，返回出现过的动作。
    fn go(&mut self, secs: f64, mouse: impl Fn(f64, i32) -> MouseSample) -> HashSet<Act> {
        (0..(secs * 60.0) as i32)
            .map(|i| {
                self.step(DT, mouse(i as f64 * DT, i));
                self.f.state.act
            })
            .collect()
    }
    fn act(&self) -> Act {
        self.f.state.act
    }
    fn away(&self, x: f64, y: f64) -> f64 {
        hypot(self.f.pos.x - x, self.f.pos.y - y)
    }
    /// 离身体中心最远的关节有多远。
    fn reach(&self) -> f32 {
        let Puppet::Quadruped(q) = &self.body else { unreachable!() };
        let p = &q.pose;
        let far = [p.head, p.hip, p.chest, p.fl, p.fr, p.hl, p.hr].map(V3::length);
        if far.iter().any(|x| !x.is_finite()) {
            return f32::INFINITY;
        }
        far.into_iter().fold(0.0, f32::max)
    }
}
fn cues(secs: f64, mouse: impl Fn(f64, i32) -> MouseSample) -> Vec<Act> {
    let mut l = Live::fresh();
    (0..(secs * 60.0) as i32)
        .filter_map(|i| {
            l.step(DT, mouse(i as f64 * DT, i));
            l.f.cue
        })
        .collect()
}
fn pet(t: f64) -> MouseSample {
    at(500.0 + 35.0 * (t * 2.0 * PI64 * 3.0).sin(), 500.0)
}
fn shake(t: f64) -> MouseSample {
    at(500.0 + 150.0 * (t * 2.0 * PI64 * 4.0).sin(), 500.0)
}

#[test]
fn settles_with_paws_on_the_pointer() {
    let l = Live::fresh();
    assert_eq!(l.act(), Act::Idle);
    let h = l.f.state.heading;
    let paw = project_ground(cos(h) * 33.0, sin(h) * 33.0);
    let off = hypot(l.f.pos.x + paw.x as f64 * 0.72 - 500.0, l.f.pos.y + paw.y as f64 * 0.72 - 501.0);
    assert!(off < 2.0, "{off}");
}

#[test]
fn runs_and_catches_up_in_every_direction() {
    for (x, y) in [(900.0, 500.0), (100.0, 500.0), (500.0, 900.0), (500.0, 100.0)] {
        let mut l = Live::fresh();
        assert!(l.go(0.6, |_, _| at(x, y)).contains(&Act::Run), "{x} {y}");
        assert!(l.away(x, y) < 45.0, "{x} {y}");
    }
}

#[test]
fn faces_where_it_goes() {
    for a in [0.0, PI64, PI64 / 2.0, -PI64 / 2.0] {
        for v in [60.0, 150.0, 400.0] {
            let mut l = Live::fresh();
            l.go(1.0, |t, _| at(500.0 + a.cos() * v * t, 500.0 + a.sin() * v * t));
            assert!(wrap_angle(l.f.state.heading - a as f32).abs() < 0.3, "{a} {v}");
        }
    }
}

#[test]
fn turns_back_to_face_you() {
    let mut l = Live::fresh();
    l.go(2.1, |_, _| at(900.0, 500.0));
    assert!(wrap_angle(l.f.state.heading + 0.8).abs() < 0.1);
}

#[test]
fn slow_move_walks() {
    assert!(Live::fresh().go(1.0, |t, _| at(500.0 + 90.0 * t, 500.0)).contains(&Act::Walk));
}

#[test]
fn body_holds_together() {
    let mut l = Live::fresh();
    for i in 0..1200 {
        let t = i as f64 * DT;
        let mut m = at(500.0 + 380.0 * (t * 3.1).sin() * (t * 1.7).cos(), 500.0 + 300.0 * (t * 2.3).sin());
        m.left_clicks = (i % 47 == 0) as u32;
        m.scroll = if i % 200 < 30 { 6.0 } else { 0.0 };
        l.step(DT, m);
        assert!(l.reach() < 95.0, "第 {i} 帧 {}", l.reach());
    }
}

#[test]
fn survives_slow_and_stopped_clocks() {
    for dt in [0.5, 0.0] {
        let mut l = Live::fresh();
        for _ in 0..40 {
            l.step(dt, MouseSample { left_clicks: 1, ..at(900.0, 500.0) });
        }
        assert!(l.reach() < 95.0 && l.f.pos.x.is_finite() && l.f.state.turn_rate.is_finite(), "{dt}");
    }
}

#[test]
fn clicks() {
    type Click = fn(&mut MouseSample, u32);
    let kinds: [(Act, Click); 3] = [
        (Act::LeftPaw, |m, n| m.left_clicks = n),
        (Act::RightPaw, |m, n| m.right_clicks = n),
        (Act::BothPaws, |m, n| m.other_clicks = n),
    ];
    for (act, click) in kinds {
        let mouse = |_: f64, i: i32| {
            let mut m = still();
            click(&mut m, (i == 2) as u32);
            m
        };
        assert!(Live::fresh().go(0.1, mouse).contains(&act), "{act:?}");
        assert_eq!(cues(1.0, mouse), [act], "每次点击只出一声");
    }
}

#[test]
fn held_button_keeps_the_paw_down() {
    let mut l = Live::fresh();
    l.go(2.0, |_, i| MouseSample { left: true, left_clicks: (i == 0) as u32, ..still() });
    assert_eq!(l.act(), Act::LeftPaw);
    l.go(1.0, |_, _| still());
    assert_eq!(l.act(), Act::Idle);
}

#[test]
fn drag_starts_and_ends() {
    let mut l = Live::fresh();
    let seen =
        l.go(0.5, |t, i| MouseSample { left: true, left_clicks: (i == 0) as u32, ..at(500.0 + 100.0 * t, 500.0) });
    assert!(seen.contains(&Act::Drag));
    l.go(1.0, |_, _| at(550.0, 500.0));
    assert_eq!(l.act(), Act::Idle);
}

#[test]
fn scroll_after_a_stall_starts_roll_on_first_sample() {
    let mut live = Live::fresh();
    // Windows 主循环将长帧的动画步长限制在 50 ms，保留这一帧的滚轮输入。
    live.step(0.05, MouseSample { scroll: 1., ..still() });
    assert_eq!(live.act(), Act::Roll);
}

#[test]
fn scroll_rolls_and_ends() {
    let scroll = |_: f64, _: i32| MouseSample { scroll: 4.0, ..still() };
    let mut l = Live::fresh();
    assert!(l.go(0.4, scroll).contains(&Act::Roll));
    l.go(1.0, |_, _| still());
    assert_eq!(l.act(), Act::Idle);
    assert_eq!(cues(1.0, scroll), [Act::Roll]);
}

#[test]
fn volume_talks_and_busy_waits() {
    let volume = |_: f64, i: i32| MouseSample { volume: (i == 1).then_some(0.5), ..still() };
    assert!(Live::fresh().go(0.1, volume).contains(&Act::Meow));
    assert_eq!(cues(1.0, volume), [Act::Meow]);
    assert!(Live::fresh().go(0.2, |_, _| MouseSample { busy: true, ..still() }).contains(&Act::Loading));
}

#[test]
fn gentle_shake_purrs_and_hard_shake_falls() {
    let seen = Live::fresh().go(1.6, |t, _| pet(t));
    assert!(seen.contains(&Act::Purr) && !seen.contains(&Act::Fall));
    let seen = Live::fresh().go(1.6, |t, _| shake(t));
    assert!(seen.contains(&Act::Fall) && !seen.contains(&Act::Purr));
    assert_eq!(cues(1.6, |t, _| shake(t)), [Act::Fall]);
}

#[test]
fn fall_stays_put_while_purr_glides() {
    for (act, mouse) in [(Act::Fall, shake as fn(f64) -> MouseSample), (Act::Purr, pet)] {
        let mut l = Live::fresh();
        for i in 0..200 {
            if l.act() == act {
                break;
            }
            l.step(DT, mouse(i as f64 * DT));
        }
        for i in 0..100 {
            let q = i as f64 * DT * 2.2;
            let before = l.f.pos;
            l.step(DT, at(500.0 + 400.0 * q.sin(), 900.0 - 400.0 * q.cos()));
            assert_eq!(l.act(), act, "第 {i} 帧");
            if act == Act::Fall {
                assert_eq!(l.f.pos, before);
            } else if i > 30 {
                assert!(l.f.gap < 260.0, "{act:?} 落后 {}", l.f.gap);
                assert!(l.away(before.x, before.y) >= 2.0, "{act:?} 停住了");
            }
        }
    }
}

#[test]
fn sits_sleeps_and_wakes() {
    let mut l = Live::fresh();
    assert!(l.go(60.0, |_, _| still()).contains(&Act::Sit));
    assert_eq!(l.act(), Act::Sleep);
    assert!(l.go(0.3, |_, _| at(530.0, 500.0)).contains(&Act::Wake));

    let mut l = Live::fresh();
    l.f.allow_sleep = false;
    let seen = l.go(60.0, |_, _| still());
    assert!(!seen.contains(&Act::Sleep) && seen.contains(&Act::Stretch));
}

#[test]
fn moving_and_resting_are_silent() {
    assert!(cues(60.0, |t, _| at(500.0 + (300.0 * t).min(400.0), 500.0)).is_empty());
}

#[test]
fn same_input_and_seed_give_the_same_result() {
    let run = |seed| {
        let mut l = Live::seeded(seed);
        let mut out = String::new();
        for i in 0..3600 {
            let t = i as f64 * DT;
            let mut m = at(500.0 + 300.0 * (t * 0.9).sin().max(0.0), 500.0);
            m.left_clicks = (i % 500 == 0) as u32;
            l.step(DT, m);
            let Puppet::Quadruped(q) = &l.body else { unreachable!() };
            out += &format!("{:?} {:?} {:?}\n", l.f.state, l.f.pos, q.pose);
        }
        out
    };
    let one = run(1);
    assert!(one == run(1));
    assert!(one != run(2), "种子没有起作用");
}

/// 以后的逐帧角色只靠 `State` 就要能选帧和左右镜像。
#[test]
fn state_is_enough_for_frame_by_frame_characters() {
    // 走路按步态循环选帧，每帧都会出现，且按顺序播放
    let mut l = Live::fresh();
    let mut frames = Vec::new();
    for i in 0..180 {
        l.step(DT, at(500.0 + 90.0 * i as f64 * DT, 500.0));
        if l.act() == Act::Walk {
            frames.push(l.f.state.frame(8, 12.0));
        }
    }
    assert_eq!(frames.iter().collect::<HashSet<_>>().len(), 8);
    assert!(frames.windows(2).all(|w| (w[1] + 8 - w[0]) % 8 <= 1), "{frames:?}");

    // 一次性动作从第一帧播到最后一帧，不回头
    for act in Act::ALL {
        let Some(d) = act.duration() else { continue };
        let frame = |k: f32| State::still(act, d * k, -2.3, 1.6).frame(6, 12.0);
        assert_eq!((frame(0.0), frame(0.5), frame(1.0)), (0, 3, 5), "{act:?}");
    }
    // 任何动作、任何时刻都不越界
    for act in Act::ALL {
        for i in 0..200 {
            assert!(State::still(act, i as f32 * 0.05, 0.0, 1.6).frame(5, 10.0) < 5);
        }
    }

    // 左右镜像
    for (x, left) in [(900.0, false), (100.0, true)] {
        let mut l = Live::fresh();
        l.go(0.5, |_, _| at(x, 500.0));
        assert_eq!(l.f.state.faces_left(), left);
    }
    // 直着往上走时有轻微左右抖动，不来回翻面
    let mut l = Live::fresh();
    let mut flips = 0;
    let mut side = l.f.state.faces_left();
    for i in 0..180 {
        l.step(DT, at(500.0 + (i % 7) as f64 * 0.3, 500.0 + i as f64 * 3.0));
        flips += (l.f.state.faces_left() != side) as u32;
        side = l.f.state.faces_left();
    }
    assert!(flips <= 1 && l.f.state.faces_away(), "翻了 {flips} 次");
}
