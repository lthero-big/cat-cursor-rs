//! 启动时换上下载好的新版本，以及换新和换回时的重启。
//!
//! 换上新版本后，旧版本的进程先恢复箭头、放开单实例锁，再启动新版本并看护它。
//! 旧版本已经证明能用，由它负责换回，新版本坏到什么程度都不影响。
use super::{exe, log, report, start, Exit, Result, UNCONFIRMED};
use crate::options::Options;
use crate::update::{self, Timing, Updates};
use cat_update::{Startup, Updater, Version, WinHttp};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::Duration;
use windows::core::{w, HSTRING};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN, SW_SHOWNORMAL};

/// 本次是怎么启动的。
#[derive(PartialEq)]
pub enum Entry {
    /// 用户手动打开。
    Manual,
    /// 不是用户亲手打开的，不打开设置窗口。
    Background,
    /// 刚换上，等待确认，由旧版本的进程看护。
    Updated,
    /// 这个新版本启动失败，已换回本程序。
    RolledBack(Version),
}

/// 程序的正常启动。更新出任何问题都不妨碍启动。
pub fn launch(options: Options, entry: Entry) -> Result<()> {
    let updating = entry == Entry::Updated;
    UNCONFIRMED.store(updating, Ordering::SeqCst);
    if !updating {
        if let Some(updater) = updater() {
            if installed(&updater) {
                return hand_over(&updater, options);
            }
        }
    }
    // 返回时箭头已经恢复，单实例锁也已放开
    if start(options, None, &entry)? == Exit::Update {
        if let Some(updater) = updater() {
            match updater.install() {
                Ok(_) => return hand_over(&updater, options),
                Err(error) => log(&format!("安装更新失败：{error}")),
            }
        }
        // 没换成，重新打开现在的版本
        spawn(options, &["--background"])?;
    }
    Ok(())
}

fn updater() -> Option<Updater> {
    let created = update::updater(exe().ok()?)?;
    created.map_err(|e| log(&format!("无法使用自动更新：{e}"))).ok()
}

fn content_store() -> Option<cat_update::content::Store> {
    let created = update::content_store(exe().ok()?)?;
    created.map_err(|e| log(&format!("无法使用内容包更新：{e}"))).ok()
}

/// 程序文件是否已经是等待确认的新版本；上次下载好的在这里换上。
fn installed(updater: &Updater) -> bool {
    match updater.recover() {
        Ok(Startup::AwaitingConfirm(_)) => return true,
        Ok(_) => {}
        // 例如正在运行的程序正在下载
        Err(error) => {
            log(&format!("检查上次的更新失败：{error}"));
            return false;
        }
    }
    if !wanted() || !matches!(updater.ready(), Ok(Some(_))) {
        return false;
    }
    updater.install().map_err(|e| log(&format!("安装更新失败：{e}"))).is_ok()
}

/// 用户有没有关闭自动更新。这时还没有取得单实例锁，所以只读文件，不打开设置。
fn wanted() -> bool {
    let read = || {
        let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DeskPaw").join("settings.json");
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(path).ok()?).ok()?.get("autoUpdate")?.as_bool()
    };
    read().unwrap_or(true)
}

/// 启动新版本并看护到它确认为止。它启动失败时换回并重新打开旧版本。
fn hand_over(updater: &Updater, options: Options) -> Result<()> {
    let ending = || unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
    match update::supervise(updater, || spawn(options, &["--updated"]), ending, log) {
        Ok(None) => {}
        Ok(Some(failed)) => {
            spawn(options, &["--rolled-back", &failed.to_string()])?;
        }
        Err(error) => report(&format!("新版本启动失败，也没能换回旧版：{error}\n\n请重新下载：{}", update::page())),
    }
    Ok(())
}

fn spawn(options: Options, flags: &[&str]) -> std::io::Result<Child> {
    let exe = exe().map_err(|e| std::io::Error::other(e.to_string()))?;
    let mut command = Command::new(exe);
    command.args(flags).args(options.args()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command.spawn()
}

/// 开始在后台加载已安装内容包并按设置检查更新。
pub fn watch(auto: bool) -> Updates {
    let Some(updater) = updater() else { return Updates::off() };
    let content = content_store();
    let http = || {
        // 让出处理器给绘制
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
        Box::new(WinHttp::new(Duration::from_secs(30))) as Box<dyn cat_update::Http>
    };
    Updates::start_with_content(updater, content, http, auto, Timing::default(), log)
}

/// 用浏览器打开下载页。
pub fn open_page() {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(update::page()), None, None, SW_SHOWNORMAL) };
}
