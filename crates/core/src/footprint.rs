//! 脚印样式：脚印形状（[`FootprintShape`]）与地面类型外观（[`TrackSurface`]）。
//!
//! 现有全部内置脚印与内容包共享同一套数据格式和校验规则。

use crate::reader::{self, LoadError, Obj};
use serde_json::Value;
use std::sync::{Arc, OnceLock};

mod files {
    include!(concat!(env!("OUT_DIR"), "/footprints.rs"));
}

const SCHEMA_VERSION: u64 = 1;
const MAX_MARKS: usize = 24;
const MAX_POLY_POINTS: usize = 16;
const MAX_LAYERS: usize = 6;
const MAX_SPECKS: usize = 6;

/// 单个脚印图案的几何元素（坐标以脚掌中心为原点）。
#[derive(Clone, Debug, PartialEq)]
pub enum FootprintMark {
    Oval {
        center: [f32; 2],
        radii: [f32; 2],
    },
    Polygon(Vec<[f32; 2]>),
}

/// 一只脚掌的矢量印记和尺寸倍率。
#[derive(Clone, Debug, PartialEq)]
pub struct PawStamp {
    pub size: f32,
    pub marks: Vec<FootprintMark>,
}

/// 一种脚印形状：前爪（或默认）印记，以及可选的后爪印记（如兔子长后脚）。
#[derive(Clone, Debug, PartialEq)]
pub struct FootprintShape {
    pub id: String,
    pub front: Arc<PawStamp>,
    pub rear: Option<Arc<PawStamp>>,
}

impl FootprintShape {
    pub fn paw(&self, rear: bool) -> &Arc<PawStamp> {
        if rear {
            self.rear.as_ref().unwrap_or(&self.front)
        } else {
            &self.front
        }
    }
}

/// 地面类型的单层绘制参数（缩放、纵向偏移、RGBA 颜色）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackLayer {
    pub scale: f32,
    pub dy: f32,
    pub color: [u8; 4],
}

/// 一种地面类型（雪地、湿、泥，或内容包新增地面）。
#[derive(Clone, Debug, PartialEq)]
pub struct TrackSurface {
    pub id: String,
    pub name: String,
    pub default_seconds: u8,
    pub layers: Vec<TrackLayer>,
    /// 干燥收缩档数（1 表示只栅格化一次，最多 8 档以控制 CPU/内存预算）。
    pub dry_steps: u8,
    /// 每档干燥缩放递减量（默认 0.045）。
    pub dry_shrink: f32,
    /// 可选飞溅泥点 `[cx, cy, radius]`。
    pub specks: Vec<[f32; 3]>,
    /// 每隔几步出现一次飞溅点（0 表示不画）。
    pub speck_every: u8,
    /// 每步衰减的初始浓度（泥印用 0.012，其他为 0）。
    pub fade_per_step: f32,
    /// 最低初始浓度（默认 1.0，泥印为 0.42）。
    pub min_strength: f32,
}

/// `footprints/*.json` 里的单个条目：形状或地面类型。
#[derive(Clone, Debug, PartialEq)]
pub enum FootprintItem {
    Shape(FootprintShape),
    Surface(Arc<TrackSurface>),
}

impl FootprintItem {
    pub fn parse(file: &str, json: &[u8]) -> Result<Self, LoadError> {
        let value = reader::document(file, json, SCHEMA_VERSION)?;
        reader::read(file, &value, |o| match o.choice("kind", &[("shape", 0u8), ("surface", 1)]) {
            0 => Self::Shape(parse_shape(o)),
            _ => Self::Surface(Arc::new(parse_surface(o))),
        })
    }
}

