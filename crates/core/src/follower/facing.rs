//! 桌宠停在原地时朝哪边：身体只在正面到两侧之间转，光标在上方时靠转头和抬头去看。
use super::*;
use crate::state::Gaze;
use std::f32::consts::FRAC_PI_2;

/// 没有东西可看时，离正面最多偏这么多。
const DIAGONAL: f32 = 0.8;
/// 光标越过身体中线多远才算明显到了另一侧，骨骼单位。
const MARGIN: f32 = 24.;
/// 明显到了另一侧、或只是略微偏过去时，各要停多久才换边。
const CROSS: f64 = 0.35;
const LINGER: f64 = 0.9;
/// 两次换边至少隔这么久。
const HOLD: f64 = 1.2;
/// 转身的最高速度，弧度/秒。
const TURN: f32 = 7.;

/// 停稳期间的状态；走动、玩球、进食后重新开始。
#[derive(Clone, Copy, Debug)]
pub(super) struct Rest {
    /// 身体偏向哪一侧，右为正。
    side: f32,
    /// 光标在另一侧停了多久，以及离上次换边多久。
    across: f64,
    held: f64,
    pub watching: bool,
}

/// 光标贴近脚边、可以伸爪够到的程度，0..1。坐标以脚下为原点，单位是骨骼单位。
fn near_paws(x: f32, y: f32) -> f32 {
    (1. - smooth((libm::hypotf(x, y / 0.55) - 44.) / 30.)) * (1. - smooth((y - 7.) / 10.))
}

/// 看向 `(x, y)` 时身体偏离正面多少，以及头怎么转。结果的绝对值小于 π/2，不会背对。
fn aim(x: f32, y: f32, side: f32) -> (f32, Gaze) {
    // 眼睛约在 35 高处。光标在脚边时按地面方向正对它，爪子才不会穿过身体。
    let near = near_paws(x, y);
    let depth = (30. + (35. - y).max(0.)) * (1. - near) + (4. + (-y / CAM_SIN).max(0.)) * near;
    let away = libm::atan2f(x * side, depth).max(0.);
    let above = smooth((y - 35.) / 30.);
    let body = away + (away.clamp(0.72, 1.) - away) * above;
    let reach = libm::hypotf(x, y - 55.).max(1.);
    let gaze = Gaze {
        yaw: side * (1.5 - body).clamp(0., 0.5) * (x * side).max(0.) / reach,
        up: 0.45 * ((y - 55.) / reach).max(0.),
        weight: above,
    };
    (side * body, gaze)
}

impl Follower {
    /// 桌宠伸爪前，光标要在身前够得到的地方，并且身体已经转过去。
    pub(super) fn can_reach(&self, x: f32, y: f32) -> bool {
        libm::hypotf(x, y) >= 10.
            && y <= 0.147 * x.abs()
            && wrap_angle(libm::atan2f(y / CAM_SIN, x) - self.state.heading).abs() < 0.55
    }

    /// 原地慢慢转到合适的朝向。`look` 是正在看的东西，没有时转回正面或斜侧面。
    pub(super) fn settle(&mut self, dt: f64, look: Option<P2>) {
        let k = self.scale();
        // 离正面的角度：0 正对屏幕前的人，±π/2 是两侧，再大就是背对。
        let now = wrap_angle(self.state.heading + FRAC_PI_2);
        let at = look.map(|p| (((p.x - self.pos.x) / k) as f32, ((p.y - self.pos.y) / k) as f32));
        let mut r = self.rest.unwrap_or_else(|| {
            // 差不多背对时往哪边转都行，直接转向光标那侧，少转半圈。
            let x = at.map_or(0., |a| a.0);
            let toward = if now.abs() > 2.4 && x.abs() > MARGIN { x } else { now };
            Rest { side: if toward < 0. { -1. } else { 1. }, across: 0., held: HOLD, watching: false }
        });
        r.watching = at.is_some();
        r.held += dt;
        let (goal, gaze) = if let Some((x, y)) = at {
            let past = -x * r.side;
            r.across = if past > 4. { r.across + dt } else { 0. };
            let wait = if past > MARGIN { CROSS } else { LINGER };
            if r.across >= wait && r.held >= HOLD && now.abs() <= FRAC_PI_2 {
                (r.side, r.across, r.held) = (-r.side, 0., 0.);
            }
            aim(x, y, r.side)
        } else {
            r.across = 0.;
            if now.abs() > 0.1 {
                r.side = now.signum();
            }
            (now.clamp(-DIAGONAL, DIAGONAL), Gaze::default())
        };
        self.rest = Some(r);

        let st = &mut self.state;
        st.gaze = gaze;
        // 睡着时不跟着光标转，免得趴着原地打滑。
        let asleep = matches!(st.act, Act::Sleep | Act::Wake) && now.abs() <= FRAC_PI_2;
        let want = if asleep { 0. } else { (wrap_angle(goal - now) * 5.).clamp(-TURN, TURN) };
        st.turn_rate += (want - st.turn_rate) * ease(20., dt) as f32;
        let max = st.turn_limit(dt as f32);
        st.heading = wrap_angle(st.heading + (st.turn_rate * dt as f32).clamp(-max, max));
        st.shuffle = smooth((st.turn_rate.abs() - 0.8) / 2.);
        if st.shuffle > 0. && matches!(st.act, Act::Idle | Act::Sit) {
            st.gait = 2.4;
        }
    }

    /// 离开原地去做别的事。
    pub(super) fn unsettle(&mut self) {
        self.rest = None;
        self.state.gaze = Gaze::default();
        self.state.shuffle = 0.;
        self.state.turn_rate = 0.;
    }
}
