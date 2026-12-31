use crate::{
    picture::{self, PictureFrame, PictureSpec},
    quadruped::{Quadruped, RigFrame},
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
    Picture(PictureSpec),
}

/// 这一帧要画的东西，坐标是画布单位。
pub enum Drawing {
    Rig(Box<RigFrame>),
    Picture(PictureFrame),
}

impl Puppet {
    pub fn new(c: &Character) -> Self {
        let mut p = match &c.look {
            Look::Quadruped(s) => Puppet::Quadruped(Box::new(Quadruped::new((**s).clone()))),
            Look::Picture(s) => Puppet::Picture(s.clone()),
        };
        p.wear(&c.outfit, Wardrobe::builtin());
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
            Puppet::Picture(_) => Vec::new(),
        }
    }
    /// 跳过过渡，直接摆成 `state` 的样子，用来出静态图。
    pub fn snap(&mut self, state: &State) {
        if let Puppet::Quadruped(q) = self {
            q.snap(state);
        }
    }
    pub fn draw(&self, state: &State) -> Drawing {
        match self {
            Puppet::Quadruped(q) => Drawing::Rig(Box::new(q.draw(state))),
            Puppet::Picture(s) => Drawing::Picture(picture::draw(s, state)),
        }
    }
}

impl Body for Puppet {
    fn tick(&mut self, state: &State, dt: f32) {
        if let Puppet::Quadruped(q) = self {
            q.tick(state, dt);
        }
    }
}
