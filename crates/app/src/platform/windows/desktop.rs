use super::{present::Picture, scale_at, Overlay, Result, Scene};
use cat_core::{math::P2, Act, Screen};
use cat_settings::Store;
use windows::core::BOOL;
use windows::Win32::{
    Foundation::{LPARAM, POINT, RECT},
    Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    },
};

pub fn point(p: P2) -> POINT {
    POINT { x: p.x.round() as i32, y: p.y.round() as i32 }
}

pub fn work_area(at: POINT) -> Result<RECT> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut info).ok()? };
    Ok(info.rcWork)
}

/// 桌面显示设备是否已就绪（至少有一块有效屏幕）。开机早期显示驱动尚未初始化完成时可能暂不可用。
pub fn ready() -> bool {
    work_area(POINT::default()).is_ok_and(|r| r.right > r.left && r.bottom > r.top)
}

/// “大小”调到最大、放在缩放比例最高的屏幕上时，角色画多大。
pub fn largest_scale() -> f64 {
    extern "system" fn visit(_: HMONITOR, _: HDC, area: *mut RECT, most: LPARAM) -> BOOL {
        // 安全性：`most` 指向下面的局部变量，枚举期间一直有效；`area` 由系统提供。
        unsafe {
            let (most, area) = (&mut *(most.0 as *mut f64), &*area);
            *most = most.max(scale_at(POINT { x: area.left, y: area.top }));
        }
        true.into()
    }
    let mut most = 1f64;
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(visit), LPARAM(&raw mut most as isize)) };
    most * cat_settings::MAX_SIZE / 100.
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
    let Ok(area) = screen(scene, at) else {
        super::log("暂时读不到显示区域，跳过位置校正");
        return Ok(());
    };
    scene.cat.fit_home(&[area]);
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
    if super::fault::on("props") {
        return Err("测试：工作区不可用".into());
    }
    let area = screen(scene, at)?;
    scene.offer(scene.logical(at.x, at.y), area);
    Ok(())
}

#[derive(Default)]
pub struct Fish {
    pub(super) window: Option<Overlay>,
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
            if super::fault::on("prop-windows") {
                return Err("测试：食物窗口不可用".into());
            }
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
