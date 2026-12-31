//! 追着用户扔出的毛线球玩：跑过去、扑、左右拨，玩够了再回来。
//!
//! 球的滚动由上层计算。上层每帧填好 [`Follower::ball`]，并把 [`Follower::ball_hit`] 交给球。
use super::*;
use std::f64::consts::PI;

/// 桌面上的毛线球，逻辑坐标，y 向上。
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    /// 球心。
    pub pos: P2,
    /// 每秒移动多少点。
    pub vel: P2,
    /// 用户正抓着。
    pub grabbed: bool,
    /// 球能滚动的范围；够不到时为 `None`，例如球在另一块屏幕。
    pub area: Option<Screen>,
}

/// 球的半径，逻辑点，不随角色大小变化。
const RADIUS: f64 = 17.;
/// 球滚动时每秒减速的比例，只用来预判落点。
const DRAG: f64 = 1.5;
/// 光标离开原处多远才算“明显移动”。
const NUDGE: f64 = 12.;
/// 面朝球时略偏向屏幕前的人，看得见脸。
const TILT: f64 = 0.3;
/// 扑的过程：起跳和落地的时刻。
const LEAP: f64 = 0.3;
const LAND: f64 = 0.5;
/// 爪子碰到球的时刻。
const TOUCH: f64 = 0.16;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Off,
    /// 用户抓着球，或刚松手：看着球。
    Watch,
    Run,
    Pounce,
    Swat,
    /// 玩够了或球被收起：停一下再回去。
    Rest,
}

#[derive(Clone, Debug)]
pub(super) struct Game {
    rng: Rng,
    phase: Phase,
    /// 当前阶段过了多久。
    t: f64,
    /// 用户刚扔出、松手或推了球，应尽快去玩。
    invited: bool,
    /// 最早什么时候再去玩。
    next: f64,
    spent: f64,
    length: f64,
    hits: u32,
    /// 再拨几下就用力拍远。
    until_knock: u32,
    /// 下次靠近时用扑的。
    pounce: bool,
    left: bool,
    /// 角色在球的哪一侧，右为正。
    side: f64,
    struck: bool,
    /// 拍到时爪子的位置，之后球滚走也不跟着伸长。
    contact: V2,
    from: P2,
    seen: bool,
    grabbed: bool,
    /// 上一帧的球速；突然变快说明有人推了它。
    speed: f64,
    /// 光标的原处，以及没有明显操作的时长。
    rest: P2,
    quiet: f64,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed ^ 0x5941_524e),
            phase: Phase::Off,
            t: 0.,
            invited: false,
            next: 0.,
            spent: 0.,
            length: 0.,
            hits: 0,
            until_knock: 0,
            pounce: true,
            left: false,
            side: 1.,
            struck: false,
            contact: V2::default(),
            from: P2::default(),
            seen: false,
            grabbed: false,
            speed: 0.,
            rest: P2::default(),
            quiet: 0.,
        }
    }
    pub fn on(&self) -> bool {
        self.phase != Phase::Off
    }
    pub fn rescale(&mut self, scale: impl Fn(P2) -> P2) {
        self.from = scale(self.from);
        self.rest = scale(self.rest);
    }
    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.t = 0.;
        self.struck = false;
    }
}

impl Ball {
    /// `t` 秒后滚到哪里，碰到边会弹回。
    fn after(&self, t: f64) -> P2 {
        let k = (1. - libm::exp(-DRAG * t)) / DRAG;
        let Some(s) = self.area else { return self.pos };
        let fold = |x: f64, lo: f64, hi: f64| {
            let (lo, hi) = (lo + RADIUS, hi - RADIUS);
            if lo > hi {
                return (lo + hi) * 0.5;
            }
            let x = if x < lo { 2. * lo - x } else { x };
            (if x > hi { 2. * hi - x } else { x }).clamp(lo, hi)
        };
        p2(fold(self.pos.x + self.vel.x * k, s.min.x, s.max.x), fold(self.pos.y + self.vel.y * k, s.min.y, s.max.y))
    }
    fn speed(&self) -> f64 {
        hypot(self.vel.x, self.vel.y)
    }
}

impl Follower {
    /// 正在玩用户扔出的球，或正看着它。
    pub fn playing_ball(&self) -> bool {
        self.game.on()
    }

