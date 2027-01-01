use super::{present::Picture, Overlay, Result, Scene};
use crate::prints::{Stamp, Steps, LIMIT};
use cat_settings::Track;
use std::time::Instant;
use windows::Win32::Foundation::POINT;

struct Tile {
    window: Overlay,
    image: Option<Picture>,
    stamp: Stamp,
    born: Instant,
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
    pub fn update(&mut self, pet: &Overlay, scene: &Scene, style: Track, now: Instant, reset: bool) -> Result<()> {
        if reset || scene.cat.grabbed() {
            self.steps = Steps::default();
        } else if style != Track::Off || !self.tiles.is_empty() {
            let at = scene.feet();
            let mut pending = [None; 4];
            let mut i = 0;
            self.steps.sample(
                style,
                &scene.character.id,
                &scene.body,
                &scene.cat.state,
                [at.x, at.y],
                scene.scale(),
                |s| {
                    pending[i] = Some(s);
                    i += 1;
                },
            );
            for stamp in pending.into_iter().flatten() {
                let tile = if self.tiles.len() == LIMIT {
                    let mut old = self.tiles.remove(0);
                    old.stamp = stamp;
                    old.born = now;
                    old.drawn = None;
                    old
                } else {
                    Tile { window: Overlay::stamp()?, image: None, stamp, born: now, drawn: None }
                };
                self.tiles.push(tile);
            }
        }
        let mut newer = 0;
        for tile in self.tiles.iter_mut().rev() {
            let age = now.duration_since(tile.born).as_secs_f32();
            let Some((alpha, dry)) = tile.stamp.appearance(age, newer) else { continue };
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
                tile.window.below(pet)?;
            }
            tile.drawn = Some((alpha, dry));
        }
        self.tiles.retain(|t| t.stamp.appearance(now.duration_since(t.born).as_secs_f32(), 0).is_some());
        Ok(())
    }
}
