//! 纯内存矢量字体集合与字形路径提取（支持主字体 + 后备字体回退，不访问操作系统字体）。

use std::fmt;
use std::path::Path;
use std::sync::Arc;
use tiny_skia::{Path as SkiaPath, PathBuilder};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// 字体加载错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontError {
    /// 无法解析 TTF/OTF/TTC 字节数据或 face_index 越界。
    InvalidFont(String),
    /// 从文件读取字体失败。
    Io(String),
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFont(msg) => write!(f, "invalid font: {msg}"),
            Self::Io(msg) => write!(f, "font I/O error: {msg}"),
        }
    }
}

impl std::error::Error for FontError {}

/// 单个已验证的矢量字体（支持 `.ttf` / `.otf` / `.ttc`）。
#[derive(Clone, Debug)]
pub struct FontData {
    bytes: Arc<[u8]>,
    face_index: u32,
}

impl FontData {
    /// 从内存字节创建字体，`face_index` 对 `.ttf/.otf` 为 `0`，对 `.ttc` 指定字库索引。
    pub fn from_bytes(bytes: impl Into<Arc<[u8]>>, face_index: u32) -> Result<Self, FontError> {
        let bytes = bytes.into();
        Face::parse(&bytes, face_index)
            .map_err(|e| FontError::InvalidFont(format!("face {face_index}: {e}")))?;
        Ok(Self { bytes, face_index })
    }

    /// 从磁盘路径读取字体字节（仅作便利封装，核心渲染不依赖路径）。
    pub fn from_file<P: AsRef<Path>>(path: P, face_index: u32) -> Result<Self, FontError> {
        let data = std::fs::read(path.as_ref())
            .map_err(|e| FontError::Io(format!("{}: {e}", path.as_ref().display())))?;
        Self::from_bytes(data, face_index)
    }

    fn face(&self) -> Option<Face<'_>> {
        Face::parse(&self.bytes, self.face_index).ok()
    }
}

/// 按优先级排列的字体集合：先查主字体，缺字时依次在后备字体中查找。
#[derive(Clone, Debug, Default)]
pub struct FontSet {
    fonts: Vec<FontData>,
}

impl FontSet {
    pub fn new() -> Self {
        Self { fonts: Vec::new() }
    }

    /// 添加一个字体到回退链末尾（首个添加的为主字体）。
    pub fn with_font(mut self, font: FontData) -> Self {
        self.fonts.push(font);
        self
    }

    pub fn push(&mut self, font: FontData) {
        self.fonts.push(font);
    }

    pub fn is_empty(&self) -> bool {
        self.fonts.is_empty()
    }

    pub fn len(&self) -> usize {
        self.fonts.len()
    }

    /// 查找指定字符命中的字体索引与字形 ID（排除 `.notdef`）。
    pub fn resolve_char(&self, ch: char) -> Option<(usize, GlyphId)> {
        for (idx, font) in self.fonts.iter().enumerate() {
            if let Some(face) = font.face() {
                if let Some(gid) = face.glyph_index(ch) {
                    if gid.0 != 0 {
                        return Some((idx, gid));
                    }
                }
            }
        }
        None
    }

    /// 测量单行文字在逻辑字号 `font_size` 下的视觉宽度（与上游 `GraphicsPath.GetBounds().Width` 一致）。
    pub fn measure_text_width(&self, text: &str, font_size: f32) -> f32 {
        if text.is_empty() || font_size <= 0.0 {
            return 0.0;
        }
        match self.build_centered_text_path(text, font_size) {
            Some(built) => built.width,
            None => 0.0,
        }
    }

    /// 将单行文字转换为以视觉包围盒中心为原点 `(0, 0)`、Y 轴向上的矢量路径。
    pub(crate) fn build_centered_text_path(&self, text: &str, font_size: f32) -> Option<TextPath> {
        if text.is_empty() || font_size <= 0.0 || self.fonts.is_empty() {
            return None;
        }

        let faces: Vec<Face<'_>> = self.fonts.iter().filter_map(FontData::face).collect();
        if faces.is_empty() {
            return None;
        }

        let mut raw_builder = PathBuilder::new();
        let mut cursor_x = 0.0f32;
        let mut prev_font: Option<usize> = None;
        let mut prev_gid: Option<GlyphId> = None;

        for ch in text.chars() {
            let (font_idx, gid) = match find_glyph(&faces, ch) {
                Some(hit) => hit,
                None => (0, GlyphId(0)),
            };
            let face = &faces[font_idx];
            let upem = face.units_per_em().max(1) as f32;
            let scale = font_size / upem;

            // 同字体相邻字形字距微调（kern 表）
            if prev_font == Some(font_idx) {
                if let Some(prev) = prev_gid {
                    if let Some(kern) = kern_advance(face, prev, gid) {
                        cursor_x += (kern as f32) * scale;
                    }
                }
            }

            let mut sink = GlyphPathSink {
                builder: &mut raw_builder,
                offset_x: cursor_x,
                scale,
            };
            let _ = face.outline_glyph(gid, &mut sink);

            let adv = face
                .glyph_hor_advance(gid)
                .map(|a| a as f32 * scale)
                .unwrap_or(font_size * 0.5);
            cursor_x += adv;

            prev_font = Some(font_idx);
            prev_gid = Some(gid);
        }

        let raw_path = raw_builder.finish()?;
        let bounds = raw_path.bounds();
        let width = bounds.width();
        let height = bounds.height();
        if width <= 0.0 || height <= 0.0 {
            return None;
        }

        let center_x = bounds.left() + width * 0.5;
        let center_y = bounds.top() + height * 0.5;
        let centered =
            raw_path.transform(tiny_skia::Transform::from_translate(-center_x, -center_y))?;

        Some(TextPath {
            path: centered,
            width,
            height,
        })
    }
}

pub(crate) struct TextPath {
    pub path: SkiaPath,
    pub width: f32,
    #[allow(dead_code)]
    pub height: f32,
}

fn find_glyph(faces: &[Face<'_>], ch: char) -> Option<(usize, GlyphId)> {
    for (idx, face) in faces.iter().enumerate() {
        if let Some(gid) = face.glyph_index(ch) {
            if gid.0 != 0 {
                return Some((idx, gid));
            }
        }
    }
    None
}

fn kern_advance(face: &Face<'_>, left: GlyphId, right: GlyphId) -> Option<i16> {
    let kern = face.tables().kern?;
    for subtable in kern.subtables {
        if subtable.horizontal && !subtable.variable {
            if let Some(val) = subtable.glyphs_kerning(left, right) {
                return Some(val);
            }
        }
    }
    None
}

struct GlyphPathSink<'a> {
    builder: &'a mut PathBuilder,
    offset_x: f32,
    scale: f32,
}

impl OutlineBuilder for GlyphPathSink<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.builder
            .move_to(self.offset_x + x * self.scale, y * self.scale);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.builder
            .line_to(self.offset_x + x * self.scale, y * self.scale);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.builder.quad_to(
            self.offset_x + x1 * self.scale,
            y1 * self.scale,
            self.offset_x + x * self.scale,
            y * self.scale,
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.builder.cubic_to(
            self.offset_x + x1 * self.scale,
            y1 * self.scale,
            self.offset_x + x2 * self.scale,
            y2 * self.scale,
            self.offset_x + x * self.scale,
            y * self.scale,
        );
    }

    fn close(&mut self) {
        self.builder.close();
    }
}
