//! 输出狗品种总览图（默认大小 72 与放大版各一份）和全套服装贴合检查图。
//!
//! 用法：`cargo run -p cat-render --example dogs_overview -- [输出目录]`

use cat_core::{builtins, math::PI, Act, Character, Outfit, Slot, State, Wardrobe, Worn};
use cat_render::Offscreen;
use image::{imageops, Rgba, RgbaImage};
use std::path::PathBuf;

const DOGS: [(&str, &str); 9] = [
    ("puppy", "PUPPY (EXISTING)"),
    ("shiba", "SHIBA"),
    ("corgi", "CORGI"),
    ("golden", "GOLDEN"),
    ("husky", "HUSKY"),
    ("border-collie", "BORDER COLLIE"),
    ("samoyed", "SAMOYED"),
    ("frenchie", "FRENCHIE"),
    ("poodle", "POODLE"),
];

const BG: Rgba<u8> = Rgba([238, 233, 224, 255]);
const TILE_BG: Rgba<u8> = Rgba([247, 244, 238, 255]);
const HEADER_BG: Rgba<u8> = Rgba([218, 211, 200, 255]);
const ROW_BG: Rgba<u8> = Rgba([228, 222, 212, 255]);
const FG: Rgba<u8> = Rgba([44, 38, 34, 255]);

fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x0E, 0x10, 0x1E, 0x11, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '+' => [0x00, 0x04, 0x04, 0x1F, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '%' => [0x19, 0x19, 0x02, 0x04, 0x08, 0x13, 0x13],
        _ => [0; 7],
    }
}

fn draw_text(img: &mut RgbaImage, mut x: u32, y: u32, text: &str, scale: u32, color: Rgba<u8>) {
    for ch in text.chars() {
        let bits = glyph(ch);
        for (ry, row) in bits.iter().enumerate() {
            for rx in 0..5u32 {
                if (row >> (4 - rx)) & 1 != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = x + rx * scale + sx;
                            let py = y + ry as u32 * scale + sy;
                            if px < img.width() && py < img.height() {
                                img.put_pixel(px, py, color);
                            }
                        }
                    }
                }
            }
        }
        x += 6 * scale;
    }
}

fn fill_rect(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, color: Rgba<u8>) {
    for py in y..(y + h).min(img.height()) {
        for px in x..(x + w).min(img.width()) {
            img.put_pixel(px, py, color);
        }
    }
}

