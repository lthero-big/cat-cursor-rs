//! Windows 当前用户开机自动启动（`HKCU\...\Run` 与 `StartupApproved\Run`）。
//! 不需要管理员权限，不弹权限提示。
use super::{exe, fault, log};
use crate::autostart::{self, AutostartState, Backend, APPROVED_KEY, RUN_KEY};
use std::path::{Path, PathBuf};
use windows::core::HSTRING;
use windows::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
    ERROR_WRITE_PROTECT, WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_BINARY, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE,
    REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
};

struct RegKey(HKEY);
impl Drop for RegKey {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn friendly_error(err: WIN32_ERROR) -> String {
    match err {
        ERROR_ACCESS_DENIED => "系统拒绝写入启动项".into(),
        ERROR_WRITE_PROTECT => "注册表只读".into(),
        other => format!("系统拒绝修改（错误码 {}）", other.0),
    }
}

fn open_key(subkey: &str, access: REG_SAM_FLAGS) -> Result<Option<RegKey>, String> {
    let mut handle = HKEY::default();
    let subkey = HSTRING::from(subkey);
    let err = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &subkey, Some(0), access, &mut handle) };
    if err == ERROR_SUCCESS {
        Ok(Some(RegKey(handle)))
    } else if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        Ok(None)
    } else {
        Err(friendly_error(err))
    }
}

fn create_key(subkey: &str, access: REG_SAM_FLAGS) -> Result<RegKey, String> {
    let mut handle = HKEY::default();
    let subkey = HSTRING::from(subkey);
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey,
            Some(0),
            None,
            REG_OPTION_NON_VOLATILE,
            access,
            None,
            &mut handle,
            None,
        )
    };
    if err == ERROR_SUCCESS {
        Ok(RegKey(handle))
    } else {
        Err(friendly_error(err))
    }
}

fn query_bytes(key: HKEY, name: &str) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>, String> {
    let value_name = HSTRING::from(name);
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let err = unsafe { RegQueryValueExW(key, &value_name, None, Some(&mut kind), None, Some(&mut size)) };
    if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    if err != ERROR_SUCCESS && err != ERROR_MORE_DATA {
        return Err(friendly_error(err));
    }
    if size == 0 {
        return Ok(Some((kind, Vec::new())));
    }
    let mut buf = vec![0u8; size as usize];
    let err =
        unsafe { RegQueryValueExW(key, &value_name, None, Some(&mut kind), Some(buf.as_mut_ptr()), Some(&mut size)) };
    if err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        return Ok(None);
    }
    if err != ERROR_SUCCESS {
        return Err(friendly_error(err));
    }
    buf.truncate(size as usize);
    Ok(Some((kind, buf)))
}

fn delete_value(subkey: &str, name: &str) -> Result<(), String> {
    let Some(key) = open_key(subkey, KEY_SET_VALUE)? else {
        return Ok(());
    };
    let value_name = HSTRING::from(name);
    let err = unsafe { RegDeleteValueW(key.0, &value_name) };
    if err == ERROR_SUCCESS || err == ERROR_FILE_NOT_FOUND || err == ERROR_PATH_NOT_FOUND {
        Ok(())
    } else {
        Err(friendly_error(err))
    }
}

/// 真实的当前用户注册表后端（仅操作 `HKEY_CURRENT_USER`）。
pub struct WindowsRegistry {
    run_key: String,
    approved_key: String,
}

impl Default for WindowsRegistry {
    fn default() -> Self {
        Self { run_key: RUN_KEY.into(), approved_key: APPROVED_KEY.into() }
    }
}

impl Backend for WindowsRegistry {
    fn read_run(&self, name: &str) -> Result<Option<String>, String> {
        let Some(key) = open_key(&self.run_key, KEY_QUERY_VALUE)? else {
            return Ok(None);
        };
        let Some((kind, bytes)) = query_bytes(key.0, name)? else {
            return Ok(None);
        };
        if kind != REG_SZ && kind != REG_EXPAND_SZ {
            return Ok(None);
        }
        let mut wide: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        while wide.last() == Some(&0) {
            wide.pop();
        }
        Ok(Some(String::from_utf16_lossy(&wide)))
    }

    fn write_run(&self, name: &str, command: &str) -> Result<(), String> {
        if fault::on("autostart-error") {
            return Err("测试：写入失败".into());
        }
        let key = create_key(&self.run_key, KEY_SET_VALUE)?;
        let value_name = HSTRING::from(name);
        let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes: Vec<u8> = wide.into_iter().flat_map(u16::to_le_bytes).collect();
        let err = unsafe { RegSetValueExW(key.0, &value_name, Some(0), REG_SZ, Some(&bytes)) };
        if err == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(friendly_error(err))
        }
    }

    fn delete_run(&self, name: &str) -> Result<(), String> {
        if fault::on("autostart-error") {
            return Err("测试：删除失败".into());
        }
        delete_value(&self.run_key, name)
    }

    fn read_approved(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let Some(key) = open_key(&self.approved_key, KEY_QUERY_VALUE)? else {
            return Ok(None);
        };
        let Some((kind, bytes)) = query_bytes(key.0, name)? else {
            return Ok(None);
        };
        if kind != REG_BINARY {
            return Ok(None);
        }
        Ok(Some(bytes))
    }

    fn delete_approved(&self, name: &str) -> Result<(), String> {
        if fault::on("autostart-error") {
            return Err("测试：清理残余失败".into());
        }
        delete_value(&self.approved_key, name)
    }
}

