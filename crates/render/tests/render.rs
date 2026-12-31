//! 真正画出来检查。需要显卡或软件渲染器（Linux 上是 `mesa-vulkan-drivers`）。

use cat_core::{builtins, math::*, Act, Character, Look, State, Toy};
use cat_effects::{render_toy, RenderTarget, ToyInput, ToyKind};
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
fn every_character_and_toy_fits_inside_canvas() {
    let gpu = Offscreen::new().unwrap();
    let samples: [(Toy, ToyKind, &[f32]); 4] = [
        (Toy::Yarn, ToyKind::Yarn, &[0.15, 0.55, 3.25, 3.55]),
        (Toy::Mouse, ToyKind::Mouse, &[0.8, 2.95, 3.8, 5.1]),
        (Toy::Feather, ToyKind::Feather, &[0.3, 1.1, 2.25, 2.55]),
        (Toy::Fish, ToyKind::Fish, &[0.35, 2.3, 3.8, 5.7]),
    ];

    let mut issues = Vec::new();
    for c in builtins() {
        let skin = gpu.load(&c).unwrap();
        for (toy, kind, times) in samples {
            for &t in times {
                for heading in [-2.35f32, -0.8f32] {
                    let s = State::still_play(toy, t, heading);
                    let what = format!("{} {toy:?} t={t} h={heading}", c.id);
                    let body = gpu.still(&c, &skin, &s, 1.0).unwrap();
                    let (w, h) = body.dimensions();
                    let mut bad = Vec::new();
                    for (x, y, p) in body.enumerate_pixels() {
                        let border = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                        if border && p[3] >= 128 {
                            bad.push((x, y, p[3]));
                        }
                    }
                    if !bad.is_empty() {
                        issues.push(format!("{what} body border hits={} first={:?} last={:?}", bad.len(), bad[0], bad[bad.len()-1]));
                    }
                    if pieces(&body) != 1 {
                        issues.push(format!("{what} pieces={}", pieces(&body)));
                    }

                    let spot = s.toy_spot();
                    let toy_img = render_toy(
                        &ToyInput {
                            toy: kind,
                            pos: [spot.p.x, spot.p.y, spot.p.z],
                            turn: spot.turn,
                            back: spot.back,
                            elapsed: s.toy_time,
                            heading: s.heading,
                            show: s.toy_show,
                            ..Default::default()
                        },
                        RenderTarget::new(1.0),
                    );
                    if let Some((min_x, min_y, max_x, max_y)) = toy_img.opaque_bounds() {
                        if min_x == 0 || min_y == 0 || max_x >= toy_img.width - 1 || max_y >= toy_img.height - 1 {
                            issues.push(format!("{what} toy bounds=({min_x},{min_y})..=({max_x},{max_y})"));
                        }
                    }
                }
            }
        }
    }
    assert!(issues.is_empty(), "边界/完整性问题：\n{}", issues.join("\n"));
}

#[test]
fn a_damaged_picture_is_an_error() {
    let gpu = Offscreen::new().unwrap();
    let mut frog = builtins().into_iter().find(|c| c.id == "frog").unwrap();
    let Look::Picture(spec) = &mut frog.look else { unreachable!() };
    spec.png.truncate(200);
    assert!(gpu.load(&frog).err().unwrap().contains("图片打不开"));
}