    /// 记下球和光标的变化。没有球时立即返回。
    pub(super) fn watch_ball(&mut self, dt: f64, m: &MouseSample) {
        let hit = self.ball_hit.take().is_some();
        self.state.ball = None;
        let g = &mut self.game;
        let Some(b) = self.ball else {
            if g.seen {
                g.seen = false;
                g.grabbed = false;
                g.invited = false;
                // 刚收起球，不马上又变出一个。
                self.play_from = self.play_from.max(self.calm + self.toy_rng.range(8., 14.));
                if g.on() && g.phase != Phase::Rest {
                    g.enter(Phase::Rest);
                }
            }
            return;
        };
        if !g.seen {
            (g.rest, g.quiet) = (m.p, 0.);
        }
        let speed = b.speed();
        if !g.seen || (g.grabbed && !b.grabbed) || (!hit && !b.grabbed && speed > g.speed + 40.) {
            g.invited = true;
            g.next = self.clock;
        }
        (g.seen, g.grabbed, g.speed) = (true, b.grabbed, speed);
        // 原处慢慢跟着光标，手抖不会累积成一次移动。
        let pressed = m.left || m.right || m.other || clicked(m);
        if hypot(m.p.x - g.rest.x, m.p.y - g.rest.y) > NUDGE || (pressed && !b.grabbed) {
            (g.rest, g.quiet) = (m.p, 0.);
        } else {
            let k = ease(1., dt);
            g.rest = p2(g.rest.x + (m.p.x - g.rest.x) * k, g.rest.y + (m.p.y - g.rest.y) * k);
            g.quiet += dt;
        }
    }

    /// 不再玩，由调用方决定接着做什么。
    pub(super) fn stop_ball(&mut self) {
        self.state.ball = None;
        let g = &mut self.game;
        if !g.on() {
            return;
        }
        // 还没碰到球就被打断，过一会儿再去；玩过了就多歇一阵。
        g.invited &= g.hits == 0 && g.phase != Phase::Rest;
        g.next = self.clock + if g.invited { 2. } else { g.rng.range(15., 30.) };
        g.enter(Phase::Off);
        self.state.bat = None;
        self.state.push = 0.;
    }

    fn leave_ball(&mut self) -> bool {
        self.stop_ball();
        if self.home.is_none() {
            self.start_chase();
        }
        false
    }

    /// 该不该现在开始玩。
    fn wants_ball(&mut self, m: &MouseSample) -> bool {
        let Some(b) = self.ball.filter(|b| b.area.is_some()) else { return false };
        let (act, g) = (self.state.act, &self.game);
        let due = self.clock >= g.next && !self.chasing;
        // 桌宠不理会别处的鼠标操作。
        let quiet = if self.home.is_some() { f64::INFINITY } else { g.quiet };
        let wants = b.grabbed
            || (g.invited && due && quiet >= 0.35)
            || (due && quiet >= 2. && act != Act::Sleep && self.pause.is_none());
        if !wants || self.typing_active || (self.home.is_none() && m.busy) {
            return false;
        }
        if act == Act::Sleep {
            self.state.play(Act::Wake, false);
        }
        self.state.act.duration().is_none() || self.state.finished()
    }

    /// 返回 true 表示本帧由这里接管位置和动作。
    pub(super) fn play_ball(&mut self, dt: f64, m: &MouseSample) -> bool {
        let follow = self.home.is_none();
        if !self.game.on() {
            if self.ball.is_none() || !self.wants_ball(m) {
                return false;
            }
            self.pause = None;
            self.hurry = false;
            self.chasing = false;
            self.chase_speed = 0.;
            self.down_at = None;
            self.dragging = false;
            self.scroll_idle = 9.;
            self.state.held = false;
            self.state.turn_rate = 0.;
            let g = &mut self.game;
            g.spent = 0.;
            g.length = g.rng.range(8., 13.5);
            g.hits = 0;
            g.until_knock = 3;
            g.pounce = true;
            g.enter(Phase::Run);
        }

        // 打断。用户松手后光标往往还在滑，看球时稍等一会儿。
        let grabbed = self.ball.is_some_and(|b| b.grabbed);
        let gone = self.ball.is_some_and(|b| b.area.is_none());
        let pressed = clicked(m) || m.left || m.right || m.other;
        let coasting = self.game.phase == Phase::Watch && !pressed;
        if gone || (follow && !grabbed && self.game.quiet == 0. && !coasting) {
            return self.leave_ball();
        }
        self.update_typing(dt, m.typed, false);
        if self.typing_active {
            return self.leave_ball();
        }
        if follow && self.food.is_some_and(|f| hypot(f.pos.x - self.pos.x, f.pos.y - self.pos.y) <= 40. * self.scale())
        {
            self.leave_ball();
            return self.try_bite(dt);
        }
        if grabbed && self.game.phase != Phase::Watch {
            self.game.enter(Phase::Watch);
        }
        if let Some(b) = self.ball {
            let k = self.scale();
            self.state.ball = Some(v2(((b.pos.x - self.pos.x) / k) as f32, ((b.pos.y - self.pos.y) / k) as f32));
        }
        if let Some(v) = m.volume.filter(|_| follow) {
            self.state.loudness = v;
            self.hit(Act::Meow);
            if matches!(self.game.phase, Phase::Pounce | Phase::Swat) {
                self.game.enter(Phase::Run);
            }
        }
        self.game.t += dt;
        if !grabbed {
            self.game.spent += dt;
        }
        let act = self.state.act;
        if !matches!(act, Act::Pounce | Act::Swat) && act.duration().is_some() && !self.state.finished() {
            self.momentum(0., dt);
            return true;
        }
        if self.home.is_some() && !matches!(self.game.phase, Phase::Watch | Phase::Rest) {
            self.unsettle();
        }
        match self.game.phase {
            Phase::Off => return false,
            Phase::Watch => {
                self.gaze(dt);
                let (t, quiet) = (self.game.t, self.game.quiet);
                if grabbed {
                    self.game.t = 0.;
                } else if t > 0.3 && (quiet >= 0.3 || !follow) {
                    self.game.enter(Phase::Run);
                    self.game.pounce = true;
                } else if t > 1. {
                    return self.leave_ball();
                }
            }
            Phase::Rest => {
                self.gaze(dt);
                if self.game.t > 0.7 {
                    self.game.invited = false;
                    return self.leave_ball();
                }
            }
            Phase::Run => self.run_to_ball(dt),
            Phase::Pounce => self.pounce(dt),
            Phase::Swat => self.swat(dt),
        }
        true
    }

