use super::{window::Overlay, Result};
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
pub const LIMITS: [f64; 3] = [1200., 1600., 2400.];
pub const FIRST: usize = SPEED + LIMITS.len();

pub struct Tray {
    data: NOTIFYICONDATAW,
    pub restart: u32,
}

impl Tray {
    pub fn new(owner: &Overlay) -> Result<Self> {
        // 16 × 16 黑猫，金色眼睛。掩码的高位在左边。
        let rows = [
            0u16, 0x4002, 0x6006, 0x700e, 0x7ffe, 0x7ffe, 0xffff, 0xffff, 0xffff, 0xffff, 0xffff, 0x7ffe, 0x3ffc,
            0x1ff8, 0x07e0, 0,
        ];
        let mask = rows.map(|r| (!r).to_be_bytes());
        let pixels: [u32; 256] = std::array::from_fn(|i| {
            let (x, y) = (i % 16, i / 16);
            if rows[y] & (0x8000 >> x) == 0 {
                0
            } else if matches!(x, 4 | 5 | 10 | 11) && matches!(y, 8 | 9) {
                0xffffca42
            } else {
                0xff393149
            }
        });
        unsafe {
            let icon = CreateIcon(None, 16, 16, 1, 32, mask.as_ptr().cast(), pixels.as_ptr().cast())?;
            let mut data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: owner.hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
                uCallbackMessage: CALLBACK,
                hIcon: icon,
                ..Default::default()
            };
            for (slot, ch) in data.szTip.iter_mut().zip("小猫光标".encode_utf16()) {
                *slot = ch;
            }
            let tray = Self { data, restart: RegisterWindowMessageW(w!("TaskbarCreated")) };
            tray.add()?;
            Ok(tray)
        }
    }
    pub fn add(&self) -> Result<()> {
        if !unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) }.as_bool() {
            return Err("无法添加托盘图标".into());
        }
        Ok(())
    }
    pub fn menu(&self, at: POINT, settings: &Settings, all: &[Character], ball: bool, feeding: bool) -> Result<usize> {
        let item = |menu: HMENU, id: usize, label: &str, on: bool| unsafe {
            AppendMenuW(menu, if on { MF_CHECKED } else { MF_STRING }, id, &HSTRING::from(label))
        };
        unsafe {
            let root = Menu(CreatePopupMenu()?);
            item(root.0, ENABLE, "启用小猫光标", settings.enabled)?;
            item(root.0, FOLLOW, "跟随光标", settings.follow_cursor)?;
            let sub = Menu(CreatePopupMenu()?);
            for (i, c) in all.iter().enumerate() {
                let label = match c.id.as_str() {
                    "midnight" => "午夜黑猫",
                    "marmalade" => "橘猫",
                    "tuxedo" => "奶牛猫",
                    "calico" => "三花猫",
                    "siamese" => "暹罗猫",
                    "smoke" => "烟灰猫",
                    "fox" => "狐狸",
                    "bunny" => "兔子",
                    "bear" => "小熊",
                    "puppy" => "小狗",
                    "santa" => "圣诞猫",
                    "frog" => "青蛙",
                    "hamster" => "仓鼠",
                    _ => &c.name,
                };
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
