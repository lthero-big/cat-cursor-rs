//! 角色动作、声音事件及特效使用同一帧状态。
use crate::options::Options;
use cat_audio::Sound;
use cat_core::{
    math::{p2, P2},
    Act, Character, Drawing, Follower, MouseSample, Plaything, Puppet, State, Toy,
};
use cat_effects::{Anchors, EffectInput, EffectKind, KeyboardInput, ToyInput, ToyKind, Vec2};

pub struct Scene<'a> {
    pub character: &'a Character,
    pub cat: Follower,
    body: Puppet,
    dpi: f64,
}

impl<'a> Scene<'a> {
    pub fn new(character: &'a Character, seed: u64, settings: &cat_settings::Settings) -> Self {
        let mut cat = Follower::new(character.anchor, seed);
        cat.size = settings.size / 100.;
        cat.allow_sleep = settings.naps;
        cat.keyboard_interact = settings.keyboard_interact;
        use cat_settings::Plaything as Setting;
        cat.toy = match settings.toy {
            Setting::None => Plaything::None,
            Setting::Any => Plaything::Any,
            Setting::Yarn => Plaything::Yarn,
            Setting::Mouse => Plaything::Mouse,
            Setting::Feather => Plaything::Feather,
            Setting::Fish => Plaything::Fish,
        };
        let mut body = Puppet::new(character);
        body.snap(&cat.state);
        Self { character, cat, body, dpi: 1. }
    }
    /// Windows 桌面使用物理像素，跟随、拖动与摇晃阈值使用逻辑坐标。
    pub fn cursor(&mut self, x: i32, y: i32, dpi: f64) -> P2 {
        if dpi != self.dpi {
            let pos = self.cat.pos;
            self.cat.jump(p2(pos.x * self.dpi / dpi, pos.y * self.dpi / dpi));
            self.dpi = dpi;
        }
        p2(f64::from(x) / dpi, -f64::from(y) / dpi)
    }
    pub fn feet(&self) -> P2 {
        p2(self.cat.pos.x * self.dpi, -self.cat.pos.y * self.dpi)
    }
    pub fn scale(&self) -> f64 {
        self.cat.scale() * self.dpi
    }

    pub fn keyboard(&self) -> Option<KeyboardInput> {
        let state = &self.cat.state;
        if state.key_show <= cat_effects::KEYBOARD_SHOW_EPSILON {
            return None;
        }
        let [r, g, b] = self.character.accent.map(|v| (255. * v).round() as u8);
        Some(KeyboardInput {
            heading: state.heading,
            show: state.key_show,
            left_press: state.key_left_press,
            right_press: state.key_right_press,
            taps: state.key_taps,
            accent: cat_effects::Rgb::new(r, g, b),
        })
    }

    pub fn toy(&self) -> Option<ToyInput> {
        let state = &self.cat.state;
        if state.toy_show <= cat_effects::TOY_SHOW_EPSILON {
            return None;
        }
        let spot = state.toy_spot();
        Some(ToyInput {
            toy: match state.toy {
                Toy::Yarn => ToyKind::Yarn,
                Toy::Mouse => ToyKind::Mouse,
                Toy::Fish => ToyKind::Fish,
                Toy::Feather => ToyKind::Feather,
            },
            pos: [spot.p.x, spot.p.y, spot.p.z],
            turn: spot.turn,
            back: spot.back,
            elapsed: state.toy_time,
            heading: state.heading,
            show: state.toy_show,
            ..Default::default()
        })
    }

    pub fn step(&mut self, dt: f64, m: &MouseSample, options: Options) -> Option<Sound> {
        let old = self.cat.pos;
        self.cat.step(dt, m, &mut self.body);
        // 醒来后由核心限速，普通跟随才把 11/22 换算成用户设置的速率。
        if !self.cat.catching_up() {
            let (base, rate) = if m.left { (22., options.follow_dragging) } else { (11., options.follow) };
            let ratio = (-rate * dt).exp_m1() / (-base * dt).exp_m1();
            self.cat.pos.x = old.x + (self.cat.pos.x - old.x) * ratio;
            self.cat.pos.y = old.y + (self.cat.pos.y - old.y) * ratio;
        }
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
                let mut s = Scene::new(c, 1, &Default::default());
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
        let mut scene = Scene::new(&all[0], 1, &Default::default());
        let sample = MouseSample::default();
        scene.cat.jump(sample.p);
        let options = Options { display: crate::options::Display::Wgpu, follow: 24., follow_dragging: 40. };
        for _ in 0..300 {
            scene.step(0.05, &sample, options);
        }
        let toy = scene.toy().unwrap();
        assert_eq!(toy.toy, ToyKind::Yarn);
        assert!(cat_effects::render_toy(&toy, cat_effects::RenderTarget::new(0.72)).non_empty_pixel_count() > 0);
        for _ in 0..1500 {
            scene.step(0.05, &sample, options);
        }
        let fx = scene.effect(&scene.draw());
        assert_eq!(fx.kind, EffectKind::Sleep);
        assert!(cat_effects::is_effect_visible(&fx));
        scene.step(0.016, &MouseSample { busy: true, ..sample }, options);
        assert_eq!(scene.cat.state.act, Act::Loading);
    }

