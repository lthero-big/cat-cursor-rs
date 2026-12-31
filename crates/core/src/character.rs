use crate::{
    picture::{PictureSpec, Placement},
    quadruped::*,
    reader::{LoadError, Obj},
};
use serde_json::Value;
use std::{cell::RefCell, path::Path};

mod files {
    include!(concat!(env!("OUT_DIR"), "/characters.rs"));
}

/// 现在的角色文件版本。
const SCHEMA_VERSION: u64 = 1;

/// 一个角色：名字、站法和外观。
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub id: String,
    pub name: String,
    /// 说话时气泡里的字。
    pub word: String,
    /// 爱心、星星等特效的颜色。
    pub accent: Rgb,
    pub anchor: Anchor,
    pub look: Look,
}

/// 角色怎么对准鼠标。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// 指针在脚前方多远，骨骼单位。四足角色的前爪落在 33 处。
    pub reach: f32,
    /// 整体大小，1 为标准。
    pub scale: f32,
}

/// 角色的类型和这种类型的外观。
#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Quadruped(Box<QuadrupedSpec>),
    Picture(PictureSpec),
}

impl Character {
    /// 读取一个角色。`file` 只用于错误信息；`image` 按文件名取图片，图片角色才会用到。
    pub fn parse(
        file: &str,
        json: &[u8],
        image: impl FnOnce(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Character, LoadError> {
        let json = json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(json); // 记事本会加的 BOM
        let value: Value = serde_json::from_slice(json).map_err(|e| {
            LoadError::one(file, format!("第 {} 行第 {} 列附近不是正确的 JSON（{e}）", e.line(), e.column()))
        })?;
        let Value::Object(map) = &value else {
            return Err(LoadError::one(file, "最外层应为一组字段 { … }"));
        };
        // 先认版本，免得对新版文件报出一堆不相干的错误
        match map.get("schema_version") {
            None => return Err(LoadError::one(file, "schema_version 缺少这个字段")),
            Some(v) if v.as_u64() != Some(SCHEMA_VERSION) => {
                let text = format!("schema_version 应为 {SCHEMA_VERSION}，实际是 {v}");
                return Err(LoadError::one(file, text));
            }
            _ => {}
        }
        let problems = RefCell::new(Vec::new());
        let o = Obj::new(map, &problems);
        o.num("schema_version", 0.0, f32::MAX);
        let read = o.choice("kind", &[("quadruped", quadruped as ReadLook), ("picture", picture)]);
        if let Some(p) = problems.borrow().first() {
            return Err(LoadError::one(file, p.clone())); // 类型都不对，其余字段无从检查
        }
        let mut image = Some(image);
        let c = Character {
            id: o.text("id"),
            name: o.text("name"),
            word: o.text("word"),
            accent: o.color("accent"),
            anchor: o
                .group("anchor", |o| Anchor { reach: o.num("reach", 0.0, 100.0), scale: o.num("scale", 0.2, 3.0) }),
            look: read(&o, &mut |name: &str| match image.take() {
                Some(f) => f(name),
                None => Err("只能用一张图片".into()),
            }),
        };
        o.finish();
        let problems = problems.into_inner();
        if problems.is_empty() {
            Ok(c)
        } else {
            Err(LoadError { file: file.into(), problems })
        }
    }
}

type ImageSource<'a> = &'a mut dyn FnMut(&str) -> Result<Vec<u8>, String>;
type ReadLook = fn(&Obj, ImageSource) -> Look;

fn quadruped(o: &Obj, _: ImageSource) -> Look {
    let (chub, head) = o.group("body", |o| (o.num("chub", 0.5, 2.0), o.num("head", 0.5, 2.0)));
    let (outline, outline_width) = o.group("outline", |o| (o.color("color"), o.num("width", 0.0, 4.0)));
    Look::Quadruped(Box::new(QuadrupedSpec {
        chub,
        head,
        coat: o.group("coat", |o| Coat {
            pattern: o.choice(
                "pattern",
                &[
                    ("solid", Pattern::Solid),
                    ("tabby", Pattern::Tabby),
                    ("tuxedo", Pattern::Tuxedo),
                    ("patches", Pattern::Patches),
                    ("points", Pattern::Points),
                    ("spots", Pattern::Spots),
                ],
            ),
            fur: o.color("fur"),
            fur2: o.color("fur2"),
            socks: o.maybe_color("socks"),
            blaze: o.flag("blaze"),
        }),
        eyes: o.group("eyes", |o| EyeSpec {
            color: o.color("color"),
            pupil: o.color("pupil"),
            pupil_size: o.num("pupil_size", 0.0, 1.0),
            size: o.num("size", 0.3, 2.0),
        }),
        ears: o.group("ears", |o| Ears {
            shape: o.choice(
                "shape",
                &[
                    ("pointed", EarShape::Pointed),
                    ("long", EarShape::Long),
                    ("round", EarShape::Round),
                    ("floppy", EarShape::Floppy),
                ],
            ),
            size: o.num("size", 0.2, 2.0),
            inner: o.maybe_color("inner"),
            both_marked: o.flag("both_marked"),
        }),
        muzzle: o.maybe_group("muzzle", |o| Muzzle {
            base_radius: o.num("base_radius", 1.0, 18.0),
            length: o.num("length", 0.0, 40.0),
            tip_radius: o.num("tip_radius", 0.5, 18.0),
            drop: o.num("drop", -10.0, 20.0),
            blend: o.num("blend", 0.0, 10.0),
            color: o.maybe_color("color"),
        }),
        nose: o.maybe_group("nose", |o| Nose {
            reach: o.num("reach", 0.5, 2.5),
            drop: o.num("drop", -1.0, 1.0),
            width: o.num("width", 0.01, 0.6),
            height: o.num("height", 0.01, 0.6),
            color: o.color("color"),
        }),
        tail: o.group("tail", |o| {
            if o.choice("shape", &[("long", true), ("puff", false)]) {
                Tail::Long { length: o.num("length", 0.1, 2.0), fluff: o.num("fluff", 0.2, 4.0) }
            } else {
                Tail::Puff { size: o.num("size", 0.1, 3.0), white: o.flag("white") }
            }
        }),
        outline,
        outline_width,
        accessory: o.maybe_group("accessory", |o| Accessory {
            kind: o.choice(
                "kind",
                &[("collar", AccessoryKind::Collar), ("bow", AccessoryKind::Bow), ("santa", AccessoryKind::Santa)],
            ),
            color: o.color("color"),
        }),
    }))
}

fn picture(o: &Obj, image: ImageSource) -> Look {
    let (outline, outline_width) = o.group("outline", |o| (o.color("color"), o.num("width", 0.0, 4.0)));
    let (png, placement) = o.group("picture", |o| {
        let file = o.text("file");
        let mut png = Vec::new();
        if file.contains(['/', '\\', ':']) || file.starts_with('.') {
            o.problem("file", "只能写文件名，图片要和角色文件放在一起");
        } else if !file.is_empty() {
            match image(&file) {
                Ok(b) if b.starts_with(b"\x89PNG\r\n\x1a\n") => png = b,
                Ok(_) => o.problem("file", format!("应为 PNG 图片，{file} 不是")),
                Err(e) => o.problem("file", format!("读不到图片 {file}（{e}）")),
            }
        }
        let placement = o.choice("placement", &[("centered", Placement::Centered), ("standing", Placement::Standing)]);
        (png, placement)
    });
    Look::Picture(PictureSpec { png, placement, outline, outline_width })
}

/// 内置角色，按文件名排序。
pub fn builtins() -> Vec<Character> {
    let find = |name: &str| files::FILES.iter().find(|f| f.0 == name).map(|f| f.1.to_vec());
    files::FILES
        .iter()
        .filter(|f| f.0.ends_with(".json"))
        .map(|f| Character::parse(f.0, f.1, |n| find(n).ok_or("没有这个文件".into())))
        .collect::<Result<_, _>>()
        .unwrap_or_else(|e| panic!("{e}")) // 内置文件由测试保证正确
}

/// 读取一个目录里的全部角色文件，按文件名排序。坏文件只报告，不影响其他角色。
pub fn load_dir(dir: &Path) -> std::io::Result<(Vec<Character>, Vec<LoadError>)> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<Result<_, _>>()?;
    paths.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")));
    paths.sort();
    let (mut good, mut bad) = (Vec::<Character>::new(), Vec::new());
    for p in paths {
        let file = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let read = std::fs::read(&p).map_err(|e| LoadError::one(&file, format!("读不了文件（{e}）")));
        let image = |n: &str| std::fs::read(dir.join(n)).map_err(|e| e.to_string());
        match read.and_then(|b| Character::parse(&file, &b, image)) {
            Ok(c) if good.iter().any(|g| g.id == c.id) => {
                bad.push(LoadError::one(&file, format!("id \"{}\" 与另一个角色重复", c.id)))
            }
            Ok(c) => good.push(c),
            Err(e) => bad.push(e),
        }
    }
    Ok((good, bad))
}
