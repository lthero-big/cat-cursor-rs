//! 输出第二批服装总览图：
//! 1. 单品（头饰 13 件 / 其余部位 13 件）在橘猫、兔子、柯基上的正面与侧面
//! 2. 6 套主题套装在橘猫、兔子、柯基上的正面、侧面与背面
//! 3. 女仆装改色、围裙单穿、坐/趴/睡/跑/转圈/伸懒腰/喂食及特殊体型狗检查图
//!
//! 用法：`cargo run -p cat-cursor --example outfits_batch2_overview -- [输出目录]`

use cat_core::{builtin_sets, builtins, math::PI, Act, Character, MoveLibrary, Outfit, Slot, State, Wardrobe, Worn};
use cat_effects::{FontData, FontSet};
use cat_render::Offscreen;
use std::path::{Path, PathBuf};
use tiny_skia::{Color, FillRule, FilterQuality, IntSize, Paint, Pixmap, PixmapPaint, Rect, Transform};

const BG: u32 = 0xeee9e0;
const TILE_BG: u32 = 0xf7f4ee;
const HEADER_BG: u32 = 0xdad3c8;
const ROW_BG: u32 = 0xe4ded4;
const FG: u32 = 0x2c2622;

const HEAD_ITEMS: [&str; 13] = [
    "beret",
    "pearl-turban",
    "maid-headband",
    "bear-hood",
    "bunny-hood",
    "shark-hood",
    "dino-hood",
    "frog-hood",
    "wizard-hat",
    "pirate-hat",
    "musketeer-hat",
    "knight-helm",
    "merchant-cap",
];

const OTHER_ITEMS: [&str; 13] = [
    "eyepatch",
    "earmuffs",
    "maid-collar",
    "maid-dress",
    "pirate-coat",
    "musketeer-tabard",
    "knight-armor",
    "merchant-vest",
    "grand-cloak",
    "wizard-cloak",
    "maid-apron",
    "merchant-pack",
    "maid-shoes",
];

fn load_font() -> FontSet {
    let mut fonts = FontSet::new();
    let win_dir =
        PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    for (path, idx) in [
        (win_dir.join("msyhbd.ttc"), 0),
        (win_dir.join("msyh.ttc"), 0),
        (PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"), 2),
        (PathBuf::from("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"), 2),
    ] {
        if let Ok(f) = FontData::from_file(path, idx) {
            fonts.push(f);
            break;
        }
    }
    fonts
}

fn color(c: u32) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255)
}

fn fill_rect(dst: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: u32) {
    let Some(r) = Rect::from_xywh(x, y, w, h) else { return };
    let mut p = Paint::default();
    p.set_color(color(c));
    dst.fill_rect(r, &p, Transform::identity(), None);
}

fn draw_text(dst: &mut Pixmap, font: &FontSet, cx: f32, cy: f32, text: &str, size: f32, c: u32) {
    let Some(tp) = font.build_centered_text_path(text, size) else { return };
    let mut p = Paint::default();
    p.set_color(color(c));
    dst.fill_path(&tp.path, &p, FillRule::Winding, Transform::from_row(1., 0., 0., -1., cx, cy), None);
}

fn to_pixmap(mut img: image::RgbaImage) -> Pixmap {
    for p in img.pixels_mut() {
        let a = p[3] as u16;
        for ch in &mut p.0[..3] {
            *ch = ((*ch as u16 * a) / 255) as u8;
        }
    }
    let size = IntSize::from_wh(img.width(), img.height()).unwrap();
    Pixmap::from_vec(img.into_raw(), size).unwrap()
}

fn opaque_bounds(img: &image::RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    let (mut l, mut t, mut r, mut b) = (w, h, 0u32, 0u32);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 18 {
            l = l.min(x);
            t = t.min(y);
            r = r.max(x);
            b = b.max(y);
        }
    }
    (l <= r && t <= b).then_some((l, t, r, b))
}

fn blit_fit(dst: &mut Pixmap, img: &image::RgbaImage, x: f32, y: f32, tw: f32, th: f32) {
    let Some((l, t, r, b)) = opaque_bounds(img) else { return };
    let cropped = image::imageops::crop_imm(img, l, t, r - l + 1, b - t + 1).to_image();
    let pm = to_pixmap(cropped);
    let (pw, ph) = (pm.width() as f32, pm.height() as f32);
    let margin = 10.0;
    let s = ((tw - 2. * margin) / pw).min((th - 2. * margin) / ph).min(1.0);
    let tr = Transform::from_row(s, 0., 0., s, x + (tw - pw * s) * 0.5, y + (th - ph * s) * 0.5);
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    dst.draw_pixmap(0, 0, pm.as_ref(), &paint, tr, None);
}

