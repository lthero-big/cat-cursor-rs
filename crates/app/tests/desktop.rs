//! 在真实的 Windows 桌面上运行 exe，检查窗口和系统箭头。
//!
//! 会移动鼠标、点击并替换系统箭头，所以默认跳过；CI 用 `--ignored` 运行。
//! 设置 `CAT_CURSOR_SHOTS` 时另存截图。
#![cfg(windows)]

use std::cell::Cell;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const EXE: &str = env!("CARGO_BIN_EXE_cat-cursor");

thread_local!(static CLICKS: Cell<u32> = const { Cell::new(0) });

/// 垫在猫下面的白色窗口，用来检查透明和点击穿透。
struct Backdrop(HWND);

impl Backdrop {
    fn new() -> Self {
        extern "system" fn on_message(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_LBUTTONDOWN {
                CLICKS.set(CLICKS.get() + 1);
            }
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        unsafe {
            let instance = GetModuleHandleW(None).unwrap().into();
            let class = WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: instance,
                hbrBackground: CreateSolidBrush(COLORREF(0xFFFFFF)),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
                lpszClassName: w!("CatCursorTestBackdrop"),
                ..Default::default()
            };
            assert_ne!(RegisterClassW(&class), 0);
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let size = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let hwnd = CreateWindowExW(
                style,
                class.lpszClassName,
                w!("test"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                size.0,
                size.1,
                None,
                None,
                Some(instance),
                None,
            )
            .unwrap();
            Self(hwnd)
        }
    }
}

/// 等待，同时处理测试窗口自己的消息。
fn pump(time: Duration) {
    let until = Instant::now() + time;
    while Instant::now() < until {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wait_for(what: &str, seconds: u64, mut ready: impl FnMut() -> bool) {
    let until = Instant::now() + Duration::from_secs(seconds);
    while !ready() {
        assert!(Instant::now() < until, "等待超时：{what}");
        pump(Duration::from_millis(50));
    }
}

/// 把屏幕上的一块或一个图标读成 BGRA 像素。
fn pixels(width: i32, height: i32, draw: impl FnOnce(HDC)) -> Vec<[u8; 4]> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let previous = SelectObject(dc, bitmap.into());
        draw(dc);
        let _ = GdiFlush();
        let out = std::slice::from_raw_parts(bits.cast::<[u8; 4]>(), (width * height) as usize).to_vec();
        SelectObject(dc, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        out
    }
}

/// 系统箭头现在的样子。
fn arrow() -> Vec<[u8; 4]> {
    pixels(64, 64, |dc| unsafe {
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap();
        DrawIconEx(dc, 0, 0, cursor.into(), 64, 64, 0, None, DI_NORMAL).unwrap();
    })
}

fn overlay() -> Option<HWND> {
    unsafe { FindWindowW(w!("CatCursorRsOverlay"), None) }.ok().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool())
}

fn rect(hwnd: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r) }.unwrap();
    r
}

struct Shot {
    width: usize,
    height: usize,
    data: Vec<[u8; 4]>,
}

impl Shot {
    fn take(hwnd: HWND, name: &str) -> Self {
        let r = rect(hwnd);
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let data = pixels(width, height, |dc| unsafe {
            let screen = GetDC(None);
            BitBlt(dc, 0, 0, width, height, Some(screen), r.left, r.top, SRCCOPY | CAPTUREBLT).unwrap();
            ReleaseDC(None, screen);
        });
        let shot = Self { width: width as usize, height: height as usize, data };
        if let Some(dir) = std::env::var_os("CAT_CURSOR_SHOTS") {
            let mut file = format!("P6\n{width} {height}\n255\n").into_bytes();
            shot.data.iter().for_each(|p| file.extend([p[2], p[1], p[0]]));
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), file).unwrap();
        }
        shot
    }
    fn count(&self, test: impl Fn(&[u8; 4]) -> bool) -> usize {
        self.data.iter().filter(|p| test(p)).count()
    }
    fn dark(&self) -> usize {
        self.count(|p| p[0] < 60 && p[1] < 60 && p[2] < 60)
    }
    /// 白底上有一只黑猫，且四角透明、没有黑框。
    fn assert_cat(&self, when: &str) {
        let dark = self.dark();
        let white = self.count(|p| p[0] > 250 && p[1] > 250 && p[2] > 250);
        let area = self.data.len();
        assert!(dark > area / 55, "{when}：看不到猫，深色像素 {dark}/{area}");
        assert!(white > area / 2, "{when}：背景不透明，白色像素 {white}/{area}");
        let (w, h) = (self.width, self.height);
        for i in [0, w - 1, w * (h - 1), w * h - 1] {
            assert!(self.data[i][..3].iter().all(|c| *c > 250), "{when}：角落不透明 {:?}", self.data[i]);
        }
    }
}

