//! 闲置小动作（数据驱动）：从 JSON 加载动作曲线，支持内置与内容包热更新。
//! 时间来自 State，打断或动作被内容包移除时沿用骨骼弹簧、图片限速和 spin_offset 平滑收尾。
use crate::{
    biped::BipedPose,
    math::*,
    picture::PictureFrame,
    quadruped::Pose,
    reader::{self, LoadError, Obj},
    Rng,
};
use std::{
    collections::{BTreeSet, HashMap},
    path::Path,
    sync::{Arc, OnceLock},
};

mod files {
    include!(concat!(env!("OUT_DIR"), "/moves.rs"));
}

/// 当前动作数据格式版本。
pub const SCHEMA_VERSION: u64 = 1;
/// 单个动作允许的时长范围（秒）。
pub const MIN_DURATION: f32 = 0.2;
pub const MAX_DURATION: f32 = 12.0;
/// 单个动作允许的随机权重范围。
pub const MIN_WEIGHT: f64 = 0.05;
pub const MAX_WEIGHT: f64 = 20.0;
/// 单个动作内命名信号、单体型轨道、总曲线与单条关键帧曲线的上限。
pub const MAX_SIGNALS: usize = 16;
pub const MAX_TRACKS_PER_RIG: usize = 64;
pub const MAX_TOTAL_CURVES: usize = 64;
pub const MAX_KEYFRAMES: usize = 32;

/// 闲置小动作分类，用于「动作」页分组展示。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdleGroup {
    Calm,
    Lively,
}

impl IdleGroup {
    pub const ALL: [Self; 2] = [Self::Calm, Self::Lively];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Calm => "calm",
            Self::Lively => "lively",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Calm => "安静",
            Self::Lively => "活泼",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "calm" => Some(Self::Calm),
            "lively" => Some(Self::Lively),
            _ => None,
        }
    }
}

/// 哪些闲置小动作处于开启状态，默认全部开启（按动作 id 屏蔽关闭项）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdleMoveSet {
    allow_only: bool,
    ids: BTreeSet<String>,
}

impl IdleMoveSet {
    /// 允许任意动作（默认，新内容包加入的动作自动启用）。
    pub fn all() -> Self {
        Self { allow_only: false, ids: BTreeSet::new() }
    }

    /// 禁用全部动作。
    pub fn none() -> Self {
        Self { allow_only: true, ids: BTreeSet::new() }
    }

    pub fn from_disabled<'a>(ids: impl IntoIterator<Item = &'a str>) -> Self {
        let mut set = Self::all();
        for id in ids {
            let trimmed = id.trim();
            if !trimmed.is_empty() {
                set.set(trimmed, false);
            }
        }
        set
    }

    pub fn contains(&self, id: &str) -> bool {
        if self.allow_only {
            self.ids.contains(id)
        } else {
            !self.ids.contains(id)
        }
    }

    pub fn set(&mut self, id: &str, enabled: bool) {
        if self.allow_only {
            if enabled {
                self.ids.insert(id.to_owned());
            } else {
                self.ids.remove(id);
            }
        } else if enabled {
            self.ids.remove(id);
        } else {
            self.ids.insert(id.to_owned());
        }
    }

    pub fn is_empty_for(&self, library: &MoveLibrary) -> bool {
        library.items().iter().all(|m| !self.contains(m.id()))
    }

    pub fn enabled_count(&self, library: &MoveLibrary) -> usize {
        library.items().iter().filter(|m| self.contains(m.id())).count()
    }
}

/// 单个闲置小动作（引用计数只读句柄，克隆零堆分配，内容包热替换移除时可安全平滑收尾）。
#[derive(Clone, Debug)]
pub struct IdleMove(Arc<MoveData>);

