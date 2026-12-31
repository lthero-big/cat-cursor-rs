//! 启动参数。
use cat_update::Version;
use std::path::PathBuf;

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

impl Default for Options {
    fn default() -> Self {
        Self { display: Display::Wgpu, follow: 24.0, follow_dragging: 40.0 }
    }
}

impl Options {
    /// 更新后重启时原样传给新程序的参数，只写与默认不同的。
    pub fn args(&self) -> Vec<String> {
        let usual = Self::default();
        let mut args = Vec::new();
        let mut add = |flag: &str, value: String| args.extend([flag.into(), value]);
        if self.display != usual.display {
            add("--display", "layered".into());
        }
        if self.follow != usual.follow {
            add("--follow", self.follow.to_string());
        }
        if self.follow_dragging != usual.follow_dragging {
            add("--follow-drag", self.follow_dragging.to_string());
        }
        args
    }
}

/// 性能记录。
#[derive(Clone, Debug, PartialEq)]
pub struct Perf {
    /// 结果追加到这个文件。
    pub log: PathBuf,
    /// 播放内置操作后自动退出，结果用这个名称区分。没有时记录正常使用。
    pub playback: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// 不带参数，即双击程序。同一个程序已在运行时只打开它的设置窗口。
    Open,
    /// 带参数的手动启动，总是接替正在运行的程序。
    Run(Options),
    /// 与 `Run` 相同，但不打开设置窗口。不是用户亲手打开时用，例如更新没换成时的重启。
    Background(Options),
    /// 与 `Run` 相同，同时记录性能。
    Measure(Options, Perf),
    /// 内部使用：刚换上的新版本。正常运行一会儿后要确认，否则会被换回旧版。
    /// 旧版本用 `--updated` 启动新版本，所以这个参数以后不能改名。
    Updated(Options),
    /// 内部使用：指定的新版本启动失败，已换回本程序。
    RolledBack(Options, Version),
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
deskpaw.exe [--display wgpu|layered] [--follow 24] [--follow-drag 40]
deskpaw.exe --perf-log 文件 [--playback 名称]   记录性能；加 --playback 时播放内置操作后退出
deskpaw.exe --background   启动时不打开设置窗口，可与上面第一行的参数合用
deskpaw.exe --quit      退出正在运行的程序
deskpaw.exe --restore   退出程序并强制恢复系统箭头";

pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter().peekable();
    if args.peek().is_none() {
        return Ok(Command::Open);
    }
    let mut options = Options::default();
    let mut command = None;
    let (mut background, mut updated, mut rolled_back) = (false, false, None);
    let (mut log, mut playback) = (None, None);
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
            "--perf-log" => log = Some(PathBuf::from(value()?)),
            "--playback" => playback = Some(value()?),
            "--background" => background = true,
            "--updated" => updated = true,
            "--rolled-back" => rolled_back = Some(value()?.parse::<Version>()?),
            "--quit" => command = Some(Command::Quit),
            "--restore" => command = Some(Command::Restore),
            "--launch-guard" => command = Some(Command::LaunchGuard(pid(&value()?)?)),
            "--guard" => command = Some(Command::Guard(pid(&value()?)?)),
            _ => return Err(format!("不认识的参数：{flag}\n\n{USAGE}")),
        }
    }
    if playback.is_some() && log.is_none() {
        return Err(format!("--playback 要和 --perf-log 一起用\n\n{USAGE}"));
    }
    Ok(command.unwrap_or(match log {
        Some(log) => Command::Measure(options, Perf { log, playback }),
        None if updated => Command::Updated(options),
        None => match rolled_back {
            Some(version) => Command::RolledBack(options, version),
            None if background => Command::Background(options),
            None => Command::Run(options),
        },
    }))
}

fn rate(text: &str) -> Result<f64, String> {
    text.parse()
        .ok()
        .filter(|r| (1.0..=200.0).contains(r))
        .ok_or_else(|| format!("跟随速度应为 1 到 200 的数字：{text}"))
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
        assert_eq!(read(""), Ok(Command::Open));
        assert_eq!(Options::default(), expected);
        // 试玩脚本用它接替正在运行的程序，即使写的就是默认值
        assert_eq!(read("--display wgpu"), Ok(Command::Run(expected)));
    }

    #[test]
    fn reads_every_option() {
        let expected = Options { display: Display::Layered, follow: 11.0, follow_dragging: 22.0 };
        assert_eq!(read("--display layered --follow 11 --follow-drag 22"), Ok(Command::Run(expected)));
        assert_eq!(read("--quit"), Ok(Command::Quit));
        let perf = |playback: Option<&str>| Perf { log: "a.txt".into(), playback: playback.map(String::from) };
        let usual = Options { display: Display::Wgpu, follow: 24.0, follow_dragging: 40.0 };
        assert_eq!(read("--perf-log a.txt"), Ok(Command::Measure(usual, perf(None))));
        assert_eq!(read("--playback new --perf-log a.txt"), Ok(Command::Measure(usual, perf(Some("new")))));
        assert_eq!(read("--guard 42"), Ok(Command::Guard(42)));
    }

    #[test]
    fn restart_keeps_the_options() {
        for line in ["", "--display layered --follow 11.5 --follow-drag 22"] {
            let Ok(Command::Background(options)) = read(&format!("--background {line}")) else { panic!("{line}") };
            assert_eq!(options.args().join(" "), line);
            assert_eq!(read(&format!("--updated {line}")), Ok(Command::Updated(options)));
            let back = Command::RolledBack(options, Version(0, 2, 0));
            assert_eq!(read(&format!("--rolled-back 0.2.0 {line}")), Ok(back));
        }
    }

    #[test]
    fn rejects_bad_input() {
        for line in [
            "--display",
            "--display gl",
            "--follow 0",
            "--follow NaN",
            "--follow x",
            "--guard -1",
            "--rolled-back x",
            "--what",
            "--playback a",
        ] {
            assert!(read(line).is_err(), "{line}");
        }
    }
}
