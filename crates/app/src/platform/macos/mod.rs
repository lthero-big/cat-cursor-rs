//! macOS 系统层（阶段一原型）：透明悬浮窗、Metal 渲染、跟随/桌宠模式、顶部菜单栏与单实例生命周期。
#![warn(dead_code)]

mod desktop;
mod overlay;
mod present;
mod tray;

use crate::backoff::Backoff;
use crate::options::{Command, Options};
use crate::scene::Scene;
use block2::RcBlock;
use cat_core::{math::p2, MouseSample};
use cat_settings::Store;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAlertStyle, NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSEvent, NSEventMask,
    NSEventModifierFlags, NSEventType,
};
use objc2_foundation::{
    ns_string, MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRunLoop, NSRunLoopCommonModes,
    NSString, NSTimer,
};
use overlay::Overlay;
use present::Presenter;
use std::cell::{Cell, RefCell};
use std::error::Error;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tray::{Tray, TrayCommand};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const TAKEOVER_TIMEOUT: Duration = Duration::from_secs(5);
const TICK_INTERVAL: f64 = 1.0 / 60.0;

static SIGNAL_QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: libc::c_int) {
    SIGNAL_QUIT.store(true, Ordering::SeqCst);
}

fn install_signal_handlers() {
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }
}

fn app_support_dir() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").ok_or("找不到用户主目录（HOME）")?;
    Ok(PathBuf::from(home).join("Library/Application Support/DeskPaw"))
}

fn log_path() -> PathBuf {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join("Library/Logs/DeskPaw/deskpaw.log"))
        .unwrap_or_else(|| std::env::temp_dir().join("deskpaw.log"))
}

/// 日志仅记录启动信息与错误，不记录鼠标轨迹或隐私内容。
pub(super) fn log(message: &str) {
    let path = log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "[{}] {message}", std::process::id());
    }
}

pub fn report(message: &str) {
    log(message);
    eprintln!("{message}");
    if std::env::var_os("DESKPAW_QUIET").is_some() {
        return;
    }
    if let Some(mtm) = MainThreadMarker::new() {
        let alert = NSAlert::new(mtm);
        alert.setAlertStyle(NSAlertStyle::Warning);
        alert.setMessageText(ns_string!("DeskPaw（桌爪）"));
        let info = NSString::from_str(message);
        alert.setInformativeText(&info);
        alert.runModal();
    }
}

/// 基于 `flock` 的单实例锁：进程结束或异常终止后内核自动释放，无残留锁文件。
struct SingleInstance {
    _file: File,
}

impl SingleInstance {
    fn lock_path(dir: &Path) -> PathBuf {
        dir.join("deskpaw.lock")
    }

    fn try_acquire(dir: &Path) -> Result<Option<Self>> {
        std::fs::create_dir_all(dir)?;
        let mut file = OpenOptions::new().create(true).read(true).write(true).open(Self::lock_path(dir))?;
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EWOULDBLOCK) {
                return Ok(None);
            }
            return Err(err.into());
        }
        file.set_len(0)?;
        file.seek(SeekFrom::Start(0))?;
        writeln!(file, "{}", std::process::id())?;
        let _ = file.sync_data();
        Ok(Some(Self { _file: file }))
    }

    fn read_pid(dir: &Path) -> Option<libc::pid_t> {
        let mut text = String::new();
        File::open(Self::lock_path(dir)).ok()?.read_to_string(&mut text).ok()?;
        text.trim().parse::<libc::pid_t>().ok().filter(|&pid| pid > 0)
    }

    fn quit_running(dir: &Path) -> Result<()> {
        if let Some(lock) = Self::try_acquire(dir)? {
            drop(lock);
            return Ok(());
        }
        if let Some(pid) = Self::read_pid(dir) {
            if pid != std::process::id() as libc::pid_t {
                unsafe {
                    libc::kill(pid, libc::SIGTERM);
                }
            }
        }
        let deadline = Instant::now() + TAKEOVER_TIMEOUT;
        while Instant::now() < deadline {
            if let Some(lock) = Self::try_acquire(dir)? {
                drop(lock);
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err("正在运行的 DeskPaw 没有响应，请在活动监视器中结束它".into())
    }
}

#[derive(Default)]
struct InputInbox {
    clicks: [u32; 3],
    scroll: f64,
}

struct InputMonitors {
    inbox: Rc<RefCell<InputInbox>>,
    global: Option<Retained<AnyObject>>,
    local: Option<Retained<AnyObject>>,
    _global_block: RcBlock<dyn Fn(NonNull<NSEvent>)>,
    _local_block: RcBlock<dyn Fn(NonNull<NSEvent>) -> *mut NSEvent>,
}

impl InputMonitors {
    fn new() -> Self {
        let inbox = Rc::new(RefCell::new(InputInbox::default()));
        let mask = NSEventMask::LeftMouseDown
            | NSEventMask::RightMouseDown
            | NSEventMask::OtherMouseDown
            | NSEventMask::ScrollWheel;

        let inbox_g = Rc::clone(&inbox);
        let global_block = RcBlock::new(move |event: NonNull<NSEvent>| {
            let ev = unsafe { event.as_ref() };
            record_mouse_event(&inbox_g, ev);
        });
        let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global_block);

        let inbox_l = Rc::clone(&inbox);
        let local_block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let ev = unsafe { event.as_ref() };
            record_mouse_event(&inbox_l, ev);
            event.as_ptr()
        });
        let local = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local_block) };

        Self { inbox, global, local, _global_block: global_block, _local_block: local_block }
    }

    fn take(&self) -> ([u32; 3], f64) {
        let mut guard = self.inbox.borrow_mut();
        let out = (guard.clicks, guard.scroll);
        guard.clicks = [0; 3];
        guard.scroll = 0.0;
        out
    }
}

