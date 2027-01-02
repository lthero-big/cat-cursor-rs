use crate::{
    biped::*,
    picture::{PictureSpec, Placement},
    quadruped::*,
    reader::{self, hex, number, LoadError, Obj},
    Outfit,
};
use serde_json::{json, Value};
use std::{cell::RefCell, path::Path};

mod files {
    include!(concat!(env!("OUT_DIR"), "/characters.rs"));
}

/// 现在的角色文件版本。
const SCHEMA_VERSION: u64 = 1;

/// 角色分类：用于设置窗口筛选；角色文件省略时，四足归为 [`Category::Other`]，图片归为 [`Category::Custom`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Cat,
    Dog,
    Other,
    Duck,
    Custom,
}

impl Category {
    /// 设置窗口筛选栏的显示顺序。
    pub const ALL: [Self; 5] = [Self::Cat, Self::Dog, Self::Other, Self::Duck, Self::Custom];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Cat => "cat",
            Self::Dog => "dog",
            Self::Other => "other",
            Self::Duck => "duck",
            Self::Custom => "custom",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Cat => "猫",
            Self::Dog => "狗",
            Self::Other => "兔和其他",
            Self::Duck => "鸭",
            Self::Custom => "自定义",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        CATEGORIES.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
    }
}

const CATEGORIES: [(&str, Category); 5] = [
    ("cat", Category::Cat),
    ("dog", Category::Dog),
    ("other", Category::Other),
    ("duck", Category::Duck),
    ("custom", Category::Custom),
];

/// 一个角色：名字、站法和外观。
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub id: String,
    pub name: String,
    /// 角色分类，用于设置窗口筛选。
    pub category: Category,
    /// 说话时气泡里的字。
    pub word: String,
    /// 说话/叫声使用的声音组 ID；省略时该角色叫声不发声。
    pub voice: Option<String>,
    /// 抚摸呼噜使用的声音组 ID；省略时该角色呼噜不发声。
    pub purr: Option<String>,
    /// 爱心、星星等特效的颜色。
    pub accent: Rgb,
    pub anchor: Anchor,
    pub look: Look,
    /// 默认穿戴。
    pub outfit: Outfit,
}

/// 角色怎么对准鼠标。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// 指针在脚前方多远，骨骼单位。四足角色的前爪落在 33 处。
    pub reach: f32,
    /// 整体大小，1 为标准。
    pub scale: f32,
}

/// 角色的类型和这种类型的外观。
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Quadruped(Box<QuadrupedSpec>),
    Biped(Box<BipedSpec>),
    Picture(PictureSpec),
}

impl Character {
    /// 列出这个角色改了看得出变化的颜色部位。图片角色不支持改毛色，返回空列表。
    pub fn color_slots(&self) -> Vec<ColorSlot> {
        match &self.look {
            Look::Quadruped(s) => s.color_slots(),
            Look::Biped(s) => s.color_slots(),
            Look::Picture(_) => Vec::new(),
        }
    }