    fn gaze(&mut self, dt: f64) {
        self.momentum(0., dt);
        self.state.play(Act::Idle, false);
        if self.home.is_some() {
            return self.settle(dt, self.ball.map(|b| b.pos));
        }
        // 球贴着身体时方向没有意义，保持原来的朝向。
        if let Some(b) = self.state.ball.filter(|b| b.x.hypot(b.y) > 25.) {
            self.face(libm::atan2f(b.y / 0.62, b.x), dt);
        }
    }

    /// 面朝球时的角度。
    fn ball_heading(&self) -> f32 {
        (if self.game.side > 0. { TILT - PI } else { -TILT }) as f32
    }

    /// 球在 `at` 时站在哪里，前爪刚好够到球的近侧。
    fn ball_stand(&mut self, b: &Ball, at: P2) -> P2 {
        let k = self.scale();
        let away = (self.anchor.reach as f64 + 5.) * k + RADIUS * 0.75;
        let dx = self.pos.x - at.x;
        // 留一点余量，角色正好在球上方时不会来回换边。
        if dx * self.game.side < -8. * k {
            self.game.side = dx.signum();
        }
        if let Some(s) = b.area {
            // 球贴着屏幕边时站到里侧。
            if at.x - away < s.min.x {
                self.game.side = 1.;
            } else if at.x + away > s.max.x {
                self.game.side = -1.;
            }
        }
        p2(
            at.x + self.game.side * away * libm::cos(TILT),
            at.y - RADIUS * 0.8 + away * libm::sin(TILT) * CAM_SIN as f64,
        )
    }

    /// 限速靠近，返回这一帧的速度和剩下的距离。
    fn approach(&mut self, to: P2, dt: f64) -> (f64, f64) {
        let limit = self.chase_limit * 0.6;
        let (dx, dy) = (to.x - self.pos.x, to.y - self.pos.y);
        let left = hypot(dx, dy);
        self.chase_speed = (self.chase_speed + limit * dt / 0.25).min(limit);
        let step = (left * ease(9., dt)).min(self.chase_speed * dt);
        if left > 0. {
            self.pos.x += dx * step / left;
            self.pos.y += dy * step / left;
        }
        // 下次从现在的速度接着加速。
        self.chase_speed = self.chase_speed.min(step / dt + limit * 0.2);
        let unit = step / dt / self.scale();
        self.momentum(unit, dt);
        (unit, left - step)
    }

