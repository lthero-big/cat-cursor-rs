//! 透明、置顶、点击穿透、不抢焦点、不进任务栏的窗口；同时负责接收鼠标输入和快捷键。
use super::Result;
use crate::options::Display;
use std::cell::Cell;
use std::ffi::c_void;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK,
    RID_INPUT, RIM_TYPEMOUSE,
};
use windows::Win32::UI::Shell::NIN_BALLOONUSERCLICK;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("DeskPawOverlay");

/// 窗口过程收到、等待主循环处理的消息。
#[derive(Clone, Copy, Default)]
pub struct Inbox {
    /// 物理按键新按下的次数：左、右、中。
    pub mouse_event: bool,
    pub clicks: [u32; 3],
    pub scroll: f64,
    pub toggles: u32,
    pub display_changed: bool,
    pub settings_changed: bool,
    pub quit: bool,
    pub menu: bool,
    pub studio: bool,
    /// 点了托盘弹出的提示。
    pub balloon: bool,
    pub restart: bool,
}

thread_local! {
    pub static RESTART: Cell<u32> = const { Cell::new(0) };
    /// 再次打开程序时发来的消息，见 [`open_message`]。为 0 时不接受。
    pub static OPEN: Cell<u32> = const { Cell::new(0) };
    pub static INBOX: Cell<Inbox> = Cell::new(Inbox::default());
}

/// 收到 [`open_message`] 后的答复。不认识这条消息的程序会答 0。
pub const OPENED: isize = 0x4450;

/// 请正在运行的程序打开设置窗口。编号随版本和构建变化，其他版本不认识，也就不会答应。
pub fn open_message() -> u32 {
    let build = option_env!("GITHUB_SHA").unwrap_or_default();
    unsafe { RegisterWindowMessageW(&HSTRING::from(format!("DeskPaw.Open.{}.{build}", crate::update::VERSION))) }
}

fn note(change: impl FnOnce(&mut Inbox)) {
    let mut inbox = INBOX.get();
    change(&mut inbox);
    INBOX.set(inbox);
}

pub struct Overlay {
    pub hwnd: HWND,
}

impl Overlay {
    /// 创建窗口，但不显示。
    pub fn new(display: Display, (width, height): (u32, u32)) -> Result<Self> {
        Self::create(display, width, height, CLASS, false)
    }
    pub fn ball() -> Result<Self> {
        Self::create(Display::Layered, 64, 64, w!("DeskPawYarn"), true)
    }
    pub fn food() -> Result<Self> {
        Self::create(Display::Layered, 64, 64, w!("DeskPawFood"), false)
    }

    pub fn interactive(&self, on: bool) -> Result<()> {
        unsafe {
            let style = GetWindowLongW(self.hwnd, GWL_EXSTYLE);
            let flag = WS_EX_TRANSPARENT.0 as i32;
            let next = if on { style & !flag } else { style | flag };
            if next != style && SetWindowLongW(self.hwnd, GWL_EXSTYLE, next) == 0 {
                return Err(windows::core::Error::from_thread().into());
            }
        }
        Ok(())
    }

    fn create(display: Display, width: u32, height: u32, name: PCWSTR, interactive: bool) -> Result<Self> {
        let mut style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if !interactive {
            style |= WS_EX_TRANSPARENT;
        }
        if display == Display::Wgpu {
            // 画面由 DirectComposition 提供，不要系统再准备一张不透明的底图。
            style |= WS_EX_NOREDIRECTIONBITMAP;
        }
        unsafe {
            let instance = GetModuleHandleW(None)?.into();

            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                lpszClassName: name,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(windows::core::Error::from_thread().into());
            }
            let hwnd = CreateWindowExW(
                style,
                name,
                &HSTRING::from(crate::studio::NAME),
                WS_POPUP,
                0,
                0,
                width as i32,
                height as i32,
                None,
                None,
                Some(instance),
                None,
            )?;
            let overlay = Self { hwnd };
            if display == Display::Wgpu {
                // 分层窗口在设置透明度之前不会显示。贴图方式由 UpdateLayeredWindow 设置，两者不能混用。
                SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
            }
            Ok(overlay)
        }
    }

    pub fn show(&self, on: bool) {
        let _ = unsafe { ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
    }

    pub fn raise(&self) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
    }

    pub fn place(&self, at: POINT, (width, height): (u32, u32)) -> Result<()> {
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW;
        Ok(unsafe { SetWindowPos(self.hwnd, None, at.x, at.y, width as i32, height as i32, flags) }?)
    }

    /// 在后台接收鼠标输入。只注册鼠标（用途页 1、用途 2），不注册键盘。
    pub fn listen(&self) -> Result<()> {
        let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: self.hwnd };
        Ok(unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) }?)
    }

    pub fn register_hotkey(&self) -> Result<()> {
        let keys = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
        Ok(unsafe { RegisterHotKey(Some(self.hwnd), 1, keys, u32::from(b'C')) }?)
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

extern "system" fn on_message(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        super::tray::CALLBACK if lparam.0 as u32 == WM_LBUTTONDBLCLK => note(|i| i.studio = true),
        super::tray::CALLBACK if lparam.0 as u32 == WM_RBUTTONUP => note(|i| i.menu = true),
        super::tray::CALLBACK if lparam.0 as u32 == NIN_BALLOONUSERCLICK => note(|i| i.balloon = true),
        m if m >= 0xc000 && m == RESTART.get() => note(|i| i.restart = true),
        m if m >= 0xc000 && m == OPEN.get() => {
            note(|i| i.studio = true);
            return LRESULT(OPENED);
        }
        WM_INPUT => read_mouse(lparam),
        WM_HOTKEY => note(|i| i.toggles += 1),
        WM_DISPLAYCHANGE => note(|i| i.display_changed = true),
        WM_SETTINGCHANGE | WM_THEMECHANGED => note(|i| i.settings_changed = true),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST if unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT.0 != 0 => {
            return LRESULT(HTTRANSPARENT as isize)
        }
        // 大小由主循环按猫所在的屏幕计算，不用系统建议的大小。
        WM_DPICHANGED => {
            note(|i| i.display_changed = true);
            return LRESULT(0);
        }
        WM_CLOSE => {
            note(|i| i.quit = true);
            return LRESULT(0);
        }
        // 注销或关机：这条消息返回后进程随时会被结束，所以立即恢复。
        WM_ENDSESSION if wparam.0 != 0 => {
            super::pointer::restore();
            note(|i| i.quit = true);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn read_mouse(lparam: LPARAM) {
    let mut raw = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            HRAWINPUT(lparam.0 as *mut c_void),
            RID_INPUT,
            Some((&raw mut raw).cast()),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX || read == 0 || raw.header.dwType != RIM_TYPEMOUSE.0 {
        return;
    }
    let buttons = unsafe { raw.data.mouse.Anonymous.Anonymous };
    let has = |flag: u32| u32::from(buttons.usButtonFlags) & flag != 0;
    note(|i| {
        i.mouse_event = true;
        for (count, flag) in i.clicks.iter_mut().zip([
            RI_MOUSE_LEFT_BUTTON_DOWN,
            RI_MOUSE_RIGHT_BUTTON_DOWN,
            RI_MOUSE_MIDDLE_BUTTON_DOWN,
        ]) {
            *count += u32::from(has(flag));
        }
        if has(RI_MOUSE_WHEEL) {
            i.scroll += f64::from(buttons.usButtonData as i16) / f64::from(WHEEL_DELTA);
        }
    });
}
