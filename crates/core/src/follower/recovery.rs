use super::*;
use std::f64::consts::{FRAC_PI_2, TAU};

/// 原地活动的种类。具体做哪几个动作见 [`Pause::acts`]。
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    Look,
    Walk,
    Stretch,
    Daze,
    Toy,
    Nap,
    Move(IdleMove),
}

impl Kind {
    pub(super) fn is_missing_move(&self, moves: &MoveLibrary) -> bool {
        matches!(self, Self::Move(m) if moves.get(m.id()).is_none())
    }
}

/// 醒来后先在原地活动，时间到了再追光标。
#[derive(Clone, Debug)]
pub(super) struct Pause {
    pub origin: P2,
    fall: bool,
    elapsed: f64,
    length: f64,
    kind: Kind,
}

impl Pause {
    pub(super) fn drop_missing_move(&mut self, moves: &MoveLibrary) {
        if self.kind.is_missing_move(moves) {
            self.kind = Kind::Look;
        }
    }
}

const WAKE: f64 = 0.9;
const STRETCH: f64 = 1.3;

/// 等待时间越长，可选的动作越丰富。每个池至少两种，这样总能避开上一次。
fn pool(fall: bool, secs: f64, toy: bool) -> Vec<Kind> {
    use Kind::*;
    match (fall, toy) {
        (true, true) if secs >= 3.5 => vec![Daze, Walk, Toy],
        (true, _) => vec![Daze, Walk],
        (false, true) if secs >= 3.5 => vec![Nap, Toy],
        (false, false) if secs >= 3.5 => vec![Nap, Stretch],
        (false, true) if secs >= 2. => vec![Stretch, Walk, Toy],
        (false, _) if secs >= 1.5 => vec![Stretch, Walk],
        (false, _) => vec![Look, Walk],
    }
}

impl Pause {
    /// 依次做的动作和各自的秒数，加起来正好是等待时间。
    fn acts(&self) -> [(Act, f64); 3] {
        let d = self.length;
        let rest = if self.fall { Act::Sit } else { Act::Idle };
        let none = (Act::Walk, 0.);
        match &self.kind {
            Kind::Walk if d < 1. => [(Act::Walk, d), none, none],
            Kind::Look | Kind::Daze if d < 1. => [(rest, d), none, none],
            Kind::Walk => [(Act::Walk, d * 0.55), (rest, d * 0.45), none],
            Kind::Look | Kind::Daze => [(rest, d * 0.55), (Act::Walk, d * 0.45), none],
            Kind::Stretch => [(Act::Stretch, STRETCH), (Act::Walk, d - STRETCH), none],
            // 举着的爪子先放下，再迈步。
            Kind::Toy => [(Act::Play, d - 1.), (rest, 0.35), (Act::Walk, 0.65)],
            Kind::Nap => {
                let nap = (d - WAKE - 0.7).min(2.);
                [(Act::Sleep, nap), (Act::Wake, WAKE), (Act::Walk, d - WAKE - nap)]
            }
            Kind::Move(m) => {
                let run = f64::from(m.duration()).min(d);
                [(Act::Idle, run), (Act::Walk, (d - run).max(0.)), none]
            }
        }
    }

    /// 此刻的动作、它已进行的秒数和总秒数。
    fn now(&self) -> (Act, f64, f64) {
        let mut t = self.elapsed;
        let acts = self.acts();
        for (act, len) in acts {
            if t < len {
                return (act, t, len);
            }
            t -= len;
        }
        // 浮点误差可能让最后一帧落在末尾之后。
        let (act, len) = acts.into_iter().rfind(|a| a.1 > 0.).unwrap();
        (act, len, len)
    }
}

impl Follower {
    /// 从当前位置加速起跑，追近后再回到普通跟随。
    pub(super) fn start_chase(&mut self) {
        self.pause = None;
        self.hurry = false;
        self.trail = Some(self.pos);
        self.chase_speed = 0.;
        self.chasing = true;
    }

