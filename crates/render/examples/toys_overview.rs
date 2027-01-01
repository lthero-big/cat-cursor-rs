//! 输出闲置玩具总览图：
//! - 顶部对照行：与上游 `docs/toys.png` 同款角色与时刻（毛线球、发条老鼠、羽毛、毛绒小鱼）；
//! - 4 行 × 6 个关键时间点：真实弹簧推进下四种玩具的完整动作弧线；
//! - 底部扩展行：多物种玩耍 + 玩具缩放消失过渡。
//!
//! 用法：`cargo run -p cat-render --example toys_overview -- [输出.png]`

use cat_core::{builtins, Body, Character, Puppet, Rng, State, Toy};
use cat_effects::{render_toy, RenderTarget, ToyInput, ToyKind};
use cat_render::Offscreen;
use image::{Rgba, RgbaImage};

const CELL_W: u32 = 240;
const CELL_H: u32 = 220;
const LABEL_H: u32 = 24;
const PAD: u32 = 8;
const COLS: u32 = 6;
const BG: [u8; 4] = [0xF4, 0xF4, 0xF2, 255];

fn toy_kind(toy: Toy) -> ToyKind {
    match toy {
        Toy::Yarn => ToyKind::Yarn,
        Toy::Mouse => ToyKind::Mouse,
        Toy::Feather => ToyKind::Feather,
        Toy::Fish => ToyKind::Fish,
    }
}

fn find<'a>(all: &'a [Character], id: &str) -> &'a Character {
    all.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("找不到角色 {id}"))
}

fn composite_frame(gpu: &Offscreen, c: &Character, puppet: &Puppet, state: &State) -> RgbaImage {
    let skin = gpu.load(c).unwrap();
    let body = gpu.image(&puppet.draw(state), &skin, 1.0).unwrap();
    let spot = state.toy_spot();
    let toy = render_toy(
        &ToyInput {
            toy: toy_kind(state.toy),
            pos: [spot.p.x, spot.p.y, spot.p.z],
            turn: spot.turn,
            back: spot.back,
            elapsed: state.toy_time,
            heading: state.heading,
            show: state.toy_show,
            ..Default::default()
        },
        RenderTarget::new(1.0),
    );

    let mut out = RgbaImage::from_pixel(CELL_W, CELL_H, Rgba(BG));
    // 先叠角色（straight RGBA）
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
    // 再叠玩具（premultiplied RGBA，与上游 Still.Live -> Effects.Draw 顺序一致）
    for y in 0..CELL_H {
        for x in 0..CELL_W {
            let s = toy.pixel(x, y);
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
    out
}

/// 真实 60 FPS 弹簧推进到指定秒数后出图。
fn render_live_at(gpu: &Offscreen, c: &Character, toy: Toy, heading: f32, secs: f32) -> RgbaImage {
    let mut state = State::default();
    state.heading = heading;
    state.play_toy(toy, true);
    let mut puppet = Puppet::new(c);
    let mut rng = Rng::new(7);
    let frames = (secs * 60.0).round() as usize;
    for _ in 0..frames {
        state.step(1.0 / 60.0, &mut rng);
        puppet.tick(&state, 1.0 / 60.0);
    }
    composite_frame(gpu, c, &puppet, &state)
}

fn main() {
    let out_path = std::env::args().nth(1).unwrap_or_else(|| "toys_overview.png".into());
    let gpu = Offscreen::new().expect("需要可用显卡或软件 Vulkan 渲染器");
    println!("渲染：{}", gpu.adapter);
    let all = builtins();

    let marmalade = find(&all, "marmalade");
    let midnight = find(&all, "midnight");
    let siamese = find(&all, "siamese");
    let bear = find(&all, "bear");
    let bunny = find(&all, "bunny");
    let corgi = find(&all, "corgi");

    // 4 行主力：四种玩具 × 6 个关键时间点（覆盖完整动作周期）
    let toy_rows: Vec<(&Character, Toy, f32, &str, [f32; 6])> = vec![
        (marmalade, Toy::Yarn, -2.35, "YARN", [0.35, 0.70, 1.45, 2.20, 3.25, 3.55]),
        (midnight, Toy::Mouse, -2.35, "MOUSE", [0.70, 2.10, 2.95, 3.50, 4.10, 5.10]),
        (siamese, Toy::Feather, -0.80, "FEATHER", [0.35, 0.90, 1.50, 2.25, 2.55, 3.10]),
        (siamese, Toy::Fish, -2.35, "FISH", [0.35, 1.05, 2.35, 3.20, 4.50, 5.75]),
    ];

    // 第 5 行：多物种（兔子、熊、柯基）+ 缩放消失过渡
    let mut extra_cells: Vec<(String, RgbaImage)> = vec![
        ("BUNNY FEATHER".into(), render_live_at(&gpu, bunny, Toy::Feather, -0.80, 2.35)),
        ("BEAR FISH".into(), render_live_at(&gpu, bear, Toy::Fish, -2.35, 3.50)),
        ("CORGI YARN".into(), render_live_at(&gpu, corgi, Toy::Yarn, -2.35, 0.55)),
        ("CORGI FEATHER".into(), render_live_at(&gpu, corgi, Toy::Feather, -0.80, 1.20)),
    ];
    // 缩放消失对比（show = 0.65 与 show = 0.25）
    for (label, show) in [("SHRINK 0.65", 0.65f32), ("SHRINK 0.25", 0.25f32)] {
        let mut s = State::still_play(Toy::Yarn, 0.35, -2.35);
        s.toy_show = show;
        let mut p = Puppet::new(marmalade);
        p.snap(&s);
        extra_cells.push((label.into(), composite_frame(&gpu, marmalade, &p, &s)));
    }

    let rows = (toy_rows.len() + 1) as u32;
    let total_w = PAD + COLS * (CELL_W + PAD);
    let total_h = PAD + rows * (CELL_H + LABEL_H + PAD);
    let mut sheet = RgbaImage::from_pixel(total_w, total_h, Rgba([228, 228, 224, 255]));

    for (r, (c, toy, heading, name, times)) in toy_rows.iter().enumerate() {
        let y = PAD + r as u32 * (CELL_H + LABEL_H + PAD);
        for (col, &t) in times.iter().enumerate() {
            let x = PAD + col as u32 * (CELL_W + PAD);
            let tile = render_live_at(&gpu, c, *toy, *heading, t);
            blit(&mut sheet, &tile, x, y + LABEL_H);
            draw_label(&mut sheet, x, y, &format!("{name} T={t:.2}S"));
        }
    }

    let y = PAD + toy_rows.len() as u32 * (CELL_H + LABEL_H + PAD);
    for (col, (label, tile)) in extra_cells.iter().enumerate() {
        let x = PAD + col as u32 * (CELL_W + PAD);
        blit(&mut sheet, tile, x, y + LABEL_H);
        draw_label(&mut sheet, x, y, label);
    }

    sheet.save(&out_path).unwrap_or_else(|e| panic!("写不了 {out_path}：{e}"));
    println!("已写入 {out_path}（{total_w}×{total_h}）");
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
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        _ => [0x00; 7],
    }
}
