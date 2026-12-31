//! 特效模块的基础类型定义（独立于 `crates/core`，便于并行开发与对接）。

use std::fmt;
use std::io;
use std::path::Path;

/// 画布逻辑尺寸（240 × 220，Y 轴向上），与上游 `Rig.CanvasW / CanvasH` 一致。
pub const CANVAS: (f32, f32) = (240.0, 220.0);

/// 角色脚下原点在画布上的逻辑坐标，与上游 `Rig.OriginX / OriginY` 一致。
pub const ORIGIN: (f32, f32) = (120.0, 58.0);

/// 默认强调色（上游黑猫默认 `accent = "E5B437"`）。
pub const DEFAULT_ACCENT: Rgb = Rgb::from_hex(0xE5B437);

/// 上游统一光晕白色（`Style.Rgb("FAFAF7")`）。
pub const HALO_WHITE: Rgb = Rgb::from_hex(0xFAFAF7);

/// 二维逻辑坐标（画布坐标系下 Y 轴向上）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl From<(f32, f32)> for Vec2 {
    fn from((x, y): (f32, f32)) -> Self {
        Self { x, y }
    }
}

/// sRGB 颜色（不透明，0..=255）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn from_hex(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
        }
    }
}

impl Default for Rgb {
    fn default() -> Self {
        DEFAULT_ACCENT
    }
}

/// 角色骨骼投影到画布上的关键锚点，字段命名与 `RigFrame` 对齐。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchors {
    /// 头部中心坐标。
    pub head: Vec2,
    /// 最高耳尖坐标（主要使用 `ear_top.y`）。
    pub ear_top: Vec2,
    /// 落爪点坐标（用于点击痕迹定位）。
    pub paw: Vec2,
}

impl Default for Anchors {
    fn default() -> Self {
        Self {
            head: Vec2::new(104.0, 108.0),
            ear_top: Vec2::new(104.0, 146.0),
            paw: Vec2::new(98.0, 62.0),
        }
    }
}

/// 角色周围可触发的特效种类。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EffectKind {
    #[default]
    None,
    LeftPaw,
    RightPaw,
    BothPaws,
    Sleep,
    Meow,
    Purr,
    Fall,
}

impl EffectKind {
    /// 有限时长特效的建议总时长（秒），与上游 `Acts.Duration` 一致；循环特效返回 `None`。
    pub const fn duration(self) -> Option<f32> {
        match self {
            Self::LeftPaw | Self::RightPaw => Some(0.42),
            Self::BothPaws => Some(0.5),
            Self::Meow => Some(1.1),
            Self::Purr => Some(2.0),
            Self::Fall => Some(2.6),
            Self::None | Self::Sleep => None,
        }
    }

    pub const fn is_tap(self) -> bool {
        matches!(self, Self::LeftPaw | Self::RightPaw | Self::BothPaws)
    }
}

/// 单帧角色特效渲染输入。
#[derive(Clone, Debug, PartialEq)]
pub struct EffectInput<'a> {
    /// 特效种类。
    pub kind: EffectKind,
    /// 特效已播放时间（秒）。
    pub elapsed: f32,
    /// 角色朝向（弧度，0 为向右，-PI/2 为朝向屏幕前）。
    pub heading: f32,
    /// 头部、耳尖、落爪点在画布上的逻辑坐标（Y 向上）。
    pub anchors: Anchors,
    /// 说话气泡文字（支持中英文）。
    pub text: &'a str,
    /// 强调色（用于爱心、星星）。
    pub accent: Rgb,
    /// 音量（0.0..=1.0，决定说话气泡基础大小，默认 0.7）。
    pub loudness: f32,
}

impl Default for EffectInput<'static> {
    fn default() -> Self {
        Self {
            kind: EffectKind::None,
            elapsed: 0.0,
            heading: -2.3,
            anchors: Anchors::default(),
            text: "MEOW!",
            accent: DEFAULT_ACCENT,
            loudness: 0.7,
        }
    }
}

/// 渲染目标参数（缩放、视口偏移与可选像素尺寸）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderTarget {
    /// 每逻辑画布单位对应的像素数（例如 1.0、1.5、2.0）。
    pub scale: f32,
    /// 输出图像左下角对应的画布逻辑坐标 `(ox, oy)`，默认 `(0, 0)`。
    pub offset: Vec2,
    /// 可选显式像素尺寸 `(width, height)`；为 `None` 时按 `round(CANVAS * scale)` 计算。
    pub size: Option<(u32, u32)>,
}

