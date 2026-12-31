//! 画布重复使用时画面不变，也不再每帧申请整张图片的内存。
use cat_effects::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static ALLOCATED: Cell<(u32, usize)> = const { Cell::new((0, 0)) };
}
struct Counting;
fn note(size: usize) {
    let _ = ALLOCATED.try_with(|a| a.set((a.get().0 + 1, a.get().1.max(size))));
}
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        System.alloc(layout)
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        System.alloc_zeroed(layout)
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(size);
        System.realloc(at, layout, size)
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        System.dealloc(at, layout)
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn fonts() -> FontSet {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fonts/DejaVuSans-Bold.ttf");
    FontSet::new().with_font(FontData::from_file(path, 0).unwrap())
}

const KINDS: [EffectKind; 7] = [
    EffectKind::LeftPaw,
    EffectKind::RightPaw,
    EffectKind::BothPaws,
    EffectKind::Sleep,
    EffectKind::Meow,
    EffectKind::Purr,
    EffectKind::Fall,
];

/// 剪出来的区域放回空白画布，应与整张图完全相同。
fn same(painted: Option<Painted>, whole: &RgbaImage, what: &str) {
    let mut back = RgbaImage::transparent(whole.width, whole.height);
    if let Some(p) = painted {
        assert_eq!(p.width, whole.width);
        let [x, y, w, h] = p.rect.map(|v| v as usize);
        for row in y..y + h {
            let range = (row * whole.width as usize + x) * 4..(row * whole.width as usize + x + w) * 4;
            back.data[range.clone()].copy_from_slice(&p.data[range]);
        }
        let (x0, y0, x1, y1) = whole.opaque_bounds().unwrap();
        assert_eq!(p.rect, [x0, y0, x1 + 1 - x0, y1 + 1 - y0], "{what}：区域应正好包住内容");
    }
    assert!(back == *whole, "{what}");
}

#[test]
fn reused_canvas_matches_a_fresh_picture() {
    let (fonts, mut canvas) = (fonts(), Canvas::default());
    // 换大小、换种类时都不能留下上一张的痕迹。
    for scale in [1.44, 0.72] {
        let target = RenderTarget::new(scale);
        for step in 0..12 {
            for kind in KINDS {
                let elapsed = step as f32 * 0.23 + 0.02;
                let input = EffectInput { kind, elapsed, ..Default::default() };
                let whole = render_effect(&input, &fonts, target);
                same(canvas.effect(&input, &fonts, target), &whole, &format!("{kind:?} {elapsed}"));
            }
            for toy in ToyKind::ALL {
                let input = ToyInput { toy, elapsed: step as f32 * 0.3, show: step as f32 / 11., ..Default::default() };
                same(canvas.toy(&input, target), &render_toy(&input, target), &format!("{input:?}"));
            }
            let keys = KeyboardInput { show: step as f32 / 11., taps: step, left_press: 0.6, ..Default::default() };
            same(canvas.keyboard(&keys, target), &render_keyboard(&keys, target), "小键盘");
            let (age, eating) = (step as f32 * 0.1, (step > 5).then_some(step as f32 * 0.12));
            same(canvas.food(age, eating, target), &render_food(age, eating, target), "小鱼干");
        }
    }
}

/// 防止变慢：连续播放时，每帧的内存申请次数和大小都有上限。上限约为现值的 1.5 倍。
#[test]
fn playing_does_not_allocate_pictures() {
    let (fonts, mut canvas) = (fonts(), Canvas::default());
    let target = RenderTarget::new(1.44);
    let mut worst = Vec::new();
    let mut frames = |name: String, draw: &mut dyn FnMut(&mut Canvas, f32)| {
        draw(&mut canvas, 0.2);
        let mut most = (0, 0);
        for n in 0..60 {
            ALLOCATED.take();
            draw(&mut canvas, 0.1 + n as f32 / 60. * 0.7);
            let (count, size) = ALLOCATED.take();
            most = (most.0.max(count), most.1.max(size));
        }
        worst.push((name, most));
    };
    for kind in KINDS {
        frames(format!("{kind:?}"), &mut |c, t| {
            let elapsed = if matches!(kind, EffectKind::Sleep | EffectKind::Fall) { t + 1.3 } else { t };
            c.effect(&EffectInput { kind, elapsed, ..Default::default() }, &fonts, target);
        });
    }
    for toy in ToyKind::ALL {
        frames(format!("{toy:?}"), &mut |c, t| {
            c.toy(&ToyInput { toy, elapsed: t, ..Default::default() }, target);
        });
    }
    frames("Keyboard".into(), &mut |c, t| {
        c.keyboard(&KeyboardInput { taps: (t * 60.) as u32, left_press: t, ..Default::default() }, target);
    });
    println!("{worst:?}");
    for (name, (count, size)) in worst {
        assert!(count <= MAX_COUNT, "{name} 每帧申请 {count} 次内存");
        assert!(size <= MAX_SIZE, "{name} 一次申请了 {size} 字节");
    }
}
const MAX_COUNT: u32 = 570;
/// 毛线球花纹要用一张单通道遮罩，约 110 KB；整张图片是 438 KB。
const MAX_SIZE: usize = 120_000;