    /// 睡醒和晕倒起身各自播完后再计时。返回 true 表示本帧由这里接管位置和动作。
    pub(super) fn recover(&mut self, dt: f64, m: &MouseSample, moved: f64) -> bool {
        let act = self.state.act;
        let input = m.left_clicks + m.right_clicks + m.other_clicks > 0 || m.scroll != 0.;
        // 活动里的“再睡一会儿”也用 Sleep 和 Wake，不能当成又一次睡醒。
        if self.pause.is_none() {
            if act == Act::Sleep && (moved > 0. || input || self.idle < 0.1) {
                self.idle = 0.;
                self.calm = 0.;
                self.hurry = false;
                self.state.play(Act::Wake, false);
            }
            if self.state.act == Act::Wake && !self.state.finished() {
                // 醒来动作要做完，但期间的点击和滚动要记住，做完马上去追。
                self.hurry |= input;
                self.update_typing(dt, m.typed, moved > 0. || input);
                return true;
            }
            if matches!(act, Act::Wake | Act::Fall) {
                if self.typing_active && !input && moved == 0. {
                    self.start_chase();
                    self.state.play(Act::Type, false);
                    return false;
                }
                let fall = act == Act::Fall;
                let length = if fall { self.fall_wait } else { self.sleep_wait };
                let has_idle = self.has_idle_moves();
                let mut kinds = pool(fall, length, self.toy != Plaything::None && self.ball.is_none());
                if has_idle {
                    for mv in self.moves.items() {
                        if self.enabled_idle_moves.contains(mv.id())
                            && (!fall || mv.after_fall())
                            && f64::from(mv.duration()) <= length + 1e-6
                        {
                            kinds.push(Kind::Move(mv.clone()));
                        }
                    }
                }
                let last = &mut self.last_kind[fall as usize];
                kinds.retain(|k| Some(k) != last.as_ref());
                let kind = kinds[self.recovery_rng.range(0., kinds.len() as f64) as usize].clone();
                *last = Some(kind.clone());
                if let Kind::Move(m) = &kind {
                    self.last_idle_move = Some(m.id().to_owned());
                }
                self.pause = Some(Pause { origin: self.pos, fall, elapsed: 0., length, kind });
            }
        }
        let Some(mut p) = self.pause.take() else { return false };
        // 桌面上有了真的毛线球，就不再拿着玩具玩。
        let duplicate = p.kind == Kind::Toy && self.ball.is_some();
        if input || self.hurry || duplicate || p.elapsed + 1e-8 >= p.length {
            self.state.play(Act::Idle, false);
            self.start_chase();
            return false;
        }
        let (action, t, len) = p.now();
        let side = if p.kind == Kind::Walk { -1. } else { 1. };
        // 走得久就多来回几趟，步子不会慢得像在滑。
        let trips = (len / 1.8).round().max(1.);
        let phase = t / len * trips * TAU;
        // 走路时朝向前进方向，做闲置小动作时稳住朝向，其他动作轻轻左右看。
        if let Kind::Move(m) = &p.kind {
            if action == Act::Idle {
                let front = if cos(self.state.heading) <= 0.0 { -2.35 } else { -0.8 };
                self.face(front, dt);
                if self.state.act != Act::Idle || self.state.idle_move.as_ref() != Some(m) {
                    self.state.play(Act::Idle, true);
                    self.state.idle_move = Some(m.clone());
                }
            } else {
                let swing = 1.;
                self.face((-FRAC_PI_2 + side * swing * libm::sin(phase)) as f32, dt);
                let stride = side * (len * 30.).min(32.) * self.scale();
                self.pos.x = p.origin.x + stride * 0.5 * (1. - libm::cos(phase));
                self.state.gait = 1.8;
                self.state.play(action, false);
            }
        } else {
            let swing = match action {
                Act::Walk => 1.,
                Act::Idle => 0.5,
                _ => 0.2,
            };
            self.face((-FRAC_PI_2 + side * swing * libm::sin(phase)) as f32, dt);
            if action == Act::Walk {
                let stride = side * (len * 30.).min(32.) * self.scale();
                self.pos.x = p.origin.x + stride * 0.5 * (1. - libm::cos(phase));
                self.state.gait = 1.8;
            }
            if action == Act::Play {
                if act != Act::Play {
                    self.state.toys = self.toy.clone();
                    let picked = self.toys.resolve(&self.toy, &mut self.recovery_rng);
                    self.state.play_toy_spec(picked, false);
                }
            } else {
                self.state.play(action, false);
            }
        }
        p.elapsed += dt;
        self.pause = Some(p);
        true
    }
}
