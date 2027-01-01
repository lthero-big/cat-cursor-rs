//! 桌宠停稳后正面或侧面朝外。
use cat_core::{math::*, *};
use std::f64::consts::TAU;

const DT: f64 = 1. / 60.;
const HOME: P2 = p2(900., 500.);
const AREA: Screen = Screen { min: p2(0., 0.), max: p2(1920., 1040.) };

fn mouse(p: P2) -> MouseSample {
    MouseSample { p, ..Default::default() }
}

struct Pet {
    f: Follower,
    /// 最近一段时间里转过的总角度，以及左右翻转的次数。
    turned: f64,
    flips: u32,
    side: f32,
}

impl Pet {
    fn new(id: &str, heading: f32) -> Self {
        let all = builtins();
        let c = all.iter().find(|c| c.id == id).unwrap();
        let mut f = Follower::new(c.anchor, 7);
        f.size = 0.72;
        f.state.heading = heading;
        f.set_home(Some(HOME));
        Self { f, turned: 0., flips: 0, side: 0. }
    }
    fn at(&self, x: f64, y: f64) -> P2 {
        let k = self.f.scale();
        p2(self.f.pos.x + x * k, self.f.pos.y + y * k)
    }
    /// 前进一帧。朝向不能突变。
    fn step(&mut self, m: MouseSample) {
        let (h, p) = (self.f.state.heading, self.f.pos);
        self.f.step(DT, &m, &mut ());
        let turn = wrap_angle(self.f.state.heading - h).abs();
        assert!(turn <= 0.251, "一帧转了 {turn}");
        self.turned += turn as f64;
        let c = cos(self.f.state.heading);
        if c.abs() > 0.3 {
            self.flips += (c * self.side < 0.) as u32;
            self.side = c.signum();
        }
        if matches!(self.f.state.act, Act::Idle | Act::Sit) && !self.f.playing_ball() {
            assert_eq!(self.f.pos, p, "原地滑动");
        }
    }
    fn go(&mut self, secs: f64, p: P2) {
        for _ in 0..(secs / DT).round() as usize {
            self.step(mouse(p));
        }
    }
    fn outward(&self, what: &str) {
        assert!(sin(self.f.state.heading) <= 0., "{what}：背对，朝向 {}", self.f.state.heading);
    }
    /// 停稳后不背对，也不再晃。
    fn settled(&mut self, p: P2, what: &str) {
        self.go(1.5, p);
        self.turned = 0.;
        for _ in 0..120 {
            self.step(mouse(p));
            self.outward(what);
        }
        assert!(self.turned < 0.02, "{what}：停稳后还在转 {}", self.turned);
    }
}

