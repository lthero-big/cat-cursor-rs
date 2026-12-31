//! 真正画出来检查。需要显卡或软件渲染器（Linux 上是 `mesa-vulkan-drivers`）。

use cat_core::{builtins, math::*, Act, Character, Look, Outfit, Slot, State, Wardrobe, Worn};
use cat_render::Offscreen;
use image::RgbaImage;

fn tile(gpu: &Offscreen, c: &Character, state: &State) -> RgbaImage {
    let skin = gpu.load(c).unwrap();
    gpu.still(c, &skin, state, 1.0).unwrap()
}

/// 不透明的部分有几块，忽略零星像素。
fn pieces(i: &RgbaImage) -> usize {
    let (w, h) = i.dimensions();
    let mut seen = vec![false; (w * h) as usize];
    let mut count = 0;
    for start in 0..w * h {
        let mut stack = vec![(start % w, start / w)];
        let mut area = 0;
        while let Some((x, y)) = stack.pop() {
            let at = (y * w + x) as usize;
            if seen[at] || i.get_pixel(x, y)[3] < 200 {
                continue;
            }
            seen[at] = true;
            area += 1;
            stack.extend([(x.max(1) - 1, y), (x, y.max(1) - 1), ((x + 1).min(w - 1), y), (x, (y + 1).min(h - 1))]);
        }
        count += (area > 8) as usize;
    }
    count
}

#[test]
fn every_character_and_move_is_whole_and_inside_the_canvas() {
    let gpu = Offscreen::new().unwrap();
    for c in builtins() {
        for act in Act::ALL {
            for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                let what = format!("{} {act:?} {t} {heading}", c.id);
                let i = tile(&gpu, &c, &State::still(act, t, heading, 1.6));
                let (w, h) = i.dimensions();
                for (x, y, p) in i.enumerate_pixels() {
                    let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                    assert!(!border || p[3] < 128, "{what}：角色在 {x},{y} 被画布切掉");
                }
                assert_eq!(i.get_pixel(0, 0)[3], 0, "{what}：背景应透明");
                assert_eq!(pieces(&i), 1, "{what}：身体断开或没有画出来");
            }
        }
    }
}

#[test]
fn same_state_gives_the_same_picture() {
    let (a, b) = (Offscreen::new().unwrap(), Offscreen::new().unwrap());
    for c in builtins() {
        let s = State::still(Act::Walk, 0.3, -2.3, 1.6);
        assert!(tile(&a, &c, &s) == tile(&b, &c, &s), "{}", c.id);
    }
}

#[test]
fn a_damaged_picture_is_an_error() {
    let gpu = Offscreen::new().unwrap();
    let mut frog = builtins().into_iter().find(|c| c.id == "frog").unwrap();
    let Look::Picture(spec) = &mut frog.look else { unreachable!() };
    spec.png.truncate(200);
    assert!(gpu.load(&frog).err().unwrap().contains("图片打不开"));
}

/// 四套穿满六件的搭配，每件服装至少出现一次。
fn full_outfits() -> Vec<Outfit> {
    let w = Wardrobe::builtin();
    (0..4)
        .map(|i| {
            let mut o = Outfit::default();
            for s in Slot::ALL {
                let items: Vec<_> = w.in_slot(s).collect();
                o.set(s, Some(Worn::new(&items[i % items.len()].id)));
            }
            o
        })
        .collect()
}

#[test]
fn dressed_animals_are_whole_and_inside_the_canvas() {
    let (outfits, all) = (full_outfits(), builtins());
    let animals: Vec<_> = ["marmalade", "fox", "bunny", "bear", "puppy", "hamster"]
        .map(|id| all.iter().find(|c| c.id == id).unwrap())
        .to_vec();
    std::thread::scope(|scope| {
        for pair in animals.chunks(2) {
            let outfits = &outfits;
            scope.spawn(move || {
                let gpu = Offscreen::new().unwrap();
                for (c, outfit) in pair.iter().flat_map(|c| outfits.iter().map(move |o| (c, o))) {
                    for act in Act::ALL {
                        for (t, heading) in [(0.1, -2.3), (0.6, -0.85), (1.4, PI / 2.0)] {
                            let what = format!("{} {act:?} {t} {heading} {outfit:?}", c.id);
                            let s = State::still(act, t, heading, 1.6);
                            let (i, _) = gpu.dressed(c, outfit, Wardrobe::builtin(), &s, 1.0).unwrap();
                            let (w, h) = i.dimensions();
                            let edge = |x, y| x == 0 || y == 0 || x == w - 1 || y == h - 1;
                            let cut = i.enumerate_pixels().any(|(x, y, p)| edge(x, y) && p[3] >= 128);
                            assert!(!cut, "{what}：被画布切掉");
                            assert_eq!(pieces(&i), 1, "{what}：有东西脱落");
                        }
                    }
                }
            });
        }
    });
}

/// 真正画出来：六个部位各用一种颜色，每种都看得到；改一个部位只影响它自己的像素。
#[test]
fn colours_do_not_leak_between_slots() {
    let gpu = Offscreen::new().unwrap();
    let cat = &builtins()[0];
    let s = State::still(Act::Walk, 0.3, -2.3, 1.6);
    let picture = |paint: Option<Slot>| {
        let mut o = Outfit::default();
        for (slot, item) in Slot::ALL.into_iter().zip(["cap", "sunglasses", "scarf", "sweater", "cape", "sneakers"]) {
            let c = if paint == Some(slot) { [1.0, 0.0, 1.0] } else { [0.5; 3] };
            o.set(slot, Some(Worn { item: item.into(), colors: vec![c, c] }));
        }
        gpu.dressed(cat, &o, Wardrobe::builtin(), &s, 1.0).unwrap().0
    };
    let gray = picture(None);
    let mut owner = vec![None; (gray.width() * gray.height()) as usize];
    for slot in Slot::ALL {
        let mut count = 0;
        for (i, (a, b)) in gray.pixels().zip(picture(Some(slot)).pixels()).enumerate() {
            // 完全变成品红的像素归这个部位；交界处的抗锯齿像素不算
            if a != b && b[1] < 8 && b[0] > 150 {
                assert_eq!(owner[i].replace(slot), None, "同一个像素被两个部位染色");
                count += 1;
            }
        }
        assert!(count > 25, "{slot:?} 只有 {count} 个像素");
    }
}