    #[test]
    fn gesture_thresholds_use_logical_coordinates() {
        let all = cat_core::builtins();
        let options = Options { display: crate::options::Display::Wgpu, follow: 24., follow_dragging: 40. };
        let trace = |dpi: f64, span: i32| {
            let mut scene = Scene::new(&all[0], 1, &Default::default());
            assert_eq!(scene.cat.size, 0.72);
            let start = scene.cursor(0, 0, dpi);
            scene.cat.jump(start);
            [span, 0, span, 0, span, 0].map(|x| {
                let p = scene.cursor((f64::from(x) * dpi) as i32, 0, dpi);
                scene.step(0.02, &MouseSample { p, ..Default::default() }, options);
                scene.cat.state.act
            })
        };
        for (span, expected) in [(36, Act::Purr), (60, Act::Fall)] {
            let normal = trace(1., span);
            assert_eq!(normal[5], expected);
            assert_eq!(normal, trace(1.5, span));
        }
    }

    #[test]
    fn wake_chase_ignores_follow_multiplier() {
        let options = Options { display: crate::options::Display::Wgpu, follow: 24., follow_dragging: 40. };
        let all = cat_core::builtins();
        let mut scene = Scene::new(&all[0], 1, &Default::default());
        scene.cat.jump(p2(0., 0.));
        scene.cat.state.play(Act::Fall, true);
        let input = MouseSample { p: p2(4000., 0.), ..Default::default() };
        while !scene.cat.state.finished() {
            scene.step(1. / 60., &input, options);
            assert_eq!(scene.cat.pos, p2(0., 0.));
        }
        for _ in 0..60 {
            let last = scene.cat.pos;
            scene.step(1. / 60., &input, options);
            assert!((scene.cat.pos.x - last.x).abs() < 105.);
        }
        assert!(scene.cat.gap < 40.);
    }
    #[test]
    fn crossing_displays_preserves_physical_feet() {
        let all = cat_core::builtins();
        let mut scene = Scene::new(&all[0], 1, &Default::default());
        scene.cat.jump(p2(-900., -600.));
        let p = scene.cursor(-930, 630, 1.5);
        assert_eq!(p, p2(-620., -420.));
        assert_eq!(scene.feet(), p2(-900., 600.));
        assert_eq!(scene.scale(), 1.08);
        scene.cursor(0, 0, 1.);
        assert_eq!(scene.feet(), p2(-900., 600.));
    }

    #[test]
    fn toy_setting_survives_character_changes() {
        let mut settings = cat_settings::Settings::default();
        settings.toy = cat_settings::Plaything::Fish;
        for c in cat_core::builtins() {
            let scene = Scene::new(&c, 1, &settings);
            assert_eq!(scene.cat.toy, Plaything::Fish);
        }
    }

    #[test]
    fn keyboard_setting_defaults_off_and_drives_rendering() {
        let options = Options { display: crate::options::Display::Wgpu, follow: 24., follow_dragging: 40. };
        let all = cat_core::builtins();
        let default_settings = cat_settings::Settings::default();
        assert!(!default_settings.keyboard_interact);
        let mut off = Scene::new(&all[0], 1, &default_settings);
        off.cat.jump(p2(500., 500.));
        for i in 0..30 {
            off.step(1. / 60., &MouseSample { p: p2(500., 500.), typed: i % 5 == 0, ..Default::default() }, options);
        }
        assert!(off.keyboard().is_none());

        let mut on_settings = default_settings;
        on_settings.keyboard_interact = true;
        for c in &all {
            let scene = Scene::new(c, 1, &on_settings);
            assert!(scene.cat.keyboard_interact);
            assert!(scene.keyboard().is_none());
        }
        let mut on = Scene::new(&all[0], 1, &on_settings);
        on.cat.jump(p2(500., 500.));
        for i in 0..40 {
            on.step(1. / 60., &MouseSample { p: p2(500., 500.), typed: i % 6 == 0, ..Default::default() }, options);
        }
        assert_eq!(on.cat.state.act, Act::Type);
        let kb = on.keyboard().expect("打字时应输出小键盘渲染输入");
        assert!(cat_effects::render_keyboard(&kb, cat_effects::RenderTarget::new(1.0)).non_empty_pixel_count() > 0);
    }
}
