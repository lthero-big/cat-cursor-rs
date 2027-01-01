//! 以 60 Hz 推进姿势，每三帧输出一张 20 fps 预览帧到 `idle-frames/<Move>/`，
//! 同时生成每动作的关键帧拼图 `idle-frames/<Move>_sheet.png` 供检查。
use cat_core::{builtins, Act, Body, MoveLibrary, Outfit, Puppet, Rng, Slot, State, Wardrobe, Worn};
use cat_render::Offscreen;
use image::{imageops, Rgba, RgbaImage};

const TILE_W: u32 = 240;
const TILE_H: u32 = 220;
const LABEL_H: u32 = 22;
const BANNER_H: u32 = 26;
const PAD: u32 = 8;
const COLS: u32 = 4;
const ROWS: u32 = 2;
const BG: Rgba<u8> = Rgba([244, 241, 233, 255]);
const FRAME_BG: Rgba<u8> = Rgba([232, 228, 218, 255]);
const LABEL_BG: Rgba<u8> = Rgba([220, 215, 204, 255]);
const BANNER_BG: Rgba<u8> = Rgba([206, 200, 188, 255]);
const TEXT_FG: Rgba<u8> = Rgba([44, 42, 46, 255]);

fn main() {
    let gpu = Offscreen::new().unwrap();
    let all = builtins();
    let mut outfit = Outfit::default();
    for (slot, id) in [
        (Slot::Head, "beanie"),
        (Slot::Eyes, "round-glasses"),
        (Slot::Ears, "earbuds"),
        (Slot::Neck, "bow"),
        (Slot::Body, "sweater"),
        (Slot::Back, "backpack"),
        (Slot::Feet, "sneakers"),
    ] {
        outfit.set(slot, Some(Worn::new(id)));
    }
    // 狐狸额外穿披风 + 礼帽 + 头戴式耳机 + 雨靴，覆盖拖尾背饰、高帽、耳机和长靴的穿模检查。
    let mut cape_outfit = Outfit::default();
    for (slot, id) in [
        (Slot::Head, "top-hat"),
        (Slot::Eyes, "sunglasses"),
        (Slot::Ears, "headphones"),
        (Slot::Neck, "scarf"),
        (Slot::Body, "striped-shirt"),
        (Slot::Back, "cape"),
        (Slot::Feet, "rain-boots"),
    ] {
        cape_outfit.set(slot, Some(Worn::new(id)));
    }

    let subjects: [(&str, &str, Option<&Outfit>, f32); 8] = [
        ("midnight", "CAT", None, -0.94),
        ("bunny", "BUNNY", None, -0.94),
        ("puppy", "PUPPY", None, -0.94),
        ("corgi", "CORGI", None, -0.94),
        ("midnight", "DRESSED CAT", Some(&outfit), -2.55),
        ("bunny", "DRESSED BUNNY", Some(&outfit), -2.55),
        ("puppy", "DRESSED PUPPY", Some(&outfit), -2.55),
        ("fox", "DRESSED FOX", Some(&cape_outfit), -2.55),
    ];

    let total_w = PAD + COLS * (TILE_W + PAD);

    for m in MoveLibrary::builtin().items() {
        if let Some(name) = std::env::args().nth(1) {
            if !name.eq_ignore_ascii_case(m.id()) {
                continue;
            }
        }
        let path = format!("idle-frames/{}", m.id());
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();

        // 揣手趴着连续展示两个相反待机尾摆相位（t0=0.9s 与 t0=2.8s），验证尾巴都能稳定贴地。
        let runs: &[(&str, f32)] = if m.id() == "loaf" {
            &[("LOAF START TIME 0.9S", 0.9), ("LOAF START TIME 2.8S", 2.8)]
        } else {
            &[("", 0.0)]
        };
        let has_banner = runs.len() > 1;
        let top_offset = if has_banner { BANNER_H + PAD } else { 0 };
        let total_h = top_offset + PAD + ROWS * (TILE_H + LABEL_H + PAD);

        let lead_in = if has_banner { 18usize } else { 12usize }; // 进入前展示当前待机尾摆相位
        let end = (m.duration() * 60.0).round() as usize;
        let tail_out = 27usize; // 0.45s 恢复站立，看清退出过渡
        let steps_per_run = lead_in + end + tail_out;
        let frames_per_run = steps_per_run.div_ceil(3);
        let mut all_frames: Vec<RgbaImage> = Vec::with_capacity(frames_per_run * runs.len());

        for &(banner, start_time) in runs {
            let mut base = RgbaImage::from_pixel(total_w, total_h, FRAME_BG);
            if has_banner {
                fill_rect(&mut base, PAD, PAD, total_w - PAD * 2, BANNER_H, BANNER_BG);
                draw_label(&mut base, PAD, PAD + 2, banner);
            }
            for (i, (_, label, _, _)) in subjects.iter().enumerate() {
                let col = (i as u32) % COLS;
                let row = (i as u32) / COLS;
                let ox = PAD + col * (TILE_W + PAD);
                let oy = top_offset + PAD + row * (TILE_H + LABEL_H + PAD);
                fill_rect(&mut base, ox, oy, TILE_W, LABEL_H, LABEL_BG);
                draw_label(&mut base, ox, oy, label);
                fill_rect(&mut base, ox, oy + LABEL_H, TILE_W, TILE_H, BG);
            }
            let mut frames = vec![base; frames_per_run];

            for (i, &(id, _, dressed, heading)) in subjects.iter().enumerate() {
                let c = all.iter().find(|c| c.id == id).unwrap();
                let skin = gpu.load(c).unwrap();
                let mut body = Puppet::new(c);
                if let Some(o) = dressed {
                    assert!(body.wear(o, Wardrobe::builtin()).is_empty());
                }
                let mut s = State::still(Act::Idle, start_time, heading, 1.6);
                let mut rng = Rng::new(1);
                body.snap(&s);

                let col = (i as u32) % COLS;
                let row = (i as u32) / COLS;
                let ox = (PAD + col * (TILE_W + PAD)) as i64;
                let oy = (top_offset + PAD + row * (TILE_H + LABEL_H + PAD) + LABEL_H) as i64;

                for n in 0..steps_per_run {
                    if n == lead_in {
                        s.play(Act::Idle, true);
                        s.idle_move = Some(m.clone());
                    } else if n == lead_in + end {
                        s.play(Act::Idle, true);
                    }
                    if n % 3 == 0 {
                        let tile = gpu.image(&body.draw(&s), &skin, 1.0).unwrap();
                        imageops::overlay(&mut frames[n / 3], &tile, ox, oy);
                    }
                    s.step(1.0 / 60.0, &mut rng);
                    body.tick(&s, 1.0 / 60.0);
                }
            }
            all_frames.extend(frames);
        }

        let frame_count = all_frames.len();
        for (n, frame) in all_frames.iter().enumerate() {
            frame.save(format!("{path}/{n:03}.png")).unwrap();
        }
        // 抽 6 帧拼成关键帧总览图，便于静态逐帧检查穿模与动作幅度
        let picks = [0.08, 0.22, 0.38, 0.54, 0.70, 0.88];
        let thumb_w = total_w / 2;
        let thumb_h = total_h / 2;
        let mut sheet = RgbaImage::from_pixel(thumb_w * 2 + PAD * 3, thumb_h * 3 + PAD * 4, FRAME_BG);
        for (idx, frac) in picks.iter().enumerate() {
            let fi = ((frame_count - 1) as f32 * frac).round() as usize;
            let small = imageops::resize(&all_frames[fi], thumb_w, thumb_h, imageops::FilterType::Triangle);
            let sx = PAD + (idx as u32 % 2) * (thumb_w + PAD);
            let sy = PAD + (idx as u32 / 2) * (thumb_h + PAD);
            imageops::overlay(&mut sheet, &small, sx as i64, sy as i64);
        }
        sheet.save(format!("idle-frames/{}_sheet.png", m.id())).unwrap();
        println!("{}: {frame_count} frames ({total_w}x{total_h})", m.id());
    }
}

fn fill_rect(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: Rgba<u8>) {
    for py in y..(y + h).min(img.height()) {
        for px in x..(x + w).min(img.width()) {
            img.put_pixel(px, py, color);
        }
    }
}

fn draw_label(dst: &mut RgbaImage, x: u32, y: u32, label: &str) {
    let mut cx = x as i32 + 8;
    let cy = y as i32 + 8;
    for ch in label.chars() {
        let glyph = bitmap_5x7(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 != 0 {
                    let px = cx + col;
                    let py = cy + row as i32;
                    if px >= 0 && py >= 0 && (px as u32) < dst.width() && (py as u32) < dst.height() {
                        dst.put_pixel(px as u32, py as u32, TEXT_FG);
                    }
                }
            }
        }
        cx += 6;
    }
}

fn bitmap_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        _ => [0x00; 7],
    }
}
