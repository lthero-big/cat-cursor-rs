//! Desktop coordinates are physical pixels. A stamp never follows later DPI changes.
use cat_settings::Track;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Cat,
    Dog,
    Fox,
    Bunny(bool),
    Bear,
    Hamster,
    Web,
    Dot,
    Sole(u8),
}
impl Shape {
    pub fn animal(id: &str, rear: bool) -> Self {
        match id {
            "puppy" | "shiba" | "husky" | "poodle" | "golden" | "samoyed" | "border-collie" | "frenchie" | "corgi" => {
                Self::Dog
            }
            "fox" => Self::Fox,
            "bunny" => Self::Bunny(rear),
            "bear" => Self::Bear,
            "hamster" => Self::Hamster,
            "duck" => Self::Web,
            _ => Self::Cat,
        }
    }
    fn size(self) -> f32 {
        match self {
            Self::Bear => 1.27,
            Self::Hamster => 0.62,
            Self::Bunny(false) => 0.78,
            Self::Bunny(true) | Self::Sole(_) => 1.15,
            _ => 1.,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Stamp {
    pub shape: Shape,
    pub style: Track,
    pub at: [i32; 2],
    pub angle: f32,
    pub scale: f32,
    pub strength: f32,
    pub speck: bool,
}
impl Stamp {
    pub fn bitmap(self, dry: u8) -> Pixmap {
        let k = self.scale * self.shape.size();
        let n = (26. * k).ceil().clamp(8., 192.) as u32;
        let mut img = Pixmap::new(n, n).unwrap();
        let center = n as f32 / 2.;
        let mut path = PathBuilder::new();
        let mut oval =
            |x: f32, y: f32, w: f32, h: f32| path.push_oval(Rect::from_xywh(x - w, y - h, w * 2., h * 2.).unwrap());
        match self.shape {
            Shape::Dot => oval(0., 0., 4., 4.),
            Shape::Web => {
                path.move_to(-6., -5.);
                for (x, y) in [(-2., -3.), (0., -8.), (2., -3.), (6., -5.), (2., 5.), (-2., 5.)] {
                    path.line_to(x, y);
                }
                path.close();
            }
            Shape::Sole(kind) => {
                oval(0., -3., 5., 4.);
                oval(0., 4., if kind == 1 { 4.7 } else { 3.8 }, 2.4);
                if kind == 0 {
                    oval(0., 1., 3., 1.7);
                }
                if kind == 2 {
                    oval(0., -7., 3., 1.);
                }
            }
            Shape::Bear => {
                oval(0., 2., 6., 4.);
                for i in -2..=2 {
                    oval(i as f32 * 2.9, -5. + i32::abs(i) as f32, 1.3, 1.6);
                }
            }
            Shape::Bunny(long) => {
                oval(0., 2., 3.4, if long { 6. } else { 3. });
                for i in -1..=1 {
                    oval(i as f32 * 2.6, if long { -5.6 } else { -3. }, 1.2, 1.8);
                }
            }
            other => {
                let (width, toe) = match other {
                    Shape::Fox => (0.77, 2.4),
                    Shape::Dog => (1.08, 2.1),
                    _ => (1., 1.65),
                };
                oval(0., 2., 3.6 * width, 2.9);
                for side in [-width, width] {
                    oval(side * 2., 3.5, 2., 1.8);
                    oval(side * 1.95, -4.5, 1.55 * width, toe);
                    oval(side * 5., -1.6, 1.5 * width, toe * 0.94);
                }
            }
        }
        if self.style == Track::Mud && self.speck {
            path.push_circle(-7., 4., 1.);
            path.push_circle(5., 6., 0.74);
        }
        let path = path.finish().unwrap();
        let (rim, fill, shine) = match self.style {
            Track::Snow => ([77, 125, 170, 215], [169, 209, 238, 245], [249, 254, 255, 255]),
            Track::Wet => ([30, 60, 78, 130], [79, 134, 158, 105], [217, 250, 255, 205]),
            _ => ([73, 41, 26, 225], [140, 87, 51, 245], [196, 135, 81, 170]),
        };
        let mut layer = |factor: f32, dy: f32, [r, g, b, a]: [u8; 4]| {
            let mut paint = Paint::default();
            paint.set_color_rgba8(r, g, b, a);
            let s = (k.min(192. / 26.)) * (1. - dry as f32 * 0.045) * factor;
            let (sin, cos) = self.angle.sin_cos();
            let tr = Transform::from_row(cos * s, sin * s, -sin * s, cos * s, center, center + dy * s);
            img.fill_path(&path, &paint, FillRule::Winding, tr, None);
        };
        layer(1.13, 0., rim);
        layer(1., 0.55, shine);
        layer(0.94, -0.28, fill);
        if self.style == Track::Wet {
            layer(0.79, 0., rim);
        }
        img
    }
}

pub const LIMIT: usize = 48;
#[derive(Default)]
pub struct Steps {
    last: Option<[f64; 2]>,
    airborne: [bool; 4],
    count: u32,
    distance: f64,
}
impl Steps {
    pub fn sample(
        &mut self,
        style: Track,
        id: &str,
        body: &cat_core::Puppet,
        state: &cat_core::State,
        at: [f64; 2],
        scale: f64,
        mut emit: impl FnMut(Stamp),
    ) {
        use cat_core::{Act, Puppet};
        if style == Track::Off || !matches!(state.act, Act::Walk | Act::Run) {
            *self = Self::default();
            return;
        }
        let Some([x, y]) = self.last.replace(at) else { return };
        let (dx, dy) = (at[0] - x, at[1] - y);
        let d = dx.hypot(dy) / scale;
        if d > 96. || d < 0.001 {
            self.airborne = [false; 4];
            self.distance = 0.;
            return;
        }
        let angle = dy.atan2(dx) as f32 + std::f32::consts::FRAC_PI_2;
        let mut place = |shape, x: f32, y: f32| {
            self.count += 1;
            emit(Stamp {
                shape,
                style,
                at: [
                    (at[0].round() + f64::from(x) * scale).round() as i32,
                    (at[1].round() - f64::from(y) * scale).round() as i32,
                ],
                angle,
                scale: scale as f32,
                strength: if style == Track::Mud { (1. - self.count as f32 * 0.012).max(0.42) } else { 1. },
                speck: self.count % 3 == 1,
            });
        };
        match body {
            Puppet::Quadruped(q) => {
                for (i, [x, y, h]) in q.contacts(state).into_iter().enumerate() {
                    if h > 2. {
                        self.airborne[i] = true;
                    }
                    if h <= 0.65 && std::mem::take(&mut self.airborne[i]) {
                        let shape = match q.footwear.as_deref() {
                            Some("sneakers") => Shape::Sole(0),
                            Some("rain-boots") => Shape::Sole(1),
                            Some(_) => Shape::Sole(2),
                            None => Shape::animal(id, i >= 2),
                        };
                        place(shape, x, y);
                    }
                }
            }
            Puppet::Picture(..) => {
                self.distance += d;
                if self.distance >= 19. {
                    self.distance %= 19.;
                    place(Shape::Dot, 0., 0.);
                }
            }
        }
    }
}
impl Stamp {
    // Only alpha changes while filling in. Water also contracts in eight steps.
    pub fn appearance(self, age: f32, newer: usize) -> Option<(u8, u8)> {
        let life = match self.style {
            Track::Wet => 4.,
            Track::Snow => 8.,
            _ => 10.,
        };
        let t = age / life;
        if t >= 1. || newer >= LIMIT {
            return None;
        }
        let opacity = (age / 0.1).min(1.) * ((1. - t) * 2.).min(1.) * ((LIMIT - newer) as f32 / 12.).min(1.);
        Some((
            (255. * self.strength * opacity).round() as u8,
            if self.style == Track::Wet { (8. * t) as u8 } else { 0 },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_core::{builtins, Act, Drawing, Puppet, State, ORIGIN};
    #[test]
    fn old_settings_and_static_budget() {
        let saved: cat_settings::Settings = serde_json::from_str(r#"{"enabled":true}"#).unwrap();
        assert_eq!(saved.track, Track::Off);
        for (style, life) in [(Track::Snow, 8.), (Track::Wet, 4.), (Track::Mud, 10.)] {
            let stamp =
                Stamp { style, shape: Shape::Bear, at: [0; 2], scale: 20., angle: 0., strength: 1., speck: true };
            assert_eq!(stamp.appearance(life, 0), None);
            assert_eq!(stamp.appearance(1., LIMIT), None);
            assert!(stamp.appearance(1., LIMIT - 1).unwrap().0 < 25);
            assert_eq!(stamp.appearance(0.2, 0), stamp.appearance(0.3, 0));
            assert!(stamp.bitmap(0).width() <= 192);
            let mut prev = None;
            let mut rasters = 0;
            for i in 0..1440 {
                if let Some((_, dry)) = stamp.appearance(i as f32 / 144., 0) {
                    if prev != Some(dry) {
                        rasters += 1;
                        prev = Some(dry);
                    }
                }
            }
            assert_eq!(rasters, if style == Track::Wet { 8 } else { 1 });
        }
    }
    #[test]
    fn prints_match_rendered_paws() {
        for c in builtins() {
            let mut puppet = Puppet::new(&c);
            for style in [Track::Snow, Track::Wet, Track::Mud] {
                for act in [Act::Walk, Act::Run] {
                    for dpi in [1., 1.5, 2.] {
                        let mut steps = Steps::default();
                        let mut hits = 0;
                        let scale = dpi * c.anchor.scale as f64;
                        for f in 0..81 {
                            let mut state = State::still(act, 0., -0.65, 1.);
                            state.phase = f as f32 / 40.;
                            puppet.snap(&state);
                            let at = [-800. + f as f64 * 2., -400. + f as f64];
                            steps.sample(style, &c.id, &puppet, &state, at, scale, |s| {
                                hits += 1;
                                assert_eq!(s.style, style);
                                let Drawing::Rig(r) = puppet.draw(&state) else { panic!() };
                                // Invert the view projection independently using the rendered paw segments.
                                assert!(
                                    r.prims.iter().filter(|p| p.info[0] == 7.).any(|p| {
                                        let x = (p.a[0] + p.b[0]) * 0.5 - ORIGIN.0;
                                        let y = (p.a[1] + p.b[1]) * 0.5 - ORIGIN.1;
                                        let z = (p.a[2] + p.b[2]) * 0.5;
                                        let ground = (y * 0.42 - z * 0.9075) / (0.42 * 0.42 + 0.9075 * 0.9075) * 0.42;
                                        (at[0] + x as f64 * scale - s.at[0] as f64).abs() < 0.51
                                            && (at[1] - ground as f64 * scale - s.at[1] as f64).abs() < 0.51
                                            && y * 0.9075 + z * 0.42 < 6.7
                                    }),
                                    "{} {act:?} {f}",
                                    c.id
                                );
                            });
                        }
                        assert!(hits >= 4, "{} {act:?} {hits}", c.id);
                        for mode in [Track::Off, style] {
                            for act in [Act::Idle, Act::Sleep, Act::Drag, Act::Walk, Act::Run] {
                                for x in [0., 0., 5000., 5000.] {
                                    steps.sample(
                                        mode,
                                        &c.id,
                                        &puppet,
                                        &State::still(act, 0., 0., 1.),
                                        [x, 0.],
                                        scale,
                                        |_| panic!("spurious contact"),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn animated_chase_and_style_switch() {
    use cat_core::{Act, Body, Puppet, State};
    for c in cat_core::builtins() {
        let mut puppet = Puppet::new(&c);
        let mut steps = Steps::default();
        let mut prints = Vec::new();
        for (i, mode) in [Track::Snow, Track::Wet, Track::Mud, Track::Off].into_iter().enumerate() {
            let before = prints.len();
            for frame in 0..120 {
                let f = i * 120 + frame;
                let mut s = State::still(Act::Run, 0., 0., 5.);
                s.phase = (f % 12) as f32 / 12.;
                puppet.tick(&s, 1. / 60.);
                steps.sample(mode, &c.id, &puppet, &s, [f as f64 * 7., -50.], 1., |stamp| prints.push(stamp));
            }
            if mode == Track::Off {
                assert_eq!(before, prints.len());
            } else {
                assert!(prints.len() >= before + 8, "{} {mode:?} {}", c.id, prints.len() - before);
            }
            assert!(prints[before..].iter().all(|p| p.style == mode));
            assert_eq!(prints[0].style, Track::Snow);
        }
        assert!(prints.iter().all(|s| s.appearance(10., 0).is_none()));
    }
}
