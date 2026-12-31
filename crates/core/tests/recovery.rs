use cat_core::{math::*, *};
const DT: f64 = 1. / 60.;
fn mouse(x: f64, y: f64) -> MouseSample {
    MouseSample { p: p2(x, y), ..Default::default() }
}
fn start(fall: bool, wait: f64) -> Follower {
    let mut f = Follower::new(builtins()[0].anchor, 7);
    f.jump(p2(0., 0.));
    f.sleep_wait = if fall { 4. } else { wait };
    f.fall_wait = if fall { wait } else { 4. };
    f.state.play(if fall { Act::Fall } else { Act::Sleep }, true);
    f.state.t = 4.;
    f
}
#[test]
fn independent_waits_near_and_far() {
    for fall in [false, true] {
        for wait in [0., 1., 2.5, 5.] {
            for x in [1., 2200.] {
                let mut f = start(fall, wait);
                let m = mouse(x, 0.);
                if !fall {
                    for _ in 0..54 {
                        f.step(DT, &m, &mut ());
                        assert_eq!(f.state.act, Act::Wake);
                        assert_eq!(f.pos, p2(0., 0.));
                    }
                    if !f.state.finished() {
                        f.step(DT, &m, &mut ());
                    }
                }
                let mut seen = Vec::new();
                let mut naps = 0;
                for _ in 0..(wait * 60.) as usize {
                    let was = f.state.act;
                    f.step(DT, &m, &mut ());
                    assert!(hypot(f.pos.x, f.pos.y) <= 40. * f.scale());
                    assert!(!matches!(f.state.act, Act::Play | Act::Run));
                    naps += (f.state.act == Act::Sleep && was != Act::Sleep) as usize;
                    if !seen.contains(&f.state.act) {
                        seen.push(f.state.act);
                    }
                }
                if wait >= 1. {
                    assert!(seen.contains(&Act::Walk) && seen.len() >= 2, "{seen:?}");
                    assert_eq!(seen.contains(&Act::Sit), fall);
                }
                // 只有睡醒后等得久才会再睡一次，而且不会重新计时。
                assert_eq!(naps, seen.contains(&Act::Sleep) as usize);
                assert!(naps == 0 || (!fall && wait >= 3.5));
                let before = f.pos;
                f.step(DT, &m, &mut ());
                assert_ne!(before, f.pos);
                for _ in 0..180 {
                    f.step(DT, &m, &mut ());
                }
                assert!(!f.catching_up() && f.gap < 40.);
            }
        }
    }
}

#[test]
fn chase_is_bounded_even_when_target_keeps_moving() {
    for speed in [1200., 1600., 2400.] {
        for width in [1920., 2560.] {
            for moving in [false, true] {
                let times = [60, 144].map(|hz| {
                    let dt = 1. / hz as f64;
                    let mut f = start(true, 0.);
                    f.chase_limit = speed;
                    let mut end = None;
                    for i in 0..10 * hz {
                        let t = i as f64 * dt;
                        let p = f.pos;
                        let extra = if moving { speed * t.min(3.2) } else { 0. };
                        f.step(dt, &mouse(width + extra, width * 9. / 16.), &mut ());
                        assert!(hypot(f.pos.x - p.x, f.pos.y - p.y) <= speed * dt + 1e-6);
                        if !f.catching_up() {
                            end.get_or_insert(t);
                        }
                    }
                    end.unwrap()
                });
                assert!((times[0] - times[1]).abs() < 0.06, "{times:?}");
                if moving {
                    assert!(times[0] > 3.2);
                }
                eprintln!("{speed} {width} moving={moving} {times:?}");
            }
        }
    }
}

#[test]
fn movement_does_not_skip_wait_but_click_and_wheel_do() {
    for input in [MouseSample { left_clicks: 1, ..mouse(900., 0.) }, MouseSample { scroll: 1., ..mouse(900., 0.) }] {
        let mut f = start(true, 5.);
        for n in 0..100 {
            f.step(DT, &mouse(500. + n as f64, 0.), &mut ());
            assert!(f.pos.x.abs() < 40.);
        }
        f.step(DT, &input, &mut ());
        assert!(matches!(f.cue, Some(Act::Roll | Act::LeftPaw)));
        for _ in 0..40 {
            f.step(DT, &mouse(900., 0.), &mut ());
        }
        assert!(f.pos.x > 400.);
    }
}

