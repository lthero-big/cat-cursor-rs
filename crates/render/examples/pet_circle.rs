//! 桌宠模式下光标绕角色一圈，逐帧存图。改动前后各运行一次，再拼成动图。
//! 用法：`cargo run --release -p cat-render --example pet_circle -- 输出目录`
use cat_core::{builtins, math::*, Follower, MouseSample, Puppet, ORIGIN};
use cat_render::Offscreen;
use image::{imageops, Rgba, RgbaImage};

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| "pet-circle".into());
    std::fs::create_dir_all(&dir).unwrap();
    let gpu = Offscreen::new().unwrap();
    let all = builtins();
    let ids = ["midnight", "puppy", "corgi"];
    let mut pets: Vec<_> = ids
        .iter()
        .map(|id| {
            let c = all.iter().find(|c| c.id == *id).unwrap();
            let mut f = Follower::new(c.anchor, 3);
            f.size = 1. / c.anchor.scale as f64;
            f.bat_cursor = false;
            f.set_home(Some(p2(0., 0.)));
            (f, Puppet::new(c), gpu.load(c).unwrap())
        })
        .collect();
    // 从右侧开始，逆时针 10 秒一圈，首尾各停 1 秒。
    for n in 0..720 {
        let a = ((n as f64 / 60. - 1.) / 10.).clamp(0., 1.) * std::f64::consts::TAU;
        let p = p2(100. * a.cos(), 45. + 92. * a.sin());
        let mut row = RgbaImage::from_pixel(240 * 3, 220, Rgba([244, 241, 233, 255]));
        for (i, (f, body, skin)) in pets.iter_mut().enumerate() {
            f.step(1. / 60., &MouseSample { p, ..Default::default() }, body);
            if n % 4 != 0 {
                continue;
            }
            let left = i as i64 * 240;
            imageops::overlay(&mut row, &gpu.image(&body.draw(&f.state), skin, 1.).unwrap(), left, 0);
            let (x, y) = (left as f32 + ORIGIN.0 + p.x as f32, 220. - ORIGIN.1 - p.y as f32);
            for (px, py, c) in row.enumerate_pixels_mut() {
                let d = (px as f32 - x).hypot(py as f32 - y);
                if d < 6. {
                    *c = if d < 4.5 { Rgba([232, 64, 78, 255]) } else { Rgba([255, 255, 255, 255]) };
                }
            }
        }
        if n % 4 == 0 {
            row.save(format!("{dir}/{:03}.png", n / 4)).unwrap();
        }
    }
}