fn render_overview(gpu: &Offscreen, all: &[Character], scale: f32, out: &PathBuf) {
    let views: [(&str, State); 4] = [
        ("FRONT", State::still(Act::Idle, 0.6, -PI / 2.0, 1.6)),
        ("SIDE", State::still(Act::Idle, 0.6, 0.0, 1.6)),
        ("BACK", State::still(Act::Idle, 0.6, PI / 2.0, 1.6)),
        ("SIT", State::still(Act::Sit, 0.8, -0.95, 1.6)),
    ];
    let probe = gpu.still(&all[0], &gpu.load(&all[0]).unwrap(), &views[0].1, scale).unwrap();
    let (tw, th) = probe.dimensions();
    let pad = (6.0 * scale.max(1.0)).round() as u32;
    let text_s = if scale >= 1.4 { 3 } else { 2 };
    let header_h = 12 * text_s + 14;
    let label_w = (17 * 6 * text_s).max(160);
    let w = pad + label_w + views.len() as u32 * (tw + pad);
    let h = pad + header_h + DOGS.len() as u32 * (th + pad);
    let mut sheet = RgbaImage::from_pixel(w, h, BG);

    fill_rect(&mut sheet, pad, pad, w - 2 * pad, header_h - pad, HEADER_BG);
    draw_text(&mut sheet, pad + 10, pad + 8, &format!("SCALE {:.0}%", scale * 100.0), text_s, FG);
    for (ci, (title, _)) in views.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        let tx = x + tw.saturating_sub(title.len() as u32 * 6 * text_s) / 2;
        draw_text(&mut sheet, tx, pad + 8, title, text_s, FG);
    }

    for (ri, (id, label)) in DOGS.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *id).unwrap_or_else(|| panic!("missing {id}"));
        let skin = gpu.load(c).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad, y, label_w - pad, th, ROW_BG);
        draw_text(&mut sheet, pad + 10, y + th.saturating_sub(7 * text_s) / 2, label, text_s, FG);
        for (ci, (_, state)) in views.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x, y, tw, th, TILE_BG);
            let tile = gpu.still(c, &skin, state, scale).unwrap();
            imageops::overlay(&mut sheet, &tile, x as i64, y as i64);
        }
    }
    sheet.save(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn make_outfit(items: &[(Slot, &str)]) -> Outfit {
    let mut o = Outfit::default();
    for &(slot, id) in items {
        o.set(slot, Some(Worn::new(id)));
    }
    o
}

fn render_outfits(gpu: &Offscreen, all: &[Character], out: &PathBuf) {
    let outfits: [(&str, Outfit, State); 4] = [
        (
            "CAP+HP+SWEATER+SNEAKER",
            make_outfit(&[
                (Slot::Head, "cap"),
                (Slot::Eyes, "sunglasses"),
                (Slot::Ears, "headphones"),
                (Slot::Body, "sweater"),
                (Slot::Feet, "sneakers"),
            ]),
            State::still(Act::Idle, 0.6, -0.85, 1.6),
        ),
        (
            "TOPHAT+EARBUD+OVERALLS+BOOTS",
            make_outfit(&[
                (Slot::Head, "top-hat"),
                (Slot::Eyes, "round-glasses"),
                (Slot::Ears, "earbuds"),
                (Slot::Body, "overalls"),
                (Slot::Feet, "rain-boots"),
            ]),
            State::still(Act::Walk, 0.3, -2.35, 1.6),
        ),
        (
            "BEANIE+SCARF+CAPE+ANKLE",
            make_outfit(&[
                (Slot::Head, "beanie"),
                (Slot::Neck, "scarf"),
                (Slot::Body, "striped-shirt"),
                (Slot::Back, "cape"),
                (Slot::Feet, "ankle-boots"),
            ]),
            State::still(Act::Sit, 0.8, -0.95, 1.6),
        ),
        (
            "SANTA+HEART+BACKPACK+BACK",
            make_outfit(&[
                (Slot::Head, "santa-hat"),
                (Slot::Eyes, "heart-glasses"),
                (Slot::Neck, "collar"),
                (Slot::Back, "backpack"),
                (Slot::Feet, "sneakers"),
            ]),
            State::still(Act::Idle, 0.6, PI / 2.0, 1.6),
        ),
    ];
    let scale = 1.25f32;
    let probe = gpu.dressed(&all[0], &outfits[0].1, Wardrobe::builtin(), &outfits[0].2, scale).unwrap().0;
    let (tw, th) = probe.dimensions();
    let pad = 8u32;
    let text_s = 2u32;
    let header_h = 38u32;
    let label_w = 216u32;
    let rows = &DOGS[1..]; // 8 new dogs
    let w = pad + label_w + outfits.len() as u32 * (tw + pad);
    let h = pad + header_h + rows.len() as u32 * (th + pad);
    let mut sheet = RgbaImage::from_pixel(w, h, BG);

    fill_rect(&mut sheet, pad, pad, w - 2 * pad, header_h - pad, HEADER_BG);
    draw_text(&mut sheet, pad + 10, pad + 8, "OUTFIT FIT CHECK", text_s, FG);
    for (ci, (title, _, _)) in outfits.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        draw_text(&mut sheet, x + 6, pad + 8, title, 1, FG);
    }
    for (ri, (id, label)) in rows.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *id).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad, y, label_w - pad, th, ROW_BG);
        draw_text(&mut sheet, pad + 10, y + th / 2 - 7, label, text_s, FG);
        for (ci, (_, outfit, state)) in outfits.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x, y, tw, th, TILE_BG);
            let (tile, _) = gpu.dressed(c, outfit, Wardrobe::builtin(), state, scale).unwrap();
            imageops::overlay(&mut sheet, &tile, x as i64, y as i64);
        }
    }
    sheet.save(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "dogs-preview".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let gpu = Offscreen::new().unwrap();
    let all = builtins();
    render_overview(&gpu, &all, 0.72, &dir.join("dogs_overview_default.png"));
    render_overview(&gpu, &all, 1.80, &dir.join("dogs_overview_enlarged.png"));
    render_outfits(&gpu, &all, &dir.join("dogs_outfits_check.png"));
}
