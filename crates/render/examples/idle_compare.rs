//! 渲染「扑」与「点头」加大前后的对比帧（黑猫、小狗、柯基），以及耳机在点头/转圈/蹦跳下的穿模检查图。
//! 用法：`cargo run -p cat-render --example idle_compare -- before|after`
use cat_core::{builtins, Act, Body, IdleMove, Outfit, Puppet, Rng, Slot, State, Wardrobe, Worn};
use cat_render::Offscreen;
use image::{imageops, Rgba, RgbaImage};

const TILE_W: u32 = 240;
const TILE_H: u32 = 220;
const BG: Rgba<u8> = Rgba([244, 241, 233, 255]);

fn main() {
    let tag = std::env::args().nth(1).unwrap_or_else(|| "after".into());
    let gpu = Offscreen::new().unwrap();
    let all = builtins();

    // 同步总时长：0.2s 静立 + 2.2s 动作 + 0.4s 恢复 = 2.8s (168 步, 56 帧 @20fps)
    let lead_in = 12usize;
    let total_steps = 168usize;
    let frame_count = total_steps / 3;

    for id in ["midnight", "puppy", "corgi"] {
        let c = all.iter().find(|c| c.id == id).unwrap();
        let skin = gpu.load(c).unwrap();
        for m in [IdleMove::Pounce, IdleMove::Nod] {
            let dir = format!("idle-compare/{tag}/{id}/{m:?}");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();

            let mut body = Puppet::new(c);
            let mut s = State::still(Act::Idle, 0.0, -0.94, 1.6);
            let mut rng = Rng::new(1);
            body.snap(&s);
            let end = (m.duration() * 60.0).round() as usize;

            for n in 0..total_steps {
                if n == lead_in {
                    s.play(Act::Idle, true);
                    s.idle_move = Some(m);
                } else if n == lead_in + end {
                    s.play(Act::Idle, true);
                }
                if n % 3 == 0 {
                    let tile = gpu.image(&body.draw(&s), &skin, 1.0).unwrap();
                    let mut canvas = RgbaImage::from_pixel(TILE_W, TILE_H, BG);
                    imageops::overlay(&mut canvas, &tile, 0, 0);
                    canvas.save(format!("{dir}/{:03}.png", n / 3)).unwrap();
                }
                s.step(1.0 / 60.0, &mut rng);
                body.tick(&s, 1.0 / 60.0);
            }
        }
    }
    println!("saved {tag}: {frame_count} frames/move");

    if tag == "after" {
        // 耳机检查拼图：6 种体型 × (头戴式/入耳式) × (点头峰值/转圈侧面/蹦跳最高点/扑起跳)
        let animals = ["midnight", "bunny", "puppy", "fox", "bear", "hamster"];
        let poses: [(IdleMove, f32, f32); 4] = [
            (IdleMove::Nod, 0.375, -0.94),
            (IdleMove::Spin, 0.35, -0.94),
            (IdleMove::Hop, 0.55, -0.94),
            (IdleMove::Pounce, 0.55, -2.55),
        ];
        for gear in ["headphones", "earbuds"] {
            let mut outfit = Outfit::default();
            outfit.set(Slot::Ears, Some(Worn::new(gear)));
            let mut sheet = RgbaImage::from_pixel(TILE_W * 4, TILE_H * animals.len() as u32, BG);
            for (r, &id) in animals.iter().enumerate() {
                let c = all.iter().find(|c| c.id == id).unwrap();
                let skin = gpu.load(c).unwrap();
                let mut body = Puppet::new(c);
                assert!(body.wear(&outfit, Wardrobe::builtin()).is_empty());
                for (col, (m, u, h)) in poses.iter().enumerate() {
                    let mut s = State::still(Act::Idle, m.duration() * u, *h, 1.6);
                    s.idle_move = Some(*m);
                    body.snap(&s);
                    let tile = gpu.image(&body.draw(&s), &skin, 1.0).unwrap();
                    imageops::overlay(&mut sheet, &tile, (col as u32 * TILE_W) as i64, (r as u32 * TILE_H) as i64);
                }
            }
            sheet.save(format!("idle-compare/{gear}_check.png")).unwrap();
        }
        println!("saved headphones_check.png & earbuds_check.png");
    }
}
