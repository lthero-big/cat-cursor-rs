//! Linux 或 Windows 上单独测量 CPU 特效光栅化，不含上传与桌面合成。
use cat_effects::*;
use std::time::Instant;

fn sample(label: impl std::fmt::Debug, draw: impl Fn(f32) -> Option<RgbaImage>) {
    let mut times = Vec::new();
    for frame in 0..180 {
        let start = Instant::now();
        if let Some(image) = draw(frame as f32 / 60.) {
            times.push(start.elapsed().as_secs_f64() * 1000.);
            std::hint::black_box(image);
        }
    }
    times.sort_by(f64::total_cmp);
    let n = times.len();
    println!("{label:?} n={n} ms median={:.3} p95={:.3} max={:.3}", times[n / 2], times[n * 95 / 100], times[n - 1]);
}
fn main() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let mut fonts = FontSet::new();
    for file in ["DejaVuSans-Bold-subset.ttf", "NotoSansCJKsc-Bold-subset.otf"] {
        fonts.push(FontData::from_file(path.join(file), 0).unwrap());
    }
    let target = RenderTarget::new(1.5);
    use EffectKind::{BothPaws, Fall, LeftPaw, Meow, Purr, RightPaw, Sleep};
    for kind in [LeftPaw, RightPaw, BothPaws, Sleep, Meow, Purr, Fall] {
        sample(kind, |elapsed| {
            let input = EffectInput { kind, elapsed, text: "喵", ..Default::default() };
            is_effect_visible(&input).then(|| render_effect(&input, &fonts, target))
        });
    }
    for toy in [ToyKind::Yarn, ToyKind::Mouse, ToyKind::Feather, ToyKind::Fish] {
        sample(toy, |elapsed| Some(render_toy(&ToyInput { toy, elapsed, show: 1., ..Default::default() }, target)));
    }
}
