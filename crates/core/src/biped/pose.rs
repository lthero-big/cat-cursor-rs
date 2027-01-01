use super::{dress::Dressed, rig, BipedSpec};
use crate::{
    math::*,
    quadruped::{Eyes, Rgb, RigFrame},
    Act, Body, Garment, State,
};
use bytemuck::{Pod, Zeroable};

/// 两足骨骼各关节状态：x 向前，y 向左，z 向上。全为 f32，供 240Hz 弹簧逐项平滑插值。
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct BipedPose {
    pub pelvis: V3,
    pub chest: V3,
    pub head: V3,
    pub wing_l_mid: V3,
    pub wing_l_tip: V3,
    pub wing_r_mid: V3,
    pub wing_r_tip: V3,
    pub foot_l: V3,
    pub foot_r: V3,
    pub foot_l_pitch: f32,
    pub foot_r_pitch: f32,
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub head_roll: f32,
    pub body_roll: f32,
    pub body_pitch: f32,
    pub roll_x: f32,
    pub roll_y: f32,
    pub lift: f32,
    pub pelvis_r: f32,
    pub chest_r: f32,
    pub neck_r: f32,
    pub eye_open: f32,
    pub mouth: f32,
    pub tuck: f32,
    pub squash: f32,
    pub tail_wag: f32,
    pub paw_lead: f32,
    /// 睡姿护嘴侧翅膀平滑饱满系数（-1 右翅饱满，0 正常，+1 左翅饱满），避免入睡/醒来单帧突变。
    pub wing_pillow: f32,
}
const JOINTS: usize = size_of::<BipedPose>() / 4;

const fn all(x: f32) -> V3 {
    v3(x, x, x)
}

const REST: BipedPose = BipedPose {
    pelvis: v3(-6.0, 0.0, 27.5),
    chest: v3(4.5, 0.0, 36.5),
    head: v3(7.0, 0.0, 62.0),
    wing_l_mid: v3(-5.0, 23.2, 31.5),
    wing_l_tip: v3(-16.5, 18.8, 28.0),
    wing_r_mid: v3(-5.0, -23.2, 31.5),
    wing_r_tip: v3(-16.5, -18.8, 28.0),
    foot_l: v3(2.5, 10.2, 3.6),
    foot_r: v3(2.5, -10.2, 3.6),
    foot_l_pitch: 0.0,
    foot_r_pitch: 0.0,
    head_yaw: 0.0,
    head_pitch: 0.06,
    head_roll: 0.0,
    body_roll: 0.0,
    body_pitch: 0.0,
    roll_x: 0.0,
    roll_y: 0.0,
    lift: 0.0,
    pelvis_r: 22.8,
    chest_r: 18.2,
    neck_r: 11.4,
    eye_open: 1.0,
    mouth: 0.0,
    tuck: 0.0,
    squash: 0.0,
    tail_wag: 0.0,
    paw_lead: 0.5,
    wing_pillow: 0.0,
};

const SPEED: BipedPose = BipedPose {
    pelvis: all(1.0),
    chest: all(1.0),
    head: all(0.84),
    wing_l_mid: all(1.05),
    wing_l_tip: all(1.05),
    wing_r_mid: all(1.05),
    wing_r_tip: all(1.05),
    foot_l: all(1.5),
    foot_r: all(1.5),
    foot_l_pitch: 1.3,
    foot_r_pitch: 1.3,
    head_yaw: 0.78,
    head_pitch: 0.80,
    head_roll: 0.72,
    body_roll: 0.95,
    body_pitch: 0.95,
    roll_x: 0.8,
    roll_y: 0.8,
    lift: 1.0,
    pelvis_r: 1.0,
    chest_r: 1.0,
    neck_r: 1.0,
    eye_open: 2.0,
    mouth: 1.4,
    tuck: 1.2,
    squash: 0.9,
    tail_wag: 0.9,
    paw_lead: 0.9,
    wing_pillow: 0.85,
};

const CALM: BipedPose = BipedPose {
    pelvis: all(0.72),
    chest: all(0.72),
    head: all(0.62),
    wing_l_mid: all(0.92),
    wing_l_tip: all(0.92),
    wing_r_mid: all(0.92),
    wing_r_tip: all(0.92),
    foot_l: all(1.0),
    foot_r: all(1.0),
    foot_l_pitch: 0.95,
    foot_r_pitch: 0.95,
    head_yaw: 0.75,
    head_pitch: 0.65,
    head_roll: 0.65,
    body_roll: 0.78,
    body_pitch: 0.78,
    roll_x: 0.85,
    roll_y: 1.0,
    lift: 0.82,
    pelvis_r: 0.7,
    chest_r: 0.7,
    neck_r: 0.8,
    eye_open: 1.0,
    mouth: 0.75,
    tuck: 1.0,
    squash: 0.42,
    tail_wag: 0.82,
    paw_lead: 0.95,
    wing_pillow: 0.92,
};

fn spring(a: &mut BipedPose, v: &mut BipedPose, goal: &BipedPose, rate: f32, dt: f32) {
    let steps = ((dt * 240.0).ceil() as i32).max(1);
    let h = dt / steps as f32;
    let x: &mut [f32; JOINTS] = bytemuck::cast_mut(a);
    let u: &mut [f32; JOINTS] = bytemuck::cast_mut(v);
    let g: &[f32; JOINTS] = bytemuck::cast_ref(goal);
    let s: [f32; JOINTS] = bytemuck::cast(SPEED);
    let c: [f32; JOINTS] = bytemuck::cast(CALM);
    for i in 0..JOINTS {
        let w = rate * s[i];
        for _ in 0..steps {
            u[i] = (u[i] + w * w * h * (g[i] - x[i])) / (1.0 + 2.0 * c[i] * w * h);
            x[i] += u[i] * h;
        }
    }
}

