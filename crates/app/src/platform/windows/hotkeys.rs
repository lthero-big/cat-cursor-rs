use cat_settings::{Hotkey, Hotkeys};
use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

/// 每项交替使用两个 ID，确保新键登记成功后才释放旧键。
pub struct Registry {
    hwnd: HWND,
    ids: [Option<i32>; 6],
    pub busy: [bool; 6],
}
impl Registry {
    pub fn new(hwnd: HWND, keys: Hotkeys) -> Self {
        let mut r = Self { hwnd, ids: [None; 6], busy: [false; 6] };
        for (i, key) in keys.into_iter().enumerate() {
            r.busy[i] = !r.replace(i, key);
        }
        r
    }
    pub fn replace(&mut self, i: usize, key: Option<Hotkey>) -> bool {
        let old = self.ids[i];
        let mut next = None;
        if let Some(k) = key {
            let base = 1 + 2 * i as i32;
            let id = base + i32::from(old == Some(base));
            if unsafe {
                RegisterHotKey(Some(self.hwnd), id, HOT_KEY_MODIFIERS(k.mods.into()) | MOD_NOREPEAT, k.vk.into())
            }
            .is_err()
            {
                return false;
            }
            next = Some(id);
        }
        if let Some(id) = old {
            if unsafe { UnregisterHotKey(Some(self.hwnd), id) }.is_err() {
                if let Some(new) = next {
                    let _ = unsafe { UnregisterHotKey(Some(self.hwnd), new) };
                }
                return false;
            }
        }
        self.ids[i] = next;
        self.busy[i] = false;
        true
    }
    pub fn command(&self, id: i32) -> usize {
        use super::tray::*;
        self.ids.iter().position(|v| *v == Some(id)).map_or(0, |i| [ENABLE, STUDIO, FOLLOW, FEED, BALL, RANDOM][i])
    }
}
impl Drop for Registry {
    fn drop(&mut self) {
        for id in self.ids.into_iter().flatten() {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), id) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occupied_registration_keeps_previous_id_and_drop_releases_it() {
        // 空 HWND 在当前线程消息队列上登记，测试无需创建桌宠窗口。
        let mods = MOD_CONTROL | MOD_ALT | MOD_SHIFT;
        let old = Hotkey { mods: 7, vk: b'Q' };
        let busy = Hotkey { mods: 7, vk: b'J' };
        unsafe { RegisterHotKey(None, 100, mods, busy.vk.into()) }.unwrap();
        let mut keys = [None; 6];
        keys[0] = Some(old);
        keys[1] = Some(busy);
        let mut registry = Registry::new(HWND::default(), keys);
        assert_eq!(registry.busy, [false, true, false, false, false, false]);
        let id = registry.ids[0].unwrap();
        assert!(!registry.replace(0, Some(busy)));
        assert_eq!(registry.command(id), super::super::tray::ENABLE);
        assert!(unsafe { RegisterHotKey(None, 101, mods, old.vk.into()) }.is_err());
        unsafe { UnregisterHotKey(None, 100) }.unwrap();
        assert!(registry.replace(1, Some(busy)));
        assert!(!registry.busy[1]);
        assert!(registry.replace(1, None));
        unsafe { RegisterHotKey(None, 100, mods, busy.vk.into()) }.unwrap();
        unsafe { UnregisterHotKey(None, 100) }.unwrap();
        drop(registry);
        unsafe { RegisterHotKey(None, 101, mods, old.vk.into()) }.unwrap();
        unsafe { UnregisterHotKey(None, 101) }.unwrap();
    }
}
