//! 换装：服装（[`Garment`]）、衣柜（[`Wardrobe`]）和穿法（[`Outfit`]）。
//!
//! 部位的名字不涉及任何骨骼。每种角色自己决定各部位在身上的位置，四足角色见 `quadruped/dress.rs`。

use crate::{
    quadruped::Rgb,
    reader::{self, LoadError, Obj},
    Rng,
};
use serde_json::{json, Map, Value};
use std::{path::Path, sync::OnceLock};

mod files {
    include!(concat!(env!("OUT_DIR"), "/outfits.rs"));
}

mod set_files {
    include!(concat!(env!("OUT_DIR"), "/sets.rs"));
}

/// 穿在哪里。每个部位最多一件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Head,
    Eyes,
    Ears,
    Neck,
    Body,
    Back,
    Feet,
}

impl Slot {
    pub const ALL: [Slot; 7] =
        [Slot::Head, Slot::Eyes, Slot::Ears, Slot::Neck, Slot::Body, Slot::Back, Slot::Feet];

    /// 数据文件里的名字。
    pub const fn key(self) -> &'static str {
        match self {
            Slot::Head => "head",
            Slot::Eyes => "eyes",
            Slot::Ears => "ears",
            Slot::Neck => "neck",
            Slot::Body => "body",
            Slot::Back => "back",
            Slot::Feet => "feet",
        }
    }
    /// 一件服装最多占多少个形状。脚部是每只脚的数量。
    pub const fn budget(self) -> usize {
        match self {
            Slot::Head => 15,
            Slot::Eyes => 17,
            Slot::Ears => 12,
            Slot::Neck => 13,
            Slot::Body => 6,
            Slot::Back => 11,
            Slot::Feet => 4,
        }
    }
}

/// 头饰在换装页中的分组，直接由服装数据声明以便新增服装自动归类。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeadGroup {
    /// 日常帽饰、发箍、头巾。
    #[default]
    Hat,
    /// 动物头套。
    Hood,
    /// 主题套装帽盔。
    Theme,
}

/// 穿这件服装前必须先穿的部位，以及未穿该部位时自动补上的默认服装。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requires {
    pub slot: Slot,
    pub default: Option<String>,
}

/// 一件服装，来自一个数据文件。
#[derive(Clone, Debug, PartialEq)]
pub struct Garment {
    pub id: String,
    pub name: String,
    pub slot: Slot,
    /// 头饰分组（仅 `Slot::Head` 使用，缺省为 `HeadGroup::Hat`）。
    pub group: HeadGroup,
    /// 是否盖住角色原有的耳朵和头顶蓬毛（动物头套、头巾、头盔等）。
    pub hides_ears: bool,
    /// 必须搭配穿着的前置部位规则（如围裙必须套在 `body` 衣服外面）。
    pub requires: Option<Requires>,
    /// 默认颜色：主色，以及可能有的辅色。
    pub colors: Vec<Rgb>,
    pub shapes: Vec<Shape>,
}

/// 一套主题搭配，供一键穿齐，与用户“已保存的搭配”共用同一套 `Outfit` 结构。
#[derive(Clone, Debug, PartialEq)]
pub struct OutfitSet {
    pub id: String,
    pub name: String,
    pub outfit: Outfit,
}

impl OutfitSet {
    /// 读取一套主题套装。`file` 只用于错误信息。
    pub fn parse(file: &str, json: &[u8]) -> Result<OutfitSet, LoadError> {
        let value = reader::document(file, json, SCHEMA_VERSION)?;
        reader::read(file, &value, |o| {
            let id = o.id_text("id");
            let name = o.text("name");
            let outfit = o.group("outfit", Outfit::read);
            if outfit.is_empty() {
                o.problem("outfit", "至少包含一件服装");
            }
            OutfitSet { id, name, outfit }
        })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "schema_version": SCHEMA_VERSION,
            "id": self.id,
            "name": self.name,
            "outfit": self.outfit.slots_json(),
        })
    }
}