impl PartialEq for IdleMove {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

#[derive(Clone, Debug, PartialEq)]
struct MoveData {
    id: String,
    name: String,
    name_en: String,
    group: IdleGroup,
    duration: f32,
    weight: f64,
    after_fall: bool,
    preview_at: f32,
    turn: Option<Curve>,
    picture_spin_center: bool,
    signals: Vec<Signal>,
    quadruped: Vec<Track<QuadTarget>>,
    quadruped_mask: u16,
    biped: Vec<Track<BipedTarget>>,
    biped_mask: u16,
    picture: Vec<Track<PictureTarget>>,
    picture_mask: u16,
    authored_quadruped: bool,
    authored_biped: bool,
    authored_picture: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Signal {
    curve: Curve,
    /// 可选前置信号包络（解析后按拓扑序编号，必然小于当前下标，绝不循环）。
    envelope: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ease {
    Linear,
    Smooth,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Keyframe {
    t: f32,
    v: f32,
    ease: Ease,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WaveShape {
    Sin,
    Cos,
    Beat,
}

#[derive(Clone, Debug, PartialEq)]
enum Curve {
    Keys {
        points: Vec<Keyframe>,
        repeat: Option<f32>,
        fade_in: f32,
        fade_out: f32,
    },
    Arc {
        start: f32,
        length: f32,
        amp: f32,
        repeat: Option<f32>,
        fade_in: f32,
        fade_out: f32,
    },
    Wave {
        shape: WaveShape,
        period: f32,
        phase: f32,
        amp: f32,
        power: f32,
        start: f32,
        end: f32,
        fade_in: f32,
        fade_out: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TrackOp {
    Add,
    Mix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rectify {
    None,
    Pos,
    Neg,
    Abs,
}

#[derive(Clone, Debug, PartialEq)]
enum Source {
    Signal(u8),
    Inline(Curve),
}

#[derive(Clone, Debug, PartialEq)]
struct Track<T> {
    target: T,
    op: TrackOp,
    to: f32,
    scale: f32,
    rectify: Rectify,
    side: bool,
    source: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuadTarget {
    BodyX,
    HipX,
    HipY,
    HipZ,
    ChestX,
    ChestY,
    ChestZ,
    HeadX,
    HeadY,
    HeadZ,
    FlX,
    FlY,
    FlZ,
    FrX,
    FrY,
    FrZ,
    HlX,
    HlY,
    HlZ,
    HrX,
    HrY,
    HrZ,
    TailBaseX,
    TailBaseY,
    TailBaseZ,
    HeadYaw,
    HeadPitch,
    HeadRoll,
    EarBack,
    TailUp,
    TailCurl,
    TailSide,
    TailSideCurl,
    TailWave,
    RollX,
    Lift,
    EyeOpen,
    Mouth,
    Squash,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BipedTarget {
    BodyX,
    PelvisX,
    PelvisY,
    PelvisZ,
    ChestX,
    ChestY,
    ChestZ,
    HeadX,
    HeadY,
    HeadZ,
    WingLMidX,
    WingLMidY,
    WingLMidZ,
    WingLTipX,
    WingLTipY,
    WingLTipZ,
    WingRMidX,
    WingRMidY,
    WingRMidZ,
    WingRTipX,
    WingRTipY,
    WingRTipZ,
    FootLX,
    FootLY,
    FootLZ,
    FootRX,
    FootRY,
    FootRZ,
    FootLPitch,
    FootRPitch,
    HeadYaw,
    HeadPitch,
    HeadRoll,
    BodyRoll,
    BodyPitch,
    RollX,
    Lift,
    EyeOpen,
    Mouth,
    Squash,
    TailWag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PictureTarget {
    X,
    Y,
    Rotation,
    Squash,
    ScaleX,
    ScaleY,
}

const QUAD_TARGETS: &[(&str, QuadTarget)] = &[
    ("body.x", QuadTarget::BodyX),
    ("hip.x", QuadTarget::HipX),
    ("hip.y", QuadTarget::HipY),
    ("hip.z", QuadTarget::HipZ),
    ("chest.x", QuadTarget::ChestX),
    ("chest.y", QuadTarget::ChestY),
    ("chest.z", QuadTarget::ChestZ),
    ("head.x", QuadTarget::HeadX),
    ("head.y", QuadTarget::HeadY),
    ("head.z", QuadTarget::HeadZ),
    ("fl.x", QuadTarget::FlX),
    ("fl.y", QuadTarget::FlY),
    ("fl.z", QuadTarget::FlZ),
    ("fr.x", QuadTarget::FrX),
    ("fr.y", QuadTarget::FrY),
    ("fr.z", QuadTarget::FrZ),
    ("hl.x", QuadTarget::HlX),
    ("hl.y", QuadTarget::HlY),
    ("hl.z", QuadTarget::HlZ),
    ("hr.x", QuadTarget::HrX),
    ("hr.y", QuadTarget::HrY),
    ("hr.z", QuadTarget::HrZ),
    ("tail_base.x", QuadTarget::TailBaseX),
    ("tail_base.y", QuadTarget::TailBaseY),
    ("tail_base.z", QuadTarget::TailBaseZ),
    ("head_yaw", QuadTarget::HeadYaw),
    ("head_pitch", QuadTarget::HeadPitch),
    ("head_roll", QuadTarget::HeadRoll),
    ("ear_back", QuadTarget::EarBack),
    ("tail_up", QuadTarget::TailUp),
    ("tail_curl", QuadTarget::TailCurl),
    ("tail_side", QuadTarget::TailSide),
    ("tail_side_curl", QuadTarget::TailSideCurl),
    ("tail_wave", QuadTarget::TailWave),
    ("roll_x", QuadTarget::RollX),
    ("lift", QuadTarget::Lift),
    ("eye_open", QuadTarget::EyeOpen),
    ("mouth", QuadTarget::Mouth),
    ("squash", QuadTarget::Squash),
];

const BIPED_TARGETS: &[(&str, BipedTarget)] = &[
    ("body.x", BipedTarget::BodyX),
    ("pelvis.x", BipedTarget::PelvisX),
    ("pelvis.y", BipedTarget::PelvisY),
    ("pelvis.z", BipedTarget::PelvisZ),
    ("chest.x", BipedTarget::ChestX),
    ("chest.y", BipedTarget::ChestY),
    ("chest.z", BipedTarget::ChestZ),
    ("head.x", BipedTarget::HeadX),
    ("head.y", BipedTarget::HeadY),
    ("head.z", BipedTarget::HeadZ),
    ("wing_l_mid.x", BipedTarget::WingLMidX),
    ("wing_l_mid.y", BipedTarget::WingLMidY),
    ("wing_l_mid.z", BipedTarget::WingLMidZ),
    ("wing_l_tip.x", BipedTarget::WingLTipX),
    ("wing_l_tip.y", BipedTarget::WingLTipY),
    ("wing_l_tip.z", BipedTarget::WingLTipZ),
    ("wing_r_mid.x", BipedTarget::WingRMidX),
    ("wing_r_mid.y", BipedTarget::WingRMidY),
    ("wing_r_mid.z", BipedTarget::WingRMidZ),
    ("wing_r_tip.x", BipedTarget::WingRTipX),
    ("wing_r_tip.y", BipedTarget::WingRTipY),
    ("wing_r_tip.z", BipedTarget::WingRTipZ),
    ("foot_l.x", BipedTarget::FootLX),
    ("foot_l.y", BipedTarget::FootLY),
    ("foot_l.z", BipedTarget::FootLZ),
    ("foot_r.x", BipedTarget::FootRX),
    ("foot_r.y", BipedTarget::FootRY),
    ("foot_r.z", BipedTarget::FootRZ),
    ("foot_l_pitch", BipedTarget::FootLPitch),
    ("foot_r_pitch", BipedTarget::FootRPitch),
    ("head_yaw", BipedTarget::HeadYaw),
    ("head_pitch", BipedTarget::HeadPitch),
    ("head_roll", BipedTarget::HeadRoll),
    ("body_roll", BipedTarget::BodyRoll),
    ("body_pitch", BipedTarget::BodyPitch),
    ("roll_x", BipedTarget::RollX),
    ("lift", BipedTarget::Lift),
    ("eye_open", BipedTarget::EyeOpen),
    ("mouth", BipedTarget::Mouth),
    ("squash", BipedTarget::Squash),
    ("tail_wag", BipedTarget::TailWag),
];

const PICTURE_TARGETS: &[(&str, PictureTarget)] = &[
    ("x", PictureTarget::X),
    ("y", PictureTarget::Y),
    ("rotation", PictureTarget::Rotation),
    ("squash", PictureTarget::Squash),
    ("scale_x", PictureTarget::ScaleX),
    ("scale_y", PictureTarget::ScaleY),
];

#[inline]
fn fade_window(t: f32, start: f32, end: f32, fade_in: f32, fade_out: f32) -> f32 {
    if t < start || t > end {
        return 0.0;
    }
    let a = if fade_in > 0.0 { smooth((t - start) / fade_in) } else { 1.0 };
    let b = if fade_out > 0.0 { smooth((end - t) / fade_out) } else { 1.0 };
    a * b
}

impl Curve {
    #[inline]
    fn eval(&self, t: f32, duration: f32) -> f32 {
        match self {
            Curve::Keys { points, repeat, fade_in, fade_out } => {
                let local = match repeat {
                    Some(period) => t.rem_euclid(*period),
                    None => t,
                };
                let v = eval_keys(points, local);
                v * fade_window(t, 0.0, duration, *fade_in, *fade_out)
            }
            Curve::Arc { start, length, amp, repeat, fade_in, fade_out } => {
                let local = match repeat {
                    Some(period) => t.rem_euclid(*period),
                    None => t,
                };
                let u = (local - start) / length;
                let arc = (4.0 * u * (1.0 - u)).max(0.0);
                amp * arc * fade_window(t, 0.0, duration, *fade_in, *fade_out)
            }
            Curve::Wave { shape, period, phase, amp, power, start, end, fade_in, fade_out } => {
                let env = fade_window(t, *start, *end, *fade_in, *fade_out);
                if env == 0.0 {
                    return 0.0;
                }
                let angle = 2.0 * PI * (t - phase) / period;
                let raw = match shape {
                    WaveShape::Sin => sin(angle),
                    WaveShape::Cos => cos(angle),
                    WaveShape::Beat => 0.5 * (1.0 - cos(angle)),
                };
                let shaped = if (*power - 1.0).abs() < 1e-6 {
                    raw
                } else if (*power - 1.5).abs() < 1e-6 && raw >= 0.0 {
                    raw * raw.sqrt()
                } else {
                    raw.signum() * libm::powf(raw.abs(), *power)
                };
                amp * shaped * env
            }
        }
    }
}

#[inline]
fn eval_keys(points: &[Keyframe], t: f32) -> f32 {
    if points.is_empty() {
        return 0.0;
    }
    if t <= points[0].t {
        return points[0].v;
    }
    let last = points.len() - 1;
    if t >= points[last].t {
        return points[last].v;
    }
    // 关键帧最多 32 个，线性扫描比二分分支更少、缓存更友好。
    for i in 0..last {
        let a = points[i];
        let b = points[i + 1];
        if t <= b.t {
            let u = (t - a.t) / (b.t - a.t);
            return match a.ease {
                Ease::Hold => a.v,
                Ease::Linear => a.v + (b.v - a.v) * u,
                Ease::Smooth => a.v + (b.v - a.v) * smooth(u),
            };
        }
    }
    points[last].v
}

#[inline]
fn apply_rectify(v: f32, r: Rectify) -> f32 {
    match r {
        Rectify::None => v,
        Rectify::Pos => v.max(0.0),
        Rectify::Neg => (-v).max(0.0),
        Rectify::Abs => v.abs(),
    }
}

#[inline]
fn apply_scalar(dst: &mut f32, op: TrackOp, val: f32, to: f32, side: f32, use_side: bool) {
    match op {
        TrackOp::Add => *dst += if use_side { val * side } else { val },
        TrackOp::Mix => {
            let w = val.clamp(0.0, 1.0);
            if w > 0.0 {
                let target = if use_side { to * side } else { to };
                *dst += (target - *dst) * w;
            }
        }
    }
}

impl MoveData {
    #[inline]
    fn eval_signals(&self, t: f32, mask: u16) -> [f32; MAX_SIGNALS] {
        let mut out = [0.0f32; MAX_SIGNALS];
        if mask == 0 {
            return out;
        }
        for (i, sig) in self.signals.iter().enumerate() {
            if (mask & (1u16 << i)) == 0 {
                continue;
            }
            let mut v = sig.curve.eval(t, self.duration);
            if let Some(env_idx) = sig.envelope {
                v *= out[env_idx as usize];
            }
            out[i] = v;
        }
        out
    }

    #[inline]
    fn track_value<T>(&self, tr: &Track<T>, t: f32, sigs: &[f32; MAX_SIGNALS]) -> f32 {
        let raw = match &tr.source {
            Source::Signal(idx) => sigs[*idx as usize],
            Source::Inline(curve) => curve.eval(t, self.duration),
        };
        apply_rectify(raw, tr.rectify) * tr.scale
    }
}

impl IdleMove {
    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn name_en(&self) -> &str {
        &self.0.name_en
    }

    pub fn group(&self) -> IdleGroup {
        self.0.group
    }

    pub fn duration(&self) -> f32 {
        self.0.duration
    }

    pub fn weight(&self) -> f64 {
        self.0.weight
    }

    pub fn after_fall(&self) -> bool {
        self.0.after_fall
    }

    pub fn preview_at(&self) -> f32 {
        self.0.preview_at
    }

    /// 是否显式编写了四足曲线（否则由两足曲线自动映射）。
    pub fn has_authored_quadruped(&self) -> bool {
        self.0.authored_quadruped
    }

    /// 是否显式编写了两足曲线（否则由四足曲线自动映射）。
    pub fn has_authored_biped(&self) -> bool {
        self.0.authored_biped
    }

    /// 是否显式编写了图片角色曲线（否则由已有骨骼曲线自动映射）。
    pub fn has_authored_picture(&self) -> bool {
        self.0.authored_picture
    }

    pub(crate) fn turn(&self, t: f32) -> f32 {
        self.0.turn.as_ref().map_or(0.0, |c| c.eval(t, self.0.duration))
    }

    pub(crate) fn pose(&self, t: f32, side: f32, p: &mut Pose) {
        if t >= self.0.duration || self.0.quadruped.is_empty() {
            return;
        }
        let sigs = self.0.eval_signals(t, self.0.quadruped_mask);
        for tr in &self.0.quadruped {
            let v = self.0.track_value(tr, t, &sigs);
            match tr.target {
                QuadTarget::BodyX => {
                    let dx = if tr.side { v * side } else { v };
                    for joint in [&mut p.hip, &mut p.chest, &mut p.head, &mut p.fl, &mut p.fr, &mut p.hl, &mut p.hr] {
                        joint.x += dx;
                    }
                }
                QuadTarget::HipX => apply_scalar(&mut p.hip.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HipY => apply_scalar(&mut p.hip.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HipZ => apply_scalar(&mut p.hip.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::ChestX => apply_scalar(&mut p.chest.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::ChestY => apply_scalar(&mut p.chest.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::ChestZ => apply_scalar(&mut p.chest.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HeadX => apply_scalar(&mut p.head.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HeadY => apply_scalar(&mut p.head.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HeadZ => apply_scalar(&mut p.head.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::FlX => apply_scalar(&mut p.fl.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::FlY => apply_scalar(&mut p.fl.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::FlZ => apply_scalar(&mut p.fl.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::FrX => apply_scalar(&mut p.fr.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::FrY => apply_scalar(&mut p.fr.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::FrZ => apply_scalar(&mut p.fr.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HlX => apply_scalar(&mut p.hl.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HlY => apply_scalar(&mut p.hl.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HlZ => apply_scalar(&mut p.hl.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HrX => apply_scalar(&mut p.hr.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HrY => apply_scalar(&mut p.hr.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HrZ => apply_scalar(&mut p.hr.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailBaseX => apply_scalar(&mut p.tail_base.x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailBaseY => apply_scalar(&mut p.tail_base.y, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailBaseZ => apply_scalar(&mut p.tail_base.z, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HeadYaw => apply_scalar(&mut p.head_yaw, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HeadPitch => apply_scalar(&mut p.head_pitch, tr.op, v, tr.to, side, tr.side),
                QuadTarget::HeadRoll => apply_scalar(&mut p.head_roll, tr.op, v, tr.to, side, tr.side),
                QuadTarget::EarBack => apply_scalar(&mut p.ear_back, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailUp => apply_scalar(&mut p.tail_up, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailCurl => apply_scalar(&mut p.tail_curl, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailSide => apply_scalar(&mut p.tail_side, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailSideCurl => apply_scalar(&mut p.tail_side_curl, tr.op, v, tr.to, side, tr.side),
                QuadTarget::TailWave => apply_scalar(&mut p.tail_wave, tr.op, v, tr.to, side, tr.side),
                QuadTarget::RollX => apply_scalar(&mut p.roll_x, tr.op, v, tr.to, side, tr.side),
                QuadTarget::Lift => apply_scalar(&mut p.lift, tr.op, v, tr.to, side, tr.side),
                QuadTarget::EyeOpen => apply_scalar(&mut p.eye_open, tr.op, v, tr.to, side, tr.side),
                QuadTarget::Mouth => apply_scalar(&mut p.mouth, tr.op, v, tr.to, side, tr.side),
                QuadTarget::Squash => apply_scalar(&mut p.squash, tr.op, v, tr.to, side, tr.side),
            }
        }
    }

    pub(crate) fn biped_pose(&self, t: f32, side: f32, p: &mut BipedPose) {
        if t >= self.0.duration || self.0.biped.is_empty() {
            return;
        }
        let sigs = self.0.eval_signals(t, self.0.biped_mask);
        for tr in &self.0.biped {
            let v = self.0.track_value(tr, t, &sigs);
            match tr.target {
                BipedTarget::BodyX => {
                    let dx = if tr.side { v * side } else { v };
                    for joint in [
                        &mut p.pelvis,
                        &mut p.chest,
                        &mut p.head,
                        &mut p.wing_l_mid,
                        &mut p.wing_l_tip,
                        &mut p.wing_r_mid,
                        &mut p.wing_r_tip,
                        &mut p.foot_l,
                        &mut p.foot_r,
                    ] {
                        joint.x += dx;
                    }
                }
                BipedTarget::PelvisX => apply_scalar(&mut p.pelvis.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::PelvisY => apply_scalar(&mut p.pelvis.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::PelvisZ => apply_scalar(&mut p.pelvis.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::ChestX => apply_scalar(&mut p.chest.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::ChestY => apply_scalar(&mut p.chest.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::ChestZ => apply_scalar(&mut p.chest.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::HeadX => apply_scalar(&mut p.head.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::HeadY => apply_scalar(&mut p.head.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::HeadZ => apply_scalar(&mut p.head.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingLMidX => apply_scalar(&mut p.wing_l_mid.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingLMidY => apply_scalar(&mut p.wing_l_mid.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingLMidZ => apply_scalar(&mut p.wing_l_mid.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingLTipX => apply_scalar(&mut p.wing_l_tip.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingLTipY => apply_scalar(&mut p.wing_l_tip.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingLTipZ => apply_scalar(&mut p.wing_l_tip.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingRMidX => apply_scalar(&mut p.wing_r_mid.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingRMidY => apply_scalar(&mut p.wing_r_mid.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingRMidZ => apply_scalar(&mut p.wing_r_mid.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingRTipX => apply_scalar(&mut p.wing_r_tip.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingRTipY => apply_scalar(&mut p.wing_r_tip.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::WingRTipZ => apply_scalar(&mut p.wing_r_tip.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootLX => apply_scalar(&mut p.foot_l.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootLY => apply_scalar(&mut p.foot_l.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootLZ => apply_scalar(&mut p.foot_l.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootRX => apply_scalar(&mut p.foot_r.x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootRY => apply_scalar(&mut p.foot_r.y, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootRZ => apply_scalar(&mut p.foot_r.z, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootLPitch => apply_scalar(&mut p.foot_l_pitch, tr.op, v, tr.to, side, tr.side),
                BipedTarget::FootRPitch => apply_scalar(&mut p.foot_r_pitch, tr.op, v, tr.to, side, tr.side),
                BipedTarget::HeadYaw => apply_scalar(&mut p.head_yaw, tr.op, v, tr.to, side, tr.side),
                BipedTarget::HeadPitch => apply_scalar(&mut p.head_pitch, tr.op, v, tr.to, side, tr.side),
                BipedTarget::HeadRoll => apply_scalar(&mut p.head_roll, tr.op, v, tr.to, side, tr.side),
                BipedTarget::BodyRoll => apply_scalar(&mut p.body_roll, tr.op, v, tr.to, side, tr.side),
                BipedTarget::BodyPitch => apply_scalar(&mut p.body_pitch, tr.op, v, tr.to, side, tr.side),
                BipedTarget::RollX => apply_scalar(&mut p.roll_x, tr.op, v, tr.to, side, tr.side),
                BipedTarget::Lift => apply_scalar(&mut p.lift, tr.op, v, tr.to, side, tr.side),
                BipedTarget::EyeOpen => apply_scalar(&mut p.eye_open, tr.op, v, tr.to, side, tr.side),
                BipedTarget::Mouth => apply_scalar(&mut p.mouth, tr.op, v, tr.to, side, tr.side),
                BipedTarget::Squash => apply_scalar(&mut p.squash, tr.op, v, tr.to, side, tr.side),
                BipedTarget::TailWag => apply_scalar(&mut p.tail_wag, tr.op, v, tr.to, side, tr.side),
            }
        }
    }

    pub(crate) fn picture(&self, t: f32, dir: f32, p: &mut PictureFrame) {
        if t < self.0.duration && !self.0.picture.is_empty() {
            let sigs = self.0.eval_signals(t, self.0.picture_mask);
            for tr in &self.0.picture {
                let v = self.0.track_value(tr, t, &sigs);
                let signed = if tr.side { v * dir } else { v };
                match tr.target {
                    PictureTarget::X => {
                        p.at[0] += signed;
                        p.shadow[0] += signed;
                    }
                    PictureTarget::Y => p.at[1] += signed,
                    PictureTarget::Rotation => p.rotation += signed,
                    PictureTarget::Squash => {
                        p.scale[0] += signed;
                        p.scale[1] -= signed;
                    }
                    PictureTarget::ScaleX => p.scale[0] += signed,
                    PictureTarget::ScaleY => p.scale[1] += signed,
                }
            }
        }
        if self.0.picture_spin_center {
            // 绕贴纸中心转，起止仍锚定在脚下。
            let dy = (0.5 - p.foot) * p.side * p.scale[1];
            p.at[1] += dy;
            p.foot = 0.5;
            p.rotation = self.turn(t);
        }
    }

    /// 解析并严格校验单个闲置小动作 JSON 文件。
    pub fn parse(file: &str, json: &[u8]) -> Result<Self, LoadError> {
        let map = reader::document(file, json, SCHEMA_VERSION)?;
        let data = reader::read(file, &map, |o| parse_move(o))?;
        validate_move(file, &data)?;
        Ok(IdleMove(Arc::new(data)))
    }
}

/// 闲置小动作库（内置动作 + 内容包增量覆盖）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveLibrary {
    items: Vec<IdleMove>,
}

impl MoveLibrary {
    /// 内置 6 个闲置小动作，直接从 `crates/core/moves/*.json` 读取。
    pub fn builtin() -> &'static Self {
        static BUILTIN: OnceLock<MoveLibrary> = OnceLock::new();
        BUILTIN.get_or_init(|| {
            let mut lib = MoveLibrary::default();
            for &(name, bytes) in files::FILES {
                if !name.ends_with(".json") {
                    continue;
                }
                let mv = IdleMove::parse(name, bytes).unwrap_or_else(|e| panic!("内置动作文件有误：{e}"));
                lib.overlay(mv, true);
            }
            lib
        })
    }

    pub fn items(&self) -> &[IdleMove] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&IdleMove> {
        self.items.iter().find(|m| m.id() == id)
    }

    /// 按 id 合并已校验的动作；同 id 时按 `replace` 决定是否覆盖内置项，保持原有排列顺序。
    pub fn overlay(&mut self, mv: IdleMove, replace: bool) {
        if let Some(old) = self.items.iter_mut().find(|old| old.id() == mv.id()) {
            if replace {
                *old = mv;
            }
        } else {
            self.items.push(mv);
        }
    }

    /// 从目录读取全部动作 JSON，坏文件逐个返回，好文件正常载入。
    pub fn load_dir(&mut self, dir: &Path) -> std::io::Result<Vec<LoadError>> {
        let mut errors = Vec::new();
        for (file, bytes) in reader::json_files(dir)? {
            match bytes.and_then(|b| IdleMove::parse(&file, &b)) {
                Ok(mv) => self.overlay(mv, true),
                Err(e) => errors.push(e),
            }
        }
        Ok(errors)
    }

    /// 从 `allowed` 允许的动作集合里按权重随机抽取一个闲置动作；避开 `last`，仅剩 `last` 可用时复用它。
    pub fn pick(
        &self,
        rng: &mut Rng,
        last: Option<&str>,
        after_fall: bool,
        max_secs: Option<f64>,
        allowed: &IdleMoveSet,
    ) -> Option<IdleMove> {
        let eligible = |m: &IdleMove| {
            allowed.contains(m.id())
                && (!after_fall || m.after_fall())
                && max_secs.is_none_or(|limit| f64::from(m.duration()) <= limit + 1e-6)
        };
        let mut total = 0.0;
        let mut candidates: Vec<&IdleMove> = Vec::new();
        for m in &self.items {
            if last == Some(m.id()) || !eligible(m) {
                continue;
            }
            candidates.push(m);
            total += m.weight();
        }
        if candidates.is_empty() {
            return last.and_then(|id| self.get(id)).filter(|m| eligible(m)).cloned();
        }
        let mut roll = rng.range(0.0, total);
        for m in &candidates {
            roll -= m.weight();
            if roll <= 0.0 {
                return Some((*m).clone());
            }
        }
        candidates.last().copied().cloned()
    }
}

fn valid_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (1..=48).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
}

struct RawSignal {
    name: String,
    curve: Curve,
    envelope: Option<String>,
}

fn parse_move(o: &Obj) -> MoveData {
    let id = o.text("id");
    if !id.is_empty() && !valid_id(&id) {
        o.problem("id", "应为 1 到 48 个小写 ASCII 字母、数字、- 或 _，且以字母或数字开头");
    }
    let name = o.text("name");
    if name.chars().count() > 32 {
        o.problem("name", "最多 32 个字符");
    }
    let name_en = o.text("name_en");
    if name_en.chars().count() > 48 {
        o.problem("name_en", "最多 48 个字符");
    }
    let group = o.choice("group", &[("calm", IdleGroup::Calm), ("lively", IdleGroup::Lively)]);
    let duration = o.num("duration", MIN_DURATION, MAX_DURATION);
    let weight = o.num_f64("weight", MIN_WEIGHT, MAX_WEIGHT);
    let after_fall = o.flag_required("after_fall");
    let preview_at = o.num("preview_at", 0.0, duration);

    let mut total_curves = 0usize;
    let turn = o.maybe_group("turn", |g| {
        total_curves += 1;
        let (curve, env) = parse_curve(g, duration, false);
        if env.is_some() {
            g.problem("envelope", "turn 曲线不支持引用信号包络");
        }
        curve
    });
    let picture_spin_center = o.flag("picture_spin_center");

    let raw_signals: Vec<RawSignal> = o
        .map_entries("signals", |sig_name, g| {
            if !valid_id(sig_name) {
                g.problem("name", format!("信号名 \"{sig_name}\" 应为小写 ASCII 标识符"));
            }
            let (curve, envelope) = parse_curve(g, duration, true);
            RawSignal { name: sig_name.to_owned(), curve, envelope }
        })
        .unwrap_or_default()
        .into_iter()
        .map(|(_, s)| s)
        .collect();
    if raw_signals.len() > MAX_SIGNALS {
        o.problem("signals", format!("最多 {MAX_SIGNALS} 个命名信号，实际有 {}", raw_signals.len()));
    }
    total_curves += raw_signals.len();

    let (signals, sig_index) = resolve_signals(o, raw_signals);

    let authored_quadruped = o.has("quadruped");
    let authored_biped = o.has("biped");
    let authored_picture = o.has("picture");

    let quadruped_opt = o.maybe_list("quadruped", |item| {
        parse_track(item, QUAD_TARGETS, duration, &sig_index, &mut total_curves)
    });
    let biped_opt = o.maybe_list("biped", |item| {
        parse_track(item, BIPED_TARGETS, duration, &sig_index, &mut total_curves)
    });
    let picture_opt = o.maybe_list("picture", |item| {
        parse_track(item, PICTURE_TARGETS, duration, &sig_index, &mut total_curves)
    });

    if let Some(q) = &quadruped_opt {
        if q.len() > MAX_TRACKS_PER_RIG {
            o.problem("quadruped", format!("最多 {MAX_TRACKS_PER_RIG} 条轨道，实际有 {}", q.len()));
        }
    }
    if let Some(b) = &biped_opt {
        if b.len() > MAX_TRACKS_PER_RIG {
            o.problem("biped", format!("最多 {MAX_TRACKS_PER_RIG} 条轨道，实际有 {}", b.len()));
        }
    }
    if let Some(p) = &picture_opt {
        if p.len() > MAX_TRACKS_PER_RIG {
            o.problem("picture", format!("最多 {MAX_TRACKS_PER_RIG} 条轨道，实际有 {}", p.len()));
        }
    }
    if total_curves > MAX_TOTAL_CURVES {
        o.problem("signals", format!("曲线总数 {total_curves} 超过上限 {MAX_TOTAL_CURVES}"));
    }

    if !authored_quadruped && !authored_biped && turn.is_none() {
        o.problem("quadruped", "至少需要提供 quadruped、biped 或 turn 之一");
    }

    let quadruped = match quadruped_opt {
        Some(q) => q,
        None => match &biped_opt {
            Some(b) => derive_quadruped_from_biped(b),
            None => Vec::new(),
        },
    };
    let biped = match biped_opt {
        Some(b) => b,
        None => derive_biped_from_quadruped(&quadruped),
    };
    let picture = match picture_opt {
        Some(p) => p,
        None => derive_picture(&quadruped, &biped),
    };

    let quadruped_mask = compute_signal_mask(&quadruped, &signals);
    let biped_mask = compute_signal_mask(&biped, &signals);
    let picture_mask = compute_signal_mask(&picture, &signals);

    MoveData {
        id,
        name,
        name_en,
        group,
        duration,
        weight,
        after_fall,
        preview_at,
        turn,
        picture_spin_center,
        signals,
        quadruped,
        quadruped_mask,
        biped,
        biped_mask,
        picture,
        picture_mask,
        authored_quadruped,
        authored_biped,
        authored_picture,
    }
}

fn parse_curve(o: &Obj, duration: f32, allow_envelope: bool) -> (Curve, Option<String>) {
    let kind = o.choice("type", &[("keys", 0u8), ("arc", 1u8), ("wave", 2u8)]);
    match kind {
        0 => {
            let repeat = o.maybe_num("repeat", 0.05, duration);
            let fade_in = o.num_or("fade_in", 0.0, duration, 0.0);
            let fade_out = o.num_or("fade_out", 0.0, duration, 0.0);
            let limit = repeat.unwrap_or(duration);
            let points = o.list("points", |pt| {
                let t = pt.num("t", 0.0, limit + 1e-4);
                let v = pt.num("v", -200.0, 200.0);
                let ease = pt.choice_or("ease", &[("linear", Ease::Linear), ("smooth", Ease::Smooth), ("hold", Ease::Hold)]);
                Keyframe { t, v, ease }
            });
            if points.len() < 2 {
                o.problem("points", "至少需要 2 个关键帧");
            } else if points.len() > MAX_KEYFRAMES {
                o.problem("points", format!("最多 {MAX_KEYFRAMES} 个关键帧，实际有 {}", points.len()));
            }
            for i in 1..points.len() {
                if points[i].t <= points[i - 1].t {
                    o.problem(
                        &format!("points[{i}].t"),
                        format!("时间必须严格递增，{} 不大于前一点 {}", points[i].t, points[i - 1].t),
                    );
                }
            }
            (Curve::Keys { points, repeat, fade_in, fade_out }, None)
        }
        1 => {
            let repeat = o.maybe_num("repeat", 0.05, duration);
            let limit = repeat.unwrap_or(duration);
            let start = o.num("start", 0.0, limit);
            let length = o.num("length", 0.02, limit);
            if start + length > limit + 1e-4 {
                o.problem("length", format!("start + length ({}) 超过周期上限 {}", start + length, limit));
            }
            let amp = o.num("amp", -200.0, 200.0);
            let fade_in = o.num_or("fade_in", 0.0, duration, 0.0);
            let fade_out = o.num_or("fade_out", 0.0, duration, 0.0);
            (Curve::Arc { start, length, amp, repeat, fade_in, fade_out }, None)
        }
        _ => {
            let shape = o.choice("shape", &[("sin", WaveShape::Sin), ("cos", WaveShape::Cos), ("beat", WaveShape::Beat)]);
            let period = o.num("period", 0.05, duration * 4.0);
            let phase = o.num_or("phase", -duration, duration, 0.0);
            let amp = o.num("amp", -200.0, 200.0);
            let power = o.num_or("power", 0.25, 4.0, 1.0);
            let start = o.num_or("start", 0.0, duration, 0.0);
            let end = o.num_or("end", 0.0, duration, duration);
            if end <= start {
                o.problem("end", format!("必须大于 start（{start}），实际是 {end}"));
            }
            let fade_in = o.num_or("fade_in", 0.0, duration, 0.0);
            let fade_out = o.num_or("fade_out", 0.0, duration, 0.0);
            let envelope = if allow_envelope { o.maybe_text("envelope") } else { None };
            (Curve::Wave { shape, period, phase, amp, power, start, end, fade_in, fade_out }, envelope)
        }
    }
}

fn resolve_signals(o: &Obj, raw: Vec<RawSignal>) -> (Vec<Signal>, HashMap<String, u8>) {
    let mut resolved: Vec<Signal> = Vec::with_capacity(raw.len());
    let mut index: HashMap<String, u8> = HashMap::with_capacity(raw.len());
    let mut remaining: Vec<RawSignal> = raw;
    let known: HashMap<String, ()> = remaining.iter().map(|s| (s.name.clone(), ())).collect();

    for s in &remaining {
        if let Some(env) = &s.envelope {
            if env == &s.name {
                o.problem(&format!("signals.{}.envelope", s.name), "不能引用自身");
            } else if !known.contains_key(env) {
                o.problem(&format!("signals.{}.envelope", s.name), format!("引用了不存在的信号 \"{env}\""));
            }
        }
    }

    loop {
        let mut progressed = false;
        let mut next_remaining = Vec::new();
        for s in remaining {
            let ready = match &s.envelope {
                None => true,
                Some(env) => index.contains_key(env),
            };
            if ready {
                let env_idx = s.envelope.as_deref().and_then(|e| index.get(e).copied());
                let pos = resolved.len() as u8;
                index.insert(s.name, pos);
                resolved.push(Signal { curve: s.curve, envelope: env_idx });
                progressed = true;
            } else {
                next_remaining.push(s);
            }
        }
        remaining = next_remaining;
        if remaining.is_empty() {
            break;
        }
        if !progressed {
            for s in remaining {
                if s.envelope.as_deref().is_some_and(|e| known.contains_key(e) && e != s.name) {
                    o.problem(&format!("signals.{}.envelope", s.name), "信号包络存在循环引用");
                }
            }
            break;
        }
    }
    (resolved, index)
}

fn parse_track<T: Copy>(
    o: &Obj,
    targets: &[(&str, T)],
    duration: f32,
    sig_index: &HashMap<String, u8>,
    total_curves: &mut usize,
) -> Track<T> {
    let target = o.choice("target", targets);
    let op = o.choice_or("op", &[("add", TrackOp::Add), ("mix", TrackOp::Mix)]);
    let to = o.num_or("to", -200.0, 200.0, 0.0);
    let scale = o.num_or("scale", -100.0, 100.0, 1.0);
    let rectify = o.choice_or(
        "rectify",
        &[("none", Rectify::None), ("pos", Rectify::Pos), ("neg", Rectify::Neg), ("abs", Rectify::Abs)],
    );
    let side = o.flag("side");
    let sig_name = o.maybe_text("signal");
    let inline = o.maybe_group("curve", |g| {
        *total_curves += 1;
        let (curve, env) = parse_curve(g, duration, false);
        if env.is_some() {
            g.problem("envelope", "内联曲线不支持 envelope，请定义在 signals 中");
        }
        curve
    });
    let source = match (sig_name, inline) {
        (Some(name), None) => match sig_index.get(&name) {
            Some(&idx) => Source::Signal(idx),
            None => {
                o.problem("signal", format!("引用了不存在的信号 \"{name}\""));
                Source::Signal(0)
            }
        },
        (None, Some(curve)) => Source::Inline(curve),
        (Some(_), Some(_)) => {
            o.problem("curve", "不能同时填写 signal 和 curve");
            Source::Signal(0)
        }
        (None, None) => {
            o.problem("signal", "必须提供 signal 或 curve 之一");
            Source::Signal(0)
        }
    };
    Track { target, op, to, scale, rectify, side, source }
}

fn compute_signal_mask<T>(tracks: &[Track<T>], signals: &[Signal]) -> u16 {
    let mut mask = 0u16;
    for tr in tracks {
        if let Source::Signal(idx) = tr.source {
            let mut cur = Some(idx);
            while let Some(i) = cur {
                if (i as usize) >= signals.len() {
                    break;
                }
                mask |= 1u16 << i;
                cur = signals[i as usize].envelope;
            }
        }
    }
    mask
}

/// 仅提供四足曲线时，将通用身体/头/起伏/步态轨道安全映射到两足骨骼，避免两足角色静止不动。
fn derive_biped_from_quadruped(quad: &[Track<QuadTarget>]) -> Vec<Track<BipedTarget>> {
    let mut out = Vec::new();
    let mut push = |target: BipedTarget, tr: &Track<QuadTarget>, mul: f32| {
        if out.len() < MAX_TRACKS_PER_RIG {
            out.push(Track {
                target,
                op: TrackOp::Add,
                to: 0.0,
                scale: tr.scale * mul,
                rectify: tr.rectify,
                side: tr.side,
                source: tr.source.clone(),
            });
        }
    };
    for tr in quad {
        if tr.op != TrackOp::Add {
            continue;
        }
        match tr.target {
            QuadTarget::BodyX => push(BipedTarget::BodyX, tr, 0.72),
            QuadTarget::HipY => {
                push(BipedTarget::PelvisY, tr, 0.45);
                push(BipedTarget::BodyRoll, tr, 0.016);
            }
            QuadTarget::ChestY => push(BipedTarget::ChestY, tr, 0.75),
            QuadTarget::ChestZ => {
                push(BipedTarget::ChestZ, tr, 0.65);
                push(BipedTarget::PelvisZ, tr, 0.55);
            }
            QuadTarget::HeadX => push(BipedTarget::HeadX, tr, 0.8),
            QuadTarget::HeadY => push(BipedTarget::HeadY, tr, 0.8),
            QuadTarget::HeadZ => push(BipedTarget::HeadZ, tr, 0.7),
            QuadTarget::HeadYaw => push(BipedTarget::HeadYaw, tr, 1.0),
            QuadTarget::HeadPitch => push(BipedTarget::HeadPitch, tr, 0.82),
            QuadTarget::HeadRoll => push(BipedTarget::HeadRoll, tr, 0.9),
            QuadTarget::TailSide => push(BipedTarget::TailWag, tr, 0.85),
            QuadTarget::RollX => push(BipedTarget::RollX, tr, 0.8),
            QuadTarget::Lift => push(BipedTarget::Lift, tr, 0.9),
            QuadTarget::Squash => push(BipedTarget::Squash, tr, 0.85),
            QuadTarget::EyeOpen => push(BipedTarget::EyeOpen, tr, 1.0),
            QuadTarget::Mouth => push(BipedTarget::Mouth, tr, 0.92),
            QuadTarget::FlZ => push(BipedTarget::FootLZ, tr, 0.9),
            QuadTarget::FrZ => push(BipedTarget::FootRZ, tr, 0.9),
            _ => {}
        }
    }
    out
}

/// 仅提供两足曲线时，将通用身体/头/起伏/步态轨道安全映射到四足骨骼。
fn derive_quadruped_from_biped(biped: &[Track<BipedTarget>]) -> Vec<Track<QuadTarget>> {
    let mut out = Vec::new();
    let mut push = |target: QuadTarget, tr: &Track<BipedTarget>, mul: f32| {
        if out.len() < MAX_TRACKS_PER_RIG {
            out.push(Track {
                target,
                op: TrackOp::Add,
                to: 0.0,
                scale: tr.scale * mul,
                rectify: tr.rectify,
                side: tr.side,
                source: tr.source.clone(),
            });
        }
    };
    for tr in biped {
        if tr.op != TrackOp::Add {
            continue;
        }
        match tr.target {
            BipedTarget::BodyX => push(QuadTarget::BodyX, tr, 1.0),
            BipedTarget::PelvisY => push(QuadTarget::HipY, tr, 1.5),
            BipedTarget::PelvisZ => push(QuadTarget::HipZ, tr, 1.0),
            BipedTarget::ChestY => push(QuadTarget::ChestY, tr, 1.1),
            BipedTarget::ChestZ => push(QuadTarget::ChestZ, tr, 1.0),
            BipedTarget::HeadX => push(QuadTarget::HeadX, tr, 1.0),
            BipedTarget::HeadY => push(QuadTarget::HeadY, tr, 1.0),
            BipedTarget::HeadZ => push(QuadTarget::HeadZ, tr, 1.0),
            BipedTarget::HeadYaw => push(QuadTarget::HeadYaw, tr, 1.0),
            BipedTarget::HeadPitch => push(QuadTarget::HeadPitch, tr, 1.0),
            BipedTarget::HeadRoll => push(QuadTarget::HeadRoll, tr, 1.0),
            BipedTarget::BodyRoll => push(QuadTarget::HipY, tr, 30.0),
            BipedTarget::TailWag => push(QuadTarget::TailSide, tr, 1.0),
            BipedTarget::RollX => push(QuadTarget::RollX, tr, 1.0),
            BipedTarget::Lift => push(QuadTarget::Lift, tr, 1.0),
            BipedTarget::Squash => push(QuadTarget::Squash, tr, 1.0),
            BipedTarget::EyeOpen => push(QuadTarget::EyeOpen, tr, 1.0),
            BipedTarget::Mouth => push(QuadTarget::Mouth, tr, 1.0),
            BipedTarget::FootLZ => {
                push(QuadTarget::FlZ, tr, 1.0);
                push(QuadTarget::HrZ, tr, 1.0);
            }
            BipedTarget::FootRZ => {
                push(QuadTarget::FrZ, tr, 1.0);
                push(QuadTarget::HlZ, tr, 1.0);
            }
            _ => {}
        }
    }
    out
}

/// 省略 `picture` 时，从骨骼曲线派生轻量的贴纸位移动画。
fn derive_picture(quad: &[Track<QuadTarget>], biped: &[Track<BipedTarget>]) -> Vec<Track<PictureTarget>> {
    let mut out = Vec::new();
    let mut push_from = |target: PictureTarget, scale: f32, rectify: Rectify, side: bool, source: Source| {
        if out.len() < MAX_TRACKS_PER_RIG {
            out.push(Track { target, op: TrackOp::Add, to: 0.0, scale, rectify, side, source });
        }
    };
    if !quad.is_empty() {
        for tr in quad {
            if tr.op != TrackOp::Add {
                continue;
            }
            match tr.target {
                QuadTarget::BodyX => push_from(PictureTarget::X, tr.scale, tr.rectify, true, tr.source.clone()),
                QuadTarget::Lift => push_from(PictureTarget::Y, tr.scale, tr.rectify, false, tr.source.clone()),
                QuadTarget::Squash => push_from(PictureTarget::Squash, -tr.scale, tr.rectify, false, tr.source.clone()),
                QuadTarget::HeadRoll => push_from(PictureTarget::Rotation, tr.scale * 1.2, tr.rectify, false, tr.source.clone()),
                _ => {}
            }
        }
    } else {
        for tr in biped {
            if tr.op != TrackOp::Add {
                continue;
            }
            match tr.target {
                BipedTarget::BodyX => push_from(PictureTarget::X, tr.scale, tr.rectify, true, tr.source.clone()),
                BipedTarget::Lift => push_from(PictureTarget::Y, tr.scale, tr.rectify, false, tr.source.clone()),
                BipedTarget::Squash => push_from(PictureTarget::Squash, -tr.scale, tr.rectify, false, tr.source.clone()),
                BipedTarget::HeadRoll => push_from(PictureTarget::Rotation, tr.scale * 1.2, tr.rectify, false, tr.source.clone()),
                _ => {}
            }
        }
    }
    out
}

/// 采样验证动作曲线在物理安全范围内：无 NaN/Inf、无穿地、无越界画布、无起始/转身硬切。
fn validate_move(file: &str, data: &MoveData) -> Result<(), LoadError> {
    let mut problems = Vec::new();
    let mv = IdleMove(Arc::new(data.clone()));
    let dur = data.duration;

    // 1. 转身曲线安全检查：起始必须为 0，最大角速度受限
    if let Some(turn) = &data.turn {
        let t0 = turn.eval(0.0, dur);
        if !t0.is_finite() || t0.abs() > 1e-3 {
            problems.push(format!("turn 在 t=0 处应为 0，实际是 {t0}"));
        }
        let samples = 64usize;
        let dt = dur / samples as f32;
        let mut prev = t0;
        let mut max_rate = 0.0f32;
        for i in 1..=samples {
            let cur = turn.eval(i as f32 * dt, dur);
            if !cur.is_finite() {
                problems.push("turn 曲线产生非有限数值".into());
                break;
            }
            max_rate = max_rate.max((cur - prev).abs() / dt);
            prev = cur;
        }
        if max_rate > 14.0 {
            problems.push(format!("turn 最大角速度 {max_rate:.2} rad/s 超过上限 14.0"));
        }
    }

    // 2. 采样四足、两足、图片三套姿态，验证无非有限值、穿地、越界或过激形变
    let rest_q = Pose {
        hip: v3(-17.0, 0.0, 33.0),
        chest: v3(11.0, 0.0, 34.0),
        head: v3(23.0, 0.0, 58.0),
        fl: v3(13.0, 7.0, 5.0),
        fr: v3(13.0, -7.0, 5.0),
        hl: v3(-20.0, 7.5, 5.0),
        hr: v3(-20.0, -7.5, 5.0),
        tail_base: v3(-11.0, 0.0, 7.0),
        head_pitch: 0.24,
        tail_up: 0.98,
        tail_curl: 0.135,
        hip_r: 14.5,
        chest_r: 13.5,
        eye_open: 1.0,
        tail_wave: 0.1,
        ..Pose::default()
    };
    let rest_b = BipedPose {
        pelvis: v3(-6.0, 0.0, 27.5),
        chest: v3(4.5, 0.0, 36.5),
        head: v3(7.0, 0.0, 62.0),
        wing_l_mid: v3(-5.0, 23.2, 31.5),
        wing_l_tip: v3(-16.5, 18.8, 28.0),
        wing_r_mid: v3(-5.0, -23.2, 31.5),
        wing_r_tip: v3(-16.5, -18.8, 28.0),
        foot_l: v3(2.5, 10.2, 3.6),
        foot_r: v3(2.5, -10.2, 3.6),
        head_pitch: 0.06,
        pelvis_r: 22.8,
        chest_r: 18.2,
        neck_r: 11.4,
        eye_open: 1.0,
        paw_lead: 0.5,
        ..BipedPose::default()
    };
    let rest_p = PictureFrame {
        at: [crate::ORIGIN.0, crate::ORIGIN.1],
        rotation: 0.0,
        scale: [1.0, 1.0],
        side: 78.0,
        foot: 0.08,
        shadow: [94.0, 50.0, 60.0, 16.0],
        shadow_alpha: 33.0 / 255.0,
    };

    let mut q_err = None::<String>;
    let mut b_err = None::<String>;
    let mut p_err = None::<String>;
    let steps = 40usize;
    for side in [1.0f32, -1.0f32] {
        for i in 0..=steps {
            let t = if i == steps { (dur - 1e-4).max(0.0) } else { dur * i as f32 / steps as f32 };
            if q_err.is_none() {
                let mut q = rest_q;
                mv.pose(t, side, &mut q);
                let floats: &[f32] = bytemuck::cast_slice(std::slice::from_ref(&q));
                if floats.iter().any(|x| !x.is_finite()) {
                    q_err = Some(format!("quadruped 在 t={t:.2}s 出现非有限数值"));
                } else if q.lift < -2.0 || q.lift > 45.0 {
                    q_err = Some(format!("quadruped lift={:.2} 超出安全范围 [-2, 45]", q.lift));
                } else if q.squash.abs() > 0.45 {
                    q_err = Some(format!("quadruped squash={:.2} 超出安全范围 [-0.45, 0.45]", q.squash));
                } else if [q.fl, q.fr, q.hl, q.hr].iter().any(|f| f.z + q.lift < 1.0) {
                    q_err = Some(format!("quadruped 在 t={t:.2}s 脚底低于地面（穿地）"));
                } else if [q.hip, q.chest, q.head, q.fl, q.fr, q.hl, q.hr]
                    .iter()
                    .any(|j| j.x.abs() > 82.0 || j.y.abs() > 62.0 || j.z < -20.0 || j.z > 125.0)
                {
                    q_err = Some(format!("quadruped 在 t={t:.2}s 关节超出安全画布范围"));
                }
            }
            if b_err.is_none() {
                let mut b = rest_b;
                mv.biped_pose(t, side, &mut b);
                let floats: &[f32] = bytemuck::cast_slice(std::slice::from_ref(&b));
                if floats.iter().any(|x| !x.is_finite()) {
                    b_err = Some(format!("biped 在 t={t:.2}s 出现非有限数值"));
                } else if b.lift < -2.0 || b.lift > 45.0 {
                    b_err = Some(format!("biped lift={:.2} 超出安全范围 [-2, 45]", b.lift));
                } else if b.squash.abs() > 0.45 {
                    b_err = Some(format!("biped squash={:.2} 超出安全范围 [-0.45, 0.45]", b.squash));
                } else if [b.foot_l, b.foot_r].iter().any(|f| f.z + b.lift < 0.5) {
                    b_err = Some(format!("biped 在 t={t:.2}s 脚底低于地面（穿地）"));
                } else if [
                    b.pelvis,
                    b.chest,
                    b.head,
                    b.wing_l_mid,
                    b.wing_l_tip,
                    b.wing_r_mid,
                    b.wing_r_tip,
                    b.foot_l,
                    b.foot_r,
                ]
                .iter()
                .any(|j| j.x.abs() > 82.0 || j.y.abs() > 68.0 || j.z < -15.0 || j.z > 125.0)
                {
                    b_err = Some(format!("biped 在 t={t:.2}s 关节超出安全画布范围"));
                }
            }
            if p_err.is_none() {
                let mut pf = rest_p;
                mv.picture(t, side, &mut pf);
                if !pf.at[0].is_finite()
                    || !pf.at[1].is_finite()
                    || !pf.rotation.is_finite()
                    || !pf.scale[0].is_finite()
                    || !pf.scale[1].is_finite()
                {
                    p_err = Some(format!("picture 在 t={t:.2}s 出现非有限数值"));
                } else if !(0.45..=1.70).contains(&pf.scale[0]) || !(0.45..=1.70).contains(&pf.scale[1]) {
                    p_err = Some(format!("picture 缩放 [{:.2}, {:.2}] 超出安全范围 [0.45, 1.70]", pf.scale[0], pf.scale[1]));
                } else if !(45.0..=195.0).contains(&pf.at[0]) || !(40.0..=145.0).contains(&pf.at[1]) {
                    p_err = Some(format!("picture 位置 [{:.1}, {:.1}] 超出安全画布范围", pf.at[0], pf.at[1]));
                }
            }
        }
    }
    if let Some(e) = q_err {
        problems.push(e);
    }
    if let Some(e) = b_err {
        problems.push(e);
    }
    if let Some(e) = p_err {
        problems.push(e);
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(LoadError { file: file.into(), problems })
    }
}
