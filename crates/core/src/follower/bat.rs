use super::*;

#[derive(Clone, Debug)]
pub(super) struct Bat {
    rng: Rng,
    due: f64,
    start: f64,
    count: usize,
    beat: f64,
    left: bool,
}

impl Bat {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0x424154);
        Self { due: rng.range(5., 9.), rng, start: 0., count: 0, beat: 0., left: false }
    }
}
impl Follower {
    pub(super) fn update_bat(&mut self, m: &MouseSample) {
        self.state.bat = None;
        let k = self.scale();
        let dx = (m.p.x - self.pos.x) / k;
        let dy = (m.p.y - self.pos.y) / k;
        let reachable = self.can_reach(dx as f32, dy as f32);
        let b = &mut self.bat;
        if !self.bat_cursor
            || self.last != Some(m.p)
            || m.typed
            || m.left
            || m.right
            || m.other
            || m.left_clicks + m.right_clicks + m.other_clicks > 0
            || m.scroll != 0.
            || m.busy
            || m.volume.is_some()
        {
            b.due = 0.;
            b.count = 0;
            return;
        }
        if b.due == 0. {
            b.due = self.clock + b.rng.range(5., 9.);
        }
        if self.pause.is_some()
            || self.chasing
            || self.game.on()
            || self.food.is_some()
            || self.manual_idle_move.is_some()
            || !matches!(self.state.act, Act::Sit | Act::Idle)
            || hypot(dx, dy / 0.55) > 44.
            // 桌宠不挪位置：光标在身子底下或身后时够不到。
            || (self.home.is_some() && !reachable)
        {
            b.count = 0;
            return;
        }
        if self.clock >= b.due {
            b.start = self.clock;
            b.count = b.rng.range(2., 5.) as usize;
            b.beat = if b.count == 2 { b.rng.range(0.5, 0.58) } else { b.rng.range(0.44, 0.49) };
            b.left = b.rng.range(0., 1.) > 0.5;
            b.due = self.clock + b.rng.range(15., 30.);
        }
        if b.count == 0 {
            return;
        }
        let beat = (self.clock - b.start) / b.beat;
        if beat >= b.count as f64 {
            b.count = 0;
            return;
        }
        let t = beat.fract() as f32;
        let weight = smooth(t / 0.44) * smooth((1. - t) / 0.38);
        self.state.bat = Some((v2(dx as f32, dy as f32), b.left ^ (beat as usize % 2 == 1), weight));
    }
}
