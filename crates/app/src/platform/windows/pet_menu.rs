//! 自绘宠物右键菜单的 Windows 分层窗口宿主。
//!
//! 独立线程驱动消息循环与短过渡动画，不阻塞主线程的宠物渲染；
//! 关闭后立即销毁窗口并释放位图与字体，不留常驻开销；
//! 创建失败时自动退回原生 `tray::popup`。
use super::{desktop, fault, log, pointer, present::Picture, scale_at, tray, Result};
use crate::menu::Menu;
use crate::pet_menu::{self, Event, PetMenu, Rect, Transition};
use std::cell::Cell;
use std::sync::{
    atomic::{AtomicBool, AtomicIsize, Ordering},
    mpsc::{self, Receiver, Sender, TryRecvError},
    Arc, Mutex,
};
use std::time::Instant;
use windows::core::{w, PCWSTR};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{
            SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_RETURN,
            VK_SPACE, VK_UP,
        },
        WindowsAndMessaging::*,
    },
};

pub const CLASS: PCWSTR = w!("DeskPawPetMenu");
const WM_APP_CONTROL: u32 = WM_APP + 20;
const WM_MOUSELEAVE: u32 = 0x02A3;

struct Shared {
    hwnd: AtomicIsize,
    cancelled: AtomicBool,
    custom_active: AtomicBool,
    card_rect: Mutex<Option<Rect>>,
}

impl Shared {
    fn new() -> Self {
        Self {
            hwnd: AtomicIsize::new(0),
            cancelled: AtomicBool::new(false),
            custom_active: AtomicBool::new(false),
            card_rect: Mutex::new(None),
        }
    }

    fn post_control(&self, immediate: bool) {
        if immediate {
            self.cancelled.store(true, Ordering::SeqCst);
        }
        let raw = self.hwnd.load(Ordering::SeqCst);
        if raw != 0 {
            let hwnd = HWND(raw as *mut _);
            let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_CONTROL, WPARAM(usize::from(immediate)), LPARAM(0)) };
        }
    }
}

/// 一次打开的宠物右键菜单会话；销毁时自动确保窗口关闭、资源释放。
pub struct Session {
    shared: Arc<Shared>,
    result: Receiver<usize>,
    delivered: bool,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    pub fn open(anchor: POINT, feet: POINT, pet_scale: f64, menu: Menu) -> Result<Self> {
        let shared = Arc::new(Shared::new());
        let shared_bg = Arc::clone(&shared);
        let (tx, result) = mpsc::channel();
        let thread = std::thread::Builder::new().name("pet-menu".into()).spawn(move || {
            let run = || run_custom(anchor, feet, pet_scale, menu, &shared_bg, &tx);
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
                .unwrap_or_else(|_| Err("程序内部错误".into()));
            if let Err(e) = outcome {
                shared_bg.custom_active.store(false, Ordering::SeqCst);
                shared_bg.hwnd.store(0, Ordering::SeqCst);
                if !shared_bg.cancelled.load(Ordering::SeqCst) {
                    log(&format!("自绘宠物菜单创建失败（{e}），退回系统菜单"));
                    let cmd = tray::popup(anchor, menu, None).unwrap_or_else(|err| {
                        log(&format!("无法打开系统菜单：{err}"));
                        0
                    });
                    let _ = tx.send(cmd);
                } else {
                    let _ = tx.send(0);
                }
            }
        })?;
        Ok(Self { shared, result, delivered: false, thread: Some(thread) })
    }