fn render_items_sheet(gpu: &Offscreen, font: &FontSet, all: &[Character], title: &str, ids: &[&str], out: &Path) {
    let wdb = Wardrobe::builtin();
    let pets = [("marmalade", "猫"), ("bunny", "兔"), ("corgi", "柯基")];
    let views = [("正面", -PI / 2.0), ("侧面", -0.25)];
    let cols = pets.len() * views.len();
    let (scale, tw, th, label_w, header_h, pad) = (2.2f32, 180u32, 176u32, 148u32, 46u32, 6u32);
    let w = pad + label_w + cols as u32 * (tw + pad);
    let h = pad + header_h + ids.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));

    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(
        &mut sheet,
        font,
        pad as f32 + (label_w - pad) as f32 * 0.5,
        pad as f32 + (header_h - pad) as f32 * 0.5,
        title,
        16.0,
        FG,
    );
    for (pi, (_, pname)) in pets.iter().enumerate() {
        for (vi, (vname, _)) in views.iter().enumerate() {
            let ci = pi * views.len() + vi;
            let x = pad + label_w + ci as u32 * (tw + pad);
            draw_text(
                &mut sheet,
                font,
                x as f32 + tw as f32 * 0.5,
                pad as f32 + (header_h - pad) as f32 * 0.5,
                &format!("{pname} · {vname}"),
                16.0,
                FG,
            );
        }
    }

    for (ri, id) in ids.iter().enumerate() {
        let g = wdb.get(id).unwrap_or_else(|| panic!("missing garment {id}"));
        let mut o = Outfit::default();
        o.wear_slot(g.slot, Some(Worn::new(&g.id)), wdb);
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(
            &mut sheet,
            font,
            pad as f32 + (label_w - pad) as f32 * 0.5,
            y as f32 + th as f32 * 0.5,
            &g.name,
            18.0,
            FG,
        );
        for (pi, (pid, _)) in pets.iter().enumerate() {
            let c = all.iter().find(|c| c.id == *pid).unwrap();
            for (vi, (_, heading)) in views.iter().enumerate() {
                let ci = pi * views.len() + vi;
                let x = pad + label_w + ci as u32 * (tw + pad);
                fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
                let st = State::still(Act::Idle, 0.6, *heading, 1.6);
                let (tile, probs) = gpu.dressed(c, &o, wdb, &st, scale).unwrap();
                assert!(probs.is_empty(), "{id}: {probs:?}");
                blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32);
            }
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn render_sets_sheet(gpu: &Offscreen, font: &FontSet, all: &[Character], out: &Path) {
    let wdb = Wardrobe::builtin();
    let sets = builtin_sets();
    let pets = [("marmalade", "猫"), ("bunny", "兔"), ("corgi", "柯基")];
    let views = [("正面", -PI / 2.0), ("侧面", -0.25), ("背面", PI / 2.0)];
    let cols = pets.len() * views.len();
    let (scale, tw, th, label_w, header_h, pad) = (2.2f32, 178u32, 178u32, 120u32, 48u32, 6u32);
    let w = pad + label_w + cols as u32 * (tw + pad);
    let h = pad + header_h + sets.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));

    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(
        &mut sheet,
        font,
        pad as f32 + (label_w - pad) as f32 * 0.5,
        pad as f32 + (header_h - pad) as f32 * 0.5,
        "主题套装",
        17.0,
        FG,
    );
    for (pi, (_, pname)) in pets.iter().enumerate() {
        for (vi, (vname, _)) in views.iter().enumerate() {
            let ci = pi * views.len() + vi;
            let x = pad + label_w + ci as u32 * (tw + pad);
            draw_text(
                &mut sheet,
                font,
                x as f32 + tw as f32 * 0.5,
                pad as f32 + (header_h - pad) as f32 * 0.5,
                &format!("{pname} · {vname}"),
                15.0,
                FG,
            );
        }
    }

    for (ri, set) in sets.iter().enumerate() {
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(
            &mut sheet,
            font,
            pad as f32 + (label_w - pad) as f32 * 0.5,
            y as f32 + th as f32 * 0.5,
            &set.name,
            20.0,
            FG,
        );
        for (pi, (pid, _)) in pets.iter().enumerate() {
            let c = all.iter().find(|c| c.id == *pid).unwrap();
            for (vi, (_, heading)) in views.iter().enumerate() {
                let ci = pi * views.len() + vi;
                let x = pad + label_w + ci as u32 * (tw + pad);
                fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
                let st = State::still(Act::Idle, 0.6, *heading, 1.6);
                let (tile, probs) = gpu.dressed(c, &set.outfit, wdb, &st, scale).unwrap();
                assert!(probs.is_empty(), "{}: {probs:?}", set.id);
                blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32);
            }
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn render_maid_and_poses(gpu: &Offscreen, font: &FontSet, all: &[Character], out: &Path) {
    let wdb = Wardrobe::builtin();
    let cat = all.iter().find(|c| c.id == "marmalade").unwrap();
    let maid = builtin_sets().iter().find(|s| s.id == "maid").unwrap().outfit.clone();
    let mut pink_maid = maid.clone();
    pink_maid.set(
        Slot::Body,
        Some(Worn { item: "maid-dress".into(), colors: vec![[0.92, 0.50, 0.66], [0.99, 0.98, 0.96]] }),
    );
    pink_maid.set(
        Slot::Back,
        Some(Worn { item: "maid-apron".into(), colors: vec![[0.99, 0.98, 0.96], [0.92, 0.50, 0.66]] }),
    );
    let mut blue_maid = maid.clone();
    blue_maid.set(
        Slot::Body,
        Some(Worn { item: "maid-dress".into(), colors: vec![[0.24, 0.56, 0.87], [0.99, 0.98, 0.96]] }),
    );
    blue_maid.set(
        Slot::Back,
        Some(Worn { item: "maid-apron".into(), colors: vec![[0.99, 0.98, 0.96], [0.24, 0.56, 0.87]] }),
    );
    let mut apron_with_sweater = Outfit::default();
    apron_with_sweater.set(Slot::Body, Some(Worn::new("sweater")));
    apron_with_sweater.set(Slot::Back, Some(Worn::new("maid-apron")));

    let moves = MoveLibrary::builtin();
    let spin_mv = moves.get("spin").unwrap().clone();
    let loaf_mv = moves.get("loaf").unwrap().clone();
    let spin = State::still_idle_move(spin_mv.clone(), spin_mv.duration() * 0.45, -PI / 2.0);
    let loaf = State::still_idle_move(loaf_mv.clone(), loaf_mv.duration() * 0.5, -0.8);
    let mut roll = State::still(Act::Roll, 0.45, -0.5, 1.6);
    roll.roll_angle = 1.2;
    let cloak = single("grand-cloak");
    let wizard = builtin_sets().iter().find(|s| s.id == "wizard").unwrap().outfit.clone();

    let cells: Vec<(&str, &Outfit, State)> = vec![
        ("粉色女仆 · 侧前", &pink_maid, State::still(Act::Idle, 0.6, -0.85, 1.6)),
        ("蓝色女仆 · 背面", &blue_maid, State::still(Act::Idle, 0.6, PI / 2.0, 1.6)),
        ("围裙配毛衣 · 背面", &apron_with_sweater, State::still(Act::Idle, 0.6, PI / 2.0, 1.6)),
        ("女仆 · 坐姿", &maid, State::still(Act::Sit, 0.8, -0.95, 1.6)),
        ("女仆 · 趴着", &maid, loaf),
        ("女仆 · 睡觉", &maid, State::still(Act::Sleep, 1.5, -0.8, 1.6)),
        ("女仆 · 转圈", &maid, spin),
        ("女仆 · 跑动", &maid, State::still(Act::Run, 0.25, -0.18, 1.6)),
        ("女仆 · 扑", &maid, State::still(Act::Pounce, 0.35, -0.35, 1.6)),
        ("女仆 · 伸懒腰", &maid, State::still(Act::Stretch, 0.6, -0.20, 1.6)),
        ("女仆 · 喂食", &maid, State::still(Act::Eat, 0.55, -0.5, 1.6)),
        ("女仆 · 追球", &maid, State::still_play(cat_core::Toy::Yarn, 0.6, -0.65)),
        ("女仆 · 打滚", &maid, roll.clone()),
        ("大披风 · 追球", &cloak, State::still_play(cat_core::Toy::Yarn, 0.6, -0.65)),
        ("巫师 · 打滚", &wizard, roll),
    ];

    let (cols, tw, th, label_h, pad, scale) = (5u32, 220u32, 210u32, 36u32, 8u32, 2.4f32);
    let rows = (cells.len() as u32).div_ceil(cols);
    let w = pad + cols * (tw + pad);
    let h = pad + rows * (label_h + th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));
    for (idx, (title, outfit, state)) in cells.iter().enumerate() {
        let col = idx as u32 % cols;
        let row = idx as u32 / cols;
        let x = pad + col * (tw + pad);
        let y = pad + row * (label_h + th + pad);
        fill_rect(&mut sheet, x as f32, y as f32, tw as f32, (label_h - 4) as f32, HEADER_BG);
        draw_text(&mut sheet, font, x as f32 + tw as f32 * 0.5, y as f32 + (label_h - 4) as f32 * 0.5, title, 15.0, FG);
        fill_rect(&mut sheet, x as f32, (y + label_h) as f32, tw as f32, th as f32, TILE_BG);
        let (tile, _) = gpu.dressed(cat, outfit, wdb, state, scale).unwrap();
        blit_fit(&mut sheet, &tile, x as f32, (y + label_h) as f32, tw as f32, th as f32);
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn render_special_dogs(gpu: &Offscreen, font: &FontSet, all: &[Character], out: &Path) {
    let wdb = Wardrobe::builtin();
    let dogs = [("frenchie", "法斗"), ("samoyed", "萨摩耶"), ("poodle", "泰迪"), ("golden", "金毛")];
    let maid = builtin_sets().iter().find(|s| s.id == "maid").unwrap().outfit.clone();
    let knight = builtin_sets().iter().find(|s| s.id == "knight").unwrap().outfit.clone();
    let wizard = builtin_sets().iter().find(|s| s.id == "wizard").unwrap().outfit.clone();
    let mut shark = Outfit::default();
    shark.set(Slot::Head, Some(Worn::new("shark-hood")));
    shark.set(Slot::Back, Some(Worn::new("grand-cloak")));
    let mut earmuffs = Outfit::default();
    earmuffs.set(Slot::Ears, Some(Worn::new("earmuffs")));
    earmuffs.set(Slot::Eyes, Some(Worn::new("eyepatch")));
    let cols: [(&str, &Outfit, f32); 5] = [
        ("鲨鱼头套 + 大披风", &shark, -0.85),
        ("毛绒耳包 + 海盗眼罩", &earmuffs, -1.2),
        ("女仆套装", &maid, -0.85),
        ("骑士套装", &knight, -0.85),
        ("巫师套装", &wizard, -0.85),
    ];
    let (scale, tw, th, label_w, header_h, pad) = (2.4f32, 220u32, 210u32, 128u32, 46u32, 8u32);
    let w = pad + label_w + cols.len() as u32 * (tw + pad);
    let h = pad + header_h + dogs.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));
    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, "特殊体型狗", 16.0, FG);
    for (ci, (title, _, _)) in cols.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        draw_text(&mut sheet, font, x as f32 + tw as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, title, 15.0, FG);
    }
    for (ri, (id, name)) in dogs.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *id).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, y as f32 + th as f32 * 0.5, name, 19.0, FG);
        for (ci, (_, outfit, heading)) in cols.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
            let st = State::still(Act::Idle, 0.6, *heading, 1.6);
            let (tile, _) = gpu.dressed(c, outfit, wdb, &st, scale).unwrap();
            blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32);
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn render_closeup_sheet(
    gpu: &Offscreen,
    font: &FontSet,
    cat: &Character,
    title: &str,
    entries: &[(&str, Outfit)],
    out: &Path,
) {
    let wdb = Wardrobe::builtin();
    let views = [("正面", -PI / 2.0), ("斜前", -0.85), ("侧面", -0.05), ("背面", PI / 2.0)];
    let (scale, tw, th, label_w, header_h, pad) = (3.4f32, 340u32, 340u32, 176u32, 54u32, 8u32);
    let w = pad + label_w + views.len() as u32 * (tw + pad);
    let h = pad + header_h + entries.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));

    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(
        &mut sheet,
        font,
        pad as f32 + (label_w - pad) as f32 * 0.5,
        pad as f32 + (header_h - pad) as f32 * 0.5,
        title,
        18.0,
        FG,
    );
    for (ci, (vname, _)) in views.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        draw_text(
            &mut sheet,
            font,
            x as f32 + tw as f32 * 0.5,
            pad as f32 + (header_h - pad) as f32 * 0.5,
            vname,
            20.0,
            FG,
        );
    }

    for (ri, (label, outfit)) in entries.iter().enumerate() {
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(
            &mut sheet,
            font,
            pad as f32 + (label_w - pad) as f32 * 0.5,
            y as f32 + th as f32 * 0.5,
            label,
            20.0,
            FG,
        );
        for (ci, (_, heading)) in views.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
            let st = State::still(Act::Idle, 0.6, *heading, 1.6);
            let (tile, probs) = gpu.dressed(cat, outfit, wdb, &st, scale).unwrap();
            assert!(probs.is_empty(), "{label}: {probs:?}");
            blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32);
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn single(id: &str) -> Outfit {
    let g = Wardrobe::builtin().get(id).unwrap_or_else(|| panic!("missing {id}"));
    let mut o = Outfit::default();
    o.set(g.slot, Some(Worn::new(&g.id)));
    o
}