impl Drop for InputMonitors {
    fn drop(&mut self) {
        if let Some(m) = self.global.take() {
            unsafe { NSEvent::removeMonitor(&m) };
        }
        if let Some(m) = self.local.take() {
            unsafe { NSEvent::removeMonitor(&m) };
        }
    }
}

fn record_mouse_event(inbox: &RefCell<InputInbox>, event: &NSEvent) {
    let mut guard = inbox.borrow_mut();
    match event.r#type() {
        NSEventType::LeftMouseDown => guard.clicks[0] = guard.clicks[0].saturating_add(1),
        NSEventType::RightMouseDown => guard.clicks[1] = guard.clicks[1].saturating_add(1),
        NSEventType::OtherMouseDown => guard.clicks[2] = guard.clicks[2].saturating_add(1),
        NSEventType::ScrollWheel => {
            let dy = if event.hasPreciseScrollingDeltas() {
                event.scrollingDeltaY() / 30.0
            } else {
                event.scrollingDeltaY()
            };
            guard.scroll += dy;
        }
        _ => {}
    }
}

struct RuntimeState {
    options: Options,
    seed: u64,
    store: Store,
    scene: Scene,
    audio: Option<cat_audio::Audio>,
    /// `presenter` 声明在 `overlay` 之前，确保 Metal `Surface` 先于 `CAMetalLayer` / `NSPanel` 释放。
    presenter: Option<Presenter>,
    overlay: Overlay,
    tray: Tray,
    monitors: InputMonitors,
    backoff: Backoff,
    before: Instant,
    raised: Instant,
    prev_pressed: usize,
    suppress: bool,
    sleep_skip: bool,
    timer: Option<Retained<NSTimer>>,
}

impl RuntimeState {
    fn stop(&mut self, mtm: MainThreadMarker) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
        let _ = self.store.flush();
        stop_app(mtm);
    }
}

fn stop_app(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.stop(None);
    // 发送空事件立即唤醒 `NSApplication::run()`，使主线程安全返回 Rust 并执行全部 Drop。
    if let Some(event) = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::new(0.0, 0.0),
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        0,
        0,
        0,
    ) {
        app.postEvent_atStart(&event, true);
    }
}

#[derive(Default)]
struct ControllerIvars {
    state: RefCell<Option<RuntimeState>>,
    display_changed: Cell<bool>,
    exit_error: RefCell<Option<String>>,
}

define_class!(
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = ControllerIvars]
    struct DeskPawController;

    unsafe impl NSObjectProtocol for DeskPawController {}

    unsafe impl NSApplicationDelegate for DeskPawController {
        #[unsafe(method(applicationDidChangeScreenParameters:))]
        fn display_changed(&self, _notification: &NSNotification) {
            self.ivars().display_changed.set(true);
        }

        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _notification: &NSNotification) {
            if let Some(state) = self.ivars().state.borrow_mut().as_mut() {
                if let Some(timer) = state.timer.take() {
                    timer.invalidate();
                }
                let _ = state.store.flush();
            }
        }
    }

    impl DeskPawController {
        #[unsafe(method(onTick:))]
        fn on_tick(&self, _timer: &NSTimer) {
            autoreleasepool(|_| {
                self.tick();
            });
        }
    }
);

