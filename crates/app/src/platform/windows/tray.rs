use super::{window::Overlay, Result};
use crate::update::{Status, VERSION};
use cat_core::Character;
use cat_settings::Settings;
use windows::core::{w, HSTRING};
use windows::Win32::{
    Foundation::POINT,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const CALLBACK: u32 = WM_APP + 1;
pub const ENABLE: usize = 1;
pub const AUDIO: usize = 2;
pub const BALL: usize = 3;
pub const EXIT: usize = 4;
pub const FOLLOW: usize = 5;
pub const RANDOM: usize = 6;
pub const RESET: usize = 7;
pub const FEED: usize = 8;
pub const KEYBOARD: usize = 9;
pub const BAT: usize = 10;
pub const SLEEP: usize = 11;
pub const FALL: usize = SLEEP + WAITS.len();
pub const SPEED: usize = FALL + WAITS.len();
pub const WAITS: [f64; 6] = [0., 1., 1.5, 2.5, 3.5, 5.];
pub use crate::studio::LIMITS;
pub const STUDIO: usize = SPEED + LIMITS.len();
pub const UPDATE: usize = STUDIO + 1;
pub const AUTO_UPDATE: usize = STUDIO + 2;
pub const IDLE_MOVES: usize = STUDIO + 3;
pub const FIRST: usize = STUDIO + 4;

// 防止托盘命令编号落进区间匹配（BAT..STUDIO 或 FIRST..）导致误触发或闪退。
const _: () = {
    assert!(IDLE_MOVES >= STUDIO);
    assert!(IDLE_MOVES < FIRST);
    assert!(AUTO_UPDATE < IDLE_MOVES);
};

pub struct Tray {
    data: NOTIFYICONDATAW,
    pub restart: u32,
}

impl Tray {
    pub fn new(owner: &Overlay) -> Result<Self> {
        let pixels = crate::studio::icon_pixels();
        let mask = [0xffu8; 128];
        unsafe {
            let icon = CreateIcon(None, 32, 32, 1, 32, mask.as_ptr().cast(), pixels.as_ptr().cast())?;
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: owner.hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
                uCallbackMessage: CALLBACK,
                hIcon: icon,
                ..Default::default()
            };
            for (slot, ch) in data.szTip.iter_mut().zip(crate::studio::NAME.encode_utf16()) {
                *slot = ch;
            }
            let tray = Self { data, restart: RegisterWindowMessageW(w!("TaskbarCreated")) };
            tray.add()?;
            Ok(tray)
        }
    }
    pub fn icon(&self) -> HICON {
        self.data.hIcon
    }
    pub fn add(&self) -> Result<()> {
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) }.as_bool() {
            return Err("无法添加托盘图标".into());
        }
        Ok(())
    }
    /// 在托盘旁弹出一条提示。全屏或勿扰时由系统决定是否显示。
    pub fn notify(&self, text: &str) {
        let mut data = self.data;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
        // 末尾留一个 0
        let fill = |slots: &mut [u16], text: &str| {
            let last = slots.len() - 1;
            slots[..last].iter_mut().zip(text.encode_utf16()).for_each(|(slot, c)| *slot = c);
        };
        fill(&mut data.szInfoTitle, crate::studio::NAME);
        fill(&mut data.szInfo, text);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }
    pub fn menu(
        &self,
        at: POINT,
        settings: &Settings,
        all: &[Character],
        ball: bool,
        feeding: bool,
        update: &Status,
    ) -> Result<usize> {
        let item = |menu: HMENU, id: usize, label: &str, on: bool| unsafe {
            AppendMenuW(menu, if on { MF_CHECKED } else { MF_STRING }, id, &HSTRING::from(label))
        };
        unsafe {
            let root = Menu(CreatePopupMenu()?);
            item(root.0, STUDIO, "设置…", false)?;
            item(root.0, ENABLE, "启用桌宠", settings.enabled)?;
            item(root.0, FOLLOW, "跟随光标", settings.follow_cursor)?;
            let sub = Menu(CreatePopupMenu()?);
            for (i, c) in all.iter().enumerate() {
                let label = crate::studio::name(c);
                item(sub.0, FIRST + i, label, c.id == settings.selected)?;
            }
            AppendMenuW(root.0, MF_POPUP, sub.0 .0 as usize, w!("切换角色"))?;
            std::mem::forget(sub);
            let can_dress =
                all.iter().any(|c| c.id == settings.selected && matches!(c.look, cat_core::Look::Quadruped(_)));
            let dress = if can_dress { MF_STRING } else { MF_GRAYED };
            AppendMenuW(root.0, dress, RANDOM, w!("随机换装"))?;
            AppendMenuW(root.0, dress, RESET, w!("脱下全部"))?;
            AppendMenuW(root.0, if settings.enabled && !feeding { MF_STRING } else { MF_GRAYED }, FEED, w!("喂食"))?;
            AppendMenuW(
                root.0,
                if settings.enabled { MF_STRING } else { MF_GRAYED },
                BALL,
                if ball { w!("收起毛线球") } else { w!("扔出毛线球") },
            )?;
            item(root.0, AUDIO, "音效", settings.sounds)?;
            item(root.0, KEYBOARD, "键盘互动", settings.keyboard_interact)?;
            item(root.0, BAT, "闲时扒拉光标", settings.bat_cursor)?;
            item(root.0, IDLE_MOVES, "闲置小动作", settings.idle_moves)?;
            for (base, label, value) in
                [(SLEEP, "睡醒后多久追光标", settings.sleep_wait), (FALL, "晕倒醒来后多久追光标", settings.fall_wait)]
            {
                let menu = Menu(CreatePopupMenu()?);
                for (i, seconds) in WAITS.into_iter().enumerate() {
                    item(menu.0, base + i, &format!("{seconds} 秒"), value == seconds)?;
                }
                AppendMenuW(root.0, MF_POPUP, menu.0 .0 as usize, &HSTRING::from(label))?;
                std::mem::forget(menu);
            }
            let speed = Menu(CreatePopupMenu()?);
            for (i, label) in ["慢 · 1200", "中 · 1600", "快 · 2400"].iter().enumerate() {
                item(speed.0, SPEED + i, label, settings.chase_limit == LIMITS[i])?;
            }
            AppendMenuW(root.0, MF_POPUP, speed.0 .0 as usize, w!("醒后追光标速度"))?;
            std::mem::forget(speed);
            AppendMenuW(root.0, MF_SEPARATOR, 0, None)?;
            let (label, enabled) = update.menu();
            let state = if enabled { MF_STRING } else { MF_GRAYED };
            AppendMenuW(root.0, state, UPDATE, &HSTRING::from(label))?;
            if *update != Status::Off {
                item(root.0, AUTO_UPDATE, "自动更新", settings.auto_update)?;
            }
            AppendMenuW(root.0, MF_GRAYED, 0, &HSTRING::from(format!("当前版本 {VERSION}")))?;
            AppendMenuW(root.0, MF_SEPARATOR, 0, None)?;
            item(root.0, EXIT, "退出", false)?;
            let hwnd = self.data.hWnd;
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenu(root.0, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, None, hwnd, None);
            let _ = PostMessageW(Some(hwnd), WM_NULL, Default::default(), Default::default());
            Ok(cmd.0 as usize)
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}
struct Menu(HMENU);
impl Drop for Menu {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.0) };
    }
}
