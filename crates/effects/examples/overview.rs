//! 生成“每种特效 × 若干时间点 + 中英文/音量气泡 + 毛线球”总览 PNG。
//!
//! 用法：
//! ```bash
//! cargo run -p cat-effects --example overview -- effects_overview.png
//! ```

use std::path::PathBuf;

use cat_effects::{
    render_effect, render_yarn, Anchors, EffectInput, EffectKind, FontData, FontSet, RenderTarget,
    Rgb, RgbaImage, Vec2, YarnStyle, CANVAS, DEFAULT_ACCENT,
};

const CELL_W: u32 = 240;
const CELL_H: u32 = 220;
const HEADER_H: u32 = 26;
const PAD: u32 = 8;
const COLS: usize = 6;

fn load_bundled_fonts() -> FontSet {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let primary =
        FontData::from_file(dir.join("DejaVuSans-Bold-subset.ttf"), 0).expect("load DejaVuSans-Bold-subset.ttf");
    let cjk = FontData::from_file(dir.join("NotoSansCJKsc-Bold-subset.otf"), 0)
        .expect("load NotoSansCJKsc-Bold-subset.otf");
    FontSet::new().with_font(primary).with_font(cjk)
}

enum CellSpec<'a> {
    Effect {
        label: &'a str,
        input: EffectInput<'a>,
    },
    Yarn {
        label: &'a str,
        spin: f32,
        scale: f32,
        style: YarnStyle,
    },
}

