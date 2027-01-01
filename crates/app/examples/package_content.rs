//! 与 render/tests/culling.rs 使用相同的状态、骨头和面积上限，在 CPU 上检查。
use cat_core::{Act, Drawing, Look, Outfit, Puppet, Slot, State, Worn};
use cat_update::{
    content::{decode, pack, BUILTIN},
    Version,
};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let version: Version = args[2].parse()?;
    let _: Version = args[3].parse()?;
    if version <= BUILTIN {
        return Err("内容版本应高于内置版本".into());
    }
    let bytes = pack(Path::new(&args[1]))?;
    let catalog = decode(&bytes, version, BUILTIN)?;
    let mut heavy = Outfit::default();
    for slot in Slot::ALL {
        let g = catalog.wardrobe.in_slot(slot).max_by_key(|g| g.shapes.iter().map(|s| s.cost()).sum::<usize>());
        heavy.set(slot, g.map(|g| Worn::new(&g.id)));
    }
    heavy.sanitize(&catalog.wardrobe);
    let view = cat_render::View { scale: 1., origin: [0.; 2], height: 220 };
    let size = wgpu::Extent3d { width: 240, height: 220, depth_or_array_layers: 1 };
    let mut areas = Vec::new();
    for c in &catalog.characters {
        if matches!(c.look, Look::Picture(_)) {
            continue;
        }
        let states =
            Act::ALL.into_iter().map(|a| State::still(a, 0.6, -0.8, 1.6)).chain(catalog.moves.items().iter().flat_map(
                |m| [0.25f32, 0.55, 0.8].into_iter().map(|u| State::still_idle_move(m.clone(), m.duration() * u, -0.8)),
            ));
        for state in states {
            for (outfit, limit) in [(&Outfit::default(), 44), (&heavy, 128)] {
                let mut p = Puppet::new(c);
                p.wear(outfit, &catalog.wardrobe);
                p.snap(&state);
                let Drawing::Rig(r) = p.draw(&state) else { unreachable!() };
                let [_, _, w, h] = cat_render::bounds(&r, view, size);
                let area = f64::from(w * h) / (240. * 220.);
                if r.prims.len() > limit || area > 0.52 {
                    return Err(format!("{} 超预算，骨头 {}，面积 {area}", c.id, r.prims.len()).into());
                }
                areas.push(area);
            }
        }
    }
    // 校验所有使用扩展形状（hood/coat/drape）或 requires 的服装在四足与两足样本上均可正常穿戴且不超单帧预算
    let samples = [
        catalog.characters.iter().find(|c| matches!(c.look, Look::Quadruped(_))),
        catalog.characters.iter().find(|c| matches!(c.look, Look::Biped(_))),
    ];
    let state = State::still(Act::Idle, 0.6, -0.8, 1.6);
    for sample in samples.into_iter().flatten() {
        for g in catalog.wardrobe.items().iter().filter(|g| g.uses_extras() || g.requires.is_some()) {
            let mut o = Outfit::default();
            if let Some(req) = &g.requires {
                if req.default.is_none() {
                    if let Some(dep) = catalog.wardrobe.in_slot(req.slot).next() {
                        o.set(req.slot, Some(Worn::new(&dep.id)));
                    }
                }
            }
            o.wear_slot(g.slot, Some(Worn::new(&g.id)), &catalog.wardrobe);
            let mut p = Puppet::new(sample);
            let problems = p.wear(&o, &catalog.wardrobe);
            if !problems.is_empty() {
                return Err(format!("角色 {} 服装 {} 穿戴失败：{problems:?}", sample.id, g.id).into());
            }
            p.snap(&state);
            let Drawing::Rig(r) = p.draw(&state) else { unreachable!() };
            let [_, _, w, h] = cat_render::bounds(&r, view, size);
            let area = f64::from(w * h) / (240. * 220.);
            if r.prims.len() > 128 || area > 0.52 {
                return Err(
                    format!("角色 {} 服装 {} 超预算，骨头 {}，面积 {area}", sample.id, g.id, r.prims.len()).into()
                );
            }
        }
    }
    if areas.iter().sum::<f64>() > 0.38 * areas.len() as f64 {
        return Err("平均计算面积超过 38%".into());
    }
    if let Some(output) = args.get(5) {
        use cat_update::content::{Item, ICON_LEN, SIDE};
        let mut inventory = Vec::new();
        let base = cat_core::builtins();
        for c in &catalog.characters {
            if !base.iter().any(|b| b.id == c.id) {
                inventory.push(Item { kind: "animal".into(), id: c.id.clone(), icon: String::new() });
            }
        }
        for g in catalog.wardrobe.items() {
            if cat_core::Wardrobe::builtin().get(&g.id).is_none() {
                inventory.push(Item { kind: "outfit".into(), id: g.id.clone(), icon: String::new() });
            }
        }
        for mv in catalog.moves.items() {
            if cat_core::MoveLibrary::builtin().get(mv.id()).is_none() {
                inventory.push(Item { kind: "move".into(), id: mv.id().into(), icon: String::new() });
            }
        }
        let count = ((15800usize.saturating_sub(serde_json::to_vec(&inventory)?.len())) / (ICON_LEN + 12)).min(4);
        if count == 0 && !inventory.is_empty() {
            return Err("清单过大".into());
        }
        let gpu = cat_render::Offscreen::new()?;
        // 从目录末尾选图，优先保留最近追加的条目。
        for item in inventory.iter_mut().rev().take(count) {
            let mut outfit = Outfit::default();
            let mut pose = None;
            let c = if item.kind == "move" {
                let mv = catalog.moves.get(&item.id).unwrap();
                pose = Some(State::still_idle_move(mv.clone(), mv.preview_at(), -0.8));
                catalog.selected("marmalade")
            } else if item.kind == "animal" {
                catalog.selected(&item.id)
            } else {
                let g = catalog.wardrobe.get(&item.id).unwrap();
                outfit.wear_slot(g.slot, Some(Worn::new(&g.id)), &catalog.wardrobe);
                catalog.selected("marmalade")
            };
            let img = gpu.dressed(c, &outfit, &catalog.wardrobe, pose.as_ref().unwrap_or(&state), 1.)?.0;
            let mut bounds = [img.width(), img.height(), 0, 0];
            for (x, y, p) in img.enumerate_pixels() {
                if p[3] > 32 {
                    bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x + 1), bounds[3].max(y + 1)];
                }
            }
            let [x, y, r, b] = bounds;
            if r <= x || b <= y {
                return Err("预览图为空".into());
            }
            let crop = image::imageops::crop_imm(&img, x, y, r - x, b - y).to_image();
            let thumb = image::DynamicImage::ImageRgba8(crop).thumbnail(SIDE, SIDE).into_rgba8();
            let mut tile = image::RgbaImage::new(SIDE, SIDE);
            image::imageops::replace(
                &mut tile,
                &thumb,
                ((SIDE - thumb.width()) / 2).into(),
                ((SIDE - thumb.height()) / 2).into(),
            );
            item.icon = encode_icon(&tile);
        }
        std::fs::write(output, serde_json::to_vec(&inventory)?)?;
    }
    std::fs::write(&args[4], bytes)?;
    Ok(())
}

