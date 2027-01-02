//! 设置窗口的 macOS 原生宿主（主线程 `NSWindow` + 双 `CALayer` 增量提交）。
//!
//! 复用 `crates/app/src/studio/` 的全部角色分类、换装、毛色自定义、动作页、实时互动预览与快捷键录制；
//! 关闭窗口时立即释放 `Studio` 实例与 Metal 离屏 `Offscreen` 资源，不在后台占用显存或内存。
use super::{autostart, bitmap, desktop, keymap, log, Result};
use crate::studio::{Action, Edit, Field, Key, Studio, NAME};
use crate::update::UpdateInfo;
use cat_core::math::P2;
use cat_render::Offscreen;
use cat_settings::{Hotkeys, Settings};
use cat_update::content::Catalog;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSColor, NSCursor, NSEvent, NSEventModifierFlags, NSPasteboard,
    NSPasteboardTypeString, NSResponder, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{MainThreadMarker, NSNotification, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::CALayer;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug)]
enum StudioEvent {
    MouseDown(i32, i32),
    MouseMove(i32, i32),
    MouseUp,
    MouseLeave,
    Wheel(f64),
    KeyDown { keycode: u16, flags: usize, chars: String, is_repeat: bool },
    ResignKey,
    BecomeKey,
    BackingChanged,
    Closed,
}

#[derive(Default)]
struct StudioViewIvars {
    events: Rc<RefCell<VecDeque<StudioEvent>>>,
    size_pt: Cell<(f64, f64)>,
}

define_class!(
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = StudioViewIvars]
    struct DeskPawStudioView;

    unsafe impl NSObjectProtocol for DeskPawStudioView {}

    impl DeskPawStudioView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let (x, y) = self.event_logical(event);
            // 顶部自绘标题栏空白区域支持原生窗口拖动（与 Windows `WM_NCLBUTTONDOWN / HTCAPTION` 区域一致）。
            if y < 68 && (x < 316 || (762..896).contains(&x)) {
                self.ivars().events.borrow_mut().push_back(StudioEvent::ResignKey);
                if let Some(window) = self.window() {
                    window.performWindowDragWithEvent(event);
                }
                return;
            }
            self.ivars().events.borrow_mut().push_back(StudioEvent::MouseDown(x, y));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let (x, y) = self.event_logical(event);
            self.ivars().events.borrow_mut().push_back(StudioEvent::MouseMove(x, y));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            let (x, y) = self.event_logical(event);
            self.ivars().events.borrow_mut().push_back(StudioEvent::MouseMove(x, y));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            self.ivars().events.borrow_mut().push_back(StudioEvent::MouseUp);
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().events.borrow_mut().push_back(StudioEvent::MouseLeave);
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let dy = if event.hasPreciseScrollingDeltas() {
                event.scrollingDeltaY() / 24.0
            } else {
                event.scrollingDeltaY()
            };
            self.ivars().events.borrow_mut().push_back(StudioEvent::Wheel(dy));
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let chars = event.characters().map(|s| s.to_string()).unwrap_or_default();
            self.ivars().events.borrow_mut().push_back(StudioEvent::KeyDown {
                keycode: event.keyCode(),
                flags: event.modifierFlags().bits(),
                chars,
                is_repeat: event.isARepeat(),
            });
        }
    }
);

impl DeskPawStudioView {
    fn new(mtm: MainThreadMarker, size_pt: (f64, f64), events: Rc<RefCell<VecDeque<StudioEvent>>>) -> Retained<Self> {
        let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size_pt.0, size_pt.1));
        let ivars = StudioViewIvars { events, size_pt: Cell::new(size_pt) };
        let this = Self::alloc(mtm).set_ivars(ivars);
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: rect] };
        let opts = NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::ActiveAlways
            | NSTrackingAreaOptions::InVisibleRect;
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                rect,
                opts,
                Some(&*view),
                None,
            )
        };
        view.addTrackingArea(&area);
        view
    }

    /// 窗口内 Cocoa 点（左下原点）→ `Studio` 960×640 逻辑坐标（左上原点）。
    fn event_logical(&self, event: &NSEvent) -> (i32, i32) {
        let pt = self.convertPoint_fromView(event.locationInWindow(), None);
        let (w, h) = self.ivars().size_pt.get();
        let x = ((pt.x / w.max(1.0)) * 960.0).round() as i32;
        let y = (((h - pt.y) / h.max(1.0)) * 640.0).round() as i32;
        (x, y)
    }
}

