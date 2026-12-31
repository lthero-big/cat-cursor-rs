//! 输出“全部角色 × 全部动作”的总览图，透明背景。每行一个角色，每列一种动作。
//!
//! 用法：`cargo run -p cat-render --bin sheet -- [输出.png] [角色目录]`

use cat_core::{builtins, load_dir, Act, State};
use cat_render::Offscreen;
use image::{imageops, RgbaImage};
use std::path::Path;

/// 每种动作最有代表性的一刻，秒。
fn moment(act: Act) -> f32 {
    match act {
        Act::Idle => 0.6,
        Act::Walk => 0.3,
        Act::Run => 0.1,
        Act::Sit => 0.8,
        Act::Loading => 0.9,
        Act::Sleep => 1.5,
        Act::Wake => 0.3,
        Act::LeftPaw => 0.13,
        Act::RightPaw => 0.04,
        Act::BothPaws => 0.12,
        Act::Drag => 0.2,
        Act::Fall => 1.4,
        Act::Purr => 0.35,
        Act::Stretch => 0.6,
        Act::Meow => 0.4,
        Act::Roll => 1.05,
        Act::Play => 0.35,
        Act::Lift => 0.4,
        Act::Eat => 0.5,
        Act::Type => 0.35,
        Act::Pounce => 0.4,
        Act::Swat => 0.2,
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().unwrap_or_else(|| "sheet.png".into());
    let characters = match args.next() {
        None => builtins(),
        Some(dir) => {
            let (good, bad) = load_dir(Path::new(&dir)).map_err(|e| format!("读不了目录 {dir}（{e}）"))?;
            for e in bad {
                eprintln!("跳过：{e}");
            }
            good
        }
    };
    if characters.is_empty() {
        return Err("没有可用的角色".into());
    }
    let gpu = Offscreen::new()?;
    println!("渲染：{}", gpu.adapter);
    println!("列：{}", Act::ALL.map(|a| format!("{a:?}")).join(" "));
    let mut sheet = RgbaImage::new(0, 0);
    for (row, c) in characters.iter().enumerate() {
        println!("第 {} 行：{}（{}）", row + 1, c.name, c.id);
        let skin = gpu.load(c).map_err(|e| format!("{}：{e}", c.id))?;
        for (col, act) in Act::ALL.into_iter().enumerate() {
            let gait = if act == Act::Run { 2.6 } else { 1.6 };
            let tile = gpu.still(c, &skin, &State::still(act, moment(act), -2.3, gait), 1.0)?;
            let (w, h) = tile.dimensions();
            if sheet.width() == 0 {
                sheet = RgbaImage::new(w * Act::ALL.len() as u32, h * characters.len() as u32);
            }
            imageops::replace(&mut sheet, &tile, (col as u32 * w) as i64, (row as u32 * h) as i64);
        }
    }
    sheet.save(&out).map_err(|e| format!("写不了 {out}（{e}）"))?;
    println!("已写入 {out}，{} × {}", sheet.width(), sheet.height());
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("失败：{e}");
        std::process::exit(1);
    }
}
