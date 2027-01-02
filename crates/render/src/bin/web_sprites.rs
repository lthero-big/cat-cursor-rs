//! 构建期使用桌面版 `cat-render` 引擎预先生成官网精简演示所需的全部动作序列图（sprite sheets）、
//! 体验区缩略图图集（thumbnail atlas）与目录元数据。
//!
//! 网页运行时不再编译或运行 3D 着色器，只按需加载并播放这里生成的图片帧。
//!
//! 用法：
//! `cargo run --release --locked -p cat-render --bin web_sprites -- <out_dir> --manifest <path> [--thumbs <dir>]`

use cat_core::{
    builtin_sets, builtins, quadruped::Rgb, Act, Character, IdleMove, MoveLibrary, Outfit, Puppet,
    State, Wardrobe, Worn, CANVAS, ORIGIN,
};
use cat_render::{Offscreen, Skin, View};
use image::{imageops, Rgba, RgbaImage};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

// ── 极简 JSON 解析（零外部依赖，保持 Cargo.lock 不变） ───────────────────────────

#[derive(Debug, Clone)]
enum JVal {
    Str(String),
    Arr(Vec<JVal>),
    Obj(Vec<(String, JVal)>),
    Other,
}

impl JVal {
    fn as_str(&self) -> Option<&str> {
        match self {
            JVal::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_arr(&self) -> Option<&[JVal]> {
        match self {
            JVal::Arr(v) => Some(v),
            _ => None,
        }
    }
    fn as_obj(&self) -> Option<&[(String, JVal)]> {
        match self {
            JVal::Obj(v) => Some(v),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<&JVal> {
        self.as_obj()?.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\r' | b'\t') {
            self.i += 1;
        }
    }
    fn parse(&mut self) -> Result<JVal, String> {
        self.skip_ws();
        let ch = *self.b.get(self.i).ok_or("unexpected EOF")?;
        match ch {
            b'"' => Ok(JVal::Str(self.parse_str()?)),
            b'[' => {
                self.i += 1;
                let mut out = Vec::new();
                loop {
                    self.skip_ws();
                    if self.b.get(self.i) == Some(&b']') {
                        self.i += 1;
                        break;
                    }
                    out.push(self.parse()?);
                    self.skip_ws();
                    if self.b.get(self.i) == Some(&b',') {
                        self.i += 1;
                    }
                }
                Ok(JVal::Arr(out))
            }
            b'{' => {
                self.i += 1;
                let mut out = Vec::new();
                loop {
                    self.skip_ws();
                    if self.b.get(self.i) == Some(&b'}') {
                        self.i += 1;
                        break;
                    }
                    let k = self.parse_str()?;
                    self.skip_ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return Err("expected ':'".into());
                    }
                    self.i += 1;
                    let v = self.parse()?;
                    out.push((k, v));
                    self.skip_ws();
                    if self.b.get(self.i) == Some(&b',') {
                        self.i += 1;
                    }
                }
                Ok(JVal::Obj(out))
            }
            _ => {
                while self.i < self.b.len()
                    && !matches!(self.b[self.i], b',' | b']' | b'}' | b' ' | b'\n' | b'\r' | b'\t')
                {
                    self.i += 1;
                }
                Ok(JVal::Other)
            }
        }
    }
    fn parse_str(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.b.get(self.i) != Some(&b'"') {
            return Err("expected '\"'".into());
        }
        self.i += 1;
        let start = self.i;
        let mut s = String::new();
        while self.i < self.b.len() {
            let ch = self.b[self.i];
            if ch == b'"' {
                self.i += 1;
                return Ok(s);
            }
            if ch == b'\\' {
                self.i += 1;
                let esc = *self.b.get(self.i).ok_or("unterminated escape")?;
                match esc {
                    b'"' => s.push('"'),
                    b'\\' => s.push('\\'),
                    b'/' => s.push('/'),
                    b'n' => s.push('\n'),
                    b'r' => s.push('\r'),
                    b't' => s.push('\t'),
                    _ => s.push(esc as char),
                }
                self.i += 1;
                continue;
            }
            // UTF-8 multibyte safe copy
            let rest = std::str::from_utf8(&self.b[self.i..]).map_err(|_| "invalid utf-8")?;
            let c = rest.chars().next().ok_or("eof in string")?;
            s.push(c);
            self.i += c.len_utf8();
        }
        Err(format!("unterminated string at {start}"))
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn parse_hex_rgb(hex: &str) -> Option<Rgb> {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}

struct DemoChar {
    id: String,
    zh: String,
    en: String,
    print_shape: String,
}

struct DemoLook {
    id: String,
    zh: String,
    en: String,
    tag_zh: String,
    tag_en: String,
    items: Vec<String>,
}

struct DemoCoat {
    id: String,
    zh: String,
    en: String,
    swatch: String,
    colors: Vec<(String, Rgb)>,
}

fn parse_manifest(path: &Path) -> (Vec<DemoChar>, Vec<DemoLook>, Vec<DemoCoat>) {
    let raw = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let mut p = Parser { b: raw.as_bytes(), i: 0 };
    let root = p.parse().expect("invalid demo-manifest.json");

    let chars = root
        .get("characters")
        .and_then(JVal::as_arr)
        .expect("missing characters[]")
        .iter()
        .map(|v| DemoChar {
            id: v.get("id").and_then(JVal::as_str).unwrap().to_owned(),
            zh: v.get("zh").and_then(JVal::as_str).unwrap_or("").to_owned(),
            en: v.get("en").and_then(JVal::as_str).unwrap_or("").to_owned(),
            print_shape: v.get("printShape").and_then(JVal::as_str).unwrap_or("cat").to_owned(),
        })
        .collect();

    let looks = root
        .get("looks")
        .and_then(JVal::as_arr)
        .expect("missing looks[]")
        .iter()
        .map(|v| DemoLook {
            id: v.get("id").and_then(JVal::as_str).unwrap().to_owned(),
            zh: v.get("zh").and_then(JVal::as_str).unwrap_or("").to_owned(),
            en: v.get("en").and_then(JVal::as_str).unwrap_or("").to_owned(),
            tag_zh: v.get("tagZh").and_then(JVal::as_str).unwrap_or("").to_owned(),
            tag_en: v.get("tagEn").and_then(JVal::as_str).unwrap_or("").to_owned(),
            items: v
                .get("items")
                .and_then(JVal::as_arr)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();

    let coats = root
        .get("coats")
        .and_then(JVal::as_arr)
        .expect("missing coats[]")
        .iter()
        .map(|v| {
            let mut colors = Vec::new();
            if let Some(entries) = v.get("colors").and_then(JVal::as_obj) {
                for (k, val) in entries {
                    if let Some(hex) = val.as_str() {
                        if let Some(rgb) = parse_hex_rgb(hex) {
                            colors.push((k.clone(), rgb));
                        }
                    }
                }
            }
            DemoCoat {
                id: v.get("id").and_then(JVal::as_str).unwrap().to_owned(),
                zh: v.get("zh").and_then(JVal::as_str).unwrap_or("").to_owned(),
                en: v.get("en").and_then(JVal::as_str).unwrap_or("").to_owned(),
                swatch: v.get("swatch").and_then(JVal::as_str).unwrap_or("#D98A4E").to_owned(),
                colors,
            }
        })
        .collect();

    (chars, looks, coats)
}

fn build_outfit(items: &[String], wardrobe: &Wardrobe) -> Outfit {
    let mut outfit = Outfit::default();
    for id in items {
        let g = wardrobe
            .get(id)
            .unwrap_or_else(|| panic!("unknown outfit item in manifest: {id}"));
        outfit.wear_slot(g.slot, Some(Worn::new(&g.id)), wardrobe);
    }
    outfit
}

/// 标准 16 帧（4×4）宠物状态图集：
/// - Row 0 (0..3): Idle / 轻摇循环（3/4 正右）
/// - Row 1 (4..7): Run 正右前方（4 步态相位；左跑用 CSS scaleX(-1) 镜像）
/// - Row 2 (8..11): Run 右后上方（4 步态相位；左上方用 CSS scaleX(-1) 镜像）
/// - Row 3 (12..15): 12=蹦跳高点, 13=咀嚼A, 14=咀嚼B, 15=揣手趴着
fn standard_16_states(moves: &MoveLibrary) -> Vec<State> {
    let mut frames = Vec::with_capacity(16);
    let sway = moves.get("sway").expect("builtin move sway").clone();
    let hop = moves.get("hop").expect("builtin move hop").clone();
    let loaf = moves.get("loaf").expect("builtin move loaf").clone();
    // Row 0: Idle sway loop (heading -1.12)
    for k in 0..4 {
        let t = (k as f32 / 4.0) * sway.duration();
        frames.push(State::still_idle_move(sway.clone(), t, -1.12));
    }
    // Row 1: Run front-right (heading -0.34)
    for k in 0..4 {
        let gait = (k as f32 / 4.0) * std::f32::consts::TAU;
        frames.push(State::still(Act::Run, 0.12 + k as f32 * 0.08, -0.34, gait));
    }
    // Row 2: Run back-right (heading +0.58)
    for k in 0..4 {
        let gait = (k as f32 / 4.0) * std::f32::consts::TAU;
        frames.push(State::still(Act::Run, 0.12 + k as f32 * 0.08, 0.58, gait));
    }
    // Row 3: Hop, Eat A, Eat B, Loaf
    frames.push(State::still_idle_move(hop.clone(), hop.duration() * 0.42, -1.12));
    frames.push(State::still(Act::Eat, 0.25, -1.12, 0.0));
    frames.push(State::still(Act::Eat, 0.65, -1.12, 0.0));
    frames.push(State::still_idle_move(loaf.clone(), loaf.duration() * 0.50, -1.12));
    frames
}

/// 8 帧（4×2）单动作高精度循环（用于大舞台换装步骤与闲置动作章节）。
fn idle_move_8_states(mv: &IdleMove, heading: f32) -> Vec<State> {
    let dur = mv.duration();
    (0..8)
        .map(|k| {
            // 留出起止小边距避免 t=dur 恰好回到 0 造成首尾重复帧
            let t = ((k as f32 + 0.25) / 8.0) * dur;
            State::still_idle_move(mv.clone(), t, heading)
        })
        .collect()
}

/// 紧裁视图尺寸（cat-core 单位）：比整张 CANVAS(240×220) 裁掉四周多余空白，
/// 同时完整保留长兔耳、巫师尖帽、斗篷、蓬松尾巴、跳跃与阴影，零裁边。
const CROP_W: f32 = 184.0;
const CROP_H: f32 = 176.0;

fn render_sheet(
    offscreen: &Offscreen,
    character: &Character,
    skin: &Skin,
    outfit: &Outfit,
    coat: &[(String, Rgb)],
    wardrobe: &Wardrobe,
    states: &[State],
    cols: u32,
    scale: f32,
) -> (RgbaImage, u32, u32, u32) {
    let rows = (states.len() as u32).div_ceil(cols).max(1);
    let cell_w = (CROP_W * scale).round().max(1.0) as u32;
    let cell_h = (CROP_H * scale).round().max(1.0) as u32;
    let mut sheet = RgbaImage::new(cell_w * cols, cell_h * rows);

    let mut puppet = Puppet::new(character);
    puppet.wear(outfit, wardrobe);
    if !coat.is_empty() {
        puppet.set_coat(coat.iter().map(|(k, v)| (k.as_str(), *v)));
    }

    let view = View {
        scale,
        origin: [ORIGIN.0 - CROP_W * 0.50, ORIGIN.1 - CROP_H * 0.24],
        height: cell_h,
    };

    let mut clipped_edges = 0usize;
    for (idx, st) in states.iter().enumerate() {
        puppet.snap(st);
        let tile = offscreen
            .render_view(&puppet.draw(st), skin, cell_w, cell_h, view)
            .unwrap_or_else(|e| panic!("failed to render frame {idx} for {}: {e}", character.id));
        // 检测是否有实体像素碰到 1px 边界（防止长耳/高帽被裁）
        for x in 0..cell_w {
            if tile.get_pixel(x, 0)[3] > 32 || tile.get_pixel(x, cell_h - 1)[3] > 32 {
                clipped_edges += 1;
                break;
            }
        }
        for y in 0..cell_h {
            if tile.get_pixel(0, y)[3] > 32 || tile.get_pixel(cell_w - 1, y)[3] > 32 {
                clipped_edges += 1;
                break;
            }
        }
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        imageops::replace(&mut sheet, &tile, i64::from(col * cell_w), i64::from(row * cell_h));
    }
    if clipped_edges > 0 {
        eprintln!(
            "  [warn] {} had {} frame(s) touching crop edge (cell {}x{})",
            character.id, clipped_edges, cell_w, cell_h
        );
    }
    (sheet, cell_w, cell_h, rows)
}

struct SheetMeta {
    id: String,
    file: String,
    cols: u32,
    rows: u32,
    cell_w: u32,
    cell_h: u32,
    frames: usize,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: web_sprites <out_dir> --manifest <path> [--thumbs <dir>]");
        std::process::exit(2);
    }
    let out_dir = PathBuf::from(&args[0]);
    let mut manifest_path: Option<PathBuf> = None;
    let mut thumbs_dir: Option<PathBuf> = None;
    let mut og_card_path: Option<PathBuf> = None;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--manifest" => {
                i += 1;
                manifest_path = args.get(i).map(PathBuf::from);
            }
            "--thumbs" => {
                i += 1;
                thumbs_dir = args.get(i).map(PathBuf::from);
            }
            "--og-card" => {
                i += 1;
                og_card_path = args.get(i).map(PathBuf::from);
            }
            _ => {}
        }
        i += 1;
    }

    let manifest_path = manifest_path.expect("missing --manifest <path>");
    let (demo_chars, demo_looks, demo_coats) = parse_manifest(&manifest_path);

    fs::create_dir_all(&out_dir).expect("failed to create sprite output dir");

    let offscreen = Offscreen::new()
        .or_else(|_| Offscreen::software())
        .expect("failed to initialize cat-render Offscreen");
    eprintln!("web_sprites using renderer: {}", offscreen.adapter);

    let all_chars = builtins();
    let wardrobe = Wardrobe::builtin();
    let moves = MoveLibrary::builtin();
    let char_by_id: HashMap<&str, &Character> =
        all_chars.iter().map(|c| (c.id.as_str(), c)).collect();

    // Preload skins for the curated characters
    let mut skins: HashMap<String, Skin> = HashMap::new();
    for dc in &demo_chars {
        let ch = *char_by_id
            .get(dc.id.as_str())
            .unwrap_or_else(|| panic!("unknown character id in manifest: {}", dc.id));
        let skin = offscreen
            .load(ch)
            .unwrap_or_else(|e| panic!("failed to load skin {}: {e}", dc.id));
        skins.insert(dc.id.clone(), skin);
    }

    let std_states = standard_16_states(moves);
    let mut sheets: Vec<SheetMeta> = Vec::new();

    let mut save_sheet = |id: String,
                          ch: &Character,
                          outfit: &Outfit,
                          coat: &[(String, Rgb)],
                          states: &[State],
                          cols: u32,
                          scale: f32| {
        let skin = skins.get(&ch.id).expect("skin loaded");
        let (img, cell_w, cell_h, rows) =
            render_sheet(&offscreen, ch, skin, outfit, coat, wardrobe, states, cols, scale);
        let file = format!("{id}.png");
        img.save(out_dir.join(&file))
            .unwrap_or_else(|e| panic!("failed to write {file}: {e}"));
        sheets.push(SheetMeta {
            id,
            file,
            cols,
            rows,
            cell_w,
            cell_h,
            frames: states.len(),
        });
    };

    // 1. 每个精选动物 × 全部预设穿搭 & 毛色（16 帧 4×4；大舞台默认造型用 3.75× = 690×660 高清不发虚，其余体验区用 2.0× = 368×352）
    for dc in &demo_chars {
        let ch = *char_by_id.get(dc.id.as_str()).unwrap();
        for look in &demo_looks {
            let outfit = if look.items.is_empty() {
                ch.outfit.clone()
            } else {
                build_outfit(&look.items, wardrobe)
            };
            let scale = if look.id == "default" { 3.75 } else { 2.0 };
            save_sheet(
                format!("{}__{}", dc.id, look.id),
                ch,
                &outfit,
                &[],
                &std_states,
                4,
                scale,
            );
        }
        for coat in &demo_coats {
            if coat.id == "default" {
                continue;
            }
            save_sheet(
                format!("{}__coat_{}", dc.id, coat.id),
                ch,
                &ch.outfit,
                &coat.colors,
                &std_states,
                4,
                2.0,
            );
        }
    }

    // 2. 大舞台换装渐进步骤（以 corgi 连续叠加帽子 → 眼镜 → 衣服 → 雨靴 → 焦糖奶油毛色，3.75× = 690×660 高清）
    //    同时为每个中间换装步骤生成 1.5×（276×264）光标宠物 16 帧走跑图集，确保光标在高分屏下同样锐利且与舞台穿戴/毛色 100% 同步！
    let stage_ch = *char_by_id.get("corgi").expect("corgi exists");
    let caramel_coat = demo_coats
        .iter()
        .find(|c| c.id == "caramel")
        .map(|c| c.colors.as_slice())
        .unwrap_or(&[]);

    let dress_steps: &[(&str, &str, &[&str], &[(String, Rgb)], &str, f32)] = &[
        ("stage__dress_hat", "cursor__dress_hat", &["beret"], &[], "nod", -1.16),
        ("stage__dress_glasses", "cursor__dress_glasses", &["beret", "heart-glasses"], &[], "sway", -1.12),
        (
            "stage__dress_body",
            "cursor__dress_body",
            &["beret", "heart-glasses", "striped-shirt"],
            &[],
            "hop",
            -1.08,
        ),
        (
            "stage__dress_feet",
            "",
            &["beret", "heart-glasses", "striped-shirt", "rain-boots"],
            &[],
            "nod",
            -1.12,
        ),
        (
            "stage__dress_coat",
            "cursor__dress_coat",
            &["beret", "heart-glasses", "striped-shirt", "rain-boots"],
            caramel_coat,
            "sway",
            -1.14,
        ),
    ];

    for &(stage_id, cursor_id, items, coat, mv_id, heading) in dress_steps {
        let item_strings: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
        let outfit = build_outfit(&item_strings, wardrobe);
        let mv = moves.get(mv_id).unwrap_or_else(|| panic!("missing builtin move {mv_id}"));
        let states = idle_move_8_states(mv, heading);
        save_sheet(stage_id.to_owned(), stage_ch, &outfit, coat, &states, 4, 3.75);
        if !cursor_id.is_empty() {
            save_sheet(cursor_id.to_owned(), stage_ch, &outfit, coat, &std_states, 4, 1.5);
        }
    }

    // 3. 大舞台动作与脚印章节（脱掉雨靴，露爪踩脚印 + 4 种原生 cat-core 闲置小动作，3.75× 高清）
    let bare_paw_items: Vec<String> = ["beret", "heart-glasses", "striped-shirt"]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let bare_paw_outfit = build_outfit(&bare_paw_items, wardrobe);

    save_sheet(
        "stage__act_walk".to_owned(),
        stage_ch,
        &bare_paw_outfit,
        caramel_coat,
        &std_states,
        4,
        3.75,
    );

    let act_specs: &[(&str, &str, f32)] = &[
        ("stage__act_sway", "sway", -1.14),
        ("stage__act_pounce", "pounce", -1.12),
        ("stage__act_spin", "spin", -1.14),
        ("stage__act_loaf", "loaf", -1.14),
    ];
    for &(id, mv_id, heading) in act_specs {
        let mv = moves.get(mv_id).unwrap_or_else(|| panic!("missing builtin move {mv_id}"));
        let states = idle_move_8_states(mv, heading);
        save_sheet(id.to_owned(), stage_ch, &bare_paw_outfit, caramel_coat, &states, 4, 3.75);
    }

    // 4. 写出 sprites/manifest.json（包含全部实时统计数量，绝不硬编码）
    let mut man = String::new();
    man.push_str("{\n");
    man.push_str(&format!(
        "  \"counts\": {{\"characters\": {}, \"outfits\": {}, \"sets\": {}, \"idleMoves\": {}, \"acts\": {}, \"demoCharacters\": {}, \"demoLooks\": {}, \"demoCoats\": {}}},\n",
        all_chars.len(),
        wardrobe.items().len(),
        builtin_sets().len(),
        moves.items().len(),
        Act::ALL.len(),
        demo_chars.len(),
        demo_looks.len(),
        demo_coats.len(),
    ));

    // characters metadata
    man.push_str("  \"characters\": [\n");
    for (idx, dc) in demo_chars.iter().enumerate() {
        let ch = *char_by_id.get(dc.id.as_str()).unwrap();
        let comma = if idx + 1 < demo_chars.len() { "," } else { "" };
        let zh_label = if dc.zh.is_empty() { ch.name.as_str() } else { dc.zh.as_str() };
        man.push_str(&format!(
            "    {{\"id\":\"{}\",\"zh\":\"{}\",\"en\":\"{}\",\"category\":\"{}\",\"printShape\":\"{}\"}}{comma}\n",
            json_escape(&dc.id),
            json_escape(zh_label),
            json_escape(&dc.en),
            json_escape(ch.category.key()),
            json_escape(&dc.print_shape),
        ));
    }
    man.push_str("  ],\n");

    // looks metadata
    man.push_str("  \"looks\": [\n");
    for (idx, lk) in demo_looks.iter().enumerate() {
        let comma = if idx + 1 < demo_looks.len() { "," } else { "" };
        man.push_str(&format!(
            "    {{\"id\":\"{}\",\"zh\":\"{}\",\"en\":\"{}\",\"tagZh\":\"{}\",\"tagEn\":\"{}\"}}{comma}\n",
            json_escape(&lk.id),
            json_escape(&lk.zh),
            json_escape(&lk.en),
            json_escape(&lk.tag_zh),
            json_escape(&lk.tag_en),
        ));
    }
    man.push_str("  ],\n");

    // coats metadata
    man.push_str("  \"coats\": [\n");
    for (idx, ct) in demo_coats.iter().enumerate() {
        let comma = if idx + 1 < demo_coats.len() { "," } else { "" };
        man.push_str(&format!(
            "    {{\"id\":\"{}\",\"zh\":\"{}\",\"en\":\"{}\",\"swatch\":\"{}\"}}{comma}\n",
            json_escape(&ct.id),
            json_escape(&ct.zh),
            json_escape(&ct.en),
            json_escape(&ct.swatch),
        ));
    }
    man.push_str("  ],\n");

    // sheets map
    man.push_str("  \"sheets\": {\n");
    for (idx, s) in sheets.iter().enumerate() {
        let comma = if idx + 1 < sheets.len() { "," } else { "" };
        man.push_str(&format!(
            "    \"{}\": {{\"file\":\"{}\",\"cols\":{},\"rows\":{},\"cellW\":{},\"cellH\":{},\"frames\":{}}}{comma}\n",
            json_escape(&s.id),
            json_escape(&s.file),
            s.cols,
            s.rows,
            s.cell_w,
            s.cell_h,
            s.frames,
        ));
    }
    man.push_str("  }\n}\n");
    fs::write(out_dir.join("manifest.json"), man).expect("failed to write sprites manifest.json");

    // 5. 生成高分屏清晰体验区缩略图图集（6 只动物 + 5 套穿搭 + 2 种毛色，168×168 = 84px×2.0×）
    if let Some(tdir) = thumbs_dir {
        fs::create_dir_all(&tdir).expect("failed to create thumbs dir");
        let cell: u32 = 168;
        struct ThumbSpec<'a> {
            key: String,
            ch: &'a Character,
            outfit: Outfit,
            coat: Vec<(String, Rgb)>,
        }
        let mut thumbs: Vec<ThumbSpec<'_>> = Vec::new();
        for dc in &demo_chars {
            let ch = *char_by_id.get(dc.id.as_str()).unwrap();
            thumbs.push(ThumbSpec {
                key: format!("char:{}", dc.id),
                ch,
                outfit: ch.outfit.clone(),
                coat: Vec::new(),
            });
        }
        let mannequin = *char_by_id.get("corgi").unwrap();
        for lk in &demo_looks {
            let outfit = if lk.items.is_empty() {
                mannequin.outfit.clone()
            } else {
                build_outfit(&lk.items, wardrobe)
            };
            thumbs.push(ThumbSpec {
                key: format!("look:{}", lk.id),
                ch: mannequin,
                outfit,
                coat: Vec::new(),
            });
        }
        for ct in &demo_coats {
            thumbs.push(ThumbSpec {
                key: format!("coat:{}", ct.id),
                ch: mannequin,
                outfit: mannequin.outfit.clone(),
                coat: ct.colors.clone(),
            });
        }

        let count = thumbs.len() as u32;
        let cols = (count as f32).sqrt().ceil().max(1.0) as u32;
        let rows = count.div_ceil(cols).max(1);
        let atlas_w = cols * cell;
        let atlas_h = rows * cell;
        let mut atlas = RgbaImage::new(atlas_w, atlas_h);
        let mut entries = Vec::with_capacity(thumbs.len());

        for (idx, item) in thumbs.iter().enumerate() {
            let col = (idx as u32) % cols;
            let row = (idx as u32) / cols;
            let mut st = State::default();
            st.heading = -1.12;
            st.play(Act::Idle, false);
            let mut puppet = Puppet::new(item.ch);
            puppet.wear(&item.outfit, wardrobe);
            if !item.coat.is_empty() {
                puppet.set_coat(item.coat.iter().map(|(k, v)| (k.as_str(), *v)));
            }
            puppet.snap(&st);
            let skin = skins.get(&item.ch.id).expect("skin loaded");
            let base_scale = (cell as f32 / CANVAS.0) * 1.24 * item.ch.anchor.scale;
            let cx_px = cell as f32 * 0.50;
            let feet_px_y_up = cell as f32 * 0.24;
            let view = View {
                scale: base_scale,
                origin: [ORIGIN.0 - cx_px / base_scale, ORIGIN.1 - feet_px_y_up / base_scale],
                height: cell,
            };
            let tile = offscreen
                .render_view(&puppet.draw(&st), skin, cell, cell, view)
                .unwrap_or_else(|e| panic!("failed to render thumb {}: {e}", item.key));
            imageops::replace(&mut atlas, &tile, i64::from(col * cell), i64::from(row * cell));
            entries.push((item.key.clone(), col, row));
        }

        atlas
            .save(tdir.join("atlas.png"))
            .expect("failed to save thumbs atlas.png");
        let mut tman = format!(
            "{{\"cell\":{cell},\"cols\":{cols},\"rows\":{rows},\"width\":{atlas_w},\"height\":{atlas_h},\"file\":\"atlas.png\",\"entries\":{{"
        );
        for (idx, (k, col, row)) in entries.iter().enumerate() {
            if idx > 0 {
                tman.push(',');
            }
            tman.push_str(&format!("\"{}\":[{col},{row}]", json_escape(k)));
        }
        tman.push_str("}}\n");
        fs::write(tdir.join("manifest.json"), tman).expect("failed to write thumbs manifest.json");
        eprintln!(
            "Generated {} thumbs ({cols}x{rows} @ {cell}px) -> {}",
            entries.len(),
            tdir.display()
        );
    }

    // 6. 生成 1200×630 静态分享卡片图（og-card.png，随站静态分发，零外链）
    if let Some(og_path) = og_card_path {
        if let Some(parent) = og_path.parent() {
            fs::create_dir_all(parent).expect("failed to create og-card parent dir");
        }
        let mut card = RgbaImage::from_pixel(1200, 630, Rgba([0x3A, 0xA8, 0xFF, 0xFF]));
        let trio: &[(&str, &[&str], f32, i64, i64)] = &[
            ("marmalade", &[], -1.12, 165, 115),
            ("corgi", &["beret", "heart-glasses", "striped-shirt", "rain-boots"], -1.15, 425, 105),
            ("duck", &["wizard-hat", "eyepatch", "wizard-cloak", "rain-boots"], -2.00, 685, 115),
        ];
        for &(cid, items, heading, px, py) in trio {
            let ch = *char_by_id.get(cid).unwrap();
            let skin = skins.get(cid).expect("skin loaded");
            let item_strings: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
            let outfit = if item_strings.is_empty() {
                ch.outfit.clone()
            } else {
                build_outfit(&item_strings, wardrobe)
            };
            let mut st = State::default();
            st.heading = heading;
            st.play(Act::Idle, false);
            let mut puppet = Puppet::new(ch);
            puppet.wear(&outfit, wardrobe);
            puppet.snap(&st);
            let view = View {
                scale: 2.0,
                origin: [ORIGIN.0 - CROP_W * 0.50, ORIGIN.1 - CROP_H * 0.24],
                height: (CROP_H * 2.0).round() as u32,
            };
            let tile = offscreen
                .render_view(
                    &puppet.draw(&st),
                    skin,
                    (CROP_W * 2.0).round() as u32,
                    (CROP_H * 2.0).round() as u32,
                    view,
                )
                .expect("failed to render og-card character");
            imageops::overlay(&mut card, &tile, px, py);
        }
        card.save(&og_path).expect("failed to save og-card.png");
        eprintln!("Generated 1200x630 share card -> {}", og_path.display());
    }

    eprintln!(
        "Generated {} sprite sheets into {}",
        sheets.len(),
        out_dir.display()
    );
}