impl DeskPawController {
    fn new(mtm: MainThreadMarker, state: RuntimeState) -> Retained<Self> {
        let ivars = ControllerIvars {
            state: RefCell::new(Some(state)),
            display_changed: Cell::new(false),
            exit_error: RefCell::new(None),
        };
        let this = Self::alloc(mtm).set_ivars(ivars);
        unsafe { msg_send![super(this), init] }
    }

    fn tick(&self) {
        let mtm = self.mtm();
        let mut slot = self.ivars().state.borrow_mut();
        let Some(state) = slot.as_mut() else {
            return;
        };

        if SIGNAL_QUIT.load(Ordering::SeqCst) {
            state.stop(mtm);
            return;
        }

        let commands = state.tray.take_commands();
        let mut jump = false;
        for cmd in commands {
            match cmd {
                TrayCommand::ToggleEnabled => {
                    let next = !state.store.settings().enabled;
                    if let Err(e) = state.store.update(|s| s.enabled = next) {
                        log(&format!("保存启用状态失败：{e}"));
                    }
                    state.overlay.set_visible(next);
                    if !next {
                        state.overlay.set_interactive(false);
                    } else {
                        jump = true;
                    }
                }
                TrayCommand::ToggleFollow => {
                    let follow = !state.store.settings().follow_cursor;
                    state.scene.cat.set_home((!follow).then_some(state.scene.cat.pos));
                    if let Err(e) = state.store.update(|s| s.follow_cursor = follow) {
                        log(&format!("保存跟随模式失败：{e}"));
                    }
                    if !follow {
                        if let Err(e) = desktop::fit(mtm, &mut state.scene, &mut state.store) {
                            log(&format!("桌宠位置校正失败：{e}"));
                        }
                    } else {
                        state.overlay.set_interactive(false);
                    }
                }
                TrayCommand::RandomOutfit => {
                    let choice = Some(state.seed ^ state.scene.cat.state.time.to_bits() as u64);
                    if let Err(e) = state.store.update(|s| state.scene.dress(s, choice)) {
                        log(&format!("保存随机换装失败：{e}"));
                    }
                }
                TrayCommand::Quit => {
                    state.stop(mtm);
                    return;
                }
            }
        }

        let can_dress = !matches!(state.scene.character.look, cat_core::Look::Picture(_));
        state.tray.sync(state.store.settings().enabled, state.store.settings().follow_cursor, can_dress);

        let now = Instant::now();
        let dt = (now - state.before).as_secs_f64().clamp(0.0005, 0.05);
        state.before = now;

        let display_changed = self.ivars().display_changed.replace(false);
        if !state.store.settings().enabled {
            let _ = state.monitors.take();
            state.prev_pressed = NSEvent::pressedMouseButtons();
            state.overlay.set_visible(false);
            return;
        }

        // 熟睡静止时降低到 30fps，减轻长期后台运行的能耗。
        if state.scene.cat.state.act == cat_core::Act::Sleep && state.scene.cat.state.t > 45.0 {
            state.sleep_skip = !state.sleep_skip;
            if state.sleep_skip {
                return;
            }
        } else {
            state.sleep_skip = false;
        }

        let raw_cursor = NSEvent::mouseLocation();
        let cursor = p2(raw_cursor.x, raw_cursor.y);

        if jump {
            if let Err(e) = desktop::restore(mtm, &mut state.scene, &mut state.store, cursor) {
                log(&format!("恢复角色位置失败：{e}"));
            }
        } else if display_changed && !state.scene.cat.grabbed() {
            if let Err(e) = desktop::fit(mtm, &mut state.scene, &mut state.store) {
                log(&format!("显示器变更后位置校正失败：{e}"));
            }
        }

        let pressed = NSEvent::pressedMouseButtons();
        let (mut clicks, mut scroll) = state.monitors.take();
        // 兜底边沿检测：即使个别事件未被监视器捕获，也不会漏掉按下瞬间。
        for (bit, slot_count) in clicks.iter_mut().enumerate() {
            let mask = 1usize << bit;
            if *slot_count == 0 && (pressed & mask) != 0 && (state.prev_pressed & mask) == 0 {
                *slot_count = 1;
            }
        }
        state.prev_pressed = pressed;

        let menu_open = state.tray.is_menu_open();
        state.suppress |= menu_open;
        let mut left = (pressed & (1 << 0)) != 0;
        let mut right = (pressed & (1 << 1)) != 0;
        let mut other = (pressed & (1 << 2)) != 0;
        if state.suppress {
            state.suppress = menu_open || left || right || other;
            left = false;
            right = false;
            other = false;
            clicks = [0; 3];
            scroll = 0.0;
        }

        let mouse = MouseSample {
            p: cursor,
            left,
            right,
            other,
            left_clicks: clicks[0],
            right_clicks: clicks[1],
            other_clicks: clicks[2],
            scroll,
            ..Default::default()
        };

        let previous_home = state.scene.cat.home();
        if let Some(sound) = state.scene.step(dt, &mouse, state.options) {
            let s = state.store.settings();
            let bank = cat_audio::SoundBank::builtin();
            if let Some(audio) = state.audio.as_ref().filter(|_| crate::scene::audible(s, bank, &sound)) {
                audio.play(&sound, s.sound_volume as f32);
            }
        }
        if state.scene.cat.home() != previous_home {
            if let Err(e) = desktop::fit(mtm, &mut state.scene, &mut state.store) {
                log(&format!("拖动落点保存失败：{e}"));
            }
        }

        let follow = state.store.settings().follow_cursor;
        let accepts = !follow && (state.scene.cat.grabbed() || state.scene.cat.hit_test(cursor));
        state.overlay.set_interactive(accepts);
        state.overlay.set_alpha(state.scene.alpha);

        let backing = desktop::scale_at(mtm, state.scene.cat.pos);
        let max_cat_scale = (cat_settings::MAX_SIZE / 100.0).max(state.scene.cat.scale());
        let layout = desktop::layout(max_cat_scale, backing);
        let render_scale_px = state.scene.cat.scale() * backing;

        let shown = match &mut state.presenter {
            Some(presenter) => presenter.show(&state.overlay, state.scene.cat.pos, layout, &state.scene, render_scale_px),
            None if state.backoff.ready(now) => Presenter::new(&state.overlay, layout)
                .and_then(|mut p| {
                    p.show(&state.overlay, state.scene.cat.pos, layout, &state.scene, render_scale_px)?;
                    Ok(p)
                })
                .map(|p| {
                    log(&format!("已重新准备 Metal 显示：{}", p.gpu_name()));
                    state.presenter = Some(p);
                    state.backoff.recovered(Instant::now());
                }),
            None => Ok(()),
        };
        if let Err(e) = shown {
            state.presenter = None;
            let Some(wait) = state.backoff.fail(Instant::now()) else {
                *self.ivars().exit_error.borrow_mut() = Some(format!("Metal 显示失败，程序已停止：{e}"));
                state.stop(mtm);
                return;
            };
            log(&format!("Metal 显示失败（第 {} 次，{} 毫秒后重试）：{e}", state.backoff.failures, wait.as_millis()));
        }

        state.overlay.set_visible(true);
        if !menu_open && state.raised.elapsed() > Duration::from_millis(250) {
            state.overlay.raise();
            state.raised = now;
        }
    }
}

