//! Desktop coordinates are physical pixels. A stamp never follows later DPI changes.
use cat_settings::{Settings, Track};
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
    pub fn animal(kind: cat_core::quadruped::Footprint, rear: bool) -> Self {
        use cat_core::quadruped::Footprint::*;
        match kind {
            Cat => Self::Cat,
            Dog => Self::Dog,
            Fox => Self::Fox,
            Rabbit => Self::Bunny(rear),
            Bear => Self::Bear,
            Hamster => Self::Hamster,
            Web => Self::Web,
            Dot => Self::Dot,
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
    pub seconds: u8,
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
                    // Small rounded tips overlap the leading edge of each toe pad.
                    if matches!(other, Shape::Dog | Shape::Fox) {
                        let radius = if other == Shape::Fox { 0.82 } else { 0.72 };
                        for (x, edge) in [(side * 1.95, -4.5 - toe), (side * 5., -1.6 - toe * 0.94)] {
                            oval(x, edge - 0.16, radius, radius);
                        }
                    }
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

// Four paws × 2.6 walking cycles/s × 30 s plus rounding margin.
pub const LIMIT: usize = 320;
pub fn make_room<T>(items: &mut Vec<T>) -> Option<T> {
    (items.len() == LIMIT).then(|| items.remove(0))
}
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
        settings: &Settings,
        body: &cat_core::Puppet,
        state: &cat_core::State,
        at: [f64; 2],
        scale: f64,
        mut emit: impl FnMut(Stamp),
    ) {
        use cat_core::{Act, Puppet};
        let style = settings.track;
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
        let mut place = |shape: Shape, x: f32, y: f32| {
            let point = [
                (at[0].round() + f64::from(x) * scale).round() as i32,
                (at[1].round() - f64::from(y) * scale).round() as i32,
            ];
            self.count += 1;
            emit(Stamp {
                seconds: settings.track_seconds().expect("active track"),
                shape,
                style,
                at: point,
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
                            None => Shape::animal(q.spec.footprint, i >= 2),
                        };
                        place(shape, x, y);
                    }
                }
            }
            Puppet::Biped(b) => {
                for (i, [x, y, h]) in b.contacts(state).into_iter().enumerate() {
                    if h > 2. {
                        self.airborne[i] = true;
                    }
                    if h <= 0.65 && std::mem::take(&mut self.airborne[i]) {
                        let shape = match b.footwear.as_deref() {
                            Some("sneakers") => Shape::Sole(0),
                            Some("rain-boots") => Shape::Sole(1),
                            Some(_) => Shape::Sole(2),
                            None => Shape::animal(b.spec.footprint, false),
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
    /// Only checked on contact. Do not stack another window on a still-visible
    /// mark when the animal follows the same route or lands in its own tracks.
    pub fn covers(&self, next: &Stamp, age: f32) -> bool {
        if self.style != next.style
            || self.seconds != next.seconds
            || self.shape != next.shape
            || self.scale != next.scale
            || age >= self.seconds as f32 * 0.85
        {
            return false;
        }
        let dx = self.at[0] as f64 - next.at[0] as f64;
        let dy = self.at[1] as f64 - next.at[1] as f64;
        let radius = 14. * f64::from(self.scale * self.shape.size());
        dx * dx + dy * dy < radius * radius
    }

    // Only alpha changes while filling in. Water also contracts in eight steps.
    pub fn appearance(self, age: f32, newer: usize) -> Option<(u8, u8)> {
        let t = age / f32::from(self.seconds);
        if t >= 1. || newer >= LIMIT {
            return None;
        }
        let opacity = (age / 0.1).min(1.) * ((1. - t) * 2.).min(1.) * ((LIMIT - newer) as f32 / 12.).min(1.);
        Some((
            ((self.strength * opacity * 51.).round() as u8) * 5,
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
        assert_eq!(saved.track_seconds, [8, 4, 10]);
        for (style, life) in [(Track::Snow, 8.), (Track::Wet, 4.), (Track::Mud, 10.)] {
            let stamp = Stamp {
                seconds: life as u8,
                style,
                shape: Shape::Bear,
                at: [0; 2],
                scale: 20.,
                angle: 0.,
                strength: 1.,
                speck: true,
            };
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
                let mut settings = Settings::default();
                settings.track = style;
                for act in [Act::Walk, Act::Run] {
                    for dpi in [1., 1.5, 2.] {
                        let mut steps = Steps::default();
                        let mut hits = 0;
                        let scale = dpi * c.anchor.scale as f64;
                        for f in 0..81 {
                            let mut state = State::still(act, 0., -0.65, 1.);
                            state.phase = f as f32 / 40.;
                            puppet.snap(&state);
                            let stride = if act == Act::Run { 8. } else { 4. };
                            let at = [-800. + f as f64 * stride, -400. + f as f64 * stride * 0.5];
                            steps.sample(&settings, &puppet, &state, at, scale, |s| {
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
                            settings.track = mode;
                            for act in [Act::Idle, Act::Sleep, Act::Drag, Act::Walk, Act::Run] {
                                for x in [0., 0., 5000., 5000.] {
                                    steps.sample(
                                        &settings,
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
            let mut settings = Settings::default();
            settings.track = mode;
            for frame in 0..120 {
                let f = i * 120 + frame;
                let mut s = State::still(Act::Run, 0., 0., 5.);
                s.phase = (f % 12) as f32 / 12.;
                puppet.tick(&s, 1. / 60.);
                steps.sample(&settings, &puppet, &s, [f as f64 * 7., -50.], 1., |stamp| prints.push(stamp));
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

#[test]
fn duration_is_captured_at_contact_and_walk_fits_budget() {
    use cat_core::{Act, Body, Puppet, State};
    let c = &cat_core::builtins()[0];
    for mode in [Track::Snow, Track::Wet, Track::Mud] {
        let mut settings = Settings::default();
        settings.track = mode;
        settings.set_track_seconds(30);
        let mut steps = Steps::default();
        let mut puppet = Puppet::new(c);
        let mut marks = Vec::new();
        for frame in 0..1800 {
            let mut s = State::still(Act::Walk, 0., 0., 2.6);
            s.phase = (frame as f32 * 2.6 / 60.).fract();
            puppet.tick(&s, 1. / 60.);
            if frame == 1740 {
                settings.set_track_seconds(2);
            }
            steps.sample(&settings, &puppet, &s, [frame as f64 * 4., -300.], 1., |stamp| {
                assert!(make_room(&mut marks).is_none());
                marks.push(stamp);
            });
        }
        assert!(marks.len() > 100 && marks.len() <= LIMIT);
        let first = marks[0];
        assert!(first.covers(&first, 20.));
        assert!(!first.covers(&first, 29.));
        assert!(!first.covers(&Stamp { seconds: 2, ..first }, 1.));
        assert!(!first.covers(&Stamp { at: [20000, 0], ..first }, 1.));
        assert!(first.appearance(29., 0).unwrap().0 > 0);
        assert_eq!(first.appearance(30., 0), None);
        assert_eq!(marks.last().unwrap().appearance(2., 0), None);
    }
    let mut marks = Vec::new();
    for i in 0usize..2000 {
        assert_eq!(make_room(&mut marks), i.checked_sub(LIMIT));
        marks.push(i);
        assert!(marks.len() <= LIMIT);
    }
}

#[test]
fn claws_and_character_defaults_at_native_size() {
    use cat_core::{quadruped::Footprint, Character, Look};
    let mut doc = cat_core::builtins()[0].to_json();
    doc["id"] = "new-pet".into();
    for kind in [None, Some("dog"), Some("fox")] {
        if let Some(name) = kind {
            doc["footprint"] = name.into();
        } else {
            doc.as_object_mut().unwrap().remove("footprint");
        }
        let character = Character::parse("test", &serde_json::to_vec(&doc).unwrap(), |_| unreachable!()).unwrap();
        let Look::Quadruped(spec) = character.look else { panic!() };
        assert_eq!(
            spec.footprint,
            match kind {
                None => Footprint::Cat,
                Some("dog") => Footprint::Dog,
                _ => Footprint::Fox,
            }
        );
        for style in [Track::Snow, Track::Wet, Track::Mud] {
            let stamp = Stamp {
                shape: Shape::animal(spec.footprint, false),
                style,
                seconds: 8,
                scale: 1.,
                angle: 0.,
                at: [0; 2],
                strength: 1.,
                speck: false,
            };
            let image = stamp.bitmap(0);
            // The short rounded tip reaches row 4 or 5, never the old sharp point above it.
            assert!(image.pixels()[..26 * 4].iter().all(|pixel| pixel.alpha() == 0));
            let tips = image.pixels()[..26 * 6].iter().filter(|pixel| pixel.alpha() > 80).count();
            if kind.is_some() {
                assert!(tips >= 2, "{kind:?} {style:?}: {tips}");
                let zoom = Stamp { scale: 4., ..stamp }.bitmap(0);
                let width = if kind == Some("fox") { 0.77 } else { 1.08 };
                for side in [-width, width] {
                    for (toe, row) in [(1.95, 34), (5., 46)] {
                        let x = (52. + 4. * side * toe) as usize;
                        let column = zoom.pixels().chunks_exact(104).take(row).map(|line| line[x].alpha());
                        // No transparent gap from the first covered pixel to the pad centre.
                        assert!(column.skip_while(|a| *a < 64).all(|a| a >= 64));
                    }
                }
            } else {
                assert_eq!(tips, 0);
            }
        }
    }
}

#[test]
fn content_pack_five_characters_footprints_match_paws() {
    use cat_core::{load_dir, Act, Drawing, Puppet, State, ORIGIN};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/characters");
    let (chars, bad) = load_dir(&dir).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(chars.len(), 5);
    let expected = [
        ("beaver", Shape::Web),
        ("shark", Shape::Dot),
        ("crocodile", Shape::Web),
        ("panda", Shape::Bear),
        ("cabbage-dog", Shape::Dog),
    ];
    for (id, want_shape) in expected {
        let c = chars.iter().find(|c| c.id == id).unwrap();
        let mut puppet = Puppet::new(c);
        for style in [Track::Snow, Track::Wet, Track::Mud] {
            let mut settings = Settings::default();
            settings.track = style;
            for act in [Act::Walk, Act::Run] {
                let mut steps = Steps::default();
                let mut hits = 0usize;
                let scale = f64::from(c.anchor.scale);
                for f in 0..81 {
                    let mut state = State::still(act, 0., -0.65, 1.);
                    state.phase = f as f32 / 40.;
                    puppet.snap(&state);
                    let stride = if act == Act::Run { 8. } else { 4. };
                    let at = [-800. + f as f64 * stride, -400. + f as f64 * stride * 0.5];
                    steps.sample(&settings, &puppet, &state, at, scale, |s| {
                        hits += 1;
                        assert_eq!(s.shape, want_shape, "{id} 脚印形状不符");
                        assert_eq!(s.style, style);
                        let Drawing::Rig(r) = puppet.draw(&state) else { panic!() };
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
                            "{id} {act:?} #{f}"
                        );
                    });
                }
                assert!(hits >= 4, "{id} {act:?} {style:?} 脚印过少：{hits}");
            }
        }
    }
}
