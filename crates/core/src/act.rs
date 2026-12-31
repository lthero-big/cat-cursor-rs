/// 角色能做的动作。只说“做什么”，怎么画由各类角色自己决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Act {
    Idle,
    Walk,
    Run,
    Sit,
    /// 电脑忙碌时的等待。
    Loading,
    Sleep,
    Wake,
    LeftPaw,
    RightPaw,
    BothPaws,
    Drag,
    /// 被猛晃后晕倒。
    Fall,
    /// 被轻晃（抚摸）后打呼噜。
    Purr,
    Stretch,
    /// 音量变化时说话。
    Meow,
    Roll,
    /// 闲置时自己拿出玩具玩。
    Play,
    Lift,
    Eat,
    /// 用户打字时坐下跟着踩小键盘。
    Type,
    /// 压低身子，扑向用户扔出的毛线球。
    Pounce,
    /// 伸爪拨毛线球。
    Swat,
}

impl Act {
    pub const ALL: [Act; 22] = [
        Act::Idle,
        Act::Walk,
        Act::Run,
        Act::Sit,
        Act::Loading,
        Act::Sleep,
        Act::Wake,
        Act::LeftPaw,
        Act::RightPaw,
        Act::BothPaws,
        Act::Drag,
        Act::Fall,
        Act::Purr,
        Act::Stretch,
        Act::Meow,
        Act::Roll,
        Act::Play,
        Act::Lift,
        Act::Eat,
        Act::Type,
        Act::Pounce,
        Act::Swat,
    ];

    /// 播放一次的秒数；`None` 表示情况持续多久就做多久。
    pub fn duration(self) -> Option<f32> {
        match self {
            Act::LeftPaw | Act::RightPaw => Some(0.42),
            Act::BothPaws => Some(0.5),
            Act::Fall => Some(2.6),
            Act::Purr => Some(2.0),
            Act::Stretch => Some(1.3),
            Act::Wake => Some(0.9),
            Act::Eat => Some(1.6),
            Act::Meow => Some(1.1),
            Act::Pounce => Some(0.72),
            Act::Swat => Some(0.46),
            _ => None,
        }
    }
    pub fn is_tap(self) -> bool {
        matches!(self, Act::LeftPaw | Act::RightPaw | Act::BothPaws)
    }
}
