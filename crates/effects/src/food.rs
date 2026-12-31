use crate::{
    effects::{canvas_transform, draw_heart, pixmap_to_rgba, rgb_alpha},
    toy::paint_fish,
    RenderTarget, Rgb, RgbaImage, HALO_WHITE, ORIGIN,
};
use tiny_skia::Pixmap;

/// 独立食物图层，ORIGIN 对准食物落点。age 为放置秒数，eating 仅进食时传动作秒数。
pub fn render_food(age: f32, eating: Option<f32>, target: RenderTarget) -> RgbaImage {
    let (w, h) = target.resolved_dimensions();
    let Some(mut pic) = Pixmap::new(w, h) else { return RgbaImage::transparent(w, h) };
    paint_food(&mut pic, age, eating, target);
    pixmap_to_rgba(pic)
}

/// 画到已有的透明画布上。
pub(crate) fn paint_food(pic: &mut Pixmap, age: f32, eating: Option<f32>, target: RenderTarget) {
    let tx = canvas_transform(pic.height(), target.scale, target.offset.x, target.offset.y).pre_translate(ORIGIN.0, ORIGIN.1);
    let t = eating.unwrap_or(0.0);
    let show = if eating.is_some() {
        (1.0 - t / 0.95).clamp(0.0, 1.0)
    } else {
        (age / 0.24).min((60.0 - age) * 4.0).clamp(0.0, 1.0)
    };
    if show > 0.001 {
        let bounce = libm::sinf(show * std::f32::consts::PI);
        let size = show + 0.14 * bounce;
        paint_fish(
            pic,
            0.0,
            tx.pre_translate(0.0, 8.0 + 9.0 * bounce).pre_scale(size, size),
            Rgb::from_hex(0xDA9134),
        );
    }
    for (x, start) in [(-12.0, 0.78), (10.0, 0.94)] {
        let u = (t - start) / (1.6 - start);
        if (0.0..1.0).contains(&u) {
            let a = (u * 5.0).min(1.0 - u * u);
            draw_heart(
                pic,
                x,
                90.0 + 36.0 * u,
                9.0,
                rgb_alpha(Rgb::from_hex(0xEB4268), a),
                rgb_alpha(HALO_WHITE, a),
                tx,
            );
        }
    }
}

#[test]
fn appears_shrinks_then_hearts_fade() {
    let pixels = |age, eating| render_food(age, eating, RenderTarget::new(1.0)).non_empty_pixel_count();
    let full = pixels(1.0, None);
    assert_eq!(pixels(0.0, None), 0);
    assert!(pixels(0.08, None) < full);
    assert!(pixels(1.0, Some(0.6)) < full);
    assert!(pixels(1.4, Some(1.2)) > 0);
    assert_eq!(pixels(2.0, Some(1.6)), 0);
    assert_eq!(pixels(60.0, None), 0);
}
