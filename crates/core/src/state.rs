use crate::{math::*, Act, Plaything, Rng, Toy, ToyLibrary, ToySpec, ToySpot};

/// 桌宠转头看上方的东西：头相对身体左转多少、额外抬多少（弧度），以及看得多专心，0..1。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gaze {
    pub yaw: f32,
    pub up: f32,
    pub weight: f32,
}

/// 动作状态机的输出：在做什么、做到哪里、朝向哪边。
///
/// 这里没有任何身体细节，任何画法（四足骨骼、单张图片，以及以后的逐帧图片）都只读它。
#[derive(Clone, Debug)]
pub struct State {
    pub act: Act,
    /// 闲置姿势，沿用当前动作的 t。
    pub idle_move: Option<crate::IdleMove>,
    /// 轻碰光标的画布相对坐标、是否左爪、伸出比例。独立于点击动作。
    pub bat: Option<(V2, bool, f32)>,
    /// 正在玩或看着的毛线球，球心相对脚下的画布坐标。
    pub ball: Option<V2>,
    /// 当前动作已进行的秒数。按住鼠标时，拍击会停在落爪的一刻。
    pub t: f32,
    /// 周期时钟，用于呼吸这类不随动作重来的细节。
    pub time: f32,
    /// 地面上的朝向（弧度）：0 向右，-π/2 朝向屏幕前的人。
    pub heading: f32,
    /// 转身速度，左转为正。
    pub turn_rate: f32,
    /// 转头看哪里；只有桌宠停在原地时才用。
    pub gaze: Gaze,
    /// 原地转身时倒换脚步的幅度，0..1；只有桌宠用。
    pub shuffle: f32,
    /// 加速为正，刹车为负，-1..1。
    pub push: f32,
    /// 步态循环走到哪里，0..1。
    pub phase: f32,
    /// 每秒几个步态循环。
    pub gait: f32,
    /// 鼠标键还按着。
    pub held: bool,
    pub roll_angle: f32,
    pub roll_speed: f32,
    /// 说话时的音量，0..1。
    pub loudness: f32,
    /// 允许玩哪种玩具的偏好。
    pub toys: Plaything,
    /// 当前正在玩（或刚收起）的具体玩具玩法。
    pub toy: Toy,
    /// 当前正在玩（或刚收起）的玩具数据规格。
    pub toy_spec: ToySpec,
    /// 玩具轨迹的时钟；停下玩耍后冻结，便于在原位缩小消失。
    pub toy_time: f32,
    /// 玩具的显现比例，0..1；开始玩时放大出现，停止后缩小消失。
    pub toy_show: f32,
    /// 小键盘的显现比例，0..1；开始打字时放大出现，停止后缩小收起。
    pub key_show: f32,
    /// 左前爪踩键盘的按压强度，0..1；每次落左爪抬升并平滑回弹。
    pub key_left_press: f32,
    /// 右前爪踩键盘的按压强度，0..1；每次落右爪抬升并平滑回弹。
    pub key_right_press: f32,
    /// 当前打字节奏快慢，0..1；打得越快数值越高。
    pub key_tempo: f32,
    pub key_zones: [crate::KeyZone; 2],
    zone_age: [Option<f32>; 2],
    /// 累计落爪拍数。
    pub key_taps: u32,
    /// 上一个动作。
    pub from: Act,
    /// 动作每开始一次加一，画法靠它发现“换动作”或“同一动作重来”。
    pub starts: u32,
    spin_offset: f32,
    left: bool,
    blink_at: f32,
    twitch_at: f32,
}

impl Default for State {
    fn default() -> Self {
        State {
            act: Act::Idle,
            idle_move: None,
            bat: None,
            ball: None,
            t: 0.0,
            time: 0.0,
            heading: -2.3,
            turn_rate: 0.0,
            gaze: Gaze::default(),
            shuffle: 0.0,
            push: 0.0,
            phase: 0.0,
            gait: 1.3,
            held: false,
            roll_angle: 0.0,
            roll_speed: 5.0,
            loudness: 0.7,
            toys: Plaything::Yarn,
            toy: Toy::Yarn,
            toy_spec: ToySpec::default(),
            toy_time: 0.0,
            toy_show: 0.0,
            key_show: 0.0,
            key_left_press: 0.0,
            key_right_press: 0.0,
            key_tempo: 0.0,
            key_taps: 0,
            key_zones: crate::KeyZone::REST,
            zone_age: [None; 2],
            from: Act::Idle,
            starts: 0,
            spin_offset: 0.0,
            left: true,
            blink_at: 2.0,
            twitch_at: 3.0,
        }
    }
}

