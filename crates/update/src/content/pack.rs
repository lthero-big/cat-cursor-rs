//! 长度前缀的只读记录，不解压、不把包里的路径交给文件系统。
use super::*;
use cat_core::{Character, Garment, Wardrobe};
use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

pub(super) const LIMIT: usize = 8 << 20;
const COUNT: usize = 256;
const IMAGE: usize = 1 << 20;
const JSON: usize = 64 << 10;

pub struct Catalog {
    pub version: Version,
    pub characters: Vec<Character>,
    pub wardrobe: Wardrobe,
}

impl Catalog {
    /// 存档中的角色已移除时临时显示第一个内置角色，不改存档。
    pub fn selected(&self, id: &str) -> &Character {
        self.characters.iter().find(|c| c.id == id).unwrap_or(&self.characters[0])
    }
}

fn invalid(e: impl ToString) -> Error {
    Error::BadManifest(e.to_string())
}

fn field<'a>(input: &mut &'a [u8], max: usize) -> Result<&'a [u8]> {
    let n = u32::from_le_bytes(input.split_off(..4).ok_or(Error::Corrupt)?.try_into().unwrap()) as usize;
    if n == 0 || n > max {
        return Err(Error::Corrupt);
    }
    input.split_off(..n).ok_or(Error::Corrupt)
}

fn check_name(name: &str) -> Result<usize> {
    let (dir, file) = name.split_once('/').ok_or(Error::Corrupt)?;
    if name.len() > 128
        || file.starts_with('.')
        || file.contains("..")
        || !file.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(invalid(name));
    }
    match (dir, file.rsplit_once('.')) {
        ("characters" | "outfits", Some((_, "json"))) => Ok(JSON),
        ("characters", Some((_, "png"))) => Ok(IMAGE),
        _ => Err(invalid(name)),
    }
}

pub fn decode(data: &[u8], version: Version, builtin: Version) -> Result<Catalog> {
    decode_with_base(data, version, builtin, cat_core::builtins(), Wardrobe::builtin())
}