/// 主题套装库（内置 + 内容包增量）。
#[derive(Clone, Debug, Default)]
pub struct SetLibrary {
    items: Vec<OutfitSet>,
}

impl SetLibrary {
    pub fn builtin() -> &'static SetLibrary {
        static ALL: OnceLock<SetLibrary> = OnceLock::new();
        ALL.get_or_init(|| {
            let mut lib = SetLibrary::default();
            for (file, json) in set_files::FILES {
                let set = OutfitSet::parse(file, json).unwrap_or_else(|e| panic!("{e}"));
                assert!(lib.get(&set.id).is_none(), "重复的内置套装 {}", set.id);
                lib.items.push(set);
            }
            lib
        })
    }

    /// 按 id 合并已验证的内容包套装，保留原来的排列位置。
    pub fn overlay(&mut self, set: OutfitSet, newer: bool) {
        match self.items.iter_mut().find(|old| old.id == set.id) {
            Some(old) if newer => *old = set,
            None => self.items.push(set),
            _ => {}
        }
    }

    pub fn items(&self) -> &[OutfitSet] {
        &self.items
    }

    pub fn get(&self, id: &str) -> Option<&OutfitSet> {
        self.items.iter().find(|s| s.id == id)
    }

    /// 只返回当前衣柜中部件齐全、部位匹配且满足前置依赖的套装；缺衣服的套装不显示。
    pub fn available<'a>(&'a self, wardrobe: &'a Wardrobe) -> Vec<&'a OutfitSet> {
        self.items
            .iter()
            .filter(|set| !set.outfit.is_empty() && set.outfit.dress(wardrobe).1.is_empty())
            .collect()
    }
}

/// 圆环朝哪边。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    /// 平放，像帽檐和项圈。
    Up,
    /// 竖着朝前，像镜框。
    Front,
}

/// 可以直接染色的身体部位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limb {
    Torso,
    Neck,
    UpperArm,
    Forearm,
    Thigh,
    Shin,
}

/// 连续躯干染色的样式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoatMode {
    /// 连续上衣：躯干、肩与臀共用一条前后衣边。
    Tunic,
    /// 女仆围裙：正面胸前围裙片 + 双肩带 + 360° 连续腰带。
    Apron,
}

/// 3D 垂坠面（裙摆或披风）的挂载方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrapeAnchor {
    /// 挂在腰部向下展开的裙摆/围裙半裙。
    Skirt,
    /// 从颈部向下向后展开的披风/斗篷。
    Cloak,
}

/// 服装的一部分。点的三个数是前、左、上；`color` 从 0 数起。
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Capsule {
        from: [f32; 3],
        to: [f32; 3],
        radii: [f32; 2],
        /// 两端左右飘动的幅度。
        sway: [f32; 2],
        /// 与相邻形状融合得多圆滑。
        blend: f32,
        mirror: bool,
        color: usize,
        /// 可选的固定颜色（例如珍珠耳环或金属剑身），不随主/辅色改色。
        fixed_color: Option<Rgb>,
    },
    Ring {
        at: [f32; 3],
        /// 前后（竖着时为上下）和左右的半径。
        size: [f32; 2],
        thickness: f32,
        segments: usize,
        facing: Facing,
        /// 与相邻环段融合的圆滑度，默认 0 保持原有锐利轮廓。
        blend: f32,
        mirror: bool,
        color: usize,
    },
    /// 直接给身体染色，不占形状数量。
    Paint {
        on: Limb,
        /// 从哪里染到哪里，0 是靠近臀部或肩膀的一端，1 是另一端。
        from: f32,
        to: f32,
        /// 辅色条纹的条数，0 为没有。
        stripes: f32,
        color: usize,
    },
    /// 给头部表面整片上色并按前/左/上坐标留出脸部开口，不占形状数量。
    Hood {
        face_center: [f32; 2],
        face_size: [f32; 2],
        min_front: f32,
        trim_width: f32,
        color: usize,
    },
    /// 按连续躯干脊柱坐标上色（躯干、肩、腿共享连续边缘），不占形状数量。
    Coat {
        mode: CoatMode,
        from: f32,
        to: f32,
        up_range: [f32; 2],
        trim_width: f32,
        color: usize,
    },
    /// 解析 3D 垂坠圆台（百褶裙摆、披风或半围裙），不占 pr[] 形状配额。
    Drape {
        anchor: DrapeAnchor,
        top: [f32; 3],
        bot: [f32; 3],
        radii: [f32; 2],
        aspect: f32,
        open: f32,
        pleats: f32,
        scallop: f32,
        trim_width: f32,
        collar_close: f32,
        collar_trim: f32,
        clasp_size: f32,
        sway: f32,
        color: usize,
    },
}

