//! 把图片做成贴纸：摆好位置，沿轮廓加一圈边。

use cat_core::{PictureSpec, Placement};
use image::{imageops, Rgba, RgbaImage};

/// 贴纸图的边长。
pub const SIZE: u32 = 360;
/// 描边的标准粗细。
const EDGE: f32 = 10.0;

/// 返回预乘透明度的贴纸。图片打不开时说明原因。
pub fn make(spec: &PictureSpec) -> Result<RgbaImage, String> {
    let art = place(decode(&spec.png)?, spec.placement);
    let width = EDGE * spec.outline_width;
    let offsets: Vec<(f32, f32)> = (0..32)
        .map(|i| (i as f32 / 32.0 * std::f32::consts::TAU).sin_cos())
        .map(|(s, c)| (c * width, s * width))
        .collect();
    let alpha = |x: i32, y: i32| {
        let inside = (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y);
        if inside {
            art.get_pixel(x as u32, y as u32)[3] as f32 / 255.0
        } else {
            0.0
        }
    };
    let sample = |x: f32, y: f32| {
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy, x0, y0) = (x - x0, y - y0, x0 as i32, y0 as i32);
        (alpha(x0, y0) * (1.0 - fx) + alpha(x0 + 1, y0) * fx) * (1.0 - fy)
            + (alpha(x0, y0 + 1) * (1.0 - fx) + alpha(x0 + 1, y0 + 1) * fx) * fy
    };
    Ok(RgbaImage::from_fn(SIZE, SIZE, |x, y| {
        let top = art.get_pixel(x, y);
        let mut clear = 1.0;
        for (dx, dy) in &offsets {
            clear *= 1.0 - sample(x as f32 - dx, y as f32 - dy);
            if clear < 0.002 {
                clear = 0.0;
                break;
            }
        }
        // 边在下，图在上
        let under = (1.0 - clear) * (1.0 - top[3] as f32 / 255.0) * 255.0;
        let mix = |i: usize| (top[i] as f32 + spec.outline.get(i).unwrap_or(&1.0) * under).round() as u8;
        Rgba([mix(0), mix(1), mix(2), mix(3)])
    }))
}

/// 解码并预乘透明度，缩放时边缘才不会带出杂色。
fn decode(png: &[u8]) -> Result<RgbaImage, String> {
    let mut i = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| format!("图片打不开（{e}）"))?
        .into_rgba8();
    for p in i.pixels_mut() {
        let a = p[3] as u32;
        for c in &mut p.0[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    Ok(i)
}

fn place(art: RgbaImage, placement: Placement) -> RgbaImage {
    // emoji 四周常有空白，按看得见的部分居中；大小与上游官方图里的青蛙一致
    let (art, room) = match placement {
        Placement::Centered => (trim(art), 218.0),
        Placement::Standing => (art, 300.0),
    };
    let k = room / art.width().max(art.height()) as f32;
    let fit = |n: u32| ((n as f32 * k).round() as u32).max(1);
    let (w, h) = (fit(art.width()), fit(art.height()));
    let small = imageops::resize(&art, w, h, imageops::FilterType::CatmullRom);
    let y = match placement {
        Placement::Centered => (SIZE - h) / 2,
        Placement::Standing => 330 - h,
    };
    let mut out = RgbaImage::new(SIZE, SIZE);
    imageops::replace(&mut out, &small, ((SIZE - w) / 2) as i64, y as i64);
    out
}

fn trim(i: RgbaImage) -> RgbaImage {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, _) in i.enumerate_pixels().filter(|p| p.2[3] > 8) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    if x0 >= x1 {
        return i; // 全透明
    }
    imageops::crop_imm(&i, x0, y0, x1 - x0, y1 - y0).to_image()
}