/// 两足角色自带的原始毛色，恢复默认或增量覆盖时以它为基准。
#[derive(Clone, Debug)]
struct BaseCoat {
    fur: Rgb,
    fur2: Rgb,
    mark: Option<Rgb>,
    socks: Option<Rgb>,
    bill: Option<(Rgb, Option<Rgb>)>,
    muzzle: Option<Rgb>,
    inner: Option<Rgb>,
    nose: Option<Rgb>,
}

impl BaseCoat {
    fn from_spec(spec: &BipedSpec) -> Self {
        Self {
            fur: spec.coat.fur,
            fur2: spec.coat.fur2,
            mark: spec.mark_color,
            socks: spec.coat.socks,
            bill: spec.bill.as_ref().map(|b| (b.color, b.lower_color)),
            muzzle: spec.muzzle.as_ref().and_then(|m| m.color),
            inner: spec.ears.as_ref().and_then(|e| e.inner),
            nose: spec.nose.as_ref().map(|n| n.color),
        }
    }
}

fn rgb_close(a: Rgb, b: Rgb) -> bool {
    (a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4 && (a[2] - b[2]).abs() < 1e-4
}

/// 两足角色身体：把动作状态变成平滑过渡的两足姿势与骨骼帧。
#[derive(Clone, Debug)]
pub struct Biped {
    pub spec: BipedSpec,
    base_coat: BaseCoat,
    coat_customized: bool,
    nose_customized: bool,
    base_outline: (f32, Rgb),
    pub pose: BipedPose,
    motion: BipedPose,
    starts: u32,
    worn: Dressed,
    pub footwear: Option<String>,
}

impl Biped {
    pub fn new(spec: BipedSpec) -> Self {
        let base_coat = BaseCoat::from_spec(&spec);
        let base_outline = (spec.outline_width, spec.outline);
        Biped {
            spec,
            base_coat,
            coat_customized: false,
            nose_customized: false,
            base_outline,
            pose: REST,
            motion: BipedPose::default(),
            starts: 0,
            worn: Dressed::default(),
            footwear: None,
        }
    }
    pub(crate) fn wear(&mut self, on: &[(&Garment, [Rgb; 2])]) {
        self.worn = Dressed::new(on);
        self.footwear = on.iter().find(|(g, _)| g.slot == crate::Slot::Feet).map(|(g, _)| g.id.clone());
    }
    /// 就地更新两足角色毛色覆盖，不重建身体、不重置姿势和弹簧状态；恢复默认后逐像素还原。
    pub(crate) fn set_coat<'a>(&mut self, overrides: impl IntoIterator<Item = (&'a str, Rgb)>) {
        self.spec.coat.fur = self.base_coat.fur;
        self.spec.coat.fur2 = self.base_coat.fur2;
        self.spec.mark_color = self.base_coat.mark;
        self.spec.coat.socks = self.base_coat.socks;
        if let (Some(b), Some((base_c, base_l))) = (&mut self.spec.bill, self.base_coat.bill) {
            b.color = base_c;
            b.lower_color = base_l;
        }
        if let Some(m) = &mut self.spec.muzzle {
            m.color = self.base_coat.muzzle;
        }
        if let Some(e) = &mut self.spec.ears {
            e.inner = self.base_coat.inner;
        }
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
                "fur2" if self.spec.coat.pattern != crate::quadruped::Pattern::Solid => {
                    if !rgb_close(color, self.base_coat.fur2) {
                        self.spec.coat.fur2 = color;
                        self.coat_customized = true;
                    }
                }
                "mark" => {
                    if let Some(base) = self.base_coat.mark {
                        if !rgb_close(color, base) {
                            self.spec.mark_color = Some(color);
                            self.coat_customized = true;
                        }
                    }
                }
                "bill" => {
                    if let (Some(b), Some((base_c, base_l))) = (&mut self.spec.bill, self.base_coat.bill) {
                        if !rgb_close(color, base_c) {
                            b.color = color;
                            b.lower_color = base_l.map(|_| color.map(|c| c * 0.88));
                            self.coat_customized = true;
                        }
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
                    if let (Some(e), Some(base)) = (&mut self.spec.ears, self.base_coat.inner) {
                        if !rgb_close(color, base) {
                            e.inner = Some(color);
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
    pub(crate) fn set_outline(&mut self, width_scale: f32, color: Option<Rgb>) {
        self.spec.outline_width = self.base_outline.0 * width_scale.clamp(0.0, 2.0);
        self.spec.outline = color.unwrap_or(self.base_outline.1);
    }
    /// 保留当前姿势和弹簧速度，只替换外形参数，避免内容包更新时跳回目标姿势。
    pub(crate) fn update_spec(&mut self, spec: BipedSpec, width_scale: f32, color: Option<Rgb>) {
        self.base_coat = BaseCoat::from_spec(&spec);
        self.coat_customized = false;
        self.nose_customized = false;
        self.base_outline = (spec.outline_width, spec.outline);
        self.spec = spec;
        self.set_outline(width_scale, color);
    }
    pub(crate) fn snap(&mut self, s: &State) {
        self.pose = target(s, self.spec.drowsy);
        bat(&mut self.pose, s);
        if s.act == Act::Type {
            press_keys(&mut self.pose, s);
        }
        self.motion = BipedPose::default();
        self.starts = s.starts;
    }
    pub(crate) fn draw(&self, s: &State) -> RigFrame {
        rig::build(
            &self.pose,
            &self.spec,
            &self.worn,
            s,
            eyes(s),
            rig::CoatFlags { customized: self.coat_customized, nose_customized: self.nose_customized },
        )
    }

    fn kick(&mut self, from: Act, to: Act) {
        self.motion.squash += match (from, to) {
            (Act::Run, Act::Idle | Act::Walk) | (Act::Roll, _) => -2.2,
            (_, Act::Run) => -1.4,
            (_, Act::Sit | Act::Sleep) => -1.2,
            (_, Act::Type) => -0.9,
            (_, Act::Meow | Act::Purr) => 1.6,
            (_, Act::BothPaws) => 2.0,
            (_, Act::Stretch | Act::Wake) => 1.0,
            _ => 0.0,
        };
    }
}

impl Body for Biped {
    fn tick(&mut self, s: &State, dt: f32) {
        if self.starts != s.starts {
            self.starts = s.starts;
            self.kick(s.from, s.act);
        }
        let rate = match s.act {
            _ if matches!(s.from, Act::Roll | Act::Fall) && s.t <= dt && s.act.is_tap() => 26.0,
            Act::LeftPaw | Act::RightPaw | Act::BothPaws => 26.0,
            Act::Walk | Act::Run | Act::Drag | Act::Roll => 26.0,
            _ if s.bat.is_some() => 28.0,
            Act::Sleep | Act::Sit | Act::Loading => 11.0,
            Act::Play => 20.0,
            Act::Type => 19.0,
            Act::Pounce => 24.0,
            Act::Fall if s.t >= 0.8 => 14.0,
            _ => 17.0,
        };
        let mut goal = target(s, self.spec.drowsy);
        bat(&mut goal, s);
        if s.act == Act::Type {
            press_keys(&mut goal, s);
        }
        spring(&mut self.pose, &mut self.motion, &goal, rate, dt.min(0.05));
        let p = &mut self.pose;
        p.roll_y = s.roll_angle;
        self.motion.roll_y = 0.0;
        p.squash = p.squash.clamp(-0.20, 0.18);
        p.eye_open = p.eye_open.clamp(0.0, 1.0);
        p.mouth = p.mouth.clamp(0.0, 1.0);
        p.tuck = p.tuck.clamp(0.0, 1.0);
        p.paw_lead = p.paw_lead.clamp(0.0, 1.0);
        p.wing_pillow = p.wing_pillow.clamp(-1.0, 1.0);
    }
}

fn eyes(s: &State) -> Eyes {
    match s.act {
        Act::Sleep if s.t > 0.65 => Eyes::Closed,
        Act::Purr | Act::Meow | Act::Eat => Eyes::Happy,
        Act::Fall => Eyes::Dizzy,
        Act::Play if s.toy_spec.happy(s.t) => Eyes::Happy,
        Act::Wake if s.t < 0.55 => Eyes::Closed,
        Act::Stretch if s.t > 0.35 && s.t < 0.95 => Eyes::Closed,
        _ => Eyes::Open,
    }
}

/// 一只鸭脚在步态循环里的位移与脚掌俯仰（前 55% 贴地向后平推不打滑，后 45% 抬脚迈步）。
fn foot_step(p: f32, amp: f32, lift: f32) -> (V3, f32) {
    let p = frac(p);
    if p < 0.55 {
        let u = p / 0.55;
        return (v3(amp * (1.0 - 2.0 * u), 0.0, 0.0), 0.08 * u);
    }
    let q = (p - 0.55) / 0.45;
    (v3(amp * (-1.0 + 2.0 * smooth(q)), 0.0, lift * sin(PI * q)), -0.34 * sin(PI * q))
}

fn target(s: &State, drowsy: bool) -> BipedPose {
    let mut p = REST;
    let (t, time) = (s.t, s.time);
    let view_side = if cos(s.heading) <= 0.0 { 1.0 } else { -1.0 };

    match s.act {
        Act::Idle | Act::Purr | Act::Meow | Act::LeftPaw | Act::RightPaw | Act::BothPaws => {
            let breathe = sin(time * 2.4);
            p.head.z += breathe * 0.65;
            p.chest.z += breathe * 0.38;
            p.tail_wag = sin(time * 1.4) * 0.16;
        }
        Act::Walk => {
            walk(&mut p, s.phase);
            if drowsy {
                // 困困鸭专属：走路慢悠悠，偶尔走着走着头一点一点地打瞌睡，再惊醒（纯姿态表现，不拖慢跟随光标）
                let cycle = frac(time / 7.5) * 7.5;
                let entry = smooth((t - 0.6) / 0.5);
                let nod = smooth((cycle - 3.0) / 0.55) * (1.0 - smooth((cycle - 4.35) / 0.22)) * entry;
                let jolt = smooth((cycle - 4.35) / 0.14) * (1.0 - smooth((cycle - 4.72) / 0.30)) * entry;
                let bob_nod = 0.72 + 0.28 * sin(cycle * 5.2);
                p.head_pitch += (-0.22 * bob_nod * nod) + (0.14 * jolt);
                p.head.z += (-2.2 * bob_nod * nod) + (1.5 * jolt);
                p.head_roll += 0.13 * nod;
                p.squash += 0.03 * jolt;
                p.eye_open = (p.eye_open - 0.85 * nod).clamp(0.0, 1.0);
            }
        }
        Act::Run => run(&mut p, s.phase),
        Act::Sit => sit(&mut p, time),
        Act::Lift => {
            let kick = sin(t * 14.0);
            let flap = sin(t * 11.0);
            p.lift = 15.0 + sin(t * 5.0) * 2.0;
            p.head_roll = sin(t * 5.0) * 0.12;
            p.pelvis.z -= 4.0;
            // 两条橙脚悬空扑腾 + 翅膀扑棱
            p.foot_l = v3(2.0 + kick * 5.5, 10.5, -1.5 + kick.max(0.0) * 3.0);
            p.foot_r = v3(2.0 - kick * 5.5, -10.5, -1.5 + (-kick).max(0.0) * 3.0);
            p.foot_l_pitch = 0.25 + kick * 0.2;
            p.foot_r_pitch = 0.25 - kick * 0.2;
            p.wing_l_mid = v3(-1.0, 27.5, 39.0 + flap * 6.0);
            p.wing_l_tip = v3(-8.0, 32.0, 41.0 + flap * 10.0);
            p.wing_r_mid = v3(-1.0, -27.5, 39.0 + flap * 6.0);
            p.wing_r_tip = v3(-8.0, -32.0, 41.0 + flap * 10.0);
        }
        Act::Eat => {
            let bite = 0.5 + 0.5 * sin(t * 16.0);
            let lean = smooth(t / 0.18) * (1.0 - smooth((t - 0.95) / 0.28));
            p.body_pitch = 0.28 * lean;
            p.chest.z -= 7.5 * lean;
            p.head.x += 17.0 * lean;
            p.head.z -= (19.5 + 3.5 * bite) * lean;
            p.head_pitch -= 0.54 * lean;
            p.mouth = (0.85 * bite * lean).clamp(0.0, 1.0);
            p.tail_wag = sin(t * 10.0) * 0.45 * lean;
            p.wing_l_mid = v3(-4.0, 25.0 + 2.5 * lean, 31.0);
            p.wing_l_tip = v3(-14.0, 22.0 + 3.0 * lean, 28.0);
            p.wing_r_mid = v3(-4.0, -25.0 - 2.5 * lean, 31.0);
            p.wing_r_tip = v3(-14.0, -22.0 - 3.0 * lean, 28.0);
        }
        Act::Play => super::play::pose(&mut p, s.toy, t * s.toy_spec.speed),
        Act::Type => {
            typing(&mut p, s);
            if drowsy {
                // 困困鸭肚子更圆宽，打字时重心略后收、双肘微贴身，避免背面朝向把身前小键盘遮住。
                p.pelvis = v3(-13.5, 0.0, 15.0);
                p.pelvis_r -= 2.2;
                p.wing_l_mid.y -= 1.8;
                p.wing_r_mid.y += 1.8;
            }
        }
        Act::Pounce => super::play::pounce(&mut p, t),
        Act::Swat => super::play::swat(&mut p, t),
        Act::Loading => {
            sit(&mut p, time);
            p.head_roll = sin(time * 2.6) * 0.18;
            p.head.y = -sin(time * 2.6) * 2.2;
        }
        Act::Sleep if t < 0.45 => sit(&mut p, time),
        Act::Sleep => sleep_pose(&mut p, time, view_side),
        Act::Wake if t < 0.14 => sleep_pose(&mut p, time, view_side),
        Act::Wake if t < 0.65 => stretch_pose(&mut p, time),
        Act::Wake => {}
        Act::Stretch => {
            if t < 1.1 {
                stretch_pose(&mut p, time);
            }
        }
        Act::Drag => {
            walk(&mut p, s.phase);
            p.body_pitch = 0.16;
            p.chest.z -= 4.0;
            p.head = v3(12.0, 0.0, 56.0);
            p.head_pitch = 0.18;
            // 双翅前伸拽住光标
            p.wing_l_mid = v3(11.0, 18.0, 31.0);
            p.wing_l_tip = v3(27.0, 8.0, 15.0);
            p.wing_r_mid = v3(11.0, -18.0, 31.0);
            p.wing_r_tip = v3(27.0, -8.0, 15.0);
        }
        Act::Roll => {
            // 团成一颗白绒球滚动
            p.pelvis = v3(-3.0, 0.0, 22.0);
            p.chest = v3(3.0, 0.0, 26.0);
            p.head = v3(5.0, 0.0, 38.0);
            p.pelvis_r = 21.0;
            p.chest_r = 19.0;
            p.head_pitch = -0.35;
            p.tuck = 1.0;
            p.foot_l = v3(2.0, 8.0, 9.0);
            p.foot_r = v3(2.0, -8.0, 9.0);
            p.wing_l_mid = v3(0.0, 19.0, 24.0);
            p.wing_l_tip = v3(-8.0, 16.0, 21.0);
            p.wing_r_mid = v3(0.0, -19.0, 24.0);
            p.wing_r_tip = v3(-8.0, -16.0, 21.0);
            p.roll_y = s.roll_angle;
        }
        Act::Fall => {
            if t < 0.8 {
                run(&mut p, s.phase);
                p.head.z += 3.0;
            } else if t < 2.15 {
                let k = sin(time * 9.0) * 3.0;
                p.roll_x = PI * 0.82;
                p.lift = 24.0;
                p.pelvis = v3(-6.0, 0.0, 22.0);
                p.chest = v3(4.0, 0.0, 29.0);
                p.head = v3(12.0, 0.0, 44.0);
                p.head_pitch = -0.55;
                p.head_yaw = 0.25 * view_side;
                p.foot_l = v3(2.0 + k, 10.5, 2.0);
                p.foot_r = v3(2.0 - k, -10.5, 2.0);
                p.wing_l_mid = v3(-2.0, 28.0, 31.0);
                p.wing_l_tip = v3(-10.0, 31.0, 28.0);
                p.wing_r_mid = v3(-2.0, -28.0, 31.0);
                p.wing_r_tip = v3(-10.0, -31.0, 28.0);
            } else {
                sit(&mut p, time);
                p.head.z += 3.0;
            }
        }
    }

    match s.act {
        Act::LeftPaw | Act::RightPaw | Act::BothPaws => {
            let both = s.act == Act::BothPaws;
            // 困困鸭专属：被点一下时先发愣慢半拍（约 0.08s 歪头微张嘴），再抬翅拍下；仅影响姿态，不拖慢跟随。
            let t_act = if drowsy { (t - 0.08).max(0.0) } else { t };
            if drowsy {
                let daze = smooth(t / 0.04) * (1.0 - smooth((t - 0.07) / 0.05));
                p.head_roll += 0.09 * daze;
                p.mouth = (p.mouth + 0.22 * daze).clamp(0.0, 1.0);
            }
            let lift = smooth(t_act / 0.09);
            let slap = smooth((t_act - 0.07) / 0.15);
            let back = smooth((t_act - 0.24) / 0.14);
            let active = lift * (1.0 - back);
            let swing = sin(PI * slap) * (1.0 - back);
            p.squash = (0.07 * (1.0 - slap) - (if both { 0.10 } else { 0.06 }) * slap) * active;
            p.body_pitch = 0.14 * slap * (1.0 - back);
            p.chest.z -= 2.5 * slap * (1.0 - back);
            p.head = V3::mix(p.head, v3(10.0, 0.0, 58.0), slap * (1.0 - back));
            p.head_pitch = 0.16 - 0.10 * slap * (1.0 - back);
            if both {
                p.lift = 8.0 * lift * (1.0 - slap);
            } else if s.act == Act::LeftPaw {
                p.body_roll = -0.08 * lift * (1.0 - slap);
            } else {
                p.body_roll = 0.08 * lift * (1.0 - slap);
            }
            let strike = |side: f32, cur_mid: V3, cur_tip: V3| {
                let mid_up = v3(-1.0, side * 25.0, 39.0);
                let mid_hit = v3(9.0, side * 19.0, 30.0);
                let tip_up = v3(-6.0, side * 31.5, 41.0);
                let tip_hit = v3(21.0, side * 13.0, 17.0);
                let mid = V3::mix(cur_mid, V3::mix(mid_up, mid_hit, slap), active);
                let tip = V3::mix(
                    cur_tip,
                    V3::mix(tip_up, tip_hit, slap) + v3(0.0, side * 10.0 * swing, 4.0 * swing),
                    active,
                );
                (mid, tip)
            };
            if both || s.act == Act::LeftPaw {
                (p.wing_l_mid, p.wing_l_tip) = strike(1.0, p.wing_l_mid, p.wing_l_tip);
            }
            if both || s.act == Act::RightPaw {
                (p.wing_r_mid, p.wing_r_tip) = strike(-1.0, p.wing_r_mid, p.wing_r_tip);
            }
        }
        Act::Meow => {
            // 嘎嘎叫：仰头、3D 下嘴张开、欢快小扑翅
            let k = smooth(t / 0.12) * (1.0 - smooth((t - 0.8) / 0.25));
            p.squash = 0.06 * k;
            p.head_pitch = 0.16 + 0.26 * k;
            p.head.z += 2.5 * k;
            p.mouth = 0.9 * k;
            p.wing_l_mid = V3::mix(p.wing_l_mid, v3(-2.0, 27.0, 38.0), k);
            p.wing_l_tip = V3::mix(p.wing_l_tip, v3(-11.0, 30.0, 39.0), k);
            p.wing_r_mid = V3::mix(p.wing_r_mid, v3(-2.0, -27.0, 38.0), k);
            p.wing_r_tip = V3::mix(p.wing_r_tip, v3(-11.0, -30.0, 39.0), k);
        }
        Act::Purr => {
            // 被抚摸：开心抖翅、橙色小脚微微原地踩踩（保持在肚子下方完整露出，不半截陷进肚皮）
            let w = sin(time * 28.0);
            p.head.y = w * 0.6;
            p.body_roll = sin(time * 10.0) * 0.08;
            p.head_pitch = 0.12;
            p.tail_wag = sin(time * 12.0) * 0.5;
            let (fl, flp) = foot_step(s.phase, 2.0, 2.0);
            let (fr, frp) = foot_step(s.phase + 0.5, 2.0, 2.0);
            p.foot_l += fl + v3(2.2, 0.0, 0.0);
            p.foot_l_pitch += flp * 0.6;
            p.foot_r += fr + v3(2.2, 0.0, 0.0);
            p.foot_r_pitch += frp * 0.6;
            p.wing_l_mid.y += 3.0 + w.abs() * 2.5;
            p.wing_l_tip.y += 4.5 + w.abs() * 3.0;
            p.wing_r_mid.y -= 3.0 + w.abs() * 2.5;
            p.wing_r_tip.y -= 4.5 + w.abs() * 3.0;
        }
        _ => {}
    }

    // 休息时看向屏幕前的人（睡姿保持头埋进翅膀，呼噜转圈时不额外拧头）
    let look = wrap_angle(-PI / 2.0 - s.heading);
    match s.act {
        Act::Sit | Act::Loading => {
            p.head_yaw = look.clamp(-0.5, 0.5);
        }
        Act::Idle if s.ball.is_some() => p.head_pitch = 0.02,
        Act::Idle => {
            p.head_yaw = look.clamp(-0.25, 0.25);
            if let Some(m) = &s.idle_move {
                m.biped_pose(t, view_side, &mut p);
            } else if drowsy && s.bat.is_none() {
                // 困困鸭专属闲置表现（s.t > 1.2 后平滑淡入，常规静立图不受影响）：
                // 1) 打哈欠（仰头张嘴眯眼舒气）
                // 2) 站着睡着后身子一歪再猛然站稳（全程平滑包络、无单帧跳变）
                let gate = smooth((t - 1.2) / 0.45);
                let cyc = frac((t - 1.2).max(0.0) / 8.0) * 8.0;
                // 打哈欠：cyc in [0.4, 2.5]
                let yawn = smooth((cyc - 0.4) / 0.55) * (1.0 - smooth((cyc - 1.85) / 0.65)) * gate;
                if yawn > 1e-4 {
                    p.head_pitch += 0.20 * yawn;
                    p.head.z += 1.6 * yawn;
                    p.mouth = (p.mouth + 0.78 * yawn).clamp(0.0, 1.0);
                    p.eye_open = (p.eye_open - 0.85 * yawn).clamp(0.0, 1.0);
                    p.squash += 0.035 * yawn;
                    p.wing_l_mid.y += 2.2 * yawn;
                    p.wing_l_tip.y += 3.0 * yawn;
                    p.wing_r_mid.y -= 2.2 * yawn;
                    p.wing_r_tip.y -= 3.0 * yawn;
                }
                // 站着打盹歪身再站稳：cyc in [3.8, 6.6]
                let sway = smooth((cyc - 3.8) / 1.1) * (1.0 - smooth((cyc - 5.45) / 0.24)) * gate;
                let catch = smooth((cyc - 5.42) / 0.16) * (1.0 - smooth((cyc - 5.90) / 0.48)) * gate;
                if sway > 1e-4 || catch > 1e-4 {
                    let dir = if cos(s.heading) <= 0.0 { 1.0 } else { -1.0 };
                    p.body_roll += dir * (0.17 * sway - 0.05 * catch);
                    p.body_pitch += 0.06 * sway;
                    p.head_roll += dir * (0.20 * sway - 0.06 * catch);
                    p.head_pitch += (-0.14 * sway) + (0.08 * catch);
                    p.head.y += dir * 2.6 * sway;
                    p.mouth = (p.mouth + 0.24 * sway).clamp(0.0, 1.0);
                    p.eye_open = (p.eye_open - 0.88 * sway).clamp(0.0, 1.0);
                    p.wing_l_mid.y += 3.5 * catch;
                    p.wing_l_tip.y += 5.5 * catch;
                    p.wing_l_tip.z += 3.0 * catch;
                    p.wing_r_mid.y -= 3.5 * catch;
                    p.wing_r_tip.y -= 5.5 * catch;
                    p.wing_r_tip.z += 3.0 * catch;
                }
            }
        }
        _ => {}
    }

    if s.idle_move.is_none() && matches!(s.act, Act::Idle | Act::Sit) {
        p.head_yaw += (s.gaze.yaw - p.head_yaw) * s.gaze.weight;
        p.head_pitch += s.gaze.up * s.gaze.weight;
        // 原地转身时双脚轮流抬落，避免脚底打滑
        let step = 6.5 * s.shuffle * sin(s.phase * 2.0 * PI);
        p.foot_l.z += step.max(0.0);
        p.foot_r.z += (-step).max(0.0);
    }

    if matches!(s.act, Act::Idle | Act::Walk | Act::Run) {
        let lean = s.push * 4.5;
        let bend = (s.turn_rate * 0.09).clamp(-1.0, 1.0);
        p.chest.x -= lean * 0.35;
        p.head.x -= lean * 0.7;
        p.body_pitch -= s.push * 0.08;
        p.head_yaw += bend * 0.32;
        p.head_roll -= bend * 0.14;
        p.head.y += bend * 2.4;
        p.pelvis.y -= bend * 1.6;
        p.tail_wag -= bend * 0.5;
    }

    if matches!(s.act, Act::Idle | Act::Sit | Act::Walk | Act::Loading | Act::Play | Act::Type) && s.blinking() {
        p.eye_open = 0.0;
    }
    p.paw_lead = match s.act {
        Act::LeftPaw => 0.0,
        Act::RightPaw => 1.0,
        Act::BothPaws => 0.5,
        _ => ((p.wing_r_tip.x - p.wing_l_tip.x) / 36.0 + 0.5).clamp(0.0, 1.0),
    };
    p
}

fn walk(p: &mut BipedPose, phase: f32) {
    let w = phase * 2.0 * PI;
    let (fl, flp) = foot_step(phase, 10.5, 8.2);
    let (fr, frp) = foot_step(phase + 0.5, 10.5, 8.2);
    p.foot_l += fl;
    p.foot_l_pitch += flp;
    p.foot_r += fr;
    p.foot_r_pitch += frp;

    // 标志性柯尔鸭左右摇摆步态：迈左脚时身体向右倾，翅膀微张平衡
    let sway = sin(w);
    let bob = sin(w * 2.0);
    p.body_roll = 0.16 * sway;
    p.body_pitch = 0.08;
    p.pelvis.y = 2.4 * sway;
    p.chest.y = 1.6 * sway;
    p.head.y = 1.0 * sway;
    p.pelvis.z += bob * 1.1;
    p.chest.z += bob * 0.8;
    p.head.z += bob * 0.6;
    p.head_roll = -0.10 * sway;
    p.head_pitch = 0.04;
    p.squash = bob * 0.02;
    p.tail_wag = -0.65 * sway;

    let lift_l = (-sway).max(0.0);
    let lift_r = sway.max(0.0);
    p.wing_l_mid = v3(-4.2, 24.0 + 3.0 * lift_l, 33.5 + 4.5 * lift_l);
    p.wing_l_tip = v3(-14.0, 21.5 + 6.5 * lift_l, 30.0 + 5.5 * lift_l);
    p.wing_r_mid = v3(-4.2, -24.0 - 3.0 * lift_r, 33.5 + 4.5 * lift_r);
    p.wing_r_tip = v3(-14.0, -21.5 - 6.5 * lift_r, 30.0 + 5.5 * lift_r);
}

fn run(p: &mut BipedPose, phase: f32) {
    let w = phase * 2.0 * PI;
    let (fl, flp) = foot_step(phase, 14.5, 10.0);
    let (fr, frp) = foot_step(phase + 0.5, 14.5, 10.0);
    p.foot_l += fl;
    p.foot_l_pitch += flp;
    p.foot_r += fr;
    p.foot_r_pitch += frp;

    let sway = sin(w);
    let flap = sin(w * 2.0);
    p.body_roll = 0.12 * sway;
    p.body_pitch = 0.18;
    p.lift = flap.max(0.0) * 5.0;
    p.pelvis = v3(-6.0, 1.8 * sway, 27.5);
    p.chest = v3(6.5, 1.2 * sway, 36.0);
    p.head = v3(11.5, 0.8 * sway, 59.5);
    p.head_pitch = 0.18;
    p.head_roll = -0.08 * sway;
    p.squash = flap * 0.04;
    p.tail_wag = -0.75 * sway;

    // 奔跑时双翅欢快扑腾
    p.wing_l_mid = v3(-2.0, 27.0, 38.5 + flap * 5.0);
    p.wing_l_tip = v3(-10.0, 31.5, 39.5 + flap * 9.0);
    p.wing_r_mid = v3(-2.0, -27.0, 38.5 + flap * 5.0);
    p.wing_r_tip = v3(-10.0, -31.5, 39.5 + flap * 9.0);
}

fn sit(p: &mut BipedPose, time: f32) {
    let b = sin(time * 2.0);
    p.pelvis = v3(-6.5, 0.0, 15.5);
    p.chest = v3(4.5, 0.0, 22.0 + b * 0.45);
    p.head = v3(7.5, 0.0, 46.8 + b * 0.65);
    p.pelvis_r = 23.2 + b * 0.2;
    p.chest_r = 18.8;
    p.body_pitch = 0.06;
    p.head_pitch = 0.06;
    p.foot_l = v3(9.5, 10.2, 3.2);
    p.foot_r = v3(9.5, -10.2, 3.2);
    p.foot_l_pitch = -0.06;
    p.foot_r_pitch = -0.06;
    p.wing_l_mid = v3(-5.0, 24.2, 17.5);
    p.wing_l_tip = v3(-16.5, 19.5, 14.8);
    p.wing_r_mid = v3(-5.0, -24.2, 17.5);
    p.wing_r_tip = v3(-16.5, -19.5, 14.8);
    p.tail_wag = sin(time * 1.1) * 0.10;
}

/// 睡姿：肚子贴地蜷伏，头转向背后把嘴完全藏进抬起裹住的翅膀，只露闭着的眼睛。
fn sleep_pose(p: &mut BipedPose, time: f32, view_side: f32) {
    let b = sin(time * 1.6);
    p.pelvis = v3(-6.0, 0.0, 17.5 + b * 0.4);
    p.chest = v3(5.0, 0.0, 21.5 + b * 0.35);
    p.pelvis_r = 23.0 + b * 0.35;
    p.chest_r = 19.0;
    p.neck_r = 12.2;
    p.head = v3(1.5, view_side * 1.5, 40.5 + b * 0.45);
    p.head_yaw = view_side * 1.82;
    p.head_pitch = -0.06;
    p.head_roll = view_side * 0.04;
    p.foot_l = v3(3.0, 9.2, 3.2);
    p.foot_r = v3(3.0, -9.2, 3.2);
    // 朝向屏幕一侧的翅膀抬起完整包住嘴部（零橙色嘴尖外露），另一侧贴身收拢
    let pillow_mid = v3(-2.5, view_side * 24.5, 32.5 + b * 0.3);
    let pillow_tip = v3(-18.5, view_side * 19.5, 31.0 + b * 0.3);
    let tuck_mid = v3(-5.5, -view_side * 23.0, 19.5);
    let tuck_tip = v3(-16.5, -view_side * 18.5, 17.0);
    if view_side > 0.0 {
        p.wing_l_mid = pillow_mid;
        p.wing_l_tip = pillow_tip;
        p.wing_r_mid = tuck_mid;
        p.wing_r_tip = tuck_tip;
    } else {
        p.wing_r_mid = pillow_mid;
        p.wing_r_tip = pillow_tip;
        p.wing_l_mid = tuck_mid;
        p.wing_l_tip = tuck_tip;
    }
    p.tail_wag = 0.0;
    p.wing_pillow = view_side;
}

/// 伸懒腰 / 醒来舒展：挺胸抬头、双翅向后上方大幅展开。
fn stretch_pose(p: &mut BipedPose, time: f32) {
    p.pelvis = v3(-7.0, 0.0, 26.0);
    p.chest = v3(6.0, 0.0, 36.0);
    p.head = v3(10.0, 0.0, 62.5);
    p.body_pitch = 0.14;
    p.head_pitch = 0.24;
    p.squash = 0.05;
    p.wing_l_mid = v3(-6.0, 28.0, 44.0);
    p.wing_l_tip = v3(-18.0, 30.0, 52.0);
    p.wing_r_mid = v3(-6.0, -28.0, 44.0);
    p.wing_r_tip = v3(-18.0, -30.0, 52.0);
    p.tail_wag = sin(time * 6.0) * 0.35;
}

/// 坐姿微微前倾，双翅在身前小键盘上按 15 个区域精准踩踏。
fn typing(p: &mut BipedPose, s: &State) {
    sit(p, s.time);
    let lp = s.key_left_press.clamp(0.0, 1.0);
    let rp = s.key_right_press.clamp(0.0, 1.0);
    let tempo = s.key_tempo.clamp(0.0, 1.0);
    let energy = lp.max(rp);
    let bob = sin(s.time * (2.4 + 3.0 * tempo)) * 0.4;
    p.pelvis = v3(-10.0, 0.0, 16.5);
    p.chest = v3(1.5 + energy * 1.2, 0.0, 26.0 - energy * 1.0 + bob);
    p.head = v3(5.5 + energy * 1.4, (lp - rp) * 1.1, 51.0 - energy * 1.2 + bob * 1.1);
    p.body_pitch = 0.10 + energy * 0.04;
    p.head_pitch = -0.02 - energy * 0.06;
    p.head_yaw = (lp - rp) * 0.10;
    p.head_roll = (lp - rp) * 0.07;
    p.squash = -0.03 * energy;
    // 双脚略微向后收在身下，为身前小键盘留出完整可见空间
    p.foot_l = v3(3.0, 10.5, 3.2);
    p.foot_r = v3(3.0, -10.5, 3.2);
    // 翅膀悬停在小键盘上方准备落翅
    p.wing_l_mid = v3(8.5, 18.0, 26.5 + 1.5 * rp);
    p.wing_l_tip = v3(25.5, 11.5, 17.5 + 2.5 * rp);
    p.wing_r_mid = v3(8.5, -18.0, 26.5 + 1.5 * lp);
    p.wing_r_tip = v3(25.5, -11.5, 17.5 + 2.5 * lp);
    p.tail_wag = sin(s.time * (2.2 + 3.6 * tempo)) * (0.14 + 0.16 * tempo);
}

/// 轻碰光标 / 拨球：反解画布坐标，伸出对应一侧的翅尖触碰目标，同时微微歪头探嘴。
fn bat(p: &mut BipedPose, s: &State) {
    let Some((dot, left, w)) = s.bat else { return };
    // 触碰期间把躯干倾角线性归零，使反解出的翅尖精确落到 dot 上（零偏移）
    p.body_pitch *= 1.0 - w;
    p.body_roll *= 1.0 - w;
    let angle = s.heading + s.spin();
    let (a, b) = (sin(angle), cos(angle));
    let z = if s.act == Act::Swat { 16.0 } else { 6.0 } + (1.0 - w) * 10.0;
    let y = (dot.y - (z * (1.0 + p.squash) + p.lift) * CAM_COS) / CAM_SIN;
    let scale = 1.0 - p.squash * 0.5;
    let tip = v3((b * dot.x + a * y) / scale, (b * y - a * dot.x) / scale, z);
    let side = if left { 1.0 } else { -1.0 };
    let sh = p.chest + v3(-1.0, side * 15.8, 1.0);
    // 两段翅膀按骨骼方向球面插值（上臂向外展开、前臂抬弧前探），起止点精确对齐且全程折角平滑
    let (cur_mid, cur_tip) = if left { (p.wing_l_mid, p.wing_l_tip) } else { (p.wing_r_mid, p.wing_r_tip) };
    let mid_goal = V3::mix(sh, tip, 0.48) + v3(0.0, side * 5.0, 4.0);
    let arc = sin(PI * w);
    let slerp_bone = |a: V3, b: V3, bias: V3| {
        let (la, lb) = (a.length().max(1.0), b.length().max(1.0));
        let dir = (a * ((1.0 - w) / la) + b * (w / lb) + bias).unit();
        dir * (la + (lb - la) * w)
    };
    let new_mid = sh + slerp_bone(cur_mid - sh, mid_goal - sh, v3(0.0, side * 0.9 * arc, 0.3 * arc));
    let new_tip = new_mid + slerp_bone(cur_tip - cur_mid, tip - mid_goal, v3(0.0, 0.0, 0.95 * arc));
    if left {
        p.wing_l_mid = new_mid;
        p.wing_l_tip = new_tip;
    } else {
        p.wing_r_mid = new_mid;
        p.wing_r_tip = new_tip;
    }
    let target_lead = if left { 0.0 } else { 1.0 };
    p.paw_lead = p.paw_lead + (target_lead - p.paw_lead) * w;
    p.head_pitch -= 0.14 * w;
    p.head_roll += side * 0.09 * w;
}

/// 将双翅翅尖按当前按压强度精准落到 15 个键盘区域之一。
fn press_keys(p: &mut BipedPose, s: &State) {
    let target = |zone: crate::KeyZone| {
        let (x, y, _, _) = zone.geometry();
        let k = s.key_show;
        let scale = 1.0 - p.squash * 0.5;
        v3(
            (35.0 + (x - 35.0) * k) / scale - 3.0,
            y * k / scale,
            4.5 + (3.8 + (x - 25.5) * 3.0 / 23.0) * k / (1.0 + p.squash),
        )
    };
    let (left, right) = (target(s.key_zones[0]), target(s.key_zones[1]));
    let lp = s.key_left_press.clamp(0.0, 1.0);
    let rp = s.key_right_press.clamp(0.0, 1.0);
    p.wing_l_tip = V3::mix(p.wing_l_tip, left, lp);
    p.wing_l_mid = V3::mix(p.wing_l_mid, V3::mix(p.chest + v3(0.0, 15.8, 1.0), left, 0.42) + v3(0.0, 5.0, 5.5), lp);
    p.wing_r_tip = V3::mix(p.wing_r_tip, right, rp);
    p.wing_r_mid = V3::mix(p.wing_r_mid, V3::mix(p.chest + v3(0.0, -15.8, 1.0), right, 0.42) + v3(0.0, -5.0, 5.5), rp);
}