impl Shape {
    /// 要占多少个形状。
    pub fn cost(&self) -> usize {
        match *self {
            Shape::Capsule { mirror, .. } => 1 + mirror as usize,
            Shape::Ring { segments, mirror, .. } => segments * (1 + mirror as usize),
            Shape::Paint { .. } | Shape::Hood { .. } | Shape::Coat { .. } | Shape::Drape { .. } => 0,
        }
    }
}

const SCHEMA_VERSION: u64 = 1;

impl Garment {
    /// 这件服装在单个挂点上占用的图元数量。
    pub fn cost(&self) -> usize {
        self.shapes.iter().map(Shape::cost).sum()
    }

    /// 是否使用了扩展着色器才支持的新形状（头套、连续上衣、垂坠面）。
    pub fn uses_extras(&self) -> bool {
        self.shapes
            .iter()
            .any(|s| matches!(s, Shape::Hood { .. } | Shape::Coat { .. } | Shape::Drape { .. }))
    }

    /// 读取一件服装。`file` 只用于错误信息。
    pub fn parse(file: &str, json: &[u8]) -> Result<Garment, LoadError> {
        let value = reader::document(file, json, SCHEMA_VERSION)?;
        reader::read(file, &value, |o| {
            let slot = o.choice("slot", &Slot::ALL.map(|s| (s.key(), s)));
            let colors = o.colors("colors", 1, 2);
            let count = colors.len();
            let shapes = o.list("shapes", |o| shape(o, slot, count));
            let cost: usize = shapes.iter().map(Shape::cost).sum();
            if cost > slot.budget() {
                o.problem(
                    "shapes",
                    format!(
                        "共占 {cost} 个形状，{} 部位最多 {} 个（圆环按 segments 计，mirror 算两份）",
                        slot.key(),
                        slot.budget()
                    ),
                );
            }
            let mut painted: Vec<Limb> = Vec::new();
            for s in &shapes {
                if let Shape::Paint { on, .. } = s {
                    if painted.contains(on) {
                        o.problem("shapes", "里同一个身体部位只能染一次");
                    }
                    painted.push(*on);
                }
            }
            let group = o.choice_or(
                "group",
                &[("hat", HeadGroup::Hat), ("hood", HeadGroup::Hood), ("theme", HeadGroup::Theme)],
            );
            if group != HeadGroup::Hat && slot != Slot::Head {
                o.problem("group", "只能用于 head 部位");
            }
            let hides_ears = o.flag("hides_ears");
            if hides_ears && slot != Slot::Head {
                o.problem("hides_ears", "只能用于 head 部位");
            }
            let requires = o.maybe_group("requires", |o| {
                let req_slot = o.choice("slot", &Slot::ALL.map(|s| (s.key(), s)));
                if req_slot == slot {
                    o.problem("slot", "不能依赖服装自己的部位");
                }
                Requires { slot: req_slot, default: o.maybe_text("default") }
            });
            Garment { id: o.text("id"), name: o.text("name"), slot, group, hides_ears, requires, colors, shapes }
        })
    }
}

