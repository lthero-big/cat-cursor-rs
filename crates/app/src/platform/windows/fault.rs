//! 自动测试用：人为制造故障。不设置 `DESKPAW_FAULT` 时什么也不做。
//!
//! | 值 | 故障 |
//! |---|---|
//! | `studio-error` | 设置窗口启动时返回错误 |
//! | `studio-panic` | 设置窗口启动时 panic |
//! | `studio-gpu` | 设置窗口打不开显卡 |
//! | `studio-lost` | 设置窗口显示后丢失显卡设备 |
//! | `prop-windows` | 食物、脚印窗口创建失败 |
//! | `props` | 喂食、扔球时工作区不可用 |
//! | `display` | 小猫丢失显卡设备，且前三次重建失败 |
//! | `pet-menu-error` | 自绘宠物右键菜单创建失败，测试退回系统菜单 |
//! | `autostart-error` | 开机自动启动写入或删除注册表失败 |
//! | `startup-display` | 开机启动时显示设备前两次未就绪，随后恢复 |
//! | `startup-tray` | 开机启动时托盘前两次未就绪，随后恢复 |
use super::{present::Presenter, Result};
use std::sync::atomic::{AtomicU32, Ordering};

pub fn on(name: &str) -> bool {
    std::env::var_os("DESKPAW_FAULT").is_some_and(|v| v == name)
}

/// 模拟开机启动时显示设备或任务栏前几次未就绪，随后恢复。
pub fn startup_not_ready(name: &str, times: u32) -> bool {
    if !on(name) {
        return false;
    }
    static DISPLAY_HITS: AtomicU32 = AtomicU32::new(0);
    static TRAY_HITS: AtomicU32 = AtomicU32::new(0);
    let counter = match name {
        "startup-display" => &DISPLAY_HITS,
        "startup-tray" => &TRAY_HITS,
        _ => return false,
    };
    counter.fetch_add(1, Ordering::Relaxed) < times
}

/// 小猫显示部分的故障。
pub struct Display {
    lose: bool,
    failures: u32,
}

impl Display {
    pub fn new() -> Self {
        let on = on("display");
        Self { lose: on, failures: if on { 3 } else { 0 } }
    }

    pub fn lose(&mut self, presenter: &Presenter) {
        if std::mem::take(&mut self.lose) {
            presenter.lose();
        }
    }

    pub fn rebuild(&mut self) -> Result<()> {
        if self.failures > 0 {
            self.failures -= 1;
            return Err("测试：重建失败".into());
        }
        Ok(())
    }
}