#[test]
fn cursor_in_every_direction() {
    for id in ["midnight", "puppy", "corgi", "frenchie"] {
        // 从各种朝向开始，包括正背对。
        for start in 0..12 {
            for n in 0..24 {
                let a = n as f64 / 24. * TAU;
                for r in [30., 80., 140., 400.] {
                    let mut pet = Pet::new(id, wrap_angle(start as f32 / 12. * 2. * PI));
                    let p = pet.at(r * a.cos(), 35. + r * a.sin());
                    let what = format!("{id} 起始 {start} 方向 {n} 距离 {r}");
                    // 1.5 秒内转好，全程不打转。
                    pet.go(1.5, p);
                    assert!(pet.turned < 4.8, "{what}：转了 {}", pet.turned);
                    pet.settled(p, &what);
                    // 光标明显在一侧时，身体也朝那一侧。
                    let watched = hypot(r * a.cos(), 35. + r * a.sin()) < 158.;
                    if watched && r * a.cos().abs() > 26. {
                        assert!(cos(pet.f.state.heading) as f64 * a.cos() > 0., "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn looks_up_at_a_cursor_above() {
    let mut pet = Pet::new("midnight", -2.35);
    for (x, side) in [(70., 1.), (-70., -1.)] {
        pet.go(3., pet.at(x, 110.));
        let s = &pet.f.state;
        assert!(s.gaze.weight > 0.99 && s.gaze.up > 0.2 && s.gaze.yaw * side > 0.1, "{:?}", s.gaze);
        // 身体斜侧，头转过去也不背对。
        assert!((0.7..=1.05).contains(&wrap_angle(s.heading + PI / 2.).abs()));
        assert!(sin(s.heading + s.gaze.yaw) <= 0.);
    }
    pet.go(3., pet.at(900., 0.));
    assert_eq!(pet.f.state.gaze, Gaze::default());
}

#[test]
fn circling_and_crossing() {
    // 光标绕一圈：全程不背对，左右各换一次。
    let mut pet = Pet::new("midnight", -0.8);
    pet.go(2., pet.at(100., 35.));
    pet.flips = 0;
    for n in 0..480 {
        let a = n as f64 / 480. * TAU;
        pet.step(mouse(pet.at(100. * a.cos(), 35. + 100. * a.sin())));
        pet.outward("绕圈");
    }
    assert!((1..=2).contains(&pet.flips), "{}", pet.flips);

    // 在中线附近来回：不换边。上方、身前、脚边都一样。
    for y in [110., 40., -10., -60.] {
        for (width, secs) in [(15., 0.7), (20., 1.4)] {
            let mut pet = Pet::new("midnight", -0.8);
            pet.go(2., pet.at(40., y));
            pet.flips = 0;
            for n in 0..900 {
                pet.step(mouse(pet.at(width * (n as f64 * DT / secs * TAU).sin(), y)));
                pet.outward("中线附近");
            }
            assert_eq!(pet.flips, 0, "高度 {y} 幅度 {width}");
        }
        // 大幅快速来回 15 秒：每次换边至少隔一段时间。
        let mut pet = Pet::new("midnight", -0.8);
        pet.go(2., pet.at(100., y));
        pet.flips = 0;
        for n in 0..900 {
            pet.step(mouse(pet.at(100. * (n as f64 * DT / 1. * TAU).cos(), y)));
            pet.outward("大幅来回");
        }
        assert!(pet.flips <= 12, "高度 {y}：翻转 {} 次", pet.flips);
    }
}

#[test]
fn turns_back_after_walking_and_eating() {
    for n in 0..16 {
        let a = n as f64 / 16. * TAU;
        for near in [false, true] {
            let mut pet = Pet::new("puppy", -2.35);
            let idle = if near { pet.at(60., 110.) } else { p2(1800., 40.) };
            assert!(pet.f.feed(p2(HOME.x + 220. * a.cos(), HOME.y + 220. * a.sin())));
            let (mut ate, mut left) = (false, false);
            for _ in 0..600 {
                pet.step(mouse(idle));
                ate |= pet.f.state.act == Act::Eat;
                left |= pet.f.pos != HOME;
                if ate && pet.f.pos == HOME {
                    break;
                }
            }
            assert!(ate && left && pet.f.pos == HOME);
            // 先站着转身，不坐着转。
            pet.turned = 0.;
            for _ in 0..90 {
                pet.step(mouse(idle));
                assert_ne!(pet.f.state.act, Act::Sit);
            }
            assert!(pet.turned < 4.8, "方向 {n}：转了 {}", pet.turned);
            pet.settled(idle, &format!("进食后，方向 {n}"));
        }
    }
}

#[test]
fn turns_back_after_the_ball() {
    for n in 0..8 {
        let a = n as f64 / 8. * TAU;
        let mut pet = Pet::new("midnight", -2.35);
        let far = p2(20., 20.);
        // 用户拿着球停在旁边：看着它，但不背对。
        let mut ball = Ball {
            pos: p2(HOME.x + 150. * a.cos(), HOME.y + 150. * a.sin()),
            vel: p2(0., 0.),
            grabbed: true,
            area: Some(AREA),
        };
        pet.f.ball = Some(ball);
        pet.go(0.1, far);
        assert!(pet.f.playing_ball());
        pet.settled(far, &format!("看球，方向 {n}"));
        ball.grabbed = false;
        pet.f.ball = Some(ball);
        let mut ran = false;
        for _ in 0..240 {
            pet.step(mouse(far));
            ran |= pet.f.pos != HOME;
        }
        assert!(ran);
        // 收起球，走回原位。
        pet.f.ball = None;
        pet.go(6., far);
        assert_eq!(pet.f.pos, HOME);
        pet.settled(far, &format!("追球后，方向 {n}"));
    }
}

#[test]
fn drop_restore_and_move_between_screens() {
    for start in 0..12 {
        let heading = wrap_angle(start as f32 / 12. * 2. * PI);
        // 拖起、放下。
        let mut pet = Pet::new("midnight", heading);
        let press = MouseSample { left: true, left_clicks: 1, ..mouse(pet.at(0., 25.)) };
        pet.step(press);
        for n in 0..30 {
            pet.step(MouseSample { left: true, ..mouse(p2(900. + n as f64 * 10., 600.)) });
        }
        assert_eq!(pet.f.state.act, Act::Lift);
        let above = p2(1190., 600.);
        pet.step(mouse(above));
        assert!(!pet.f.grabbed());
        pet.settled(above, "放下后");
        // 换屏幕。
        pet.f.state.heading = heading;
        pet.f.fit_home(&[Screen { min: p2(-900., 0.), max: p2(-100., 600.) }]);
        assert!(pet.f.pos.x < 0.);
        pet.settled(p2(1800., 0.), "换屏幕后");
    }
    // 换角色和重启都重新创建，第一帧就不背对。
    for c in builtins() {
        let mut f = Follower::new(c.anchor, 1);
        f.set_home(Some(HOME));
        for _ in 0..60 {
            f.step(DT, &mouse(p2(HOME.x, HOME.y + 90.)), &mut ());
            assert!(!f.state.faces_away(), "{}", c.id);
        }
    }
}

#[test]
fn paws_reach_forward_only() {
    let mut bats = 0;
    for n in 0..32 {
        let a = n as f64 / 32. * TAU;
        for r in [12., 25., 40.] {
            let mut pet = Pet::new("midnight", -2.35);
            let p = pet.at(r * a.cos(), r * 0.55 * a.sin());
            for _ in 0..1200 {
                pet.step(mouse(p));
                if let Some((dot, _, w)) = pet.f.state.bat.filter(|b| b.2 > 0.5) {
                    // 光标换算到地面上，要在身体前方，不能在身侧或身后。
                    let ground = libm::atan2f(dot.y / 0.42, dot.x);
                    let off = wrap_angle(ground - pet.f.state.heading).abs();
                    assert!(off < 0.6, "方向 {n} 距离 {r}：偏 {off}，伸出 {w}");
                    pet.outward("扒拉");
                    bats += 1;
                }
            }
        }
    }
    assert!(bats > 1000, "{bats}");
}

#[test]
fn sleeping_pet_does_not_turn() {
    let mut pet = Pet::new("midnight", -2.35);
    pet.go(45., p2(20., 20.));
    assert_eq!(pet.f.state.act, Act::Sleep);
    pet.go(0.5, p2(20., 20.));
    let h = pet.f.state.heading;
    pet.go(3., pet.at(120., 20.));
    assert_eq!(pet.f.state.act, Act::Sleep);
    assert!((pet.f.state.heading - h).abs() < 1e-3);
}
