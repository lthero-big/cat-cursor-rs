//! Export original stamps and walking poses for visual review.
#![allow(dead_code)]
#[path = "../src/prints.rs"]
mod prints;
use cat_core::{Act, FootprintLibrary, State};
use cat_settings::Track;
use prints::*;
fn main() {
    if let Some(mode) = std::env::args().nth(1) {
        benchmark(Track::parse(&mode));
        return;
    }
    let gpu = cat_render::Offscreen::new().unwrap();
    let all = cat_core::builtins();
    for c in &all {
        let skin = gpu.load(c).unwrap();
        let id = &c.id;
        gpu.still(c, &skin, &State::still(Act::Idle, 0.3, -0.85, 1.), 1.).unwrap().save(format!("{id}.png")).unwrap();
        for rear in [false, true] {
            if let cat_core::Look::Quadruped(spec) = &c.look {
                export(id, &spec.footprint, rear);
            }
        }
    }
    for (id, shape) in [
        ("duck", "web"),
        ("picture", "dot"),
        ("sneakers", "sole-sneakers"),
        ("rain-boots", "sole-rain-boots"),
        ("ankle-boots", "sole-boots"),
    ] {
        export(id, shape, false);
    }
    let c = &all[0];
    let skin = gpu.load(c).unwrap();
    for (name, speed) in [("walk", 115.), ("run", 430.)] {
        let mut body = cat_core::Puppet::new(c);
        let mut steps = Steps::default();
        let mut trail: Vec<(i32, Stamp)> = Vec::new();
        let mut snow = cat_settings::Settings::default();
        snow.track = Track::Snow;
        let mut cat = cat_core::Follower::new(c.anchor, 42);
        use cat_core::math::p2;
        cat.jump(p2(90., -125.));
        let mut acts = std::collections::BTreeMap::new();
        let r = 86.;
        let length = 346.;
        let turn = std::f64::consts::PI * r;
        for i in 0..300 {
            let d = (speed * i as f64 / 60.) % (2. * (length + turn));
            let (x, y) = if d < length {
                (90. + d, 125.)
            } else if d < length + turn {
                let a = (d - length) / r;
                (436. + a.sin() * r, 125. + r * (1. - a.cos()))
            } else if d < 2. * length + turn {
                (436. - (d - length - turn), 125. + 2. * r)
            } else {
                let a = (d - 2. * length - turn) / r;
                (90. - a.sin() * r, 125. + r * (1. + a.cos()))
            };
            cat.step(1. / 60., &cat_core::MouseSample { p: p2(x, -y), ..Default::default() }, &mut body);
            let s = &cat.state;
            *acts.entry(format!("{:?}", s.act)).or_insert(0) += 1;
            let (x, y) = (cat.pos.x, -cat.pos.y);
            steps.sample(&snow, FootprintLibrary::builtin(), &body, s, [x, y], cat.scale(), |stamp| {
                if !trail.iter().rev().any(|(born, old)| old.covers(&stamp, (i - born) as f32 / 60.)) {
                    trail.push((i, stamp));
                }
            });
            if i % 3 != 0 {
                continue;
            }
            let mut frame = image::RgbaImage::from_pixel(600, 370, image::Rgba([46, 65, 91, 255]));
            for (newer, (born, stamp)) in trail.iter().rev().enumerate() {
                if let Some((alpha, dry)) = stamp.appearance((i - born) as f32 / 60., newer) {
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
                    image::imageops::overlay(
                        &mut frame,
                        &tile,
                        (stamp.at[0] - n as i32 / 2) as i64,
                        (stamp.at[1] - n as i32 / 2) as i64,
                    );
                }
            }
            let pet = gpu.image(&body.draw(s), &skin, cat.scale() as f32).unwrap();
            image::imageops::overlay(
                &mut frame,
                &pet,
                (x - 120. * cat.scale()).round() as i64,
                (y - 162. * cat.scale()).round() as i64,
            );
            frame.save(format!("{name}{}.png", i / 3)).unwrap();
        }
        println!("{name} {acts:?} prints {}", trail.len());
    }
}
fn save_pixmap_png(p: &tiny_skia::Pixmap, path: impl AsRef<std::path::Path>) {
    let mut straight = vec![0u8; p.data().len()];
    for (src, dst) in p.data().chunks_exact(4).zip(straight.chunks_exact_mut(4)) {
        let a = src[3];
        if a == 255 {
            dst.copy_from_slice(src);
        } else if a > 0 {
            let af = f32::from(a) / 255.0;
            dst[0] = (f32::from(src[0]) / af).round().clamp(0.0, 255.0) as u8;
            dst[1] = (f32::from(src[1]) / af).round().clamp(0.0, 255.0) as u8;
            dst[2] = (f32::from(src[2]) / af).round().clamp(0.0, 255.0) as u8;
            dst[3] = a;
        }
    }
    image::RgbaImage::from_raw(p.width(), p.height(), straight).unwrap().save(path).unwrap();
}