fn shape(o: &Obj, slot: Slot, colors: usize) -> Shape {
    const FAR: f32 = 60.0;
    let color = o.num("color", 1.0, 2.0);
    let color = if color == 1.0 || color == 2.0 { color as usize } else { 0 };
    if color == 0 {
        o.problem("color", "应为 1（主色）或 2（辅色）");
    } else if color > colors.max(1) {
        o.problem("color", "用了辅色，但 colors 里只有一种颜色");
    }
    let color = color.saturating_sub(1);
    match o.choice(
        "type",
        &[("capsule", 0), ("ring", 1), ("paint", 2), ("hood", 3), ("coat", 4), ("drape", 5)],
    ) {
        0 => Shape::Capsule {
            from: o.nums("from", -FAR, FAR),
            to: o.nums("to", -FAR, FAR),
            radii: o.nums("radii", 0.3, 20.0),
            sway: o.nums_or("sway", -10.0, 10.0, [0.0; 2]),
            blend: o.num_or("blend", 0.0, 10.0, 0.0),
            mirror: o.flag("mirror"),
            color,
            fixed_color: o.maybe_color("fixed_color"),
        },
        1 => {
            let segments = o.num_or("segments", 4.0, 12.0, 10.0);
            if segments.fract() != 0.0 {
                o.problem("segments", "应为整数");
            }
            Shape::Ring {
                at: o.nums("at", -FAR, FAR),
                size: o.nums("size", 0.1, 30.0),
                thickness: o.num("thickness", 0.3, 10.0),
                segments: segments as usize,
                facing: o.choice_or("facing", &[("up", Facing::Up), ("front", Facing::Front)]),
                blend: o.num_or("blend", 0.0, 10.0, 0.0),
                mirror: o.flag("mirror"),
                color,
            }
        }
        2 => {
            if !matches!(slot, Slot::Body | Slot::Feet) {
                o.problem("type", "为 paint 时，slot 只能是 body 或 feet");
            }
            let (from, to) = (o.num("from", 0.0, 1.0), o.num("to", 0.0, 1.0));
            if from >= to {
                o.problem("from", "应小于 to");
            }
            let stripes = o.num_or("stripes", 0.0, 12.0, 0.0);
            if stripes > 0.0 && colors < 2 {
                o.problem("stripes", "要用辅色，但 colors 里只有一种颜色");
            }
            let on = o.choice(
                "on",
                &[
                    ("torso", Limb::Torso),
                    ("neck", Limb::Neck),
                    ("upper_arm", Limb::UpperArm),
                    ("forearm", Limb::Forearm),
                    ("thigh", Limb::Thigh),
                    ("shin", Limb::Shin),
                ],
            );
            Shape::Paint { on, from, to, stripes, color }
        }
        3 => {
            if slot != Slot::Head {
                o.problem("type", "为 hood 时，slot 只能是 head");
            }
            let trim_width = o.num_or("trim_width", 0.0, 0.3, 0.0);
            if trim_width > 0.0 && colors < 2 {
                o.problem("trim_width", "要用辅色，但 colors 里只有一种颜色");
            }
            Shape::Hood {
                face_center: o.nums_or("face_center", -1.0, 1.0, [0.0, -0.06]),
                face_size: o.nums_or("face_size", 0.2, 1.2, [0.76, 0.66]),
                min_front: o.num_or("min_front", -0.5, 0.9, 0.2),
                trim_width,
                color,
            }
        }
        4 => {
            if !matches!(slot, Slot::Body | Slot::Back) {
                o.problem("type", "为 coat 时，slot 只能是 body 或 back");
            }
            let mode = o.choice_or("mode", &[("tunic", CoatMode::Tunic), ("apron", CoatMode::Apron)]);
            let from = o.num_or("from", -2.0, 1.6, 0.12);
            let to = o.num_or("to", -0.5, 2.2, 1.32);
            let up_range = o.nums_or("up_range", -3.0, 3.0, [-3.0, 3.0]);
            let trim_width = o.num_or("trim_width", 0.0, 5.0, 0.0);
            if trim_width > 0.0 && colors < 2 {
                o.problem("trim_width", "要用辅色，但 colors 里只有一种颜色");
            }
            Shape::Coat { mode, from, to, up_range, trim_width, color }
        }
        _ => {
            if !matches!(slot, Slot::Body | Slot::Back) {
                o.problem("type", "为 drape 时，slot 只能是 body 或 back");
            }
            let anchor = o.choice_or("anchor", &[("skirt", DrapeAnchor::Skirt), ("cloak", DrapeAnchor::Cloak)]);
            Shape::Drape {
                anchor,
                top: o.nums_or("top", -FAR, FAR, [0.0; 3]),
                bot: o.nums_or("bot", -FAR, FAR, [0.0, 0.0, -16.0]),
                radii: o.nums("radii", 2.0, 36.0),
                aspect: o.num_or("aspect", 0.5, 2.5, 1.0),
                open: o.num_or("open", -1.0, 1.0, 0.0),
                pleats: o.num_or("pleats", 0.0, 24.0, 0.0),
                scallop: o.num_or("scallop", 0.0, 0.25, 0.0),
                trim_width: o.num_or("trim_width", 0.0, 0.5, 0.0),
                collar_close: o.num_or("collar_close", 0.0, 1.0, 0.0),
                collar_trim: o.num_or("collar_trim", 0.0, 0.4, 0.0),
                clasp_size: o.num_or("clasp_size", 0.0, 0.6, 0.0),
                sway: o.num_or("sway", 0.0, 8.0, 0.0),
                color,
            }
        }
    }
}