    /// 取出用户选中的命令（点击后即刻送达，无需等待淡出动画结束）。
    pub fn take_command(&mut self) -> Option<usize> {
        if self.delivered {
            return None;
        }
        match self.result.try_recv() {
            Ok(cmd) => {
                self.delivered = true;
                Some(cmd)
            }
            Err(TryRecvError::Disconnected) => {
                self.delivered = true;
                Some(0)
            }
            Err(TryRecvError::Empty) => None,
        }
    }

    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(|t| t.is_finished())
    }

    /// 点在自绘卡片外部时关闭菜单（覆盖点在 WS_EX_NOACTIVATE 宠物窗口上的场景）。
    pub fn dismiss_if_outside(&self, at: POINT) {
        if !self.shared.custom_active.load(Ordering::SeqCst) {
            return;
        }
        let inside = self.shared.card_rect.lock().ok().and_then(|g| *g).is_some_and(|r| r.contains(at.x, at.y));
        if !inside {
            self.shared.post_control(false);
        }
    }

    /// 立即无残影关闭（用于快速连续右键、停用宠物、切换跟随、显示器变化或程序退出）。
    pub fn close_immediate(&mut self) {
        self.shared.post_control(true);
        if let Some(thread) = self.thread.take() {
            // 仅在自绘菜单线程时等待立即销毁，避免原生退回菜单阻塞主循环。
            if self.shared.custom_active.load(Ordering::SeqCst) || self.shared.hwnd.load(Ordering::SeqCst) != 0 {
                let _ = thread.join();
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shared.post_control(true);
    }
}

#[derive(Clone, Copy)]
struct WndState {
    card_local: Rect,
    closing: bool,
    over_active: bool,
    deactivated: bool,
    display_changed: bool,
    close_now: bool,
    dismiss: bool,
    hand: HCURSOR,
    arrow: HCURSOR,
}

impl WndState {
    const fn empty() -> Self {
        Self {
            card_local: Rect::new(0, 0, 0, 0),
            closing: false,
            over_active: false,
            deactivated: false,
            display_changed: false,
            close_now: false,
            dismiss: false,
            hand: HCURSOR(std::ptr::null_mut()),
            arrow: HCURSOR(std::ptr::null_mut()),
        }
    }
}

thread_local! {
    static STATE: Cell<WndState> = const { Cell::new(WndState::empty()) };
}

fn update_state(f: impl FnOnce(&mut WndState)) {
    let mut s = STATE.get();
    f(&mut s);
    STATE.set(s);
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCHITTEST => {
                let s = STATE.get();
                if s.closing {
                    return LRESULT(HTTRANSPARENT as isize);
                }
                let mut pt = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut pt);
                if s.card_local.contains(pt.x, pt.y) {
                    LRESULT(HTCLIENT as isize)
                } else {
                    LRESULT(HTTRANSPARENT as isize)
                }
            }
            WM_SETCURSOR => {
                if (lparam.0 & 0xffff) as u32 == HTCLIENT {
                    let s = STATE.get();
                    // 隐藏系统箭头时 OCR_NORMAL 可能不可见，IDC_HAND 始终保持可见。
                    let cursor = if s.over_active || pointer::is_replaced() { s.hand } else { s.arrow };
                    SetCursor(Some(cursor));
                    return LRESULT(1);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_ACTIVATE => {
                if (wparam.0 & 0xffff) as u32 == WA_INACTIVE {
                    update_state(|s| s.deactivated = true);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KILLFOCUS | WM_CANCELMODE => {
                update_state(|s| s.deactivated = true);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                update_state(|s| s.display_changed = true);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_APP_CONTROL => {
                if wparam.0 != 0 {
                    update_state(|s| s.close_now = true);
                } else {
                    update_state(|s| s.dismiss = true);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                update_state(|s| s.close_now = true);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

struct OwnedWindow {
    hwnd: HWND,
    shared: Arc<Shared>,
}

impl Drop for OwnedWindow {
    fn drop(&mut self) {
        self.shared.custom_active.store(false, Ordering::SeqCst);
        self.shared.hwnd.store(0, Ordering::SeqCst);
        if let Ok(mut g) = self.shared.card_rect.lock() {
            *g = None;
        }
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn animations_enabled() -> bool {
    let mut client: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut client).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    if ok && client == 0 {
        return false;
    }
    let mut menu_anim: i32 = 1;
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETMENUANIMATION,
            0,
            Some((&raw mut menu_anim).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    !(ok && menu_anim == 0)
}

fn cursor_is_hidden_by_os() -> bool {
    let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    unsafe { GetCursorInfo(&mut info).is_ok() && (info.flags.0 & CURSOR_SHOWING.0) == 0 }
}

fn upload_pixmap(picture: &mut Picture, pixmap: &tiny_skia::Pixmap, scratch: &mut Vec<u8>) {
    scratch.clear();
    scratch.extend_from_slice(pixmap.data());
    for px in scratch.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let stride = pixmap.width() as usize * 4;
    picture.fill(&mut scratch.chunks_exact(stride));
}

fn run_custom(
    anchor: POINT,
    feet: POINT,
    pet_scale: f64,
    menu: Menu,
    shared: &Arc<Shared>,
    tx: &Sender<usize>,
) -> Result<()> {
    if fault::on("pet-menu-error") {
        return Err("测试：自绘宠物菜单创建失败".into());
    }
    if shared.cancelled.load(Ordering::SeqCst) {
        let _ = tx.send(0);
        return Ok(());
    }

    let dpi = scale_at(anchor) as f32;
    let work_rc = desktop::work_area(anchor)?;
    let work = Rect::new(work_rc.left, work_rc.top, work_rc.right - work_rc.left, work_rc.bottom - work_rc.top);

    let mut ui = PetMenu::new(menu, dpi)?;
    if shared.cancelled.load(Ordering::SeqCst) {
        let _ = tx.send(0);
        return Ok(());
    }

    let pet_rect = pet_menu::pet_bounds((feet.x, feet.y), pet_scale);
    let placed =
        pet_menu::place_menu(ui.card_size_px(), ui.shadow_margins(), pet_rect, (anchor.x, anchor.y), work, dpi);

    let win_size = ui.window_size();
    let mut picture = Picture::new(win_size)?;
    let mut scratch = Vec::with_capacity((win_size.0 * win_size.1 * 4) as usize);
    let first_pixmap = ui.render();
    upload_pixmap(&mut picture, &first_pixmap, &mut scratch);

    let hand = unsafe { LoadCursorW(None, IDC_HAND) }?;
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }?;
    STATE.set(WndState {
        card_local: ui.card_rect_local(),
        closing: false,
        over_active: false,
        deactivated: false,
        display_changed: false,
        close_now: false,
        dismiss: false,
        hand,
        arrow,
    });

    let window = unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: CLASS,
            hCursor: hand,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            None,
            WS_POPUP,
            placed.window_pos.0,
            placed.window_pos.1,
            win_size.0 as i32,
            win_size.1 as i32,
            None,
            None,
            Some(instance),
            None,
        )?;
        OwnedWindow { hwnd, shared: Arc::clone(shared) }
    };
    let hwnd = window.hwnd;
    shared.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
    if let Ok(mut g) = shared.card_rect.lock() {
        *g = Some(placed.card_rect);
    }

    let mut transition = Transition::open(animations_enabled());
    let (init_alpha, init_off) = transition.frame(placed.side, dpi);
    picture.put_alpha_hwnd(
        hwnd,
        POINT { x: placed.window_pos.0 + init_off.0, y: placed.window_pos.1 + init_off.1 },
        init_alpha,
    )?;

    if shared.cancelled.load(Ordering::SeqCst) {
        let _ = tx.send(0);
        return Ok(());
    }

    shared.custom_active.store(true, Ordering::SeqCst);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
    // 忽略窗口刚创建显示时的初始失活抖动。
    update_state(|s| s.deactivated = false);

    let mut sent = false;
    let mut send_once = |cmd: usize| {
        if !sent {
            sent = true;
            let _ = tx.send(cmd);
        }
    };
    let mut tracking_leave = false;
    let mut dirty = false;
    let mut last_tick = Instant::now();

    let start_close = |transition: &mut Transition, last_tick: &mut Instant| {
        if !transition.closing {
            transition.begin_close();
            *last_tick = Instant::now();
            update_state(|s| s.closing = true);
            shared.custom_active.store(false, Ordering::SeqCst);
        }
    };

    loop {
        let wait_ms = if transition.is_animating() { 8 } else { u32::MAX };
        unsafe {
            MsgWaitForMultipleObjectsEx(None, wait_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }

        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            match msg.message {
                WM_QUIT => {
                    send_once(0);
                    return Ok(());
                }
                WM_MOUSEMOVE if !transition.closing => {
                    let x = msg.lParam.0 as i16 as i32;
                    let y = (msg.lParam.0 >> 16) as i16 as i32;
                    if !tracking_leave {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        tracking_leave = unsafe { TrackMouseEvent(&mut tme) }.is_ok();
                    }
                    dirty |= ui.on_mouse_move(x, y);
                    let hidden = cursor_is_hidden_by_os();
                    dirty |= ui.set_cursor_hint(hidden.then_some((x, y)));
                    let over = ui.is_over_active_item(x, y);
                    let prev = STATE.get().over_active;
                    if over != prev {
                        update_state(|s| s.over_active = over);
                        unsafe {
                            let cursor = if over || pointer::is_replaced() { hand } else { arrow };
                            SetCursor(Some(cursor));
                        }
                    }
                }
                WM_MOUSELEAVE if !transition.closing => {
                    tracking_leave = false;
                    dirty |= ui.on_mouse_leave();
                    update_state(|s| s.over_active = false);
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN if !transition.closing => {
                    let x = msg.lParam.0 as i16 as i32;
                    let y = (msg.lParam.0 >> 16) as i16 as i32;
                    match ui.on_mouse_down(x, y) {
                        Event::Redraw => dirty = true,
                        Event::Dismiss => {
                            send_once(0);
                            start_close(&mut transition, &mut last_tick);
                        }
                        Event::Trigger(cmd) => {
                            send_once(cmd);
                            start_close(&mut transition, &mut last_tick);
                        }
                        Event::None => {}
                    }
                }
                WM_LBUTTONUP | WM_RBUTTONUP if !transition.closing => {
                    let x = msg.lParam.0 as i16 as i32;
                    let y = (msg.lParam.0 >> 16) as i16 as i32;
                    if let Event::Trigger(cmd) = ui.on_mouse_up(x, y) {
                        send_once(cmd);
                        start_close(&mut transition, &mut last_tick);
                    }
                }
                WM_KEYDOWN if !transition.closing => {
                    let vk = msg.wParam.0 as u16;
                    if vk == VK_ESCAPE.0 {
                        send_once(0);
                        start_close(&mut transition, &mut last_tick);
                    } else if vk == VK_DOWN.0 {
                        dirty |= ui.move_focus(1);
                    } else if vk == VK_UP.0 {
                        dirty |= ui.move_focus(-1);
                    } else if vk == VK_HOME.0 {
                        dirty |= ui.focus_edge(false);
                    } else if vk == VK_END.0 {
                        dirty |= ui.focus_edge(true);
                    } else if vk == VK_RETURN.0 || vk == VK_SPACE.0 {
                        if let Event::Trigger(cmd) = ui.activate_focused() {
                            send_once(cmd);
                            start_close(&mut transition, &mut last_tick);
                        }
                    }
                }
                _ => unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                },
            }
        }

        let s = STATE.get();
        if s.close_now || s.display_changed || shared.cancelled.load(Ordering::SeqCst) {
            send_once(0);
            return Ok(());
        }
        if (s.deactivated || s.dismiss) && !transition.closing {
            send_once(0);
            start_close(&mut transition, &mut last_tick);
        }

        let now = Instant::now();
        let dt = now.saturating_duration_since(last_tick).as_secs_f32().min(0.05);
        last_tick = now;
        let was_anim = transition.is_animating();
        let still_anim = transition.advance(dt);

        if transition.finished_closing() {
            send_once(0);
            return Ok(());
        }

        if dirty {
            let pixmap = ui.render();
            upload_pixmap(&mut picture, &pixmap, &mut scratch);
        }

        if dirty || was_anim || still_anim {
            dirty = false;
            let (alpha, off) = transition.frame(placed.side, dpi);
            let _ = picture.put_alpha_hwnd(
                hwnd,
                POINT { x: placed.window_pos.0 + off.0, y: placed.window_pos.1 + off.1 },
                alpha,
            );
        }
    }
}