impl RenderTarget {
    pub const fn new(scale: f32) -> Self {
        Self {
            scale,
            offset: Vec2::new(0.0, 0.0),
            size: None,
        }
    }

    pub const fn with_offset(mut self, ox: f32, oy: f32) -> Self {
        self.offset = Vec2::new(ox, oy);
        self
    }

    pub const fn with_size(mut self, width: u32, height: u32) -> Self {
        self.size = Some((width, height));
        self
    }

    pub fn resolved_dimensions(&self) -> (u32, u32) {
        let s = if self.scale.is_finite() && self.scale > 0.0 {
            self.scale
        } else {
            1.0
        };
        match self.size {
            Some((w, h)) => (w.max(1), h.max(1)),
            None => (
                (CANVAS.0 * s).round().max(1.0) as u32,
                (CANVAS.1 * s).round().max(1.0) as u32,
            ),
        }
    }
}

impl Default for RenderTarget {
    fn default() -> Self {
        Self::new(1.0)
    }
}

/// 预乘 Alpha 的 RGBA8888 图像缓冲（顶行优先，透明背景为 `[0, 0, 0, 0]`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    /// 长度为 `width * height * 4`，每像素 `[r_premul, g_premul, b_premul, a]`。
    pub data: Vec<u8>,
}

impl RgbaImage {
    pub fn transparent(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            data: vec![0u8; (w as usize) * (h as usize) * 4],
        }
    }

    /// 读取 `(x, y)` 处预乘 RGBA 像素。
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        [
            self.data[idx],
            self.data[idx + 1],
            self.data[idx + 2],
            self.data[idx + 3],
        ]
    }

    /// 统计 Alpha > 0 的非透明像素数量。
    pub fn non_empty_pixel_count(&self) -> usize {
        self.data.chunks_exact(4).filter(|px| px[3] > 0).count()
    }

    /// 是否完全空白（所有通道均为 0）。
    pub fn is_fully_transparent(&self) -> bool {
        self.data.iter().all(|&b| b == 0)
    }

    /// 检查图像是否严格满足预乘 Alpha 约束（每个像素 `r, g, b <= a`）。
    pub fn is_valid_premultiplied(&self) -> bool {
        self.data
            .chunks_exact(4)
            .all(|px| px[0] <= px[3] && px[1] <= px[3] && px[2] <= px[3])
    }

    /// 计算所有非透明像素的紧致包围盒 `(min_x, min_y, max_x, max_y)`（含端点）。
    pub fn opaque_bounds(&self) -> Option<(u32, u32, u32, u32)> {
        let mut min_x = u32::MAX;
        let mut min_y = u32::MAX;
        let mut max_x = 0u32;
        let mut max_y = 0u32;
        let mut found = false;
        for y in 0..self.height {
            for x in 0..self.width {
                if self.pixel(x, y)[3] > 0 {
                    found = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        found.then_some((min_x, min_y, max_x, max_y))
    }

    /// 转为直通（unpremultiplied）RGBA8888 字节流，供标准 PNG 编码使用。
    pub fn to_straight_rgba(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.data.len()];
        for (src, dst) in self.data.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
            let a = src[3];
            if a == 0 {
                continue;
            }
            if a == 255 {
                dst.copy_from_slice(src);
            } else {
                let af = a as f32 / 255.0;
                dst[0] = ((src[0] as f32 / af).round()).clamp(0.0, 255.0) as u8;
                dst[1] = ((src[1] as f32 / af).round()).clamp(0.0, 255.0) as u8;
                dst[2] = ((src[2] as f32 / af).round()).clamp(0.0, 255.0) as u8;
                dst[3] = a;
            }
        }
        out
    }

    /// 编码为标准透明 PNG 字节。
    pub fn encode_png(&self) -> Result<Vec<u8>, PngError> {
        let mut buf = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut buf, self.width, self.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header()?;
            let straight = self.to_straight_rgba();
            writer.write_image_data(&straight)?;
        }
        Ok(buf)
    }

    /// 保存为 PNG 文件。
    pub fn save_png<P: AsRef<Path>>(&self, path: P) -> Result<(), PngError> {
        let bytes = self.encode_png()?;
        std::fs::write(path, bytes)?;
        Ok(())
    }
}

/// PNG 导出错误。
#[derive(Debug)]
pub enum PngError {
    Io(io::Error),
    Encode(png::EncodingError),
}

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Encode(e) => write!(f, "PNG encode error: {e}"),
        }
    }
}

impl std::error::Error for PngError {}

impl From<io::Error> for PngError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<png::EncodingError> for PngError {
    fn from(err: png::EncodingError) -> Self {
        Self::Encode(err)
    }
}
