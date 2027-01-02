use std::path::PathBuf;

use cat_effects::{
    is_effect_visible, render_effect, render_yarn, Anchors, EffectInput, EffectKind, FontData,
    FontSet, RenderTarget, Rgb, RgbaImage, Vec2, WorkArea, Yarn, YarnInput, YarnStyle, CANVAS,
    YARN_MAX_THROW_SPEED, YARN_RADIUS,
};

fn test_fonts() -> FontSet {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/fonts");
    let primary =
        FontData::from_file(dir.join("DejaVuSans-Bold-subset.ttf"), 0).expect("load primary font");
    let fallback = FontData::from_file(dir.join("NotoSansCJKsc-Bold-subset.otf"), 0)
        .expect("load CJK fallback font");
    FontSet::new().with_font(primary).with_font(fallback)
}

fn assert_clean_transparent_image(img: &RgbaImage, label: &str) {
    assert!(
        img.is_valid_premultiplied(),
        "{label}: premultiplied RGBA invariant violated (r/g/b > a)"
    );
    assert!(
        img.non_empty_pixel_count() > 0,
        "{label}: expected visible pixels"
    );
    // 四个画布角保持完全透明背景
    for (x, y) in [
        (0, 0),
        (img.width - 1, 0),
        (0, img.height - 1),
        (img.width - 1, img.height - 1),
    ] {
        assert_eq!(
            img.pixel(x, y),
            [0, 0, 0, 0],
            "{label}: corner ({x},{y}) should be transparent"
        );
    }
    // 非透明内容不贴边裁切
    let (min_x, min_y, max_x, max_y) = img.opaque_bounds().expect("non-empty bounds");
    assert!(
        min_x > 0 && min_y > 0 && max_x < img.width - 1 && max_y < img.height - 1,
        "{label}: clipped at edge! bounds=({min_x},{min_y})..=({max_x},{max_y}) in {}x{}",
        img.width,
        img.height
    );
}

#[test]
fn no_leftover_pixels_before_and_after_effects() {
    let fonts = test_fonts();
    let target = RenderTarget::new(1.0);

    // None 永远空白
    let none_img = render_effect(&EffectInput::default(), &fonts, target);
    assert!(none_img.is_fully_transparent());

    // 点击痕迹：0.09 < t < 0.39
    for kind in [
        EffectKind::LeftPaw,
        EffectKind::RightPaw,
        EffectKind::BothPaws,
    ] {
        for &t in &[-0.2, 0.0, 0.09, 0.39, 0.42, 1.0] {
            let input = EffectInput {
                kind,
                elapsed: t,
                ..Default::default()
            };
            assert!(
                !is_effect_visible(&input),
                "{kind:?} at t={t} should be invisible"
            );
            let img = render_effect(&input, &fonts, target);
            assert!(
                img.is_fully_transparent(),
                "{kind:?} at t={t} left {} pixels",
                img.non_empty_pixel_count()
            );
        }
        let mid = render_effect(
            &EffectInput {
                kind,
                elapsed: 0.20,
                ..Default::default()
            },
            &fonts,
            target,
        );
        assert!(mid.non_empty_pixel_count() > 0);
    }

    // 睡觉 Zzz：t > 1.2
    for &t in &[-0.5, 0.0, 0.8, 1.2] {
        let img = render_effect(
            &EffectInput {
                kind: EffectKind::Sleep,
                elapsed: t,
                ..Default::default()
            },
            &fonts,
            target,
        );
        assert!(img.is_fully_transparent(), "Sleep at t={t} should be empty");
    }
    assert!(
        render_effect(
            &EffectInput {
                kind: EffectKind::Sleep,
                elapsed: 2.1,
                ..Default::default()
            },
            &fonts,
            target
        )
        .non_empty_pixel_count()
            > 0
    );

    // 说话气泡：0 < t < 1.1
    for &t in &[-0.1, 0.0, 1.1, 1.5] {
        let img = render_effect(
            &EffectInput {
                kind: EffectKind::Meow,
                elapsed: t,
                text: "MEOW!",
                ..Default::default()
            },
            &fonts,
            target,
        );
        assert!(img.is_fully_transparent(), "Meow at t={t} should be empty");
    }

    // 呼噜：0 < t < 2.0，且首尾 0.1s 淡入淡出
    for &t in &[-0.1, 0.0, 2.0, 2.5] {
        let img = render_effect(
            &EffectInput {
                kind: EffectKind::Purr,
                elapsed: t,
                ..Default::default()
            },
            &fonts,
            target,
        );
        assert!(img.is_fully_transparent(), "Purr at t={t} should be empty");
    }
    let purr_edge = render_effect(
        &EffectInput {
            kind: EffectKind::Purr,
            elapsed: 0.03,
            ..Default::default()
        },
        &fonts,
        target,
    );
    let purr_mid = render_effect(
        &EffectInput {
            kind: EffectKind::Purr,
            elapsed: 0.50,
            ..Default::default()
        },
        &fonts,
        target,
    );
    let purr_tail = render_effect(
        &EffectInput {
            kind: EffectKind::Purr,
            elapsed: 1.97,
            ..Default::default()
        },
        &fonts,
        target,
    );
    let sum_alpha =
        |img: &RgbaImage| -> u64 { img.data.chunks_exact(4).map(|p| p[3] as u64).sum() };
    assert!(sum_alpha(&purr_edge) > 0 && sum_alpha(&purr_edge) < sum_alpha(&purr_mid));
    assert!(sum_alpha(&purr_tail) > 0 && sum_alpha(&purr_tail) < sum_alpha(&purr_mid));

    // 晕倒星星：0.8 < t < 2.6
    for &t in &[-0.1, 0.0, 0.8, 2.6, 3.0] {
        let img = render_effect(
            &EffectInput {
                kind: EffectKind::Fall,
                elapsed: t,
                ..Default::default()
            },
            &fonts,
            target,
        );
        assert!(img.is_fully_transparent(), "Fall at t={t} should be empty");
    }
}

