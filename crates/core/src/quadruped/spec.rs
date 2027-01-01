/// 颜色，红绿蓝各 0..1。
pub type Rgb = [f32; 3];

/// 角色的一个可修改毛色部位，由角色数据本身推导，只列出改了看得出变化的项。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorSlot {
    /// 存档与接口使用的稳定键名（如 `"fur"`、`"fur2"`、`"socks"`、`"muzzle"`、`"inner"`、`"nose"`）。
    pub key: &'static str,
    /// 设置界面展示名称（如 `"主毛色"`、`"花纹"`、`"浅色毛"`、`"脚爪"`、`"口鼻"`、`"耳内"`、`"耳朵"`、`"鼻子"`）。
    pub label: &'static str,
    /// 角色自带的默认颜色。
    pub default: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Footprint {
    Cat,
    Dog,
    Fox,
    Rabbit,
    Bear,
    Hamster,
    Web,
    Dot,
}

/// 四足角色的外观。这里只有尺寸、形状和颜色，没有物种。
#[derive(Clone, Debug, PartialEq)]
pub struct QuadrupedSpec {
    pub footprint: Footprint,
    /// 身体胖瘦，1 为标准。
    pub chub: f32,
    /// 头的大小，1 为标准。
    pub head: f32,
    /// 身长比例，1 为标准。
    pub body_length: f32,
    /// 腿长比例，1 为标准。
    pub leg_length: f32,
    /// 毛发蓬松度，0 为标准平滑，1 为蓬松毛绒（颈部与头部围毛）。
    pub fluff: f32,
    /// 头部横向宽扁度，1 为标准，>1 时头更宽（法斗、萨摩耶等）。
    pub head_width: f32,
    /// 四肢蓬松度，0 为标准，>0 时腿部和脚爪更蓬（泰迪、萨摩耶等）。
    pub leg_fluff: f32,
    /// 头顶圆蓬毛团，0 为无，>0 时在头顶形成蓬松轮廓（泰迪等）。
    pub crown_puff: f32,
    pub coat: Coat,
    pub eyes: EyeSpec,
    pub ears: Ears,
    pub muzzle: Option<Muzzle>,
    pub nose: Option<Nose>,
    pub tail: Tail,
    pub outline: Rgb,
    pub outline_width: f32,
    /// 附着在骨骼上的额外形状（门牙、背鳍、背脊突起、菜叶、头顶嫩叶等），默认空。
    pub extras: Vec<ExtraPart>,
}

/// 单个四足角色 `extras` 允许占用的最大图元总数（`mirror: true` 计 2 段）。
pub const MAX_EXTRA_PRIMS: usize = 20;

/// 额外形状附着的部位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attach {
    Head,
    Neck,
    Body,
    Tail,
}

/// 额外形状的着色方式（无物种区分，供数据文件复用）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ExtraStyle {
    /// 纯色（`Cloth` / `Trim`）。
    #[default]
    Solid,
    /// 通用波浪阔叶形状与着色：下段为宽阔浅色叶帮（`coat.fur2`），上缘与外缘渐变至 `color` 并带起伏叶边与叠层轮廓；`t` 区间 `[t0, t1]` 可微调绿区起点与波浪幅度。
    Leaf,
}

/// 一段附着在角色身上的圆头形状（全部用图元绘制）。
#[derive(Clone, Debug, PartialEq)]
pub struct ExtraPart {
    pub on: Attach,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub radii: [f32; 2],
    pub blend: f32,
    pub mirror: bool,
    /// 为 `None` 时用角色主毛色（或 `as_muzzle` 时跟着口鼻花纹走）。
    pub color: Option<Rgb>,
    /// `true` 用较浅明暗的 `Trim`（门牙、白色叶帮等），`false` 用 `Cloth`（鱼鳍、背脊、菜叶）。
    pub trim: bool,
    /// 戴帽子时自动隐藏（例如头顶嫩叶，避免与帽子穿模）。
    pub hide_with_hat: bool,
    /// 归属口鼻部位（继承花纹与脸部遮挡关系，用于宽扁长吻）。
    pub as_muzzle: bool,
    /// 着色样式，默认 `Solid`。
    pub style: ExtraStyle,
    /// 沿胶囊的参数区间（默认 `[0, 1]`），供多段叶片连续计算叶帮与叶尖。
    pub t_range: [f32; 2],
}

impl ExtraPart {
    pub fn cost(&self) -> usize {
        1 + self.mirror as usize
    }
}

