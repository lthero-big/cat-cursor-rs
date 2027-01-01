use super::{present::Picture, Overlay, Result, Scene};
use crate::prints::{make_room, Stamp, Steps};
use cat_settings::Track;
use std::time::Instant;
use windows::Win32::Foundation::POINT;

struct Tile {
    window: Overlay,
    image: Option<Picture>,
    stamp: Stamp,
    born: Instant,
    peak_newer: usize,
    drawn: Option<(u8, u8)>,
}
#[derive(Default)]
pub struct Trail {
    steps: Steps,
    tiles: Vec<Tile>,
}
impl Trail {
    pub fn empty(&self) -> bool {
        self.tiles.is_empty()
    }
    pub fn update(
        &mut self,
        layers: [Option<&Overlay>; 3],
        scene: &Scene,
        settings: &cat_settings::Settings,
        now: Instant,
        reset: bool,
    ) -> Result<()> {
        if reset || scene.cat.grabbed() {
            self.steps = Steps::default();
        } else if settings.track != Track::Off || !self.tiles.is_empty() {
            let at = scene.feet();
            let mut pending = [None; 4];
            let mut i = 0;
            self.steps.sample(settings, &scene.body, &scene.cat.state, [at.x, at.y], scene.scale(), |s| {
                pending[i] = Some(s);
                i += 1;
            });
            for stamp in pending.into_iter().flatten() {
                if self.tiles.iter().rev().any(|t| t.stamp.covers(&stamp, now.duration_since(t.born).as_secs_f32())) {
                    continue;
                }
                let tile = if let Some(mut old) = make_room(&mut self.tiles) {
                    old.stamp = stamp;
                    old.born = now;
                    old.peak_newer = 0;
                    old.drawn = None;
                    old
                } else {
                    Tile { window: Overlay::stamp()?, image: None, stamp, born: now, peak_newer: 0, drawn: None }
                };
                self.tiles.push(tile);
            }
        }
        let mut above = None;
        let mut newer = 0;
        for tile in self.tiles.iter_mut().rev() {
            let age = now.duration_since(tile.born).as_secs_f32();
            // Shorter-lived new marks expiring must never brighten older ones.
            tile.peak_newer = tile.peak_newer.max(newer);
            let Some((alpha, dry)) = tile.stamp.appearance(age, tile.peak_newer) else { continue };
            newer += 1;
            if tile.drawn == Some((alpha, dry)) {
                continue;
            }
            if tile.drawn.is_none_or(|(_, d)| d != dry) {
                let mut pixels = tile.stamp.bitmap(dry);
                let n = pixels.width();
                if tile.image.as_ref().is_none_or(|p| p.size.0 != n) {
                    tile.image = Some(Picture::new((n, n))?);
                }
                for px in pixels.data_mut().chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                tile.image.as_mut().unwrap().fill(&mut pixels.data().chunks_exact(n as usize * 4));
            }
            let image = tile.image.as_ref().unwrap();
            let half = image.size.0 as i32 / 2;
            let [x, y] = tile.stamp.at;
            image.put_alpha(&tile.window, POINT { x: x - half, y: y - half }, alpha)?;
            if tile.drawn.is_none() {
                // On insertion only, order the visible pet, yarn and food before the trail.
                let anchor = match above {
                    Some(anchor) => anchor,
                    None => {
                        let mut visible = layers.into_iter().flatten();
                        let mut anchor = visible.next().expect("pet overlay");
                        for layer in visible {
                            layer.below(anchor)?;
                            anchor = layer;
                        }
                        above = Some(anchor);
                        anchor
                    }
                };
                tile.window.below(anchor)?;
            }
            tile.drawn = Some((alpha, dry));
        }
        self.tiles.retain(|t| t.stamp.appearance(now.duration_since(t.born).as_secs_f32(), 0).is_some());
        Ok(())
    }
}

#[test]
fn windows_follow_layer_order_and_expire_after_switch_off() {
    use cat_core::{math::p2, Act, State};
    use std::time::Duration;
    use windows::Win32::UI::WindowsAndMessaging::*;
    let mut settings = cat_settings::Settings::default();
    settings.track = Track::Wet;
    let all = cat_core::builtins();
    let mut scene = Scene::new(&all[0], 42, &settings);
    let mut trail = Trail::default();
    let [pet, yarn, food] = std::array::from_fn(|_| Overlay::stamp().unwrap());
    let layers = [Some(&pet), Some(&yarn), Some(&food)];
    let start = Instant::now();
    for frame in 0..60 {
        scene.cat.state = State::still(Act::Walk, frame as f32 / 60., 2., 2.);
        scene.body.snap(&scene.cat.state);
        scene.cat.pos = p2(200. + frame as f64 * 3., -200.);
        trail.update(layers, &scene, &settings, start + Duration::from_secs_f64(frame as f64 / 60.), false).unwrap();
    }
    assert!(!trail.empty() && trail.tiles.len() <= crate::prints::LIMIT);
    let first = trail.tiles.last().unwrap().window.hwnd;
    let mut above = Vec::new();
    let mut h = first;
    while let Ok(prev) = unsafe { GetWindow(h, GW_HWNDPREV) } {
        assert!(above.len() < 4096);
        above.push(prev);
        h = prev;
    }
    for layer in layers.into_iter().flatten() {
        assert!(above.contains(&layer.hwnd));
    }
    settings.track = Track::Off;
    trail.update(layers, &scene, &settings, start + Duration::from_secs(2), false).unwrap();
    assert!(!trail.empty());
    trail.update(layers, &scene, &settings, start + Duration::from_secs(6), false).unwrap();
    assert!(trail.empty());
    assert!(!unsafe { IsWindow(Some(first)) }.as_bool());
}