#[test]
fn multi_scale_crisp_no_clipping_and_no_black_fringe() {
    let fonts = test_fonts();
    let cases = [
        (
            "left_paw",
            EffectInput {
                kind: EffectKind::LeftPaw,
                elapsed: 0.18,
                ..Default::default()
            },
        ),
        (
            "sleep",
            EffectInput {
                kind: EffectKind::Sleep,
                elapsed: 2.2,
                ..Default::default()
            },
        ),
        (
            "meow_en",
            EffectInput {
                kind: EffectKind::Meow,
                elapsed: 0.35,
                text: "MEOW!",
                loudness: 0.8,
                ..Default::default()
            },
        ),
        (
            "purr",
            EffectInput {
                kind: EffectKind::Purr,
                elapsed: 0.75,
                ..Default::default()
            },
        ),
        (
            "fall",
            EffectInput {
                kind: EffectKind::Fall,
                elapsed: 1.5,
                ..Default::default()
            },
        ),
    ];

    for (name, input) in &cases {
        let mut prev_count = 0usize;
        for &scale in &[1.0f32, 1.5, 2.0] {
            let img = render_effect(input, &fonts, RenderTarget::new(scale));
            assert_eq!(img.width, (CANVAS.0 * scale).round() as u32);
            assert_eq!(img.height, (CANVAS.1 * scale).round() as u32);
            assert_clean_transparent_image(&img, &format!("{name}@{scale}x"));
            let count = img.non_empty_pixel_count();
            assert!(
                count > prev_count,
                "{name}@{scale}x should have more pixels than smaller scale"
            );
            prev_count = count;
        }
    }

    // 检查纯亮色光晕（Fall 星星外圈为 #FAFAF7 + 金黄 #E5B437，无任何黑色元素）的半透明边缘无黑边
    let fall_2x = render_effect(
        &EffectInput {
            kind: EffectKind::Fall,
            elapsed: 1.5,
            accent: Rgb::from_hex(0xE5B437),
            ..Default::default()
        },
        &fonts,
        RenderTarget::new(2.0),
    );
    let straight = fall_2x.to_straight_rgba();
    for px in straight.chunks_exact(4) {
        let a = px[3];
        if (16..=220).contains(&a) {
            // 直通 RGB 应接近光晕白或强调金，不应发黑
            assert!(
                px[0] >= 180 && px[1] >= 140,
                "possible black fringe on Fall edge: straight RGBA={px:?}"
            );
        }
    }

    // 毛线球在 1.0 / 1.5 / 2.0 倍缩放下均无裁切、透明背景、合法预乘
    for &scale in &[1.0f32, 1.5, 2.0] {
        let yarn_img = render_yarn(0.8, scale, YarnStyle::GOLD);
        assert_eq!(yarn_img.width, (64.0 * scale).round() as u32);
        assert_eq!(yarn_img.height, (64.0 * scale).round() as u32);
        assert_clean_transparent_image(&yarn_img, &format!("yarn@{scale}x"));
    }
}

