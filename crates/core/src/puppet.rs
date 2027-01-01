use crate::{
    biped::Biped,
    picture::{self, PictureFrame, PictureSpec},
    quadruped::{Quadruped, Rgb, RigFrame},
    Character, Look, Outfit, State, Wardrobe,
};

/// 跟着状态机一起动的身体。
pub trait Body {
    fn tick(&mut self, state: &State, dt: f32);
}
/// 没有身体，只要动作时用。
impl Body for () {
    fn tick(&mut self, _: &State, _: f32) {}
}

/// 一个角色的身体。新增一类角色时，在这里加一种，状态机和跟随逻辑不用动。
pub enum Puppet {
    Quadruped(Box<Quadruped>),
    Biped(Box<Biped>),
    Picture(PictureSpec, Option<PictureFrame>),
}

/// 这一帧要画的东西，坐标是画布单位。
pub enum Drawing {
    Rig(Box<RigFrame>),
    Picture(PictureFrame),
}

impl Puppet {
    pub fn new(c: &Character) -> Self {
        Self::with_wardrobe(c, Wardrobe::builtin())
    }
    pub fn with_wardrobe(c: &Character, wardrobe: &Wardrobe) -> Self {
        let mut p = match &c.look {
            Look::Quadruped(s) => Puppet::Quadruped(Box::new(Quadruped::new((**s).clone()))),
            Look::Biped(s) => Puppet::Biped(Box::new(Biped::new((**s).clone()))),
            Look::Picture(s) => Puppet::Picture(s.clone(), None),
        };
        p.wear(&c.outfit, wardrobe);
        p
    }
    /// 换上一整套，替换身上原有的。返回穿不上的服装和原因；图片角色不能换装，什么也不做。
    pub fn wear(&mut self, outfit: &Outfit, wardrobe: &Wardrobe) -> Vec<String> {
        match self {
            Puppet::Quadruped(q) => {
                let (on, problems) = outfit.dress(wardrobe);
                q.wear(&on);
                problems
            }
            Puppet::Biped(b) => {
                let (on, problems) = outfit.dress(wardrobe);
                b.wear(&on);
                problems
            }
            Puppet::Picture(..) => Vec::new(),
        }
    }
    /// 调整描边粗细倍率（0..=2，1 为默认）与颜色（`None` 用角色自带颜色）。图片角色不支持，什么也不做。
    pub fn set_outline(&mut self, width_scale: f32, color: Option<Rgb>) {
        match self {
            Puppet::Quadruped(q) => q.set_outline(width_scale, color),
            Puppet::Biped(b) => b.set_outline(width_scale, color),
            Puppet::Picture(..) => {}
        }
    }
    /// 平滑替换外观：同体型时保留当前姿势和动画进度，跨体型时才重建。
    pub fn replace_look(
        &mut self,
        c: &Character,
        wardrobe: &Wardrobe,
        outline_width: f32,
        outline_color: Option<Rgb>,
        outfit: &Outfit,
        state: &State,
    ) {
        match (self, &c.look) {
            (Puppet::Quadruped(q), Look::Quadruped(s)) => {
                q.update_spec((**s).clone(), outline_width, outline_color);
                let (on, _) = outfit.dress(wardrobe);
                q.wear(&on);
            }
            (Puppet::Biped(b), Look::Biped(s)) => {
                b.update_spec((**s).clone(), outline_width, outline_color);
                let (on, _) = outfit.dress(wardrobe);
                b.wear(&on);
            }
            (Puppet::Picture(spec, _), Look::Picture(s)) => {
                *spec = s.clone();
            }
            (this, _) => {
                *this = Puppet::with_wardrobe(c, wardrobe);
                this.wear(outfit, wardrobe);
                this.set_outline(outline_width, outline_color);
                this.snap(state);
            }
        }
    }
    /// 就地更新毛色覆盖，不重建身体；图片角色不支持，什么也不做。
    pub fn set_coat<'a>(&mut self, overrides: impl IntoIterator<Item = (&'a str, Rgb)>) {
        match self {
            Puppet::Quadruped(q) => q.set_coat(overrides),
            Puppet::Biped(b) => b.set_coat(overrides),
            Puppet::Picture(..) => {}
        }
    }
    /// 跳过过渡，直接摆成 `state` 的样子，用来出静态图。
    pub fn snap(&mut self, state: &State) {
        match self {
            Puppet::Quadruped(q) => q.snap(state),
            Puppet::Biped(b) => b.snap(state),
            Puppet::Picture(spec, frame) => *frame = Some(picture::draw(spec, state)),
        }
    }
    pub fn draw(&self, state: &State) -> Drawing {
        match self {
            Puppet::Quadruped(q) => Drawing::Rig(Box::new(q.draw(state))),
            Puppet::Biped(b) => Drawing::Rig(Box::new(b.draw(state))),
            Puppet::Picture(s, frame) => Drawing::Picture(frame.unwrap_or_else(|| picture::draw(s, state))),
        }
    }
}

impl Body for Puppet {
    fn tick(&mut self, state: &State, dt: f32) {
        match self {
            Puppet::Quadruped(q) => q.tick(state, dt),
            Puppet::Biped(b) => b.tick(state, dt),
            Puppet::Picture(spec, frame) => {
                let target = picture::draw(spec, state);
                *frame = Some(frame.map_or(target, |old| old.approach(target, dt)));
            }
        }
    }
}
