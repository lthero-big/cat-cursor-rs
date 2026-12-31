use cat_core::{builtins, math::*, Act, Follower, MouseSample, Screen};

fn mouse(x: f64, y: f64) -> MouseSample {
    MouseSample { p: p2(x, y), ..Default::default() }
}
fn tick(f: &mut Follower, m: MouseSample) {
    f.step(1.0 / 60.0, &m, &mut ())
}

#[test]
fn drag_drop_and_feed_every_character() {
    let all = builtins();
    assert_eq!(all.len(), 13);
    for c in all {
        let mut f = Follower::new(c.anchor, 42);
        assert!(f.home().is_none());
        f.set_home(Some(f.pos));
        let press = MouseSample { left: true, left_clicks: 1, ..mouse(400.0, 425.0) };
        tick(&mut f, press);
        tick(&mut f, MouseSample { left: true, ..mouse(100.0, 225.0) });
        assert_eq!(f.state.act, Act::Lift);
        assert_eq!(f.pos, p2(100.0, 200.0));
        tick(&mut f, mouse(110.0, 225.0));
        let home = p2(110.0, 200.0);
        assert_eq!(f.home(), Some(home));
        assert_eq!(f.state.act, Act::Idle);
        for n in 0..60 {
            tick(
                &mut f,
                MouseSample {
                    left: true,
                    left_clicks: 1,
                    right_clicks: 1,
                    scroll: 3.0,
                    ..mouse(800.0 + n as f64, 0.0)
                },
            );
            assert_eq!(f.pos, home);
            assert_eq!(f.state.act, Act::Idle);
            assert_eq!(f.cue, None);
        }
        let food = p2(350.0, 200.0);
        assert!(f.feed(food));
        assert!(!f.feed(home));
        let mut bites = 0;
        for _ in 0..480 {
            tick(&mut f, mouse(800.0, 0.0));
            assert_eq!(f.home(), Some(home));
            if f.cue == Some(Act::Eat) {
                assert!((food.x - f.pos.x).abs() <= 40.0 * f.scale());
                bites += 1;
            }
        }
        assert_eq!(bites, 1);
        assert!(f.food().is_none());
        assert_eq!(f.pos, home);
        f.set_home(None);
        tick(&mut f, mouse(800.0, 0.0));
        assert!(f.pos.x > home.x);
    }
}

#[test]
fn follow_waits_for_contact_and_resumes() {
    let mut f = Follower::new(builtins()[0].anchor, 2);
    let point = mouse(800.0, 400.0);
    assert!(f.feed(point.p));
    for _ in 0..120 {
        tick(&mut f, mouse(400.0, 400.0));
    }
    assert!(f.food().is_some());
    for _ in 0..60 {
        tick(&mut f, point);
    }
    assert_eq!(f.state.act, Act::Eat);
    for _ in 0..150 {
        tick(&mut f, mouse(-500.0, 0.0));
    }
    assert!(f.food().is_none());
    assert!(f.pos.x < 0.0);
    assert!(f.feed(point.p));
    f.step(59.9, &mouse(-500.0, 0.0), &mut ());
    assert!(f.food().is_some());
    f.step(0.1, &mouse(-500.0, 0.0), &mut ());
    assert!(f.food().is_none());
}

#[test]
fn restore_in_monitor_gap_and_click() {
    let mut f = Follower::new(builtins()[0].anchor, 2);
    f.set_home(Some(p2(-90.0, 200.0)));
    f.fit_home(&[
        Screen { min: p2(100.0, 0.0), max: p2(900.0, 600.0) },
        Screen { min: p2(-900.0, 0.0), max: p2(-100.0, 600.0) },
    ]);
    assert_eq!(f.pos, p2(-100.0 - 60.0 * f.scale(), 200.0));
    assert_eq!(f.home(), Some(f.pos));
    let p = f.pos;
    tick(&mut f, MouseSample { left_clicks: 1, ..mouse(p.x, p.y + 25.0) });
    assert_eq!(f.cue, Some(Act::Meow));
}

#[test]
fn switching_during_a_bite_consumes_only_once() {
    let mut f = Follower::new(builtins()[0].anchor, 2);
    f.set_home(Some(f.pos));
    assert!(f.feed(f.pos));
    tick(&mut f, mouse(0.0, 0.0));
    assert_eq!(f.cue, Some(Act::Eat));
    f.set_home(None);
    assert!(f.food().is_none());
    tick(&mut f, mouse(400.0, 400.0));
    assert_ne!(f.state.act, Act::Eat);
}

#[test]
fn petting_and_idle_actions_stay_at_home() {
    let mut f = Follower::new(builtins()[0].anchor, 2);
    f.set_home(Some(f.pos));
    f.toy = cat_core::Plaything::Yarn;
    for n in 0..10 {
        f.step(0.1, &mouse(if n % 2 == 0 { 389.0 } else { 411.0 }, 430.0), &mut ());
    }
    assert_eq!(f.state.act, Act::Purr);
    let mut played = false;
    for _ in 0..830 {
        f.step(0.1, &mouse(0.0, 0.0), &mut ());
        played |= f.state.act == Act::Play;
        assert_eq!(Some(f.pos), f.home());
    }
    assert!(played);
    assert_eq!(f.state.act, Act::Sleep);
}