#[test]
fn speech_bubble_cjk_fallback_long_text_and_loudness() {
    let fonts = test_fonts();

    // 验证主字体（DejaVuSans-Bold）命中拉丁，缺中文时自动回退到索引 1 的 NotoSansCJKsc-Bold
    assert_eq!(fonts.resolve_char('M').map(|(idx, _)| idx), Some(0));
    assert_eq!(fonts.resolve_char('喵').map(|(idx, _)| idx), Some(1));

    // 中英文、10 字中文在高低音量与多缩放下均能正常显示且不出界
    let texts = [
        "MEOW!",
        "喵！",
        "汪汪！",
        "今天天气真不错呀喵！",
        "小猫光标特效测试中！",
        "喵! MEOW!",
    ];
    for text in texts {
        for &loudness in &[0.3f32, 0.7, 1.0] {
            for &scale in &[1.0f32, 1.5, 2.0] {
                let img = render_effect(
                    &EffectInput {
                        kind: EffectKind::Meow,
                        elapsed: 0.35,
                        heading: -2.3,
                        anchors: Anchors {
                            head: Vec2::new(104.0, 108.0),
                            ear_top: Vec2::new(104.0, 146.0),
                            paw: Vec2::new(98.0, 62.0),
                        },
                        text,
                        accent: Rgb::default(),
                        loudness,
                    },
                    &fonts,
                    RenderTarget::new(scale),
                );
                assert_clean_transparent_image(
                    &img,
                    &format!("bubble({text}, loud={loudness}, scale={scale})"),
                );
            }
        }
    }

    // 验证气泡大小随音量单调变大
    let span_for = |loudness: f32| -> u32 {
        let img = render_effect(
            &EffectInput {
                kind: EffectKind::Meow,
                elapsed: 0.35,
                text: "MEOW!",
                loudness,
                ..Default::default()
            },
            &fonts,
            RenderTarget::new(2.0),
        );
        let (x0, _, x1, _) = img.opaque_bounds().expect("bubble visible");
        x1 - x0
    };
    let w_quiet = span_for(0.1);
    let w_mid = span_for(0.5);
    let w_loud = span_for(1.0);
    assert!(
        w_quiet < w_mid && w_mid < w_loud,
        "bubble width should grow with loudness: {w_quiet} < {w_mid} < {w_loud}"
    );
}

#[test]
fn deterministic_identical_output_for_same_input() {
    let fonts = test_fonts();
    let input = EffectInput {
        kind: EffectKind::Meow,
        elapsed: 0.35,
        heading: -2.1,
        anchors: Anchors::default(),
        text: "今天天气真不错呀喵！",
        accent: Rgb::from_hex(0xE5B437),
        loudness: 0.85,
    };
    let a = render_effect(&input, &fonts, RenderTarget::new(1.5));
    let b = render_effect(&input, &fonts, RenderTarget::new(1.5));
    assert_eq!(a, b);

    // 毛线球同种子 + 同输入序列 -> 物理状态与渲染像素完全一致
    let run_yarn = || {
        let mut y = Yarn::new();
        y.toss_seeded(300.0, 200.0, 1.5, 42);
        let work = WorkArea::new(0.0, 0.0, 1920.0, 1080.0);
        for i in 0..90 {
            y.step(&YarnInput {
                cursor_x: 100.0 + i as f64 * 2.0,
                cursor_y: 100.0,
                held: false,
                just_pressed: false,
                dt: 1.0 / 60.0,
                scale: 1.5,
                work_area: work,
            });
        }
        (
            y.position(),
            y.velocity(),
            y.spin(),
            y.render(1.5, YarnStyle::RED),
        )
    };
    assert_eq!(run_yarn(), run_yarn());
}

