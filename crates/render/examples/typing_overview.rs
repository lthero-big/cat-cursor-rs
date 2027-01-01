//! 输出键盘互动效果图：
//! 1) `typing_overview.png`：开始、左爪、右爪、收起四阶段 × 4 角色（午夜黑猫、穿服装橘猫、兔子、柯基）；
//! 2) `typing_orientations.png`：朝左、朝右、正面、背面四朝向检查（前爪压在键盘上、无遮挡穿帮）。
//!
//! 用法：`cargo run -p cat-render --example typing_overview -- [主图.png] [朝向图.png] [分区图.png]`

use cat_core::{builtins, math::PI, Act, Character, Outfit, Puppet, Slot, State, Wardrobe, Worn};
use cat_effects::{render_keyboard, KeyboardInput, RenderTarget, Rgb};
use cat_render::Offscreen;
use image::{Rgba, RgbaImage};

const CELL_W: u32 = 240;
const CELL_H: u32 = 220;
const LABEL_H: u32 = 24;
const PAD: u32 = 8;
const BG: [u8; 4] = [0xF4, 0xF4, 0xF2, 255];

fn find<'a>(all: &'a [Character], id: &str) -> &'a Character {
    all.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("找不到角色 {id}"))
}

fn dressed_outfit() -> Outfit {
    let mut o = Outfit::default();
    o.set(Slot::Head, Some(Worn::new("beanie")));
    o.set(Slot::Eyes, Some(Worn::new("round-glasses")));
    o.set(Slot::Body, Some(Worn::new("sweater")));
    o.set(Slot::Feet, Some(Worn::new("sneakers")));
    o
}

