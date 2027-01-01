//! 闲置玩具：玩法轨迹（[`Toy`]）、数据驱动外观与参数（[`ToySpec`]）及玩具库（[`ToyLibrary`]）。
//!
//! 坐标在猫空间（x 向前，y 向左，z 向上），与上游 `windows/Toys.cs`（`f4417f81`）一致。

use crate::{
    math::*,
    reader::{self, LoadError, Obj},
    Rng,
};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

mod files {
    include!(concat!(env!("OUT_DIR"), "/toys.rs"));
}

const SCHEMA_VERSION: u64 = 1;
const MAX_PARTS: usize = 32;
const MAX_PATH_CMDS: usize = 16;
const MAX_COORD: f32 = 40.0;

/// 用户选择的闲置玩具偏好。
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Plaything {
    /// 不玩。
    None,
    /// 每次开玩随机挑一种。
    Any,
    /// 毛线球（默认）。
    #[default]
    Yarn,
    /// 发条老鼠。
    Mouse,
    /// 羽毛。
    Feather,
    /// 毛绒小鱼。
    Fish,
    /// 内容包新增的玩具 ID。
    Custom(String),
}

/// 玩具玩法（决定轨迹与角色互动姿势）：拍打弹跳、追扑按住、空中吊抓、仰面抱踢。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Toy {
    #[default]
    Yarn,
    Mouse,
    Feather,
    Fish,
}

impl Toy {
    pub const ALL: [Toy; 4] = [Toy::Yarn, Toy::Mouse, Toy::Feather, Toy::Fish];

    pub const fn default_id(self) -> &'static str {
        match self {
            Toy::Yarn => "yarn",
            Toy::Mouse => "mouse",
            Toy::Feather => "feather",
            Toy::Fish => "fish",
        }
    }

    pub const fn behavior_key(self) -> &'static str {
        match self {
            Toy::Yarn => "bat",
            Toy::Mouse => "pounce",
            Toy::Feather => "dangle",
            Toy::Fish => "kick",
        }
    }

    /// 玩耍开始第 `t` 秒时玩具在猫空间的位置与朝向。角色姿势使用同一时钟。
    pub fn spot(self, t: f32) -> ToySpot {
        match self {
            Toy::Mouse => {
                let u = t.rem_euclid(5.6);
                let g = 2.0 * PI * smooth(u / 2.8);
                let mut p = v3(48.0 + 7.0 * sin(2.0 * g), 22.0 * sin(g), 5.0);
                let back = u < 2.8 && cos(g) < 0.0;
                let mut turn = 0.0;
                if u > 3.1 && u < 4.6 {
                    p.y = sin(t * 42.0) * 0.7;
                    turn = sin(t * 31.0) * 0.05;
                }
                ToySpot { p, turn, back }
            }
            Toy::Feather => {
                let p = v3(
                    37.0 + 3.0 * sin(t * 2.3),
                    15.0 * sin(t * 1.9),
                    47.0 + 9.0 * sin(t * 3.1),
                );
                let turn = 0.45 * sin(t * 1.9 + 1.2) + 0.12 * sin(t * 9.0);
                ToySpot { p, turn, back: false }
            }
            Toy::Fish => {
                let u = t.rem_euclid(6.4);
                let floor = v3(42.0, 0.0, 6.0);
                let held = v3(-1.0, 0.0, 53.0);
                let (p, turn) = if u < 2.1 {
                    let q = frac(u / 0.7);
                    let hop = 4.0 * q * (1.0 - q);
                    (floor + v3(0.0, 0.0, 13.0 * hop), sin(q * 2.0 * PI) * 0.5)
                } else if u < 5.4 {
                    let k = smooth((u - 2.1) / 0.4);
                    let p = V3::mix(floor, held, k)
                        + v3(0.0, sin(t * 15.0) * 0.8 * k, sin(t * 15.0) * 1.2 * k + 10.0 * sin(k * PI));
                    let turn = k * (0.25 + sin(t * 15.0) * 0.09);
                    (p, turn)
                } else {
                    let k = smooth((u - 5.4) / 0.5);
                    let p = V3::mix(held, floor, k) + v3(0.0, 0.0, 10.0 * sin(k * PI));
                    let turn = (1.0 - k) * 0.25;
                    (p, turn)
                };
                ToySpot { p, turn, back: false }
            }
            Toy::Yarn => {
                let (a, q, high) = bat(t);
                let e = 1.0 - (1.0 - q) * (1.0 - q);
                let p = v3(
                    42.0,
                    a * 12.0 * (1.0 - 2.0 * e),
                    8.5 + (if high { 34.0 } else { 4.0 }) * 4.0 * q * (1.0 - q),
                );
                let turn = -p.y / 8.5;
                ToySpot { p, turn, back: false }
            }
        }
    }

    /// 这一刻角色是否眯起开心的眼睛。
    pub fn happy(self, t: f32) -> bool {
        match self {
            Toy::Mouse => {
                let u = t.rem_euclid(5.6);
                u > 3.2 && u < 4.6
            }
            Toy::Fish => {
                let u = t.rem_euclid(6.4);
                u > 2.6 && u < 5.3
            }
            Toy::Yarn | Toy::Feather => false,
        }
    }
}