fn key(code: VIRTUAL_KEY, up: bool) -> INPUT {
    let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, dwFlags: flags, ..Default::default() } },
    }
}

fn button(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: flags, ..Default::default() } } }
}

fn send(inputs: &[INPUT]) {
    assert_eq!(unsafe { SendInput(inputs, size_of::<INPUT>() as i32) }, inputs.len() as u32, "桌面不接受模拟输入");
}

fn press_hotkey() {
    let keys = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_C];
    let down = keys.iter().map(|k| key(*k, false));
    let up = keys.iter().rev().map(|k| key(*k, true));
    send(&down.chain(up).collect::<Vec<_>>());
}

fn copies() -> usize {
    let out =
        Command::new("tasklist").args(["/FI", "IMAGENAME eq cat-cursor.exe", "/FO", "CSV", "/NH"]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).matches("cat-cursor.exe").count()
}

fn exe(args: &[&str]) -> Child {
    Command::new(EXE).env("LOCALAPPDATA", test_dir()).args(args).env("CAT_CURSOR_QUIET", "1").spawn().unwrap()
}

fn launch(display: &str, own: &[[u8; 4]]) -> Child {
    let mut child = exe(&["--display", display]);
    wait_for("程序启动", 30, || {
        if let Some(status) = child.try_wait().unwrap() {
            panic!(
                "程序提前退出：{status}，日志：{}",
                std::fs::read_to_string(std::env::temp_dir().join("cat-cursor.log")).unwrap_or_default()
            );
        }
        overlay().is_some() && arrow() != own
    });
    child
}

fn assert_all_gone(own: &[[u8; 4]], how: &str) {
    wait_for(&format!("{how}后恢复箭头"), 5, || arrow() == own);
    wait_for(&format!("{how}后没有残留进程"), 5, || copies() == 0);
}

/// 隔离用户设置，保证测试从默认角色开始。
fn test_dir() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("cat-cursor-desktop-{}", std::process::id()))
}
/// 测试失败时也要还原桌面。
struct Cleanup;
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = Command::new("taskkill").args(["/F", "/IM", "cat-cursor.exe"]).output();
        let _ = exe(&["--restore"]).wait();
    }
}

fn check(display: &str, own: &[[u8; 4]]) {
    let foreground = unsafe { GetForegroundWindow() };
    unsafe { SetCursorPos(200, 200) }.unwrap();
    let mut child = launch(display, own);
    // CI 用处理器模拟显卡，画第一帧要几秒，期间程序不会动
    let start = Instant::now();
    wait_for("猫出现在画面上", 30, || overlay().is_some_and(|cat| Shot::take(cat, "first").dark() > 0));
    println!("{display}：等了 {:?} 才看到猫", start.elapsed());

    // 移动并跟随
    for i in 0..40 {
        unsafe { SetCursorPos(200 + i * 8, 200 + i * 5) }.unwrap();
        pump(Duration::from_millis(16));
    }
    let at = POINT { x: 512, y: 395 };
    pump(Duration::from_millis(700));
    let cat = overlay().unwrap();
    let r = rect(cat);
    assert!(r.left < at.x && at.x < r.right && r.top < at.y && at.y < r.bottom, "猫没有跟到指针旁：{r:?}");
    Shot::take(cat, &format!("{display}-follow")).assert_cat("跟随后");

    // 不挡点击、不抢焦点、不进任务栏
    let style = WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(cat, GWL_EXSTYLE) } as u32);
    for flag in [WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW] {
        assert!(style.contains(flag), "缺少窗口样式 {flag:?}");
    }
    for (x, y) in [(r.left + 60, r.bottom - 30), (r.left + 4, r.top + 4), (at.x, at.y)] {
        assert_ne!(unsafe { WindowFromPoint(POINT { x, y }) }, cat, "猫挡住了 ({x}, {y})");
    }
    assert_eq!(unsafe { GetForegroundWindow() }, foreground, "抢了焦点");

    // 点击落到下面的窗口，同时正式角色有落爪反应
    let before = CLICKS.get();
    let still = Shot::take(cat, "before-click");
    send(&[button(MOUSEEVENTF_LEFTDOWN), button(MOUSEEVENTF_LEFTUP)]);
    pump(Duration::from_millis(120));
    let clicked = Shot::take(cat, &format!("{display}-click"));
    let changed = clicked.data.iter().zip(&still.data).filter(|(p, q)| p[0].abs_diff(q[0]) > 50).count();
    assert_eq!(CLICKS.get(), before + 1, "点击没有穿透");
    assert!(changed > 20, "落爪画面未变化：{changed}");

    // 静止 10 秒：不被当作无响应，没有黑框
    let until = Instant::now() + Duration::from_secs(10);
    while Instant::now() < until {
        assert!(!unsafe { IsHungAppWindow(cat) }.as_bool(), "窗口被系统判定为无响应");
        pump(Duration::from_millis(100));
    }
    Shot::take(cat, &format!("{display}-rest")).assert_cat("静止后");

    // 系统重新加载指针后重新替换
    let dot = arrow();
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.unwrap();
    wait_for("重新加载指针后再次替换", 5, || arrow() == dot);

    // 快捷键
    press_hotkey();
    wait_for("快捷键关闭", 3, || overlay().is_none() && arrow() == own);
    press_hotkey();
    wait_for("快捷键打开", 3, || overlay().is_some() && arrow() == dot);

    // 正常退出
    assert!(exe(&["--quit"]).wait().unwrap().success());
    assert!(child.wait().unwrap().success());
    assert_all_gone(own, "正常退出");

    // 只结束主进程
    let mut child = launch(display, own);
    child.kill().unwrap();
    child.wait().unwrap();
    assert_all_gone(own, "强制结束主进程");

    // 连同子进程一起结束
    let mut child = launch(display, own);
    let done = Command::new("taskkill").args(["/F", "/T", "/PID", &child.id().to_string()]).output().unwrap();
    assert!(done.status.success());
    child.wait().unwrap();
    assert_all_gone(own, "强制结束进程树");
}

