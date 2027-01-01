//! 长度前缀的只读记录，不解压、不把包里的路径交给文件系统。
//! 各类内容通过 [`ContentKind`] 分发读取与校验，便于后续扩展新目录（套装、声音、玩具、脚印等）。
use super::*;
use cat_core::{Character, Garment, IdleMove, MoveLibrary, Wardrobe};
use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;

pub(super) const LIMIT: usize = 8 << 20;
const COUNT: usize = 256;
const IMAGE: usize = 1 << 20;
const JSON: usize = 64 << 10;

/// 内容包支持的顶层目录类型；后续新增内容类型只需在这里登记目录、扩展名和对应加载函数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ContentKind {
    Characters,
    Outfits,
    Moves,
}

impl ContentKind {
    fn from_dir(dir: &str) -> Option<Self> {
        match dir {
            "characters" => Some(Self::Characters),
            "outfits" => Some(Self::Outfits),
            "moves" => Some(Self::Moves),
            _ => None,
        }
    }

    fn file_limit(self, ext: &str) -> Option<usize> {
        match (self, ext) {
            (Self::Characters | Self::Outfits | Self::Moves, "json") => Some(JSON),
            (Self::Characters, "png") => Some(IMAGE),
            _ => None,
        }
    }
}

pub struct Catalog {
    pub version: Version,
    pub characters: Vec<Character>,
    pub wardrobe: Wardrobe,
    pub moves: MoveLibrary,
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

fn check_name(name: &str) -> Result<(ContentKind, usize)> {
    let (dir, file) = name.split_once('/').ok_or(Error::Corrupt)?;
    if name.len() > 128
        || file.starts_with('.')
        || file.contains("..")
        || !file.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return Err(invalid(name));
    }
    let kind = ContentKind::from_dir(dir).ok_or_else(|| invalid(name))?;
    let (_, ext) = file.rsplit_once('.').ok_or_else(|| invalid(name))?;
    let limit = kind.file_limit(ext).ok_or_else(|| invalid(name))?;
    Ok((kind, limit))
}

pub fn decode(data: &[u8], version: Version, builtin: Version) -> Result<Catalog> {
    decode_with_base(data, version, builtin, cat_core::builtins(), Wardrobe::builtin(), MoveLibrary::builtin())
}

/// 校验并合并到给定的内置目录。
/// - 包内每件服装不得重于同部位最复杂的内置服装，且合并后任意角色穿满全套都不能超过渲染图元上限 `MAX_PRIMS`。
/// - 包内每个闲置小动作经 `IdleMove::parse` 校验版本、字段、时长、曲线与物理边界，并按 id 合并。
pub(super) fn decode_with_base(
    mut data: &[u8],
    version: Version,
    builtin: Version,
    mut characters: Vec<Character>,
    base_wardrobe: &Wardrobe,
    base_moves: &MoveLibrary,
) -> Result<Catalog> {
    if data.is_empty() || data.len() > LIMIT {
        return Err(Error::Corrupt);
    }
    let mut by_kind: BTreeMap<ContentKind, BTreeMap<&str, &[u8]>> = BTreeMap::new();
    let mut total_entries = 0usize;
    while !data.is_empty() {
        let path = std::str::from_utf8(field(&mut data, 128)?).map_err(invalid)?;
        let (kind, limit) = check_name(path)?;
        let bytes = field(&mut data, limit)?;
        if total_entries >= COUNT || by_kind.entry(kind).or_default().insert(path, bytes).is_some() {
            return Err(invalid(path));
        }
        total_entries += 1;
    }

    let replace = version > builtin;
    let mut wardrobe = base_wardrobe.clone();
    let mut moves = base_moves.clone();
    let mut consumed = 0usize;

    if let Some(entries) = by_kind.get(&ContentKind::Outfits) {
        consumed += load_outfits(entries, base_wardrobe, replace, &mut wardrobe)?;
    }
    if let Some(entries) = by_kind.get(&ContentKind::Characters) {
        consumed += load_characters(entries, replace, &mut characters)?;
    }
    if let Some(entries) = by_kind.get(&ContentKind::Moves) {
        consumed += load_moves(entries, replace, &mut moves)?;
    }

    if consumed != total_entries {
        return Err(invalid("存在未引用文件"));
    }

    validate_catalog(&characters, &wardrobe)?;
    Ok(Catalog { characters, wardrobe, moves, version })
}

fn load_outfits(
    entries: &BTreeMap<&str, &[u8]>,
    base_wardrobe: &Wardrobe,
    replace: bool,
    wardrobe: &mut Wardrobe,
) -> Result<usize> {
    let mut ids = HashSet::new();
    for (&path, &bytes) in entries {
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
        wardrobe.overlay(g, replace);
    }
    Ok(ids.len())
}

fn load_characters(
    entries: &BTreeMap<&str, &[u8]>,
    replace: bool,
    characters: &mut Vec<Character>,
) -> Result<usize> {
    let mut ids = HashSet::new();
    let mut images = HashSet::new();
    let mut image_bytes = 0usize;
    for (&path, &bytes) in entries {
        if path.ends_with(".png") {
            continue;
        }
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
            Some(old) if replace => *old = c,
            None => characters.push(c),
            _ => {}
        }
    }
    if entries.len() != ids.len() + images.len() {
        return Err(invalid("存在未引用图片"));
    }
    Ok(ids.len() + images.len())
}

fn load_moves(entries: &BTreeMap<&str, &[u8]>, replace: bool, moves: &mut MoveLibrary) -> Result<usize> {
    let mut ids = HashSet::new();
    for (&path, &bytes) in entries {
        let mv = IdleMove::parse(path, bytes).map_err(invalid)?;
        if !ids.insert(mv.id().to_owned()) {
            return Err(invalid(mv.id()));
        }
        moves.overlay(mv, replace);
    }
    Ok(ids.len())
}

fn validate_catalog(characters: &[Character], wardrobe: &Wardrobe) -> Result<()> {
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
    for c in characters {
        let bare = c.bare_prims();
        if bare > MAX_BARE_PRIMS {
            return Err(invalid(format!("{} 裸身共 {} 段，超过上限 {MAX_BARE_PRIMS}", c.id, bare)));
        }
        let total = c.max_prims(wardrobe);
        if total > cat_core::quadruped::MAX_PRIMS {
            return Err(invalid(format!(
                "{} 穿满后共 {} 段，超过上限 {}",
                c.id,
                total,
                cat_core::quadruped::MAX_PRIMS
            )));
        }
    }
    Ok(())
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
        let err = decode_with_base(
            &data,
            Version(1, 0, 0),
            BUILTIN,
            cat_core::builtins(),
            &base,
            MoveLibrary::builtin(),
        )
        .err()
        .expect("超过同部位内置上限的服装应在加载时拒绝");
        assert!(matches!(err, Error::BadManifest(msg) if msg.contains("部位内置上限")));
    }
}

/// 打包工具只读登记过的平坦目录，拒绝链接和其他条目。
pub fn pack(root: &Path) -> Result<Vec<u8>> {
    let mut paths = BTreeMap::new();
    for dir in fs::read_dir(root)? {
        let dir = dir?;
        let kind = dir.file_name().into_string().map_err(|_| Error::Corrupt)?;
        if !dir.file_type()?.is_dir() || ContentKind::from_dir(&kind).is_none() {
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
        let (_, limit) = check_name(&name)?;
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