fn main() {
    let out_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "effects_overview.png".to_string());
    let fonts = load_bundled_fonts();

    // 接近上游黑猫站立/睡觉/晕倒时的典型锚点位置，便于与 docs/reactions.png 对照
    let stand = Anchors {
        head: Vec2::new(104.0, 108.0),
        ear_top: Vec2::new(104.0, 146.0),
        paw: Vec2::new(98.0, 62.0),
    };
    let sleep_anchors = Anchors {
        head: Vec2::new(108.0, 86.0),
        ear_top: Vec2::new(108.0, 114.0),
        paw: Vec2::new(100.0, 58.0),
    };
    let fall_anchors = Anchors {
        head: Vec2::new(98.0, 84.0),
        ear_top: Vec2::new(98.0, 106.0),
        paw: Vec2::new(112.0, 62.0),
    };
    let purr_anchors = Anchors {
        head: Vec2::new(120.0, 108.0),
        ear_top: Vec2::new(120.0, 148.0),
        paw: Vec2::new(120.0, 60.0),
    };

    let rows: Vec<(&str, Vec<CellSpec<'_>>)> = vec![
        (
            "Tap Marks (Left / Right / Both)",
            vec![
                CellSpec::Effect {
                    label: "LeftPaw t=0.05",
                    input: EffectInput {
                        kind: EffectKind::LeftPaw,
                        elapsed: 0.05,
                        anchors: stand,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "LeftPaw t=0.14",
                    input: EffectInput {
                        kind: EffectKind::LeftPaw,
                        elapsed: 0.14,
                        anchors: stand,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "LeftPaw t=0.24",
                    input: EffectInput {
                        kind: EffectKind::LeftPaw,
                        elapsed: 0.24,
                        anchors: stand,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "RightPaw t=0.18",
                    input: EffectInput {
                        kind: EffectKind::RightPaw,
                        elapsed: 0.18,
                        heading: -0.6,
                        anchors: Anchors {
                            paw: Vec2::new(142.0, 62.0),
                            ..stand
                        },
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "BothPaws t=0.20",
                    input: EffectInput {
                        kind: EffectKind::BothPaws,
                        elapsed: 0.20,
                        heading: -1.57,
                        anchors: Anchors {
                            paw: Vec2::new(120.0, 60.0),
                            ..stand
                        },
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "BothPaws t=0.42",
                    input: EffectInput {
                        kind: EffectKind::BothPaws,
                        elapsed: 0.42,
                        anchors: stand,
                        ..Default::default()
                    },
                },
            ],
        ),
        (
            "Sleep Zzz",
            vec![
                CellSpec::Effect {
                    label: "Sleep t=1.00",
                    input: EffectInput {
                        kind: EffectKind::Sleep,
                        elapsed: 1.0,
                        anchors: sleep_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Sleep t=1.50",
                    input: EffectInput {
                        kind: EffectKind::Sleep,
                        elapsed: 1.5,
                        anchors: sleep_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Sleep t=2.10",
                    input: EffectInput {
                        kind: EffectKind::Sleep,
                        elapsed: 2.1,
                        anchors: sleep_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Sleep t=2.70",
                    input: EffectInput {
                        kind: EffectKind::Sleep,
                        elapsed: 2.7,
                        anchors: sleep_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Sleep t=3.30",
                    input: EffectInput {
                        kind: EffectKind::Sleep,
                        elapsed: 3.3,
                        anchors: sleep_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Sleep t=4.00",
                    input: EffectInput {
                        kind: EffectKind::Sleep,
                        elapsed: 4.0,
                        anchors: sleep_anchors,
                        ..Default::default()
                    },
                },
            ],
        ),
        (
            "Speech Bubble (EN & Loudness)",
            vec![
                CellSpec::Effect {
                    label: "Meow t=0.00",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.0,
                        anchors: stand,
                        text: "MEOW!",
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Pop t=0.08",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.08,
                        anchors: stand,
                        text: "MEOW!",
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Loud 0.2 t=0.35",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        anchors: stand,
                        text: "MEOW!",
                        loudness: 0.2,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Loud 0.7 t=0.35",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        anchors: stand,
                        text: "MEOW!",
                        loudness: 0.7,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Loud 1.0 t=0.35",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        anchors: stand,
                        text: "MEOW!",
                        loudness: 1.0,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Fade t=0.98",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.98,
                        anchors: stand,
                        text: "MEOW!",
                        loudness: 0.7,
                        ..Default::default()
                    },
                },
            ],
        ),
        (
            "Speech Bubble (CJK & Long Fit)",
            vec![
                CellSpec::Effect {
                    label: "ZH Short",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        anchors: stand,
                        text: "喵！",
                        loudness: 0.7,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "ZH RightDir",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        heading: 0.0,
                        anchors: stand,
                        text: "汪汪！",
                        loudness: 0.7,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "ZH 10c L=0.7",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        anchors: stand,
                        text: "今天天气真不错呀喵！",
                        loudness: 0.7,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "ZH 10c L=1.0",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        anchors: stand,
                        text: "今天天气真不错呀喵！",
                        loudness: 1.0,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "EN Long",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        anchors: stand,
                        text: "GOOD MORNING!",
                        loudness: 0.9,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "After t=1.15",
                    input: EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 1.15,
                        anchors: stand,
                        text: "喵！",
                        loudness: 0.7,
                        ..Default::default()
                    },
                },
            ],
        ),
        (
            "Purr (Hearts & Vibration)",
            vec![
                CellSpec::Effect {
                    label: "Purr t=0.00",
                    input: EffectInput {
                        kind: EffectKind::Purr,
                        elapsed: 0.0,
                        anchors: purr_anchors,
                        accent: DEFAULT_ACCENT,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Purr t=0.05",
                    input: EffectInput {
                        kind: EffectKind::Purr,
                        elapsed: 0.05,
                        anchors: purr_anchors,
                        accent: DEFAULT_ACCENT,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Purr t=0.35",
                    input: EffectInput {
                        kind: EffectKind::Purr,
                        elapsed: 0.35,
                        anchors: purr_anchors,
                        accent: DEFAULT_ACCENT,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Purr t=0.80",
                    input: EffectInput {
                        kind: EffectKind::Purr,
                        elapsed: 0.80,
                        anchors: purr_anchors,
                        accent: Rgb::from_hex(0xF08CA0),
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Purr t=1.40",
                    input: EffectInput {
                        kind: EffectKind::Purr,
                        elapsed: 1.40,
                        anchors: purr_anchors,
                        accent: DEFAULT_ACCENT,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Purr t=1.95",
                    input: EffectInput {
                        kind: EffectKind::Purr,
                        elapsed: 1.95,
                        anchors: purr_anchors,
                        accent: DEFAULT_ACCENT,
                        ..Default::default()
                    },
                },
            ],
        ),
        (
            "Fall (Dizzy Stars)",
            vec![
                CellSpec::Effect {
                    label: "Fall t=0.75",
                    input: EffectInput {
                        kind: EffectKind::Fall,
                        elapsed: 0.75,
                        anchors: fall_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Fall t=0.92",
                    input: EffectInput {
                        kind: EffectKind::Fall,
                        elapsed: 0.92,
                        anchors: fall_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Fall t=1.40",
                    input: EffectInput {
                        kind: EffectKind::Fall,
                        elapsed: 1.40,
                        anchors: fall_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Fall t=2.00",
                    input: EffectInput {
                        kind: EffectKind::Fall,
                        elapsed: 2.00,
                        anchors: fall_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Fall t=2.48",
                    input: EffectInput {
                        kind: EffectKind::Fall,
                        elapsed: 2.48,
                        anchors: fall_anchors,
                        ..Default::default()
                    },
                },
                CellSpec::Effect {
                    label: "Fall t=2.65",
                    input: EffectInput {
                        kind: EffectKind::Fall,
                        elapsed: 2.65,
                        anchors: fall_anchors,
                        ..Default::default()
                    },
                },
            ],
        ),
        (
            "Yarn Ball (Spin / Style / Scale)",
            vec![
                CellSpec::Yarn {
                    label: "Gold 1.0x s=0",
                    spin: 0.0,
                    scale: 1.0,
                    style: YarnStyle::GOLD,
                },
                CellSpec::Yarn {
                    label: "Gold 1.5x s=1.2",
                    spin: 1.2,
                    scale: 1.5,
                    style: YarnStyle::GOLD,
                },
                CellSpec::Yarn {
                    label: "Gold 2.0x s=2.4",
                    spin: 2.4,
                    scale: 2.0,
                    style: YarnStyle::GOLD,
                },
                CellSpec::Yarn {
                    label: "Red 1.0x s=0.5",
                    spin: 0.5,
                    scale: 1.0,
                    style: YarnStyle::RED,
                },
                CellSpec::Yarn {
                    label: "Red 1.5x s=1.8",
                    spin: 1.8,
                    scale: 1.5,
                    style: YarnStyle::RED,
                },
                CellSpec::Yarn {
                    label: "Red 2.0x s=3.1",
                    spin: 3.1,
                    scale: 2.0,
                    style: YarnStyle::RED,
                },
            ],
        ),
    ];

    let total_w = PAD + (COLS as u32) * (CELL_W + PAD);
    let total_h = PAD + (rows.len() as u32) * (CELL_H + HEADER_H + PAD);
    let mut sheet = RgbaImage::transparent(total_w, total_h);
    fill_rect(&mut sheet, 0, 0, total_w, total_h, [232, 232, 232, 255]);

    for (row_idx, (_row_title, cells)) in rows.iter().enumerate() {
        let cell_y = PAD + (row_idx as u32) * (CELL_H + HEADER_H + PAD) + HEADER_H;
        for (col_idx, cell) in cells.iter().enumerate() {
            let cell_x = PAD + (col_idx as u32) * (CELL_W + PAD);
            // 单元格背景与细边框
            fill_rect(
                &mut sheet,
                cell_x,
                cell_y,
                CELL_W,
                CELL_H,
                [242, 242, 242, 255],
            );
            draw_border(
                &mut sheet,
                cell_x,
                cell_y,
                CELL_W,
                CELL_H,
                [205, 205, 205, 255],
            );

            match cell {
                CellSpec::Effect { label, input } => {
                    draw_anchor_guides(&mut sheet, cell_x, cell_y, input.anchors);
                    let img = render_effect(input, &fonts, RenderTarget::new(1.0));
                    blit_premul(&mut sheet, &img, cell_x, cell_y);
                    draw_label_bar(&mut sheet, &fonts, cell_x, cell_y - HEADER_H, label);
                }
                CellSpec::Yarn {
                    label,
                    spin,
                    scale,
                    style,
                } => {
                    let img = render_yarn(*spin, *scale, *style);
                    let ox = cell_x + (CELL_W.saturating_sub(img.width)) / 2;
                    let oy = cell_y + (CELL_H.saturating_sub(img.height)) / 2;
                    blit_premul(&mut sheet, &img, ox, oy);
                    draw_label_bar(&mut sheet, &fonts, cell_x, cell_y - HEADER_H, label);
                }
            }
        }
    }

    save_png(&sheet, &out_path)
        .unwrap_or_else(|e| panic!("failed to write {out_path}: {e}"));
    println!("Saved effects overview ({total_w}x{total_h}) to {out_path}");
}

fn save_png(img: &RgbaImage, path: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut buf = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut buf, img.width, img.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&img.to_straight_rgba())?;
    }
    std::fs::write(path, buf)?;
    Ok(())
}

fn fill_rect(dst: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, rgba: [u8; 4]) {
    let x1 = (x + w).min(dst.width);
    let y1 = (y + h).min(dst.height);
    for py in y..y1 {
        for px in x..x1 {
            let idx = ((py as usize) * (dst.width as usize) + (px as usize)) * 4;
            dst.data[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
}

fn draw_border(dst: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, rgba: [u8; 4]) {
    fill_rect(dst, x, y, w, 1, rgba);
    fill_rect(dst, x, y + h - 1, w, 1, rgba);
    fill_rect(dst, x, y, 1, h, rgba);
    fill_rect(dst, x + w - 1, y, 1, h, rgba);
}

fn draw_anchor_guides(dst: &mut RgbaImage, cell_x: u32, cell_y: u32, a: Anchors) {
    // 极淡参考点：头（灰圆点）、耳尖（灰横线）、爪（灰十字），便于核对相对位置
    let to_px = |p: Vec2| -> (i32, i32) {
        (
            cell_x as i32 + p.x.round() as i32,
            cell_y as i32 + (CANVAS.1 - p.y).round() as i32,
        )
    };
    let (hx, hy) = to_px(a.head);
    draw_dot(dst, hx, hy, 4, [210, 210, 215, 255]);
    let (ex, ey) = to_px(a.ear_top);
    for dx in -6..=6 {
        set_px(dst, ex + dx, ey, [205, 205, 215, 255]);
    }
    let (px, py) = to_px(a.paw);
    for d in -4..=4 {
        set_px(dst, px + d, py, [200, 210, 200, 255]);
        set_px(dst, px, py + d, [200, 210, 200, 255]);
    }
}

fn draw_dot(dst: &mut RgbaImage, cx: i32, cy: i32, r: i32, rgba: [u8; 4]) {
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                set_px(dst, cx + dx, cy + dy, rgba);
            }
        }
    }
}

fn set_px(dst: &mut RgbaImage, x: i32, y: i32, rgba: [u8; 4]) {
    if x < 0 || y < 0 || x >= dst.width as i32 || y >= dst.height as i32 {
        return;
    }
    let idx = ((y as usize) * (dst.width as usize) + (x as usize)) * 4;
    dst.data[idx..idx + 4].copy_from_slice(&rgba);
}

fn blit_premul(dst: &mut RgbaImage, src: &RgbaImage, ox: u32, oy: u32) {
    for sy in 0..src.height {
        let dy = oy + sy;
        if dy >= dst.height {
            continue;
        }
        for sx in 0..src.width {
            let dx = ox + sx;
            if dx >= dst.width {
                continue;
            }
            let s = src.pixel(sx, sy);
            let sa = s[3] as u32;
            if sa == 0 {
                continue;
            }
            let idx = ((dy as usize) * (dst.width as usize) + (dx as usize)) * 4;
            if sa == 255 {
                dst.data[idx..idx + 4].copy_from_slice(&s);
            } else {
                let inv = 255 - sa;
                for (c, &sc) in s.iter().enumerate().take(3) {
                    let d = dst.data[idx + c] as u32;
                    dst.data[idx + c] = (sc as u32 + (d * inv + 127) / 255).min(255) as u8;
                }
                let da = dst.data[idx + 3] as u32;
                dst.data[idx + 3] = (sa + (da * inv + 127) / 255).min(255) as u8;
            }
        }
    }
}

fn draw_label_bar(dst: &mut RgbaImage, _fonts: &FontSet, x: u32, y: u32, label: &str) {
    // 顶部极简 5×7 点阵英文标签，确保总览图不依赖额外排版库即可清晰标注
    fill_rect(dst, x, y + 4, CELL_W, HEADER_H - 4, [222, 222, 226, 255]);
    let mut cx = x as i32 + 6;
    let cy = y as i32 + 10;
    for ch in label.chars() {
        let glyph = bitmap_5x7(ch);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..5 {
                if (bits >> (4 - col)) & 1 != 0 {
                    set_px(dst, cx + col, cy + row as i32, [45, 45, 50, 255]);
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
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '=' => [0x00, 0x00, 0x1F, 0x00, 0x1F, 0x00, 0x00],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '!' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x00, 0x04],
        _ => [0x00; 7],
    }
}
