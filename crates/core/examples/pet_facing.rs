//! 模拟桌宠模式的典型使用，统计背对屏幕的时间占比。改动前后各运行一次对比。
//! 用法：`cargo run --release -p cat-core --example pet_facing`
use cat_core::{builtins, math::*, Ball, Follower, MouseSample, Rng, Screen};

const DT: f64 = 1. / 60.;
const AREA: Screen = Screen { min: p2(0., 0.), max: p2(1920., 1040.) };

fn main() {
    let all = builtins();
    let home = p2(1400., 300.);
    // 停着、走动、合计：帧数与其中背对的帧数。
    let mut count = [[0u64; 2]; 2];
    let mut flips = 0;
    for seed in 0..12 {
        let c = &all[seed as usize % all.len()];
        let mut f = Follower::new(c.anchor, seed);
        f.size = 0.72;
        f.idle_moves = true;
        f.set_home(Some(home));
        let mut rng = Rng::new(seed ^ 0xFACE);
        let (mut p, mut to, mut wait) = (p2(200., 200.), p2(200., 200.), 0.);
        let (mut feed, mut toss, mut collect) = (60., 120., 0.);
        let mut side = 0f32;
        // 每人 20 分钟。
        for n in 0..20 * 60 * 60 {
            let t = n as f64 * DT;
            // 光标移到一处，停一会儿，再去下一处；四成落在角色附近。
            wait -= DT;
            if wait <= 0. {
                to = if rng.range(0., 1.) < 0.4 {
                    p2(home.x + rng.range(-130., 130.), home.y + 25. + rng.range(-110., 130.))
                } else {
                    p2(rng.range(0., 1920.), rng.range(0., 1040.))
                };
                wait = rng.range(1., 14.);
            }
            let k = 1. - (-6. * DT).exp();
            p = p2(p.x + (to.x - p.x) * k, p.y + (to.y - p.y) * k);
            if t > feed {
                f.feed(p2(home.x + rng.range(-300., 300.), home.y + rng.range(-200., 300.)));
                feed = t + rng.range(120., 240.);
            }
            if t > toss {
                let vel = p2(rng.range(-600., 600.), rng.range(-500., 500.));
                f.ball = Some(Ball { pos: home, vel, grabbed: false, area: Some(AREA) });
                collect = t + rng.range(15., 30.);
                toss = t + rng.range(180., 300.);
            }
            if t > collect {
                f.ball = None;
            }
            if let Some(b) = &mut f.ball {
                let k = (-1.5 * DT).exp();
                let pos = p2(b.pos.x + b.vel.x * DT, b.pos.y + b.vel.y * DT);
                b.pos = p2(pos.x.clamp(17., 1903.), pos.y.clamp(17., 1023.));
                b.vel = p2(b.vel.x * k, b.vel.y * k);
            }
            let was = f.pos;
            f.step(DT, &MouseSample { p, ..Default::default() }, &mut ());
            if let (Some(v), Some(b)) = (f.ball_hit, f.ball.as_mut()) {
                b.vel = v;
            }
            let busy = f.pos != was || f.food().is_some() || f.pos != home;
            let group = &mut count[busy as usize];
            group[0] += 1;
            group[1] += (sin(f.state.heading) > 0.02) as u64;
            let c = cos(f.state.heading);
            if !busy && c.abs() > 0.3 {
                flips += (c * side < 0.) as u32;
                side = c.signum();
            }
        }
    }
    let share = |a: u64, b: u64| 100. * a as f64 / b.max(1) as f64;
    let total = [count[0][0] + count[1][0], count[0][1] + count[1][1]];
    for (name, [n, away]) in [("停在原位", count[0]), ("走动、玩球、进食", count[1]), ("合计", total)] {
        println!("{name}：占时间 {:.1}%，其中背对 {:.2}%", share(n, total[0]), share(away, n));
    }
    println!("停在原位时左右翻转：每分钟 {:.2} 次", flips as f64 / (total[0] as f64 * DT / 60.));
}
