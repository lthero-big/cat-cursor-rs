//! 猫站在哪、朝哪边、在做什么。只有计算，不碰系统接口。
//!
//! 坐标是虚拟桌面的物理像素，y 向下；`scale` 是猫所在屏幕的缩放比例，只影响距离和大小，
//! 所以跨屏时位置不需要换算。正式的动作逻辑由共用核心提供，这里只够原型使用。

/// 跟随速率，越大越跟手：每秒按 `1 - e^-rate` 的比例靠近目标，滞后约为 1/rate 秒。
pub const FOLLOW_RATE: f64 = 24.0;
/// 按住左键时的跟随速率。
pub const FOLLOW_RATE_DRAGGING: f64 = 40.0;

/// 猫的脚离指针的水平、垂直距离（100% 缩放下的像素），让身体不盖住点击位置。
const BEHIND: f64 = 36.0;
const BELOW: f64 = 8.0;
/// 反方向累计移动这么远才转身，避免手抖时左右乱转。
const TURN_AFTER: f64 = 14.0;
/// 点击和滚轮标记显示的时长（秒）。
pub const MARK_SECONDS: f64 = 0.45;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Left,
    Right,
    Middle,
    ScrollUp,
    ScrollDown,
}

/// 一帧里的鼠标状态。
#[derive(Clone, Copy, Debug, Default)]
pub struct Mouse {
    pub x: f64,
    pub y: f64,
    pub left_held: bool,
    /// 自上一帧以来新按下的次数：左、右、中。
    pub clicks: [u32; 3],
    /// 自上一帧以来的滚动量，向上为正。
    pub scroll: f64,
}

pub struct Follower {
    pub x: f64,
    pub y: f64,
    /// 朝向，从 -1（左）平滑变到 1（右）。
    pub facing: f64,
    /// 走路的程度，0 为站立，1 为奔跑。
    pub stride: f64,
    /// 走路动画的相位（弧度）。
    pub phase: f64,
    /// 坐下的程度，0 到 1。
    pub sit: f64,
    /// 正在显示的标记和已显示的秒数。
    pub mark: Option<(Mark, f64)>,
    pub clock: f64,
    rate: f64,
    rate_dragging: f64,
    side: f64,
    lean: f64,
    idle: f64,
    last: (f64, f64),
}

impl Follower {
    pub fn new(x: f64, y: f64, scale: f64, rate: f64, rate_dragging: f64) -> Self {
        let mut cat = Self {
            x, y, facing: 1.0, stride: 0.0, phase: 0.0, sit: 0.0, mark: None, clock: 0.0,
            rate, rate_dragging, side: 1.0, lean: 0.0, idle: 0.0, last: (x, y),
        };
        cat.jump(x, y, scale);
        cat
    }

    /// 直接站到指针旁边。
    pub fn jump(&mut self, x: f64, y: f64, scale: f64) {
        self.last = (x, y);
        (self.x, self.y) = self.target(x, y, scale);
        (self.stride, self.idle, self.lean, self.mark) = (0.0, 0.0, 0.0, None);
    }

    fn target(&self, x: f64, y: f64, scale: f64) -> (f64, f64) {
        (x - self.side * BEHIND * scale, y + BELOW * scale)
    }

    pub fn step(&mut self, dt: f64, mouse: &Mouse, scale: f64) {
        self.clock += dt;
        let (dx, dy) = (mouse.x - self.last.0, mouse.y - self.last.1);
        self.last = (mouse.x, mouse.y);
        let acted = dx != 0.0 || dy != 0.0 || mouse.left_held || mouse.scroll != 0.0 || mouse.clicks != [0; 3];
        self.idle = if acted { 0.0 } else { self.idle + dt };

        let limit = TURN_AFTER * scale;
        self.lean = (self.lean + dx).clamp(-limit, limit);
        if self.lean.abs() >= limit {
            self.side = self.lean.signum();
        }
        self.facing += (self.side - self.facing) * ease(18.0, dt);

        let (tx, ty) = self.target(mouse.x, mouse.y, scale);
        let pull = ease(if mouse.left_held { self.rate_dragging } else { self.rate }, dt);
        let (mx, my) = ((tx - self.x) * pull, (ty - self.y) * pull);
        self.x += mx;
        self.y += my;

        let speed = mx.hypot(my) / dt.max(1e-6) / scale;
        let wanted = if speed < 12.0 { 0.0 } else { (speed / 500.0).clamp(0.35, 1.0) };
        self.stride += (wanted - self.stride) * ease(14.0, dt);
        self.phase = (self.phase + self.stride * 26.0 * dt) % std::f64::consts::TAU;
        self.sit += (f64::from(self.idle > 1.2) - self.sit) * ease(9.0, dt);

        self.mark = self.mark.map(|(m, age)| (m, age + dt)).filter(|(_, age)| *age < MARK_SECONDS);
        let new = match mouse.clicks {
            [l, ..] if l > 0 => Some(Mark::Left),
            [_, r, _] if r > 0 => Some(Mark::Right),
            [.., m] if m > 0 => Some(Mark::Middle),
            _ if mouse.scroll > 0.0 => Some(Mark::ScrollUp),
            _ if mouse.scroll < 0.0 => Some(Mark::ScrollDown),
            _ => None,
        };
        if let Some(mark) = new {
            self.mark = Some((mark, 0.0));
        }
    }

