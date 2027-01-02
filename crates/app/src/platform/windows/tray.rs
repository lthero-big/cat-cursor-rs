use super::{fault, log, window::Overlay, Result};
use windows::core::{w, HSTRING};
use windows::Win32::{
    Foundation::POINT,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const CALLBACK: u32 = WM_APP + 1;
pub use crate::menu::*;

pub struct Tray {
    data: NOTIFYICONDATAW,
    pub restart: u32,
    added: bool,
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
            let mut tray = Self { data, restart: RegisterWindowMessageW(w!("TaskbarCreated")), added: false };
            if !tray.try_add() {
                log("托盘图标暂未就绪，稍后重试");
            }
            Ok(tray)
        }
    }
    pub fn icon(&self) -> HICON {
        self.data.hIcon
    }
    pub fn is_added(&self) -> bool {
        self.added
    }
    pub fn try_add(&mut self) -> bool {
        if fault::startup_not_ready("startup-tray", 2) {
            return false;
        }
        if unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) }.as_bool() {
            self.added = true;
            true
        } else {
            false
        }
    }
    /// 任务栏重启（`TaskbarCreated`）后重新注册托盘图标，失败不致命，留待主循环重试。
    pub fn readd(&mut self) {
        self.added = false;
        if !self.try_add() {
            log("重新添加托盘图标暂未就绪，稍后重试");
        }
    }
    /// 在托盘旁弹出一条提示。全屏或勿扰时由系统决定是否显示。
    pub fn notify(&self, text: &str) {
        if !self.added {
            return;
        }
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
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let _ = Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
            let _ = DestroyIcon(self.data.hIcon);
        }
    }
}

// TrackPopupMenu 会运行嵌套消息循环。菜单和它的临时所有者必须在同一线程创建，
// 让主窗口继续处理输入、绘制动画。关闭后只传回命令编号。
pub fn popup(at: POINT, menu: Menu, content: Option<&str>) -> windows::core::Result<usize> {
    unsafe {
        let root = build_menu(menu, content)?;
        let owner = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("STATIC"),
            None,
            WS_POPUP,
            at.x,
            at.y,
            0,
            0,
            None,
            None,
            None,
            None,
        )?;
        let _ = SetForegroundWindow(owner);
        let cmd = TrackPopupMenu(root.0, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, at.x, at.y, None, owner, None);
        let _ = DestroyWindow(owner);
        Ok(cmd.0 as usize)
    }
}
struct Popup(HMENU);
impl Drop for Popup {
    fn drop(&mut self) {
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

fn build_menu(menu: Menu, content: Option<&str>) -> windows::core::Result<Popup> {
    unsafe {
        let root = Popup(CreatePopupMenu()?);
        for (id, label, on, active) in menu.items() {
            if id == EXIT {
                if let Some(title) = content {
                    AppendMenuW(root.0, MF_STRING, CONTENT, &HSTRING::from(title))?;
                }
            }
            let flags = if !active {
                MF_GRAYED
            } else if on {
                MF_CHECKED
            } else {
                MF_STRING
            };
            AppendMenuW(root.0, flags, id, &HSTRING::from(label))?;
        }
        Ok(root)
    }
}

#[test]
fn native_tray_commands_round_trip_with_both_optional_rows() {
    for flags in 0u8..64 {
        let menu = Menu {
            pet: false,
            enabled: flags & 1 != 0,
            follow: flags & 2 != 0,
            ball: flags & 4 != 0,
            feeding: flags & 8 != 0,
            dress: true,
            ready: flags & 16 != 0,
        };
        let content = (flags & 32 != 0).then_some("更新内容");
        let popup = build_menu(menu, content).unwrap();
        let mut ids = vec![STUDIO, ENABLE, FOLLOW, FEED, BALL];
        if menu.ready {
            ids.push(UPDATE);
        }
        if content.is_some() {
            ids.push(CONTENT);
        }
        ids.push(EXIT);
        unsafe {
            assert_eq!(GetMenuItemCount(Some(popup.0)), ids.len() as i32);
            for (row, id) in ids.into_iter().enumerate() {
                assert_eq!(GetMenuItemID(popup.0, row as i32), id as u32);
            }
        }
    }
}