    fn run_to_ball(&mut self, dt: f64) {
        let Some(b) = self.ball else { return };
        let k = self.scale();
        if self.game.spent >= self.game.length {
            self.game.enter(Phase::Rest);
            return self.gaze(dt);
        }
        let away = hypot(b.pos.x - self.pos.x, b.pos.y - self.pos.y);
        let lead = (away / (self.chase_limit * 0.6) + 0.1).min(0.8);
        let to = self.ball_stand(&b, b.after(lead));
        let (dx, dy) = (to.x - self.pos.x, to.y - self.pos.y);
        let (unit, left) = self.approach(to, dt);
        let aim = self.ball_heading();
        let toward = if left > 40. * k { libm::atan2(dy / 0.62, dx) as f32 } else { aim };
        self.face(toward, dt);
        let turned = wrap_angle(aim - self.state.heading).abs() < 0.5;
        let speed = b.speed();
        if turned && self.game.pounce && left < 45. * k && speed < 260. {
            self.game.pounce = false;
            self.game.from = self.pos;
            self.game.enter(Phase::Pounce);
            self.state.play(Act::Pounce, true);
        } else if turned && !self.game.pounce && left < 5. * k && speed < 60. {
            self.game.enter(Phase::Swat);
            self.state.play(Act::Swat, true);
        } else {
            let was = self.state.act;
            // 球只滚开一点时走过去就行。
            let next = if (was == Act::Run && unit > 190.) || (left > 45. * k && unit > 260.) {
                Act::Run
            } else if unit > if was == Act::Walk { 12. } else { 26. } {
                Act::Walk
            } else {
                Act::Idle
            };
            self.state.play(next, false);
            self.state.gait =
                if next == Act::Run { (unit / 390.).clamp(2., 5.) } else { (unit / 55.).clamp(1.1, 2.6) } as f32;
        }
    }

    fn pounce(&mut self, dt: f64) {
        self.face(self.ball_heading(), dt);
        let t = self.game.t;
        let Some(b) = self.ball else { return };
        let mut unit = 0.;
        if (LEAP..LAND).contains(&t) {
            let to = self.ball_stand(&b, b.pos);
            // 剩下的路在落地前走完，但不超过奔跑的速度。
            let (dx, dy) = (to.x - self.pos.x, to.y - self.pos.y);
            let left = hypot(dx, dy);
            let step = (left * (dt / (LAND - t)).min(1.)).min(self.chase_limit * 0.6 * dt);
            if left > 0. {
                self.pos.x += dx * step / left;
                self.pos.y += dy * step / left;
            }
            unit = step / dt / self.scale();
        }
        self.momentum(unit, dt);
        if t >= LAND && !self.game.struck {
            self.strike(&b, false);
        }
        if self.state.finished() {
            self.chase_speed = 0.;
            self.game.enter(Phase::Run);
        }
    }

    fn swat(&mut self, dt: f64) {
        self.face(self.ball_heading(), dt);
        let Some(b) = self.ball else { return };
        let k = self.scale();
        let t = self.game.t;
        if self.game.struck {
            self.momentum(0., dt);
        } else {
            let to = self.ball_stand(&b, b.pos);
            self.approach(to, dt);
            // 球朝着角色的一侧。
            let near = p2(b.pos.x + self.game.side * RADIUS * 0.75, b.pos.y);
            let (x, y) = ((near.x - self.pos.x) / k, (near.y - self.pos.y) / k);
            self.game.contact = v2(x.clamp(-46., 46.) as f32, y.clamp(-10., 40.) as f32);
            if t >= TOUCH {
                self.game.until_knock = self.game.until_knock.saturating_sub(1);
                self.strike(&b, self.game.until_knock == 0);
            }
        }
        let w = smooth((t / TOUCH) as f32) * smooth(((0.46 - t) / 0.22) as f32);
        self.state.bat = Some((self.game.contact, self.game.left, w));
        if self.state.finished() {
            self.state.bat = None;
            self.game.left = !self.game.left;
            self.game.enter(Phase::Run);
        }
    }

    /// 碰到球：轻轻拨开，或用力拍远。够不到就算扑空。
    fn strike(&mut self, b: &Ball, knock: bool) {
        self.game.struck = true;
        let to = self.ball_stand(b, b.pos);
        if hypot(to.x - self.pos.x, to.y - self.pos.y) > 14. * self.scale() {
            return;
        }
        let g = &mut self.game;
        let (x, mut y) = if knock { (g.rng.range(420., 620.), 0.) } else { (g.rng.range(80., 130.), 40.) };
        if knock {
            // 往屏幕中间偏，不容易卡在边上。
            let middle = b.area.map_or(b.pos.y, |s| (s.min.y + s.max.y) * 0.5);
            y = (middle - b.pos.y).clamp(-220., 220.);
            g.until_knock = g.rng.range(3., 5.) as u32;
            g.pounce = true;
        } else if g.left {
            y = -y;
        }
        g.hits += 1;
        self.ball_hit = Some(p2(-g.side * x, y));
    }
}

fn clicked(m: &MouseSample) -> bool {
    m.left_clicks + m.right_clicks + m.other_clicks > 0 || m.scroll != 0.
}
