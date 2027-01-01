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
        let states = Act::ALL.into_iter().map(|a| State::still(a, 0.6, -0.8, 1.6)).chain(
            catalog.moves.items().iter().flat_map(|m| {
                [0.25f32, 0.55, 0.8].into_iter().map(|u| State::still_idle_move(m.clone(), m.duration() * u, -0.8))
            }),
        );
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
                    format!("角色 {} 服装 {} 超预算，骨头 {}，面积 {area}", sample.id, g.id, r.prims.len()).into(),
                );
            }
        }
    }
    if areas.iter().sum::<f64>() > 0.38 * areas.len() as f64 {
        return Err("平均计算面积超过 38%".into());
    }
    // 校验全部玩具的图标与实时绘制在 CPU 上不崩溃且产生可见像素
    for toy in catalog.toys.items() {
        let icon = cat_effects::render_toy_spec_icon(toy);
        if icon.non_empty_pixel_count() == 0 {
            return Err(format!("玩具 {} 图标为空白", toy.id()).into());
        }
        let spot = toy.spot(0.5);
        let frame = cat_effects::render_toy(
            &cat_effects::ToyInput {
                spec: Some(toy.clone()),
                pos: [spot.p.x, spot.p.y, spot.p.z],
                turn: spot.turn,
                back: spot.back,
                elapsed: 0.5,
                heading: -2.35,
                show: 1.0,
                ..Default::default()
            },
            cat_effects::RenderTarget::new(1.0),
        );
        if frame.non_empty_pixel_count() == 0 {
            return Err(format!("玩具 {} 绘制为空白", toy.id()).into());
        }
    }
    // 校验全部脚印形状与地面类型均可正常栅格化
    for surface in catalog.footprints.surfaces() {
        for shape in catalog.footprints.shapes() {
            for rear in [false, true] {
                let paw = shape.paw(rear);
                let mut pb = tiny_skia::PathBuilder::new();
                for mark in &paw.marks {
                    match mark {
                        cat_core::FootprintMark::Oval { center: [x, y], radii: [w, h] } => {
                            if let Some(rect) = tiny_skia::Rect::from_xywh(x - w, y - h, w * 2., h * 2.) {
                                pb.push_oval(rect);
                            }
                        }
                        cat_core::FootprintMark::Polygon(pts) => {
                            if let Some((&[x0, y0], rest)) = pts.split_first() {
                                pb.move_to(x0, y0);
                                for &[x, y] in rest {
                                    pb.line_to(x, y);
                                }
                                pb.close();
                            }
                        }
                    }
                }
                if pb.finish().is_none() {
                    return Err(format!("脚印形状 {} / 地面 {} 无法构成有效路径", shape.id, surface.id).into());
                }
            }
        }
    }
    std::fs::write(&args[4], bytes)?;
    Ok(())
}
