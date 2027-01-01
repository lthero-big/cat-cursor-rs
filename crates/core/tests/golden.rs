//! 与上游 C# 版的实际输出逐项对比，数据来源见 `golden/README.md`。

use cat_core::{math::p2, quadruped::Pose, *};
use std::f64::consts::PI;

fn close(what: &str, names: &[&str], got: &[f64], want: &[f64], tolerance: impl Fn(f64) -> f64) {
    assert_eq!(got.len(), want.len(), "{what}");
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        let name = names.get(i).copied().unwrap_or("?");
        assert!((g - w).abs() <= tolerance(*w), "{what}：第 {i} 项 {name} 得到 {g}，上游是 {w}");
    }
}

#[test]
fn still_poses_match_upstream() {
    let all = builtins();
    let mut lines = 0;
    for line in include_str!("golden/stills.txt").lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let (id, hat) = w[0].split_once('+').map_or((w[0], None), |(id, hat)| (id, Some(hat)));
        let c = all.iter().find(|c| c.id == id).unwrap();
        let (act, t, h): (usize, f32, f32) = (w[1].parse().unwrap(), w[2].parse().unwrap(), w[3].parse().unwrap());
        let want: Vec<f64> = w[4..].iter().map(|x| x.parse().unwrap()).collect();
        let state = State::still(Act::ALL[act], t, h, 1.6);
        let mut puppet = Puppet::new(c);
        if let Some(hat) = hat {
            let mut outfit = Outfit::default();
            outfit.set(Slot::Head, Some(Worn::new(hat)));
            assert!(puppet.wear(&outfit, Wardrobe::builtin()).is_empty());
        }
        puppet.snap(&state);
        let Drawing::Rig(f) = puppet.draw(&state) else { panic!("{} 不是骨骼角色", c.id) };
        let mut got = vec![0.0f64; 20];
        for (i, p) in f.prims.iter().enumerate() {
            for (j, x) in bytemuck::cast_ref::<_, [f32; 24]>(p)[..20].iter().enumerate() {
                got[j] += *x as f64 * (i + 1) as f64;
            }
        }
        got.push(f.prims.len() as f64);
        let u = &f.uniforms;
        let mut more = u.head_c.to_vec();
        for v in [u.head_f, u.head_l, u.head_u, u.line] {
            more.extend(&v[..3]);
        }
        more.extend(u.p1);
        more.extend([u.p2[0], u.p2[1], f.head.x, f.head.y, f.ear_top.y, f.paw.x, f.paw.y]);
        got.extend(more.iter().map(|x| *x as f64));
        close(line.split(" ").take(4).collect::<Vec<_>>().join(" ").as_str(), &[], &got, &want, |w| {
            2e-3 + w.abs() * 2e-6
        });
        lines += 1;
    }
    assert!(lines >= 176);
}

fn at(x: f64, y: f64) -> MouseSample {
    MouseSample { p: p2(x, y), ..Default::default() }
}

/// 与生成 `traces.txt` 时相同的鼠标脚本。
fn script(name: &str, t: f64, i: u32) -> MouseSample {
    let mut m = at(500.0, 500.0);
    let once = |n: u32| (i == n) as u32;
    match name {
        "wander" => {
            m.p = p2(500.0 + 380.0 * (t * 3.1).sin() * (t * 1.7).cos(), 500.0 + 300.0 * (t * 2.3).sin());
            m.left_clicks = (i.is_multiple_of(47)) as u32;
            m.scroll = if i % 200 < 30 { 6.0 } else { 0.0 };
        }
        "stroll" => m.p = p2(500.0 + 60.0 * t, 500.0 + 20.0 * t.sin()),
        "clicks" => {
            m.left_clicks = once(30);
            m.left = (30..60).contains(&i);
            m.right_clicks = once(100);
            m.other_clicks = once(170);
        }
        "drag" => {
            m.p.x += 100.0 * t.min(2.0);
            m.left = i < 120;
            m.left_clicks = once(0);
        }
        "scroll" if i > 20 && i < 70 => m.scroll = if i < 45 { 4.0 } else { -9.0 },
        "scroll" => {}
        "pet" if t < 1.7 => m.p.x += 35.0 * (t * 2.0 * PI * 3.0).sin(),
        "shake" if t < 1.7 => m.p.x += 150.0 * (t * 2.0 * PI * 4.0).sin(),
        "pet" | "shake" => {}
        "volume" => {
            m.volume = [40, 60, 75].contains(&i).then_some(0.5);
            m.busy = i > 170;
        }
        "alone" => {
            m.p.x = if t < 70.0 { 500.0 } else { 530.0 };
            m.small = t > 3.0 && t < 5.0;
        }
        _ => panic!("没有脚本 {name}"),
    }
    m
}

#[test]
fn scripted_mouse_matches_upstream() {
    let midnight = &builtins()[0];
    let mut run: Option<(String, u32, u32, Follower, Puppet)> = None;
    for line in include_str!("golden/traces.txt").lines() {
        let w: Vec<&str> = line.split(' ').collect();
        let (name, frame) = (w[0], w[1].parse::<u32>().unwrap());
        if run.as_ref().is_none_or(|r| r.0 != name) {
            let mut f = Follower::new(midnight.anchor, 7);
            f.size = 0.72;
            f.jump(p2(500.0, 500.0));
            run = Some((name.into(), 0, 0, f, Puppet::new(midnight)));
        }
        let (_, next, cues, f, body) = run.as_mut().unwrap();
        while *next <= frame {
            f.step(1.0 / 60.0, &script(name, *next as f64 / 60.0, *next), body);
            *cues += f.cue.is_some() as u32;
            *next += 1;
        }
        let what = format!("{name} 第 {frame} 帧");
        assert_eq!(f.state.act, Act::ALL[w[2].parse::<usize>().unwrap()], "{what}");
        assert_eq!(*cues, w[3].parse::<u32>().unwrap(), "{what}");
        let Puppet::Quadruped(q) = &*body else { unreachable!() };
        let joints: &[f32; size_of::<Pose>() / 4] = bytemuck::cast_ref(&q.pose);
        let sum: f64 = joints.iter().enumerate().map(|(j, x)| *x as f64 * (j % 7 + 1) as f64).sum();
        let s = &f.state;
        let got = [
            s.t as f64,
            f.pos.x,
            f.pos.y,
            s.heading as f64,
            s.gait as f64,
            s.push as f64,
            s.turn_rate as f64,
            s.phase as f64,
            s.roll_angle as f64,
            f.shrink,
            f.idle,
            f.gap,
            q.pose.squash as f64,
            q.pose.eye_open as f64,
            sum,
        ];
        let names = [
            "t", "x", "y", "heading", "gait", "push", "turn", "phase", "roll", "shrink", "idle", "gap", "squash",
            "eye", "joints",
        ];
        let want: Vec<f64> = w[4..].iter().map(|x| x.parse().unwrap()).collect();
        close(&what, &names, &got, &want, |w| 2e-3 + w.abs() * 1e-5);
    }
}
