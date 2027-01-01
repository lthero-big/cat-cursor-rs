//! Export original stamps and walking poses for visual review.
#![allow(dead_code)]
#[path = "../src/prints.rs"]
mod prints;
use cat_core::{Act, State};
use cat_settings::Track;
use prints::*;
fn main() {
    if let Some(mode) = std::env::args().nth(1) {
        benchmark(match mode.as_str() {
            "snow" => Track::Snow,
            "wet" => Track::Wet,
            "mud" => Track::Mud,
            "off" => Track::Off,
            _ => panic!("expected off/snow/wet/mud"),
        });
        return;
    }
    let gpu = cat_render::Offscreen::new().unwrap();
    let all = cat_core::builtins();
    for c in &all {
        let skin = gpu.load(c).unwrap();
        let id = &c.id;
        gpu.still(c, &skin, &State::still(Act::Idle, 0.3, -0.85, 1.), 1.).unwrap().save(format!("{id}.png")).unwrap();
        for rear in [false, true] {
            export(id, Shape::animal(id, rear), rear);
        }
    }
    for (id, shape) in [
        ("duck", Shape::Web),
        ("picture", Shape::Dot),
        ("sneakers", Shape::Sole(0)),
        ("rain-boots", Shape::Sole(1)),
        ("ankle-boots", Shape::Sole(2)),
    ] {
        export(id, shape, false);
    }
    let c = &all[0];
    let skin = gpu.load(c).unwrap();
    let mut body = cat_core::Puppet::new(c);
    let mut steps = Steps::default();
    let mut trail = Vec::new();
    for i in 0..100 {
        let a = ((i as f32 - 34.) / 32.).clamp(0., 1.) * std::f32::consts::PI;
        let x = 80. + 8. * (i as f32).min(34.) + 81.5 * a.sin() - 8. * (i as f32 - 66.).max(0.);
        let y = 134. + 81.5 * (1. - a.cos());
        let mut s = State::still(Act::Walk, 0., -a, 1.);
        s.phase = (i % 12) as f32 / 12.;
        body.snap(&s);
        steps.sample(Track::Snow, &c.id, &body, &s, [x as f64, y as f64], 1., |stamp| trail.push((i, stamp)));
        let mut frame = image::RgbaImage::from_pixel(540, 350, image::Rgba([46, 65, 91, 255]));
        for (newer, (born, stamp)) in trail.iter().rev().enumerate() {
            if let Some((alpha, dry)) = stamp.appearance((i - born) as f32 / 20., newer) {
                let img = stamp.bitmap(dry);
                let n = img.width();
                let bytes = img
                    .pixels()
                    .iter()
                    .flat_map(|px| {
                        let col = px.demultiply();
                        [col.red(), col.green(), col.blue(), (col.alpha() as u16 * alpha as u16 / 255) as u8]
                    })
                    .collect();
                let tile = image::RgbaImage::from_raw(n, n, bytes).unwrap();
                image::imageops::overlay(&mut frame, &tile, (stamp.at[0] - 13) as i64, (stamp.at[1] - 13) as i64);
            }
        }
        let pet = gpu.image(&body.draw(&s), &skin, 1.).unwrap();
        image::imageops::overlay(&mut frame, &pet, x.round() as i64 - 120, y.round() as i64 - 162);
        frame.save(format!("walk{i}.png")).unwrap();
    }
}
fn export(id: &str, shape: Shape, rear: bool) {
    for style in [Track::Snow, Track::Wet, Track::Mud] {
        Stamp { shape, style, scale: 4., angle: 0., at: [0; 2], strength: 1., speck: true }
            .bitmap(0)
            .save_png(format!("{id}-{style:?}-{rear}.png"))
            .unwrap();
    }
}

fn benchmark(style: Track) {
    use std::time::{Duration, Instant};
    let all = cat_core::builtins();
    let c = &all[0];
    let mut body = cat_core::Puppet::new(c);
    let mut steps = Steps::default();
    let mut marks = Vec::new();
    let mut cost = Duration::ZERO;
    let mut count = 0;
    let start = Instant::now();
    for i in 0..36000 {
        let mut s = State::still(Act::Walk, 0., 0., 1.);
        s.phase = (i % 30) as f32 / 30.;
        body.snap(&s);
        std::hint::black_box(&body);
        if std::hint::black_box(style) == Track::Off {
            continue;
        }
        steps.sample(style, &c.id, &body, &s, [i as f64 * 3., 0.], 1., |stamp| {
            if marks.len() == LIMIT {
                marks.remove(0);
            }
            marks.push((i, stamp, None));
        });
        marks.retain_mut(|(born, stamp, prev)| {
            let Some((_, dry)) = stamp.appearance((i - *born) as f32 / 60., 0) else {
                return false;
            };
            if *prev != Some(dry) {
                let t = Instant::now();
                std::hint::black_box(stamp.bitmap(dry));
                cost += t.elapsed();
                count += 1;
                *prev = Some(dry);
            }
            true
        });
    }
    println!("{style:?} total {:?} rasters {count} draw {:?}", start.elapsed(), cost);
}
