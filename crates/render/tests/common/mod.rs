use cat_render::Offscreen;
use std::sync::{Mutex, MutexGuard, PoisonError};

pub struct SharedGpu {
    fast: Option<Offscreen>,
    slow: Option<Offscreen>,
}

impl SharedGpu {
    pub fn fast(&mut self) -> &Offscreen {
        self.fast.get_or_insert_with(|| Offscreen::new().unwrap())
    }

    #[allow(dead_code)]
    pub fn pair(&mut self) -> (&Offscreen, &Offscreen) {
        let fast = self.fast.get_or_insert_with(|| Offscreen::new().unwrap());
        let slow = self.slow.get_or_insert_with(|| Offscreen::with_culling(false).unwrap());
        (fast, slow)
    }
}

/// 软件显卡驱动（CI 上的 lavapipe 和 WARP）同时开多个设备时偶尔会崩溃，所以用到显卡的测试依次运行，并复用管线避免重复编译着色器。
pub fn one_at_a_time() -> MutexGuard<'static, SharedGpu> {
    static GPU: Mutex<SharedGpu> = Mutex::new(SharedGpu { fast: None, slow: None });
    GPU.lock().unwrap_or_else(PoisonError::into_inner)
}
