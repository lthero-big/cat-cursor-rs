//! 启动参数。
use crate::follow::{FOLLOW_RATE, FOLLOW_RATE_DRAGGING};

/// 透明窗口的显示方式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    /// wgpu 直接显示（DirectComposition）。
    Wgpu,
    /// 上游的做法：离屏渲染后用 `UpdateLayeredWindow` 贴图。
    Layered,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub display: Display,
    pub follow: f64,
    pub follow_dragging: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Run(Options),
    /// 让正在运行的程序正常退出。
    Quit,
    /// 先让程序退出，再强制恢复系统指针。
    Restore,
    /// 内部使用：启动守护进程后立即退出，使守护进程脱离主程序的进程树。
    LaunchGuard(u32),
    /// 内部使用：等指定进程结束后恢复系统指针。
    Guard(u32),
}

pub const USAGE: &str = "\
cat-cursor.exe [--display wgpu|layered] [--follow 24] [--follow-drag 40]
cat-cursor.exe --quit      退出正在运行的程序
cat-cursor.exe --restore   退出程序并强制恢复系统箭头";

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let mut options = Options { display: Display::Wgpu, follow: FOLLOW_RATE, follow_dragging: FOLLOW_RATE_DRAGGING };
    let mut command = None;
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} 缺少取值\n\n{USAGE}"));
        match flag.as_str() {
            "--display" => {
                options.display = match value()?.as_str() {
                    "wgpu" => Display::Wgpu,
                    "layered" => Display::Layered,
                    other => return Err(format!("不认识的显示方式：{other}\n\n{USAGE}")),
                }
            }
            "--follow" => options.follow = rate(&value()?)?,
            "--follow-drag" => options.follow_dragging = rate(&value()?)?,
            "--quit" => command = Some(Command::Quit),
            "--restore" => command = Some(Command::Restore),
            "--launch-guard" => command = Some(Command::LaunchGuard(pid(&value()?)?)),
            "--guard" => command = Some(Command::Guard(pid(&value()?)?)),
            _ => return Err(format!("不认识的参数：{flag}\n\n{USAGE}")),
        }
    }
    Ok(command.unwrap_or(Command::Run(options)))
}

fn rate(text: &str) -> Result<f64, String> {
    text.parse().ok().filter(|r| (1.0..=200.0).contains(r)).ok_or_else(|| format!("跟随速度应为 1 到 200 的数字：{text}"))
}

fn pid(text: &str) -> Result<u32, String> {
    text.parse().map_err(|_| format!("进程号无效：{text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Command, String> {
        parse(line.split_whitespace().map(String::from))
    }

    #[test]
    fn defaults_are_the_confirmed_choices() {
        let expected = Options { display: Display::Wgpu, follow: 24.0, follow_dragging: 40.0 };
        assert_eq!(read(""), Ok(Command::Run(expected)));
    }

    #[test]
    fn reads_every_option() {
        let expected = Options { display: Display::Layered, follow: 11.0, follow_dragging: 22.0 };
        assert_eq!(read("--display layered --follow 11 --follow-drag 22"), Ok(Command::Run(expected)));
        assert_eq!(read("--quit"), Ok(Command::Quit));
        assert_eq!(read("--guard 42"), Ok(Command::Guard(42)));
    }

    #[test]
    fn rejects_bad_input() {
        for line in ["--display", "--display gl", "--follow 0", "--follow NaN", "--follow x", "--guard -1", "--what"] {
            assert!(read(line).is_err(), "{line}");
        }
    }
}
