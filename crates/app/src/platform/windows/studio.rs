//! A separate message queue keeps preview readback off the overlay thread.
use super::{desktop, scale_at, Result};
use crate::studio::{Action, Edit, Studio, NAME};
use cat_settings::Settings;
use std::{
    sync::mpsc::{channel, Receiver, Sender},
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Input::{
                Ime::{ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow, CFS_POINT, COMPOSITIONFORM},
                KeyboardAndMouse::{ReleaseCapture, SetCapture},
            },
            WindowsAndMessaging::*,
        },
    },
};

enum Request {
    Focus,
    Sync(Settings),
}
struct Session {
    send: Sender<Request>,
    events: Receiver<Edit>,
}
#[derive(Default)]
pub struct Host(Option<Session>);
impl Host {
    pub fn open(&mut self, settings: &Settings, at: POINT, icon: HICON) {
        if self.0.as_ref().is_some_and(|s| s.send.send(Request::Focus).is_ok()) {
            return;
        }
        let (send, requests) = channel();
        let (tx, events) = channel();
        let settings = settings.clone();
        let icon = icon.0 as usize;
        self.0 = Some(Session { send, events });
        std::thread::spawn(move || {
            if let Err(e) = run(settings, at, HICON(icon as _), requests, tx) {
                super::report(&format!("设置窗口：{e}"))
            }
        });
    }
    pub fn sync(&self, s: &Settings) {
        if let Some(session) = &self.0 {
            let _ = session.send.send(Request::Sync(s.clone()));
        }
    }
    pub fn next(&mut self) -> Option<Edit> {
        match self.0.as_ref()?.events.try_recv() {
            Ok(e) => Some(e),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.0 = None;
                None
            }
            _ => None,
        }
    }
}

extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let r = &*(l.0 as *const RECT);
                let middle = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
                if let Ok(work) = desktop::work_area(middle) {
                    let (w, h) = fit((r.right - r.left) as f64 / 960., work);
                    let x = r.left.min(work.right - w).max(work.left);
                    let y = r.top.min(work.bottom - h).max(work.top);
                    let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}
/// 按缩放比例算出窗口大小，屏幕放不下时等比缩小。
fn fit(scale: f64, work: RECT) -> (i32, i32) {
    let w = (960. * scale).round() as i32;
    let w = w.min(work.right - work.left).min((work.bottom - work.top) * 3 / 2);
    (w, (w * 2 + 1) / 3) // 与 `Studio` 的画面大小逐像素对应
}
struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}
fn run(s: Settings, at: POINT, icon: HICON, requests: Receiver<Request>, events: Sender<Edit>) -> Result<()> {
    let work = desktop::work_area(at)?;
    let (width, height) = fit(scale_at(at), work);
    let mut ui = Studio::new(s, width as f32 / 960.)?;
    let class = w!("CatCursorStudio");
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class,
            hIcon: icon,
            hCursor: LoadCursorW(None, IDC_HAND)?,
            ..Default::default()
        };
        // Class remains registered for subsequent opens. The tray owns its icon.
        RegisterClassW(&wc);
        let window = Window(CreateWindowExW(
            WS_EX_APPWINDOW,
            class,
            &HSTRING::from(NAME),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            (work.left + work.right - width) / 2,
            (work.top + work.bottom - height) / 2,
            width,
            height,
            None,
            None,
            Some(instance),
            None,
        )?);
        let hwnd = window.0;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let start = Instant::now();
        let mut next = start;
        let mut dirty = true;
        let mut pixels = Vec::new();
        let mut wheel = 0;
        loop {
            let wait = next.saturating_duration_since(Instant::now()).as_millis() as u32 + 1;
            MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            for request in requests.try_iter() {
                match request {
                    Request::Focus => {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                        let _ = SetForegroundWindow(hwnd);
                    }
                    Request::Sync(s) => ui.sync(s),
                }
                dirty = true;
            }
            let mut msg = MSG::default();
            let mut area = RECT::default();
            GetClientRect(hwnd, &mut area)?;
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let x = msg.lParam.0 as i16 as i32 * 960 / area.right.max(1);
                let y = (msg.lParam.0 >> 16) as i16 as i32 * 640 / area.bottom.max(1);
                match msg.message {
                    WM_CAPTURECHANGED | WM_CANCELMODE => ui.release(),
                    WM_QUIT | WM_CLOSE => return Ok(()),
                    WM_MOUSEWHEEL => {
                        // 触摸板一次只滚一小段，攒够一格再动
                        wheel += (msg.wParam.0 >> 16) as i16 as i32;
                        if wheel / 120 != 0 {
                            ui.wheel(-(wheel / 120));
                            wheel %= 120;
                            dirty = true;
                        }
                    }
                    WM_CHAR => {
                        if let Some(e) = char::from_u32(msg.wParam.0 as u32).and_then(|c| ui.typed(c)) {
                            if events.send(e).is_err() {
                                return Ok(());
                            }
                        }
                        dirty = true;
                    }
                    WM_LBUTTONDOWN if y < 68 && (x < 316 || (650..896).contains(&x)) => {
                        let at = LPARAM(((msg.pt.y as u16 as isize) << 16) | msg.pt.x as u16 as isize);
                        let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(at));
                    }
                    WM_LBUTTONUP => {
                        ui.release();
                        let _ = ReleaseCapture();
                    }
                    WM_LBUTTONDOWN | WM_MOUSEMOVE => {
                        let down = msg.message == WM_LBUTTONDOWN;
                        if down {
                            SetCapture(hwnd);
                            dirty = true
                        }
                        if let Some(e) = ui.input(x, y, down) {
                            if e.0 == Action::Close || events.send(e).is_err() {
                                return Ok(());
                            }
                            dirty = true;
                        }
                    }
                    _ => {
                        if msg.message == WM_PAINT {
                            ui.expose();
                            dirty = true
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if !dirty && Instant::now() < next {
                continue;
            }
            next = (next + Duration::from_millis(33)).max(Instant::now());
            if IsIconic(hwnd).as_bool() {
                continue;
            }
            dirty = false;
            ui.resize(area.right as f32 / 960.);
            if let Some((x, y)) = ui.caret() {
                let at = POINT { x: x * area.right / 960, y: y * area.right / 960 };
                let ime = ImmGetContext(hwnd);
                let form = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: at, ..Default::default() };
                let _ = ImmSetCompositionWindow(ime, &form);
                let _ = ImmReleaseContext(hwnd, ime);
            }
            let (x, y, frame) = ui.frame(start.elapsed().as_secs_f32());
            let (w, h) = (frame.width() as i32, frame.height() as i32);
            pixels.clear();
            pixels.extend_from_slice(frame.data());
            for px in pixels.chunks_exact_mut(4) {
                px.swap(0, 2)
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = GetDC(Some(hwnd));
            StretchDIBits(dc, x, y, w, h, 0, 0, w, h, Some(pixels.as_ptr().cast()), &info, DIB_RGB_COLORS, SRCCOPY);
            ReleaseDC(Some(hwnd), dc);
        }
    }
}
