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
}

impl QuadrupedSpec {
    /// 列出这个角色改了看得出变化的颜色部位。
    pub fn color_slots(&self) -> Vec<ColorSlot> {
        let mut slots = Vec::with_capacity(5);
        slots.push(ColorSlot { key: "fur", label: "主毛色", default: self.coat.fur });
        if self.coat.pattern != Pattern::Solid {
            let label = match self.coat.pattern {
                Pattern::Tuxedo | Pattern::Urajiro | Pattern::Husky | Pattern::Feather => "浅色毛",
                Pattern::Tabby | Pattern::Patches | Pattern::Points | Pattern::Spots | Pattern::Mask => "花纹",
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
        if let Some(inner) = self.ears.inner {
            let whole_ear = self.ears.both_marked && matches!(self.coat.pattern, Pattern::Mask | Pattern::Feather);
            let label = if whole_ear { "耳朵" } else { "耳内" };
            slots.push(ColorSlot { key: "inner", label, default: inner });
        }
        if let Some(nose) = &self.nose {
            slots.push(ColorSlot { key: "nose", label: "鼻子", default: nose.color });
        }
        slots
    }
}
