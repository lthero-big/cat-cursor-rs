//! Shared by the Windows host and headless screenshot tests.
mod pages;
mod paint;
use cat_core::{Character, Look, Outfit, Slot, Wardrobe, Worn};
use cat_settings::{Plaything, Settings};
use paint::Canvas;
use tiny_skia::Pixmap;

pub const NAME: &str = "小猫光标";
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
        "frog" => "青蛙",
        "hamster" => "仓鼠",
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Field {
    Size,
    Opacity,
    Volume,
    Hide,
    Dot,
    Nap,
    Audio,
    Keys,
    Speed,
    Toy,
}
use Field::*;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Page(usize),
    Pick(usize),
    Follow(bool),
    Toggle(Field),
    Slide(Field),
    Rate(i32),
    ToyMenu,
    ToyPick(usize),
    Menu(Slot),
    Wear(Slot, Option<usize>),
    Palette(Slot, usize),
    Color(Slot, usize, u32),
    Random,
    Clear,
    Save,
    ConfirmSave,
    Load(usize),
    Delete(usize),
    ConfirmDelete(usize),
    Cancel,
    More(i32),
    Close,
}
use Action::*;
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
        Slide(Size) => s.size = (36. + 114. * value).round(),
        Slide(Opacity) => s.opacity = (30. + 70. * value).round() / 100.,
        Slide(Volume) if s.sounds => s.sound_volume = (5. + 95. * value).round() / 100.,
        Rate(d) => s.follow_speed = (s.follow_speed + d as f64).clamp(1., 120.),
        ToyPick(i) => s.toy = Plaything::ALL[i],
        _ if matches!(c.look, Look::Picture(_)) => (),
        ConfirmSave => s.presets.push(outfit(s, c).to_json()),
        ConfirmDelete(i) if i < s.presets.len() => {
            s.presets.remove(i);
        }
        Load(i) if i < s.presets.len() => {
            s.outfits.insert(c.id.clone(), s.presets[i].clone());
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
                                *v = [16, 8, 0].map(|shift| ((rgb >> shift) & 255u32) as f32 / 255.);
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
    all: Vec<Character>,
    page: usize,
    scroll: i32,
    start: usize,
    popup: Option<Action>,
    drag: Option<(Field, i32, i32)>,
    canvas: Canvas,
    dirty: bool,
    seed: u64,
}
impl Studio {
    pub fn new(settings: Settings, scale: f32) -> Result<Self, String> {
        Ok(Self {
            settings,
            all: cat_core::builtins(),
            page: 0,
            scroll: 0,
            start: 0,
            popup: None,
            drag: None,
            canvas: Canvas::new(scale)?,
            dirty: true,
            seed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
                as u64,
        })
    }
    pub fn resize(&mut self, scale: f32) {
        self.dirty |= self.canvas.resize(scale);
    }
    pub fn sync(&mut self, s: Settings) {
        self.settings = s;
        self.popup = None;
        self.drag = None;
        self.dirty = true;
    }
    pub fn wheel(&mut self, delta: i32) {
        self.popup = None;
        let max = match self.page {
            1 => (Slot::ALL.len() as i32 - 5).max(0),
            2 => pages::overflow(),
            _ => 0,
        };
        self.scroll = (self.scroll + delta).clamp(0, max);
        self.dirty = true;
    }
    pub fn release(&mut self) {
        self.drag = None;
    }
    pub fn input(&mut self, x: i32, y: i32, down: bool) -> Option<(Action, f64, u64)> {
        if down {
            self.drag = None;
            let hit = self.canvas.hits.iter().rev().find(|(r, _)| r.contains(x, y)).copied();
            self.popup = None;
            self.dirty = true;
            let (r, a) = hit?;
            match a {
                Page(i) => {
                    self.page = i;
                    self.scroll = 0;
                    return None;
                }
                Menu(_) | Palette(..) | ToyMenu | Save | Delete(_) => {
                    self.popup = Some(a);
                    return None;
                }
                Cancel => return None,
                More(d) => {
                    self.start = self.start.saturating_add_signed(d as isize);
                    return None;
                }
                Slide(f) => self.drag = Some((f, r.x + 9, r.w - 18)),
                _ => {
                    if a == ConfirmSave {
                        self.start = self.settings.presets.len().saturating_sub(2)
                    }
                    if matches!(a, ConfirmDelete(_)) {
                        self.start = self.start.min(self.settings.presets.len().saturating_sub(4))
                    }
                    return self.apply(a, 0.);
                }
            }
        }
        let (f, left, w) = self.drag?;
        self.apply(Slide(f), ((x - left) as f64 / w as f64).clamp(0., 1.))
    }
    fn apply(&mut self, a: Action, v: f64) -> Option<(Action, f64, u64)> {
        self.seed = self.seed.wrapping_add(1);
        edit(&mut self.settings, &self.all, a, v, self.seed);
        self.dirty = true;
        Some((a, v, self.seed))
    }
    pub fn frame(&mut self, time: f32) -> &Pixmap {
        let i = selected(&self.settings, &self.all);
        let c = &self.all[i];
        let o = outfit(&self.settings, c);
        if self.dirty {
            self.paint(i, &o);
            self.dirty = false;
        }
        let c = &self.all[i];
        self.canvas.animate(c, &o, time)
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
            Toggle(Dot),
            Toggle(Hide),
            Rate(1),
            Wear(Slot::Head, Some(0)),
            Color(Slot::Head, 0, 0x114422),
            ConfirmSave,
            Random,
            ConfirmSave,
            Clear,
            Load(0),
            ConfirmDelete(1),
        ] {
            apply(a, 0.)
        }
        apply(Slide(Size), 2.);
        apply(Slide(Opacity), -1.);
        apply(Slide(Volume), 0.);
        apply(Toggle(Audio), 0.);
        apply(Slide(Volume), 1.);
        let s = store.settings().clone();
        assert_eq!((s.size, s.opacity, s.sound_volume, s.follow_speed), (150., 0.3, 0.05, 25.));
        assert!(!s.naps && !s.follow_cursor && !s.sounds && s.keyboard_interact && !s.hide_pointer && !s.show_dot);
        assert_eq!(s.toy, Plaything::Mouse);
        assert_eq!(s.selected, "marmalade");
        assert_eq!(s.presets.len(), 1);
        assert_eq!(s.outfits[&s.selected], s.presets[0]);
        assert_eq!(outfit(&s, &all[1]).get(Slot::Head).unwrap().colors[0], [17., 68., 34.].map(|v| v / 255.));
        live.apply(&s, true);
        assert_eq!(live.alpha, 77);
        assert_eq!(live.cat.size, 1.5);
        assert!(live.cat.keyboard_interact && !live.cat.allow_sleep);
        assert_eq!(live.cat.toy, cat_core::Plaything::Mouse);
        let scene = crate::scene::Scene::new(&all[1], 1, &s);
        assert_eq!(scene.alpha, 77);
        assert!(scene.cat.keyboard_interact && !scene.cat.allow_sleep);
        assert_eq!(scene.cat.size, 1.5);
        store.flush().unwrap();
        drop(store);
        assert_eq!(&s, Store::open(&dir).unwrap().settings());
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn screenshots() {
        let Some(dir) = std::env::var_os("STUDIO_SHOTS") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for z in [100, 150, 200] {
            let mut s = Settings::default();
            s.selected = "marmalade".into();
            let mut ui = Studio::new(s, z as f32 / 100.).unwrap();
            ui.seed = 1011;
            let shot = |ui: &mut Studio, label: &str| {
                let frame = ui.frame(0.6);
                assert_eq!((frame.width(), frame.height()), (960 * z / 100, 640 * z / 100));
                frame.save_png(dir.join(format!("{label}-{z}.png"))).unwrap();
            };
            let click = |ui: &mut Studio, x, y| {
                ui.input(x, y, true);
                ui.release();
                ui.frame(0.6);
            };
            shot(&mut ui, "01-characters");
            let before = std::time::Instant::now();
            let first = ui.frame(0.7).data().to_vec();
            assert_ne!(first, ui.frame(1.7).data());
            for n in 0..8 {
                ui.frame(2. + n as f32 / 15.);
            }
            std::fs::write(dir.join(format!("time-{z}.txt")), format!("10 warm frames: {:.2?}", before.elapsed()))
                .unwrap();
            click(&mut ui, 480, 34);
            for (slot, id) in
                Slot::ALL.into_iter().zip(["beanie", "round-glasses", "bow", "striped-shirt", "backpack", "sneakers"])
            {
                let i = Wardrobe::builtin().items().iter().position(|g| g.id == id).unwrap();
                ui.apply(Wear(slot, Some(i)), 0.);
            }
            ui.apply(ConfirmSave, 0.);
            ui.apply(Random, 0.);
            ui.apply(ConfirmSave, 0.);
            ui.apply(Load(0), 0.);
            shot(&mut ui, "02-outfits");
            click(&mut ui, 510, 180);
            assert_eq!(ui.popup, Some(Menu(Slot::Head)));
            shot(&mut ui, "04-list");
            click(&mut ui, 400, 110);
            click(&mut ui, 832, 180);
            assert!(matches!(ui.popup, Some(Palette(..))));
            shot(&mut ui, "05-color");
            click(&mut ui, 642, 332);
            click(&mut ui, 850, 490);
            assert_eq!(ui.popup, Some(Save));
            shot(&mut ui, "06-save");
            click(&mut ui, 706, 414);
            click(&mut ui, 445, 584);
            assert_eq!(ui.popup, Some(Delete(0)));
            shot(&mut ui, "07-delete");
            click(&mut ui, 706, 414);
            ui.wheel(10);
            shot(&mut ui, "08-shoes");
            click(&mut ui, 592, 34);
            shot(&mut ui, "03-settings");
            ui.wheel(10);
            shot(&mut ui, "09-sound");
            click(&mut ui, 890, 540);
            assert!(!ui.settings.sounds);
            click(&mut ui, 790, 586);
            assert_eq!(ui.settings.sound_volume, 0.5);
            click(&mut ui, 890, 540);
            click(&mut ui, 813, 586);
            assert_eq!(ui.settings.sound_volume, 1.);
            ui.wheel(-10);
            ui.frame(0.6);
            click(&mut ui, 890, 310);
            assert!(!ui.settings.hide_pointer);
            click(&mut ui, 890, 356);
            assert!(ui.settings.show_dot);
            click(&mut ui, 356, 34);
            click(&mut ui, 515, 480);
            click(&mut ui, 480, 34);
            assert_eq!(ui.settings.selected, "frog");
            shot(&mut ui, "10-picture");
        }
    }
}