    /// 只剩摇尾巴和眨眼时，可以降低帧率。
    pub fn resting(&self) -> bool {
        self.idle > 2.0 && self.mark.is_none() && self.stride < 0.01
    }
}

/// 与帧率无关的缓动比例。
fn ease(rate: f64, dt: f64) -> f64 {
    1.0 - (-rate * dt).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Mouse {
        Mouse { x, y, ..Default::default() }
    }

    fn settle(cat: &mut Follower, mouse: &Mouse, scale: f64) {
        for _ in 0..240 {
            cat.step(1.0 / 60.0, mouse, scale);
        }
    }

    #[test]
    fn stands_beside_the_pointer_without_covering_it() {
        for scale in [1.0, 1.5, 2.25] {
            let mut cat = Follower::new(0.0, 0.0, scale, FOLLOW_RATE, FOLLOW_RATE_DRAGGING);
            settle(&mut cat, &at(900.0, -300.0), scale);
            assert!((cat.x - (900.0 - BEHIND * scale)).abs() < 0.5);
            assert!((cat.y - (-300.0 + BELOW * scale)).abs() < 0.5);
            assert!(cat.facing > 0.99 && cat.sit > 0.99 && cat.resting());
        }
    }

    /// 匀速移动时的滞后应约为 1/速率 秒，且与帧率无关。
    #[test]
    fn lag_matches_the_rate_at_any_frame_rate() {
        let lag = |hz: f64, held: bool| {
            let mut cat = Follower::new(0.0, 0.0, 1.0, FOLLOW_RATE, FOLLOW_RATE_DRAGGING);
            let (speed, mut x) = (1000.0, 0.0);
            for _ in 0..(2.0 * hz) as usize {
                x += speed / hz;
                cat.step(1.0 / hz, &Mouse { left_held: held, ..at(x, 0.0) }, 1.0);
            }
            (x - BEHIND - cat.x) / speed
        };
        for hz in [60.0, 144.0, 240.0] {
            assert!((lag(hz, false) - 1.0 / 24.0).abs() < 0.010, "{hz}: {}", lag(hz, false));
            assert!((lag(hz, true) - 1.0 / 40.0).abs() < 0.010, "{hz}: {}", lag(hz, true));
        }
    }

    #[test]
    fn walks_then_turns_but_ignores_jitter() {
        let mut cat = Follower::new(500.0, 0.0, 1.0, FOLLOW_RATE, FOLLOW_RATE_DRAGGING);
        for i in 0..30 {
            cat.step(1.0 / 60.0, &at(500.0 + f64::from(i % 2) * 6.0, 0.0), 1.0);
        }
        assert!(cat.facing > 0.99);
        for i in 0..30 {
            cat.step(1.0 / 60.0, &at(500.0 - f64::from(i) * 10.0, 0.0), 1.0);
        }
        assert!(cat.facing < -0.9 && cat.stride > 0.3);
    }

    #[test]
    fn shows_a_mark_for_each_button_and_direction() {
        let cases = [
            (Mouse { clicks: [1, 0, 0], ..at(0.0, 0.0) }, Mark::Left),
            (Mouse { clicks: [0, 1, 0], ..at(0.0, 0.0) }, Mark::Right),
            (Mouse { clicks: [0, 0, 1], ..at(0.0, 0.0) }, Mark::Middle),
            (Mouse { scroll: 1.0, ..at(0.0, 0.0) }, Mark::ScrollUp),
            (Mouse { scroll: -1.0, ..at(0.0, 0.0) }, Mark::ScrollDown),
        ];
        for (mouse, expected) in cases {
            let mut cat = Follower::new(0.0, 0.0, 1.0, FOLLOW_RATE, FOLLOW_RATE_DRAGGING);
            cat.step(0.016, &mouse, 1.0);
            assert_eq!(cat.mark, Some((expected, 0.0)));
            settle(&mut cat, &at(0.0, 0.0), 1.0);
            assert_eq!(cat.mark, None);
        }
    }
}
