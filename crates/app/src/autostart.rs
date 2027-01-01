//! 开机自动启动的核心状态、命令行格式和注册表读写流程（平台无关部分）。
//!
//! 开关状态以系统里的实际登记为准，不另存一份到设置文件。
//! Windows 注册表读写实现在 `platform/windows/autostart.rs`。
use std::path::Path;

/// 默认登记名称；自动测试可通过 `DESKPAW_AUTOSTART_NAME` 指定隔离键名。
pub const DEFAULT_NAME: &str = "DeskPaw";
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
pub const ARG_BACKGROUND: &str = "--background";

/// 设置页「开机自动启动」开关需要展示的状态快照。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutostartState {
    pub supported: bool,
    pub enabled: bool,
    /// 用户在任务管理器「启动应用」里禁用了该项。开关如实显示关闭，点击开启后恢复。
    pub disabled_by_system: bool,
    /// 最近一次写入失败时的简短原因。
    pub error: Option<String>,
}

impl Default for AutostartState {
    fn default() -> Self {
        Self::off()
    }
}

impl AutostartState {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn unsupported() -> Self {
        Self { supported: false, enabled: false, disabled_by_system: false, error: None }
    }

    pub fn off() -> Self {
        Self { supported: true, enabled: false, disabled_by_system: false, error: None }
    }

    pub fn on() -> Self {
        Self { supported: true, enabled: true, disabled_by_system: false, error: None }
    }

    pub fn disabled_by_system() -> Self {
        Self { supported: true, enabled: false, disabled_by_system: true, error: None }
    }

    pub fn with_error(mut self, reason: impl Into<String>) -> Self {
        self.error = Some(reason.into());
        self
    }
}

/// 系统里当前实际的开机启动登记情况。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Registration {
    /// 未登记。
    Off,
    /// 已登记且未被系统（任务管理器）禁用，附当前登记的命令行。
    Enabled(String),
    /// `Run` 里有登记，但被任务管理器「启动应用」禁用。
    DisabledBySystem(String),
}

/// 返回本次使用的登记名称。测试用 `DESKPAW_AUTOSTART_NAME` 隔离，默认使用 `DeskPaw`。
pub fn value_name() -> String {
    std::env::var("DESKPAW_AUTOSTART_NAME")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .unwrap_or_else(|| DEFAULT_NAME.to_owned())
}

/// 把程序路径格式化为带引号并附带 `--background` 的启动命令行。
/// 路径含空格或中文时保持完整；短路径自动去掉 Windows 的 `\\?\` 前缀。
pub fn format_command(exe: &Path) -> String {
    let raw = exe.to_string_lossy();
    let cleaned = strip_verbatim_prefix(&raw);
    format!("\"{cleaned}\" {ARG_BACKGROUND}")
}

fn strip_verbatim_prefix(raw: &str) -> String {
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        let candidate = format!(r"\\{unc}");
        if candidate.encode_utf16().count() < 260 {
            return candidate;
        }
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && rest.encode_utf16().count() < 260
        {
            return rest.to_owned();
        }
    }
    raw.to_owned()
}

/// 按 Windows 规则拆出命令行里的可执行文件路径与参数（支持带空格和中文的引号路径）。
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_command(command: &str) -> Option<(String, Vec<String>)> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (exe, rest) = if let Some(after_open) = trimmed.strip_prefix('"') {
        let end = after_open.find('"')?;
        let exe = after_open[..end].trim();
        if exe.is_empty() {
            return None;
        }
        (exe.to_owned(), &after_open[end + 1..])
    } else {
        let mut split = trimmed.splitn(2, char::is_whitespace);
        let exe = split.next()?.trim();
        if exe.is_empty() {
            return None;
        }
        (exe.to_owned(), split.next().unwrap_or(""))
    };
    let mut args = Vec::new();
    let mut chars = rest.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        let mut arg = String::new();
        if c == '"' {
            chars.next();
            for ch in chars.by_ref() {
                if ch == '"' {
                    break;
                }
                arg.push(ch);
            }
        } else {
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() {
                    break;
                }
                arg.push(ch);
                chars.next();
            }
        }
        if !arg.is_empty() {
            args.push(arg);
        }
    }
    Some((exe, args))
}

/// 判断 `StartupApproved\Run` 的二进制值是否处于禁用状态。
/// Windows 中首位偶数（如 `0x02`、`0x06`）为启用，奇数（如 `0x03`、`0x01`、`0x07`）为禁用。
pub fn is_approved_disabled(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| b & 1 != 0)
}