#[derive(Default)]
struct StudioWindowIvars {
    events: Rc<RefCell<VecDeque<StudioEvent>>>,
}

define_class!(
    #[unsafe(super = NSWindow)]
    #[thread_kind = MainThreadOnly]
    #[ivars = StudioWindowIvars]
    struct DeskPawStudioWindow;

    unsafe impl NSObjectProtocol for DeskPawStudioWindow {}

    unsafe impl NSWindowDelegate for DeskPawStudioWindow {
        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, _notification: &NSNotification) {
            self.ivars().events.borrow_mut().push_back(StudioEvent::Closed);
        }

        #[unsafe(method(windowDidResignKey:))]
        fn did_resign_key(&self, _notification: &NSNotification) {
            self.ivars().events.borrow_mut().push_back(StudioEvent::ResignKey);
        }

        #[unsafe(method(windowDidBecomeKey:))]
        fn did_become_key(&self, _notification: &NSNotification) {
            self.ivars().events.borrow_mut().push_back(StudioEvent::BecomeKey);
        }

        #[unsafe(method(windowDidChangeBackingProperties:))]
        fn did_change_backing(&self, _notification: &NSNotification) {
            self.ivars().events.borrow_mut().push_back(StudioEvent::BackingChanged);
        }

        #[unsafe(method(windowDidChangeScreen:))]
        fn did_change_screen(&self, _notification: &NSNotification) {
            self.ivars().events.borrow_mut().push_back(StudioEvent::BackingChanged);
        }
    }

    impl DeskPawStudioWindow {
        /// 无边框窗口默认不接受键盘焦点，覆写后才能正常输入色值/数值与录制快捷键。
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeMainWindow))]
        fn can_become_main(&self) -> bool {
            true
        }
    }
);

