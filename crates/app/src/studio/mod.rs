//! Shared by the Windows host and headless screenshot tests.
mod pages;
mod paint;
mod wardrobe;
use cat_core::{Character, Garment, Look, Outfit, Slot, Wardrobe, Worn};
use cat_settings::{Plaything, Settings};
use paint::Canvas;
use tiny_skia::Pixmap;

pub const NAME: &str = "DeskPaw（桌爪）";
/// The same 36-unit paw artwork feeds the title bar and Win32 icon.
pub const PAW: [(i32, i32, i32); 7] =
    [(8, 17, 3), (15, 11, 3), (22, 11, 3), (28, 17, 3), (14, 24, 5), (22, 24, 5), (18, 21, 5)];
pub const BRAND: u32 = 0xd9512c;
pub fn icon_pixels() -> [u32; 1024] {
    std::array::from_fn(|i| {
        let x = ((i % 32) as i32 * 36 + 18) / 32;
        let y = ((31 - i / 32) as i32 * 36 + 18) / 32;
        if PAW.iter().any(|&(a, b, r)| (x - a).pow(2) + (y - b).pow(2) <= r * r) {
            0xffffffff
        } else if (x - x.clamp(11, 25)).pow(2) + (y - y.clamp(11, 25)).pow(2) <= 121 {
            0xff000000 | BRAND
        } else {
            0
        }
    })
}
pub fn name(c: &Character) -> &str {
    match c.id.as_str() {
        "midnight" => "黑猫",
        "marmalade" => "橘猫",
        "tuxedo" => "奶牛猫",
        "calico" => "三花猫",
        "siamese" => "暹罗猫",
        "smoke" => "灰猫",
        "fox" => "狐狸",
        "bunny" => "兔子",
        "bear" => "小熊",
        "puppy" => "小狗",
        "santa" => "圣诞猫",
        "hamster" => "仓鼠",
        "shiba" => "柴犬",
        "corgi" => "柯基",
        "golden" => "金毛",
        "husky" => "哈士奇",
        "border-collie" => "边牧",
        "samoyed" => "萨摩耶",
        "frenchie" => "法斗",
        "poodle" => "泰迪",
        _ => &c.name,
    }
}
fn selected(s: &Settings, all: &[Character]) -> usize {
    all.iter().position(|c| c.id == s.selected).unwrap_or(0)
}
pub fn outfit(s: &Settings, c: &Character) -> Outfit {
    s.outfits
        .get(&c.id)
        .and_then(|v| Outfit::parse("outfit", v.to_string().as_bytes()).ok())
        .unwrap_or_else(|| c.outfit.clone())
}
/// 搭配的名称，最多八个字，空位为 `\0`。
pub type Label = [char; 8];
fn label(s: &str) -> Label {
    let mut v = ['\0'; 8];
    v.iter_mut().zip(s.trim().chars()).for_each(|(to, c)| *to = c);
    v
}
/// 保存的搭配：在搭配的内容之外多一个 `name`。
fn preset(v: &serde_json::Value) -> Option<(String, Outfit)> {
    let mut v = v.as_object()?.clone();
    let name = v.remove("name").and_then(|n| n.as_str().map(str::to_owned)).unwrap_or_else(|| "搭配".into());
    Some((name, Outfit::parse("preset", serde_json::Value::Object(v).to_string().as_bytes()).ok()?))
}
/// 还没用过的默认名称。
fn unused(s: &Settings) -> String {
    let taken: Vec<_> = s.presets.iter().filter_map(preset).map(|v| v.0).collect();
    (1..).map(|n| format!("搭配 {n}")).find(|n| !taken.contains(n)).unwrap()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Size,
    Opacity,
    OutlineWidth,
    OutlineColor,
    Volume,
    Hide,
    Dot,
    Nap,
    Audio,
    ClickSound,
    Keys,
    Speed,
    Toy,
    Tracks,
    TrackTime,
    AutoUpdate,
    Version,
    Bat,
    IdleMoves,
    /// 睡醒后、晕倒醒来后多久追光标。
    SleepWait,
    FallWait,
    Chase,
    /// 启动时打开设置。
    Startup,
}
/// 醒后追光标速度的慢、中、快三档。
pub const LIMITS: [f64; 3] = [1200., 1600., 2400.];
use Field::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Page(usize),
    Pick(usize),
    Follow(bool),
    Toggle(Field),
    Slide(Field),
    /// 加减按钮，每次一档。
    Step(Field, i32),
    Limit(usize),
    CheckUpdate,
    InstallUpdate,
    ToyPick(usize),
    TrackPick(cat_settings::Track),
    /// 换装页切换部位（0..7 为部位，7 为套装）。
    Tab(usize),
    /// 头饰分组筛选（0 全部、1 帽饰、2 头套、3 主题）。
    HeadGroup(usize),
    Wear(Slot, Option<usize>),
    Palette(Slot, usize),
    Color(Slot, usize, u32),
    OutlineColorPick(Option<u32>),
    OutlinePalette,
    /// 取色框里的饱和度与明度、色相。
    Shade,
    Hue,
    Random,
    Clear,
    Save,
    ConfirmSave(Label),
    Load(usize),
    /// 一键穿齐内置套装。
    LoadSet(usize),
    Delete(usize),
    ConfirmDelete(usize),
    Cancel,
    /// 点在弹窗的空白处，什么也不做。
    Hold,
    Close,
}
use Action::*;
/// 一次修改：操作、滑块位置和随机种子。
pub type Edit = (Action, f64, u64);
pub fn edit(s: &mut Settings, all: &[Character], a: Action, value: f64, seed: u64) {
    let c = &all[selected(s, all)];
    let w = Wardrobe::builtin();

    match a {
        Pick(i) => s.selected = all[i].id.clone(),
        Follow(on) => s.follow_cursor = on,
        Toggle(Hide) => s.hide_pointer = !s.hide_pointer,
        Toggle(Dot) if s.hide_pointer => s.show_dot = !s.show_dot,
        Toggle(Nap) => s.naps = !s.naps,
        Toggle(Audio) => s.sounds = !s.sounds,
        Toggle(Keys) => s.keyboard_interact = !s.keyboard_interact,
        Slide(TrackTime) => s.set_track_seconds((2. + 28. * value).round() as u8),
        Slide(Size) => s.size = (36. + 114. * value).round(),
        Slide(Opacity) => s.opacity = (30. + 70. * value).round() / 100.,
        Toggle(ClickSound) if s.sounds => s.click_sound = !s.click_sound,
        Slide(Volume) if s.sounds => s.sound_volume = (5. + 95. * value).round() / 100.,
        Toggle(AutoUpdate) => s.auto_update = !s.auto_update,
        Toggle(Startup) => s.open_settings_on_start = !s.open_settings_on_start,
        Toggle(Bat) => s.bat_cursor = !s.bat_cursor,
        Toggle(IdleMoves) => s.idle_moves = !s.idle_moves,
        Step(Speed, d) => s.follow_speed = (s.follow_speed + d as f64).clamp(1., 120.),
        Step(SleepWait, d) => s.sleep_wait = (s.sleep_wait + d as f64 / 2.).clamp(0., 5.),
        Step(FallWait, d) => s.fall_wait = (s.fall_wait + d as f64 / 2.).clamp(0., 5.),
        Limit(i) => s.chase_limit = LIMITS[i],
        ToyPick(i) => s.toy = Plaything::ALL[i],
        TrackPick(mode) => s.track = mode,
        _ if matches!(c.look, Look::Picture(_)) => (),
        Slide(OutlineWidth) => s.outline_width = (200. * value).round() / 100.,
        OutlineColorPick(color) if s.outline_width > 0. => {
            s.outline_color = color.map(|n| format!("{n:06X}"));
        }
        ConfirmSave(label) => {
            let name: String = label.iter().take_while(|c| **c != '\0').collect();
            let mut v = outfit(s, c).to_json();
            v["name"] = if name.is_empty() { unused(s) } else { name }.into();
            s.presets.push(v)
        }
        ConfirmDelete(i) if i < s.presets.len() => {
            s.presets.remove(i);
        }
        Load(i) if i < s.presets.len() => {
            if let Some((_, o)) = preset(&s.presets[i]) {
                s.outfits.insert(c.id.clone(), o.to_json());
            }
        }
        LoadSet(i) => {
            if let Some(set) = cat_core::builtin_sets().get(i) {
                s.outfits.insert(c.id.clone(), set.outfit.to_json());
            }
        }
        Wear(..) | Color(..) | Random | Clear => {
            let mut o = outfit(s, c);
            match a {
                Wear(slot, i) => o.set(slot, i.map(|j| Worn::new(&w.items()[j].id))),
                Color(slot, k, rgb) => {
                    if let Some(mut item) = o.get(slot).cloned() {
                        if let Some(g) = w.get(&item.item) {
                            item.colors.extend_from_slice(&g.colors[item.colors.len().min(g.colors.len())..]);
                            if let Some(v) = item.colors.get_mut(k) {
                                *v = wardrobe::rgb(rgb);
                            }
                            o.set(slot, Some(item));
                        }
                    }
                }
                Random => o = Outfit::random(w, seed),
                Clear => o = Outfit::default(),
                _ => (),
            }
            s.outfits.insert(c.id.clone(), o.to_json());
        }
        _ => (),
    }
}

