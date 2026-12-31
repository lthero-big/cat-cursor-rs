use super::{present::Picture, scale_at, Overlay, Result, Scene};
use cat_core::{math::P2, Act, Screen};
use cat_settings::Store;
use windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
};

pub fn point(p: P2) -> POINT {
    POINT { x: p.x.round() as i32, y: p.y.round() as i32 }
}

pub fn work_area(at: POINT) -> Result<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info).ok()? };
    Ok(info.rcWork)
}

/// 球、角色和跟随的光标都在同一块屏幕上，角色才过得去。
pub fn same_screen(points: &[POINT]) -> bool {
    let monitor = |p: &POINT| unsafe { MonitorFromPoint(*p, MONITOR_DEFAULTTONEAREST) };
    points.windows(2).all(|w| monitor(&w[0]) == monitor(&w[1]))
}

fn screen(scene: &Scene, at: POINT) -> Result<Screen> {
    let r = work_area(at)?;
    Ok(Screen { min: scene.logical(r.left, r.bottom), max: scene.logical(r.right, r.top) })
}

pub fn fit(scene: &mut Scene, store: &mut Store) -> Result<()> {
    let Some(home) = scene.cat.home() else { return Ok(()) };
    let at = point(scene.physical(home));
    scene.cursor(at.x, at.y, scale_at(at));
    scene.cat.fit_home(&[screen(scene, at)?]);
    if scene.cat.home().map(|p| scene.physical(p)) != Scene::saved_feet(store.settings()) {
        store.update(|s| scene.save_home(s))?;
    }
    Ok(())
}

pub fn restore(scene: &mut Scene, store: &mut Store, cursor: POINT) -> Result<()> {
    let pet = !store.settings().follow_cursor;
    let at = if pet { Scene::saved_feet(store.settings()).map(point).unwrap_or(cursor) } else { cursor };
    let p = scene.cursor(at.x, at.y, scale_at(at));
    if pet {
        scene.cat.set_home(Some(p));
        fit(scene, store)?;
    } else {
        scene.cat.jump(p);
    }
    Ok(())
}

pub fn feed(scene: &mut Scene, cursor: POINT) -> Result<()> {
    let at = if scene.cat.home().is_some() { point(scene.feet()) } else { cursor };
    let area = screen(scene, at)?;
    scene.offer(scene.logical(at.x, at.y), area);
    Ok(())
}

#[derive(Default)]
pub struct Fish {
    window: Option<Overlay>,
    picture: Option<Picture>,
    cache: crate::scene::FoodCache,
}

impl Fish {
    pub fn hide(&mut self) {
        if let Some(window) = &self.window {
            window.show(false);
            self.picture = None;
        }
        self.cache = Default::default();
    }

    pub fn show(&mut self, scene: &Scene) -> Result<()> {
        let Some(food) = scene.cat.food() else {
            if self.picture.is_some() {
                self.hide();
            }
            return Ok(());
        };
        let at = point(scene.physical(food.pos));
        let scale = scale_at(at) * scene.cat.scale();
        let state = &scene.cat.state;
        let eating = (state.act == Act::Eat).then_some(state.t);
        if !self.cache.needs_draw((at.x, at.y), scale, food.age, eating.is_some()) {
            return Ok(());
        }
        let mut image = cat_effects::render_food(food.age as f32, eating, cat_effects::RenderTarget::new(scale as f32));
        for pixel in image.data.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let size = (image.width, image.height);
        let hidden = self.picture.is_none();
        if self.picture.as_ref().is_none_or(|p| p.size != size) {
            self.picture = Some(Picture::new(size)?);
        }
        if self.window.is_none() {
            self.window = Some(Overlay::food()?);
        }
        let window = self.window.as_ref().unwrap();
        let pic = self.picture.as_mut().unwrap();
        pic.fill(&mut image.data.chunks_exact(size.0 as usize * 4));
        let origin = cat_effects::ORIGIN;
        pic.put(
            window,
            POINT {
                x: at.x - (origin.0 as f64 * scale).round() as i32,
                y: at.y - size.1 as i32 + (origin.1 as f64 * scale).round() as i32,
            },
        )?;
        if hidden {
            window.show(true);
        }
        Ok(())
    }
}
