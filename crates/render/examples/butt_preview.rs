//! 导出全部四足角色在默认大小（72，100% 缩放）下屁股小「x」的 8 倍逐像素放大对比图。
//! 用法：`cargo run -p cat-render --example butt_preview -- <输出路径.png>`

use cat_core::{builtins, math::PI, Act, Drawing, Look, Puppet, State};
use cat_render::Offscreen;
use image::{Rgba, RgbaImage};

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "butt-zoom-72.png".into());
    let gpu = Offscreen::new().unwrap();
    let animals: Vec<_> = builtins().into_iter().filter(|c| matches!(c.look, Look::Quadruped(_))).collect();
    let (crop_w, crop_h, zoom) = (20u32, 24u32, 8u32);
    let (tile_w, tile_h) = (crop_w * zoom, crop_h * zoom);
    let mut sheet = RgbaImage::from_pixel(tile_w * animals.len() as u32, tile_h, Rgba([244, 241, 236, 255]));
    let s = State::still(Act::Idle, 0.6, PI / 2.0, 1.6);
    for (i, c) in animals.iter().enumerate() {
        let skin = gpu.load(c).unwrap();
        let mut puppet = Puppet::new(c);
        puppet.snap(&s);
        let drawing = puppet.draw(&s);
        let Drawing::Rig(rig) = &drawing else { unreachable!() };
        let img = gpu.image(&drawing, &skin, 0.72).unwrap();
        let (w, h) = img.dimensions();
        let cx = (rig.prims[0].a[0] * 0.72).round() as i32;
        let cy = h as i32 - (rig.prims[0].a[1] * 0.72).round() as i32 + 4;
        let (x0, y0) = (cx - crop_w as i32 / 2, cy - crop_h as i32 / 2);
        let ox = i as u32 * tile_w;
        for dy in 0..crop_h {
            for dx in 0..crop_w {
                let (sx, sy) = (x0 + dx as i32, y0 + dy as i32);
                let px = if sx >= 0 && sy >= 0 && (sx as u32) < w && (sy as u32) < h {
                    let p = *img.get_pixel(sx as u32, sy as u32);
                    let a = p[3] as u32;
                    let bg = [244u32, 241, 236];
                    Rgba([
                        ((p[0] as u32 * a + bg[0] * (255 - a) + 127) / 255) as u8,
                        ((p[1] as u32 * a + bg[1] * (255 - a) + 127) / 255) as u8,
                        ((p[2] as u32 * a + bg[2] * (255 - a) + 127) / 255) as u8,
                        255,
                    ])
                } else {
                    Rgba([244, 241, 236, 255])
                };
                for zy in 0..zoom {
                    for zx in 0..zoom {
                        sheet.put_pixel(ox + dx * zoom + zx, dy * zoom + zy, px);
                    }
                }
            }
        }
    }
    sheet.save(&out).unwrap();
    println!("saved {out}");
}