/// 校验并合并到给定的内置目录。包内每件服装不得重于同部位最复杂的内置服装，
/// 且合并后任意角色穿满全套都不能超过渲染图元上限 `MAX_PRIMS`。
pub(super) fn decode_with_base(
    mut data: &[u8],
    version: Version,
    builtin: Version,
    mut characters: Vec<Character>,
    base_wardrobe: &Wardrobe,
) -> Result<Catalog> {
    if data.is_empty() || data.len() > LIMIT {
        return Err(Error::Corrupt);
    }
    let mut entries = BTreeMap::new();
    while !data.is_empty() {
        let path = std::str::from_utf8(field(&mut data, 128)?).map_err(invalid)?;
        let bytes = field(&mut data, check_name(path)?)?;
        if entries.len() >= COUNT || entries.insert(path, bytes).is_some() {
            return Err(invalid(path));
        }
    }
    let mut wardrobe = base_wardrobe.clone();
    let mut ids = HashSet::new();
    let mut images = HashSet::new();
    let mut image_bytes = 0;
    for (&path, &bytes) in &entries {
        if path.ends_with(".png") {
            continue;
        }
        if path.starts_with("outfits/") {
            let g = Garment::parse(path, bytes).map_err(invalid)?;
            let drapes = g.shapes.iter().filter(|s| matches!(s, cat_core::Shape::Drape { .. })).count();
            let coats = g.shapes.iter().filter(|s| matches!(s, cat_core::Shape::Coat { .. })).count();
            let hoods = g.shapes.iter().filter(|s| matches!(s, cat_core::Shape::Hood { .. })).count();
            if drapes > 1 || coats > 1 || hoods > 1 {
                return Err(invalid(format!(
                    "{} 含 drape={drapes}/coat={coats}/hood={hoods}，单件同类扩展形状上限为 1",
                    g.id
                )));
            }
            let slot_limit = base_wardrobe.max_slot_cost(g.slot);
            if g.cost() > slot_limit {
                return Err(invalid(format!(
                    "{} 占 {} 段，超过 {} 部位内置上限 {}",
                    g.id,
                    g.cost(),
                    g.slot.key(),
                    slot_limit
                )));
            }
            if !ids.insert(g.id.clone()) {
                return Err(invalid(g.id));
            }
            wardrobe.overlay(g, version > builtin);
        } else {
            let c = Character::parse(path, bytes, |file| {
                let key = format!("characters/{file}");
                let png = entries.get(key.as_str()).filter(|_| file.ends_with(".png")).ok_or("缺失 PNG")?;
                image_bytes += png.len();
                if image_bytes > LIMIT {
                    return Err("引用图片总量超限".into());
                }
                if images.insert(key) {
                    let mut reader = image::ImageReader::with_format(Cursor::new(png), image::ImageFormat::Png);
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(1024);
                    limits.max_image_height = Some(1024);
                    limits.max_alloc = Some(16 << 20);
                    reader.limits(limits);
                    reader.decode().map_err(|e| e.to_string())?;
                }
                Ok(png.to_vec())
            })
            .map_err(invalid)?;
            if !ids.insert(c.id.clone()) {
                return Err(invalid(c.id));
            }
            match characters.iter_mut().find(|old| old.id == c.id) {
                Some(old) if version > builtin => *old = c,
                None => characters.push(c),
                _ => {}
            }
        }
    }
    if entries.len() != ids.len() + images.len() {
        return Err(invalid("存在未引用图片"));
    }
    for g in wardrobe.items() {
        if let Some(req) = &g.requires {
            if let Some(def_id) = req.default.as_deref() {
                if !wardrobe.get(def_id).is_some_and(|target| target.slot == req.slot) {
                    return Err(invalid(format!(
                        "{} 的 requires.default \"{}\" 不存在或不属于 {} 部位",
                        g.id,
                        def_id,
                        req.slot.key()
                    )));
                }
            }
        }
    }
    const MAX_BARE_PRIMS: usize = 44;
    for c in &characters {
        let bare = c.bare_prims();
        if bare > MAX_BARE_PRIMS {
            return Err(invalid(format!("{} 裸身共 {} 段，超过上限 {MAX_BARE_PRIMS}", c.id, bare)));
        }
        let total = c.max_prims(&wardrobe);
        if total > cat_core::quadruped::MAX_PRIMS {
            return Err(invalid(format!(
                "{} 穿满后共 {} 段，超过上限 {}",
                c.id,
                total,
                cat_core::quadruped::MAX_PRIMS
            )));
        }
    }
    Ok(Catalog { characters, wardrobe, version })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        for f in [name.as_bytes(), data] {
            out.extend((f.len() as u32).to_le_bytes());
            out.extend(f);
        }
        out
    }

    #[test]
    fn rejects_garment_heavier_than_builtin_slot_max() {
        // 构造只有简单头饰的衣柜（cap 占 7 段），则 13 段的 santa-hat 即使小于 Slot::Head.budget() (15) 也要被拒绝。
        let mut base = Wardrobe::default();
        let cap = Wardrobe::builtin().get("cap").unwrap().clone();
        assert_eq!(cap.cost(), 7);
        base.overlay(cap, true);
        let heavy_hat = include_str!("../../../core/outfits/11-santa-hat.json").replace("santa-hat", "heavy-hat");
        let data = entry("outfits/heavy.json", heavy_hat.as_bytes());
        let err = decode_with_base(&data, Version(1, 0, 0), BUILTIN, cat_core::builtins(), &base)
            .err()
            .expect("超过同部位内置上限的服装应在加载时拒绝");
        assert!(matches!(err, Error::BadManifest(msg) if msg.contains("部位内置上限")));
    }
}

/// 打包工具只读两个平坦目录，拒绝链接和其他条目。
pub fn pack(root: &Path) -> Result<Vec<u8>> {
    let mut paths = BTreeMap::new();
    for dir in fs::read_dir(root)? {
        let dir = dir?;
        let kind = dir.file_name().into_string().map_err(|_| Error::Corrupt)?;
        if !dir.file_type()?.is_dir() || !matches!(kind.as_str(), "characters" | "outfits") {
            return Err(invalid(kind));
        }
        for entry in fs::read_dir(dir.path())? {
            let entry = entry?;
            if !entry.file_type()?.is_file() || paths.len() >= COUNT {
                return Err(Error::Corrupt);
            }
            let name = format!("{kind}/{}", entry.file_name().to_string_lossy());
            paths.insert(name, entry.path());
        }
    }
    let mut data = Vec::new();
    for (name, path) in paths {
        let limit = check_name(&name)?;
        let mut bytes = Vec::new();
        File::open(path)?.take(limit as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > limit || data.len() + 8 + name.len() + bytes.len() > LIMIT {
            return Err(invalid(name));
        }
        for field in [name.as_bytes(), &bytes] {
            data.extend((field.len() as u32).to_le_bytes());
            data.extend(field);
        }
    }
    Ok(data)
}