impl State {
    /// 某个动作进行到第 `t` 秒的样子，用来出静态图。
    pub fn still(act: Act, t: f32, heading: f32, gait: f32) -> Self {
        let mut s = State { heading, gait, ..State::default() };
        s.play(act, false);
        s.t = t;
        s.toy_time = t;
        s.toy_show = if act == Act::Play { 1.0 } else { 0.0 };
        if act == Act::Type {
            s.key_show = 1.0;
            s.key_tempo = 0.55;
            let beats = (t / 0.24).max(0.0);
            let step = beats.floor() as u32;
            let q = frac(beats);
            let cur = libm::expf(-4.5 * q);
            let prev = libm::expf(-4.5 * (q + 1.0));
            if step.is_multiple_of(2) {
                s.key_left_press = cur;
                s.key_right_press = prev;
            } else {
                s.key_left_press = prev;
                s.key_right_press = cur;
            }
            s.key_taps = step + 1;
        }
        s.time = t;
        s.phase = t * gait;
        if act == Act::Roll {
            s.roll_angle = wrap_angle(t * s.roll_speed);
        }
        s.left = cos(heading) <= 0.0;
        s
    }

    /// 玩某种具体玩具进行到第 `t` 秒的静态状态。
    pub fn still_play(toy: Toy, t: f32, heading: f32) -> Self {
        let mut s = State::still(Act::Play, t, heading, 1.6);
        s.toys = Plaything::from(toy);
        s.toy = toy;
        s.toy_spec = ToyLibrary::builtin().for_behavior(toy).clone();
        s
    }

    /// 某个闲置小动作进行到第 `t` 秒的静态状态，供预览与动作卡片展示使用。
    pub fn still_idle_move(m: crate::IdleMove, t: f32, heading: f32) -> Self {
        let mut s = State::still(Act::Idle, t, heading, 1.6);
        s.idle_move = Some(m);
        s
    }

    pub fn play(&mut self, act: Act, restart: bool) {
        if act == self.act && !restart {
            return;
        }
        self.spin_offset = wrap_angle(self.spin());
        self.idle_move = None;
        if !matches!(act, Act::Idle | Act::Sit | Act::Swat) {
            self.bat = None;
        }
        self.from = self.act;
        self.act = act;
        self.t = 0.0;
        self.starts = self.starts.wrapping_add(1);

        if act == Act::Play {
            match &self.toys {
                Plaything::None | Plaything::Yarn | Plaything::Custom(_) => {
                    self.toy = Toy::Yarn;
                    self.toy_spec = ToyLibrary::builtin().for_behavior(Toy::Yarn).clone();
                }
                Plaything::Mouse => {
                    self.toy = Toy::Mouse;
                    self.toy_spec = ToyLibrary::builtin().for_behavior(Toy::Mouse).clone();
                }
                Plaything::Feather => {
                    self.toy = Toy::Feather;
                    self.toy_spec = ToyLibrary::builtin().for_behavior(Toy::Feather).clone();
                }
                Plaything::Fish => {
                    self.toy = Toy::Fish;
                    self.toy_spec = ToyLibrary::builtin().for_behavior(Toy::Fish).clone();
                }
                Plaything::Any => {}
            }
        }
    }

    /// 进入玩耍状态并指定具体玩具（`Plaything::Any` 抽签后调用）。
    pub fn play_toy(&mut self, toy: Toy, restart: bool) {
        self.play_toy_spec(ToyLibrary::builtin().for_behavior(toy).clone(), restart);
    }

    /// 进入玩耍状态并指定数据驱动玩具规格。
    pub fn play_toy_spec(&mut self, spec: ToySpec, restart: bool) {
        if self.act == Act::Play && !restart {
            return;
        }
        self.play(Act::Play, restart);
        self.toy = spec.behavior;
        self.toy_spec = spec;
    }

    /// 当前玩具在猫空间的位置与朝向。
    pub fn toy_spot(&self) -> ToySpot {
        self.toy_spec.spot(self.toy_time)
    }

    pub fn tap_zone(&mut self, zone: crate::KeyZone) {
        let i = usize::from(!zone.left());
        self.key_zones[i] = zone;
        self.zone_age[i] = Some(0.);
        self.key_taps = self.key_taps.wrapping_add(1);
    }

    /// 无区域信息时沿用交替节奏。
    pub fn tap_key(&mut self, left: bool) {
        self.tap_zone(crate::KeyZone::REST[usize::from(!left)]);
    }

    fn spin_return(&self, dt: f32) -> f32 {
        self.spin_offset.clamp(-8.0 * dt, 8.0 * dt)
    }

    /// 打断呼噜后，回正和转身共用原来的转速上限。
    pub(crate) fn turn_limit(&self, dt: f32) -> f32 {
        // 伸爪时转身会放大爪尖位移，随键盘收起恢复常速。
        ((15. - 9. * self.key_show.sqrt()) * dt - self.spin_return(dt).abs()).max(0.)
    }