fn parse_paw(o: &Obj) -> PawStamp {
    let size = o.num_or("size", 0.25, 2.0, 1.0);
    let marks = o.list("marks", |o| match o.choice("type", &[("oval", 0u8), ("polygon", 1)]) {
        0 => FootprintMark::Oval {
            center: o.nums("center", -12.0, 12.0),
            radii: o.nums("radii", 0.1, 10.0),
        },
        _ => {
            let mut pts = Vec::new();
            if let Some(v) = o.req_value("points") {
                match v.as_array() {
                    Some(arr) if (3..=MAX_POLY_POINTS).contains(&arr.len()) => {
                        for (i, item) in arr.iter().enumerate() {
                            match item.as_array().filter(|a| a.len() == 2) {
                                Some(pair) => {
                                    let mut xy = [0.0f32; 2];
                                    for (j, coord) in pair.iter().enumerate() {
                                        match coord.as_f64().map(|x| x as f32) {
                                            Some(x) if x.is_finite() && (-12.0..=12.0).contains(&x) => xy[j] = x,
                                            _ => o.problem(
                                                &format!("points[{i}][{j}]"),
                                                "应为 -12 到 12 之间的数字",
                                            ),
                                        }
                                    }
                                    pts.push(xy);
                                }
                                None => o.problem(&format!("points[{i}]"), "应为 [x, y] 坐标"),
                            }
                        }
                    }
                    _ => o.problem("points", format!("应为 3 到 {MAX_POLY_POINTS} 个顶点")),
                }
            }
            FootprintMark::Polygon(pts)
        }
    });
    if marks.len() > MAX_MARKS {
        o.problem("marks", format!("最多 {MAX_MARKS} 个图案元素"));
    }
    PawStamp { size, marks }
}

fn parse_shape(o: &Obj) -> FootprintShape {
    let id = o.id_text("id");
    let front = Arc::new(o.group("front", parse_paw));
    let rear = o.maybe_group("rear", parse_paw).map(Arc::new);
    FootprintShape { id, front, rear }
}

fn parse_surface(o: &Obj) -> TrackSurface {
    let id = o.id_text("id");
    if id == "off" {
        o.problem("id", "不能使用保留名 \"off\"");
    }
    let name = o.text("name");
    let default_seconds = o.num_or("default_seconds", 2.0, 30.0, 8.0);
    if default_seconds.fract() != 0.0 {
        o.problem("default_seconds", "应为整数");
    }
    let dry_steps = o.num_or("dry_steps", 1.0, 8.0, 1.0);
    if dry_steps.fract() != 0.0 {
        o.problem("dry_steps", "应为 1 到 8 之间的整数");
    }
    let dry_shrink = o.num_or("dry_shrink", 0.0, 0.08, 0.045);
    let speck_every = o.num_or("speck_every", 0.0, 20.0, 0.0);
    if speck_every.fract() != 0.0 {
        o.problem("speck_every", "应为整数");
    }
    let fade_per_step = o.num_or("fade_per_step", 0.0, 0.05, 0.0);
    let min_strength = o.num_or("min_strength", 0.2, 1.0, 1.0);
    let mut specks = Vec::new();
    if let Some(v) = o.opt_value("specks") {
        match v.as_array() {
            Some(arr) if arr.len() <= MAX_SPECKS => {
                for (i, item) in arr.iter().enumerate() {
                    match item.as_array().filter(|a| a.len() == 3) {
                        Some(triple) => {
                            let parse_c = |idx: usize, min: f32, max: f32| match triple[idx].as_f64().map(|x| x as f32) {
                                Some(x) if x.is_finite() && (min..=max).contains(&x) => x,
                                _ => {
                                    o.problem(&format!("specks[{i}][{idx}]"), format!("应为 {min} 到 {max} 之间的数字"));
                                    min
                                }
                            };
                            specks.push([parse_c(0, -12.0, 12.0), parse_c(1, -12.0, 12.0), parse_c(2, 0.2, 3.0)]);
                        }
                        None => o.problem(&format!("specks[{i}]"), "应为 [x, y, radius]"),
                    }
                }
            }
            _ => o.problem("specks", format!("最多 {MAX_SPECKS} 个飞溅点")),
        }
    }
    let layers = o.list("layers", |o| {
        let scale = o.num("scale", 0.2, 1.6);
        let dy = o.num_or("dy", -4.0, 4.0, 0.0);
        let [r, g, b] = o.parse_rgb_u8("color");
        let alpha = o.num("alpha", 1.0, 255.0);
        if alpha.fract() != 0.0 {
            o.problem("alpha", "应为 1 到 255 之间的整数");
        }
        TrackLayer { scale, dy, color: [r, g, b, alpha as u8] }
    });
    if layers.len() > MAX_LAYERS {
        o.problem("layers", format!("最多 {MAX_LAYERS} 层"));
    }
    TrackSurface {
        id,
        name,
        default_seconds: default_seconds as u8,
        layers,
        dry_steps: dry_steps as u8,
        dry_shrink,
        specks,
        speck_every: speck_every as u8,
        fade_per_step,
        min_strength,
    }
}

