use super::{dress::Dressed, rig, Eyes, QuadrupedSpec, Rgb, RigFrame};
use crate::{math::*, Act, Body, Garment, State};
use bytemuck::{Pod, Zeroable};

/// 各关节的位置：x 向前，y 向左，z 向上。全是 f32，弹簧可以逐个数处理。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Pose {
    pub hip: V3,
    pub chest: V3,
    pub head: V3,
    pub fl: V3,
    pub fr: V3,
    pub hl: V3,
    pub hr: V3,
    pub tail_base: V3,
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub head_roll: f32,
    pub ear_back: f32,
    pub tail_up: f32,
    pub tail_curl: f32,
    pub tail_side: f32,
    pub tail_side_curl: f32,
    pub roll_x: f32,
    pub roll_y: f32,
    pub lift: f32,
    pub hip_r: f32,
    pub chest_r: f32,
    pub eye_open: f32,
    pub mouth: f32,
    pub tuck: f32,
    pub squash: f32,
    pub tail_wave: f32,
}
const JOINTS: usize = size_of::<Pose>() / 4;

const fn all(x: f32) -> V3 {
    v3(x, x, x)
}

const REST: Pose = Pose {
    hip: v3(-17.0, 0.0, 33.0),
    chest: v3(11.0, 0.0, 34.0),
    head: v3(23.0, 0.0, 58.0),
    fl: v3(13.0, 7.0, 5.0),
    fr: v3(13.0, -7.0, 5.0),
    hl: v3(-20.0, 7.5, 5.0),
    hr: v3(-20.0, -7.5, 5.0),
    tail_base: v3(-11.0, 0.0, 7.0),
    head_yaw: 0.0,
    head_pitch: 0.24,
    head_roll: 0.0,
    ear_back: 0.0,
    tail_up: 0.98,
    tail_curl: 0.135,
    tail_side: 0.0,
    tail_side_curl: 0.0,
    roll_x: 0.0,
    roll_y: 0.0,
    lift: 0.0,
    hip_r: 14.5,
    chest_r: 13.5,
    eye_open: 1.0,
    mouth: 0.0,
    tuck: 0.0,
    squash: 0.0,
    tail_wave: 0.1,
};
/// 每个关节追上目标有多快。
const SPEED: Pose = Pose {
    hip: all(1.0),
    chest: all(1.0),
    head: all(0.82),
    fl: all(1.5),
    fr: all(1.5),
    hl: all(1.5),
    hr: all(1.5),
    tail_base: all(1.0),
    head_yaw: 0.8,
    head_pitch: 0.8,
    head_roll: 0.7,
    ear_back: 0.95,
    tail_up: 0.55,
    tail_curl: 0.42,
    tail_side: 0.5,
    tail_side_curl: 0.4,
    roll_x: 0.8,
    roll_y: 0.8,
    lift: 1.0,
    hip_r: 1.0,
    chest_r: 1.0,
    eye_open: 2.0,
    mouth: 1.4,
    tuck: 1.2,
    squash: 0.9,
    tail_wave: 0.6,
};
/// 会不会冲过头：1 完全不会，越小晃得越多。
const CALM: Pose = Pose {
    hip: all(0.68),
    chest: all(0.68),
    head: all(0.55),
    fl: all(1.0),
    fr: all(1.0),
    hl: all(1.0),
    hr: all(1.0),
    tail_base: all(1.0),
    head_yaw: 0.6,
    head_pitch: 0.5,
    head_roll: 0.5,
    ear_back: 0.35,
    tail_up: 0.75,
    tail_curl: 0.7,
    tail_side: 0.5,
    tail_side_curl: 0.55,
    roll_x: 0.8,
    roll_y: 1.0,
    lift: 0.8,
    hip_r: 0.6,
    chest_r: 0.6,
    eye_open: 1.0,
    mouth: 0.7,
    tuck: 1.0,
    squash: 0.34,
    tail_wave: 1.0,
};

