//! 输出两张换装总览图：每件服装的单独效果，以及不同角色的混搭。
//!
//! 用法：`cargo run -p cat-render --bin outfits -- [单件.png] [混搭.png] [服装目录]`

use cat_core::{builtins, Act, Character, Outfit, Slot, State, Wardrobe, Worn};
use cat_render::Offscreen;
use image::{imageops, Rgba, RgbaImage};
use std::path::Path;

const SCALE: f32 = 1.4;
const PAPER: Rgba<u8> = Rgba([226, 232, 238, 255]);

fn grid(rows: &[Vec<RgbaImage>]) -> RgbaImage {
    let (w, h) = rows[0][0].dimensions();
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let mut sheet = RgbaImage::from_pixel(w * columns, h * rows.len() as u32, PAPER);
    for (y, row) in rows.iter().enumerate() {
        for (x, tile) in row.iter().enumerate() {
            imageops::overlay(&mut sheet, tile, x as i64 * w as i64, y as i64 * h as i64);
        }
    }
    sheet
}

fn save(i: RgbaImage, path: &str) -> Result<(), String> {
    i.save(path).map_err(|e| format!("写不了 {path}（{e}）"))?;
    println!("已写入 {path}，{} × {}", i.width(), i.height());
    Ok(())
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let single = args.next().unwrap_or_else(|| "outfits.png".into());
    let mixed = args.next().unwrap_or_else(|| "outfits-mix.png".into());
    let mut wardrobe = Wardrobe::builtin().clone();
    if let Some(dir) = args.next() {
        for e in wardrobe.load_dir(Path::new(&dir)).map_err(|e| format!("读不了目录 {dir}（{e}）"))? {
            eprintln!("跳过：{e}");
        }
    }
    let gpu = Offscreen::new()?;
    let all = builtins();
    let find = |id: &str| all.iter().find(|c| c.id == id).ok_or(format!("没有角色 {id}"));
    let draw = |c: &Character, o: &Outfit, s: State| {
        let (image, problems) = gpu.dressed(c, o, &wardrobe, &s, SCALE)?;
        problems.iter().for_each(|p| eprintln!("{p}"));
        // 裁掉四周的空白
        let [x, y, w, h] = [20.0, 10.0, 200.0, 210.0].map(|v: f32| (v * SCALE) as u32);
        Ok::<_, String>(imageops::crop_imm(&image, x, y, w, h).to_image())
    };

    let cat = find("marmalade")?;
    let mut rows = Vec::new();
    println!("{single}：每件依次为正面、侧面、背面");
    for slot in Slot::ALL {
        let items: Vec<_> = wardrobe.in_slot(slot).collect();
        for part in items.chunks(4) {
            let mut row = Vec::new();
            for g in part {
                let mut o = Outfit::default();
                o.set(slot, Some(Worn::new(&g.id)));
                for heading in [-1.9, -0.2, 2.3] {
                    row.push(draw(cat, &o, State::still(Act::Idle, 0.6, heading, 1.6))?);
                }
            }
            println!("第 {} 行：{}", rows.len() + 1, part.iter().map(|g| &*g.name).collect::<Vec<_>>().join("、"));
            rows.push(row);
        }
    }
    save(grid(&rows), &single)?;

    // 每个角色穿满六件，各部位轮流换款式
    println!("{mixed}：每行依次为待机、走、跑、坐、睡觉、拎起、伸懒腰、晕倒、打滚");
    let mut rows = Vec::new();
    for (i, id) in ["marmalade", "fox", "bunny", "bear", "puppy", "hamster"].into_iter().enumerate() {
        let c = find(id)?;
        // 颜色取自随机搭配，款式固定，这样每件都会出现
        let random = Outfit::random(&wardrobe, i as u64);
        let mut o = Outfit::default();
        for slot in Slot::ALL {
            let items: Vec<_> = wardrobe.in_slot(slot).collect();
            if let Some(g) = items.get(i % items.len().max(1)) {
                let colors = random.get(slot).filter(|_| i % 2 == 1).map_or(Vec::new(), |w| w.colors.clone());
                o.set(slot, Some(Worn { item: g.id.clone(), colors }));
            }
        }
        let mut row = Vec::new();
        for (act, t, heading) in [
            (Act::Idle, 0.6, -1.3),
            (Act::Walk, 0.3, -2.3),
            (Act::Run, 0.1, -0.4),
            (Act::Sit, 0.8, -1.9),
            (Act::Sleep, 1.5, -2.3),
            (Act::Drag, 0.2, -0.7),
            (Act::Stretch, 0.6, 2.5),
            (Act::Fall, 1.4, -2.3),
            (Act::Roll, 1.05, -2.3),
        ] {
            row.push(draw(c, &o, State::still(act, t, heading, 1.6))?);
        }
        rows.push(row);
    }
    save(grid(&rows), &mixed)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("失败：{e}");
        std::process::exit(1);
    }
}
