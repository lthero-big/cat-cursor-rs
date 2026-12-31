use std::sync::{Mutex, MutexGuard, PoisonError};

/// 软件显卡驱动（CI 上的 lavapipe 和 WARP）同时开多个设备时偶尔会崩溃，所以用到显卡的测试依次运行。
pub fn one_at_a_time() -> MutexGuard<'static, ()> {
    static GPU: Mutex<()> = Mutex::new(());
    GPU.lock().unwrap_or_else(PoisonError::into_inner)
}