fn combo(ids: &[&str]) -> Outfit {
    let wdb = Wardrobe::builtin();
    let mut o = Outfit::default();
    for id in ids {
        let g = wdb.get(id).unwrap_or_else(|| panic!("missing {id}"));
        o.set(g.slot, Some(Worn::new(&g.id)));
    }
    o
}

fn render_sample_sheet(
    gpu: &Offscreen,
    font: &FontSet,
    all: &[Character],
    title: &str,
    rows: &[(&str, &str, Outfit)],
    out: &Path,
) {
    let wdb = Wardrobe::builtin();
    let cols: [(&str, State); 7] = [
        ("正面", State::still(Act::Idle, 0.6, -PI / 2.0, 1.6)),
        ("斜前", State::still(Act::Idle, 0.6, -PI / 2.0 + 0.58, 1.6)),
        ("侧面", State::still(Act::Idle, 0.6, -0.06, 1.6)),
        ("背面", State::still(Act::Idle, 0.6, PI / 2.0, 1.6)),
        ("坐", State::still(Act::Sit, 0.6, -PI / 2.0 + 0.45, 1.6)),
        ("趴", State::still(Act::Sleep, 1.2, -PI / 2.0 + 0.45, 1.6)),
        ("跑", State::still(Act::Run, 0.35, -0.18, 1.6)),
    ];
    let (scale, tw, th, label_w, header_h, pad) = (2.8f32, 360u32, 360u32, 168u32, 56u32, 8u32);
    let w = pad + label_w + cols.len() as u32 * (tw + pad);
    let h = pad + header_h + rows.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));

    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(
        &mut sheet,
        font,
        pad as f32 + (label_w - pad) as f32 * 0.5,
        pad as f32 + (header_h - pad) as f32 * 0.5,
        title,
        20.0,
        FG,
    );
    for (ci, (cname, _)) in cols.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        draw_text(
            &mut sheet,
            font,
            x as f32 + tw as f32 * 0.5,
            pad as f32 + (header_h - pad) as f32 * 0.5,
            cname,
            22.0,
            FG,
        );
    }

    for (ri, (label, pet_id, outfit)) in rows.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *pet_id).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(
            &mut sheet,
            font,
            pad as f32 + (label_w - pad) as f32 * 0.5,
            y as f32 + th as f32 * 0.5,
            label,
            22.0,
            FG,
        );
        for (ci, (_, st)) in cols.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
            let (tile, probs) = gpu.dressed(c, outfit, wdb, st, scale).unwrap();
            assert!(probs.is_empty(), "{label}: {probs:?}");
            blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32);
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let samples_only = args.iter().any(|a| a == "--samples");
    let dir = PathBuf::from(
        args.iter().find(|a| !a.starts_with("--")).cloned().unwrap_or_else(|| "batch2-preview".into()),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let gpu = Offscreen::new().unwrap();
    let font = load_font();
    let all = builtins();
    if samples_only {
        let pets = [("猫", "marmalade"), ("兔", "bunny"), ("柯基", "corgi"), ("萨摩耶", "samoyed")];
        let bear_rows: Vec<_> = pets.iter().map(|(n, id)| (*n, *id, single("bear-hood"))).collect();
        render_sample_sheet(&gpu, &font, &all, "小熊头套", &bear_rows, &dir.join("sample_bear_hood.png"));

        let mut cloak_rows: Vec<_> = pets.iter().map(|(n, id)| (*n, *id, single("grand-cloak"))).collect();
        cloak_rows.push(("普通披风(对照)", "marmalade", single("cape")));
        render_sample_sheet(&gpu, &font, &all, "大披风", &cloak_rows, &dir.join("sample_grand_cloak.png"));

        let mut maid_rows: Vec<_> =
            pets.iter().map(|(n, id)| (*n, *id, combo(&["maid-dress", "maid-apron"]))).collect();
        maid_rows.push(("仅连衣裙(猫)", "marmalade", single("maid-dress")));
        render_sample_sheet(
            &gpu,
            &font,
            &all,
            "女仆连衣裙+围裙",
            &maid_rows,
            &dir.join("sample_maid_dress_apron.png"),
        );

        // 统计样品的形状数和裁剪面积（scale=1.0，与 culling.rs 口径一致）
        let wdb = Wardrobe::builtin();
        let whole = 240.0 * 220.0;
        let sample_sets: [(&str, Outfit); 4] = [
            ("小熊头套", single("bear-hood")),
            ("大披风", single("grand-cloak")),
            ("女仆连衣裙", single("maid-dress")),
            ("女仆连衣裙+围裙", combo(&["maid-dress", "maid-apron"])),
        ];
        for (name, outfit) in &sample_sets {
            let mut max_prims = 0usize;
            let mut areas = Vec::new();
            for (_, pid) in &pets {
                let c = all.iter().find(|c| c.id == *pid).unwrap();
                let skin = gpu.load(c).unwrap();
                for act in Act::ALL {
                    let st = State::still(act, 0.6, -0.8, 1.6);
                    let mut p = cat_core::Puppet::new(c);
                    p.wear(outfit, wdb);
                    p.snap(&st);
                    let dr = p.draw(&st);
                    if let cat_core::Drawing::Rig(r) = &dr {
                        max_prims = max_prims.max(r.prims.len());
                    }
                    gpu.renderer().counts();
                    gpu.image(&dr, &skin, 1.0).unwrap();
                    areas.push(gpu.renderer().counts().shaded as f64 / whole);
                }
            }
            let mean = areas.iter().sum::<f64>() / areas.len() as f64;
            let most = areas.iter().cloned().fold(0.0, f64::max);
            println!("STATS {name}: max_prims={max_prims}, mean_area={mean:.3}, max_area={most:.3}");
        }
        return;
    }
    render_items_sheet(&gpu, &font, &all, "头饰单品 (13)", &HEAD_ITEMS, &dir.join("batch2_head_overview.png"));
    render_items_sheet(&gpu, &font, &all, "其余单品 (13)", &OTHER_ITEMS, &dir.join("batch2_other_items_overview.png"));
    render_sets_sheet(&gpu, &font, &all, &dir.join("batch2_sets_overview.png"));
    render_maid_and_poses(&gpu, &font, &all, &dir.join("batch2_maid_and_poses.png"));
    render_special_dogs(&gpu, &font, &all, &dir.join("batch2_dogs_fit.png"));

    let cat = all.iter().find(|c| c.id == "marmalade").unwrap();
    render_closeup_sheet(
        &gpu,
        &font,
        cat,
        "头套与头部放大",
        &[
            ("小熊头套", single("bear-hood")),
            ("兔子头套", single("bunny-hood")),
            ("鲨鱼头套", single("shark-hood")),
            ("小恐龙头套", single("dino-hood")),
            ("青蛙头套", single("frog-hood")),
            ("少女头巾", single("pearl-turban")),
            ("骑士头盔", single("knight-helm")),
            ("海盗眼罩", single("eyepatch")),
            ("毛绒耳包", single("earmuffs")),
        ],
        &dir.join("closeup_hoods.png"),
    );
    render_closeup_sheet(
        &gpu,
        &font,
        cat,
        "帽子放大检查",
        &[
            ("贝雷帽", single("beret")),
            ("巫师帽", single("wizard-hat")),
            ("海盗帽", single("pirate-hat")),
            ("火枪手帽", single("musketeer-hat")),
            ("行商软帽", single("merchant-cap")),
        ],
        &dir.join("closeup_hats.png"),
    );
    render_closeup_sheet(
        &gpu,
        &font,
        cat,
        "披风与上装放大",
        &[
            ("普通披风（对照）", single("cape")),
            ("大披风", single("grand-cloak")),
            ("巫师斗篷", single("wizard-cloak")),
            ("骑士板甲", single("knight-armor")),
            ("行商背心", single("merchant-vest")),
            ("火枪手罩衣", single("musketeer-tabard")),
            ("海盗外套", single("pirate-coat")),
        ],
        &dir.join("closeup_cloaks_body.png"),
    );
    let maid_set = builtin_sets().iter().find(|s| s.id == "maid").unwrap().outfit.clone();
    let wizard_set = builtin_sets().iter().find(|s| s.id == "wizard").unwrap().outfit.clone();
    render_closeup_sheet(
        &gpu,
        &font,
        cat,
        "女仆各部件放大",
        &[
            ("女仆发箍", single("maid-headband")),
            ("女仆领结", single("maid-collar")),
            ("女仆连衣裙", single("maid-dress")),
            ("连衣裙+围裙", combo(&["maid-dress", "maid-apron"])),
            ("女仆小皮鞋", single("maid-shoes")),
            ("女仆套装", maid_set.clone()),
        ],
        &dir.join("closeup_maid.png"),
    );

    let std4 = || {
        vec![
            ("正面", State::still(Act::Idle, 0.6, -PI / 2.0, 1.6)),
            ("斜侧面", State::still(Act::Idle, 0.6, -PI / 2.0 + 0.72, 1.6)),
            ("侧面", State::still(Act::Idle, 0.6, -0.06, 1.6)),
            ("背面", State::still(Act::Idle, 0.6, PI / 2.0, 1.6)),
        ]
    };
    let render_zoom_grid = |title: &str,
                            cols_title: [&str; 4],
                            rows: Vec<(String, Vec<(String, Outfit, State)>)>,
                            path: &Path| {
        let (tw, th, lw, hh, pad) = (440u32, 440u32, 220u32, 54u32, 10u32);
        let cols = 4u32;
        let w = pad + lw + cols * (tw + pad);
        let h = pad + hh + rows.len() as u32 * (th + pad);
        let mut zsheet = Pixmap::new(w, h).unwrap();
        zsheet.fill(color(BG));
        fill_rect(&mut zsheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (hh - pad) as f32, HEADER_BG);
        draw_text(
            &mut zsheet,
            &font,
            pad as f32 + (lw - pad) as f32 * 0.5,
            pad as f32 + (hh - pad) as f32 * 0.5,
            title,
            20.0,
            FG,
        );
        for (ci, col_name) in cols_title.iter().enumerate() {
            let x = pad + lw + ci as u32 * (tw + pad);
            draw_text(
                &mut zsheet,
                &font,
                x as f32 + tw as f32 * 0.5,
                pad as f32 + (hh - pad) as f32 * 0.5,
                col_name,
                18.0,
                FG,
            );
        }
        for (ri, (label, cells)) in rows.iter().enumerate() {
            let y = pad + hh + ri as u32 * (th + pad);
            fill_rect(&mut zsheet, pad as f32, y as f32, (lw - pad) as f32, th as f32, ROW_BG);
            draw_text(
                &mut zsheet,
                &font,
                pad as f32 + (lw - pad) as f32 * 0.5,
                y as f32 + th as f32 * 0.5,
                label,
                18.0,
                FG,
            );
            for (ci, (sub, outfit, st)) in cells.iter().enumerate() {
                let x = pad + lw + ci as u32 * (tw + pad);
                fill_rect(&mut zsheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
                let (img, problems) = gpu.dressed(cat, outfit, Wardrobe::builtin(), st, 3.0).unwrap();
                assert!(problems.is_empty(), "{label} {sub}: {problems:?}");
                let (iw, ih) = img.dimensions();
                let (mut l, mut r, mut u, mut b) = (iw, 0u32, ih, 0u32);
                for (px, py, p) in img.enumerate_pixels() {
                    if p[3] > 8 {
                        l = l.min(px);
                        r = r.max(px);
                        u = u.min(py);
                        b = b.max(py);
                    }
                }
                let cropped = image::imageops::crop_imm(&img, l, u, (r - l + 1).max(1), (b - u + 1).max(1)).to_image();
                let top_pad = if sub.is_empty() { 12.0 } else { 34.0 };
                if !sub.is_empty() {
                    draw_text(&mut zsheet, &font, x as f32 + tw as f32 * 0.5, y as f32 + 18.0, sub, 15.0, FG);
                }
                blit_fit(
                    &mut zsheet,
                    &cropped,
                    x as f32 + 12.0,
                    y as f32 + top_pad,
                    (tw - 24) as f32,
                    th as f32 - top_pad - 10.0,
                );
            }
        }
        zsheet.save_png(path).unwrap();
        println!("saved {} ({}x{})", path.display(), w, h);
    };

    // 1. 剩余瑕疵 3x 放大复核图
    let back_st = State::still(Act::Idle, 0.6, PI / 2.0, 1.6);
    let front_st = State::still(Act::Idle, 0.6, -PI / 2.0, 1.6);
    let side_st = State::still(Act::Idle, 0.6, -0.06, 1.6);
    let chase_st = State::still(Act::Run, 0.35, -0.65, 1.6);
    let mut roll1 = State::still(Act::Roll, 0.45, -0.5, 1.6);
    roll1.roll_angle = 1.2;
    let mut roll2 = State::still(Act::Roll, 0.45, -0.5, 1.6);
    roll2.roll_angle = 0.0;
    let remaining_rows: Vec<(String, Vec<(String, Outfit, State)>)> = vec![
        (
            "1. 头套背面 (上)".into(),
            vec![
                ("鲨鱼头套·背".into(), single("shark-hood"), back_st.clone()),
                ("兔子头套·背".into(), single("bunny-hood"), back_st.clone()),
                ("青蛙头套·背".into(), single("frog-hood"), back_st.clone()),
                ("骑士头盔·背".into(), single("knight-helm"), back_st.clone()),
            ],
        ),
        (
            "1&2. 头套/巫师帽背".into(),
            vec![
                ("小熊头套·背".into(), single("bear-hood"), back_st.clone()),
                ("恐龙头套·背".into(), single("dino-hood"), back_st.clone()),
                ("少女头巾·背".into(), single("pearl-turban"), back_st.clone()),
                ("巫师帽·背".into(), single("wizard-hat"), back_st.clone()),
            ],
        ),
        (
            "3. 披风白边 (3x)".into(),
            vec![
                ("大披风·正".into(), single("grand-cloak"), front_st.clone()),
                ("大披风·追球".into(), single("grand-cloak"), chase_st.clone()),
                ("巫师斗篷·正".into(), single("wizard-cloak"), front_st.clone()),
                ("大披风·侧".into(), single("grand-cloak"), side_st.clone()),
            ],
        ),
        (
            "3&5. 打滚与裙摆".into(),
            vec![
                ("女仆·打滚(1.2)".into(), maid_set.clone(), roll1.clone()),
                ("女仆·打滚(0.0)".into(), maid_set.clone(), roll2),
                ("女仆·追球".into(), maid_set.clone(), chase_st),
                ("巫师·打滚".into(), wizard_set, roll1),
            ],
        ),
    ];
    render_zoom_grid(
        "剩余瑕疵 3x 复核",
        ["格 1", "格 2", "格 3", "格 4"],
        remaining_rows,
        &dir.join("zoom_remaining_5_fixes.png"),
    );

    // 2. 围裙配全部 8 件「衣服」(Slot::Body) 的四角度 3x 放大图
    let wdb = Wardrobe::builtin();
    let apron_body_rows: Vec<(String, Vec<(String, Outfit, State)>)> = wdb
        .in_slot(Slot::Body)
        .map(|g| {
            let mut o = Outfit::default();
            o.wear_slot(Slot::Body, Some(Worn::new(&g.id)), wdb);
            o.wear_slot(Slot::Back, Some(Worn::new("maid-apron")), wdb);
            let cells = std4().into_iter().map(|(_, st)| (String::new(), o.clone(), st)).collect();
            (format!("围裙 + {}", g.name), cells)
        })
        .collect();
    render_zoom_grid(
        "围裙配全部衣服 (3x)",
        ["正面", "斜侧面", "侧面", "背面"],
        apron_body_rows,
        &dir.join("apron_all_bodies.png"),
    );

    // 3. 3x 专项复核图（去除围裙单穿，改为连衣裙+围裙）
    let mut sleep_views = std4();
    sleep_views[0] = ("睡觉·斜前", State::still(Act::Sleep, 1.2, -0.8, 1.6));
    sleep_views[1] = ("睡觉·侧面", State::still(Act::Sleep, 1.2, -0.06, 1.6));
    sleep_views[2] = ("睡觉·正面", State::still(Act::Sleep, 1.2, -PI / 2.0, 1.6));
    sleep_views[3] = ("睡觉·背面", State::still(Act::Sleep, 1.2, PI / 2.0, 1.6));
    let make_row = |label: &str, o: Outfit, views: Vec<(&str, State)>| -> (String, Vec<(String, Outfit, State)>) {
        (label.into(), views.into_iter().map(|(_, st)| (String::new(), o.clone(), st)).collect())
    };
    let zoom_rows = vec![
        make_row("连衣裙+围裙 (3x)", combo(&["maid-dress", "maid-apron"]), std4()),
        make_row("女仆套装 (3x)", maid_set.clone(), std4()),
        make_row("女仆睡觉 (3x)", maid_set, sleep_views),
        make_row("行商背心 (3x)", single("merchant-vest"), std4()),
        make_row("贝雷帽 (3x)", single("beret"), std4()),
        make_row("巫师帽 (3x)", single("wizard-hat"), std4()),
        make_row("海盗帽 (3x)", single("pirate-hat"), std4()),
        make_row("骑士头盔 (3x)", single("knight-helm"), std4()),
    ];
    render_zoom_grid(
        "3x 专项复核",
        ["正面 / 视角1", "斜侧面 / 视角2", "侧面 / 视角3", "背面 / 视角4"],
        zoom_rows,
        &dir.join("zoom_fixes_3x.png"),
    );

    // 4. 头套与骑士头盔：从侧面转到背面的中间角度 3x 放大图
    let side_to_back = |o: Outfit| -> Vec<(String, Outfit, State)> {
        [
            ("侧偏背 18°", 0.30f32),
            ("斜背 42°", 0.72),
            ("近背 66°", 1.15),
            ("正背 90°", PI / 2.0),
        ]
        .into_iter()
        .map(|(sub, h)| (sub.into(), o.clone(), State::still(Act::Idle, 0.6, h, 1.6)))
        .collect()
    };
    let hood_turn_rows = vec![
        ("鲨鱼头套 (侧→背)".into(), side_to_back(single("shark-hood"))),
        ("兔子头套 (侧→背)".into(), side_to_back(single("bunny-hood"))),
        ("青蛙头套 (侧→背)".into(), side_to_back(single("frog-hood"))),
        ("骑士头盔 (侧→背)".into(), side_to_back(single("knight-helm"))),
    ];
    render_zoom_grid(
        "头套侧转背中间角度 (3x)",
        ["侧偏背 18°", "斜背 42°", "近背 66°", "正背 90°"],
        hood_turn_rows,
        &dir.join("hoods_side_to_back_3x.png"),
    );
}