#[test]
fn yarn_stops_and_never_leaves_work_area() {
    let work = WorkArea::new(100.0, 50.0, 900.0, 650.0);
    for &scale in &[1.0, 1.5] {
        let r = YARN_RADIUS * scale;
        let mut yarn = Yarn::new();
        yarn.toss_with_velocity(500.0, 350.0, 1400.0 * scale, -1100.0 * scale, scale);

        let mut stopped = false;
        for _ in 0..600 {
            yarn.step(&YarnInput {
                cursor_x: 0.0,
                cursor_y: 0.0,
                held: false,
                just_pressed: false,
                dt: 1.0 / 60.0,
                scale,
                work_area: work,
            });
            let (x, y) = yarn.position();
            assert!(
                x >= work.left + r - 1e-9
                    && x <= work.right - r + 1e-9
                    && y >= work.top + r - 1e-9
                    && y <= work.bottom - r + 1e-9,
                "yarn escaped work area at scale={scale}: ({x}, {y})"
            );
            if !yarn.is_moving() {
                stopped = true;
                break;
            }
        }
        assert!(stopped, "yarn should eventually stop due to friction");
        assert_eq!(yarn.velocity(), (0.0, 0.0));
    }
}

#[test]
fn yarn_grab_follows_cursor_and_throw_speed_is_capped() {
    let work = WorkArea::new(0.0, 0.0, 1920.0, 1080.0);
    let scale = 1.5;
    let mut yarn = Yarn::new();
    yarn.toss_with_velocity(400.0, 400.0, 0.0, 0.0, scale);

    // 鼠标在球上按下：抓住并跟手
    yarn.step(&YarnInput {
        cursor_x: 405.0,
        cursor_y: 402.0,
        held: true,
        just_pressed: true,
        dt: 1.0 / 60.0,
        scale,
        work_area: work,
    });
    assert!(yarn.is_grabbed());
    assert_eq!(yarn.position(), (405.0, 402.0));

    // 高速甩动鼠标（速度远超上限 1600 * scale = 2400 px/s）
    let mut cx = 405.0;
    for _ in 0..10 {
        cx += 100.0; // 6000 px/s
        yarn.step(&YarnInput {
            cursor_x: cx,
            cursor_y: 402.0,
            held: true,
            just_pressed: false,
            dt: 1.0 / 60.0,
            scale,
            work_area: work,
        });
        assert_eq!(
            yarn.position(),
            (cx, 402.0),
            "grabbed yarn must follow cursor"
        );
    }

    // 松手甩出：速度不得超过上限 1600 * scale
    yarn.step(&YarnInput {
        cursor_x: cx,
        cursor_y: 402.0,
        held: false,
        just_pressed: false,
        dt: 1.0 / 60.0,
        scale,
        work_area: work,
    });
    assert!(!yarn.is_grabbed());
    let (vx, vy) = yarn.velocity();
    let speed = libm::hypot(vx, vy);
    assert!(speed > 500.0 * scale, "released yarn should fly forward");
    assert!(
        speed <= YARN_MAX_THROW_SPEED * scale + 1e-6,
        "throw speed {speed} exceeded cap {}",
        YARN_MAX_THROW_SPEED * scale
    );
}

#[test]
fn yarn_pushed_by_fast_cursor_only() {
    let work = WorkArea::new(0.0, 0.0, 1920.0, 1080.0);
    let mut yarn = Yarn::new();
    yarn.toss_with_velocity(500.0, 500.0, 0.0, 0.0, 1.0);

    // 慢速经过（~180 px/s < 420）：不推动
    yarn.step(&YarnInput {
        cursor_x: 495.0,
        cursor_y: 500.0,
        held: false,
        just_pressed: false,
        dt: 1.0 / 60.0,
        scale: 1.0,
        work_area: work,
    });
    yarn.step(&YarnInput {
        cursor_x: 498.0,
        cursor_y: 500.0,
        held: false,
        just_pressed: false,
        dt: 1.0 / 60.0,
        scale: 1.0,
        work_area: work,
    });
    assert_eq!(
        yarn.velocity(),
        (0.0, 0.0),
        "slow cursor must not push yarn"
    );

    // 快速划过（~1200 px/s > 420）：推动毛线球
    yarn.step(&YarnInput {
        cursor_x: 518.0,
        cursor_y: 500.0,
        held: false,
        just_pressed: false,
        dt: 1.0 / 60.0,
        scale: 1.0,
        work_area: work,
    });
    let (vx, vy) = yarn.velocity();
    assert!(
        libm::hypot(vx, vy) > 200.0,
        "fast cursor pass should push yarn, got vel=({vx}, {vy})"
    );
}