pub fn run(command: Command) -> Result<()> {
    let dir = app_support_dir()?;
    match command {
        Command::Quit | Command::Restore => SingleInstance::quit_running(&dir),
        Command::Open => {
            let Some(lock) = SingleInstance::try_acquire(&dir)? else {
                log("DeskPaw 已在运行，跳过重复启动");
                return Ok(());
            };
            launch(lock, &dir, Options::default())
        }
        Command::Run(options)
        | Command::Background(options)
        | Command::Updated(options)
        | Command::RolledBack(options, _) => {
            SingleInstance::quit_running(&dir)?;
            let lock = SingleInstance::try_acquire(&dir)?
                .ok_or("另一个 DeskPaw 实例正在启动，请稍后重试")?;
            launch(lock, &dir, options)
        }
        Command::Measure(..) | Command::LaunchGuard(_) | Command::Guard(_) => {
            Err("macOS 阶段一原型暂未启用该命令行模式".into())
        }
    }
}

fn launch(_lock: SingleInstance, dir: &Path, mut options: Options) -> Result<()> {
    let mtm = MainThreadMarker::new().ok_or("DeskPaw 必须在 macOS 主线程运行")?;
    SIGNAL_QUIT.store(false, Ordering::SeqCst);
    install_signal_handlers();

    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map_or(String::new(), |l| {
            format!("（{}:{}）", l.file().rsplit(['/', '\\']).next().unwrap_or_default(), l.line())
        });
        log(&format!("程序内部错误{place}：{}", info.payload_as_str().unwrap_or("原因未知")));
        default_hook(info);
    }));

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let mut store = Store::open(dir)?;
    if options.follow == 24.0 {
        options.follow = store.settings().follow_speed;
    }
    if options.follow_dragging == 40.0 {
        options.follow_dragging = store.settings().drag_speed();
    }

    let builtins = cat_core::builtins();
    let selected = builtins.iter().find(|c| c.id == store.settings().selected).unwrap_or(&builtins[0]);
    let seed = u64::from(std::process::id());
    let mut scene = Scene::new(selected, seed, store.settings());

    let raw_cursor = NSEvent::mouseLocation();
    let cursor = p2(raw_cursor.x, raw_cursor.y);
    desktop::restore(mtm, &mut scene, &mut store, cursor)?;

    let backing = desktop::scale_at(mtm, scene.cat.pos);
    let max_cat_scale = (cat_settings::MAX_SIZE / 100.0).max(scene.cat.scale());
    let layout = desktop::layout(max_cat_scale, backing);

    let overlay = Overlay::new(mtm, layout)?;
    let mut presenter = Presenter::new(&overlay, layout)?;
    let gpu_name = presenter.gpu_name().to_owned();
    let render_scale_px = scene.cat.scale() * backing;
    overlay.set_alpha(scene.alpha);
    presenter.show(&overlay, scene.cat.pos, layout, &scene, render_scale_px)?;
    overlay.set_visible(store.settings().enabled);

    let tray = Tray::new(mtm)?;
    let can_dress = !matches!(scene.character.look, cat_core::Look::Picture(_));
    tray.sync(store.settings().enabled, store.settings().follow_cursor, can_dress);

    let monitors = InputMonitors::new();
    let audio = cat_audio::Audio::new().map_err(|e| log(&e.to_string())).ok();
    log(&format!(
        "macOS 原型已启动：{}，backing={backing:.1}x，跟随 {}/{}",
        gpu_name, options.follow, options.follow_dragging
    ));

    let state = RuntimeState {
        options,
        seed,
        store,
        scene,
        audio,
        presenter: Some(presenter),
        overlay,
        tray,
        monitors,
        backoff: Backoff::default(),
        before: Instant::now(),
        raised: Instant::now(),
        prev_pressed: NSEvent::pressedMouseButtons(),
        suppress: false,
        sleep_skip: false,
        timer: None,
    };

    let controller = DeskPawController::new(mtm, state);
    app.setDelegate(Some(ProtocolObject::from_ref(&*controller)));

    let timer = unsafe {
        NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            TICK_INTERVAL,
            &controller,
            sel!(onTick:),
            None,
            true,
        )
    };
    unsafe {
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
    }
    if let Some(st) = controller.ivars().state.borrow_mut().as_mut() {
        st.timer = Some(timer);
    }

    app.run();

    // 显式解除 delegate 并按安全顺序释放 Metal 表面、窗口、菜单栏图标与设置存储。
    app.setDelegate(None);
    if let Some(mut st) = controller.ivars().state.borrow_mut().take() {
        if let Some(timer) = st.timer.take() {
            timer.invalidate();
        }
        let _ = st.store.flush();
    }
    if let Some(err) = controller.ivars().exit_error.borrow_mut().take() {
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_lock_prevents_second_acquire_until_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let first = SingleInstance::try_acquire(dir.path()).unwrap();
        assert!(first.is_some());
        assert!(SingleInstance::try_acquire(dir.path()).unwrap().is_none());
        assert_eq!(SingleInstance::read_pid(dir.path()), Some(std::process::id() as libc::pid_t));
        drop(first);
        assert!(SingleInstance::try_acquire(dir.path()).unwrap().is_some());
    }
}