// 固定 16 色调色板，透明背景为第 0 色。用最远点初始化，再迭代求每组的平均色。
fn encode_icon(tile: &image::RgbaImage) -> String {
    use std::fmt::Write;
    let distance =
        |a: &[u8; 4], b: &[u8; 4]| a.iter().zip(b).map(|(&x, &y)| (i32::from(x) - i32::from(y)).pow(2)).sum::<i32>();
    let mut palette = [[0u8; 4]; 16];
    for i in 1..16 {
        palette[i] =
            tile.pixels().max_by_key(|p| palette[..i].iter().map(|c| distance(&p.0, c)).min().unwrap()).unwrap().0;
    }
    let nearest = |p: &[u8; 4], colors: &[[u8; 4]; 16]| (0..16).min_by_key(|&i| distance(p, &colors[i])).unwrap();
    for _ in 0..6 {
        let mut sums = [[0u32; 4]; 16];
        let mut counts = [0u32; 16];
        for p in tile.pixels() {
            let i = nearest(&p.0, &palette);
            counts[i] += 1;
            for (sum, &v) in sums[i].iter_mut().zip(&p.0) {
                *sum += u32::from(v);
            }
        }
        for i in 1..16 {
            if counts[i] > 0 {
                palette[i] = sums[i].map(|s| (s / counts[i]) as u8);
            }
        }
    }
    let mut out = String::new();
    for b in palette.iter().flatten() {
        write!(out, "{b:02x}").unwrap();
    }
    for p in tile.pixels() {
        write!(out, "{:x}", nearest(&p.0, &palette)).unwrap();
    }
    out
}