impl DeskPawStudioWindow {
    fn new(mtm: MainThreadMarker, frame: NSRect, events: Rc<RefCell<VecDeque<StudioEvent>>>) -> Retained<Self> {
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::Miniaturizable;
        let this = Self::alloc(mtm).set_ivars(StudioWindowIvars { events });
        let window: Retained<Self> = unsafe {
            msg_send![
                super(this),
                initWithContentRect: frame,
                styleMask: style,
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setTitle(&NSString::from_str(NAME));
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(true);
        window.setAcceptsMouseMovedEvents(true);
        window.setDelegate(Some(ProtocolObject::from_ref(&*window)));
        window
    }
}

/// 按可见屏幕区域计算逻辑窗口宽高（点），保持 960:640 比例。
fn fit_logical_size(visible: NSRect) -> (f64, f64) {
    let max_w = (visible.size.width - 32.0).max(480.0);
    let max_h = (visible.size.height - 32.0).max(320.0);
    let w = 960.0_f64.min(max_w).min(max_h * 1.5).floor();
    let h = (w * 2.0 / 3.0).round();
    (w, h)
}

fn get_clipboard() -> Option<String> {
    let pb = NSPasteboard::generalPasteboard();
    let text = unsafe { pb.stringForType(NSPasteboardTypeString) }?;
    let s = text.to_string();
    Some(s.chars().take(256).collect())
}

fn set_clipboard(text: &str) {
    let pb = NSPasteboard::generalPasteboard();
    pb.clearContents();
    let ns = NSString::from_str(text);
    let _ = unsafe { pb.setString_forType(&ns, NSPasteboardTypeString) };
}

fn open_gpu() -> Result<Offscreen> {
    let mut gpu = Offscreen::new()?;
    gpu.set_sync_extras(false);
    Ok(gpu)
}

struct Session {
    window: Retained<DeskPawStudioWindow>,
    view: Retained<DeskPawStudioView>,
    base_layer: Retained<CALayer>,
    patch_layer: Retained<CALayer>,
    events: Rc<RefCell<VecDeque<StudioEvent>>>,
    ui: Studio,
    size_pt: (f64, f64),
    backing: f64,
    start: Instant,
    next_draw: Instant,
    dirty: bool,
    wheel_acc: f64,
    replaced_gpu: bool,
}

impl Session {
    fn open(
        mtm: MainThreadMarker,
        settings: &Settings,
        catalog: Option<Arc<Catalog>>,
        info: UpdateInfo,
        busy: [bool; 6],
        anchor: P2,
    ) -> Result<Self> {
        let monitor = desktop::monitor_at(mtm, anchor).ok_or("找不到可用屏幕")?;
        let backing = monitor.backing.max(1.0);
        let size_pt = fit_logical_size(monitor.visible);
        let origin_x = (monitor.visible.origin.x + (monitor.visible.size.width - size_pt.0) * 0.5).round();
        let origin_y = (monitor.visible.origin.y + (monitor.visible.size.height - size_pt.1) * 0.5).round();
        let frame = NSRect::new(NSPoint::new(origin_x, origin_y), NSSize::new(size_pt.0, size_pt.1));

        let gpu = open_gpu()?;
        let render_scale = ((size_pt.0 * backing) / 960.0) as f32;
        let mut ui = Studio::new(settings.clone(), render_scale, gpu)?;
        ui.update_info(info);
        ui.set_autostart(autostart::read_state());
        ui.key_result(settings.hotkeys, busy, None);
        if let Some(cat) = catalog {
            ui.set_catalog(&cat);
        }

        let events = Rc::new(RefCell::new(VecDeque::new()));
        let window = DeskPawStudioWindow::new(mtm, frame, Rc::clone(&events));
        let view = DeskPawStudioView::new(mtm, size_pt, Rc::clone(&events));

        let root_layer = CALayer::new();
        root_layer.setOpaque(false);
        root_layer.setBackgroundColor(None);
        root_layer.setGeometryFlipped(true);
        root_layer.setContentsScale(backing);
        root_layer.setCornerRadius(14.0);
        root_layer.setMasksToBounds(true);

        let full = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(size_pt.0, size_pt.1));
        let base_layer = CALayer::new();
        base_layer.setFrame(full);
        base_layer.setContentsScale(backing);
        root_layer.addSublayer(&base_layer);

        let patch_layer = CALayer::new();
        patch_layer.setFrame(full);
        patch_layer.setContentsScale(backing);
        patch_layer.setHidden(true);
        root_layer.addSublayer(&patch_layer);

        view.setLayer(Some(&root_layer));
        view.setWantsLayer(true);
        window.setContentView(Some(&view));

        let mut session = Self {
            window,
            view,
            base_layer,
            patch_layer,
            events,
            ui,
            size_pt,
            backing,
            start: Instant::now(),
            next_draw: Instant::now(),
            dirty: true,
            wheel_acc: 0.0,
            replaced_gpu: false,
        };
        session.draw_now()?;

        let app = NSApplication::sharedApplication(mtm);
        app.activate();
        session.window.makeKeyAndOrderFront(None);
        let _ = session.window.makeFirstResponder(Some(&*session.view as &NSResponder));
        Ok(session)
    }

    fn focus(&mut self, mtm: MainThreadMarker) {
        if self.window.isMiniaturized() {
            self.window.deminiaturize(None);
        }
        let app = NSApplication::sharedApplication(mtm);
        app.activate();
        self.window.makeKeyAndOrderFront(None);
        let _ = self.window.makeFirstResponder(Some(&*self.view as &NSResponder));
        self.refresh_autostart();
        self.dirty = true;
    }

    fn refresh_autostart(&mut self) {
        let current = autostart::read_state();
        let prev = self.ui.autostart();
        if prev.error.is_none()
            || current.enabled != prev.enabled
            || current.disabled_by_system != prev.disabled_by_system
        {
            self.ui.set_autostart(current);
            self.dirty = true;
        }
    }

    fn flush_edits(&mut self, first: Option<Edit>, out: &mut Vec<Edit>) -> bool {
        if let Some(text) = self.ui.take_copy() {
            set_clipboard(&text);
            self.dirty = true;
        }
        let mut next = first;
        while let Some(e) = next.take().or_else(|| self.ui.take_edit()) {
            if e.0 == Action::Close {
                return false;
            }
            if e.0 == Action::Toggle(Field::Autostart) {
                let target = !self.ui.autostart().enabled;
                self.ui.set_autostart(autostart::set_enabled(target));
                self.dirty = true;
                continue;
            }
            out.push(e);
            self.dirty = true;
        }
        true
    }

    fn tick(&mut self, out: &mut Vec<Edit>) -> bool {
        let drained: Vec<StudioEvent> = self.events.borrow_mut().drain(..).collect();
        for ev in drained {
            match ev {
                StudioEvent::Closed => {
                    return false;
                }
                StudioEvent::ResignKey => {
                    self.ui.cancel_record();
                    let e = self.ui.blur();
                    if !self.flush_edits(e, out) {
                        return false;
                    }
                    self.dirty = true;
                }
                StudioEvent::BecomeKey => {
                    self.refresh_autostart();
                    self.dirty = true;
                }
                StudioEvent::BackingChanged => {
                    let next_backing = self.window.backingScaleFactor().max(1.0);
                    if (next_backing - self.backing).abs() > 1e-4 {
                        self.backing = next_backing;
                        let render_scale = ((self.size_pt.0 * self.backing) / 960.0) as f32;
                        self.ui.resize(render_scale);
                        self.ui.expose();
                        self.dirty = true;
                    }
                }
                StudioEvent::MouseDown(x, y) => {
                    let e = self.ui.input(x, y, true);
                    if !self.flush_edits(e, out) {
                        return false;
                    }
                    self.dirty = true;
                }
                StudioEvent::MouseMove(x, y) => {
                    let e = self.ui.input(x, y, false);
                    if !self.flush_edits(e, out) {
                        return false;
                    }
                    NSCursor::pointingHandCursor().set();
                }
                StudioEvent::MouseUp => {
                    if self.ui.release() {
                        self.dirty = true;
                    }
                }
                StudioEvent::MouseLeave => {
                    self.ui.leave();
                    NSCursor::arrowCursor().set();
                    self.dirty = true;
                }
                StudioEvent::Wheel(dy) => {
                    self.wheel_acc += dy;
                    let steps = self.wheel_acc.trunc() as i32;
                    if steps != 0 {
                        self.wheel_acc -= f64::from(steps);
                        self.ui.wheel(-steps);
                        if !self.flush_edits(None, out) {
                            return false;
                        }
                        self.dirty = true;
                    }
                }
                StudioEvent::KeyDown { keycode, flags, chars, is_repeat } => {
                    if self.ui.shortcuts.recording.is_some() {
                        if is_repeat {
                            continue;
                        }
                        if let Some(hotkey) = keymap::hotkey_from_macos(keycode, flags) {
                            let e = self.ui.record_key(hotkey);
                            self.dirty = true;
                            if !self.flush_edits(e, out) {
                                return false;
                            }
                        }
                        continue;
                    }
                    // Cmd+W 快速关闭设置窗口，Cmd+M 最小化
                    let cmd = (flags & NSEventModifierFlags::Command.bits()) != 0;
                    let opt = (flags & NSEventModifierFlags::Option.bits()) != 0;
                    let shift = (flags & NSEventModifierFlags::Shift.bits()) != 0;
                    if cmd && !opt && !self.ui.editing() {
                        if keycode == 0x0D {
                            return false;
                        } else if keycode == 0x2E {
                            self.window.miniaturize(None);
                            continue;
                        }
                    }
                    if self.ui.editing() {
                        let handled = if cmd && !opt {
                            match keycode {
                                0x00 => {
                                    // Cmd+A
                                    let e = self.ui.key(Key::SelectAll);
                                    if !self.flush_edits(e, out) {
                                        return false;
                                    }
                                    true
                                }
                                0x08 => {
                                    // Cmd+C
                                    if let Some(text) = self.ui.copy() {
                                        set_clipboard(&text);
                                    }
                                    true
                                }
                                0x09 => {
                                    // Cmd+V
                                    if let Some(text) = get_clipboard() {
                                        let e = self.ui.paste(&text);
                                        if !self.flush_edits(e, out) {
                                            return false;
                                        }
                                    }
                                    true
                                }
                                0x07 => {
                                    // Cmd+X
                                    let (clip, e) = self.ui.cut();
                                    if let Some(text) = clip {
                                        set_clipboard(&text);
                                    }
                                    if !self.flush_edits(e, out) {
                                        return false;
                                    }
                                    true
                                }
                                _ => false,
                            }
                        } else {
                            let special = match keycode {
                                0x30 => Some(Key::Tab { shift }),
                                0x7B => Some(Key::Left),
                                0x7C => Some(Key::Right),
                                0x73 => Some(Key::Home),
                                0x77 => Some(Key::End),
                                0x75 => Some(Key::Delete),
                                0x33 => Some(Key::Backspace),
                                0x24 | 0x4C => Some(Key::Enter),
                                0x35 => Some(Key::Escape),
                                _ => None,
                            };
                            if let Some(k) = special {
                                let e = self.ui.key(k);
                                if !self.flush_edits(e, out) {
                                    return false;
                                }
                                true
                            } else {
                                false
                            }
                        };
                        if handled {
                            self.dirty = true;
                        } else if !cmd {
                            for ch in chars.chars() {
                                if !ch.is_control() {
                                    let e = self.ui.typed(ch);
                                    if !self.flush_edits(e, out) {
                                        return false;
                                    }
                                    self.dirty = true;
                                }
                            }
                        }
                    }
                }
            }
        }

        if self.window.isMiniaturized() {
            self.ui.expose();
            return true;
        }
        let now = Instant::now();
        if !self.dirty && now < self.next_draw {
            return true;
        }
        self.next_draw = (self.next_draw + self.ui.frame_interval()).max(now);
        self.dirty = false;

        if let Err(e) = self.draw_now() {
            log(&format!("设置窗口渲染失败，已关闭：{e}"));
            return false;
        }
        true
    }

    fn draw_now(&mut self) -> Result<()> {
        let render_scale = ((self.size_pt.0 * self.backing) / 960.0) as f32;
        self.ui.resize(render_scale);
        let t = self.start.elapsed().as_secs_f32();
        let patches = self.ui.window_patches(t);
        let full_w = (self.size_pt.0 * self.backing).round() as u32;
        let full_h = (self.size_pt.1 * self.backing).round() as u32;

        bitmap::without_actions(|| {
            for (x, y, frame) in patches.iter() {
                let Some(cg) = bitmap::rgba_to_cgimage(frame.data(), frame.width(), frame.height()) else {
                    continue;
                };
                if x == 0 && y == 0 && frame.width() + 2 >= full_w && frame.height() + 2 >= full_h {
                    self.base_layer.setContentsScale(self.backing);
                    self.base_layer.setFrame(CGRect::new(
                        CGPoint::new(0.0, 0.0),
                        CGSize::new(self.size_pt.0, self.size_pt.1),
                    ));
                    bitmap::set_layer_image(&self.base_layer, &cg);
                    self.patch_layer.setHidden(true);
                } else {
                    let px = f64::from(x) / self.backing;
                    let py = f64::from(y) / self.backing;
                    let pw = f64::from(frame.width()) / self.backing;
                    let ph = f64::from(frame.height()) / self.backing;
                    self.patch_layer.setContentsScale(self.backing);
                    self.patch_layer.setFrame(CGRect::new(CGPoint::new(px, py), CGSize::new(pw, ph)));
                    bitmap::set_layer_image(&self.patch_layer, &cg);
                    self.patch_layer.setHidden(false);
                }
            }
        });

        if let Some(err) = self.ui.gpu().fault() {
            if std::mem::replace(&mut self.replaced_gpu, true) {
                return Err(err.into());
            }
            log(&format!("设置窗口 Metal 离屏设备异常，尝试重建：{err}"));
            self.ui.replace_gpu(open_gpu()?);
            self.dirty = true;
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.window.setDelegate(None);
        self.window.orderOut(None);
        self.window.close();
        log("设置窗口：已关闭并释放资源");
    }
}

/// 主循环持有的设置窗口宿主；未打开时不占用任何 `Studio` / Metal 资源。
pub struct Host {
    pub busy: [bool; 6],
    session: Option<Session>,
    catalog: Option<Arc<Catalog>>,
    info: UpdateInfo,
}

impl Default for Host {
    fn default() -> Self {
        Self { busy: [false; 6], session: None, catalog: None, info: UpdateInfo::off() }
    }
}

impl Host {
    pub fn is_recording(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.ui.shortcuts.recording.is_some())
    }

    pub fn open(&mut self, mtm: MainThreadMarker, settings: &Settings, anchor: P2) {
        if let Some(session) = &mut self.session {
            session.focus(mtm);
            return;
        }
        match Session::open(mtm, settings, self.catalog.clone(), self.info.clone(), self.busy, anchor) {
            Ok(session) => self.session = Some(session),
            Err(e) => super::report(&format!("设置窗口打开失败：{e}。小猫会继续正常运行。")),
        }
    }

    pub fn jump(&mut self, page: usize, out: &mut Vec<Edit>) {
        if let Some(session) = &mut self.session {
            let edit = session.ui.jump_to(page);
            if !session.flush_edits(edit, out) {
                self.session = None;
            }
        }
    }

    pub fn info(&mut self, info: &UpdateInfo) {
        if self.info != *info {
            self.info = info.clone();
            if let Some(session) = &mut self.session {
                session.ui.update_info(info.clone());
                session.dirty = true;
            }
        }
    }

    pub fn catalog(&mut self, catalog: Arc<Catalog>) {
        self.catalog = Some(catalog.clone());
        if let Some(session) = &mut self.session {
            session.ui.set_catalog(&catalog);
            session.dirty = true;
        }
    }

    pub fn key_result(&mut self, keys: Hotkeys, busy: [bool; 6], failed: Option<usize>) {
        self.busy = busy;
        if let Some(session) = &mut self.session {
            session.ui.key_result(keys, busy, failed);
            session.dirty = true;
        }
    }

    pub fn sync(&mut self, settings: &Settings) {
        if let Some(session) = &mut self.session {
            session.ui.sync(settings.clone());
            session.dirty = true;
        }
    }

    /// 当录制期间全局快捷键恰好被 Carbon 截获时，转发给设置窗口录制而非触发命令。
    pub fn forward_hotkey(&mut self, k: cat_settings::Hotkey, out: &mut Vec<Edit>) -> bool {
        let Some(session) = &mut self.session else {
            return false;
        };
        if session.ui.shortcuts.recording.is_none() {
            return false;
        }
        let e = session.ui.record_key(k);
        session.dirty = true;
        if !session.flush_edits(e, out) {
            self.session = None;
        }
        true
    }

    pub fn tick(&mut self, out: &mut Vec<Edit>) {
        let alive = match &mut self.session {
            Some(session) => session.tick(out),
            None => return,
        };
        if !alive {
            self.session = None;
        }
    }

    pub fn close(&mut self) {
        self.session = None;
    }
}