impl Plaything {
    pub fn from_id(id: &str) -> Self {
        match id {
            "none" => Plaything::None,
            "any" => Plaything::Any,
            "yarn" => Plaything::Yarn,
            "mouse" => Plaything::Mouse,
            "feather" => Plaything::Feather,
            "fish" => Plaything::Fish,
            other => Plaything::Custom(other.to_owned()),
        }
    }

    pub fn as_id(&self) -> Option<&str> {
        match self {
            Plaything::None | Plaything::Any => None,
            Plaything::Yarn => Some("yarn"),
            Plaything::Mouse => Some("mouse"),
            Plaything::Feather => Some("feather"),
            Plaything::Fish => Some("fish"),
            Plaything::Custom(id) => Some(id.as_str()),
        }
    }

    /// 根据偏好选出本次要玩的内置玩法（仅用于内置 4 种玩具的兼容入口）。
    pub fn pick(&self, rng: &mut Rng) -> Toy {
        match self {
            Plaything::Any => Toy::ALL[(rng.range(0.0, 4.0) as usize).min(3)],
            Plaything::None | Plaything::Yarn | Plaything::Custom(_) => Toy::Yarn,
            Plaything::Mouse => Toy::Mouse,
            Plaything::Feather => Toy::Feather,
            Plaything::Fish => Toy::Fish,
        }
    }
}

impl From<Toy> for Plaything {
    fn from(toy: Toy) -> Self {
        match toy {
            Toy::Yarn => Plaything::Yarn,
            Toy::Mouse => Plaything::Mouse,
            Toy::Feather => Plaything::Feather,
            Toy::Fish => Plaything::Fish,
        }
    }
}

/// 玩具在猫空间的即时姿态。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ToySpot {
    /// 猫空间三维坐标：x 向前，y 向左，z 向上。
    pub p: V3,
    /// 局部旋转弧度。
    pub turn: f32,
    /// 是否水平镜像（发条老鼠折返时为 `true`）。
    pub back: bool,
}

/// 毛线球单次拍打节拍：从哪侧拍（1/-1）、当前进度（0..1）、是否高弹。
pub(crate) fn bat(t: f32) -> (f32, f32, bool) {
    let c = t / 0.75;
    let n = c.floor() as i32;
    let side = if n.rem_euclid(2) == 0 { 1.0 } else { -1.0 };
    let q = frac(c);
    let high = n.rem_euclid(5) == 4;
    (side, q, high)
}

// ============================================================================
// 数据驱动玩具规格（外观矢量 + 参数 + 玩法）
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveKind {
    Sin,
    Cos,
    AbsCos,
}

/// 静态常量或随玩具时钟周期微动的标量（用于发条旋转、尾巴摆动、羽毛微颤等）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToyExpr {
    Const(f32),
    Wave {
        base: f32,
        wave: WaveKind,
        freq: f32,
        amp: f32,
    },
}

impl ToyExpr {
    pub fn eval(self, t: f32) -> f32 {
        match self {
            ToyExpr::Const(v) => v,
            ToyExpr::Wave { base, wave, freq, amp } => {
                let w = match wave {
                    WaveKind::Sin => sin(t * freq),
                    WaveKind::Cos => cos(t * freq),
                    WaveKind::AbsCos => cos(t * freq).abs(),
                };
                base + w * amp
            }
        }
    }
}

/// 玩具配色：固定 RGB 或跟随主题强调色 `"accent"`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToyColor {
    Fixed([u8; 3]),
    Accent,
}

