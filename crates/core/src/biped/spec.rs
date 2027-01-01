use crate::quadruped::{Coat, ColorSlot, Ears, EyeSpec, Footprint, Muzzle, Nose, Pattern, Rgb};

/// 两足角色的外观参数。只描述体型、部件与配色，不写死物种，后续企鹅、小鸭、拟人角色均可复用。
#[derive(Clone, Debug, PartialEq)]
pub struct BipedSpec {
    pub footprint: Footprint,
    /// 整体胖瘦，1 为标准。
    pub chub: f32,
    /// 下身（圆肚）相对胸部的饱满倍率，1 为标准。
    pub belly: f32,
    /// 头的大小，1 为标准。
    pub head: f32,
    /// 脸颊宽度倍率，1 为标准。
    pub head_width: f32,
    /// 脖子长度倍率，1 为标准，略大于 1 时拉长颈部留白。
    pub neck_length: f32,
    /// 小腿粗细倍率，1 为标准，小于 1 时收细小腿以突出扇形脚蹼。
    pub leg_slim: f32,
    /// 眼距比例（相对头球半径），0.43 为四足默认，鸭子等鸟类可用约 0.56–0.65。
    pub eye_sep: f32,
    /// 半睁上眼皮遮盖比例（0 为全睁圆眼，约 0.44 为柔和浅盖放空眼皮）。
    pub eyelid: f32,
    /// 羽纹第三色（可选）：用于雏鸭头顶、后背、尾巴与翅尖的柔和棕纹。
    pub mark_color: Option<Rgb>,
    /// 困倦慢半拍动作气质（走着打瞌睡、闲置打哈欠与歪身打盹、点击慢半拍反馈；不影响跟随速度）。
    pub drowsy: bool,
    pub coat: Coat,
    pub eyes: EyeSpec,
    pub ears: Option<Ears>,
    pub bill: Option<Bill>,
    pub muzzle: Option<Muzzle>,
    pub nose: Option<Nose>,
    pub arms: ArmStyle,
    pub feet: FootStyle,
    pub tail: BipedTail,
    pub outline: Rgb,
    pub outline_width: f32,
}

/// 鸟类扁嘴或喙，单位为骨骼单位。
#[derive(Clone, Debug, PartialEq)]
pub struct Bill {
    /// 半宽，决定正面扁嘴宽度。
    pub width: f32,
    /// 从头中心向前伸出的距离。
    pub length: f32,
    /// 扁嘴厚度（胶囊半径）。
    pub thickness: f32,
    /// 嘴相对头中心的下移距离。
    pub drop: f32,
    /// 上嘴（及闭嘴时整体）颜色。
    pub color: Rgb,
    /// 张嘴时下嘴颜色；省略则与上嘴同色。
    pub lower_color: Option<Rgb>,
}

/// 上肢形态：翅膀或手臂。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArmStyle {
    /// 贴身可展开的翅膀（鸭子、企鹅、小鸟等）。
    Wing { span: f32, width: f32 },
    /// 通用两段式手臂（站立小动物、拟人角色等）。
    Arm { length: f32, thickness: f32 },
}

/// 脚部形态：鸭蹼或普通双脚。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FootStyle {
    /// 三趾扇形鸭蹼。
    Webbed { width: f32, length: f32 },
    /// 常规两足脚掌。
    Paw { length: f32, radius: f32 },
}

/// 两足尾巴形态。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BipedTail {
    None,
    /// 微翘的短尾羽（鸭子等）。
    Tuft {
        size: f32,
        lift: f32,
    },
    /// 短圆绒球尾。
    Puff {
        size: f32,
        white: bool,
    },
}

impl BipedSpec {
    /// 列出两足角色改了看得出变化的颜色部位（例如鸭子的羽毛、肚子、嘴、脚）。
    pub fn color_slots(&self) -> Vec<ColorSlot> {
        let mut slots = Vec::with_capacity(6);
        let feathered = matches!(self.arms, ArmStyle::Wing { .. }) || self.coat.pattern == Pattern::Feather;
        slots.push(ColorSlot { key: "fur", label: if feathered { "羽毛" } else { "主毛色" }, default: self.coat.fur });
        if self.coat.pattern != Pattern::Solid {
            let label = match self.coat.pattern {
                Pattern::Feather | Pattern::Belly => "肚子",
                Pattern::Tuxedo | Pattern::Urajiro | Pattern::Husky => "浅色毛",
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
        if let Some(mark) = self.mark_color {
            slots.push(ColorSlot { key: "mark", label: "背纹", default: mark });
        }
        if let Some(bill) = &self.bill {
            slots.push(ColorSlot { key: "bill", label: "嘴", default: bill.color });
        }
        if let Some(socks) = self.coat.socks {
            let label = match self.feet {
                FootStyle::Webbed { .. } => "脚",
                FootStyle::Paw { .. } => "脚爪",
            };
            slots.push(ColorSlot { key: "socks", label, default: socks });
        }
        if let Some(color) = self.muzzle.as_ref().and_then(|m| m.color) {
            slots.push(ColorSlot { key: "muzzle", label: "口鼻", default: color });
        }
        if let Some(inner) = self.ears.as_ref().and_then(|e| e.inner) {
            slots.push(ColorSlot { key: "inner", label: "耳内", default: inner });
        }
        if let Some(nose) = &self.nose {
            slots.push(ColorSlot { key: "nose", label: "鼻子", default: nose.color });
        }
        slots
    }
}
