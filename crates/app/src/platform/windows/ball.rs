use super::{present::Picture, scale_at, Overlay, Result};
use cat_effects::{WorkArea, Yarn, YarnInput};
use windows::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
};

pub struct Ball {
    pub yarn: Yarn,
    window: Overlay,
    image: Option<Picture>,
}
impl Ball {
    pub fn new() -> Result<Self> {
        Ok(Self { yarn: Yarn::new(), window: Overlay::ball()?, image: None })
    }
    pub fn hide(&mut self) {
        self.yarn.remove();
        self.window.show(false);
    }
    pub fn step(&mut self, at: POINT, held: bool, just_pressed: bool, dt: f64) -> Result<()> {
        if !self.yarn.is_present() {
            return Ok(());
        }
        let (x, y) = self.yarn.position();
        let center = if self.yarn.is_grabbed() { at } else { POINT { x: x.round() as i32, y: y.round() as i32 } };
        let scale = scale_at(center);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            GetMonitorInfoW(MonitorFromPoint(center, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
        }
        let r = info.rcWork;
        let work_area = WorkArea::new(r.left.into(), r.top.into(), r.right.into(), r.bottom.into());
        self.yarn.step(&YarnInput {
            cursor_x: at.x.into(),
            cursor_y: at.y.into(),
            held,
            just_pressed,
            dt,
            scale,
            work_area,
        });
        let mut image = self.yarn.render(scale as f32, Default::default());
        for pixel in image.data.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let size = (image.width, image.height);
        if self.image.as_ref().is_none_or(|p| p.size != size) {
            self.image = Some(Picture::new(size)?);
        }
        let picture = self.image.as_mut().unwrap();
        picture.fill(&mut image.data.chunks_exact(size.0 as usize * 4));
        let (x, y) = self.yarn.position();
        picture.put(
            &self.window,
            POINT { x: x.round() as i32 - size.0 as i32 / 2, y: y.round() as i32 - size.1 as i32 / 2 },
        )?;
        self.window.show(true);
        Ok(())
    }
}