fn composite_behind(gpu: &Offscreen, c: &Character, outfit: Option<&Outfit>, state: &State) -> RgbaImage {
    let body = if let Some(o) = outfit {
        gpu.dressed(c, o, Wardrobe::builtin(), state, 1.0).unwrap().0
    } else {
        let skin = gpu.load(c).unwrap();
        let mut puppet = Puppet::new(c);
        puppet.snap(state);
        gpu.image(&puppet.draw(state), &skin, 1.0).unwrap()
    };

    let [r, g, b] = c.accent.map(|v| (255.0 * v).round() as u8);
    let kb = render_keyboard(
        &KeyboardInput {
            heading: state.heading,
            show: state.key_show,
            left_press: state.key_left_press,
            right_press: state.key_right_press,
            zones: state.key_zones,
            accent: Rgb::new(r, g, b),
        },
        RenderTarget::new(1.0),
    );

    let mut out = RgbaImage::from_pixel(CELL_W, CELL_H, Rgba(BG));
    // 先叠底层小键盘（premultiplied RGBA）
    for y in 0..CELL_H {
        for x in 0..CELL_W {
            let s = kb.pixel(x, y);
            let sa = s[3] as u32;
            if sa == 0 {
                continue;
            }
            let inv = 255 - sa;
            let dst = out.get_pixel_mut(x, y);
            for ch in 0..3 {
                let d = dst[ch] as u32;
                dst[ch] = (s[ch] as u32 + (d * inv + 127) / 255).min(255) as u8;
            }
        }
    }
    // 再叠角色（straight RGBA）—— 与 GPU 中先画角色再用 DST_OVER 混合键盘数学等价
    for (x, y, px) in body.enumerate_pixels() {
        let a = px[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        let dst = out.get_pixel_mut(x, y);
        for ch in 0..3 {
            let v = px[ch] as f32 * a + dst[ch] as f32 * (1.0 - a);
            dst[ch] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn typing_state(heading: f32, act: Act, show: f32, lp: f32, rp: f32, taps: u32) -> State {
    let mut s = State::still(act, 0.35, heading, 1.6);
    s.key_show = show;
    s.key_left_press = lp;
    s.key_right_press = rp;
    s.key_tempo = 0.65;
    s.key_taps = taps;
    s
}

fn make_sheet(rows: Vec<(String, Vec<(String, RgbaImage)>)>) -> RgbaImage {
    let cols = rows[0].1.len() as u32;
    let total_w = PAD + cols * (CELL_W + PAD);
    let total_h = PAD + rows.len() as u32 * (CELL_H + LABEL_H + PAD);
    let mut sheet = RgbaImage::from_pixel(total_w, total_h, Rgba([228, 228, 224, 255]));
    for (r, (row_name, cells)) in rows.into_iter().enumerate() {
        let y = PAD + r as u32 * (CELL_H + LABEL_H + PAD);
        for (col, (col_name, tile)) in cells.into_iter().enumerate() {
            let x = PAD + col as u32 * (CELL_W + PAD);
            blit(&mut sheet, &tile, x, y + LABEL_H);
            draw_label(&mut sheet, x, y, &format!("{row_name} {col_name}"));
        }
    }
    sheet
}

fn main() {
    let main_out = std::env::args().nth(1).unwrap_or_else(|| "typing_overview.png".into());
    let orient_out = std::env::args().nth(2).unwrap_or_else(|| "typing_orientations.png".into());
    let gpu = Offscreen::new().expect("需要可用显卡或软件 Vulkan 渲染器");
    let all = builtins();
    let outfit = dressed_outfit();

    let midnight = find(&all, "midnight");
    let marmalade = find(&all, "marmalade");
    let bunny = find(&all, "bunny");
    let corgi = find(&all, "corgi");

    // 1. 主效果图：开始、左爪、右爪、收起
    let stages: [(&str, State); 4] = [
        ("START", typing_state(-2.35, Act::Type, 0.45, 0.0, 0.0, 0)),
        ("LEFT PAW", typing_state(-2.35, Act::Type, 1.0, 1.0, 0.08, 1)),
        ("RIGHT PAW", typing_state(-2.35, Act::Type, 1.0, 0.08, 1.0, 2)),
        ("RETRACT", typing_state(-2.35, Act::Sit, 0.35, 0.0, 0.0, 2)),
    ];
    let subjects: [(&str, &Character, Option<&Outfit>); 4] = [
        ("CAT", midnight, None),
        ("DRESSED CAT", marmalade, Some(&outfit)),
        ("BUNNY", bunny, None),
        ("CORGI", corgi, None),
    ];
    let rows = subjects
        .iter()
        .map(|(name, c, o)| {
            let cells = stages
                .iter()
                .map(|(st_name, st)| ((*st_name).to_string(), composite_behind(&gpu, c, *o, st)))
                .collect();
            ((*name).to_string(), cells)
        })
        .collect();
    let sheet = make_sheet(rows);
    sheet.save(&main_out).unwrap();
    println!("已写入 {main_out}（{}×{}）", sheet.width(), sheet.height());

    // 2. 四朝向核验图：朝左、朝右、正面、背面
    let orientations: [(&str, f32); 4] = [("LEFT", -2.35), ("RIGHT", -0.80), ("FRONT", -PI / 2.0), ("BACK", PI / 2.0)];
    let orient_subjects: [(&str, &Character, Option<&Outfit>); 3] =
        [("CAT", midnight, None), ("DRESSED BUNNY", bunny, Some(&outfit)), ("CORGI", corgi, None)];
    let orient_rows = orient_subjects
        .iter()
        .map(|(name, c, o)| {
            let cells = orientations
                .iter()
                .map(|(dir, heading)| {
                    let st = typing_state(*heading, Act::Type, 1.0, 1.0, 0.1, 1);
                    ((*dir).to_string(), composite_behind(&gpu, c, *o, &st))
                })
                .collect();
            ((*name).to_string(), cells)
        })
        .collect();
    let orient_sheet = make_sheet(orient_rows);
    orient_sheet.save(&orient_out).unwrap();
    println!("已写入 {orient_out}（{}×{}）", orient_sheet.width(), orient_sheet.height());
    if let Some(path) = std::env::args().nth(3) {
        let subjects = [("CAT", midnight), ("BUNNY", bunny), ("PUPPY", find(&all, "puppy")), ("CORGI", corgi)];
        let mut rows = vec![];
        for (i, zone) in cat_core::KeyZone::ALL.into_iter().enumerate() {
            let mut cells = vec![];
            for (name, c) in subjects {
                for (dir, heading) in [("FRONT", -PI / 2.), ("BACK", PI / 2.)] {
                    let mut state = typing_state(heading, Act::Type, 1., 0., 0., 0);
                    state.tap_zone(zone);
                    state.step(0.045, &mut cat_core::Rng::new(1));
                    cells.push((format!("{name} {dir}"), composite_behind(&gpu, c, None, &state)));
                }
            }
            rows.push((format!("ZONE {}", (b'A' + i as u8) as char), cells));
        }
        make_sheet(rows).save(path).unwrap();
    }
}

fn blit(dst: &mut RgbaImage, src: &RgbaImage, ox: u32, oy: u32) {
    for (x, y, p) in src.enumerate_pixels() {
        if ox + x < dst.width() && oy + y < dst.height() {
            dst.put_pixel(ox + x, oy + y, *p);
        }
    }
}

fn draw_label(dst: &mut RgbaImage, x: u32, y: u32, label: &str) {
    for py in y + 2..y + LABEL_H {
        for px in x..x + CELL_W {
            dst.put_pixel(px, py, Rgba([218, 218, 214, 255]));
        }
    }
    let mut cx = x as i32 + 6;
    let cy = y as i32 + 9;
    for ch in label.chars() {
        let glyph = bitmap_5x7(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 != 0 {
                    let px = cx + col;
                    let py = cy + row as i32;
                    if px >= 0 && py >= 0 && (px as u32) < dst.width() && (py as u32) < dst.height() {
                        dst.put_pixel(px as u32, py as u32, Rgba([42, 42, 46, 255]));
                    }
                }
            }
        }
        cx += 6;
        if cx > (x + CELL_W) as i32 - 6 {
            break;
        }
    }
}

fn bitmap_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0E],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        _ => [0x00; 7],
    }
}
