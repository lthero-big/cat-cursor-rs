//! 闲置玩具矢量绘制测试（RHEA-1001）。

use cat_effects::{
    is_toy_visible, render_toy, RenderTarget, Rgb, ToyInput, ToyKind, CANVAS, DEFAULT_TOY_ACCENT,
};

#[test]
fn all_four_toys_render_cleanly_inside_canvas_and_deterministically() {
    for toy in ToyKind::ALL {
        let input = ToyInput {
            toy,
            spec: None,
            pos: match toy {
                ToyKind::Yarn => [42.0, 0.0, 8.5],
                ToyKind::Mouse => [48.0, 12.0, 5.0],
                ToyKind::Feather => [37.0, 8.0, 47.0],
                ToyKind::Fish => [-1.0, 0.0, 53.0],
            },
            turn: 0.25,
            back: toy == ToyKind::Mouse,
            elapsed: 1.3,
            heading: -2.35,
            show: 1.0,
            accent: DEFAULT_TOY_ACCENT,
        };
        assert!(is_toy_visible(&input), "{toy:?} 应可见");

        let img1 = render_toy(&input, RenderTarget::new(1.0));
        let img2 = render_toy(&input, RenderTarget::new(1.0));
        assert_eq!(img1, img2, "{toy:?} 确定性绘制结果应一致");
        assert_eq!((img1.width, img1.height), (CANVAS.0 as u32, CANVAS.1 as u32));
        assert!(img1.is_valid_premultiplied(), "{toy:?} 必须满足预乘 Alpha 约束");
        assert!(img1.non_empty_pixel_count() > 100, "{toy:?} 像素过少");

        let (min_x, min_y, max_x, max_y) = img1.opaque_bounds().expect("应有非透明像素");
        assert!(
            min_x > 0 && min_y > 0 && max_x < img1.width - 1 && max_y < img1.height - 1,
            "{toy:?} 超出画布边界：({min_x},{min_y})..=({max_x},{max_y})"
        );
    }
}

#[test]
fn show_scale_transitions_smoothly_and_leaves_no_pixels_when_hidden() {
    for toy in ToyKind::ALL {
        let mut input = ToyInput {
            toy,
            pos: [42.0, 0.0, 18.0],
            elapsed: 0.8,
            heading: -0.8,
            show: 0.0,
            ..Default::default()
        };
        assert!(!is_toy_visible(&input));
        assert!(render_toy(&input, RenderTarget::new(1.0)).is_fully_transparent());

        input.show = 0.015;
        assert!(!is_toy_visible(&input));
        assert!(render_toy(&input, RenderTarget::new(1.0)).is_fully_transparent());

        input.show = 0.35;
        let small = render_toy(&input, RenderTarget::new(1.0));
        input.show = 1.0;
        let full = render_toy(&input, RenderTarget::new(1.0));

        assert!(small.non_empty_pixel_count() > 0);
        assert!(
            full.non_empty_pixel_count() > small.non_empty_pixel_count(),
            "{toy:?} show=1.0 应比 show=0.35 更大"
        );
    }
}

#[test]
fn yarn_accent_and_multi_scale_render_properly() {
    let red = render_toy(
        &ToyInput {
            toy: ToyKind::Yarn,
            accent: Rgb::from_hex(0xC23A54),
            ..Default::default()
        },
        RenderTarget::new(2.0),
    );
    let gold = render_toy(
        &ToyInput {
            toy: ToyKind::Yarn,
            accent: Rgb::from_hex(0xE5B437),
            ..Default::default()
        },
        RenderTarget::new(2.0),
    );
    assert_eq!((red.width, red.height), (480, 440));
    assert!(red.is_valid_premultiplied() && gold.is_valid_premultiplied());
    assert_ne!(red, gold, "毛线球颜色应随 accent 变化");
}

#[test]
fn settings_icons_have_a_transparent_margin() {
    for toy in ToyKind::ALL {
        let image = cat_effects::render_toy_icon(toy);
        let (l, t, r, b) = image.opaque_bounds().unwrap();
        assert!(l > 0 && t > 0 && r + 1 < image.width && b + 1 < image.height, "{toy:?} {l},{t}..{r},{b}");
    }
}

#[test]
fn custom_data_driven_toy_renders_frame_and_icon() {
    let json = r#"{
      "schema_version": 1,
      "id": "pack-bell",
      "name": "小铃铛",
      "behavior": "bat",
      "speed": 1.1,
      "scale": 1.0,
      "shadow_width": 18.0,
      "icon": { "x": 96.0, "y": 72.0, "scale": 5.0 },
      "parts": [
        { "type": "oval", "center": [0.0, 0.0], "radii": [8.0, 8.0], "halo": true, "fill": "F2C53D", "outline": true },
        { "type": "line", "from": [-6.5, -1.5], "to": [6.5, -1.5], "stroke": { "color": "7A4B2E", "width": 1.6, "alpha": 1.0 } }
      ]
    }"#;
    let spec = cat_core::ToySpec::parse("pack-bell.json", json.as_bytes()).unwrap();
    let icon = cat_effects::render_toy_spec_icon(&spec);
    assert!(icon.is_valid_premultiplied());
    assert!(icon.non_empty_pixel_count() > 200);
    let frame = render_toy(&ToyInput { spec: Some(spec), ..Default::default() }, RenderTarget::new(1.0));
    assert!(frame.is_valid_premultiplied());
    assert!(frame.non_empty_pixel_count() > 100);
}