/// 防止把自动更新工作目录（`*.update`）里的临时文件写进开机启动项。
pub fn is_inside_update_dir(exe: &Path) -> bool {
    let raw = exe.to_string_lossy();
    raw.rsplit(['/', '\\'])
        .nth(1)
        .is_some_and(|name| name.to_ascii_lowercase().ends_with(".update"))
}

/// 截断为适合设置页单行显示的简短原因，不泄露内部路径。
pub fn shorten_reason(why: &str) -> String {
    let line = why.lines().next().unwrap_or(why).trim();
    if line.is_empty() {
        return "系统拒绝修改".into();
    }
    let mut out = String::new();
    for (i, ch) in line.chars().enumerate() {
        if i == 22 {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    out
}

/// 抽象系统启动项读写接口，便于跨平台单元测试和故障注入。
pub trait Backend {
    fn read_run(&self, name: &str) -> Result<Option<String>, String>;
    fn write_run(&self, name: &str, command: &str) -> Result<(), String>;
    fn delete_run(&self, name: &str) -> Result<(), String>;
    fn read_approved(&self, name: &str) -> Result<Option<Vec<u8>>, String>;
    fn delete_approved(&self, name: &str) -> Result<(), String>;
}

/// 读取当前实际的登记状态。
pub fn read_registration(backend: &dyn Backend, name: &str) -> Result<Registration, String> {
    let Some(cmd) = backend.read_run(name)?.filter(|s| !s.trim().is_empty()) else {
        return Ok(Registration::Off);
    };
    if let Some(bytes) = backend.read_approved(name)? {
        if is_approved_disabled(&bytes) {
            return Ok(Registration::DisabledBySystem(cmd));
        }
    }
    Ok(Registration::Enabled(cmd))
}

/// 读取供设置页显示的当前开关状态。
pub fn read_state(backend: &dyn Backend, name: &str) -> AutostartState {
    match read_registration(backend, name) {
        Ok(Registration::Off) => AutostartState::off(),
        Ok(Registration::Enabled(_)) => AutostartState::on(),
        Ok(Registration::DisabledBySystem(_)) => AutostartState::disabled_by_system(),
        Err(why) => AutostartState::off().with_error(format!("读取失败：{}", shorten_reason(&why))),
    }
}

/// 开启或关闭开机自动启动；失败时回读真实状态，确保开关回到原状态并附简短原因。
pub fn set_enabled(backend: &dyn Backend, name: &str, exe: &Path, enable: bool) -> AutostartState {
    if enable {
        let cmd = format_command(exe);
        if let Err(why) = backend.write_run(name, &cmd) {
            return read_state_preserving_fallback(backend, name, false)
                .with_error(format!("无法开启：{}", shorten_reason(&why)));
        }
        // 仅在被任务管理器禁用时才清理禁用标记，恢复为开启状态。
        match backend.read_approved(name) {
            Ok(Some(bytes)) if is_approved_disabled(&bytes) => {
                if let Err(why) = backend.delete_approved(name) {
                    return read_state_preserving_fallback(backend, name, false)
                        .with_error(format!("无法恢复：{}", shorten_reason(&why)));
                }
            }
            Ok(_) => {}
            Err(why) => {
                return read_state_preserving_fallback(backend, name, false)
                    .with_error(format!("读取状态失败：{}", shorten_reason(&why)));
            }
        }
        read_state(backend, name)
    } else {
        if let Err(why) = backend.delete_run(name) {
            return read_state_preserving_fallback(backend, name, true)
                .with_error(format!("无法关闭：{}", shorten_reason(&why)));
        }
        if let Err(why) = backend.delete_approved(name) {
            return read_state_preserving_fallback(backend, name, false)
                .with_error(format!("清理残余失败：{}", shorten_reason(&why)));
        }
        read_state(backend, name)
    }
}

fn read_state_preserving_fallback(backend: &dyn Backend, name: &str, fallback_enabled: bool) -> AutostartState {
    match read_registration(backend, name) {
        Ok(Registration::Off) => AutostartState::off(),
        Ok(Registration::Enabled(_)) => AutostartState::on(),
        Ok(Registration::DisabledBySystem(_)) => AutostartState::disabled_by_system(),
        Err(_) => {
            if fallback_enabled {
                AutostartState::on()
            } else {
                AutostartState::off()
            }
        }
    }
}

/// 程序启动后在后台核对路径：仅当开机启动处于“已开启且未被系统禁用”状态、且路径发生变化时更新。
/// 返回 `Ok(true)` 表示已改写为新路径；未开启或已被任务管理器禁用时绝不改动注册表。
pub fn sync_moved_exe(backend: &dyn Backend, name: &str, exe: &Path) -> Result<bool, String> {
    if is_inside_update_dir(exe) {
        return Ok(false);
    }
    match read_registration(backend, name)? {
        Registration::Enabled(existing) => {
            let expected = format_command(exe);
            if existing != expected {
                backend.write_run(name, &expected)?;
                return Ok(true);
            }
            Ok(false)
        }
        Registration::Off | Registration::DisabledBySystem(_) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;

    #[derive(Default)]
    struct MockRegistry {
        run: RefCell<HashMap<String, String>>,
        approved: RefCell<HashMap<String, Vec<u8>>>,
        writes: RefCell<usize>,
        fail_write_run: Option<String>,
        fail_delete_run: Option<String>,
        fail_delete_approved: Option<String>,
    }

    impl Backend for MockRegistry {
        fn read_run(&self, name: &str) -> Result<Option<String>, String> {
            Ok(self.run.borrow().get(name).cloned())
        }

        fn write_run(&self, name: &str, command: &str) -> Result<(), String> {
            if let Some(err) = &self.fail_write_run {
                return Err(err.clone());
            }
            *self.writes.borrow_mut() += 1;
            self.run.borrow_mut().insert(name.to_owned(), command.to_owned());
            Ok(())
        }

        fn delete_run(&self, name: &str) -> Result<(), String> {
            if let Some(err) = &self.fail_delete_run {
                return Err(err.clone());
            }
            *self.writes.borrow_mut() += 1;
            self.run.borrow_mut().remove(name);
            Ok(())
        }

        fn read_approved(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
            Ok(self.approved.borrow().get(name).cloned())
        }

        fn delete_approved(&self, name: &str) -> Result<(), String> {
            if let Some(err) = &self.fail_delete_approved {
                return Err(err.clone());
            }
            *self.writes.borrow_mut() += 1;
            self.approved.borrow_mut().remove(name);
            Ok(())
        }
    }

    #[test]
    fn formats_and_parses_unicode_and_spaced_paths() {
        let path = PathBuf::from(r"C:\Program Files\我的桌宠 DeskPaw\deskpaw.exe");
        let cmd = format_command(&path);
        assert_eq!(cmd, r#""C:\Program Files\我的桌宠 DeskPaw\deskpaw.exe" --background"#);
        let (exe, args) = parse_command(&cmd).unwrap();
        assert_eq!(exe, r"C:\Program Files\我的桌宠 DeskPaw\deskpaw.exe");
        assert_eq!(args, vec!["--background"]);

        // 去掉短路径的 \\?\ 前缀
        let verbatim = PathBuf::from(r"\\?\D:\中文 文件夹\deskpaw.exe");
        assert_eq!(format_command(&verbatim), r#""D:\中文 文件夹\deskpaw.exe" --background"#);

        // UNC 路径同样保留网络前缀
        let unc = PathBuf::from(r"\\?\UNC\server\share\桌爪\deskpaw.exe");
        assert_eq!(format_command(&unc), r#""\\server\share\桌爪\deskpaw.exe" --background"#);
    }

    #[test]
    fn detects_startup_approved_disabled_flags() {
        assert!(!is_approved_disabled(&[]));
        assert!(!is_approved_disabled(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_approved_disabled(&[0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_approved_disabled(&[0x03, 0, 0, 0, 0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0]));
        assert!(is_approved_disabled(&[0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_approved_disabled(&[0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn enable_disable_and_clean_residue() {
        let reg = MockRegistry::default();
        let exe = Path::new(r"C:\Apps\DeskPaw\deskpaw.exe");
        assert_eq!(read_state(&reg, "TestPaw"), AutostartState::off());

        let on = set_enabled(&reg, "TestPaw", exe, true);
        assert_eq!(on, AutostartState::on());
        assert_eq!(reg.read_run("TestPaw").unwrap().as_deref(), Some(r#""C:\Apps\DeskPaw\deskpaw.exe" --background"#));

        // 模拟 Windows 生成了 StartupApproved 启用记录；关闭后两处都要清干净。
        reg.approved.borrow_mut().insert("TestPaw".into(), vec![0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let off = set_enabled(&reg, "TestPaw", exe, false);
        assert_eq!(off, AutostartState::off());
        assert!(reg.run.borrow().is_empty());
        assert!(reg.approved.borrow().is_empty());
    }

    #[test]
    fn syncs_path_when_moved_and_skips_when_unchanged_or_off() {
        let reg = MockRegistry::default();
        let old_exe = Path::new(r"C:\Old Dir\deskpaw.exe");
        let new_exe = Path::new(r"D:\新 目录\DeskPaw\deskpaw.exe");

        // 关闭时不写注册表
        assert_eq!(sync_moved_exe(&reg, "TestPaw", old_exe), Ok(false));
        assert_eq!(*reg.writes.borrow(), 0);

        set_enabled(&reg, "TestPaw", old_exe, true);
        let writes_after_enable = *reg.writes.borrow();

        // 路径未变时不重复写注册表
        assert_eq!(sync_moved_exe(&reg, "TestPaw", old_exe), Ok(false));
        assert_eq!(*reg.writes.borrow(), writes_after_enable);

        // 移到含空格和中文的新文件夹：自动改为新路径
        assert_eq!(sync_moved_exe(&reg, "TestPaw", new_exe), Ok(true));
        assert_eq!(reg.read_run("TestPaw").unwrap().as_deref(), Some(r#""D:\新 目录\DeskPaw\deskpaw.exe" --background"#));

        // 更新目录里的临时 exe 不覆盖正式路径
        let staged = Path::new(r"D:\新 目录\DeskPaw\deskpaw.update\old.exe");
        assert_eq!(sync_moved_exe(&reg, "TestPaw", staged), Ok(false));
        assert_eq!(reg.read_run("TestPaw").unwrap().as_deref(), Some(r#""D:\新 目录\DeskPaw\deskpaw.exe" --background"#));
    }

    #[test]
    fn respects_task_manager_disable_until_user_re_enables() {
        let reg = MockRegistry::default();
        let old_exe = Path::new(r"C:\Old\deskpaw.exe");
        let new_exe = Path::new(r"D:\New\deskpaw.exe");
        set_enabled(&reg, "TestPaw", old_exe, true);

        // 模拟用户在任务管理器「启动应用」里禁用
        let disabled_blob = vec![0x03, 0x00, 0x00, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        reg.approved.borrow_mut().insert("TestPaw".into(), disabled_blob.clone());

        // 如实显示关闭
        let state = read_state(&reg, "TestPaw");
        assert!(!state.enabled);
        assert!(state.disabled_by_system);
        assert_eq!(state.error, None);

        // 启动时程序不得自己改回来，即使路径变了也不改
        let writes_before = *reg.writes.borrow();
        assert_eq!(sync_moved_exe(&reg, "TestPaw", new_exe), Ok(false));
        assert_eq!(*reg.writes.borrow(), writes_before);
        assert_eq!(reg.approved.borrow().get("TestPaw"), Some(&disabled_blob));
        assert_eq!(reg.read_run("TestPaw").unwrap().as_deref(), Some(r#""C:\Old\deskpaw.exe" --background"#));

        // 用户在设置里重新打开：恢复启用并更新到当前路径
        let restored = set_enabled(&reg, "TestPaw", new_exe, true);
        assert_eq!(restored, AutostartState::on());
        assert_eq!(reg.read_run("TestPaw").unwrap().as_deref(), Some(r#""D:\New\deskpaw.exe" --background"#));
        assert!(!reg.approved.borrow().contains_key("TestPaw"));
    }

    #[test]
    fn write_failures_revert_state_and_show_short_reason() {
        let mut reg = MockRegistry::default();
        let exe = Path::new(r"C:\Apps\deskpaw.exe");

        // 开启时写 Run 失败：开关保持关闭，显示简短原因
        reg.fail_write_run = Some("注册表拒绝写入".into());
        let failed_on = set_enabled(&reg, "TestPaw", exe, true);
        assert!(!failed_on.enabled);
        assert_eq!(failed_on.error.as_deref(), Some("无法开启：注册表拒绝写入"));

        // 正常开启后，关闭时删除 Run 失败：开关回到开启，显示简短原因
        reg.fail_write_run = None;
        assert!(set_enabled(&reg, "TestPaw", exe, true).enabled);
        reg.fail_delete_run = Some("权限不足".into());
        let failed_off = set_enabled(&reg, "TestPaw", exe, false);
        assert!(failed_off.enabled);
        assert_eq!(failed_off.error.as_deref(), Some("无法关闭：权限不足"));

        // 被任务管理器禁用后，用户重新打开时清理 StartupApproved 失败：仍保持关闭并提示原因
        reg.fail_delete_run = None;
        reg.approved.borrow_mut().insert("TestPaw".into(), vec![0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        reg.fail_delete_approved = Some("系统策略禁止修改".into());
        let failed_restore = set_enabled(&reg, "TestPaw", exe, true);
        assert!(!failed_restore.enabled);
        assert!(failed_restore.disabled_by_system);
        assert_eq!(failed_restore.error.as_deref(), Some("无法恢复：系统策略禁止修改"));
    }
}
