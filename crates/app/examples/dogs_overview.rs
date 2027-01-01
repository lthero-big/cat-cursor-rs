//! 输出狗品种中文标注总览图（默认 72% 与紧裁放大版各一份）及全套服装贴合检查图。
//!
//! 用法：`cargo run -p cat-cursor --example dogs_overview -- [输出目录]`

use cat_core::{builtins, math::PI, Act, Character, Outfit, Slot, State, Wardrobe, Worn};
use cat_effects::{FontData, FontSet};
use cat_render::Offscreen;
use std::path::PathBuf;
use tiny_skia::{
    Color, FillRule, FilterQuality, IntSize, Paint, Pixmap, PixmapPaint, Rect, Transform,
};

const DOGS: [(&str, &str); 9] = [
    ("puppy", "小狗（现有）"),
    ("shiba", "柴犬"),
    ("corgi", "柯基"),
    ("golden", "金毛"),
    ("husky", "哈士奇"),
    ("border-collie", "边牧"),
    ("samoyed", "萨摩耶"),
    ("frenchie", "法斗"),
    ("poodle", "泰迪"),
];

const BG: u32 = 0xeee9e0;
const TILE_BG: u32 = 0xf7f4ee;
const HEADER_BG: u32 = 0xdad3c8;
const ROW_BG: u32 = 0xe4ded4;
const FG: u32 = 0x2c2622;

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
    dst.fill_path(
        &tp.path,
        &p,
        FillRule::Winding,
        Transform::from_row(1., 0., 0., -1., cx, cy),
        None,
    );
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

fn blit_fit(dst: &mut Pixmap, img: &image::RgbaImage, x: f32, y: f32, tw: f32, th: f32, fit_fill: bool) {
    let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
    if fit_fill {
        let Some((l, t, r, b)) = opaque_bounds(img) else { return };
        let cropped = image::imageops::crop_imm(img, l, t, r - l + 1, b - t + 1).to_image();
        let pm = to_pixmap(cropped);
        let (pw, ph) = (pm.width() as f32, pm.height() as f32);
        let margin = 12.0;
        let s = ((tw - 2. * margin) / pw).min((th - 2. * margin) / ph).min(1.0);
        let tr = Transform::from_row(s, 0., 0., s, x + (tw - pw * s) * 0.5, y + (th - ph * s) * 0.5);
        dst.draw_pixmap(0, 0, pm.as_ref(), &paint, tr, None);
    } else {
        // 默认大小 1:1 像素居中，不二次缩放
        let pm = to_pixmap(img.clone());
        let (pw, ph) = (pm.width() as f32, pm.height() as f32);
        let ox = (x + (tw - pw) * 0.5).round();
        let oy = (y + (th - ph) * 0.5).round();
        dst.draw_pixmap(0, 0, pm.as_ref(), &paint, Transform::from_translate(ox, oy), None);
    }
}

fn render_overview(gpu: &Offscreen, font: &FontSet, all: &[Character], enlarged: bool, out: &PathBuf) {
    let views: [(&str, State); 4] = [
        ("正面", State::still(Act::Idle, 0.6, -PI / 2.0, 1.6)),
        ("侧面", State::still(Act::Idle, 0.6, 0.0, 1.6)),
        ("背面", State::still(Act::Idle, 0.6, PI / 2.0, 1.6)),
        ("坐姿", State::still(Act::Sit, 0.8, -0.95, 1.6)),
    ];
    let (render_scale, tw, th, label_w, header_h, pad, font_size) = if enlarged {
        (3.0f32, 260u32, 260u32, 168u32, 54u32, 8u32, 24.0f32)
    } else {
        (0.72f32, 148u32, 132u32, 132u32, 42u32, 6u32, 17.0f32)
    };
    let w = pad + label_w + views.len() as u32 * (tw + pad);
    let h = pad + header_h + DOGS.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));

    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    let title = if enlarged { "放大总览" } else { "默认大小 72" };
    draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, title, font_size * 0.88, FG);
    for (ci, (name, _)) in views.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        draw_text(&mut sheet, font, x as f32 + tw as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, name, font_size, FG);
    }

    for (ri, (id, label)) in DOGS.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *id).unwrap_or_else(|| panic!("missing {id}"));
        let skin = gpu.load(c).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, y as f32 + th as f32 * 0.5, label, font_size, FG);
        for (ci, (_, state)) in views.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
            let tile = gpu.still(c, &skin, state, render_scale).unwrap();
            blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32, enlarged);
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn make_outfit(items: &[(Slot, &str)]) -> Outfit {
    let mut o = Outfit::default();
    for &(slot, id) in items {
        o.set(slot, Some(Worn::new(id)));
    }
    o
}