/// 播放内置操作并生成性能日志：自己退出，不动光标和系统箭头，日志里没有用户名和路径。
fn plays_back_and_logs(own: &[[u8; 4]]) {
    let file = std::env::temp_dir().join(format!("cat-cursor-perf-{}.txt", std::process::id()));
    unsafe { SetCursorPos(37, 41) }.unwrap();
    let mut child = exe(&["--perf-log", file.to_str().unwrap(), "--playback", "ci"]);
    wait_for("播放结束", 60, || {
        assert!(arrow() == own, "播放时替换了系统箭头");
        child.try_wait().unwrap().is_some()
    });
    assert!(child.wait().unwrap().success());
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.unwrap();
    assert_eq!((at.x, at.y), (37, 41), "播放时移动了真实光标");
    let text = std::fs::read_to_string(&file).unwrap();
    println!("{text}");
    if let Some(dir) = std::env::var_os("CAT_CURSOR_SHOTS") {
        std::fs::copy(&file, std::path::Path::new(&dir).join("perf-log.txt")).unwrap();
    }
    std::fs::remove_file(&file).unwrap();
    assert!(!text.contains("读不到"), "最后一段没有读到显卡占用");
    for part in
        ["==== ci ====", "刷新率", "跟随", "停手", "点击", "翻滚", "气泡", "穿满服装", "玩玩具", "踩键盘", "毛线球停住"]
    {
        assert!(text.contains(part), "日志缺少 {part}");
    }
    assert!(!text.contains(":\\") && !text.contains(&std::env::var("USERNAME").unwrap()), "日志里有路径或用户名");
    assert_all_gone(own, "播放后");
}

/// 桌面只有一个，所以各项检查放在同一个测试里依次进行。
#[test]
#[ignore = "会控制鼠标并替换系统箭头"]
fn works_on_a_real_desktop() {
    assert_eq!(copies(), 0, "请先退出正在运行的 Cat Cursor");
    let own = arrow();
    let _cleanup = Cleanup;
    let backdrop = Backdrop::new();
    pump(Duration::from_millis(300));
    assert!(unsafe { IsWindowVisible(backdrop.0) }.as_bool());

    plays_back_and_logs(&own);
    check("wgpu", &own);
    check("layered", &own);

    // 新启动的程序接替旧的，且旧程序的守护进程不会撤掉新的圆点
    let mut first = launch("wgpu", &own);
    let mut second = exe(&["--display", "layered"]);
    assert!(first.wait().unwrap().success());
    wait_for("接替", 15, || overlay().is_some() && arrow() != own);
    pump(Duration::from_secs(1));
    assert!(arrow() != own, "接替后圆点被撤掉");
    assert_eq!(copies(), 2, "应只剩新程序和它的守护进程");
    assert!(exe(&["--quit"]).wait().unwrap().success());
    assert!(second.wait().unwrap().success());
    assert_all_gone(&own, "接替后退出");
}