#[test]
fn yarn_physics_consistent_across_frame_intervals() {
    let work = WorkArea::new(0.0, 0.0, 1000.0, 800.0);

    // 场景 1：含碰壁反弹的自由滚动，对比 30Hz / 60Hz / 120Hz 经过 2.0 秒后的位置、速度与旋转
    let sim_bounce = |hz: u32| {
        let dt = 1.0 / (hz as f64);
        let mut yarn = Yarn::new();
        yarn.toss_with_velocity(700.0, 400.0, 900.0, -600.0, 1.0);
        for _ in 0..(hz * 2) {
            yarn.step(&YarnInput {
                cursor_x: 10.0,
                cursor_y: 10.0,
                held: false,
                just_pressed: false,
                dt,
                scale: 1.0,
                work_area: work,
            });
        }
        (yarn.position(), yarn.velocity(), yarn.spin())
    };

    let (p30, v30, s30) = sim_bounce(30);
    let (p60, v60, s60) = sim_bounce(60);
    let (p120, v120, s120) = sim_bounce(120);

    assert!(
        libm::hypot(p30.0 - p60.0, p30.1 - p60.1) < 1.0
            && libm::hypot(p120.0 - p60.0, p120.1 - p60.1) < 1.0,
        "bounce positions diverged across dt: 30Hz={p30:?}, 60Hz={p60:?}, 120Hz={p120:?}"
    );
    assert!(
        libm::hypot(v30.0 - v60.0, v30.1 - v60.1) < 2.0
            && libm::hypot(v120.0 - v60.0, v120.1 - v60.1) < 2.0,
        "bounce velocities diverged across dt: 30Hz={v30:?}, 60Hz={v60:?}, 120Hz={v120:?}"
    );
    assert!(
        (s30 - s60).abs() < 0.05 && (s120 - s60).abs() < 0.05,
        "spin diverged across dt: 30Hz={s30}, 60Hz={s60}, 120Hz={s120}"
    );

    // 场景 2：匀速拖拽 0.25s 后松手，对比 30Hz / 60Hz / 120Hz 的甩出速度
    let sim_drag_release = |hz: u32| {
        let dt = 1.0 / (hz as f64);
        let steps = hz / 4; // 0.25s
        let mut yarn = Yarn::new();
        yarn.toss_with_velocity(300.0, 300.0, 0.0, 0.0, 1.0);
        yarn.grab();
        let mut cx = 300.0;
        let speed = 800.0; // px/s
        for _ in 0..steps {
            cx += speed * dt;
            yarn.step(&YarnInput {
                cursor_x: cx,
                cursor_y: 300.0,
                held: true,
                just_pressed: false,
                dt,
                scale: 1.0,
                work_area: work,
            });
        }
        // 立刻松手（用极小步长仅测释放瞬间速度）
        yarn.step(&YarnInput {
            cursor_x: cx,
            cursor_y: 300.0,
            held: false,
            just_pressed: false,
            dt: 1e-4,
            scale: 1.0,
            work_area: work,
        });
        yarn.velocity().0
    };

    let throw30 = sim_drag_release(30);
    let throw60 = sim_drag_release(60);
    let throw120 = sim_drag_release(120);
    assert!(
        (throw30 - throw60).abs() / throw60 < 0.02 && (throw120 - throw60).abs() / throw60 < 0.02,
        "throw speed diverged across dt: 30Hz={throw30}, 60Hz={throw60}, 120Hz={throw120}"
    );
}

#[test]
fn yarn_rolls_when_hit_unless_held() {
    let mut yarn = Yarn::new();
    yarn.hit(300.0, 0.0);
    assert!(!yarn.is_present() && yarn.velocity() == (0.0, 0.0));
    yarn.toss_with_velocity(500.0, 350.0, 0.0, 0.0, 1.0);
    yarn.hit(300.0, -40.0);
    assert_eq!(yarn.velocity(), (300.0, -40.0));
    yarn.hit(f64::NAN, 0.0);
    assert_eq!(yarn.velocity(), (300.0, -40.0));
    yarn.grab();
    yarn.hit(300.0, 0.0);
    assert_eq!(yarn.velocity(), (0.0, 0.0));
}