/// 可以穿的全部服装。
#[derive(Clone, Debug, Default)]
pub struct Wardrobe {
    items: Vec<Garment>,
}

impl Wardrobe {
    /// 内置服装，按文件名排序。
    pub fn builtin() -> &'static Wardrobe {
        static ALL: OnceLock<Wardrobe> = OnceLock::new();
        ALL.get_or_init(|| {
            let mut w = Wardrobe::default();
            for (file, json) in files::FILES {
                let read = Garment::parse(file, json).and_then(|g| w.add(file, g));
                read.unwrap_or_else(|e| panic!("{e}")); // 内置文件由测试保证正确
            }
            w
        })
    }
    /// 加上一个目录里的全部服装文件。坏文件只报告，不影响其他服装。
    pub fn load_dir(&mut self, dir: &Path) -> std::io::Result<Vec<LoadError>> {
        let mut bad = Vec::new();
        for (file, json) in reader::json_files(dir)? {
            if let Err(e) = json.and_then(|b| Garment::parse(&file, &b)).and_then(|g| self.add(&file, g)) {
                bad.push(e);
            }
        }
        Ok(bad)
    }
    fn add(&mut self, file: &str, g: Garment) -> Result<(), LoadError> {
        if self.get(&g.id).is_some() {
            return Err(LoadError::one(file, format!("id \"{}\" 与另一件服装重复", g.id)));
        }
        self.items.push(g);
        Ok(())
    }
    /// 按 id 合并已验证的内容包，保留原来的排列位置。
    pub fn overlay(&mut self, g: Garment, newer: bool) {
        match self.items.iter_mut().find(|old| old.id == g.id) {
            Some(old) if newer => *old = g,
            None => self.items.push(g),
            _ => {}
        }
    }
    pub fn items(&self) -> &[Garment] {
        &self.items
    }
    pub fn get(&self, id: &str) -> Option<&Garment> {
        self.items.iter().find(|g| g.id == id)
    }
    /// 能穿在某个部位的服装。
    pub fn in_slot(&self, slot: Slot) -> impl Iterator<Item = &Garment> {
        self.items.iter().filter(move |g| g.slot == slot)
    }
    /// 某个部位里最复杂的服装占用多少图元。
    pub fn max_slot_cost(&self, slot: Slot) -> usize {
        self.in_slot(slot).map(Garment::cost).max().unwrap_or(0)
    }
}