#[test]
fn quiet_bats_are_reachable_silent_and_interruptible() {
    for c in builtins() {
        let mut f = Follower::new(c.anchor, 7);
        let mut body = Puppet::new(&c);
        let m = mouse(500., 500.);
        f.jump(m.p);
        let mut starts = Vec::new();
        let mut active = false;
        let mut contact = false;
        for i in 0..2399 {
            f.step(DT, &m, &mut body);
            if let Some((dot, _, w)) = f.state.bat {
                assert!(f.cue.is_none() && !f.state.act.is_tap());
                if !active {
                    starts.push(i as f64 * DT);
                }
                if w > 0.95 {
                    match body.draw(&f.state) {
                        Drawing::Rig(r) => {
                            let d = (r.paw.x - ORIGIN.0 - dot.x).hypot(r.paw.y - ORIGIN.1 - dot.y);
                            contact |= d < 2.;
                        }
                        Drawing::Picture(p) => contact |= (p.at[0] - ORIGIN.0).abs() > 3.,
                    }
                }
                for interrupt in [
                    mouse(501., 500.),
                    MouseSample { left_clicks: 1, ..m },
                    MouseSample { typed: true, ..m },
                    MouseSample { scroll: 1., ..m },
                ] {
                    let mut g = f.clone();
                    g.step(DT, &interrupt, &mut ());
                    assert!(g.state.bat.is_none());
                }
            }
            active = f.state.bat.is_some();
        }
        assert!(contact, "{}", c.id);
        assert!(
            starts.len() >= 2 && (5.0..=9.).contains(&starts[0]) && (15.0..=30.1).contains(&(starts[1] - starts[0])),
            "{} {starts:?}",
            c.id
        );
    }
}

#[test]
fn stationary_pet_only_bats_within_reach() {
    for (enabled, x, expected) in [(true, 420., true), (true, 550., false), (false, 420., false)] {
        let mut f = Follower::new(builtins()[0].anchor, 7);
        f.bat_cursor = enabled;
        let home = f.pos;
        f.set_home(Some(home));
        let mut seen = false;
        for _ in 0..700 {
            f.step(DT, &mouse(x, 400.), &mut ());
            assert_eq!(f.pos, home);
            seen |= f.state.bat.is_some();
        }
        assert_eq!(seen, expected);
    }
}

#[test]
fn long_pause_uses_selected_toy_and_cannot_restart_sleep() {
    for fall in [false, true] {
        let mut f = start(fall, 5.);
        f.toy = Plaything::Fish;
        let mut previous = None;
        let mut played = false;
        let mut napped = false;
        for _ in 0..12 {
            f.jump(p2(0., 0.));
            f.state.play(if fall { Act::Fall } else { Act::Wake }, true);
            f.state.t = 4.;
            let m = mouse(1200., 500.);
            let mut acts = Vec::new();
            for _ in 0..300 {
                f.step(DT, &m, &mut ());
                if acts.last() != Some(&f.state.act) {
                    acts.push(f.state.act);
                }
                if f.state.act == Act::Play {
                    played = true;
                    assert_eq!(f.state.toy, Toy::Fish);
                }
            }
            assert_ne!(previous.as_ref(), Some(&acts));
            let naps = acts.iter().filter(|a| **a == Act::Sleep).count();
            napped |= naps == 1;
            assert!(naps <= !fall as usize, "{acts:?}");
            previous = Some(acts);
            for _ in 0..140 {
                f.step(DT, &m, &mut ());
            }
            assert!(!f.catching_up());
        }
        assert!(played);
        assert_eq!(napped, !fall);
    }
}

