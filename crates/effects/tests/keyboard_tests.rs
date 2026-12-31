use std::f32::consts::{FRAC_PI_2, PI};

use cat_effects::{is_keyboard_visible, render_keyboard, KeyboardInput, RenderTarget, Rgb, KEYBOARD_SHOW_EPSILON};

#[test]
fn hidden_or_invalid_inputs_render_nothing() {
    for show in [0.0, 0.01, KEYBOARD_SHOW_EPSILON, -0.5, f32::NAN, f32::INFINITY] {
        let input = KeyboardInput { show, ..Default::default() };
        assert!(!is_keyboard_visible(&input), "show={show} 不应可见");
        let img = render_keyboard(&input, RenderTarget::new(1.0));
        assert!(img.is_fully_transparent());
    }
}

#[test]
fn all_orientations_render_cleanly_inside_canvas_and_deterministically() {
    let headings = [-2.35, -0.8, -FRAC_PI_2, FRAC_PI_2, 0.0, PI];
    for &heading in &headings {
        let input = KeyboardInput {
            heading,
            show: 1.0,
            left_press: 0.9,
            right_press: 0.1,
            zones: cat_core::KeyZone::REST,
            accent: Rgb::from_hex(0xE5B437),
        };
        assert!(is_keyboard_visible(&input));
        let a = render_keyboard(&input, RenderTarget::new(1.0));
        let b = render_keyboard(&input, RenderTarget::new(1.0));
        assert_eq!(a, b, "相同输入必须逐字节确定");
        assert!(a.is_valid_premultiplied());
        assert!(a.non_empty_pixel_count() > 250, "heading={heading} 像素过少");
        let (min_x, min_y, max_x, max_y) = a.opaque_bounds().expect("应有可见像素");
        assert!(
            min_x > 2 && min_y > 2 && max_x < a.width - 3 && max_y < a.height - 3,
            "heading={heading} 超出画布边界: ({min_x},{min_y})..=({max_x},{max_y})"
        );
    }
}

#[test]
fn show_scale_and_left_right_press_produce_distinct_frames() {
    let small = render_keyboard(&KeyboardInput { show: 0.3, ..Default::default() }, RenderTarget::new(1.0));
    let full = render_keyboard(&KeyboardInput { show: 1.0, ..Default::default() }, RenderTarget::new(1.0));
    assert!(small.non_empty_pixel_count() > 0);
    assert!(full.non_empty_pixel_count() > small.non_empty_pixel_count() * 2);

    let left = render_keyboard(
        &KeyboardInput { show: 1.0, left_press: 1.0, right_press: 0.0, ..Default::default() },
        RenderTarget::new(1.0),
    );
    let right = render_keyboard(
        &KeyboardInput { show: 1.0, left_press: 0.0, right_press: 1.0, ..Default::default() },
        RenderTarget::new(1.0),
    );
    assert_ne!(left.data, full.data, "左爪按下应产生键帽视觉变化");
    assert_ne!(right.data, full.data, "右爪按下应产生键帽视觉变化");
    assert_ne!(left.data, right.data, "左右爪按下应对应不同键区");
}

#[test]
fn each_zone_depresses_a_distinct_key_even_without_paws() {
    for heading in [-FRAC_PI_2, FRAC_PI_2] {
        let mut frames = Vec::new();
        for zone in cat_core::KeyZone::ALL {
            let mut input = KeyboardInput { heading, ..Default::default() };
            input.zones[usize::from(!zone.left())] = zone;
            if zone.left() {
                input.left_press = 1.;
            } else {
                input.right_press = 1.;
            }
            let frame = render_keyboard(&input, RenderTarget::new(1.)).data;
            assert!(!frames.contains(&frame));
            frames.push(frame);
        }
    }
}