/// 身上的一件服装。
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    /// 服装的 `id`。
    pub item: String,
    /// 改过的颜色，依次为主色、辅色。没写的用服装自己的颜色。
    pub colors: Vec<Rgb>,
}
impl Worn {
    pub fn new(item: impl Into<String>) -> Self {
        Worn { item: item.into(), colors: Vec::new() }
    }
}

/// 一套搭配：每个部位穿什么。与角色无关，可以换到别的角色身上。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outfit([Option<Worn>; 7]);

impl Outfit {
    pub fn get(&self, slot: Slot) -> Option<&Worn> {
        self.0[slot as usize].as_ref()
    }
    /// 穿上或脱下（`None`）。直接修改部位，不处理前置部位规则。
    pub fn set(&mut self, slot: Slot, worn: Option<Worn>) {
        self.0[slot as usize] = worn;
    }
    /// 按服装的前置部位规则穿上或脱下：
    /// - 穿上需要前置部位的服装时，若前置部位为空且声明了默认搭配，则自动一起穿上；
    /// - 脱下某部位时，依赖它的其他服装会自动一起脱下；换穿同部位另一件服装时保留依赖项。
    pub fn wear_slot(&mut self, slot: Slot, worn: Option<Worn>, wardrobe: &Wardrobe) {
        self.set(slot, worn);
        if let Some(req) = self.get(slot).and_then(|w| wardrobe.get(&w.item)).and_then(|g| g.requires.as_ref()) {
            let has_req =
                self.get(req.slot).and_then(|w| wardrobe.get(&w.item)).is_some_and(|g| g.slot == req.slot);
            if !has_req {
                if let Some(def_id) = req.default.as_deref() {
                    if wardrobe.get(def_id).is_some_and(|g| g.slot == req.slot) {
                        self.set(req.slot, Some(Worn::new(def_id)));
                    }
                }
            }
        }
        self.sanitize(wardrobe);
    }
    /// 清理不满足前置部位规则的服装（例如旧配置或手工数据里单独穿着的围裙）。返回是否有改动。
    pub fn sanitize(&mut self, wardrobe: &Wardrobe) -> bool {
        let mut changed = false;
        for _ in 0..Slot::ALL.len() {
            let mut removed = false;
            for slot in Slot::ALL {
                let Some(w) = self.get(slot) else { continue };
                let Some(g) = wardrobe.get(&w.item).filter(|g| g.slot == slot) else { continue };
                if let Some(req) = &g.requires {
                    let ok =
                        self.get(req.slot).and_then(|rw| wardrobe.get(&rw.item)).is_some_and(|rg| rg.slot == req.slot);
                    if !ok {
                        self.set(slot, None);
                        removed = true;
                        changed = true;
                    }
                }
            }
            if !removed {
                break;
            }
        }
        changed
    }
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(Option::is_none)
    }

    /// 随机搭配。同样的种子和衣柜得到同样的结果；至少会穿一件。
    pub fn random(wardrobe: &Wardrobe, seed: u64) -> Outfit {
        const PALETTE: [u32; 14] = [
            0xD8392F, 0xF08C2E, 0xF2C53D, 0x5FAE57, 0x2F8F83, 0x3E8EDE, 0x2F4B8F, 0x8A5CC2, 0xEE7FA8, 0xF6B8BE,
            0x8A5A3A, 0xFBFAF5, 0x8E99A3, 0x2B2D33,
        ];
        let mut rng = Rng::new(seed);
        let mut pick = |n: usize| (rng.range(0.0, n as f64) as usize).min(n - 1);
        let mut out = Outfit::default();
        let slots = Slot::ALL.map(|s| (s, wardrobe.in_slot(s).collect::<Vec<_>>()));
        let filled: Vec<_> = slots.iter().filter(|s| !s.1.is_empty()).collect();
        if filled.is_empty() {
            return out;
        }
        let always = pick(filled.len());
        let mut ears_hidden = false;
        for (i, (slot, items)) in filled.into_iter().enumerate() {
            if *slot == Slot::Ears && ears_hidden {
                continue;
            }
            let chance = if *slot == Slot::Ears { 2 } else { 7 };
            if pick(10) >= chance && i != always {
                continue;
            }
            let eligible: Vec<_> = items
                .iter()
                .copied()
                .filter(|g| {
                    g.requires.as_ref().is_none_or(|req| {
                        out.get(req.slot).and_then(|w| wardrobe.get(&w.item)).is_some_and(|rg| rg.slot == req.slot)
                    })
                })
                .collect();
            if eligible.is_empty() {
                continue;
            }
            let item = eligible[pick(eligible.len())];
            if item.hides_ears {
                ears_hidden = true;
            }
            // 辅色从剩下的颜色里选，不会与主色相同
            let first = pick(PALETTE.len());
            let second = (first + 1 + pick(PALETTE.len() - 1)) % PALETTE.len();
            let colors = [first, second].iter().take(item.colors.len()).map(|&c| reader::rgb(PALETTE[c])).collect();
            out.set(*slot, Some(Worn { item: item.id.clone(), colors }));
        }
        out.sanitize(wardrobe);
        out
    }

    /// 读取 [`Outfit::to_json`] 写出的内容。`file` 只用于错误信息。
    pub fn parse(file: &str, json: &[u8]) -> Result<Outfit, LoadError> {
        let value = reader::document(file, json, SCHEMA_VERSION)?;
        reader::read(file, &value, Outfit::read)
    }
    pub(crate) fn read(o: &Obj) -> Outfit {
        Outfit(
            Slot::ALL.map(|s| {
                o.maybe_group(s.key(), |o| Worn { item: o.text("item"), colors: o.colors_or_none("colors", 2) })
            }),
        )
    }
    pub(crate) fn slots_json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        for s in Slot::ALL {
            let Some(w) = self.get(s) else { continue };
            let mut v = json!({ "item": w.item });
            if !w.colors.is_empty() {
                v["colors"] = w.colors.iter().map(|c| reader::hex(*c)).collect();
            }
            m.insert(s.key().into(), v);
        }
        m
    }
    pub fn to_json(&self) -> Value {
        let mut m = self.slots_json();
        m.insert("schema_version".into(), SCHEMA_VERSION.into());
        Value::Object(m)
    }

    /// 找出每个部位要穿的服装和颜色。衣柜里没有的、部位不对或缺少前置部位的不穿，并说明原因。
    pub(crate) fn dress<'a>(&self, wardrobe: &'a Wardrobe) -> (Vec<(&'a Garment, [Rgb; 2])>, Vec<String>) {
        let (mut on, mut problems) = (Vec::new(), Vec::new());
        for slot in Slot::ALL {
            let Some(w) = self.get(slot) else { continue };
            match wardrobe.get(&w.item) {
                None => problems.push(format!("没有叫 \"{}\" 的服装", w.item)),
                Some(g) if g.slot != slot => {
                    problems.push(format!("\"{}\" 应穿在 {}，不能穿在 {}", w.item, g.slot.key(), slot.key()))
                }
                Some(g) => {
                    let color = |i: usize| w.colors.get(i).or(g.colors.get(i)).copied();
                    let first = color(0).unwrap_or_default();
                    on.push((g, [first, color(1).unwrap_or(first)]));
                }
            }
        }
        // 校验前置部位依赖（反复收敛，防止多层依赖残余）
        loop {
            let mut removed = Vec::new();
            for (i, (g, _)) in on.iter().enumerate() {
                if let Some(req) = &g.requires {
                    if !on.iter().any(|(other, _)| other.slot == req.slot) {
                        removed.push((i, g.id.clone(), req.slot.key()));
                    }
                }
            }
            if removed.is_empty() {
                break;
            }
            for (i, id, req_key) in removed.into_iter().rev() {
                on.remove(i);
                problems.push(format!("\"{id}\" 需要先穿 {req_key} 部位的服装"));
            }
        }
        (on, problems)
    }
}

/// 内置套装，均由衣柜里的可单穿部件组成。
pub fn builtin_sets() -> &'static [OutfitSet] {
    SetLibrary::builtin().items()
}
