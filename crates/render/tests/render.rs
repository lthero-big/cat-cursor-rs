//! 真正画出来检查。需要显卡或软件渲染器（Linux 上是 `mesa-vulkan-drivers`）。

use cat_core::{builtins, math::*, Act, Character, Look, State};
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