/// 脚印形状与地面样式库（内置 + 内容包增量）。
#[derive(Clone, Debug, Default)]
pub struct FootprintLibrary {
    shapes: Vec<FootprintShape>,
    surfaces: Vec<Arc<TrackSurface>>,
}

impl FootprintLibrary {
    pub fn builtin() -> &'static FootprintLibrary {
        static ALL: OnceLock<FootprintLibrary> = OnceLock::new();
        ALL.get_or_init(|| {
            let mut lib = FootprintLibrary::default();
            for (file, json) in files::FILES {
                let item = FootprintItem::parse(file, json).unwrap_or_else(|e| panic!("{e}"));
                match item {
                    FootprintItem::Shape(s) => {
                        assert!(lib.shape(&s.id).is_none(), "重复的内置脚印形状 {}", s.id);
                        lib.shapes.push(s);
                    }
                    FootprintItem::Surface(s) => {
                        assert!(lib.surface(&s.id).is_none(), "重复的内置脚印地面 {}", s.id);
                        lib.surfaces.push(s);
                    }
                }
            }
            lib
        })
    }

    pub fn overlay(&mut self, item: FootprintItem, newer: bool) {
        match item {
            FootprintItem::Shape(shape) => match self.shapes.iter_mut().find(|old| old.id == shape.id) {
                Some(old) if newer => *old = shape,
                None => self.shapes.push(shape),
                _ => {}
            },
            FootprintItem::Surface(surface) => match self.surfaces.iter_mut().find(|old| old.id == surface.id) {
                Some(old) if newer => *old = surface,
                None => self.surfaces.push(surface),
                _ => {}
            },
        }
    }

    pub fn shapes(&self) -> &[FootprintShape] {
        &self.shapes
    }

    pub fn shape(&self, id: &str) -> Option<&FootprintShape> {
        self.shapes.iter().find(|s| s.id == id)
    }

    /// 找不到指定形状时回退到 `"cat"`（或首个形状），不崩溃。
    pub fn paw_for(&self, shape_id: &str, rear: bool) -> (String, Arc<PawStamp>) {
        let shape = self
            .shape(shape_id)
            .or_else(|| self.shape("cat"))
            .unwrap_or(&self.shapes[0]);
        let key = if rear && shape.rear.is_some() { format!("{}:rear", shape.id) } else { shape.id.clone() };
        (key, shape.paw(rear).clone())
    }

    pub fn surfaces(&self) -> &[Arc<TrackSurface>] {
        &self.surfaces
    }

    pub fn surface(&self, id: &str) -> Option<&Arc<TrackSurface>> {
        self.surfaces.iter().find(|s| s.id == id)
    }

    pub fn has_surface(&self, id: &str) -> bool {
        self.surface(id).is_some()
    }
}

/// 解析鞋履对应的默认鞋底脚印形状 ID。
pub fn sole_shape_for_footwear(garment_id: &str) -> &'static str {
    match garment_id {
        "sneakers" => "sole-sneakers",
        "rain-boots" => "sole-rain-boots",
        _ => "sole-boots",
    }
}

/// 帮助检查 JSON 值是否为非空数组（仅内部测试使用）。
#[allow(dead_code)]
fn _keep_value_import(_: &Value) {}
