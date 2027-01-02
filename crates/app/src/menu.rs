//! 两个右键菜单共用命令编号。系统用 0 表示取消。
pub const STUDIO: usize = 1;
pub const ENABLE: usize = 2;
pub const FOLLOW: usize = 3;
pub const FEED: usize = 4;
pub const BALL: usize = 5;
pub const RANDOM: usize = 6;
pub const UPDATE: usize = 7;
pub const CONTENT: usize = 9;
pub const EXIT: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu {
    pub pet: bool,
    pub enabled: bool,
    pub follow: bool,
    pub ball: bool,
    pub feeding: bool,
    pub dress: bool,
    pub ready: bool,
}

/// 这一项是不是开关（界面上要区分开和关两种状态）。
pub fn is_toggle(id: usize) -> bool {
    matches!(id, ENABLE | FOLLOW)
}
impl Menu {
    pub fn items(&self) -> Vec<(usize, &'static str, bool, bool)> {
        let mut items = Vec::with_capacity(7);
        let mut add = |id, label, on, active| items.push((id, label, on, active));
        if !self.pet {
            add(STUDIO, "设置…", false, true);
            add(ENABLE, "启用桌宠", self.enabled, true);
            add(FOLLOW, "跟随光标", self.follow, true);
        }
        add(FEED, "喂食", false, self.enabled && !self.feeding);
        add(BALL, if self.ball { "收起毛线球" } else { "扔出毛线球" }, false, self.enabled);
        if self.pet {
            add(RANDOM, "随机换装", false, self.dress);
            add(FOLLOW, "跟随光标", self.follow, true);
            add(STUDIO, "设置…", false, true);
        } else {
            if self.ready {
                add(UPDATE, "重启更新", false, true);
            }
            add(EXIT, "退出", false, true);
        }
        items
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_do_not_overlap() {
        let ids = [0, STUDIO, ENABLE, FOLLOW, FEED, BALL, RANDOM, UPDATE, EXIT, CONTENT];
        assert!(ids.windows(2).all(|w| w[0] < w[1]));
    }
    #[test]
    fn menus_share_actions_and_availability() {
        let mut menu =
            Menu { pet: false, enabled: false, follow: true, ball: false, feeding: false, dress: false, ready: false };
        let ids = |m: &Menu| m.items().into_iter().map(|v| v.0).collect::<Vec<_>>();
        assert_eq!(ids(&menu), [STUDIO, ENABLE, FOLLOW, FEED, BALL, EXIT]);
        assert!(!menu.items()[3].3 && !menu.items()[4].3);
        menu.ready = true;
        assert_eq!(ids(&menu)[5], UPDATE);
        menu.pet = true;
        menu.enabled = true;
        menu.ball = true;
        menu.feeding = true;
        assert_eq!(ids(&menu), [FEED, BALL, RANDOM, FOLLOW, STUDIO]);
        let items = menu.items();
        assert!(!items[0].3 && !items[2].3);
        assert_eq!(items[1], (BALL, "收起毛线球", false, true));
    }
}
