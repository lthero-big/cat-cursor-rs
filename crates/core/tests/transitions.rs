use cat_core::{math::*, *};
type P = (f64, f64);
fn feat(d: &Drawing) -> Vec<P> {
    match d {
        Drawing::Rig(r) => [r.head, r.ear_top, r.paw].iter().map(|p| (p.x as f64, p.y as f64)).collect(),
        Drawing::Picture(p) => {
            // 图片四角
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

const DT: f64 = 1.0 / 60.0;
fn check(cat: &mut Follower, body: &mut Puppet, input: MouseSample, name: &str, n: usize) {
    let before = cat.state.clone();
    let drawing = body.draw(&before);
    cat.step(DT, &input, body);
    compare(&before, drawing, &cat.state, body.draw(&cat.state), name, n);
}
fn compare(prev: &State, before: Drawing, state: &State, after: Drawing, name: &str, n: usize) {
    let was = prev.act;
    let heading = prev.heading + prev.spin();
    let roll = prev.roll_angle;

    let act = state.act;
    let dist = feat(&before).iter().zip(feat(&after)).map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).fold(0.0, f64::max);
    // 60 Hz：正常跑动约 12，翻滚约 17。图片转晕每帧转 π/12，角点走约 14.4。
    let (limit, turn, max_turn) = match (&before, &after) {
        (Drawing::Picture(a), Drawing::Picture(b)) => (15.01, wrap_angle(b.rotation - a.rotation), 16.01 / 60.0),
        _ => {
            assert!(wrap_angle(state.roll_angle - roll).abs() <= 16.01 / 60.0);
            // 转晕两圈 smoothstep 的峰值为 1.5 × 4π / 0.8 rad/s。
            (17.5, wrap_angle(state.heading + state.spin() - heading), if act == Act::Fall { 0.394 } else { 0.251 })
        }
    };
    assert!(dist <= limit && turn.abs() <= max_turn, "{name} #{n} {was:?}->{act:?} distance={dist} turn={turn}");
}

fn run(name: &str, c: &Character, secs: f64, f: &dyn Fn(f64, usize) -> MouseSample) {
    for seed in 0..6 {
        let mut cat = Follower::new(c.anchor, seed);
        cat.size = 0.72;
        cat.toy = Plaything::Yarn;
        let mut body = Puppet::new(c);
        cat.jump(f(0., 0).p);
        body.snap(&cat.state);
        for n in 0..(secs / DT) as usize {
            check(&mut cat, &mut body, f(n as f64 * DT + seed as f64 * 0.013, n), name, n);
        }
    }
}

#[test]
fn mouse_scripts() {
    let all = builtins();
    let at = |x: f64, y: f64| MouseSample { p: p2(x, y), ..Default::default() };
    for id in ["midnight", "frog"] {
        let c = all.iter().find(|c| c.id == id).unwrap();
        run("swipe up/down", c, 6.0, &|t, _| at(500.0, 500.0 + if (t % 1.0) < 0.5 { 0.0 } else { 400.0 }));
        run("swipe up/down smooth", c, 6.0, &|t, _| at(500.0, 500.0 + 200.0 * libm::sin(t * 9.0)));
        run("swipe left/right", c, 6.0, &|t, _| at(500.0 + if (t % 1.0) < 0.5 { 0.0 } else { 400.0 }, 500.0));
        run("wheel bursts, reversing", c, 8.0, &|t, n| MouseSample {
            scroll: if t % 1.0 < 0.35 && n % 4 == 0 {
                if (t as i64) % 2 == 0 {
                    3.0
                } else {
                    -3.0
                }
            } else {
                0.0
            },
            ..at(500.0, 500.0)
        });
        run("wheel flick then again", c, 8.0, &|t, n| MouseSample {
            scroll: if t % 0.55 < 0.05 && n % 2 == 0 { 3.0 } else { 0.0 },
            ..at(500.0, 500.0)
        });
        run("click during purr/fall", c, 12.0, &|t, n| {
            let k = t % 6.0;
            let mut m = at(
                500.0
                    + if k < 0.8 {
                        if n / 3 % 2 == 0 {
                            0.0
                        } else {
                            80.0
                        }
                    } else {
                        0.0
                    },
                500.0,
            );
            if (k > 1.0 && k < 1.02) || (k > 1.4 && k < 1.42) {
                m.left_clicks = 1;
                m.left = true;
            }
            m
        });
        run("instant reverse", c, 3., &|_, n| MouseSample {
            scroll: if n % 36 < 18 { 4. } else { -4. },
            ..at(500., 500.)
        });
        run("clicks", c, 8.0, &|t, n| MouseSample {
            left_clicks: (n % 23 == 0) as _,
            left: t % 1.0 < 0.1,
            ..at(500.0, 500.0)
        });
        run("idle 80s", c, 80.0, &|_, _| at(500.0, 500.0));
    }
}

#[test]
fn interruptions_chase_and_food() {
    for c in builtins().iter().filter(|c| matches!(c.id.as_str(), "midnight" | "frog")) {
        for act in [Act::Purr, Act::Fall] {
            let mut cat = Follower::new(c.anchor, 7);
            let mut body = Puppet::new(c);
            cat.jump(cat.pos);
            body.snap(&cat.state);
            let width = if act == Act::Fall { 100. } else { 30. };
            let mut origin = cat.pos;
            for n in 0..60 {
                origin = cat.pos;
                check(
                    &mut cat,
                    &mut body,
                    MouseSample { p: p2(400. + if n / 3 % 2 == 0 { width } else { 0. }, 400.), ..Default::default() },
                    "shake",
                    n,
                );
                if cat.state.act == act {
                    break;
                }
            }
            assert_eq!(cat.state.act, act);
            let far = MouseSample { p: p2(8000., -1800.), ..Default::default() };
            for n in 0..160 {
                if cat.state.finished() {
                    break;
                }
                let input = if n == 50 {
                    MouseSample { left: true, left_clicks: 1, ..far }
                } else if n == 60 {
                    MouseSample { scroll: 6., ..far }
                } else if act == Act::Purr {
                    MouseSample { p: cat.pos, ..Default::default() }
                } else {
                    far
                };
                check(&mut cat, &mut body, input, "interrupt", n);
                if act == Act::Purr && n == 50 {
                    assert_eq!(cat.state.act, Act::LeftPaw);
                    for i in 0..30 {
                        check(&mut cat, &mut body, far, "resume", i);
                    }
                    break;
                }
                assert_eq!(cat.state.act, act);
                if act == Act::Fall {
                    assert_eq!(cat.pos, origin);
                }
            }
            if act == Act::Fall {
                for n in 0..60 {
                    let old = cat.pos;
                    check(&mut cat, &mut body, far, "chase", n);
                    if n == 0 {
                        assert_eq!(cat.state.act, Act::Run);
                    }
                    assert!(hypot(cat.pos.x - old.x, cat.pos.y - old.y) < 220.);
                }
                assert!(cat.gap < 40.);
            }
        }
        let mut cat = Follower::new(c.anchor, 7);
        let mut body = Puppet::new(c);
        let home = cat.pos;
        cat.set_home(Some(home));
        body.snap(&cat.state);
        assert!(cat.feed(p2(600., 470.)));
        let mut ate = false;
        for n in 0..480 {
            check(&mut cat, &mut body, MouseSample::default(), "food", n);
            ate |= cat.state.act == Act::Eat;
        }
        assert!(ate);
        assert_eq!(cat.pos, home);
    }
}

#[test]
fn first_frame_between_all_actions() {
    for c in &builtins() {
        let mut body = Puppet::new(c);
        let mut rng = Rng::new(1);
        for from in Act::ALL {
            for to in Act::ALL {
                for n in [5, 17, 37, 56, 103] {
                    let prev = State::still(from, n as f32 / 60., -2.3, 2.4);
                    body.snap(&prev);
                    let before = body.draw(&prev);
                    let mut state = prev.clone();
                    state.play(to, true);
                    state.step(DT as f32, &mut rng);
                    body.tick(&state, DT as f32);
                    compare(&prev, before, &state, body.draw(&state), &c.id, n);
                }
            }
        }
    }
}

#[test]
fn typing_transitions_are_smooth() {
    let at = |x: f64, y: f64| MouseSample { p: p2(x, y), ..Default::default() };
    for c in builtins().iter().filter(|c| matches!(c.id.as_str(), "midnight" | "bunny" | "frog")) {
        // 1. 跟随模式：闲置玩具 -> 打字 -> 变速连打 -> 停手收起 -> 再打字 -> 鼠标移动/点击/滚轮打断
        let mut cat = Follower::new(c.anchor, 7);
        cat.size = 0.72;
        cat.toy = Plaything::Yarn;
        cat.keyboard_interact = true;
        let mut body = Puppet::new(c);
        cat.jump(p2(500., 500.));
        body.snap(&cat.state);
        for n in 0..1600 {
            let input = match n {
                0..900 => at(500., 500.),                                                    // 进入 Play
                900..1020 => MouseSample { typed: n % 12 == 0, ..at(500., 500.) },           // 慢速打字打断玩具
                1020..1120 => MouseSample { typed: n % 2 == 0, ..at(500., 500.) },           // 高速连打
                1120..1260 => at(500., 500.),                                                // 停手自然收起
                1260..1340 => MouseSample { typed: n % 5 == 0, ..at(500., 500.) },           // 再次进入打字
                1340..1390 => at(820., 680.),                                                // 突然大范围移动打断
                1390..1460 => MouseSample { typed: n % 4 == 0, ..at(820., 680.) },           // 停稳后再打字
                1460 => MouseSample { left: true, left_clicks: 1, ..at(820., 680.) },        // 点击打断
                1461..1520 => MouseSample { typed: n % 5 == 0, ..at(820., 680.) },           // 再进入打字
                1520..1550 => MouseSample { scroll: 5.0, ..at(820., 680.) },                 // 滚轮打断
                _ => at(820., 680.),
            };
            check(&mut cat, &mut body, input, &format!("typing-follow-{}", c.id), n);
        }

        // 2. 睡眠唤醒后进入打字，以及桌面宠物模式原地打字与投喂打断
        let mut cat = Follower::new(c.anchor, 9);
        cat.size = 0.72;
        cat.keyboard_interact = true;
        cat.set_home(Some(p2(400., 400.)));
        let mut body = Puppet::new(c);
        body.snap(&cat.state);
        for n in 0..2700 {
            check(&mut cat, &mut body, at(900., 900.), &format!("typing-sleep-{}", c.id), n);
        }
        assert_eq!(cat.state.act, Act::Sleep);
        for n in 0..240 {
            let input = MouseSample { typed: n < 120 && n % 6 == 0, ..at(900., 900.) };
            check(&mut cat, &mut body, input, &format!("typing-wake-desktop-{}", c.id), n);
        }
    }
}

#[test]
fn idle_moves_enter_finish_and_yield() {
    for c in builtins() {
        for m in IdleMove::ALL {
            // 覆盖完整自然结束、以及中途被奔跑/拍爪/打字/进食/玩耍打断，四足与图片角色均无硬切。
            for (cut, next) in [
                (1.0, Act::Idle),
                (1.15, Act::Idle),
                (0.5, Act::Run),
                (0.58, Act::BothPaws),
                (0.33, Act::Type),
                (0.42, Act::Eat),
                (0.67, Act::Play),
            ] {
                let mut s = State::default();
                let mut body = Puppet::new(&c);
                body.snap(&s);
                let mut rng = Rng::new(1);
                let end = (cut * m.duration() * 60.0).round() as usize;
                let name = format!("{} {m:?} cut={cut} to {next:?}", c.id);
                for n in 0..end + 36 {
                    let before = s.clone();
                    let drawing = body.draw(&s);
                    if n == 0 {
                        s.idle_move = Some(m);
                    }
                    if n == end {
                        s.play(next, true);
                        assert_eq!(s.idle_move, None);
                    }
                    s.step(DT as f32, &mut rng);
                    body.tick(&s, DT as f32);
                    compare(&before, drawing, &s, body.draw(&s), &name, n);
                }
            }
        }
    }
}
