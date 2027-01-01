//! 构建期生成官网体验区缩略图图集（动物、服装、套装），复用同一个 `cat-render` 引擎离屏渲染，
//! 让访客浏览器完全不需要在运行时逐张渲染、回读或转 PNG。
//!
//! 用法：`cargo run --release --locked -p cat-render --bin web_thumbs -- <out_dir> [cell_px]`

use cat_core::{Act, Character, Outfit, Puppet, Slot, State, Wardrobe, Worn, CANVAS, ORIGIN};
use cat_render::{Offscreen, View};
use image::{imageops, RgbaImage};
use std::env;
use std::fs;
use std::path::PathBuf;

struct ThumbItem {
    key: String,
    character: Character,
    outfit: Outfit,
    heading: f32,
    zoom: f32,
    center_y_bias: f32,
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn collect_items() -> Vec<ThumbItem> {
    let characters = cat_core::builtins();
    let wardrobe = Wardrobe::builtin();
    let sets = cat_core::builtin_sets();

    let mannequin_garment = characters
        .iter()
        .find(|c| c.id == "siamese")
        .or_else(|| characters.iter().find(|c| c.id == "marmalade"))
        .unwrap_or(&characters[0])
        .clone();
    let mannequin_set = characters
        .iter()
        .find(|c| c.id == "marmalade")
        .unwrap_or(&characters[0])
        .clone();

    let mut items = Vec::with_capacity(characters.len() + wardrobe.items().len() + sets.len());

    // 1. 全部内置动物
    for c in &characters {
        items.push(ThumbItem {
            key: format!("character:{}:", c.id),
            character: c.clone(),
            outfit: c.outfit.clone(),
            heading: -1.12,
            zoom: 0.92,
            center_y_bias: 0.0,
        });
    }

    // 2. 全部内置服装（按部位构图，与原有网页体验区取景一致）
    for g in wardrobe.items() {
        let mut outfit = Outfit::default();
        outfit.wear_slot(g.slot, Some(Worn::new(&g.id)), wardrobe);
        let (heading, zoom, bias) = match g.slot {
            Slot::Head => (-1.18, 1.32, -26.0),
            Slot::Eyes => (-1.28, 1.48, -28.0),
            Slot::Ears => (-1.12, 1.38, -26.0),
            Slot::Neck => (-1.16, 1.25, -14.0),
            Slot::Body => (-0.98, 1.08, -4.0),
            Slot::Back => (-0.72, 1.02, -4.0),
            Slot::Feet => (-0.95, 1.26, 22.0),
        };
        items.push(ThumbItem {
            key: format!("garment:{}:{}", g.id, g.slot.key()),
            character: mannequin_garment.clone(),
            outfit,
            heading,
            zoom,
            center_y_bias: bias,
        });
    }

    // 3. 全部内置套装
    for s in sets {
        items.push(ThumbItem {
            key: format!("set:{}:", s.id),
            character: mannequin_set.clone(),
            outfit: s.outfit.clone(),
            heading: -1.06,
            zoom: 0.96,
            center_y_bias: -2.0,
        });
    }

    items
}

fn main() {
    let mut args = env::args().skip(1);
    let out_dir = PathBuf::from(args.next().unwrap_or_else(|| {
        eprintln!("Usage: web_thumbs <out_dir> [cell_px]");
        std::process::exit(2);
    }));
    let cell: u32 = args
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(96)
        .clamp(48, 192);

    fs::create_dir_all(&out_dir).expect("failed to create thumbnail output dir");

    let offscreen = Offscreen::new()
        .or_else(|_| Offscreen::software())
        .expect("failed to initialize cat-render Offscreen");
    let wardrobe = Wardrobe::builtin();
    let items = collect_items();

    let count = items.len() as u32;
    let cols = (count as f32).sqrt().ceil() as u32;
    let rows = count.div_ceil(cols);
    let atlas_w = cols * cell;
    let atlas_h = rows * cell;
    let mut atlas = RgbaImage::new(atlas_w, atlas_h);

    let mut entries = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;

        let mut state = State::default();
        state.heading = item.heading;
        state.play(Act::Idle, false);
        let mut puppet = Puppet::new(&item.character);
        puppet.wear(&item.outfit, wardrobe);
        puppet.snap(&state);
        let skin = offscreen.load(&item.character).expect("failed to load skin");

        let base_scale = (cell as f32 / CANVAS.0) * 1.32 * item.zoom * item.character.anchor.scale;
        let cx_px = cell as f32 * 0.50;
        let feet_px_y_up = cell as f32 * 0.24 + item.center_y_bias * (cell as f32 / 128.0);
        let view = View {
            scale: base_scale,
            origin: [ORIGIN.0 - cx_px / base_scale, ORIGIN.1 - feet_px_y_up / base_scale],
            height: cell,
        };
        let img = offscreen
            .render_view(&puppet.draw(&state), &skin, cell, cell, view)
            .unwrap_or_else(|e| panic!("failed to render thumbnail {}: {e}", item.key));

        imageops::replace(&mut atlas, &img, i64::from(col * cell), i64::from(row * cell));
        entries.push((item.key.clone(), col, row));
    }

    let png_path = out_dir.join("atlas.png");
    atlas.save(&png_path).expect("failed to write atlas.png");

    let mut json = String::new();
    json.push_str(&format!(
        "{{\"cell\":{cell},\"cols\":{cols},\"rows\":{rows},\"width\":{atlas_w},\"height\":{atlas_h},\"file\":\"atlas.png\",\"entries\":{{"
    ));
    for (i, (key, col, row)) in entries.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str(&format!("\"{}\":[{col},{row}]", json_escape(key)));
    }
    json.push_str("}}\n");
    fs::write(out_dir.join("manifest.json"), json).expect("failed to write manifest.json");

    eprintln!(
        "Generated {} thumbnails ({cols}x{rows} @ {cell}px -> {atlas_w}x{atlas_h}) using {}",
        entries.len(),
        offscreen.adapter
    );
}