pub struct Studio {
    pub settings: Settings,
    status: crate::update::Status,
    all: Vec<Character>,
    page: usize,
    scroll: i32,
    /// 换装页正在看的标签，`0..Slot::ALL.len()` 为部位，`Slot::ALL.len()` 为套装。
    slot: usize,
    /// 头饰分组筛选（0 全部、1 帽饰、2 头套、3 主题）。
    head_group: usize,
    popup: Option<Action>,
    /// 正在拖动的控件和它的范围。
    drag: Option<(Action, paint::Rect)>,
    /// 取色框的当前颜色。灰色没有色相，所以要单独记住。
    hsv: [f32; 3],
    /// 正在输入的搭配名称。`fresh` 表示还是默认名称，一输入就整个换掉。
    typing: String,
    fresh: bool,
    canvas: Canvas,
    dirty: bool,
    /// 下一帧要给出整个窗口，而不只是预览。
    full: bool,
    replay_in: u8,
    seed: u64,
}
impl Studio {
    pub fn new(settings: Settings, scale: f32, gpu: cat_render::Offscreen) -> Result<Self, String> {
        Ok(Self {
            settings,
            status: crate::update::Status::Off,
            all: cat_core::builtins(),
            page: 0,
            scroll: 0,
            slot: 0,
            head_group: 0,
            popup: None,
            drag: None,
            hsv: [0.; 3],
            typing: String::new(),
            fresh: false,
            canvas: Canvas::new(scale, gpu)?,
            dirty: true,
            full: true,
            replay_in: Self::REPLAY_DELAY,
            seed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
                as u64,
        })
    }
    pub fn gpu(&self) -> &cat_render::Offscreen {
        self.canvas.gpu()
    }
    /// 显卡出错后换一个设备继续，当前页面和没保存的输入都保留。
    pub fn replace_gpu(&mut self, gpu: cat_render::Offscreen) {
        self.canvas.replace_gpu(gpu);
        self.replay_in = Self::REPLAY_DELAY;
        self.dirty = true;
    }
    pub fn resize(&mut self, scale: f32) {
        self.dirty |= self.canvas.resize(scale);
    }
    pub fn update_status(&mut self, status: crate::update::Status) {
        self.status = status;
        self.dirty = true;
    }
    pub fn sync(&mut self, s: Settings) {
        self.settings = s;
        self.popup = None;
        self.drag = None;
        self.dirty = true;
    }
    pub fn wheel(&mut self, delta: i32) {
        if self.popup.is_some() {
            return;
        }
        // 角色页和换装页按点滚动，画的时候再限制范围；设置页按行滚动
        self.scroll = match self.page {
            0 | 1 => (self.scroll + delta * 48).max(0),
            2 => (self.scroll + delta).clamp(0, pages::overflow()),
            _ => 0,
        };
        self.dirty = true;
    }
    pub fn release(&mut self) {
        self.drag = None;
    }
    pub fn input(&mut self, x: i32, y: i32, down: bool) -> Option<Edit> {
        if down {
            self.drag = None;
            let hit = self.canvas.hits.iter().rev().find(|(r, _)| r.contains(x, y)).copied();
            let open = self.popup.take();
            self.dirty = true;
            let (r, a) = hit?;
            match a {
                Page(i) => {
                    self.page = i;
                    self.scroll = 0;
                    return None;
                }
                Tab(i) => {
                    self.slot = i;
                    self.head_group = 0;
                    self.scroll = 0;
                    return None;
                }
                HeadGroup(g) => {
                    self.head_group = g;
                    self.scroll = 0;
                    return None;
                }
                Palette(slot, k) => {
                    // 点在取色框自己的空白处时保持原样
                    if open != Some(a) {
                        let o = outfit(&self.settings, &self.all[selected(&self.settings, &self.all)]);
                        let now = wardrobe::worn(&o, slot).and_then(|w| w.1.get(k).copied());
                        self.hsv = wardrobe::to_hsv(now?);
                    }
                    self.popup = Some(a);
                    return None;
                }
                OutlinePalette => {
                    if open != Some(a) {
                        let c = &self.all[selected(&self.settings, &self.all)];
                        let base = match &c.look {
                            Look::Quadruped(q) => wardrobe::hex(q.outline),
                            Look::Picture(p) => wardrobe::hex(p.outline),
                        };
                        self.hsv = wardrobe::to_hsv(self.settings.outline_hex().unwrap_or(base));
                    }
                    self.popup = Some(a);
                    return None;
                }
                Save => {
                    self.typing = unused(&self.settings);
                    self.fresh = true;
                    self.popup = Some(a);
                    return None;
                }
                Delete(_) => {
                    self.popup = Some(a);
                    return None;
                }
                Hold => {
                    self.popup = open;
                    return None;
                }
                Cancel => return None,
                Slide(_) => {
                    let r = paint::Rect { x: r.x + 9, w: r.w - 18, ..r };
                    self.drag = Some((a, r))
                }
                Shade | Hue => {
                    self.popup = open;
                    self.drag = Some((a, r))
                }
                _ => return self.apply(a, 0.),
            }
        }
        let (a, r) = self.drag?;
        let [u, v] = [(x - r.x) as f64 / r.w as f64, (y - r.y) as f64 / r.h as f64].map(|v| v.clamp(0., 1.));
        match (a, self.popup) {
            (Slide(_), _) => self.apply(a, u),
            (_, Some(Palette(slot, k))) => {
                if a == Hue {
                    self.hsv[0] = u as f32
                } else {
                    (self.hsv[1], self.hsv[2]) = (u as f32, 1. - v as f32)
                }
                self.apply(Color(slot, k, wardrobe::from_hsv(self.hsv)), 0.)
            }
            (_, Some(OutlinePalette)) => {
                if a == Hue {
                    self.hsv[0] = u as f32
                } else {
                    (self.hsv[1], self.hsv[2]) = (u as f32, 1. - v as f32)
                }
                self.apply(OutlineColorPick(Some(wardrobe::from_hsv(self.hsv))), 0.)
            }
            _ => None,
        }
    }
    /// 正在输入名称时，输入法候选窗的位置。
    pub fn caret(&self) -> Option<(i32, i32)> {
        (self.popup == Some(Save)).then_some(wardrobe::CARET)
    }
    /// 键盘输入，只在起名时有用。
    pub fn typed(&mut self, ch: char) -> Option<Edit> {
        if ch == '\u{1b}' && self.popup.take().is_some() {
            self.drag = None;
            self.dirty = true;
        }
        if self.popup != Some(Save) {
            return None;
        }
        self.dirty = true;
        match ch {
            '\r' => {
                self.popup = None;
                return self.apply(ConfirmSave(label(&self.typing)), 0.);
            }
            '\u{8}' if !self.fresh => drop(self.typing.pop()),
            '\u{8}' => self.typing.clear(),
            _ if ch.is_control() => return None,
            _ => {
                if self.fresh {
                    self.typing.clear()
                }
                if self.typing.chars().count() < label("").len() {
                    self.typing.push(ch)
                }
            }
        }
        self.fresh = false;
        None
    }
    fn apply(&mut self, a: Action, v: f64) -> Option<Edit> {
        self.seed = self.seed.wrapping_add(1);
        edit(&mut self.settings, &self.all, a, v, self.seed);
        if matches!(a, ConfirmSave(_)) {
            self.scroll = i32::MAX / 2 // 滚到底，让新的搭配露出来
        }
        self.dirty = true;
        Some((a, v, self.seed))
    }
    /// 窗口内容丢失后，下一帧重新给出整个窗口。
    pub fn expose(&mut self) {
        self.full = true;
    }
    // 首帧即使提交成功也可能没有留在窗口上。约 1/4 秒后补送一次当前画面。
    // 按实际输出帧计数，首帧耗时和最小化期间的等待都不计入。
    const REPLAY_DELAY: u8 = 1 + 8;
    pub fn window_frame(&mut self, time: f32) -> (i32, i32, &Pixmap) {
        if self.replay_in > 0 {
            self.replay_in -= 1;
            if self.replay_in == 0 {
                self.expose();
            }
        }
        self.frame(time)
    }
    /// 要更新的图片和位置（像素）。界面没变时只有预览里的角色。
    pub fn frame(&mut self, time: f32) -> (i32, i32, &Pixmap) {
        let i = selected(&self.settings, &self.all);
        let o = outfit(&self.settings, &self.all[i]);
        if self.dirty {
            self.paint(i, &o);
            self.dirty = false;
            self.full = true;
        }
        let full = std::mem::take(&mut self.full);
        let outline = (self.settings.outline_width as f32, self.settings.outline_rgb());
        self.canvas.animate(&self.all[i], &o, outline, time, full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cat_settings::Store;
    #[test]
    fn persist_every_control() {
        let all = cat_core::builtins();
        let dir = std::env::temp_dir().join(format!("studio-test-{}", std::process::id()));
        let mut store = Store::open(&dir).unwrap();
        let mut live = crate::scene::Scene::new(&all[1], 1, store.settings());
        let mut apply = |a, v| store.update(|s| edit(s, &all, a, v, 7)).unwrap();
        for a in [
            Pick(1),
            Follow(false),
            Toggle(Keys),
            Toggle(Nap),
            ToyPick(3),
            TrackPick(cat_settings::Track::Mud),
            Toggle(Dot),
            Toggle(Hide),
            Step(Speed, 1),
            Toggle(Bat),
            Toggle(IdleMoves),
            Toggle(Startup),
            Toggle(AutoUpdate),
            Step(SleepWait, 1),
            Step(FallWait, -1),
            Limit(2),
            Wear(Slot::Head, Some(0)),
            Color(Slot::Head, 0, 0x114422),
            ConfirmSave(label("秋日出游")),
            Random,
            ConfirmSave(label("")),
            Clear,
            Load(0),
            ConfirmDelete(1),
        ] {
            apply(a, 0.)
        }
        apply(Slide(TrackTime), 1.);
        apply(TrackPick(cat_settings::Track::Snow), 0.);
        apply(Slide(TrackTime), 0.);
        apply(TrackPick(cat_settings::Track::Wet), 0.);
        apply(Slide(TrackTime), 0.5);
        apply(TrackPick(cat_settings::Track::Mud), 0.);
        apply(Slide(Size), 2.);
        apply(Slide(Opacity), -1.);
        apply(Slide(OutlineWidth), 0.75);
        apply(OutlineColorPick(Some(0x7ab8e8)), 0.);
        apply(Slide(Volume), 0.);
        apply(Toggle(ClickSound), 0.);
        apply(Toggle(Audio), 0.);
        apply(Slide(Volume), 1.);
        apply(Toggle(ClickSound), 0.);
        let s = store.settings().clone();
        assert_eq!((s.size, s.opacity, s.outline_width, s.sound_volume, s.follow_speed), (150., 0.3, 1.5, 0.05, 25.));
        assert_eq!(s.outline_color.as_deref(), Some("7AB8E8"));
        assert!(!s.naps && !s.follow_cursor && !s.sounds && s.keyboard_interact && !s.hide_pointer && !s.show_dot);
        assert!(s.click_sound); // 音效关闭后不能再改
        assert_eq!(
            (s.sleep_wait, s.fall_wait, s.chase_limit, s.bat_cursor, s.idle_moves),
            (3., 1., 2400., false, false)
        );
        assert!(!s.open_settings_on_start && !s.auto_update);
        assert_eq!(s.toy, Plaything::Mouse);
        assert_eq!(s.track, cat_settings::Track::Mud);
        assert_eq!(s.track_seconds, [2, 16, 30]);
        assert_eq!(s.selected, "marmalade");
        assert_eq!(s.presets.len(), 1);
        let (name, look) = preset(&s.presets[0]).unwrap();
        assert_eq!((name.as_str(), &look), ("秋日出游", &outfit(&s, &all[1])));
        assert_eq!(outfit(&s, &all[1]).get(Slot::Head).unwrap().colors[0], [17., 68., 34.].map(|v| v / 255.));
        live.apply(&s, true);
        assert_eq!(live.alpha, 77);
        assert_eq!(live.cat.size, 1.5);
        assert!(live.cat.keyboard_interact && !live.cat.allow_sleep);
        assert_eq!(live.cat.toy, cat_core::Plaything::Mouse);
        let motion = |c: &cat_core::Follower| (c.sleep_wait, c.fall_wait, c.chase_limit, c.bat_cursor, c.idle_moves);
        assert_eq!(motion(&live.cat), (3., 1., 2400., false, false));
        let scene = crate::scene::Scene::new(&all[1], 1, &s);
        assert_eq!(scene.alpha, 77);
        assert!(scene.cat.keyboard_interact && !scene.cat.allow_sleep);
        assert_eq!(scene.cat.size, 1.5);
        assert_eq!(motion(&scene.cat), motion(&live.cat));
        // 等待时间到头后不再变化
        for _ in 0..12 {
            store.update(|s| edit(s, &all, Step(SleepWait, 1), 0., 7)).unwrap();
            store.update(|s| edit(s, &all, Step(FallWait, -1), 0., 7)).unwrap();
        }
        let s = store.settings().clone();
        assert_eq!((s.sleep_wait, s.fall_wait), (5., 0.));
        store.flush().unwrap();
        drop(store);
        assert_eq!(&s, Store::open(&dir).unwrap().settings());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn colors_round_trip() {
        for c in [0, 0xffffff, 0x808080, 0x2f8f83, 0xf2c53d, 0xff0000, 0x00ff00, 0x0000ff, 0xee5e90] {
            assert_eq!(wardrobe::from_hsv(wardrobe::to_hsv(c)), c, "{c:06x}");
        }
    }
    #[test]
    fn preset_names() {
        let all = cat_core::builtins();
        let mut s = Settings::default();
        for name in ["", "雨天散步", "", "这个名字实在是太长了"] {
            edit(&mut s, &all, ConfirmSave(label(name)), 0., 0)
        }
        let names = |s: &Settings| s.presets.iter().map(|v| preset(v).unwrap().0).collect::<Vec<_>>();
        assert_eq!(names(&s), ["搭配 1", "雨天散步", "搭配 2", "这个名字实在是太"]);
        edit(&mut s, &all, ConfirmDelete(0), 0., 0);
        edit(&mut s, &all, ConfirmSave(label("")), 0., 0);
        assert_eq!(names(&s), ["雨天散步", "搭配 2", "这个名字实在是太", "搭配 1"]);
    }
    /// 没有中文字体的电脑（例如 CI）画不了界面，跳过。
    fn studio(z: i32, selected: &str) -> Option<Studio> {
        let mut s = Settings::default();
        s.selected = selected.into();
        match Studio::new(s, z as f32 / 100., cat_render::Offscreen::new().unwrap()) {
            Ok(mut ui) => {
                ui.seed = 1011;
                ui.frame(0.6);
                Some(ui)
            }
            Err(e) if e.contains("字体") && std::env::var_os("STUDIO_SHOTS").is_none() => None,
            Err(e) => panic!("{e}"),
        }
    }
    /// 软件显卡驱动同时开几个设备会崩溃，用到画面的测试要排队。
    fn alone() -> std::sync::MutexGuard<'static, ()> {
        static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
        GPU.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// 点一下最上层的这个控件，像用户那样按位置点。
    fn press(ui: &mut Studio, want: Action) -> Option<Edit> {
        let (r, _) = *ui.canvas.hits.iter().rfind(|(_, a)| *a == want).unwrap_or_else(|| panic!("没有 {want:?}"));
        let out = ui.input(r.x + r.w / 2, r.y + r.h / 2, true);
        ui.release();
        ui.frame(0.6);
        out
    }
    fn garment(id: &str) -> Option<usize> {
        Some(Wardrobe::builtin().items().iter().position(|g| g.id == id).unwrap())
    }
    fn current(ui: &Studio) -> Outfit {
        outfit(&ui.settings, &ui.all[selected(&ui.settings, &ui.all)])
    }
    fn sample_picture_character() -> Character {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(32, 32, image::Rgba([90, 180, 95, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        Character {
            id: "custom-picture".into(),
            name: "自定义图片".into(),
            word: "POP!".into(),
            accent: [0.9, 0.7, 0.2],
            anchor: cat_core::Anchor { reach: 33.0, scale: 1.0 },
            look: Look::Picture(cat_core::PictureSpec {
                file: "custom.png".into(),
                png,
                placement: cat_core::Placement::Centered,
                outline: [0.98, 0.98, 0.97],
                outline_width: 1.0,
            }),
            outfit: Outfit::default(),
        }
    }
    /// 显卡出错后换成软件渲染，页面不变，画面与出错前相同。
    #[test]
    fn survives_a_lost_gpu() {
        let _alone = alone();
        let Some(mut ui) = studio(100, "marmalade") else { return };
        press(&mut ui, Page(1));
        ui.expose();
        let before = ui.frame(0.6).2.clone();
        ui.gpu().lose();
        ui.frame(0.6);
        assert!(ui.gpu().fault().is_some());
        ui.replace_gpu(cat_render::Offscreen::software().unwrap());
        let after = ui.frame(0.6).2;
        assert!(before.data() == after.data());
        assert_eq!((ui.page, ui.gpu().fault()), (1, None));
    }
    #[test]
    fn wardrobe_page() {
        let _alone = alone();
        let Some(mut ui) = studio(100, "marmalade") else { return };
        press(&mut ui, Page(1));
        // 穿上、再点一次脱下、换一件、不戴
        press(&mut ui, Wear(Slot::Head, garment("beanie")));
        assert_eq!(current(&ui).get(Slot::Head).unwrap().item, "beanie");
        press(&mut ui, Wear(Slot::Head, None));
        assert_eq!(current(&ui).get(Slot::Head), None);
        assert!(!ui.canvas.hits.iter().any(|(_, a)| matches!(a, Color(..) | Palette(..))), "没穿时不显示颜色");
        press(&mut ui, Wear(Slot::Head, garment("cap")));
        press(&mut ui, Color(Slot::Head, 1, 0xd8392f));
        assert_eq!(wardrobe::worn(&current(&ui), Slot::Head).unwrap().1, [0x3e8ede, 0xd8392f]);
        // 取色框：拖到右上角是最鲜艳的颜色，点空白处不关闭
        press(&mut ui, Palette(Slot::Head, 0));
        press(&mut ui, Palette(Slot::Head, 0));
        ui.input(900, 263, true);
        ui.input(2000, 0, false);
        ui.release();
        ui.frame(0.6);
        assert_eq!(ui.popup, Some(Palette(Slot::Head, 0)));
        let [r, g, b] = wardrobe::rgb(wardrobe::worn(&current(&ui), Slot::Head).unwrap().1[0]);
        assert!(r.max(g).max(b) == 1. && r.min(g).min(b) == 0.);
        press(&mut ui, Cancel);
        assert_eq!(ui.popup, None);
        // 只有一种颜色的服装没有辅色
        press(&mut ui, Tab(1));
        press(&mut ui, Wear(Slot::Eyes, garment("round-glasses")));
        assert!(!ui.canvas.hits.iter().any(|(_, a)| matches!(a, Palette(_, 1))));
        // 起名保存：先整个替换默认名称，退格删一个字
        press(&mut ui, Save);
        assert!(ui.caret().is_some());
        for c in "晚宴会\u{8}".chars() {
            assert_eq!(ui.typed(c), None);
        }
        assert!(matches!(ui.typed('\r'), Some((ConfirmSave(_), ..))));
        ui.frame(0.6);
        assert_eq!(preset(&ui.settings.presets[0]).unwrap(), ("晚宴".into(), current(&ui)));
        press(&mut ui, Save);
        ui.typed('\u{1b}');
        ui.frame(0.6);
        assert_eq!((ui.popup, ui.settings.presets.len()), (None, 1));
        // 脱下全部后再穿回来，然后删除
        press(&mut ui, Clear);
        assert!(current(&ui).is_empty());
        // 头饰分组筛选：切到头套只显示 5 款头套，切回全部恢复显示
        press(&mut ui, Tab(0));
        press(&mut ui, HeadGroup(2));
        assert!(ui.canvas.hits.iter().any(|(_, a)| *a == Wear(Slot::Head, garment("shark-hood"))));
        assert!(!ui.canvas.hits.iter().any(|(_, a)| *a == Wear(Slot::Head, garment("beanie"))));
        press(&mut ui, HeadGroup(0));
        assert!(ui.canvas.hits.iter().any(|(_, a)| *a == Wear(Slot::Head, garment("beanie"))));
        // 套装标签：一键穿齐女仆套装，随后可单独改裙子与围裙颜色
        press(&mut ui, Tab(wardrobe::SETS_TAB));
        press(&mut ui, LoadSet(0));
        assert_eq!(current(&ui).get(Slot::Head).unwrap().item, "maid-headband");
        assert_eq!(current(&ui).get(Slot::Neck).unwrap().item, "maid-collar");
        assert_eq!(current(&ui).get(Slot::Body).unwrap().item, "maid-dress");
        assert_eq!(current(&ui).get(Slot::Back).unwrap().item, "maid-apron");
        assert_eq!(current(&ui).get(Slot::Feet).unwrap().item, "maid-shoes");
        press(&mut ui, Tab(4));
        press(&mut ui, Color(Slot::Body, 0, 0xee5e90));
        assert_eq!(wardrobe::worn(&current(&ui), Slot::Body).unwrap().1[0], 0xee5e90);
        press(&mut ui, Tab(0));
        press(&mut ui, Load(0));
        assert_eq!(current(&ui).get(Slot::Eyes).unwrap().item, "round-glasses");
        press(&mut ui, Delete(0));
        press(&mut ui, ConfirmDelete(0));
        assert!(ui.settings.presets.is_empty());
        // 内容超过一屏时可以滚到底，滚出去的不再响应点击，两个按钮仍在原处
        for _ in 0..7 {
            ui.apply(ConfirmSave(label("")), 0.);
        }
        ui.frame(0.6);
        assert!(ui.scroll > 0);
        press(&mut ui, Delete(6));
        press(&mut ui, Cancel);
        assert!(ui
            .canvas
            .hits
            .iter()
            .all(|(r, a)| r.y >= wardrobe::TOP || matches!(a, Page(_) | Close | Clear | Random)));
        press(&mut ui, Random);
        ui.wheel(-100);
        ui.frame(0.6);
        assert_eq!(ui.scroll, 0);
        // 角色页超过三行时可以滚动选到底部新狗，滚出顶部的卡片不再响应点击
        press(&mut ui, Page(0));
        assert_eq!(ui.all.len(), 20);
        assert!(ui.all.iter().all(|c| c.id != "frog"));
        let poodle = ui.all.iter().position(|c| c.id == "poodle").unwrap();
        ui.wheel(5);
        ui.frame(0.6);
        assert!(ui.scroll > 0);
        assert!(ui.canvas.hits.iter().all(|(r, a)| !matches!(a, Pick(_)) || r.y >= 138));
        press(&mut ui, Pick(poodle));
        assert_eq!(ui.settings.selected, "poodle");
        ui.wheel(-100);
        ui.frame(0.6);
        assert_eq!(ui.scroll, 0);
        // 图片角色没有任何换装控件
        let pic_idx = ui.all.len();
        ui.all.push(sample_picture_character());
        ui.dirty = true;
        ui.frame(0.6);
        ui.wheel(10);
        ui.frame(0.6);
        press(&mut ui, Pick(pic_idx));
        press(&mut ui, Page(1));
        assert!(ui.canvas.hits.iter().all(|(_, a)| matches!(a, Page(_) | Close)));
    }
    /// 玩具单击生效，更新状态决定按钮能否点击。
    #[test]
    fn settings_page() {
        let _alone = alone();
        let Some(mut ui) = studio(100, "marmalade") else { return };
        press(&mut ui, Page(2));
        use crate::update::Status;
        ui.wheel(3);
        ui.frame(0.6);
        for (i, toy) in Plaything::ALL.into_iter().enumerate() {
            press(&mut ui, ToyPick(i));
            assert_eq!((ui.settings.toy, ui.popup), (toy, None));
        }
        ui.wheel(2);
        ui.frame(0.6);
        for mode in
            [cat_settings::Track::Mud, cat_settings::Track::Wet, cat_settings::Track::Snow, cat_settings::Track::Off]
        {
            press(&mut ui, TrackPick(mode));
            assert_eq!(ui.settings.track, mode);
            assert_eq!(ui.canvas.hits.iter().any(|(_, a)| *a == Slide(TrackTime)), mode != cat_settings::Track::Off);
        }
        ui.wheel(100);
        for (status, enabled) in [
            (Status::Off, false),
            (Status::Checking, false),
            (Status::UpToDate, true),
            (Status::Failed("offline".into()), true),
            (Status::Ready("0.2.0".parse().unwrap()), true),
        ] {
            let action = if matches!(status, Status::Ready(_)) { InstallUpdate } else { CheckUpdate };
            ui.update_status(status);
            ui.frame(0.6);
            assert_eq!(ui.canvas.hits.iter().any(|(_, a)| *a == action), enabled);
        }
        let auto = ui.settings.auto_update;
        press(&mut ui, Toggle(AutoUpdate));
        assert_ne!(auto, ui.settings.auto_update);
        ui.wheel(-5);
        ui.frame(0.6);
        press(&mut ui, Toggle(Bat));
        press(&mut ui, Toggle(IdleMoves));
        press(&mut ui, Step(SleepWait, 1));
        press(&mut ui, Step(FallWait, 1));
        press(&mut ui, Limit(0));
        let s = &ui.settings;
        assert_eq!(
            (s.bat_cursor, s.idle_moves, s.sleep_wait, s.fall_wait, s.chase_limit),
            (false, false, 3., 2., 1200.)
        );
        let mut tray = ui.settings.clone();
        tray.sleep_wait = 5.;
        ui.sync(tray);
        ui.frame(0.6);
        press(&mut ui, Step(SleepWait, -1));
        assert_eq!(ui.settings.sleep_wait, 4.5);
        // 描边粗细与颜色：滚回顶部可调，归零时描边颜色置灰不可点，自定义取色可实时改预览；图片角色两项均置灰。
        ui.wheel(-pages::overflow());
        ui.frame(0.6);
        let preview_default = ui.frame(0.6).2.data().to_vec();
        press(&mut ui, OutlineColorPick(Some(0x7ab8e8)));
        assert_eq!(ui.settings.outline_color.as_deref(), Some("7AB8E8"));
        assert_ne!(preview_default, ui.frame(0.6).2.data(), "改描边颜色应实时更新预览");
        press(&mut ui, OutlinePalette);
        ui.input(900, 263, true);
        ui.input(2000, 0, false);
        ui.release();
        ui.frame(0.6);
        assert_eq!(ui.popup, Some(OutlinePalette));
        assert!(ui.settings.outline_hex().is_some());
        press(&mut ui, Cancel);
        press(&mut ui, OutlineColorPick(None));
        assert_eq!(ui.settings.outline_color, None);
        // 描边粗细调到 0 后，描边颜色不可点击
        let (r, _) = *ui.canvas.hits.iter().rfind(|(_, a)| *a == Slide(OutlineWidth)).unwrap();
        ui.input(r.x, r.y + r.h / 2, true);
        ui.release();
        ui.frame(0.6);
        assert_eq!(ui.settings.outline_width, 0.);
        assert!(!ui.canvas.hits.iter().any(|(_, a)| matches!(a, OutlineColorPick(_) | OutlinePalette)));
        // 图片角色下两行描边设置全部置灰不可点
        let pic_idx = ui.all.len();
        ui.all.push(sample_picture_character());
        press(&mut ui, Page(0));
        ui.wheel(10);
        ui.frame(0.6);
        press(&mut ui, Pick(pic_idx));
        press(&mut ui, Page(2));
        assert!(!ui
            .canvas
            .hits
            .iter()
            .any(|(_, a)| matches!(a, Slide(OutlineWidth) | OutlineColorPick(_) | OutlinePalette)));
    }
    /// 服装图片只画一次；界面没变时只更新预览那一小块。
    #[test]
    fn cached() {
        let _alone = alone();
        let Some(mut ui) = studio(100, "marmalade") else { return };
        press(&mut ui, Page(1));
        let n = ui.canvas.garments.len();
        assert_eq!(n, Wardrobe::builtin().in_slot(Slot::Head).count());
        let (_, y, part) = ui.frame(1.7);
        assert!(y > 0 && part.width() < 300 && part.height() < 300);
        press(&mut ui, Page(0));
        press(&mut ui, Page(1));
        assert_eq!(ui.canvas.garments.len(), n);
        ui.expose();
        assert_eq!(ui.frame(1.7).2.width(), 960);
    }
    #[test]
    fn lost_first_window_frame() {
        let _alone = alone();
        let Some(mut ui) = studio(100, "marmalade") else { return };
        ui.expose();
        // 模拟整帧已提交却没留在窗口上。此后没有输入，也没有 WM_PAINT。
        let expected = ui.window_frame(0.6).2.data().to_vec();
        assert_eq!(expected.len(), 960 * 640 * 4);
        let mut recovered = 0;
        for _ in 0..15 {
            // 固定动画时间，整张图（包括预览）应该逐像素相同。
            let (x, y, frame) = ui.window_frame(0.6);
            if frame.width() == 960 {
                assert_eq!((x, y), (0, 0));
                assert!(frame.data() == expected);
                recovered += 1;
            } else {
                assert!(frame.width() < 300 && frame.height() < 300);
            }
        }
        assert_eq!(recovered, 1);
    }
    #[test]
    fn screenshots() {
        let _alone = alone();
        let Some(dir) = std::env::var_os("STUDIO_SHOTS") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for z in [100, 150, 200] {
            let mut ui = studio(z, "marmalade").unwrap();
            let shot = |ui: &mut Studio, label: &str| {
                ui.expose();
                let (_, _, frame) = ui.frame(0.6);
                assert_eq!((frame.width(), frame.height()), (960 * z as u32 / 100, 640 * z as u32 / 100));
                frame.save_png(dir.join(format!("{label}-{z}.png"))).unwrap();
            };
            shot(&mut ui, "01-characters");
            ui.wheel(5);
            shot(&mut ui, "01b-characters-bottom");
            ui.wheel(-10);
            let first = ui.frame(0.7).2.data().to_vec();
            assert_ne!(first, ui.frame(1.7).2.data());
            let before = std::time::Instant::now();
            for n in 0..10 {
                ui.frame(2. + n as f32 / 30.);
            }
            let time = before.elapsed() / 10;
            press(&mut ui, Page(1));
            shot(&mut ui, "02-empty");
            let looks = [
                ("秋日出游", ["beanie", "round-glasses", "bow", "striped-shirt", "backpack", "sneakers"]),
                ("雨天散步", ["cap", "", "", "overalls", "", "rain-boots"]),
                ("晚宴", ["top-hat", "sunglasses", "", "", "cape", "ankle-boots"]),
            ];
            for (name, ids) in looks {
                for (slot, id) in ["head", "eyes", "neck", "body", "back", "feet"].into_iter().zip(ids) {
                    let slot = Slot::ALL.into_iter().find(|s| s.key() == slot).unwrap();
                    ui.apply(Wear(slot, if id.is_empty() { None } else { garment(id) }), 0.);
                }
                ui.apply(ConfirmSave(label(name)), 0.);
            }
            ui.apply(Load(0), 0.);
            let before = std::time::Instant::now();
            ui.frame(0.6);
            std::fs::write(
                dir.join(format!("time-{z}.txt")),
                format!("preview {time:.2?}, page {:.2?}", before.elapsed()),
            )
            .unwrap();
            ui.wheel(-100);
            ui.frame(0.6);
            for (i, slot) in Slot::ALL.into_iter().enumerate() {
                press(&mut ui, Tab(i));
                shot(&mut ui, &format!("03-{}", slot.key()));
            }
            press(&mut ui, Tab(0));
            press(&mut ui, HeadGroup(2));
            shot(&mut ui, "03-head-hoods");
            press(&mut ui, HeadGroup(0));
            press(&mut ui, Tab(wardrobe::SETS_TAB));
            shot(&mut ui, "03-sets");
            press(&mut ui, Tab(0));
            ui.wheel(14);
            ui.frame(0.6);
            press(&mut ui, Color(Slot::Head, 0, 0xfbfaf5));
            shot(&mut ui, "04-recolored");
            press(&mut ui, Palette(Slot::Head, 1));
            ui.input(800, 394, true);
            ui.release();
            shot(&mut ui, "05-picker");
            press(&mut ui, Cancel);
            shot(&mut ui, "06-custom");
            press(&mut ui, Save);
            shot(&mut ui, "07-save");
            press(&mut ui, ConfirmSave(label("搭配 1")));
            shot(&mut ui, "08-bottom");
            press(&mut ui, Delete(3));
            shot(&mut ui, "09-delete");
            press(&mut ui, ConfirmDelete(3));
            press(&mut ui, Page(2));
            shot(&mut ui, "10-settings");
            press(&mut ui, OutlinePalette);
            shot(&mut ui, "15-outline-picker");
            press(&mut ui, Cancel);
            ui.wheel(3);
            ui.frame(0.6);
            press(&mut ui, ToyPick(3));
            shot(&mut ui, "13-toys");
            ui.wheel(2);
            ui.frame(0.6);
            press(&mut ui, TrackPick(cat_settings::Track::Snow));
            shot(&mut ui, "16-tracks");
            ui.update_status(crate::update::Status::UpToDate);
            ui.wheel(100);
            shot(&mut ui, "14-update");
            ui.wheel(-100);
            ui.frame(0.6);
            press(&mut ui, Toggle(Hide));
            assert!(!ui.settings.hide_pointer);
            let click = |ui: &mut Studio, x, y| {
                ui.input(x, y, true);
                ui.release();
                ui.frame(0.6);
            };
            click(&mut ui, 890, 448);
            assert!(ui.settings.show_dot);
            ui.wheel(17);
            shot(&mut ui, "11-sound");
            click(&mut ui, 890, 402);
            assert!(!ui.settings.sounds);
            click(&mut ui, 790, 448);
            assert_eq!(ui.settings.sound_volume, 0.5);
            click(&mut ui, 890, 494);
            assert!(!ui.settings.click_sound);
            click(&mut ui, 890, 402);
            click(&mut ui, 813, 448);
            assert_eq!(ui.settings.sound_volume, 1.);
            click(&mut ui, 890, 494);
            assert!(ui.settings.click_sound);
            click(&mut ui, 890, 586);
            assert!(!ui.settings.open_settings_on_start);
            let mut ui = studio(z, "midnight").unwrap();
            ui.all.push(sample_picture_character());
            ui.settings.selected = "custom-picture".into();
            ui.dirty = true;
            ui.frame(0.6);
            press(&mut ui, Page(1));
            shot(&mut ui, "12-picture");
            press(&mut ui, Page(2));
            shot(&mut ui, "16-picture-settings");
        }
    }
}