fn export(id: &str, shape: &str, rear: bool) {
    let lib = FootprintLibrary::builtin();
    let (shape_id, paw) = lib.paw_for(shape, rear);
    for style in ["snow", "wet", "mud"] {
        let surface = lib.surface(style).unwrap().clone();
        let actual = Stamp {
            seconds: 1,
            shape_id: shape_id.clone(),
            paw: paw.clone(),
            surface: surface.clone(),
            scale: 1.,
            angle: 0.,
            at: [0; 2],
            strength: 1.,
            speck: false,
        }
        .bitmap(0);
        save_pixmap_png(&actual, format!("{id}-{style}-{rear}-actual.png"));
        let large = Stamp {
            seconds: 1,
            shape_id: shape_id.clone(),
            paw: paw.clone(),
            surface,
            scale: 4.,
            angle: 0.,
            at: [0; 2],
            strength: 1.,
            speck: true,
        }
        .bitmap(0);
        save_pixmap_png(&large, format!("{id}-{style}-{rear}.png"));
    }
}

fn benchmark(style: Track) {
    use std::time::{Duration, Instant};
    let all = cat_core::builtins();
    let c = &all[0];
    let mut body = cat_core::Puppet::new(c);
    let mut steps = Steps::default();
    let mut marks: Vec<(i32, Stamp, Option<u8>)> = Vec::new();
    let mut cost = Duration::ZERO;
    let mut count = 0;
    let scenario = std::env::args().nth(2).unwrap_or_default();
    let run = scenario == "run30" || scenario == "chase30";
    let fps = if scenario == "chase30" {
        5.
    } else if run {
        3.4
    } else {
        2.
    };
    let mut first = None;
    let mut lifetime = None;
    let lib = FootprintLibrary::builtin();
    let mut settings = cat_settings::Settings::default();
    settings.track = style.clone();
    if scenario.ends_with("30") {
        settings.set_track_seconds(30);
    }
    let mut peak = 0;
    let start = Instant::now();
    for i in 0..36000 {
        let mut s = State::still(if run { Act::Run } else { Act::Walk }, 0., 0., 1.);
        if run {
            s.phase = (i as f32 * fps / 60.).fract();
            cat_core::Body::tick(&mut body, &s, 1. / 60.);
        } else {
            s.phase = (i % 30) as f32 / 30.;
            body.snap(&s);
        }
        std::hint::black_box(&body);
        if std::hint::black_box(&style) == &Track::Off {
            continue;
        }
        steps.sample(
            &settings,
            lib,
            &body,
            &s,
            [
                i as f64
                    * if scenario == "chase30" {
                        32.5
                    } else if run {
                        7.
                    } else {
                        2.
                    },
                0.,
            ],
            1.,
            |stamp| {
                if marks.iter().rev().any(|(born, old, _)| old.covers(&stamp, (i - born) as f32 / 60.)) {
                    return;
                }
                let born = *first.get_or_insert(i);
                if make_room(&mut marks).is_some() {
                    lifetime.get_or_insert((i - born) as f32 / 60.);
                }
                marks.push((i, stamp, None));
            },
        );
        peak = peak.max(marks.len());
        let mut newer = marks.len();
        marks.retain_mut(|(born, stamp, prev)| {
            newer -= 1;
            let Some((_, dry)) = stamp.appearance((i - *born) as f32 / 60., newer) else {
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
    println!(
        "{style:?} peak {peak} first eviction {lifetime:?} total {:?} rasters {count} draw {:?}",
        start.elapsed(),
        cost
    );
}
