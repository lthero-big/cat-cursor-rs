//! 守护进程：主程序被强制结束时，由它恢复系统箭头。
//!
//! 主程序先启动一个中转进程，再由中转进程启动守护进程后立即退出。这样守护进程不在主程序的
//! 进程树里，任务管理器“结束任务”连同子进程一起结束时，它仍然能工作。
use super::{pointer, Handle, Result, Running};
use std::process::{Command, Stdio};
use windows::core::HSTRING;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::System::Threading::{
    CreateEventW, OpenEventW, OpenProcess, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE,
    PROCESS_SYNCHRONIZE,
};

fn ready_event(pid: u32) -> HSTRING {
    HSTRING::from(format!("Local\\CatCursorRs.Guard.{pid}"))
}

fn spawn(flag: &str, pid: u32) -> Result<std::process::Child> {
    let mut command = Command::new(std::env::current_exe()?);
    command.args([flag, &pid.to_string()]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    Ok(command.spawn()?)
}

/// 主程序调用：启动守护进程，并等它确认已经开始守护。
pub fn start() -> Result<()> {
    let pid = std::process::id();
    let ready = Handle(unsafe { CreateEventW(None, true, false, &ready_event(pid)) }?);
    if !spawn("--launch-guard", pid)?.wait()?.success() {
        return Err("中转进程失败".into());
    }
    if unsafe { WaitForSingleObject(ready.0, 5000) } != WAIT_OBJECT_0 {
        return Err("守护进程没有响应".into());
    }
    Ok(())
}

/// 中转进程。
pub fn launch(pid: u32) -> Result<()> {
    spawn("--guard", pid).map(drop)
}

/// 守护进程：等主程序结束。主程序正常退出时也会执行一次恢复，重复恢复没有副作用。
pub fn run(pid: u32) -> Result<()> {
    let main = Handle(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }?);
    {
        let ready = Handle(unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &ready_event(pid)) }?);
        unsafe { SetEvent(ready.0) }?;
    }
    unsafe { WaitForSingleObject(main.0, INFINITE) };
    // 已有新的程序接替时不能恢复，否则会撤掉它换上的圆点。
    if let Some(_running) = Running::claim(0)? {
        pointer::reload()?;
    }
    Ok(())
}