fn render_outfits(gpu: &Offscreen, font: &FontSet, all: &[Character], out: &PathBuf) {
    let outfits: [(&str, Outfit, State); 4] = [
        (
            "鸭舌帽·墨镜·头戴耳机·毛衣·运动鞋",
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
            "礼帽·圆框镜·入耳耳机·背带裤·雨靴",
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
            "毛线帽·围巾·条纹衫·披风·短靴",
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
            "圣诞帽·爱心镜·项圈·背包·背面",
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
    let (render_scale, tw, th, label_w, header_h, pad) = (2.6f32, 260u32, 240u32, 136u32, 52u32, 8u32);
    let rows = &DOGS[1..];
    let w = pad + label_w + outfits.len() as u32 * (tw + pad);
    let h = pad + header_h + rows.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));

    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, "全套服装检查", 18.0, FG);
    for (ci, (title, _, _)) in outfits.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        draw_text(&mut sheet, font, x as f32 + tw as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, title, 13.5, FG);
    }

    for (ri, (id, label)) in rows.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *id).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, y as f32 + th as f32 * 0.5, label, 22.0, FG);
        for (ci, (_, outfit, state)) in outfits.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
            let (tile, _) = gpu.dressed(c, outfit, Wardrobe::builtin(), state, render_scale).unwrap();
            blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32, true);
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn render_golden_check(gpu: &Offscreen, font: &FontSet, all: &[Character], out: &PathBuf) {
    let golden = all.iter().find(|c| c.id == "golden").unwrap();
    let skin = gpu.load(golden).unwrap();
    let full_outfit = make_outfit(&[
        (Slot::Head, "top-hat"),
        (Slot::Eyes, "round-glasses"),
        (Slot::Ears, "earbuds"),
        (Slot::Neck, "scarf"),
        (Slot::Body, "overalls"),
        (Slot::Back, "backpack"),
        (Slot::Feet, "rain-boots"),
    ]);
    let cells: [(&str, State, Option<&Outfit>); 6] = [
        ("正面", State::still(Act::Idle, 0.6, -PI / 2.0, 1.6), None),
        ("侧面", State::still(Act::Idle, 0.6, 0.0, 1.6), None),
        ("背面", State::still(Act::Idle, 0.6, PI / 2.0, 1.6), None),
        ("坐姿", State::still(Act::Sit, 0.8, -0.95, 1.6), None),
        ("跑动", State::still(Act::Run, 0.35, 0.0, 1.6), None),
        ("穿满服装", State::still(Act::Walk, 0.3, -2.35, 1.6), Some(&full_outfit)),
    ];
    let (cols, rows, tw, th, label_h, pad, render_scale) = (3u32, 2u32, 340u32, 320u32, 42u32, 10u32, 3.2f32);
    let w = pad + cols * (tw + pad);
    let h = pad + rows * (label_h + th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));
    for (idx, (title, state, outfit)) in cells.iter().enumerate() {
        let col = idx as u32 % cols;
        let row = idx as u32 / cols;
        let x = pad + col * (tw + pad);
        let y = pad + row * (label_h + th + pad);
        fill_rect(&mut sheet, x as f32, y as f32, tw as f32, (label_h - 4) as f32, HEADER_BG);
        draw_text(&mut sheet, font, x as f32 + tw as f32 * 0.5, y as f32 + (label_h - 4) as f32 * 0.5, &format!("金毛 · {title}"), 22.0, FG);
        fill_rect(&mut sheet, x as f32, (y + label_h) as f32, tw as f32, th as f32, TILE_BG);
        let tile = match outfit {
            Some(o) => gpu.dressed(golden, o, Wardrobe::builtin(), state, render_scale).unwrap().0,
            None => gpu.still(golden, &skin, state, render_scale).unwrap(),
        };
        blit_fit(&mut sheet, &tile, x as f32, (y + label_h) as f32, tw as f32, th as f32, true);
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn render_eyewear_check(gpu: &Offscreen, font: &FontSet, all: &[Character], out: &PathBuf) {
    let cols: [(&str, Outfit, State); 4] = [
        (
            "圆框眼镜·入耳耳机（侧面）",
            make_outfit(&[(Slot::Eyes, "round-glasses"), (Slot::Ears, "earbuds")]),
            State::still(Act::Walk, 0.3, -2.35, 1.6),
        ),
        (
            "墨镜·头戴耳机（侧前）",
            make_outfit(&[(Slot::Eyes, "sunglasses"), (Slot::Ears, "headphones")]),
            State::still(Act::Idle, 0.6, -0.85, 1.6),
        ),
        (
            "爱心眼镜·入耳耳机（侧前）",
            make_outfit(&[(Slot::Eyes, "heart-glasses"), (Slot::Ears, "earbuds")]),
            State::still(Act::Idle, 0.6, -2.25, 1.6),
        ),
        (
            "圆框眼镜·头戴耳机（正面）",
            make_outfit(&[(Slot::Eyes, "round-glasses"), (Slot::Ears, "headphones")]),
            State::still(Act::Idle, 0.6, -PI / 2.0, 1.6),
        ),
    ];
    let rows = [("shiba", "柴犬（对照）"), ("samoyed", "萨摩耶"), ("frenchie", "法斗"), ("poodle", "泰迪")];
    let (render_scale, tw, th, label_w, header_h, pad) = (3.0f32, 280u32, 260u32, 152u32, 52u32, 8u32);
    let w = pad + label_w + cols.len() as u32 * (tw + pad);
    let h = pad + header_h + rows.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));
    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, "眼镜与耳机检查", 18.0, FG);
    for (ci, (title, _, _)) in cols.iter().enumerate() {
        let x = pad + label_w + ci as u32 * (tw + pad);
        draw_text(&mut sheet, font, x as f32 + tw as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, title, 16.0, FG);
    }
    for (ri, (id, label)) in rows.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *id).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, y as f32 + th as f32 * 0.5, label, 20.0, FG);
        for (ci, (_, outfit, state)) in cols.iter().enumerate() {
            let x = pad + label_w + ci as u32 * (tw + pad);
            fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
            let (tile, _) = gpu.dressed(c, outfit, Wardrobe::builtin(), state, render_scale).unwrap();
            blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32, true);
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn render_glasses_angles(gpu: &Offscreen, font: &FontSet, all: &[Character], out: &PathBuf) {
    let dogs = [("shiba", "柴犬（对照）"), ("samoyed", "萨摩耶"), ("frenchie", "法斗"), ("corgi", "柯基")];
    let glasses = [("round-glasses", "圆框"), ("sunglasses", "墨镜"), ("heart-glasses", "爱心")];
    let views: [(&str, State); 3] = [
        ("正面", State::still(Act::Idle, 0.6, -PI / 2.0, 1.6)),
        ("侧面", State::still(Act::Idle, 0.6, 0.0, 1.6)),
        ("背面", State::still(Act::Idle, 0.6, PI / 2.0, 1.6)),
    ];
    let cols = glasses.len() * views.len();
    let (render_scale, tw, th, label_w, header_h, pad) = (2.8f32, 180u32, 180u32, 132u32, 48u32, 6u32);
    let w = pad + label_w + cols as u32 * (tw + pad);
    let h = pad + header_h + dogs.len() as u32 * (th + pad);
    let mut sheet = Pixmap::new(w, h).unwrap();
    sheet.fill(color(BG));
    fill_rect(&mut sheet, pad as f32, pad as f32, (w - 2 * pad) as f32, (header_h - pad) as f32, HEADER_BG);
    draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, "纯戴眼镜检查", 16.0, FG);
    for (gi, (_, gname)) in glasses.iter().enumerate() {
        for (vi, (vname, _)) in views.iter().enumerate() {
            let ci = gi * views.len() + vi;
            let x = pad + label_w + ci as u32 * (tw + pad);
            draw_text(&mut sheet, font, x as f32 + tw as f32 * 0.5, pad as f32 + (header_h - pad) as f32 * 0.5, &format!("{gname}·{vname}"), 15.0, FG);
        }
    }
    for (ri, (id, label)) in dogs.iter().enumerate() {
        let c = all.iter().find(|c| c.id == *id).unwrap();
        let y = pad + header_h + ri as u32 * (th + pad);
        fill_rect(&mut sheet, pad as f32, y as f32, (label_w - pad) as f32, th as f32, ROW_BG);
        draw_text(&mut sheet, font, pad as f32 + (label_w - pad) as f32 * 0.5, y as f32 + th as f32 * 0.5, label, 18.0, FG);
        for (gi, (gid, _)) in glasses.iter().enumerate() {
            let outfit = make_outfit(&[(Slot::Eyes, gid)]);
            for (vi, (_, state)) in views.iter().enumerate() {
                let ci = gi * views.len() + vi;
                let x = pad + label_w + ci as u32 * (tw + pad);
                fill_rect(&mut sheet, x as f32, y as f32, tw as f32, th as f32, TILE_BG);
                let (tile, _) = gpu.dressed(c, &outfit, Wardrobe::builtin(), state, render_scale).unwrap();
                blit_fit(&mut sheet, &tile, x as f32, y as f32, tw as f32, th as f32, true);
            }
        }
    }
    sheet.save_png(out).unwrap();
    println!("saved {} ({}x{})", out.display(), sheet.width(), sheet.height());
}

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "dogs-preview".into()));
    std::fs::create_dir_all(&dir).unwrap();
    let gpu = Offscreen::new().unwrap();
    let font = load_font();
    let all = builtins();
    render_overview(&gpu, &font, &all, false, &dir.join("dogs_overview_default.png"));
    render_overview(&gpu, &font, &all, true, &dir.join("dogs_overview_enlarged.png"));
    render_outfits(&gpu, &font, &all, &dir.join("dogs_outfits_check.png"));
    render_golden_check(&gpu, &font, &all, &dir.join("golden_tail_check.png"));
    render_eyewear_check(&gpu, &font, &all, &dir.join("eyewear_check.png"));
    render_glasses_angles(&gpu, &font, &all, &dir.join("glasses_back_check.png"));
}
