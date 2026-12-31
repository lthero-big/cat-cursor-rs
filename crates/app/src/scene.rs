//! 角色动作、声音事件及特效使用同一帧状态。
use crate::options::Options;
use cat_audio::Sound;
use cat_core::{Act, Character, Drawing, Follower, MouseSample, Puppet, State};
use cat_effects::{Anchors, EffectInput, EffectKind, Vec2};

pub struct Scene<'a> {
    pub character: &'a Character,
    pub cat: Follower,
    body: Puppet,
}

impl<'a> Scene<'a> {
    pub fn new(character: &'a Character, seed: u64) -> Self {
        let cat = Follower::new(character.anchor, seed);
        let mut body = Puppet::new(character);
        body.snap(&cat.state);
        Self { character, cat, body }
    }
    pub fn step(&mut self, dt: f64, m: &MouseSample, options: Options) -> Option<Sound> {
        let old = self.cat.pos;
        self.cat.step(dt, m, &mut self.body);
        // core 的指数跟随速率固定为 11/22。只换算位移，保持动画时钟和锁定动作的牵引比例。
        let (base, rate) = if m.left { (22., options.follow_dragging) } else { (11., options.follow) };
        let ratio = (-rate * dt).exp_m1() / (-base * dt).exp_m1();
        self.cat.pos.x = old.x + (self.cat.pos.x - old.x) * ratio;
        self.cat.pos.y = old.y + (self.cat.pos.y - old.y) * ratio;
        let sound = match self.cat.cue? {
            Act::LeftPaw | Act::BothPaws => Sound::Click,
            Act::RightPaw => Sound::RightClick,
            Act::Roll => Sound::Scroll,
            Act::Purr => Sound::Purr,
            Act::Fall => Sound::Fall,
            Act::Meow => match self.character.id.as_str() {
                "fox" => Sound::Fox,
                "bunny" => Sound::Rabbit,
                "bear" => Sound::Bear,
                "puppy" => Sound::Dog,
                "frog" => Sound::Picture,
                _ => Sound::Cat,
            },
            _ => return None,
        };
        Some(sound)
    }
    pub fn draw(&self) -> Drawing {
        self.body.draw(&self.cat.state)
    }
    pub fn effect(&self, drawing: &Drawing) -> EffectInput<'a> {
        let State { act, t, heading, loudness, .. } = self.cat.state;
        let kind = match act {
            Act::LeftPaw => EffectKind::LeftPaw,
            Act::RightPaw => EffectKind::RightPaw,
            Act::BothPaws => EffectKind::BothPaws,
            Act::Sleep => EffectKind::Sleep,
            Act::Meow => EffectKind::Meow,
            Act::Purr => EffectKind::Purr,
            Act::Fall => EffectKind::Fall,
            _ => EffectKind::None,
        };
        let anchors = match drawing {
            Drawing::Rig(r) => Anchors {
                head: Vec2::new(r.head.x, r.head.y),
                ear_top: Vec2::new(r.ear_top.x, r.ear_top.y),
                paw: Vec2::new(r.paw.x, r.paw.y),
            },
            Drawing::Picture(p) => {
                let point = |height: f32| {
                    let y = p.side * p.scale[1] * (height - p.foot);
                    Vec2::new(p.at[0] - p.rotation.sin() * y, p.at[1] + p.rotation.cos() * y)
                };
                Anchors { head: point(0.55), ear_top: point(0.9), paw: point(0.1) }
            }
        };
        let [r, g, b] = self.character.accent.map(|v| (255. * v).round() as u8);
        EffectInput {
            kind,
            elapsed: t,
            heading,
            loudness,
            anchors,
            text: &self.character.word,
            accent: cat_effects::Rgb::new(r, g, b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cues_are_edges_for_every_character() {
        let all = cat_core::builtins();
        assert_eq!(all.len(), 13);
        let options = Options { display: crate::options::Display::Wgpu, follow: 24., follow_dragging: 40. };
        for c in &all {
            for input in [
                MouseSample { left_clicks: 1, ..Default::default() },
                MouseSample { scroll: 1., ..Default::default() },
                MouseSample { volume: Some(0.4), ..Default::default() },
            ] {
                let mut s = Scene::new(c, 1);
                s.cat.jump(input.p);
                assert!(s.step(0.016, &input, options).is_some());
                for _ in 0..10 {
                    assert_eq!(s.step(0.016, &MouseSample::default(), options), None);
                }
                if input.left_clicks > 0 {
                    let fx = s.effect(&s.draw());
                    assert_eq!(fx.kind, EffectKind::LeftPaw);
                    assert!(
                        cat_effects::render_effect(&fx, &Default::default(), cat_effects::RenderTarget::new(1.5))
                            .non_empty_pixel_count()
                            > 0
                    );
                }
            }
        }
    }

    #[test]
    fn idle_sleep_and_busy_follow_the_system_sample() {
        let all = cat_core::builtins();
        let mut scene = Scene::new(&all[0], 1);
        let sample = MouseSample::default();
        scene.cat.jump(sample.p);
        let options = Options { display: crate::options::Display::Wgpu, follow: 24., follow_dragging: 40. };
        for _ in 0..1000 {
            scene.step(0.05, &sample, options);
        }
        let fx = scene.effect(&scene.draw());
        assert_eq!(fx.kind, EffectKind::Sleep);
        assert!(cat_effects::is_effect_visible(&fx));
        scene.step(0.016, &MouseSample { busy: true, ..sample }, options);
        assert_eq!(scene.cat.state.act, Act::Loading);
    }
}