/// 让 `a` 像挂在弹簧上一样靠近 `goal`。
fn spring(a: &mut Pose, v: &mut Pose, goal: &Pose, rate: f32, front_speed: f32, dt: f32) {
    let steps = ((dt * 240.0).ceil() as i32).max(1);
    let h = dt / steps as f32;
    let x: &mut [f32; JOINTS] = bytemuck::cast_mut(a);
    let u: &mut [f32; JOINTS] = bytemuck::cast_mut(v);
    let g: &[f32; JOINTS] = bytemuck::cast_ref(goal);
    let s: [f32; JOINTS] = bytemuck::cast(Pose { fl: all(front_speed), fr: all(front_speed), ..SPEED });
    let c: [f32; JOINTS] = bytemuck::cast(CALM);
    for i in 0..JOINTS {
        let w = rate * s[i];
        for _ in 0..steps {
            u[i] = (u[i] + w * w * h * (g[i] - x[i])) / (1.0 + 2.0 * c[i] * w * h);
            x[i] += u[i] * h;
        }
    }
}

/// 角色自带的原始毛色，恢复默认或增量覆盖时以它为基准。
#[derive(Clone, Debug)]
struct BaseCoat {
    fur: Rgb,
    fur2: Rgb,
    socks: Option<Rgb>,
    muzzle: Option<Rgb>,
    inner: Option<Rgb>,
    nose: Option<Rgb>,
}

impl BaseCoat {
    fn from_spec(spec: &QuadrupedSpec) -> Self {
        Self {
            fur: spec.coat.fur,
            fur2: spec.coat.fur2,
            socks: spec.coat.socks,
            muzzle: spec.muzzle.as_ref().and_then(|m| m.color),
            inner: spec.ears.inner,
            nose: spec.nose.as_ref().map(|n| n.color),
        }
    }
}