/// 路径段命令。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToyPathCmd {
    Move([ToyExpr; 2]),
    Line([ToyExpr; 2]),
    Quad([ToyExpr; 2], [ToyExpr; 2]),
    Cubic([ToyExpr; 2], [ToyExpr; 2], [ToyExpr; 2]),
    Close,
}

/// 单个玩具部件的几何形状。
#[derive(Clone, Debug, PartialEq)]
pub enum ToyGeometry {
    Oval {
        center: [ToyExpr; 2],
        radii: [ToyExpr; 2],
    },
    OvalRect {
        x: ToyExpr,
        y: ToyExpr,
        w: ToyExpr,
        h: ToyExpr,
    },
    Line {
        from: [ToyExpr; 2],
        to: [ToyExpr; 2],
    },
    Quad {
        a: [ToyExpr; 2],
        b: [ToyExpr; 2],
        c: [ToyExpr; 2],
    },
    Cubic {
        a: [ToyExpr; 2],
        b: [ToyExpr; 2],
        c: [ToyExpr; 2],
        d: [ToyExpr; 2],
    },
    Path(Vec<ToyPathCmd>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToyStroke {
    pub color: ToyColor,
    pub width: f32,
    pub alpha: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToyPart {
    pub id: Option<String>,
    pub geom: ToyGeometry,
    pub halo: bool,
    pub fill: Option<ToyColor>,
    pub outline: bool,
    pub stroke: Option<ToyStroke>,
    pub rotate: Option<ToyExpr>,
    pub clip_to: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToyRope {
    pub color: [u8; 3],
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToyIconView {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

impl Default for ToyIconView {
    fn default() -> Self {
        Self { x: 96.0, y: 72.0, scale: 4.0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToySpecData {
    pub id: String,
    pub name: String,
    pub behavior: Toy,
    pub speed: f32,
    pub scale: f32,
    pub shadow_width: f32,
    pub rope: Option<ToyRope>,
    pub icon: ToyIconView,
    pub parts: Vec<ToyPart>,
}

/// 不可变共享句柄，便于 `State` / `Follower` / `ToyInput` 廉价复制。
#[derive(Clone, Debug, PartialEq)]
pub struct ToySpec(Arc<ToySpecData>);

impl std::ops::Deref for ToySpec {
    type Target = ToySpecData;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Default for ToySpec {
    fn default() -> Self {
        ToyLibrary::builtin().for_behavior(Toy::Yarn).clone()
    }
}

impl ToySpec {
    pub fn id(&self) -> &str {
        &self.0.id
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }

    pub fn spot(&self, t: f32) -> ToySpot {
        self.0.behavior.spot(t * self.0.speed)
    }

    pub fn happy(&self, t: f32) -> bool {
        self.0.behavior.happy(t * self.0.speed)
    }

    pub fn parse(file: &str, json: &[u8]) -> Result<ToySpec, LoadError> {
        let value = reader::document(file, json, SCHEMA_VERSION)?;
        let data = reader::read(file, &value, |o| {
            let id = o.id_text("id");
            if matches!(id.as_str(), "none" | "any") {
                o.problem("id", "不能使用保留名 \"none\" 或 \"any\"");
            }
            let name = o.text("name");
            let behavior = o.choice(
                "behavior",
                &[("bat", Toy::Yarn), ("pounce", Toy::Mouse), ("dangle", Toy::Feather), ("kick", Toy::Fish)],
            );
            let speed = o.num_or("speed", 0.5, 2.0, 1.0);
            let scale = o.num_or("scale", 0.5, 1.8, 1.0);
            let default_shadow = if behavior == Toy::Fish { 26.0 } else { 19.0 };
            let shadow_width = o.num_or("shadow_width", 6.0, 40.0, default_shadow);
            let rope = o.maybe_group("rope", |o| ToyRope {
                color: o.parse_rgb_u8("color"),
                width: o.num_or("width", 0.4, 4.0, 1.3),
            });
            let icon = o
                .maybe_group("icon", |o| ToyIconView {
                    x: o.num_or("x", 24.0, 168.0, 96.0),
                    y: o.num_or("y", 24.0, 120.0, 72.0),
                    scale: o.num_or("scale", 1.5, 8.0, 4.0),
                })
                .unwrap_or_default();
            let mut defined_ids = HashSet::new();
            let parts = o.list("parts", |o| parse_part(o, &mut defined_ids));
            if parts.len() > MAX_PARTS {
                o.problem("parts", format!("最多 {MAX_PARTS} 个图形部件"));
            }
            ToySpecData { id, name, behavior, speed, scale, shadow_width, rope, icon, parts }
        })?;
        Ok(ToySpec(Arc::new(data)))
    }
}

fn parse_expr_val(o: &Obj, key: &str, v: &Value, min: f32, max: f32) -> ToyExpr {
    if let Some(x) = v.as_f64().map(|n| n as f32) {
        if x.is_finite() && (min..=max).contains(&x) {
            return ToyExpr::Const(x);
        }
        o.problem(key, format!("应为 {min} 到 {max} 之间的数字"));
        return ToyExpr::Const(min);
    }
    if v.is_object() {
        let sub = o.sub_obj(key, v);
        let base = sub.num("base", min, max);
        let wave = sub.choice("wave", &[("sin", WaveKind::Sin), ("cos", WaveKind::Cos), ("abs_cos", WaveKind::AbsCos)]);
        let freq = sub.num("freq", 0.0, 60.0);
        let amp = sub.num("amp", -15.0, 15.0);
        sub.finish();
        return ToyExpr::Wave { base, wave, freq, amp };
    }
    o.problem(key, format!("应为数字或波动对象 {{ base, wave, freq, amp }}"));
    ToyExpr::Const(min)
}

fn parse_expr(o: &Obj, key: &str, min: f32, max: f32) -> ToyExpr {
    match o.req_value(key) {
        Some(v) => parse_expr_val(o, key, v, min, max),
        None => ToyExpr::Const(min),
    }
}

fn parse_opt_expr(o: &Obj, key: &str, min: f32, max: f32) -> Option<ToyExpr> {
    o.opt_value(key).map(|v| parse_expr_val(o, key, v, min, max))
}

fn parse_pt(o: &Obj, key: &str, min: f32, max: f32) -> [ToyExpr; 2] {
    match o.req_value(key).and_then(Value::as_array) {
        Some(arr) if arr.len() == 2 => [
            parse_expr_val(o, &format!("{key}[0]"), &arr[0], min, max),
            parse_expr_val(o, &format!("{key}[1]"), &arr[1], min, max),
        ],
        Some(_) => {
            o.problem(key, "应为 2 个坐标 [x, y]");
            [ToyExpr::Const(0.0); 2]
        }
        None => [ToyExpr::Const(0.0); 2],
    }
}

fn parse_toy_color(o: &Obj, key: &str, v: &Value) -> ToyColor {
    if v.as_str() == Some("accent") {
        return ToyColor::Accent;
    }
    ToyColor::Fixed(o.parse_rgb_u8_val(key, v))
}

fn parse_part(o: &Obj, defined_ids: &mut HashSet<String>) -> ToyPart {
    let id = o.maybe_id("id");
    let clip_to = o.maybe_id("clip_to");
    if let Some(ref target) = clip_to {
        if !defined_ids.contains(target) {
            o.problem("clip_to", format!("引用的前置部件 \"{target}\" 不存在"));
        }
    }
    let geom = match o.choice(
        "type",
        &[("oval", 0u8), ("oval_rect", 1), ("line", 2), ("quad", 3), ("cubic", 4), ("path", 5)],
    ) {
        0 => ToyGeometry::Oval {
            center: parse_pt(o, "center", -MAX_COORD, MAX_COORD),
            radii: parse_pt(o, "radii", 0.1, MAX_COORD),
        },
        1 => ToyGeometry::OvalRect {
            x: parse_expr(o, "x", -MAX_COORD, MAX_COORD),
            y: parse_expr(o, "y", -MAX_COORD, MAX_COORD),
            w: parse_expr(o, "w", 0.1, MAX_COORD),
            h: parse_expr(o, "h", 0.1, MAX_COORD),
        },
        2 => ToyGeometry::Line {
            from: parse_pt(o, "from", -MAX_COORD, MAX_COORD),
            to: parse_pt(o, "to", -MAX_COORD, MAX_COORD),
        },
        3 => ToyGeometry::Quad {
            a: parse_pt(o, "a", -MAX_COORD, MAX_COORD),
            b: parse_pt(o, "b", -MAX_COORD, MAX_COORD),
            c: parse_pt(o, "c", -MAX_COORD, MAX_COORD),
        },
        4 => ToyGeometry::Cubic {
            a: parse_pt(o, "a", -MAX_COORD, MAX_COORD),
            b: parse_pt(o, "b", -MAX_COORD, MAX_COORD),
            c: parse_pt(o, "c", -MAX_COORD, MAX_COORD),
            d: parse_pt(o, "d", -MAX_COORD, MAX_COORD),
        },
        _ => {
            let cmds = o.list("commands", |o| match o.choice("op", &[("move", 0u8), ("line", 1), ("quad", 2), ("cubic", 3), ("close", 4)]) {
                0 => ToyPathCmd::Move(parse_pt(o, "to", -MAX_COORD, MAX_COORD)),
                1 => ToyPathCmd::Line(parse_pt(o, "to", -MAX_COORD, MAX_COORD)),
                2 => ToyPathCmd::Quad(
                    parse_pt(o, "c", -MAX_COORD, MAX_COORD),
                    parse_pt(o, "to", -MAX_COORD, MAX_COORD),
                ),
                3 => ToyPathCmd::Cubic(
                    parse_pt(o, "c1", -MAX_COORD, MAX_COORD),
                    parse_pt(o, "c2", -MAX_COORD, MAX_COORD),
                    parse_pt(o, "to", -MAX_COORD, MAX_COORD),
                ),
                _ => ToyPathCmd::Close,
            });
            if cmds.len() > MAX_PATH_CMDS {
                o.problem("commands", format!("最多 {MAX_PATH_CMDS} 条路径指令"));
            }
            ToyGeometry::Path(cmds)
        }
    };
    let halo = o.flag("halo");
    let fill = o.opt_value("fill").map(|v| parse_toy_color(o, "fill", v));
    let outline = o.flag("outline");
    let stroke = o.maybe_group("stroke", |o| {
        let color = match o.req_value("color") {
            Some(v) => parse_toy_color(o, "color", v),
            None => ToyColor::Fixed([0; 3]),
        };
        let width = o.num("width", 0.1, 6.0);
        let alpha = o.num_or("alpha", 0.0, 1.0, 1.0);
        ToyStroke { color, width, alpha }
    });
    let rotate = parse_opt_expr(o, "rotate", -std::f32::consts::TAU, std::f32::consts::TAU);
    if fill.is_none() && stroke.is_none() {
        o.problem("fill", "每个部件至少需要 fill 或 stroke 之一");
    }
    if let Some(ref part_id) = id {
        if !defined_ids.insert(part_id.clone()) {
            o.problem("id", format!("部件 id \"{part_id}\" 重复"));
        }
    }
    ToyPart { id, geom, halo, fill, outline, stroke, rotate, clip_to }
}

/// 玩具库（内置 + 内容包增量）。
#[derive(Clone, Debug, Default)]
pub struct ToyLibrary {
    items: Vec<ToySpec>,
}

impl ToyLibrary {
    pub fn builtin() -> &'static ToyLibrary {
        static ALL: OnceLock<ToyLibrary> = OnceLock::new();
        ALL.get_or_init(|| {
            let mut lib = ToyLibrary::default();
            for (file, json) in files::FILES {
                let spec = ToySpec::parse(file, json).unwrap_or_else(|e| panic!("{e}"));
                assert!(lib.get(spec.id()).is_none(), "重复的内置玩具 {}", spec.id());
                lib.items.push(spec);
            }
            lib
        })
    }

    pub fn overlay(&mut self, spec: ToySpec, newer: bool) {
        match self.items.iter_mut().find(|old| old.id() == spec.id()) {
            Some(old) if newer => *old = spec,
            None => self.items.push(spec),
            _ => {}
        }
    }

    pub fn items(&self) -> &[ToySpec] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&ToySpec> {
        self.items.iter().find(|t| t.id() == id)
    }

    pub fn for_behavior(&self, behavior: Toy) -> &ToySpec {
        self.get(behavior.default_id())
            .or_else(|| self.items.iter().find(|t| t.behavior == behavior))
            .unwrap_or(&self.items[0])
    }

    /// 按用户偏好解析要玩的玩具；`Any` 在全部可用玩具中均匀抽签；已移除的玩具 ID 安全回退到首个玩具。
    pub fn resolve(&self, pref: &Plaything, rng: &mut Rng) -> ToySpec {
        match pref {
            Plaything::Any => {
                let n = self.items.len();
                let idx = (rng.range(0.0, n as f64) as usize).min(n - 1);
                self.items[idx].clone()
            }
            Plaything::None => self.items[0].clone(),
            other => other
                .as_id()
                .and_then(|id| self.get(id))
                .unwrap_or(&self.items[0])
                .clone(),
        }
    }
}