/// 读取当前用户注册表里的实际开机启动状态。
pub fn read_state() -> AutostartState {
    let reg = WindowsRegistry::default();
    let name = autostart::value_name();
    autostart::read_state(&reg, &name)
}

/// 立即开启或关闭开机自动启动；失败时开关回到原状态并附简短原因。
pub fn set_enabled(enable: bool) -> AutostartState {
    let reg = WindowsRegistry::default();
    let name = autostart::value_name();
    let path = match exe() {
        Ok(p) => p,
        Err(_) => return autostart::read_state(&reg, &name).with_error("无法获取程序路径"),
    };
    set_enabled_for(&reg, &name, &path, enable)
}

fn set_enabled_for(reg: &dyn Backend, name: &str, path: &Path, enable: bool) -> AutostartState {
    let state = autostart::set_enabled(reg, name, path, enable);
    if let Some(err) = &state.error {
        log(&format!("开机自动启动修改失败：{err}"));
    }
    state
}

/// 首帧显示之后在后台线程核对：已开启且程序换了文件夹时把登记改为新路径。
/// 未开启或被任务管理器禁用时不写注册表，不阻塞首帧也不常驻线程。
pub fn sync_moved_exe_async(path: PathBuf) {
    let _ = std::thread::Builder::new().name("autostart-sync".into()).spawn(move || {
        let reg = WindowsRegistry::default();
        let name = autostart::value_name();
        match autostart::sync_moved_exe(&reg, &name, &path) {
            Ok(true) => log("开机自动启动路径已更新为当前程序位置"),
            Ok(false) => {}
            Err(why) => log(&format!("核对开机自动启动路径失败：{why}")),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static SEQ: AtomicU32 = AtomicU32::new(1);

    /// 使用独立的测试键名，测试结束或 panic 时自动清理，绝不改动真实的 `DeskPaw` 启动项。
    struct TestEntry {
        name: String,
        reg: WindowsRegistry,
    }

    impl TestEntry {
        fn new(tag: &str) -> Self {
            let n = SEQ.fetch_add(1, Ordering::Relaxed);
            let name = format!("DeskPawUnitTest.{tag}.{}.{n}", std::process::id());
            let entry = Self { name, reg: WindowsRegistry::default() };
            entry.cleanup();
            entry
        }

        fn set_approved_bytes(&self, bytes: &[u8]) {
            let key = create_key(&self.reg.approved_key, KEY_SET_VALUE).unwrap();
            let value_name = HSTRING::from(&self.name);
            let err = unsafe { RegSetValueExW(key.0, &value_name, Some(0), REG_BINARY, Some(bytes)) };
            assert_eq!(err, ERROR_SUCCESS);
        }

        fn cleanup(&self) {
            let _ = delete_value(&self.reg.run_key, &self.name);
            let _ = delete_value(&self.reg.approved_key, &self.name);
        }
    }

    impl Drop for TestEntry {
        fn drop(&mut self) {
            self.cleanup();
        }
    }

    #[test]
    fn registry_read_write_delete_and_unicode_path() {
        let entry = TestEntry::new("rw");
        let name = entry.name.clone();
        let exe_path = PathBuf::from(r"C:\测试 目录\DeskPaw Space\deskpaw.exe");

        assert_eq!(autostart::read_state(&entry.reg, &name), AutostartState::off());
        assert_eq!(entry.reg.read_run(&name).unwrap(), None);

        let on = set_enabled_for(&entry.reg, &name, &exe_path, true);
        assert_eq!(on, AutostartState::on());
        let stored = entry.reg.read_run(&name).unwrap().expect("应已写入 Run");
        assert_eq!(stored, r#""C:\测试 目录\DeskPaw Space\deskpaw.exe" --background"#);
        let (parsed_exe, parsed_args) = autostart::parse_command(&stored).unwrap();
        assert_eq!(parsed_exe, r"C:\测试 目录\DeskPaw Space\deskpaw.exe");
        assert_eq!(parsed_args, vec!["--background"]);

        // 模拟存在 StartupApproved 记录，关闭时一并删净不留残余
        entry.set_approved_bytes(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let off = set_enabled_for(&entry.reg, &name, &exe_path, false);
        assert_eq!(off, AutostartState::off());
        assert_eq!(entry.reg.read_run(&name).unwrap(), None);
        assert_eq!(entry.reg.read_approved(&name).unwrap(), None);
    }

    #[test]
    fn registry_path_change_and_task_manager_disable() {
        let entry = TestEntry::new("move");
        let old_exe = PathBuf::from(r"C:\旧目录\DeskPaw\deskpaw.exe");
        let new_exe = PathBuf::from(r"D:\新 目录\中文 DeskPaw\deskpaw.exe");
        let newer_exe = PathBuf::from(r"E:\最终 目录\deskpaw.exe");

        assert!(set_enabled_for(&entry.reg, &entry.name, &old_exe, true).enabled);
        assert_eq!(autostart::sync_moved_exe(&entry.reg, &entry.name, &new_exe), Ok(true));
        assert_eq!(
            entry.reg.read_run(&entry.name).unwrap().as_deref(),
            Some(r#""D:\新 目录\中文 DeskPaw\deskpaw.exe" --background"#)
        );
        // 再次同步相同路径不再改动
        assert_eq!(autostart::sync_moved_exe(&entry.reg, &entry.name, &new_exe), Ok(false));

        // 模拟任务管理器「启动应用」禁用：首位 0x03 + 8 字节时间戳
        let disabled = [0x03u8, 0, 0, 0, 0x10, 0x20, 0x30, 0x40, 0x50, 0x60, 0x70, 0x80];
        entry.set_approved_bytes(&disabled);
        let state = autostart::read_state(&entry.reg, &entry.name);
        assert!(!state.enabled);
        assert!(state.disabled_by_system);

        // 启动核对不得自己改回来，也不得改动原路径
        assert_eq!(autostart::sync_moved_exe(&entry.reg, &entry.name, &newer_exe), Ok(false));
        assert_eq!(entry.reg.read_approved(&entry.name).unwrap().as_deref(), Some(disabled.as_slice()));
        assert_eq!(
            entry.reg.read_run(&entry.name).unwrap().as_deref(),
            Some(r#""D:\新 目录\中文 DeskPaw\deskpaw.exe" --background"#)
        );

        // 用户在设置里重新打开后才恢复，并写入当前路径
        let restored = set_enabled_for(&entry.reg, &entry.name, &newer_exe, true);
        assert_eq!(restored, AutostartState::on());
        assert_eq!(
            entry.reg.read_run(&entry.name).unwrap().as_deref(),
            Some(r#""E:\最终 目录\deskpaw.exe" --background"#)
        );
        assert_eq!(entry.reg.read_approved(&entry.name).unwrap(), None);
    }

    #[test]
    fn registry_write_failure_keeps_original_state() {
        let entry = TestEntry::new("fail");
        let exe_path = PathBuf::from(r"C:\DeskPaw\deskpaw.exe");

        // 包装真实注册表后端，注入写入失败
        struct FailingWrite<'a>(&'a WindowsRegistry);
        impl Backend for FailingWrite<'_> {
            fn read_run(&self, name: &str) -> Result<Option<String>, String> {
                self.0.read_run(name)
            }
            fn write_run(&self, _name: &str, _command: &str) -> Result<(), String> {
                Err(friendly_error(ERROR_ACCESS_DENIED))
            }
            fn delete_run(&self, _name: &str) -> Result<(), String> {
                Err(friendly_error(ERROR_ACCESS_DENIED))
            }
            fn read_approved(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
                self.0.read_approved(name)
            }
            fn delete_approved(&self, _name: &str) -> Result<(), String> {
                Err(friendly_error(ERROR_ACCESS_DENIED))
            }
        }

        let failing = FailingWrite(&entry.reg);
        let failed_enable = set_enabled_for(&failing, &entry.name, &exe_path, true);
        assert!(!failed_enable.enabled);
        assert!(failed_enable.error.as_deref().is_some_and(|e| e.contains("拒绝写入")));
        assert_eq!(entry.reg.read_run(&entry.name).unwrap(), None);

        // 先真实开启，再模拟删除失败：开关保持开启并提示原因
        assert!(set_enabled_for(&entry.reg, &entry.name, &exe_path, true).enabled);
        let failed_disable = set_enabled_for(&failing, &entry.name, &exe_path, false);
        assert!(failed_disable.enabled);
        assert!(failed_disable.error.as_deref().is_some_and(|e| e.contains("拒绝写入")));
        assert!(entry.reg.read_run(&entry.name).unwrap().is_some());
    }

    #[test]
    fn cleanup_leaves_no_registry_residue() {
        let name;
        {
            let entry = TestEntry::new("cleanup");
            name = entry.name.clone();
            assert!(set_enabled_for(&entry.reg, &entry.name, Path::new(r"C:\DeskPaw\deskpaw.exe"), true).enabled);
            entry.set_approved_bytes(&[0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        }
        let reg = WindowsRegistry::default();
        assert_eq!(reg.read_run(&name).unwrap(), None);
        assert_eq!(reg.read_approved(&name).unwrap(), None);
    }
}