fn rgb_close(a: Rgb, b: Rgb) -> bool {
    (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4 && (a[2] - b[2]).abs() < 1e-4
}

/// 把动作变成姿势，并在动作之间平滑过渡。
#[derive(Clone, Debug)]
pub struct Quadruped {
    pub spec: QuadrupedSpec,
    base_coat: BaseCoat,
    coat_customized: bool,
    nose_customized: bool,
    base_outline: Rgb,
    base_outline_width: f32,
    pub pose: Pose,
    motion: Pose,
    /// 卷尾/低垂尾等角色尾巴形态的平滑启用系数（0 放松/趴伏，1 站立/坐姿），避免起身时一帧跳变。
    tail_upright: f32,
    raised: Option<(V3, V3)>,
    starts: u32,
    worn: Dressed,
    pub footwear: Option<String>,
}

fn tail_upright_target(p: &Pose) -> f32 {
    let unrolled = (1.0 - p.tuck) * (1.0 - (p.roll_x.abs() / (PI * 0.5)).min(1.0));
    let up = ((p.chest.z.max(p.hip.z) - 16.0) / 14.0).clamp(0.0, 1.0);
    unrolled * up
}

impl Quadruped {
    pub fn new(spec: QuadrupedSpec) -> Self {
        let base_coat = BaseCoat::from_spec(&spec);
        let base_outline = spec.outline;
        let base_outline_width = spec.outline_width;
        Quadruped {
            spec,
            base_coat,
            coat_customized: false,
            nose_customized: false,
            base_outline,
            base_outline_width,
            raised: None,
            pose: REST,
            motion: Pose::default(),
            tail_upright: tail_upright_target(&REST),
            starts: 0,
            worn: Dressed::default(),
            footwear: None,
        }
    }
    /// 就地更新毛色覆盖，不重建身体、不重置姿势和弹簧状态；未知或不适用于本角色的键安全忽略。
    pub fn set_coat<'a>(&mut self, overrides: impl IntoIterator<Item = (&'a str, Rgb)>) {
        self.spec.coat.fur = self.base_coat.fur;
        self.spec.coat.fur2 = self.base_coat.fur2;
        self.spec.coat.socks = self.base_coat.socks;
        if let Some(m) = &mut self.spec.muzzle {
            m.color = self.base_coat.muzzle;
        }
        self.spec.ears.inner = self.base_coat.inner;
        if let (Some(n), Some(base)) = (&mut self.spec.nose, self.base_coat.nose) {
            n.color = base;
        }
        self.coat_customized = false;
        self.nose_customized = false;

        for (key, color) in overrides {
            match key {
                "fur" => {
                    if !rgb_close(color, self.base_coat.fur) {
                        self.spec.coat.fur = color;
                        self.coat_customized = true;
                    }
                }
                "fur2" if self.spec.coat.pattern != super::Pattern::Solid => {
                    if !rgb_close(color, self.base_coat.fur2) {
                        self.spec.coat.fur2 = color;
                        self.coat_customized = true;
                    }
                }
                "socks" => {
                    if let Some(base) = self.base_coat.socks {
                        if !rgb_close(color, base) {
                            self.spec.coat.socks = Some(color);
                            self.coat_customized = true;
                        }
                    }
                }
                "muzzle" => {
                    if let (Some(m), Some(base)) = (&mut self.spec.muzzle, self.base_coat.muzzle) {
                        if !rgb_close(color, base) {
                            m.color = Some(color);
                            self.coat_customized = true;
                        }
                    }
                }
                "inner" => {
                    if let Some(base) = self.base_coat.inner {
                        if !rgb_close(color, base) {
                            self.spec.ears.inner = Some(color);
                            self.coat_customized = true;
                        }
                    }
                }
                "nose" => {
                    if let (Some(n), Some(base)) = (&mut self.spec.nose, self.base_coat.nose) {
                        if !rgb_close(color, base) {
                            n.color = color;
                            self.coat_customized = true;
                            self.nose_customized = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    pub fn set_outline(&mut self, width_scale: f32, color: Option<Rgb>) {
        self.spec.outline_width = self.base_outline_width * width_scale.clamp(0.0, 2.0);
        self.spec.outline = color.unwrap_or(self.base_outline);
    }
    /// 保留当前姿势和弹簧速度，只替换外形参数，避免内容包更新时跳回目标姿势。
    pub(crate) fn update_spec(&mut self, spec: QuadrupedSpec, width_scale: f32, color: Option<Rgb>) {
        self.base_coat = BaseCoat::from_spec(&spec);
        self.coat_customized = false;
        self.nose_customized = false;
        self.base_outline = spec.outline;
        self.base_outline_width = spec.outline_width;
        self.spec = spec;
        self.set_outline(width_scale, color);
    }
    pub(crate) fn wear(&mut self, on: &[(&Garment, [Rgb; 2])]) {
        self.worn = Dressed::new(on);
        self.footwear = on.iter().find(|(g, _)| g.slot == crate::Slot::Feet).map(|(g, _)| g.id.clone());
    }
    fn extra_outline(&self) -> f32 {
        (self.spec.outline_width - self.base_outline_width).max(0.0)
    }
    pub(crate) fn snap(&mut self, s: &State) {
        self.raised = None;
        self.pose = target(s, self.extra_outline());
        bat(&mut self.pose, s);
        self.motion = Pose::default();
        self.tail_upright = tail_upright_target(&self.pose);
        self.starts = s.starts;
        self.apply_keys(s);
    }
    // 保留未按压时的弹簧位置。只有继续打字才复用，离开时直接从画出的爪尖过渡。
    fn apply_keys(&mut self, s: &State) {
        if s.act == Act::Type {
            self.raised = Some((self.pose.fl, self.pose.fr));
            press_keys(&mut self.pose, s);
        }
    }
    pub(crate) fn draw(&self, s: &State) -> RigFrame {
        rig::build(
            &self.pose,
            self.tail_upright,
            &self.spec,
            &self.worn,
            s,
            eyes(s),
            rig::CoatFlags { customized: self.coat_customized, nose_customized: self.nose_customized },
        )
    }

    /// 换动作时给一下压扁或拉长，看起来才有力。
    fn kick(&mut self, from: Act, to: Act) {
        self.motion.squash += match (from, to) {
            (Act::Run, Act::Idle | Act::Walk) | (Act::Roll, _) => -2.6,
            (_, Act::Run) => -1.6,
            (_, Act::Sit | Act::Sleep) => -1.4,
            (_, Act::Type) => -1.0,
            (_, Act::Meow | Act::Purr) => 1.8,
            (_, Act::BothPaws) => 2.4,
            (_, Act::Stretch | Act::Wake) => 1.0,
            _ => 0.0,
        };
    }
}

impl Body for Quadruped {
    fn tick(&mut self, s: &State, dt: f32) {
        if let Some((fl, fr)) = self.raised.take() {
            if s.act == Act::Type {
                (self.pose.fl, self.pose.fr) = (fl, fr);
            }
        }
        if self.starts != s.starts {
            self.starts = s.starts;
            self.kick(s.from, s.act);
        }
        let rate = match s.act {
            _ if matches!(s.from, Act::Roll | Act::Fall) && s.t <= dt && s.act.is_tap() => 34.0,
            Act::LeftPaw | Act::RightPaw | Act::BothPaws => 46.0,
            Act::Walk | Act::Run | Act::Drag | Act::Roll => 34.0,
            _ if s.bat.is_some() => 36.,
            Act::Sleep | Act::Sit | Act::Loading => 11.0,
            Act::Play => 24.0,
            Act::Type => 26.0,
            Act::Pounce => 28.0,
            Act::Fall if s.t >= 0.8 => 14.0,
            _ => 19.0,
        };
        // 边缘键的回程更长，收键盘时降低前爪回弹速度，点击仍需立即响应。
        let front_speed = if s.from == Act::Type && !s.act.is_tap() {
            SPEED.fl.x * (1. - 0.55 * s.key_show.sqrt())
        } else {
            SPEED.fl.x
        };
        let mut goal = target(s, self.extra_outline());
        bat(&mut goal, s);
        spring(&mut self.pose, &mut self.motion, &goal, rate, front_speed, dt.min(0.05));
        let p = &mut self.pose;
        // 状态机已按最短路径收回翻滚角，避免弹簧跨过 ±π。
        p.roll_y = s.roll_angle;
        self.motion.roll_y = 0.0;
        if s.act != Act::Roll {
            p.tail_up = p.tail_up.max(-0.35);
            p.tail_curl = p.tail_curl.max(-0.12);
        }
        p.squash = p.squash.clamp(-0.22, 0.2);
        p.eye_open = p.eye_open.clamp(0.0, 1.0);
        p.mouth = p.mouth.max(0.0);
        p.tuck = p.tuck.clamp(0.0, 1.0);
        p.ear_back = p.ear_back.clamp(-0.15, 1.0);
        let dt_c = dt.min(0.05);
        let goal_u = tail_upright_target(p);
        let speed = if goal_u > self.tail_upright { 3.5 } else { 8.0 };
        let alpha = 1.0 - (-speed * dt_c).exp();
        self.tail_upright += (goal_u - self.tail_upright) * alpha;
        self.apply_keys(s);
    }
}

fn eyes(s: &State) -> Eyes {
    match s.act {
        Act::Sleep if s.t > 0.8 => Eyes::Closed,
        Act::Purr | Act::Meow | Act::Eat => Eyes::Happy,
        Act::Fall => Eyes::Dizzy,
        Act::Play if s.toy_spec.happy(s.t) => Eyes::Happy,
        Act::Wake if s.t < 0.55 => Eyes::Closed,
        Act::Stretch if s.t > 0.35 && s.t < 0.95 => Eyes::Closed,
        _ => Eyes::Open,
    }
}

/// 一只脚在步态循环里的位移。
fn foot(p: f32, amp: f32, lift: f32) -> V3 {
    let p = frac(p);
    if p < 0.55 {
        return v3(amp * (1.0 - 2.0 * p / 0.55), 0.0, 0.0);
    }
    let q = (p - 0.55) / 0.45;
    v3(amp * (-1.0 + 2.0 * smooth(q)), 0.0, lift * sin(PI * q))
}

/// 这一刻想要的姿势。
fn target(s: &State, extra_outline: f32) -> Pose {
    let mut p = REST;
    let (t, time) = (s.t, s.time);
    let view_side = if cos(s.heading) <= 0.0 { 1.0 } else { -1.0 };
    match s.act {
        Act::Idle | Act::Purr | Act::Meow | Act::LeftPaw | Act::RightPaw | Act::BothPaws => {
            let breathe = sin(time * 2.4);
            p.head.z += breathe * 0.7;
            p.chest.z += breathe * 0.4;
            p.tail_up += sin(time * 1.7) * 0.14;
            p.tail_curl += sin(time * 1.7 - 0.9) * 0.1;
            p.tail_side = sin(time * 1.1) * 0.3;
        }
        Act::Walk => walk(&mut p, s.phase),
        Act::Run => run(&mut p, s.phase),
        Act::Sit => sit(&mut p, time),
        Act::Lift => {
            p.lift = 16.0 + sin(t * 5.0) * 2.0;
            p.head_roll = sin(t * 5.0) * 0.13;
            p.hip.z -= 6.0;
            p.tail_up = -0.55;
            for foot in [&mut p.fl, &mut p.fr, &mut p.hl, &mut p.hr] {
                foot.z -= 6.0;
                foot.x += sin(t * 5.0) * 4.0;
            }
        }
        Act::Eat => {
            let bite = 0.5 + 0.5 * sin(t * 16.0);
            let lean = smooth(t / 0.18) * (1.0 - smooth((t - 0.95) / 0.28));
            p.chest.z -= 10.0 * lean;
            p.head.x += 10.0 * lean;
            p.head.z -= (26.0 + 6.0 * bite) * lean;
            p.head_pitch -= 0.68 * lean;
            p.mouth = bite * lean;
        }
        Act::Play => super::play::pose(&mut p, s.toy, t * s.toy_spec.speed, extra_outline),
        Act::Type => typing(&mut p, s),
        Act::Pounce => super::play::pounce(&mut p, t),
        Act::Swat => super::play::swat(&mut p, t),
        Act::Loading => {
            sit(&mut p, time);
            p.head_roll = sin(time * 2.6) * 0.2;
            p.head.y = -sin(time * 2.6) * 2.5;
        }
        Act::Sleep if t < 0.45 => sit(&mut p, time),
        Act::Sleep => loaf(&mut p, time),
        Act::Wake if t < 0.12 => loaf(&mut p, time),
        Act::Wake if t < 0.65 => bow(&mut p),
        Act::Wake => {}
        Act::Stretch => {
            if t < 1.1 {
                bow(&mut p);
                p.tail_up += sin(time * 6.0) * 0.1;
            }
        }
        Act::Drag => {
            walk(&mut p, s.phase);
            let (hl, hr) = (p.hl, p.hr);
            bow(&mut p);
            p.hl = hl;
            p.hr = hr;
            p.hip = v3(-13.0, 0.0, 35.0);
            p.chest = v3(15.0, 0.0, 24.0);
            p.head = v3(25.0, 0.0, 41.0);
            p.fl = v3(32.0, 5.0, 7.0);
            p.fr = v3(32.0, -5.0, 7.0);
        }
        Act::Roll => {
            p.hip = v3(-6.0, 0.0, 21.0);
            p.chest = v3(6.0, 0.0, 23.0);
            p.head = v3(9.0, 0.0, 27.0);
            p.hip_r = 18.5;
            p.chest_r = 18.0;
            p.fl = v3(12.0, 5.0, 11.0);
            p.fr = v3(12.0, -5.0, 11.0);
            p.hl = v3(3.0, 7.0, 7.0);
            p.hr = v3(3.0, -7.0, 7.0);
            p.head_pitch = -0.7;
            p.ear_back = 0.8;
            p.tuck = 1.0;
            p.tail_base = v3(-13.0, 0.0, -4.0);
            p.tail_up = -1.2;
            p.tail_curl = 0.62;
            p.tail_wave = 0.0;
            p.roll_y = s.roll_angle;
        }
        Act::Fall => {
            p.tail_up = 0.5;
            if t < 0.8 {
                run(&mut p, s.phase);
                p.head.z += 4.0;
            } else if t < 2.15 {
                let k = sin(time * 9.0) * 1.5;
                p.roll_x = PI * 0.9;
                p.lift = 2.0;
                p.hip = v3(-16.0, 0.0, 33.0);
                p.chest = v3(12.0, 0.0, 34.0);
                p.head = v3(34.0, 0.0, 37.0);
                p.head_pitch = -0.85;
                p.head_yaw = 0.35 * view_side;
                p.fl = v3(14.0 + k, 8.0, 1.0);
                p.fr = v3(10.0 - k, -8.0, 1.0);
                p.hl = v3(-20.0 - k, 8.0, 1.0);
                p.hr = v3(-16.0 + k, -8.0, 1.0);
                p.tail_up = 0.0;
                p.tail_curl = 0.02;
            } else {
                loaf(&mut p, time);
                p.head.z += 8.0;
            }
        }
    }

    match s.act {
        Act::LeftPaw | Act::RightPaw | Act::BothPaws => {
            let both = s.act == Act::BothPaws;
            if t < 0.07 {
                // 抬起爪子
                let up = v3(25.0, 0.0, 32.0);
                p.squash = 0.07;
                if both {
                    p.lift = 9.0;
                    p.fl = up + v3(4.0, 6.0, -6.0);
                    p.fr = up + v3(4.0, -6.0, -6.0);
                    p.chest.z += 6.0;
                    p.head.z += 5.0;
                } else {
                    p.chest.z += 4.0;
                    p.head += v3(-2.0, 0.0, 4.0);
                    if s.act == Act::LeftPaw {
                        p.fl = up + v3(0.0, 7.0, 0.0);
                    } else {
                        p.fr = up + v3(0.0, -7.0, 0.0);
                    }
                }
            } else if t < 0.3 {
                // 拍在指针上
                p.chest = v3(16.0, 0.0, 26.0);
                p.head = v3(28.0, 0.0, 45.0);
                p.head_pitch = 0.05;
                if both || s.act == Act::LeftPaw {
                    p.fl = v3(32.0, 4.0, 5.0);
                }
                if both || s.act == Act::RightPaw {
                    p.fr = v3(32.0, -4.0, 5.0);
                }
                p.tail_up = 1.5;
                p.squash = if both { -0.12 } else { -0.07 };
            }
        }
        Act::Meow => {
            let k = smooth(t / 0.12) * (1.0 - smooth((t - 0.8) / 0.25));
            p.squash = 0.07 * k;
            p.head_pitch = 0.24 + 0.3 * k;
            p.head.z += 3.0 * k;
            p.mouth = k;
            p.ear_back = 0.35 * k;
        }
        Act::Purr => {
            p.head.y = sin(time * 40.0) * 0.5;
            p.hip.y = -sin(time * 40.0) * 0.5;
            p.head_pitch = 0.22;
            let (a, b) = (foot(s.phase, 3.0, 4.0), foot(s.phase + 0.5, 3.0, 4.0));
            p.fl += a;
            p.hr += a;
            p.fr += b;
            p.hl += b;
        }
        _ => {}
    }

    // 休息时看向屏幕前的人，尾巴放在看得见的一侧。
    let look = wrap_angle(-PI / 2.0 - s.heading);
    match s.act {
        Act::Sit | Act::Loading | Act::Sleep => {
            p.head_yaw = look.clamp(-0.5, 0.5);
            p.tail_side *= view_side;
            p.tail_side_curl *= view_side;
        }
        Act::Type => {
            p.tail_side *= view_side;
            p.tail_side_curl *= view_side;
        }
        Act::Idle if s.ball.is_some() => p.head_pitch = -0.05,
        Act::Idle => {
            p.head_yaw = look.clamp(-0.25, 0.25);
            if let Some(m) = &s.idle_move {
                m.pose(t, view_side, &mut p);
            }
        }
        _ => {}
    }
    if s.idle_move.is_none() && matches!(s.act, Act::Idle | Act::Sit) {
        p.head_yaw += (s.gaze.yaw - p.head_yaw) * s.gaze.weight;
        p.head_pitch += s.gaze.up * s.gaze.weight;
        // 原地转身时对角的脚轮流抬起，不在地上打滑。坐着只抬前脚。
        let step = 7.0 * s.shuffle * sin(s.phase * 2.0 * PI);
        p.fl.z += step.max(0.0);
        p.fr.z += (-step).max(0.0);
        if s.act == Act::Idle {
            p.hr.z += step.max(0.0);
            p.hl.z += (-step).max(0.0);
        }
    }
    if matches!(s.act, Act::Idle | Act::Walk | Act::Run) {
        let lean = s.push * 6.0;
        let bend = (s.turn_rate * 0.09).clamp(-1.0, 1.0);
        p.chest.x -= lean * 0.4;
        p.head.x -= lean;
        p.head.z -= lean.abs() * 0.3;
        p.hip.z -= (-lean).max(0.0) * 0.6;
        p.ear_back += s.push.max(0.0) * 0.5;
        p.tail_up -= s.push * 0.12;
        p.tail_side -= bend * 0.8;
        p.tail_side_curl -= bend * 0.05;
        p.head_yaw += bend * 0.35;
        p.head_roll -= bend * 0.16;
        p.head.y += bend * 3.0;
        p.hip.y -= bend * 2.0;
    }
    if matches!(s.act, Act::Idle | Act::Sit | Act::Walk | Act::Loading | Act::Play | Act::Type) {
        if s.blinking() {
            p.eye_open = 0.0;
        }
        if s.twitching() {
            p.ear_back += 0.3;
        }
    }
    p
}

fn walk(p: &mut Pose, phase: f32) {
    let (a, w) = (11.0, phase * 2.0 * PI);
    p.fl += foot(phase, a, 8.0);
    p.hr += foot(phase + 0.08, a, 7.0);
    p.fr += foot(phase + 0.5, a, 8.0);
    p.hl += foot(phase + 0.58, a, 7.0);
    let bob = sin(w * 2.0) * 1.6;
    p.hip.z += bob;
    p.chest.z -= bob * 0.6;
    p.head.z -= bob * 0.5;
    p.head.x += sin(w * 2.0 + 0.6) * 0.9;
    p.hip.y = sin(w) * 1.2;
    p.chest.y = -sin(w);
    p.tail_up = 0.95 + sin(w * 2.0) * 0.07;
    p.tail_side = sin(w) * 0.32;
    p.tail_curl = 0.15;
    p.tail_wave = 0.14;
    p.squash = sin(w * 2.0 + 0.5) * 0.022;
    p.head_roll = sin(w) * 0.045;
}
fn run(p: &mut Pose, phase: f32) {
    let w = phase * 2.0 * PI;
    let (s, c) = (sin(w), cos(w));
    p.hip = v3(-18.0 - s * 4.0, 0.0, 29.0 + c * 4.0);
    p.chest = v3(12.0 + s * 4.0, 0.0, 30.0 - c * 3.0);
    p.head = v3(27.0 + s * 3.0, 0.0, 50.0 - c * 2.5);
    p.lift = s.max(0.0) * 7.0;
    p.fl = v3(14.0 + s * 20.0, 6.0, 5.0 + c.max(0.0) * 9.0);
    p.fr = v3(14.0 + sin(w - 0.5) * 20.0, -6.0, 5.0 + cos(w - 0.5).max(0.0) * 9.0);
    p.hl = v3(-17.0 - s * 19.0, 6.5, 5.0 + (-c).max(0.0) * 7.0);
    p.hr = v3(-17.0 - sin(w - 0.4) * 19.0, -6.5, 5.0 + (-cos(w - 0.4)).max(0.0) * 7.0);
    p.squash = s * 0.05;
    p.tail_up = 0.6 + c * 0.2;
    p.tail_curl = 0.07 + s * 0.05;
    p.tail_wave = 0.16;
    p.ear_back = 0.35;
    p.hip_r = 13.5;
    p.chest_r = 12.5;
}
fn sit(p: &mut Pose, time: f32) {
    let b = sin(time * 2.1);
    p.hip = v3(-8.0, 0.0, 17.0);
    p.chest = v3(4.0, 0.0, 38.0 + b * 0.5);
    p.head = v3(9.0, 0.0, 63.0 + b * 0.8);
    p.hip_r = 18.5 + b * 0.2;
    p.chest_r = 14.5;
    p.fl = v3(12.0, 5.0, 5.0);
    p.fr = v3(12.0, -5.0, 5.0);
    p.hl = v3(5.0, 11.0, 5.0);
    p.hr = v3(5.0, -11.0, 5.0);
    p.tail_base = v3(-13.0, 0.0, -10.0);
    p.tail_up = -0.1;
    p.tail_curl = 0.07 + sin(time * 1.3).max(0.0) * 0.09;
    p.tail_side = 0.85 + sin(time * 0.9) * 0.12;
    p.tail_side_curl = 0.25 + sin(time * 0.9 - 0.8) * 0.07;
    p.tail_wave = 0.0;
}
fn loaf(p: &mut Pose, time: f32) {
    let b = sin(time * 1.6);
    p.hip = v3(-12.0, 0.0, 15.0 + b * 0.5);
    p.chest = v3(6.0, 0.0, 14.0);
    p.head = v3(17.0, 3.0, 20.0 + b * 0.5);
    p.hip_r = 16.0 + b * 0.5;
    p.chest_r = 14.0;
    p.fl = v3(14.0, 7.0, 5.0);
    p.fr = v3(14.0, -7.0, 5.0);
    p.hl = v3(-6.0, 11.0, 5.0);
    p.hr = v3(-6.0, -11.0, 5.0);
    p.head_pitch = 0.1;
    p.head_roll = 0.13;
    p.tail_base = v3(-13.0, 0.0, -9.0);
    p.tail_up = 0.0;
    p.tail_curl = 0.0;
    p.tail_side = 1.0;
    p.tail_side_curl = 0.42;
    p.tail_wave = 0.0;
}
fn bow(p: &mut Pose) {
    p.hip = v3(-14.0, 0.0, 37.0);
    p.chest = v3(15.0, 0.0, 19.0);
    p.head = v3(24.0, 0.0, 34.0);
    p.head_pitch = 0.2;
    p.fl = v3(35.0, 6.0, 5.0);
    p.fr = v3(35.0, -6.0, 5.0);
    p.tail_up = 1.2;
    p.tail_curl = 0.1;
}

/// 坐下微微前倾，两只前爪在身前小键盘上按区域踩踏（猫踩奶节奏）。
fn typing(p: &mut Pose, s: &State) {
    sit(p, s.time);
    let lp = s.key_left_press.clamp(0.0, 1.0);
    let rp = s.key_right_press.clamp(0.0, 1.0);
    let tempo = s.key_tempo.clamp(0.0, 1.0);
    let energy = lp.max(rp);
    let bob = sin(s.time * (2.4 + 3.0 * tempo)) * 0.45;
    p.hip = v3(-10.0, 0.0, 17.0);
    p.chest = v3(7.5 + energy * 1.4, 0.0, 35.5 - energy * 1.3 + bob);
    p.head = v3(14.0 + energy * 1.5, (lp - rp) * 1.2, 58.5 - energy * 1.4 + bob * 1.2);
    p.head_pitch = -0.15 - energy * 0.06;
    p.head_yaw = (lp - rp) * 0.10;
    p.head_roll = (lp - rp) * 0.07;
    p.squash = -0.04 * energy;
    p.fl = v3(27.5, 10.5, 17.5 + 2.5 * rp);
    p.fr = v3(27.5, -10.5, 17.5 + 2.5 * lp);
    p.hl = v3(3.0, 11.5, 5.0);
    p.hr = v3(3.0, -11.5, 5.0);
    p.tail_side = 0.85 + sin(s.time * (2.2 + 3.6 * tempo)) * (0.12 + 0.14 * tempo);
}

// 反解 rig::world 和 project，将爪尖投到圆点。鞋和腿共用同一个关节。
fn bat(p: &mut Pose, s: &State) {
    let Some((dot, left, w)) = s.bat else { return };
    let angle = s.heading + s.spin();
    let (a, b) = (sin(angle), cos(angle));
    // 球有厚度，拨球时爪子落在球的侧面，不是地上。
    let z = if s.act == Act::Swat { 16. } else { 4. } + (1. - w) * 10.;
    let y = (dot.y - ((z - 4.) * (1. + p.squash) + p.lift) * CAM_COS) / CAM_SIN;
    let scale = 1. - p.squash * 0.5;
    let tip = v3((b * dot.x + a * y) / scale - 5., (b * y - a * dot.x) / scale, z);
    let paw = if left { &mut p.fl } else { &mut p.fr };
    *paw = V3::mix(*paw, tip, w);
    p.head_pitch -= 0.17 * w;
    p.head_roll += if left { 0.09 * w } else { -0.09 * w };
}

fn press_keys(p: &mut Pose, s: &State) {
    let target = |zone: crate::KeyZone| {
        let (x, y, _, _) = zone.geometry();
        let k = s.key_show;
        let scale = 1. - p.squash * 0.5;
        v3((37. + (x - 37.) * k) / scale - 5., y * k / scale, 4. + (3.7 + (x - 25.5) * 3. / 23.) * k / (1. + p.squash))
    };
    let (left, right) = (target(s.key_zones[0]), target(s.key_zones[1]));
    p.fl = V3::mix(p.fl, left, s.key_left_press);
    p.fr = V3::mix(p.fr, right, s.key_right_press);
}
