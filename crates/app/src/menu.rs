//! 托盘菜单里每一项的编号，以及只改一个设置的那些项。
use cat_settings::Settings;

pub use crate::studio::LIMITS;
pub const WAITS: [f64; 6] = [0., 1., 1.5, 2.5, 3.5, 5.];

pub const ENABLE: usize = 1;
pub const AUDIO: usize = 2;
pub const BALL: usize = 3;
pub const EXIT: usize = 4;
pub const FOLLOW: usize = 5;
pub const RANDOM: usize = 6;
pub const RESET: usize = 7;
pub const FEED: usize = 8;
pub const KEYBOARD: usize = 9;
pub const BAT: usize = 10;
pub const SLEEP: usize = 11;
pub const FALL: usize = SLEEP + WAITS.len();
pub const SPEED: usize = FALL + WAITS.len();
/// [`motion`] 处理的最后一项之后。
pub const MOTION_END: usize = SPEED + LIMITS.len();
pub const STUDIO: usize = MOTION_END;
pub const UPDATE: usize = STUDIO + 1;
pub const AUTO_UPDATE: usize = STUDIO + 2;
pub const IDLE_MOVES: usize = STUDIO + 3;
/// 从这里开始是各个角色。
pub const FIRST: usize = STUDIO + 4;

/// 扒拉光标、醒后等待和追光标速度。其他编号什么也不改，返回 `false`。
pub fn motion(s: &mut Settings, id: usize) -> bool {
    match id {
        BAT => s.bat_cursor = !s.bat_cursor,
        SLEEP..FALL => s.sleep_wait = WAITS[id - SLEEP],
        FALL..SPEED => s.fall_wait = WAITS[id - FALL],
        SPEED..MOTION_END => s.chase_limit = LIMITS[id - SPEED],
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// “设置…”曾被当成追光标速度的第四档，数组越界，整个程序退出。
    #[test]
    fn every_id_changes_only_its_own_setting() {
        let mut seen = 0;
        for id in 0..FIRST + 50 {
            // 与每个选项都不同，改了就看得出来
            let mut before = Settings::default();
            (before.sleep_wait, before.fall_wait, before.chase_limit) = (0.5, 0.5, 1.);
            let mut want = before.clone();
            let known = match id {
                BAT => {
                    want.bat_cursor = !before.bat_cursor;
                    true
                }
                _ if (SLEEP..SLEEP + 6).contains(&id) => {
                    want.sleep_wait = WAITS[id - SLEEP];
                    true
                }
                _ if (FALL..FALL + 6).contains(&id) => {
                    want.fall_wait = WAITS[id - FALL];
                    true
                }
                _ if (SPEED..SPEED + 3).contains(&id) => {
                    want.chase_limit = LIMITS[id - SPEED];
                    true
                }
                _ => false,
            };
            let mut s = before;
            assert_eq!(motion(&mut s, id), known, "编号 {id}");
            assert_eq!(s, want, "编号 {id}");
            seen += usize::from(known);
        }
        assert_eq!(seen, 16);
    }

    #[test]
    fn ids_do_not_overlap() {
        let mut ids = vec![0, ENABLE, AUDIO, BALL, EXIT, FOLLOW, RANDOM, RESET, FEED, KEYBOARD, BAT];
        ids.extend(SLEEP..SLEEP + WAITS.len());
        ids.extend(FALL..FALL + WAITS.len());
        ids.extend(SPEED..SPEED + LIMITS.len());
        ids.extend([STUDIO, UPDATE, AUTO_UPDATE, IDLE_MOVES, FIRST]);
        assert!(ids.windows(2).all(|w| w[0] < w[1]), "{ids:?}");
    }
}