/// 花纹。数值与着色器一致。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Solid = 0,
    Tabby = 1,
    Tuxedo = 2,
    Patches = 3,
    Points = 4,
    Spots = 5,
    /// 浅腹浅颊花纹（柴犬、柯基等）：`blaze` 为真时加额头白道和白领围，否则加柴犬眉点。
    Urajiro = 6,
    /// 脸罩与白领花纹：`blaze` 为假时为哈士奇 M 形额纹面罩，为真时为边牧对称白道与白脖围。
    Husky = 7,
    /// 深色面罩与深色外耳（法斗等）。
    Mask = 8,
    /// 羽状浅色饰毛（金毛、萨摩耶、泰迪等）。
    Feather = 9,
    /// 浅腹反荫（鲨鱼、鳄鱼、海狸等）：背、四肢与尾背为主色，腹、喉、下颌与尾腹为辅色。
    Belly = 10,
    /// 熊猫花纹：白头白身白尾，黑耳、黑斜眼圈、黑四肢与黑肩带。
    Panda = 11,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Coat {
    pub pattern: Pattern,
    pub fur: Rgb,
    /// 花纹的颜色。
    pub fur2: Rgb,
    /// 脚的颜色；没有就跟着花纹走。
    pub socks: Option<Rgb>,
    /// `tuxedo` 花纹在额头上有没有一道白。
    pub blaze: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EyeSpec {
    pub color: Rgb,
    pub pupil: Rgb,
    pub pupil_size: f32,
    pub size: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EarShape {
    /// 猫、狐狸的尖耳。
    Pointed,
    /// 兔子的长耳。
    Long,
    /// 熊的圆耳。
    Round,
    /// 狗的垂耳。
    Floppy,
    /// 宽圆大立耳（法斗、柯基等）。
    Bat,
    /// 半立折耳（边牧等）。
    SemiFlop,
    /// 无外耳（鲨鱼、鳄鱼等）。
    None,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ears {
    pub shape: EarShape,
    pub size: f32,
    /// 耳朵里面的颜色；没有就不画。
    pub inner: Option<Rgb>,
    /// `patches` 花纹染两只耳朵，而不是一只。
    pub both_marked: bool,
}

/// 突出的口鼻，单位是骨骼单位。
#[derive(Clone, Debug, PartialEq)]
pub struct Muzzle {
    pub base_radius: f32,
    /// 从头的中心向前伸多长。
    pub length: f32,
    pub tip_radius: f32,
    /// 尖端比头的中心低多少。
    pub drop: f32,
    /// 与头融合得多圆滑。
    pub blend: f32,
    /// 没有就跟着花纹走。
    pub color: Option<Rgb>,
    /// 嘴两侧下垂的嘴皮，0 为无，>0 为法斗等短吻犬的下垂嘴皮。
    pub jowls: f32,
}

/// 鼻头，尺寸以头的半径为 1。
#[derive(Clone, Debug, PartialEq)]
pub struct Nose {
    pub reach: f32,
    pub drop: f32,
    pub width: f32,
    pub height: f32,
    pub color: Rgb,
    /// 闭嘴时在鼻下画出微笑嘴角。
    pub smile: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tail {
    /// 会摆动的长尾。`curl` > 0 时向前卷在背上；`lift` 调整自然仰角（负值平伸/略下垂）。
    Long { length: f32, fluff: f32, curl: f32, lift: f32 },
    /// 短圆尾。`white` 为白色绒球。
    Puff { size: f32, white: bool },
    /// 宽扁桨形尾（海狸等）：水平展开，带浅纹。
    Paddle { length: f32, width: f32, thickness: f32, color: Rgb },
    /// 竖起尾鳍（鲨鱼等）：水平尾柄末端接上下双叶竖尾鳍。
    Fin { length: f32, fin_size: f32 },
    /// 粗壮低垂尾（鳄鱼等）：无羽状毛饰，粗尾根自然渐细。
    Thick { length: f32, base_radius: f32, tip_radius: f32 },
}

impl QuadrupedSpec {
    /// 列出这个角色改了看得出变化的颜色部位。
    pub fn color_slots(&self) -> Vec<ColorSlot> {
        let mut slots = Vec::with_capacity(5);
        slots.push(ColorSlot { key: "fur", label: "主毛色", default: self.coat.fur });
        if self.coat.pattern != Pattern::Solid {
            let label = match self.coat.pattern {
                Pattern::Tuxedo | Pattern::Urajiro | Pattern::Husky | Pattern::Feather | Pattern::Belly => "浅色毛",
                Pattern::Tabby
                | Pattern::Patches
                | Pattern::Points
                | Pattern::Spots
                | Pattern::Mask
                | Pattern::Panda => "花纹",
                Pattern::Solid => unreachable!(),
            };
            slots.push(ColorSlot { key: "fur2", label, default: self.coat.fur2 });
        }
        if let Some(socks) = self.coat.socks {
            slots.push(ColorSlot { key: "socks", label: "脚爪", default: socks });
        }
        if let Some(color) = self.muzzle.as_ref().and_then(|m| m.color) {
            slots.push(ColorSlot { key: "muzzle", label: "口鼻", default: color });
        }
        if self.ears.shape != EarShape::None {
            if let Some(inner) = self.ears.inner {
                let whole_ear = self.ears.both_marked && matches!(self.coat.pattern, Pattern::Mask | Pattern::Feather);
                let label = if whole_ear { "耳朵" } else { "耳内" };
                slots.push(ColorSlot { key: "inner", label, default: inner });
            }
        }
        if let Some(nose) = &self.nose {
            slots.push(ColorSlot { key: "nose", label: "鼻子", default: nose.color });
        }
        slots
    }
}
