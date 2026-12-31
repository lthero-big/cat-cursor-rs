/// 颜色，红绿蓝各 0..1。
pub type Rgb = [f32; 3];

/// 四足角色的外观。这里只有尺寸、形状和颜色，没有物种。
#[derive(Clone, Debug, PartialEq)]
pub struct QuadrupedSpec {
    /// 身体胖瘦，1 为标准。
    pub chub: f32,
    /// 头的大小，1 为标准。
    pub head: f32,
    pub coat: Coat,
    pub eyes: EyeSpec,
    pub ears: Ears,
    pub muzzle: Option<Muzzle>,
    pub nose: Option<Nose>,
    pub tail: Tail,
    pub outline: Rgb,
    pub outline_width: f32,
    pub accessory: Option<Accessory>,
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
}

/// 鼻头，尺寸以头的半径为 1。
#[derive(Clone, Debug, PartialEq)]
pub struct Nose {
    pub reach: f32,
    pub drop: f32,
    pub width: f32,
    pub height: f32,
    pub color: Rgb,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tail {
    /// 会摆动的长尾。
    Long { length: f32, fluff: f32 },
    /// 短圆尾。`white` 为白色绒球。
    Puff { size: f32, white: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessoryKind {
    Collar,
    Bow,
    Santa,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Accessory {
    pub kind: AccessoryKind,
    pub color: Rgb,
}