/// 醒来动作一定做完；其间的点击或滚动让它醒后立刻去追，不再活动。
#[test]
fn click_while_waking_skips_the_activity() {
    let far = mouse(900., 0.);
    for input in [MouseSample { left_clicks: 1, ..far }, MouseSample { scroll: 1., ..far }] {
        for at in [0, 20] {
            let mut f = start(false, 5.);
            for n in 0..54 {
                f.step(DT, if n == at { &input } else { &far }, &mut ());
                assert_eq!((f.state.act, f.pos), (Act::Wake, p2(0., 0.)));
            }
            for _ in 0..50 {
                f.step(DT, &far, &mut ());
            }
            assert!(f.pos.x > 400.);
        }
    }
}

/// 被打字唤醒后直接踩键盘。光标若已在远处，过去时也要限速。
#[test]
fn typing_wakes_straight_into_typing() {
    let mut f = Follower::new(builtins()[0].anchor, 7);
    f.sleep_wait = 5.;
    f.keyboard_interact = true;
    let m = mouse(500., 500.);
    f.jump(m.p);
    for _ in 0..120 {
        f.step(DT, &m, &mut ());
    }
    f.state.play(Act::Sleep, true);
    f.idle = 90.;
    let mut acts = Vec::new();
    for n in 0..120 {
        f.step(DT, &MouseSample { typed: n % 8 == 0, ..m }, &mut ());
        if acts.last() != Some(&f.state.act) {
            acts.push(f.state.act);
        }
    }
    assert_eq!(acts, [Act::Sleep, Act::Wake, Act::Type]);

    let mut f = start(false, 5.);
    f.keyboard_interact = true;
    let far = mouse(1900., 0.);
    for n in 0..240 {
        let before = f.pos;
        f.step(DT, &MouseSample { typed: n % 8 == 0, ..far }, &mut ());
        assert!(hypot(f.pos.x - before.x, f.pos.y - before.y) <= 1600. * DT + 1e-6);
    }
    assert!(f.gap < 40.);
}

/// 光标一直慢慢移动也能结束追赶，之后就是普通跟随。
#[test]
fn chase_ends_while_the_cursor_keeps_moving() {
    let mut f = start(true, 0.);
    let mut n = 0.;
    while n == 0. || f.catching_up() {
        n += 1.;
        assert!(n < 180.);
        f.step(DT, &mouse(900. + 5. * n, 0.), &mut ());
    }
}

#[test]
fn shaking_during_the_chase_still_knocks_it_out() {
    let mut f = start(true, 0.);
    f.step(DT, &mouse(4000., 0.), &mut ());
    let fell = (0..90).any(|n| {
        f.step(DT, &mouse(4000. + if n / 3 % 2 == 0 { 100. } else { 0. }, 0.), &mut ());
        f.state.act == Act::Fall
    });
    assert!(fell);
}

/// 桌宠先转向光标再伸爪；光标在身后或身子底下时不扒拉。
#[test]
fn stationary_pet_faces_the_cursor_it_bats() {
    for (x, y, expected) in
        [(425., 398., true), (375., 398., true), (400., 385., true), (402., 402., false), (410., 420., false)]
    {
        let mut f = Follower::new(builtins()[0].anchor, 7);
        f.set_home(Some(f.pos));
        let mut body = Puppet::new(&builtins()[0]);
        let mut hit = false;
        let mut seen = false;
        for _ in 0..700 {
            f.step(DT, &mouse(x, y), &mut body);
            let Some((dot, _, w)) = f.state.bat else { continue };
            seen = true;
            let Drawing::Rig(r) = body.draw(&f.state) else { unreachable!() };
            hit |= w > 0.95 && (r.paw.x - ORIGIN.0 - dot.x).hypot(r.paw.y - ORIGIN.1 - dot.y) < 2.;
            if w > 0.95 {
                let to = libm::atan2f(dot.y / 0.42, dot.x);
                assert!(wrap_angle(to - f.state.heading).abs() < 0.5);
            }
        }
        assert_eq!((seen, hit), (expected, expected), "{x} {y}");
    }
}
