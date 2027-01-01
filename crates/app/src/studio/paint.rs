use super::*;
use cat_effects::FontSet;
use std::collections::HashMap;
use tiny_skia::{
    FillRule, FilterQuality, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pattern, PixmapPaint, Point,
    SpreadMode, Stroke, Transform,
};
pub const INK: u32 = 0x362f2c;
pub const MUTED: u32 = 0x786b63;
pub const RED: u32 = BRAND;
pub const PALE: u32 = 0xffeee3;
pub const EDGE: u32 = 0xe9e1da;
pub const PAPER: u32 = 0xfcfaf6;
pub const WHITE: u32 = 0xffffff;
/// 服装图片的底色，比白色深一点，白色服装才看得清。
pub const TILE: u32 = 0xf6f1eb;
/// 预览里会动的部分：左、上、宽、高。
const STAGE: [f32; 4] = [57., 219., 222., 182.];
/// 服装卡片上图片的大小。
pub const CARD: (i32, i32) = (108, 102);
/// 部位标签上小图的边长。
pub const TAB: i32 = 38;
#[derive(Clone, Copy, Debug)]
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
    stage: Pixmap,
    icons: HashMap<String, Pixmap>,
    /// 动作卡片静止态缩略图缓存（仅在角色、服装、描边或缩放变化时重新生成）。
    pub move_thumbs: HashMap<(String, String, u32, Option<u32>, cat_core::IdleMove), Pixmap>,
    doll: Character,
    /// 每件服装在图片里的位置：中心和高度，单位是角色画布。
    crops: HashMap<String, [f32; 3]>,
    pub garments: HashMap<(String, Vec<u32>), [Pixmap; 2]>,
    pub hits: Vec<(Rect, Action)>,
}
use wardrobe::rgb;
fn font(bold: bool) -> Result<FontSet, String> {
    crate::fonts::ui_font(bold)
}
/// 试衣用的素色猫，只用来衬托服装。
fn doll() -> Character {
    let mut c = cat_core::builtins().into_iter().find(|c| c.id == "marmalade").expect("内置角色里有橘猫");
    if let Look::Quadruped(s) = &mut c.look {
        s.coat.pattern = cat_core::quadruped::Pattern::Solid;
        (s.coat.fur, s.coat.fur2) = (rgb(0xe0d8ce), rgb(0xe0d8ce));
        s.ears.inner = Some(rgb(0xd2c8bd));
        (s.eyes.color, s.eyes.pupil) = (rgb(0xf6f2ec), rgb(0xa79c92));
    }
    c
}
/// 从哪边看这个部位最清楚。
fn heading(slot: Slot) -> f32 {
    match slot {
        Slot::Body => -0.3,
        Slot::Back => 0.35,
        Slot::Feet => -0.6,
        _ => -1.15,
    }
}
/// 圆角矩形，上面和下面的圆角可以不同。
fn rounded([l, t, w, h]: [f32; 4], top: f32, bottom: f32) -> Path {
    let (r, b, m) = (l + w, t + h, w.min(h) / 2.);
    let (u, d) = (top.min(m), bottom.min(m));
    let mut p = PathBuilder::new();
    p.move_to(l + u, t);
    p.line_to(r - u, t);
    p.quad_to(r, t, r, t + u);
    p.line_to(r, b - d);
    p.quad_to(r, b, r - d, b);
    p.line_to(l + d, b);
    p.quad_to(l, b, l, b - d);
    p.line_to(l, t + u);
    p.quad_to(l, t, l + u, t);
    p.close();
    p.finish().unwrap()
}
fn paint(c: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255);
    p
}
impl Canvas {
    pub fn new(scale: f32, gpu: cat_render::Offscreen) -> Result<Self, String> {
        let base = Pixmap::new((960. * scale).round() as u32, (640. * scale).round() as u32).ok_or("窗口尺寸无效")?;
        Ok(Self {
            frame: base.clone(),
            stage: stage(scale)?,
            base,
            scale,
            font: font(false)?,
            bold: font(true)?,
            gpu,
            icons: HashMap::new(),
            move_thumbs: HashMap::new(),
            doll: doll(),
            crops: HashMap::new(),
            garments: HashMap::new(),
            hits: vec![],
        })
    }
    pub fn gpu(&self) -> &cat_render::Offscreen {
        &self.gpu
    }
    /// 换一个显卡设备，图片都重新画。
    pub fn replace_gpu(&mut self, gpu: cat_render::Offscreen) {
        self.gpu = gpu;
        self.icons.clear();
        self.move_thumbs.clear();
        self.crops.clear();
        self.garments.clear();
    }
    pub fn resize(&mut self, scale: f32) -> bool {
        if (self.scale - scale).abs() < 0.001 {
            return false;
        }
        let base = Pixmap::new((960. * scale).round() as u32, (640. * scale).round() as u32);
        let (Some(base), Ok(stage)) = (base, stage(scale)) else { return false };
        self.stage = stage;
        self.move_thumbs.clear();
        self.garments.clear();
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
        let p = rounded([x, y, w, h].map(|v| v as f32), r as f32, r as f32);
        self.base.fill_path(&p, &paint(c), FillRule::Winding, Transform::from_scale(self.scale, self.scale), None)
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
    pub fn fill(&mut self, pts: impl Iterator<Item = (f32, f32)>, c: u32) {
        let mut p = PathBuilder::new();
        for (i, (x, y)) in pts.enumerate() {
            if i == 0 {
                p.move_to(x, y)
            } else {
                p.line_to(x, y)
            }
        }
        p.close();
        let ts = Transform::from_scale(self.scale, self.scale);
        self.base.fill_path(&p.finish().unwrap(), &paint(c), FillRule::Winding, ts, None)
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
    pub fn width(&self, s: &str, n: i32) -> i32 {
        self.font.measure_text_width(s, n as f32).ceil() as i32
    }
    pub fn measure(&self, s: &str, n: i32, bold: bool) -> f32 {
        if bold { &self.bold } else { &self.font }.measure_text_width(s, n as f32)
    }
    /// 左对齐文字，超过宽度 `w` 时自动缩小字号，避免在高缩放下截断。
    pub fn text_fit(&mut self, x: i32, y: i32, w: i32, s: &str, n: i32, c: u32, b: bool) {
        let wide = self.measure(s, n, b);
        let size = if wide > w as f32 { ((n as f32 * w as f32 / wide).floor() as i32).max(10) } else { n };
        self.text(x, y, s, size, c, b)
    }
    /// 居中的文字，太长时缩小到 `w` 以内。
    pub fn label(&mut self, x: i32, y: i32, w: i32, s: &str, n: i32, c: u32) {
        let wide = self.bold.measure_text_width(s, n as f32);
        self.text(-x, y, s, if wide > w as f32 { (n as f32 * w as f32 / wide) as i32 } else { n }, c, true)
    }
    /// 从左到右或从上到下的渐变，`stops` 为颜色和透明度，间隔相等。
    pub fn gradient(&mut self, x: i32, y: i32, w: i32, h: i32, down: bool, stops: &[(u32, u8)]) {
        let [l, t, w, h] = [x, y, w, h].map(|v| v as f32);
        let last = (stops.len() - 1) as f32;
        let stops = stops.iter().enumerate().map(|(i, &(c, a))| {
            let [r, g, b] = [16, 8, 0].map(|s| (c >> s) as u8);
            GradientStop::new(i as f32 / last, tiny_skia::Color::from_rgba8(r, g, b, a))
        });
        let end = if down { Point::from_xy(l, t + h) } else { Point::from_xy(l + w, t) };
        let from = Point::from_xy(l, t);
        let Some(shader) = LinearGradient::new(from, end, stops.collect(), SpreadMode::Pad, Transform::identity())
        else {
            return;
        };
        let ts = Transform::from_scale(self.scale, self.scale);
        let path = rounded([l, t, w, h], 6., 6.);
        self.base.fill_path(&path, &Paint { shader, ..Default::default() }, FillRule::Winding, ts, None)
    }
    /// 盖住 `y` 以上滚出去的内容，也不再响应点击。
    pub fn cover(&mut self, x: i32, y: i32) {
        self.rect(x, 0, 960 - x, y, 0, PAPER);
        self.hits.retain_mut(|(r, _)| {
            let cut = (y - r.y).max(0);
            r.y += cut;
            r.h -= cut;
            r.h > 0
        })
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
    /// 没穿时的标记。
    pub fn none(&mut self, x: i32, y: i32, r: i32) {
        let k = (r as f32 * 0.7) as i32;
        let circle = PathBuilder::from_circle(x as f32, y as f32, r as f32).unwrap();
        let stroke = Stroke { width: 1.8, ..Default::default() };
        let ts = Transform::from_scale(self.scale, self.scale);
        self.base.stroke_path(&circle, &paint(0xb5a79b), &stroke, ts, None);
        self.line(&[(x - k, y + k), (x + k, y - k)], 0xb5a79b)
    }
    /// 服装图片。`tab` 为部位标签上的小图，否则是卡片上的大图。
    pub fn garment(&mut self, g: &Garment, colors: &[u32], x: i32, y: i32, tab: bool) {
        let key = (g.id.clone(), colors.to_vec());
        if !self.garments.contains_key(&key) {
            // 拖动取色时每种颜色都会生成一份
            if self.garments.len() > 80 {
                self.garments.clear()
            }
            let Some(images) = self.photograph(g, colors) else { return };
            self.garments.insert(key.clone(), images);
        }
        let Some(p) = self.garments.get(&key).map(|v| &v[tab as usize]) else { return };
        let [l, t] = [x, y].map(|v| (v as f32 * self.scale).round());
        let ts = Transform::from_translate(l, t);
        let shader = Pattern::new(p.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1., ts);
        let r = 12. * self.scale;
        let path = rounded([l, t, p.width() as f32, p.height() as f32], r, if tab { r } else { 0. });
        let paint = Paint { shader, ..Default::default() };
        self.base.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None)
    }
    /// 给试衣猫穿上这一件，裁出服装附近，返回卡片和标签两种大小。
    fn photograph(&mut self, g: &Garment, colors: &[u32]) -> Option<[Pixmap; 2]> {
        let state = cat_core::State::still(cat_core::Act::Idle, 0.6, heading(g.slot), 1.6);
        let shoot = |colors: Option<&[u32]>, scale: f32| {
            let mut o = Outfit::default();
            if let Some(v) = colors {
                o.set(g.slot, Some(Worn { item: g.id.clone(), colors: v.iter().map(|&c| rgb(c)).collect() }))
            }
            self.gpu.dressed(&self.doll, &o, Wardrobe::builtin(), &state, scale).ok().map(|v| v.0)
        };
        let [cx, cy, high] = match self.crops.get(&g.id) {
            Some(v) => *v,
            None => {
                // 与没穿时逐点比较，变了的地方就是服装。用反差大的颜色，白色服装也能认出来
                let (bare, worn) = (shoot(None, 1.)?, shoot(Some(&[0xff00ff, 0x00c0ff]), 1.)?);
                let mut b = [f32::MAX, f32::MAX, 0., 0.];
                for ((x, y, p), q) in worn.enumerate_pixels().zip(bare.pixels()) {
                    if (0..4).any(|i| p[i].abs_diff(q[i]) > 60) {
                        let (x, y) = (x as f32, y as f32);
                        b = [b[0].min(x), b[1].min(y), b[2].max(x + 1.), b[3].max(y + 1.)]
                    }
                }
                if b[2] <= b[0] {
                    return None;
                }
                let ratio = CARD.0 as f32 / CARD.1 as f32;
                let high = ((b[3] - b[1]).max((b[2] - b[0]) / ratio) * 1.25).max(40.);
                let v = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2., high];
                self.crops.insert(g.id.clone(), v);
                v
            }
        };
        let [w, h] = [CARD.0, CARD.1].map(|v| (v as f32 * self.scale).round());
        let zoom = (h / high).clamp(1., 6.);
        let art = pixmap(shoot(Some(colors), zoom)?)?;
        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        let mut card = Pixmap::new(w as u32, h as u32)?;
        card.fill(color(TILE));
        let k = h / high / zoom;
        let ts = Transform::from_row(k, 0., 0., k, w / 2. - cx * k * zoom, h / 2. - cy * k * zoom);
        card.draw_pixmap(0, 0, art.as_ref(), &paint, ts, None);
        // 先缩小一半再取样，小图不会有锯齿
        let mut half = Pixmap::new((w / 2.).ceil() as u32, (h / 2.).ceil() as u32)?;
        half.draw_pixmap(0, 0, card.as_ref(), &paint, Transform::from_scale(0.5, 0.5), None);
        let side = (TAB as f32 * self.scale).round();
        let mut tab = Pixmap::new(side as u32, side as u32)?;
        tab.fill(color(TILE));
        let k = side / (h / 2.);
        let ts = Transform::from_row(k, 0., 0., k, (side - w / 2. * k) / 2., 0.);
        tab.draw_pixmap(0, 0, half.as_ref(), &paint, ts, None);
        Some([card, tab])
    }
    fn render(
        &self,
        c: &Character,
        o: &Outfit,
        t: f32,
        heading: f32,
        scale: f32,
        outline: Option<(f32, Option<[f32; 3]>)>,
    ) -> Option<Pixmap> {
        let state = cat_core::State::still(cat_core::Act::Idle, t, heading, 1.6);
        let adjusted = outline.map(|(width, color)| {
            let mut ch = c.clone();
            if let Look::Quadruped(s) = &mut ch.look {
                s.outline_width *= width.clamp(0.0, 2.0);
                if let Some(rgb) = color {
                    s.outline = rgb;
                }
            }
            ch
        });
        let c = adjusted.as_ref().unwrap_or(c);
        let (img, _) = self.gpu.dressed(c, o, Wardrobe::builtin(), &state, scale).ok()?;
        let (w, h) = img.dimensions();
        let (mut l, mut r, mut u, mut b) = (w, 0, h, 0);
        for (x, y, p) in img.enumerate_pixels() {
            if p[3] > 4 {
                l = l.min(x);
                r = r.max(x);
                u = u.min(y);
                b = b.max(y)
            }
        }
        if l >= r || u >= b {
            return None;
        }
        pixmap(image::imageops::crop_imm(&img, l, u, r - l + 1, b - u + 1).to_image())
    }
    pub fn track(&mut self, style: cat_settings::Track, x: i32, y: i32) {
        use crate::prints::*;
        let k = self.scale;
        let image = Stamp {
            seconds: 1,
            shape: Shape::Cat,
            style,
            scale: 2. * k,
            angle: 0.,
            at: [0; 2],
            strength: 1.,
            speck: true,
        }
        .bitmap(0);
        blit(&mut self.base, &image, [x as f32 * k, y as f32 * k], [52. * k, 52. * k]);
    }
    pub fn toy(&mut self, index: usize, x: i32, y: i32) {
        use cat_effects::{render_toy_icon, ToyKind};
        static TOYS: [std::sync::OnceLock<Pixmap>; 4] = [const { std::sync::OnceLock::new() }; 4];
        let image = TOYS[index].get_or_init(|| {
            let img = render_toy_icon(ToyKind::ALL[index]);
            let size = tiny_skia::IntSize::from_wh(img.width, img.height).unwrap();
            Pixmap::from_vec(img.data, size).unwrap()
        });
        let k = self.scale;
        blit(&mut self.base, image, [x as f32 * k, y as f32 * k], [49. * k, 39. * k])
    }
    pub fn icon(&mut self, c: &Character, o: &Outfit, x: i32, y: i32, w: i32, h: i32) {
        let key = format!("{}-{}-{:?}", c.id, w > 70, o);
        if !self.icons.contains_key(&key) {
            if self.icons.len() > 100 {
                self.icons.clear()
            }
            if let Some(p) = self.render(c, o, 0.6, if w > 70 { -1.15 } else { -0.68 }, 1.35, None) {
                self.icons.insert(key.clone(), p);
            }
        }
        if let Some(p) = self.icons.get(&key) {
            let k = self.scale;
            blit(&mut self.base, p, [x as f32 * k, y as f32 * k], [w as f32 * k, h as f32 * k])
        }
    }
    /// 动作卡片的画面区背景与地面影子（固定构图，跳起或趴下时高度变化清晰可见）。
    pub fn move_stage_bg(&mut self, r: Rect, top_r: i32, shadow: bool) {
        draw_move_stage_bg(&mut self.base, self.scale, r, top_r, shadow, actions::TOP);
    }
    /// 动作卡片静止时展示的代表帧，带缓存，不增加静止时的 CPU/显卡开销。
    pub fn move_thumb(
        &mut self,
        c: &Character,
        o: &Outfit,
        outline: (f32, Option<[f32; 3]>),
        m: cat_core::IdleMove,
        r: Rect,
        top_r: i32,
    ) {
        let outline_hex = outline.1.map(wardrobe::hex);
        let key = (c.id.clone(), format!("{o:?}"), (outline.0 * 100.).round() as u32, outline_hex, m);
        if !self.move_thumbs.contains_key(&key) {
            if self.move_thumbs.len() > 80 {
                self.move_thumbs.clear();
            }
            if let Some(img) =
                self.render_move_frame(c, o, outline, Some(m), m.spec().preview_at, self.scale.max(1.0))
            {
                self.move_thumbs.insert(key.clone(), img);
            }
        }
        draw_move_stage_bg(&mut self.base, self.scale, r, top_r, !matches!(c.look, Look::Picture(_)), actions::TOP);
        if let Some(img) = self.move_thumbs.get(&key) {
            draw_move_frame(&mut self.base, self.scale, r, img, actions::TOP);
        }
    }
    fn render_move_frame(
        &self,
        c: &Character,
        o: &Outfit,
        outline: (f32, Option<[f32; 3]>),
        m: Option<cat_core::IdleMove>,
        t: f32,
        scale: f32,
    ) -> Option<Pixmap> {
        let state = match m {
            Some(mv) if t < mv.duration() => cat_core::State::still_idle_move(mv, t, -0.85),
            _ => cat_core::State::still(cat_core::Act::Idle, 0.6, -0.85, 1.6),
        };
        let adjusted = {
            let mut ch = c.clone();
            if let Look::Quadruped(s) = &mut ch.look {
                s.outline_width *= outline.0.clamp(0.0, 2.0);
                if let Some(rgb) = outline.1 {
                    s.outline = rgb;
                }
            }
            ch
        };
        let (img, _) = self.gpu.dressed(&adjusted, o, Wardrobe::builtin(), &state, scale).ok()?;
        let (w, h) = img.dimensions();
        // 固定取景框（核心画布 x: 12..228, y: 24..184），让蹦跳、扑跃和趴下的位移真实呈现。
        let l = (12. * scale).round().clamp(0., (w.saturating_sub(1)) as f32) as u32;
        let u = (24. * scale).round().clamp(0., (h.saturating_sub(1)) as f32) as u32;
        let cw = (216. * scale).round().max(1.) as u32;
        let ch = (160. * scale).round().max(1.) as u32;
        let cw = cw.min(w.saturating_sub(l)).max(1);
        let ch = ch.min(h.saturating_sub(u)).max(1);
        pixmap(image::imageops::crop_imm(&img, l, u, cw, ch).to_image())
    }
    /// 画出预览里的角色。平时只返回这一小块和它的位置；`full` 或动作卡片播放时返回整个窗口。
    pub fn animate(
        &mut self,
        c: &Character,
        o: &Outfit,
        outline: (f32, Option<[f32; 3]>),
        time: f32,
        active_move: Option<(cat_core::IdleMove, Rect, i32, f32)>,
        full: bool,
    ) -> (i32, i32, &Pixmap) {
        let [x, y] = [STAGE[0], STAGE[1]].map(|v| (v * self.scale).round() as i32);
        let copy = PixmapPaint { blend_mode: tiny_skia::BlendMode::Source, ..Default::default() };
        self.stage.draw_pixmap(-x, -y, self.base.as_ref(), &copy, Transform::identity(), None);
        if let Some(p) = self.render(c, o, time, -0.69, self.scale.max(1.25), Some(outline)) {
            let at = [168. * self.scale - x as f32, 310. * self.scale - y as f32];
            blit(&mut self.stage, &p, at, [STAGE[2] * self.scale, STAGE[3] * self.scale])
        }
        if !full && active_move.is_none() {
            return (x, y, &self.stage);
        }
        if full {
            self.frame.data_mut().copy_from_slice(self.base.data());
        }
        self.frame.draw_pixmap(x, y, self.stage.as_ref(), &copy, Transform::identity(), None);
        if let Some((mv, rect, top_r, mt)) = active_move {
            draw_move_stage_bg(
                &mut self.frame,
                self.scale,
                rect,
                top_r,
                !matches!(c.look, Look::Picture(_)),
                actions::TOP,
            );
            if let Some(img) = self.render_move_frame(c, o, outline, Some(mv), mt, self.scale.max(1.0)) {
                draw_move_frame(&mut self.frame, self.scale, rect, &img, actions::TOP);
            }
        }
        (0, 0, &self.frame)
    }
}
fn stage(scale: f32) -> Result<Pixmap, String> {
    let [w, h] = [STAGE[2], STAGE[3]].map(|v| (v * scale).ceil() as u32 + 1);
    Pixmap::new(w, h).ok_or("窗口尺寸无效".into())
}
fn color(c: u32) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255)
}
/// 预乘透明度，变成 tiny-skia 用的格式。
fn pixmap(mut img: image::RgbaImage) -> Option<Pixmap> {
    for p in img.pixels_mut() {
        let a = p[3] as u16;
        for ch in &mut p.0[..3] {
            *ch = ((*ch as u16 * a) / 255) as u8
        }
    }
    let size = tiny_skia::IntSize::from_wh(img.width(), img.height())?;
    Pixmap::from_vec(img.into_raw(), size)
}
/// 等比缩放到 `size` 以内，中心放在 `at`，单位是像素。
fn blit(dst: &mut Pixmap, p: &Pixmap, at: [f32; 2], size: [f32; 2]) {
    let (a, b) = (p.width() as f32, p.height() as f32);
    let s = (size[0] / a).min(size[1] / b);
    let tr = Transform::from_row(s, 0., 0., s, at[0] - a * s / 2., at[1] - b * s / 2.);
    dst.draw_pixmap(0, 0, p.as_ref(), &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() }, tr, None)
}
fn clip_mask(w: u32, h: u32, scale: f32, r: Rect, top_clip: i32) -> Option<tiny_skia::Mask> {
    let top = r.y.max(top_clip);
    let bottom = (r.y + r.h).min(640);
    if bottom <= top || r.w <= 0 {
        return None;
    }
    let mut mask = tiny_skia::Mask::new(w, h)?;
    let path = rounded([r.x as f32, top as f32, r.w as f32, (bottom - top) as f32], 0., 0.);
    mask.fill_path(&path, FillRule::Winding, false, Transform::from_scale(scale, scale));
    Some(mask)
}
fn draw_move_stage_bg(dst: &mut Pixmap, scale: f32, r: Rect, top_r: i32, shadow: bool, top_clip: i32) {
    let Some(mask) = clip_mask(dst.width(), dst.height(), scale, r, top_clip) else { return };
    let ts = Transform::from_scale(scale, scale);
    let path = rounded([r.x as f32, r.y as f32, r.w as f32, r.h as f32], top_r as f32, 0.);
    dst.fill_path(&path, &paint(TILE), FillRule::Winding, ts, Some(&mask));
    if shadow {
        let cx = r.x as f32 + r.w as f32 * 0.5;
        let cy = r.y as f32 + r.h as f32 * (138. / 160.);
        let mut pb = PathBuilder::new();
        for i in 0..32 {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 32.).sin_cos();
            let (px, py) = (cx + 28. * c, cy + 4.5 * s);
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        pb.close();
        if let Some(el) = pb.finish() {
            dst.fill_path(&el, &paint(0xe9dfd4), FillRule::Winding, ts, Some(&mask));
        }
    }
}
fn draw_move_frame(dst: &mut Pixmap, scale: f32, r: Rect, img: &Pixmap, top_clip: i32) {
    let Some(mask) = clip_mask(dst.width(), dst.height(), scale, r, top_clip) else { return };
    let (a, b) = (img.width() as f32, img.height() as f32);
    let (rw, rh) = (r.w as f32 * scale, r.h as f32 * scale);
    let s = (rw / a).min(rh / b);
    let at_x = (r.x as f32 + r.w as f32 * 0.5) * scale;
    let at_y = (r.y as f32 + r.h as f32 * 0.5) * scale;
    let tr = Transform::from_row(s, 0., 0., s, at_x - a * s / 2., at_y - b * s / 2.);
    dst.draw_pixmap(
        0,
        0,
        img.as_ref(),
        &PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() },
        tr,
        Some(&mask),
    );
}