    /// 读取一个角色。`file` 只用于错误信息；`image` 按文件名取图片，图片角色才会用到。
    pub fn parse(
        file: &str,
        json: &[u8],
        image: impl FnOnce(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Character, LoadError> {
        let map = reader::document(file, json, SCHEMA_VERSION)?;
        // 类型都不对时，其余字段无从检查，只报告这一条
        const KINDS: [(&str, ReadLook); 3] = [("quadruped", quadruped), ("biped", biped), ("picture", picture)];
        if !KINDS.iter().any(|k| map.get("kind").and_then(Value::as_str) == Some(k.0)) {
            let problems = RefCell::new(Vec::new());
            Obj::new(&map, &problems).choice("kind", &KINDS);
            return Err(LoadError::one(file, problems.into_inner().remove(0)));
        }
        let mut image = Some(image);
        reader::read(file, &map, |o| {
            let read = o.choice("kind", &KINDS);
            let look = read(o, &mut |name: &str| match image.take() {
                Some(f) => f(name),
                None => Err("只能用一张图片".into()),
            });
            let default_category = match &look {
                Look::Picture(_) => Category::Custom,
                Look::Quadruped(_) | Look::Biped(_) => Category::Other,
            };
            let category = o.maybe_choice("category", &CATEGORIES).unwrap_or(default_category);
            Character {
                id: o.text("id"),
                name: o.text("name"),
                category,
                word: o.text("word"),
                voice: o.maybe_id("voice"),
                purr: o.maybe_id("purr"),
                accent: o.color("accent"),
                anchor: o
                    .group("anchor", |o| Anchor { reach: o.num("reach", 0.0, 100.0), scale: o.num("scale", 0.2, 3.0) }),
                look,
                outfit: o.maybe_group("outfit", Outfit::read).unwrap_or_default(),
            }
        })
    }

    /// 角色是否使用了扩展着色器才支持的花纹、尾巴纹样或附加部件样式（如 `belly`/`panda`、`paddle` 尾、`leaf` 叶片）。
    pub fn uses_extras(&self) -> bool {
        match &self.look {
            Look::Quadruped(s) => {
                matches!(s.coat.pattern, Pattern::Belly | Pattern::Panda)
                    || matches!(s.tail, Tail::Paddle { .. })
                    || s.extras.iter().any(|e| e.style == ExtraStyle::Leaf)
            }
            Look::Biped(s) => matches!(s.coat.pattern, Pattern::Belly | Pattern::Panda),
            Look::Picture(_) => false,
        }
    }

    /// 裸身时占用的骨骼图元数。图片角色不占骨骼图元。
    pub fn bare_prims(&self) -> usize {
        match &self.look {
            Look::Picture(_) => 0,
            Look::Quadruped(s) => s.bare_prims(),
            Look::Biped(s) => s.bare_prims(),
        }
    }

    /// 穿满指定衣柜里各部位最复杂服装时的图元总数。图片角色不占骨骼图元。
    pub fn max_prims(&self, wardrobe: &crate::Wardrobe) -> usize {
        match &self.look {
            Look::Picture(_) => 0,
            Look::Quadruped(s) => {
                let clothes: usize = crate::Slot::ALL
                    .into_iter()
                    .map(|slot| wardrobe.max_slot_cost(slot) * if slot == crate::Slot::Feet { 4 } else { 1 })
                    .sum();
                s.bare_prims() + clothes
            }
            Look::Biped(s) => {
                let clothes: usize = crate::Slot::ALL
                    .into_iter()
                    .map(|slot| {
                        let mut cost = wardrobe.max_slot_cost(slot);
                        if slot == crate::Slot::Eyes
                            && wardrobe.in_slot(slot).any(|g| {
                                !g.shapes.iter().any(|sh| {
                                    matches!(
                                        sh,
                                        crate::Shape::Ring { .. } | crate::Shape::Capsule { mirror: true, .. }
                                    )
                                })
                            })
                        {
                            // 两足角色的海盗眼罩按头表面生成 12 段（2 眼罩 + 10 连续绕脑后绑带）
                            cost = cost.max(12);
                        }
                        cost * if slot == crate::Slot::Feet { 2 } else { 1 }
                    })
                    .sum();
                s.bare_prims() + clothes
            }
        }
    }

    /// 写成角色文件的内容，能用 [`Character::parse`] 原样读回。图片角色的图片要另外保存。
    pub fn to_json(&self) -> Value {
        let mut v = json!({
            "schema_version": SCHEMA_VERSION,
            "id": self.id,
            "name": self.name,
            "category": self.category.key(),
            "word": self.word,
            "accent": hex(self.accent),
            "anchor": { "reach": number(self.anchor.reach), "scale": number(self.anchor.scale) },
        });
        if let Some(voice) = &self.voice {
            v["voice"] = voice.clone().into();
        }
        if let Some(purr) = &self.purr {
            v["purr"] = purr.clone().into();
        }
        if !self.outfit.is_empty() {
            v["outfit"] = self.outfit.slots_json().into();
        }
        match &self.look {
            Look::Quadruped(s) => quadruped_json(s, &mut v),
            Look::Biped(s) => biped_json(s, &mut v),
            Look::Picture(s) => {
                v["kind"] = "picture".into();
                v["outline"] = json!({ "color": hex(s.outline), "width": number(s.outline_width) });
                v["picture"] = json!({ "file": s.file, "placement": name_of(&PLACEMENTS, s.placement) });
            }
        }
        v
    }
}

const PLACEMENTS: [(&str, Placement); 2] = [("centered", Placement::Centered), ("standing", Placement::Standing)];
const PATTERNS: [(&str, Pattern); 12] = [
    ("solid", Pattern::Solid),
    ("tabby", Pattern::Tabby),
    ("tuxedo", Pattern::Tuxedo),
    ("patches", Pattern::Patches),
    ("points", Pattern::Points),
    ("spots", Pattern::Spots),
    ("urajiro", Pattern::Urajiro),
    ("husky", Pattern::Husky),
    ("mask", Pattern::Mask),
    ("feather", Pattern::Feather),
    ("belly", Pattern::Belly),
    ("panda", Pattern::Panda),
];
const EAR_SHAPES: [(&str, EarShape); 7] = [
    ("pointed", EarShape::Pointed),
    ("long", EarShape::Long),
    ("round", EarShape::Round),
    ("floppy", EarShape::Floppy),
    ("bat", EarShape::Bat),
    ("semi_flop", EarShape::SemiFlop),
    ("none", EarShape::None),
];
const ATTACHES: [(&str, Attach); 4] = [
    ("head", Attach::Head),
    ("neck", Attach::Neck),
    ("body", Attach::Body),
    ("tail", Attach::Tail),
];
const EXTRA_STYLES: [(&str, ExtraStyle); 2] = [("solid", ExtraStyle::Solid), ("leaf", ExtraStyle::Leaf)];
fn name_of<T: PartialEq>(names: &[(&'static str, T)], value: T) -> &'static str {
    names.iter().find(|n| n.1 == value).expect("每个选项都有名字").0
}

fn quadruped_json(s: &QuadrupedSpec, v: &mut Value) {
    v["kind"] = "quadruped".into();
    v["footprint"] = s.footprint.clone().into();
    let mut body = json!({ "chub": number(s.chub), "head": number(s.head) });
    if (s.body_length - 1.0).abs() > 1e-6 {
        body["body_length"] = number(s.body_length);
    }
    if (s.leg_length - 1.0).abs() > 1e-6 {
        body["leg_length"] = number(s.leg_length);
    }
    if s.fluff > 0.0 {
        body["fluff"] = number(s.fluff);
    }
    if (s.head_width - 1.0).abs() > 1e-6 {
        body["head_width"] = number(s.head_width);
    }
    if s.leg_fluff > 0.0 {
        body["leg_fluff"] = number(s.leg_fluff);
    }
    if s.crown_puff > 0.0 {
        body["crown_puff"] = number(s.crown_puff);
    }
    v["body"] = body;
    v["coat"] = json!({
        "pattern": name_of(&PATTERNS, s.coat.pattern),
        "fur": hex(s.coat.fur),
        "fur2": hex(s.coat.fur2),
        "socks": s.coat.socks.map(hex),
        "blaze": s.coat.blaze,
    });
    v["eyes"] = json!({
        "color": hex(s.eyes.color),
        "pupil": hex(s.eyes.pupil),
        "pupil_size": number(s.eyes.pupil_size),
        "size": number(s.eyes.size),
    });
    v["ears"] = json!({
        "shape": name_of(&EAR_SHAPES, s.ears.shape),
        "size": number(s.ears.size),
        "inner": s.ears.inner.map(hex),
        "both_marked": s.ears.both_marked,
    });
    if let Some(m) = &s.muzzle {
        let mut muzzle = json!({
            "base_radius": number(m.base_radius),
            "length": number(m.length),
            "tip_radius": number(m.tip_radius),
            "drop": number(m.drop),
            "blend": number(m.blend),
            "color": m.color.map(hex),
        });
        if m.jowls > 0.0 {
            muzzle["jowls"] = number(m.jowls);
        }
        v["muzzle"] = muzzle;
    }
    if let Some(n) = &s.nose {
        let mut nose = json!({
            "reach": number(n.reach),
            "drop": number(n.drop),
            "width": number(n.width),
            "height": number(n.height),
            "color": hex(n.color),
        });
        if n.smile {
            nose["smile"] = true.into();
        }
        v["nose"] = nose;
    }
    v["tail"] = match s.tail {
        Tail::Long { length, fluff, curl, lift } => {
            let mut tail = json!({ "shape": "long", "length": number(length), "fluff": number(fluff) });
            if curl > 0.0 {
                tail["curl"] = number(curl);
            }
            if lift.abs() > 1e-6 {
                tail["lift"] = number(lift);
            }
            tail
        }
        Tail::Puff { size, white } => json!({ "shape": "puff", "size": number(size), "white": white }),
        Tail::Paddle { length, width, thickness, color } => json!({
            "shape": "paddle",
            "length": number(length),
            "width": number(width),
            "thickness": number(thickness),
            "color": hex(color),
        }),
        Tail::Fin { length, fin_size } => json!({
            "shape": "fin",
            "length": number(length),
            "fin_size": number(fin_size),
        }),
        Tail::Thick { length, base_radius, tip_radius } => json!({
            "shape": "thick",
            "length": number(length),
            "base_radius": number(base_radius),
            "tip_radius": number(tip_radius),
        }),
    };
    v["outline"] = json!({ "color": hex(s.outline), "width": number(s.outline_width) });
    if !s.extras.is_empty() {
        v["extras"] = s
            .extras
            .iter()
            .map(|e| {
                let mut item = json!({
                    "on": name_of(&ATTACHES, e.on),
                    "from": e.from.map(number),
                    "to": e.to.map(number),
                    "radii": e.radii.map(number),
                });
                if e.blend > 0.0 {
                    item["blend"] = number(e.blend);
                }
                if e.mirror {
                    item["mirror"] = true.into();
                }
                if let Some(c) = e.color {
                    item["color"] = hex(c);
                }
                if e.trim {
                    item["trim"] = true.into();
                }
                if e.hide_with_hat {
                    item["hide_with_hat"] = true.into();
                }
                if e.as_muzzle {
                    item["as_muzzle"] = true.into();
                }
                if e.style != ExtraStyle::Solid {
                    item["style"] = name_of(&EXTRA_STYLES, e.style).into();
                }
                if (e.t_range[0] - 0.0).abs() > 1e-6 || (e.t_range[1] - 1.0).abs() > 1e-6 {
                    item["t"] = e.t_range.map(number).into();
                }
                item
            })
            .collect();
    }
}

fn biped_json(s: &BipedSpec, v: &mut Value) {
    v["kind"] = "biped".into();
    v["footprint"] = s.footprint.clone().into();
    let mut body = json!({ "chub": number(s.chub), "head": number(s.head) });
    if (s.belly - 1.0).abs() > 1e-6 {
        body["belly"] = number(s.belly);
    }
    if (s.head_width - 1.0).abs() > 1e-6 {
        body["head_width"] = number(s.head_width);
    }
    if (s.neck_length - 1.0).abs() > 1e-6 {
        body["neck_length"] = number(s.neck_length);
    }
    if (s.leg_slim - 1.0).abs() > 1e-6 {
        body["leg_slim"] = number(s.leg_slim);
    }
    if (s.eye_sep - 0.43).abs() > 1e-6 {
        body["eye_sep"] = number(s.eye_sep);
    }
    v["body"] = body;
    let mut coat = json!({
        "pattern": name_of(&PATTERNS, s.coat.pattern),
        "fur": hex(s.coat.fur),
        "fur2": hex(s.coat.fur2),
        "socks": s.coat.socks.map(hex),
        "blaze": s.coat.blaze,
    });
    if let Some(mark) = s.mark_color {
        coat["mark"] = hex(mark).into();
    }
    v["coat"] = coat;
    let mut eyes = json!({
        "color": hex(s.eyes.color),
        "pupil": hex(s.eyes.pupil),
        "pupil_size": number(s.eyes.pupil_size),
        "size": number(s.eyes.size),
    });
    if s.eyelid > 1e-6 {
        eyes["eyelid"] = number(s.eyelid);
    }
    v["eyes"] = eyes;
    if let Some(e) = &s.ears {
        v["ears"] = json!({
            "shape": name_of(&EAR_SHAPES, e.shape),
            "size": number(e.size),
            "inner": e.inner.map(hex),
            "both_marked": e.both_marked,
        });
    }
    if let Some(b) = &s.bill {
        v["bill"] = json!({
            "width": number(b.width),
            "length": number(b.length),
            "thickness": number(b.thickness),
            "drop": number(b.drop),
            "color": hex(b.color),
            "lower_color": b.lower_color.map(hex),
        });
    }
    if let Some(m) = &s.muzzle {
        let mut muzzle = json!({
            "base_radius": number(m.base_radius),
            "length": number(m.length),
            "tip_radius": number(m.tip_radius),
            "drop": number(m.drop),
            "blend": number(m.blend),
            "color": m.color.map(hex),
        });
        if m.jowls > 0.0 {
            muzzle["jowls"] = number(m.jowls);
        }
        v["muzzle"] = muzzle;
    }
    if let Some(n) = &s.nose {
        let mut nose = json!({
            "reach": number(n.reach),
            "drop": number(n.drop),
            "width": number(n.width),
            "height": number(n.height),
            "color": hex(n.color),
        });
        if n.smile {
            nose["smile"] = true.into();
        }
        v["nose"] = nose;
    }
    v["arms"] = match s.arms {
        ArmStyle::Wing { span, width } => json!({ "shape": "wing", "span": number(span), "width": number(width) }),
        ArmStyle::Arm { length, thickness } => {
            json!({ "shape": "arm", "length": number(length), "thickness": number(thickness) })
        }
    };
    v["feet"] = match s.feet {
        FootStyle::Webbed { width, length } => {
            json!({ "shape": "webbed", "width": number(width), "length": number(length) })
        }
        FootStyle::Paw { length, radius } => {
            json!({ "shape": "paw", "length": number(length), "radius": number(radius) })
        }
    };
    v["tail"] = match s.tail {
        BipedTail::None => json!({ "shape": "none" }),
        BipedTail::Tuft { size, lift } => json!({ "shape": "tuft", "size": number(size), "lift": number(lift) }),
        BipedTail::Puff { size, white } => json!({ "shape": "puff", "size": number(size), "white": white }),
    };
    if s.drowsy {
        v["drowsy"] = true.into();
    }
    v["outline"] = json!({ "color": hex(s.outline), "width": number(s.outline_width) });
}

type ImageSource<'a> = &'a mut dyn FnMut(&str) -> Result<Vec<u8>, String>;
type ReadLook = fn(&Obj, ImageSource) -> Look;

fn quadruped(o: &Obj, _: ImageSource) -> Look {
    let (chub, head, body_length, leg_length, fluff, head_width, leg_fluff, crown_puff) = o.group("body", |o| {
        (
            o.num("chub", 0.5, 2.0),
            o.num("head", 0.5, 2.0),
            o.num_or("body_length", 0.7, 1.4, 1.0),
            o.num_or("leg_length", 0.45, 1.35, 1.0),
            o.num_or("fluff", 0.0, 1.0, 0.0),
            o.num_or("head_width", 1.0, 1.45, 1.0),
            o.num_or("leg_fluff", 0.0, 1.0, 0.0),
            o.num_or("crown_puff", 0.0, 1.0, 0.0),
        )
    });
    let (outline, outline_width) = o.group("outline", |o| (o.color("color"), o.num("width", 0.0, 4.0)));
    Look::Quadruped(Box::new(QuadrupedSpec {
        footprint: o.maybe_id("footprint").unwrap_or_else(|| "cat".into()),
        chub,
        head,
        body_length,
        leg_length,
        fluff,
        head_width,
        leg_fluff,
        crown_puff,
        coat: o.group("coat", |o| Coat {
            pattern: o.choice("pattern", &PATTERNS),
            fur: o.color("fur"),
            fur2: o.color("fur2"),
            socks: o.maybe_color("socks"),
            blaze: o.flag("blaze"),
        }),
        eyes: o.group("eyes", |o| EyeSpec {
            color: o.color("color"),
            pupil: o.color("pupil"),
            pupil_size: o.num("pupil_size", 0.0, 1.0),
            size: o.num("size", 0.3, 2.0),
        }),
        ears: o.group("ears", |o| Ears {
            shape: o.choice("shape", &EAR_SHAPES),
            size: o.num("size", 0.2, 2.0),
            inner: o.maybe_color("inner"),
            both_marked: o.flag("both_marked"),
        }),
        muzzle: o.maybe_group("muzzle", |o| Muzzle {
            base_radius: o.num("base_radius", 1.0, 18.0),
            length: o.num("length", 0.0, 40.0),
            tip_radius: o.num("tip_radius", 0.5, 18.0),
            drop: o.num("drop", -10.0, 20.0),
            blend: o.num("blend", 0.0, 10.0),
            color: o.maybe_color("color"),
            jowls: o.num_or("jowls", 0.0, 1.0, 0.0),
        }),
        nose: o.maybe_group("nose", |o| Nose {
            reach: o.num("reach", 0.5, 2.5),
            drop: o.num("drop", -1.0, 1.0),
            width: o.num("width", 0.01, 0.6),
            height: o.num("height", 0.01, 0.6),
            color: o.color("color"),
            smile: o.flag("smile"),
        }),
        tail: o.group("tail", |o| {
            match o.choice(
                "shape",
                &[("long", 0u8), ("puff", 1), ("paddle", 2), ("fin", 3), ("thick", 4)],
            ) {
                0 => Tail::Long {
                    length: o.num("length", 0.1, 2.0),
                    fluff: o.num("fluff", 0.2, 4.0),
                    curl: o.num_or("curl", 0.0, 1.5, 0.0),
                    lift: o.num_or("lift", -1.2, 1.0, 0.0),
                },
                1 => Tail::Puff { size: o.num("size", 0.1, 3.0), white: o.flag("white") },
                2 => Tail::Paddle {
                    length: o.num("length", 0.4, 2.0),
                    width: o.num("width", 0.4, 2.0),
                    thickness: o.num("thickness", 0.4, 2.0),
                    color: o.color("color"),
                },
                3 => Tail::Fin {
                    length: o.num("length", 0.4, 1.8),
                    fin_size: o.num("fin_size", 0.4, 2.0),
                },
                _ => Tail::Thick {
                    length: o.num("length", 0.4, 2.0),
                    base_radius: o.num("base_radius", 4.0, 16.0),
                    tip_radius: o.num("tip_radius", 1.0, 10.0),
                },
            }
        }),
        outline,
        outline_width,
        extras: {
            let list = o
                .maybe_list("extras", |o| {
                    const FAR: f32 = 60.0;
                    let t_range = o.nums_or("t", 0.0, 1.0, [0.0, 1.0]);
                    if t_range[0] > t_range[1] {
                        o.problem("t", "起点不能大于终点");
                    }
                    ExtraPart {
                        on: o.choice("on", &ATTACHES),
                        from: o.nums("from", -FAR, FAR),
                        to: o.nums("to", -FAR, FAR),
                        radii: o.nums("radii", 0.3, 20.0),
                        blend: o.num_or("blend", 0.0, 10.0, 0.0),
                        mirror: o.flag("mirror"),
                        color: o.maybe_color("color"),
                        trim: o.flag("trim"),
                        hide_with_hat: o.flag("hide_with_hat"),
                        as_muzzle: o.flag("as_muzzle"),
                        style: o.choice_or("style", &EXTRA_STYLES),
                        t_range,
                    }
                })
                .unwrap_or_default();
            let cost: usize = list.iter().map(ExtraPart::cost).sum();
            if cost > MAX_EXTRA_PRIMS {
                o.problem("extras", format!("共占 {cost} 个形状，最多 {MAX_EXTRA_PRIMS} 个（mirror 算两份）"));
            }
            list
        },
    }))
}

fn biped(o: &Obj, _: ImageSource) -> Look {
    let (chub, belly, head, head_width, neck_length, leg_slim, eye_sep) = o.group("body", |o| {
        (
            o.num("chub", 0.5, 2.0),
            o.num_or("belly", 0.6, 1.6, 1.0),
            o.num("head", 0.5, 2.0),
            o.num_or("head_width", 0.7, 1.5, 1.0),
            o.num_or("neck_length", 0.7, 1.6, 1.0),
            o.num_or("leg_slim", 0.45, 1.2, 1.0),
            o.num_or("eye_sep", 0.35, 0.72, 0.43),
        )
    });
    let (outline, outline_width) = o.group("outline", |o| (o.color("color"), o.num("width", 0.0, 4.0)));
    let feet = o.group("feet", |o| {
        if o.choice("shape", &[("webbed", true), ("paw", false)]) {
            FootStyle::Webbed { width: o.num_or("width", 0.5, 1.8, 1.0), length: o.num_or("length", 0.5, 1.8, 1.0) }
        } else {
            FootStyle::Paw {
                length: o.num_or("length", 3.0, 14.0, 6.0),
                radius: o.num_or("radius", 2.0, 10.0, 5.5),
            }
        }
    });
    let footprint = o.maybe_id("footprint").unwrap_or_else(|| "cat".into());
    let (coat, mark_color) = o.group("coat", |o| {
        (
            Coat {
                pattern: o.choice("pattern", &PATTERNS),
                fur: o.color("fur"),
                fur2: o.color("fur2"),
                socks: o.maybe_color("socks"),
                blaze: o.flag("blaze"),
            },
            o.maybe_color("mark"),
        )
    });
    let (eyes, eyelid) = o.group("eyes", |o| {
        (
            EyeSpec {
                color: o.color("color"),
                pupil: o.color("pupil"),
                pupil_size: o.num("pupil_size", 0.0, 1.0),
                size: o.num("size", 0.3, 2.0),
            },
            o.num_or("eyelid", 0.0, 0.85, 0.0),
        )
    });
    let drowsy = o.flag("drowsy");
    Look::Biped(Box::new(BipedSpec {
        footprint,
        chub,
        belly,
        head,
        head_width,
        neck_length,
        leg_slim,
        eye_sep,
        eyelid,
        mark_color,
        drowsy,
        coat,
        eyes,
        ears: o.maybe_group("ears", |o| Ears {
            shape: o.choice("shape", &EAR_SHAPES),
            size: o.num("size", 0.2, 2.0),
            inner: o.maybe_color("inner"),
            both_marked: o.flag("both_marked"),
        }),
        bill: o.maybe_group("bill", |o| Bill {
            width: o.num("width", 1.5, 12.0),
            length: o.num("length", 12.0, 34.0),
            thickness: o.num("thickness", 1.5, 10.0),
            drop: o.num("drop", -4.0, 14.0),
            color: o.color("color"),
            lower_color: o.maybe_color("lower_color"),
        }),
        muzzle: o.maybe_group("muzzle", |o| Muzzle {
            base_radius: o.num("base_radius", 1.0, 18.0),
            length: o.num("length", 0.0, 40.0),
            tip_radius: o.num("tip_radius", 0.5, 18.0),
            drop: o.num("drop", -10.0, 20.0),
            blend: o.num("blend", 0.0, 10.0),
            color: o.maybe_color("color"),
            jowls: o.num_or("jowls", 0.0, 1.0, 0.0),
        }),
        nose: o.maybe_group("nose", |o| Nose {
            reach: o.num("reach", 0.5, 2.5),
            drop: o.num("drop", -1.0, 1.0),
            width: o.num("width", 0.01, 0.6),
            height: o.num("height", 0.01, 0.6),
            color: o.color("color"),
            smile: o.flag("smile"),
        }),
        arms: o.group("arms", |o| {
            if o.choice("shape", &[("wing", true), ("arm", false)]) {
                ArmStyle::Wing { span: o.num_or("span", 0.5, 1.8, 1.0), width: o.num_or("width", 0.5, 1.8, 1.0) }
            } else {
                ArmStyle::Arm {
                    length: o.num_or("length", 0.5, 1.8, 1.0),
                    thickness: o.num_or("thickness", 0.5, 1.8, 1.0),
                }
            }
        }),
        feet,
        tail: o.group("tail", |o| match o.choice("shape", &[("none", 0), ("tuft", 1), ("puff", 2)]) {
            0 => BipedTail::None,
            1 => BipedTail::Tuft { size: o.num_or("size", 0.2, 2.0, 1.0), lift: o.num_or("lift", 0.2, 2.0, 1.0) },
            _ => BipedTail::Puff { size: o.num("size", 0.1, 3.0), white: o.flag("white") },
        }),
        outline,
        outline_width,
    }))
}

fn picture(o: &Obj, image: ImageSource) -> Look {
    let (outline, outline_width) = o.group("outline", |o| (o.color("color"), o.num("width", 0.0, 4.0)));
    let (file, png, placement) = o.group("picture", |o| {
        let file = o.text("file");
        let mut png = Vec::new();
        if file.contains(['/', '\\', ':']) || file.starts_with('.') {
            o.problem("file", "只能写文件名，图片要和角色文件放在一起");
        } else if !file.is_empty() {
            match image(&file) {
                Ok(b) if b.starts_with(b"\x89PNG\r\n\x1a\n") => png = b,
                Ok(_) => o.problem("file", format!("应为 PNG 图片，{file} 不是")),
                Err(e) => o.problem("file", format!("读不到图片 {file}（{e}）")),
            }
        }
        let placement = o.choice("placement", &PLACEMENTS);
        (file, png, placement)
    });
    Look::Picture(PictureSpec { file, png, placement, outline, outline_width })
}

/// 内置角色，按文件名排序。
pub fn builtins() -> Vec<Character> {
    let find = |name: &str| files::FILES.iter().find(|f| f.0 == name).map(|f| f.1.to_vec());
    files::FILES
        .iter()
        .filter(|f| f.0.ends_with(".json"))
        .map(|f| Character::parse(f.0, f.1, |n| find(n).ok_or("没有这个文件".into())))
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{e}")) // 内置文件由测试保证正确
}

/// 读取一个目录里的全部角色文件，按文件名排序。坏文件只报告，不影响其他角色。
pub fn load_dir(dir: &Path) -> std::io::Result<(Vec<Character>, Vec<LoadError>)> {
    let (mut good, mut bad) = (Vec::<Character>::new(), Vec::new());
    for (file, json) in reader::json_files(dir)? {
        let image = |n: &str| std::fs::read(dir.join(n)).map_err(|e| e.to_string());
        match json.and_then(|b| Character::parse(&file, &b, image)) {
            Ok(c) if good.iter().any(|g| g.id == c.id) => {
                bad.push(LoadError::one(&file, format!("id \"{}\" 与另一个角色重复", c.id)))
            }
            Ok(c) => good.push(c),
            Err(e) => bad.push(e),
        }
    }
    Ok((good, bad))
}
