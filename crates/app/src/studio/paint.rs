use super::*;
use cat_effects::{FontData, FontSet};
use std::collections::HashMap;
use tiny_skia::{FillRule, FilterQuality, Paint, PathBuilder, PixmapPaint, Stroke, Transform};
pub const INK: u32 = 0x362f2c;
pub const MUTED: u32 = 0x786b63;
pub const RED: u32 = BRAND;
pub const PALE: u32 = 0xffeee3;
pub const EDGE: u32 = 0xe9e1da;
pub const PAPER: u32 = 0xfcfaf6;
pub const WHITE: u32 = 0xffffff;
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}
pub struct Canvas {
    base: Pixmap,
    frame: Pixmap,
    scale: f32,
    font: FontSet,
    bold: FontSet,
    gpu: cat_render::Offscreen,
    icons: HashMap<String, Pixmap>,
    pub hits: Vec<(Rect, Action)>,
}
fn font(bold: bool) -> Result<FontSet, String> {
    let mut fonts = FontSet::new();
    let dir =
        std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    for (path, index) in [
        (dir.join(if bold { "msyhbd.ttc" } else { "msyh.ttc" }), 0),
        (dir.join("simsun.ttc"), 0),
        (
            std::path::PathBuf::from(if bold {
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"
            } else {
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"
            }),
            2,
        ),
    ] {
        if let Ok(f) = FontData::from_file(path, index) {
            fonts.push(f);
            return Ok(fonts);
        }
    }
    Err("未找到中文字体，请安装简体中文字体".into())
}
fn paint(c: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255);
    p
}
impl Canvas {
    pub fn new(scale: f32) -> Result<Self, String> {
        let base = Pixmap::new((960. * scale).round() as u32, (640. * scale).round() as u32).ok_or("窗口尺寸无效")?;
        Ok(Self {
            frame: base.clone(),
            base,
            scale,
            font: font(false)?,
            bold: font(true)?,
            gpu: cat_render::Offscreen::new()?,
            icons: HashMap::new(),
            hits: vec![],
        })
    }
    pub fn resize(&mut self, scale: f32) -> bool {
        if (self.scale - scale).abs() < 0.001 {
            return false;
        }
        let Some(base) = Pixmap::new((960. * scale).round() as u32, (640. * scale).round() as u32) else {
            return false;
        };
        self.scale = scale;
        self.frame = base.clone();
        self.base = base;
        true
    }
    pub fn hit(&mut self, x: i32, y: i32, w: i32, h: i32, a: Action) {
        self.hits.push((Rect { x, y, w, h }, a))
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, c: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (l, t, b, f, r) = (x as f32, y as f32, (y + h) as f32, (x + w) as f32, r.min(w / 2).min(h / 2) as f32);
        let mut p = PathBuilder::new();
        p.move_to(l + r, t);
        p.line_to(f - r, t);
        p.quad_to(f, t, f, t + r);
        p.line_to(f, b - r);
        p.quad_to(f, b, f - r, b);
        p.line_to(l + r, b);
        p.quad_to(l, b, l, b - r);
        p.line_to(l, t + r);
        p.quad_to(l, t, l + r, t);
        p.close();
        self.base.fill_path(
            &p.finish().unwrap(),
            &paint(c),
            FillRule::Winding,
            Transform::from_scale(self.scale, self.scale),
            None,
        )
    }
    pub fn panel(&mut self, x: i32, y: i32, w: i32, h: i32, on: bool) {
        let z = if on { 2 } else { 1 };
        self.rect(x, y, w, h, 13, if on { RED } else { EDGE });
        self.rect(x + z, y + z, w - z * 2, h - z * 2, 13 - z, if on { PALE } else { WHITE })
    }
    pub fn dot(&mut self, x: i32, y: i32, r: i32, c: u32) {
        let p = PathBuilder::from_circle(x as f32, y as f32, r as f32).unwrap();
        self.base.fill_path(&p, &paint(c), FillRule::Winding, Transform::from_scale(self.scale, self.scale), None)
    }
    pub fn line(&mut self, pts: &[(i32, i32)], c: u32) {
        let mut p = PathBuilder::new();
        p.move_to(pts[0].0 as f32, pts[0].1 as f32);
        for &(x, y) in &pts[1..] {
            p.line_to(x as f32, y as f32)
        }
        self.base.stroke_path(
            &p.finish().unwrap(),
            &paint(c),
            &Stroke { width: 1.8, ..Default::default() },
            Transform::from_scale(self.scale, self.scale),
            None,
        )
    }
    pub fn text(&mut self, x: i32, y: i32, s: &str, n: i32, c: u32, b: bool) {
        // Negative x denotes centred alignment.
        let font = if b { &self.bold } else { &self.font };
        if let Some(t) = font.build_centered_text_path(s, n as f32) {
            let x = if x < 0 { -x as f32 } else { x as f32 + t.width / 2. };
            let k = self.scale;
            self.base.fill_path(
                &t.path,
                &paint(c),
                FillRule::Winding,
                Transform::from_row(k, 0., 0., -k, x * k, y as f32 * k),
                None,
            )
        }
    }
    pub fn button(&mut self, x: i32, y: i32, w: i32, s: &str, a: Action, on: bool) {
        self.panel(x, y, w, 34, false);
        if on {
            self.rect(x, y, w, 34, 11, RED)
        }
        self.text(-x - w / 2, y + 17, s, 14, if on { WHITE } else { INK }, true);
        self.hit(x, y, w, 34, a)
    }
    pub fn check(&mut self, x: i32, y: i32) {
        self.dot(x, y, 10, RED);
        self.line(&[(x - 4, y), (x - 1, y + 3), (x + 5, y - 4)], WHITE)
    }
    fn render(&self, c: &Character, o: &Outfit, t: f32, heading: f32, scale: f32) -> Option<Pixmap> {
        let state = cat_core::State::still(cat_core::Act::Idle, t, heading, 1.6);
        let (mut img, _) = self.gpu.dressed(c, o, Wardrobe::builtin(), &state, scale).ok()?;
        let (w, h) = img.dimensions();
        let (mut l, mut r, mut u, mut b) = (w, 0, h, 0);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let a = p[3] as u16;
            if a > 4 {
                l = l.min(x);
                r = r.max(x);
                u = u.min(y);
                b = b.max(y)
            }
            for ch in &mut p.0[..3] {
                *ch = ((*ch as u16 * a) / 255) as u8
            }
        }
        if l >= r || u >= b {
            return None;
        }
        let img = image::imageops::crop_imm(&img, l, u, r - l + 1, b - u + 1).to_image();
        let size = tiny_skia::IntSize::from_wh(img.width(), img.height())?;
        Pixmap::from_vec(img.into_raw(), size)
    }
    pub fn icon(&mut self, c: &Character, o: &Outfit, x: i32, y: i32, w: i32, h: i32) {
        let key = format!("{}-{}-{:?}", c.id, w > 70, o);
        if !self.icons.contains_key(&key) {
            if self.icons.len() > 100 {
                self.icons.clear()
            }
            if let Some(p) = self.render(c, o, 0.6, if w > 70 { -1.15 } else { -0.68 }, 1.35) {
                self.icons.insert(key.clone(), p);
            }
        }
        if let Some(p) = self.icons.get(&key) {
            blit(&mut self.base, p, self.scale, x, y, w, h)
        }
    }
    pub fn animate(&mut self, c: &Character, o: &Outfit, time: f32) -> &Pixmap {
        self.frame.data_mut().copy_from_slice(self.base.data());
        if let Some(p) = self.render(c, o, time, -0.69, self.scale.max(1.25)) {
            blit(&mut self.frame, &p, self.scale, 168, 310, 222, 182)
        }
        &self.frame
    }
}
fn blit(dst: &mut Pixmap, p: &Pixmap, k: f32, x: i32, y: i32, w: i32, h: i32) {
    let (a, b) = (p.width() as f32, p.height() as f32);
    let s = k * (w as f32 / a).min(h as f32 / b);
    let tr = Transform::from_row(s, 0., 0., s, x as f32 * k - a * s / 2., y as f32 * k - b * s / 2.);
    dst.draw_pixmap(0, 0, p.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, tr, None)
}