    pub fn step(&mut self, dt: f32, rng: &mut Rng) {
        self.spin_offset -= self.spin_return(dt);
        // f32 累加数天后，一帧的增量会被舍掉。按常用角频率的整周期回绕，
        // 同步平移绝对截止时间，并保留至少一分钟，避免重新触发入场和睡眠过渡。
        const PERIOD: f32 = 1000. * std::f32::consts::TAU;
        if self.time >= PERIOD + 60. {
            let shift = ((self.time - 60.) / PERIOD).floor() * PERIOD;
            self.time -= shift;
            self.blink_at -= shift;
            self.twitch_at -= shift;
        }
        if self.t >= PERIOD + 60. {
            self.t -= ((self.t - 60.) / PERIOD).floor() * PERIOD;
        }
        self.time += dt;
        if self.held && self.act.is_tap() && self.t > 0.16 {
            self.t = 0.16;
        } else {
            self.t += dt;
        }
        if let Some(d) = self.act.duration() {
            self.t = self.t.min(d);
        }
        if self.act == Act::Play {
            self.toy_time = self.t;
        }
        let target_show = if self.act == Act::Play { 1.0 } else { 0.0 };
        let show_rate = if self.act == Act::Play { 9.0 } else { 16.0 };
        self.toy_show += (target_show - self.toy_show) * (1.0 - libm::expf(-show_rate * dt));
        let target_key = if self.act == Act::Type { 1.0 } else { 0.0 };
        let key_rate = if self.act == Act::Type { 10.0 } else { 14.0 };
        self.key_show += (target_key - self.key_show) * (1.0 - libm::expf(-key_rate * dt));
        let press_decay = libm::expf(-(8.5 + 6.5 * self.key_tempo) * dt);
        self.key_left_press *= press_decay;
        self.key_right_press *= press_decay;
        // 在最小拍距内完成抬落，换区时爪子已回到上方。
        for (age, press) in self.zone_age.iter_mut().zip([&mut self.key_left_press, &mut self.key_right_press]) {
            if let Some(t) = age {
                *t += dt;
                let u = (1. - (*t - 0.045).abs() / 0.045).max(0.);
                *press = u * u * (3. - 2. * u);
                if *t >= 0.09 {
                    *age = None;
                }
            }
        }
        if self.act != Act::Type {
            self.key_tempo *= libm::expf(-6.0 * dt);
        }
        self.phase = frac(self.phase + self.gait * dt);
        if self.act == Act::Roll {
            self.roll_angle = wrap_angle(self.roll_angle + self.roll_speed * dt);
        } else {
            self.roll_speed = 0.0;
            self.roll_angle -= self.roll_angle.clamp(-10.0 * dt, 10.0 * dt);
        }
        if self.time > self.blink_at + 0.16 {
            self.blink_at = self.time + rng.range(1.8, 4.5) as f32;
        }
        if self.time > self.twitch_at + 0.25 {
            self.twitch_at = self.time + rng.range(2.5, 6.0) as f32;
        }
        // 正对或背对镜头时保持原来的一侧，图片角色才不会来回翻面。
        let c = cos(self.heading);
        if c.abs() > 0.15 {
            self.left = c < 0.0;
        }
    }

    pub fn finished(&self) -> bool {
        self.progress().is_some_and(|p| p >= 1.0)
    }
    /// 一次性动作做到了几成，0..1；持续性动作为 `None`。
    pub fn progress(&self) -> Option<f32> {
        self.act.duration().map(|d| (self.t / d).min(1.0))
    }
    /// 角色朝屏幕左边。图片角色据此左右镜像。
    pub fn faces_left(&self) -> bool {
        self.left
    }
    /// 角色背对屏幕前的人。
    pub fn faces_away(&self) -> bool {
        sin(self.heading) > 0.0
    }
    pub fn blinking(&self) -> bool {
        self.time > self.blink_at
    }
    pub fn twitching(&self) -> bool {
        self.time > self.twitch_at
    }
    /// 在朝向之外额外转过的角度：闲置转圈或打呼噜时转一圈，晕倒前转两圈。
    pub fn spin(&self) -> f32 {
        self.spin_offset
            + match self.act {
                Act::Idle => self.idle_move.as_ref().map_or(0.0, |m| m.turn(self.t)),
                Act::Purr => smooth(self.t / 2.0) * 2.0 * PI,
                Act::Fall => smooth(self.t / 0.8) * 4.0 * PI,
                _ => 0.0,
            }
    }

    /// 逐帧角色此刻该显示第几帧。`count` 是这个动作的帧数，`fps` 只用于没有固定时长的动作。
    pub fn frame(&self, count: usize, fps: f32) -> usize {
        if count == 0 {
            return 0;
        }
        let at = |x: f32| ((x * count as f32) as usize).min(count - 1);
        match self.act {
            Act::Walk | Act::Run | Act::Drag => at(frac(self.phase)),
            Act::Roll => at(frac(self.roll_angle / (2.0 * PI))),
            _ => match self.progress() {
                Some(p) => at(p),
                None => (self.t * fps) as usize % count,
            },
        }
    }
}

#[test]
fn long_session_keeps_breathing_and_blink_deadlines() {
    let mut state = State::default();
    let mut rng = Rng::new(1);
    state.time = 524288.;
    state.t = state.time;
    state.blink_at = state.time + 1.;
    state.twitch_at = state.time + 2.;
    state.step(1. / 60., &mut rng);
    let before = (state.time, state.t);
    state.step(1. / 60., &mut rng);
    assert!(state.time > before.0 && state.t > before.1);
    assert!((state.blink_at - state.time - 1.).abs() < 0.04);
    assert!((state.twitch_at - state.time - 2.).abs() < 0.04);
}
