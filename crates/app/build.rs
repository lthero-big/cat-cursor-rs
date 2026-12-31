//! 把清单、程序图标与文件属性嵌进 Windows exe。
//! 清单声明按显示器缩放，避免系统拉伸窗口并虚报坐标；图标复用设置窗口的爪印。
use std::path::{Path, PathBuf};

const PAW: [(f32, f32, f32); 7] =
    [(8., 17., 3.), (15., 11., 3.), (22., 11., 3.), (28., 17., 3.), (14., 24., 5.), (22., 24., 5.), (18., 21., 5.)];
const BRAND: [u8; 3] = [0xd9, 0x51, 0x2c];

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=DESKPAW_VERSION");
    let env = |name| std::env::var(name).unwrap_or_default();
    // 程序报告的版本号。打试玩包时可用同名环境变量改写，不必改动 Cargo.toml。
    let version = std::env::var("DESKPAW_VERSION").unwrap_or_else(|_| env("CARGO_PKG_VERSION"));
    println!("cargo:rustc-env=DESKPAW_VERSION={version}");
    if env("CARGO_CFG_TARGET_OS") == "windows" && env("CARGO_CFG_TARGET_ENV") == "msvc" {
        let manifest = Path::new(&env("CARGO_MANIFEST_DIR")).join("app.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());

        let res = build_resources(&version);
        let res_path = PathBuf::from(env("OUT_DIR")).join("deskpaw.res");
        std::fs::write(&res_path, res).expect("写入 Windows 资源文件失败");
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}

fn build_resources(version: &str) -> Vec<u8> {
    let mut out = Vec::new();
    // 32-bit .res 空头，供 link.exe / cvtres.exe 识别格式。
    append_resource(&mut out, 0, 0, 0, 0, &[]);

    let sizes: &[u32] = &[16, 32, 48, 64, 128];
    let mut group = Vec::with_capacity(6 + 14 * sizes.len());
    group.extend_from_slice(&0u16.to_le_bytes()); // Reserved
    group.extend_from_slice(&1u16.to_le_bytes()); // Type = ICON
    group.extend_from_slice(&(sizes.len() as u16).to_le_bytes());

    for (idx, &size) in sizes.iter().enumerate() {
        let id = (idx + 1) as u16;
        let icon = render_icon_dib(size);
        // RT_ICON = 3
        append_resource(&mut out, 3, id, 0x1030, 0x0409, &icon);

        let dim = if size >= 256 { 0u8 } else { size as u8 };
        group.push(dim);
        group.push(dim);
        group.push(0); // ColorCount
        group.push(0); // Reserved
        group.extend_from_slice(&1u16.to_le_bytes()); // Planes
        group.extend_from_slice(&32u16.to_le_bytes()); // BitCount
        group.extend_from_slice(&(icon.len() as u32).to_le_bytes());
        group.extend_from_slice(&id.to_le_bytes());
    }
    // RT_GROUP_ICON = 14
    append_resource(&mut out, 14, 1, 0x1030, 0x0409, &group);

    let ver_info = build_version_info(version);
    // RT_VERSION = 16
    append_resource(&mut out, 16, 1, 0x0030, 0x0409, &ver_info);
    out
}

fn append_resource(out: &mut Vec<u8>, res_type: u16, res_id: u16, flags: u16, lang: u16, data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_le_bytes()); // DataSize
    out.extend_from_slice(&32u32.to_le_bytes()); // HeaderSize
    out.extend_from_slice(&0xffffu16.to_le_bytes());
    out.extend_from_slice(&res_type.to_le_bytes());
    out.extend_from_slice(&0xffffu16.to_le_bytes());
    out.extend_from_slice(&res_id.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
    out.extend_from_slice(&flags.to_le_bytes()); // MemoryFlags
    out.extend_from_slice(&lang.to_le_bytes()); // LanguageId
    out.extend_from_slice(&0u32.to_le_bytes()); // Version
    out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
    out.extend_from_slice(data);
    while out.len() % 4 != 0 {
        out.push(0);
    }
}

/// 生成 32 位 BGRA DIB + 1 位 AND 掩码图标数据，几何与 `studio::PAW` / `BRAND` 一致。
fn render_icon_dib(size: u32) -> Vec<u8> {
    let xor_len = (size * size * 4) as usize;
    let mask_stride = size.div_ceil(32) as usize * 4;
    let mask_len = mask_stride * size as usize;
    let mut buf = Vec::with_capacity(40 + xor_len + mask_len);

    // BITMAPINFOHEADER
    buf.extend_from_slice(&40u32.to_le_bytes()); // biSize
    buf.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    buf.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    buf.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    buf.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    buf.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    buf.extend_from_slice(&(xor_len as u32).to_le_bytes()); // biSizeImage
    buf.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    buf.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    buf.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    buf.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let mut mask = vec![0u8; mask_len];
    let inv = 36.0 / size as f32;
    const SUB: u32 = 4;
    const TOTAL: f32 = (SUB * SUB) as f32;

    // DIB 像素从底行到顶行存储。
    for row in 0..size {
        let py = size - 1 - row;
        for px in 0..size {
            let (mut r_acc, mut g_acc, mut b_acc, mut a_acc) = (0f32, 0f32, 0f32, 0f32);
            for sy in 0..SUB {
                let y = (py as f32 + (sy as f32 + 0.5) / SUB as f32) * inv;
                for sx in 0..SUB {
                    let x = (px as f32 + (sx as f32 + 0.5) / SUB as f32) * inv;
                    let dx = x - x.clamp(11.0, 25.0);
                    let dy = y - y.clamp(11.0, 25.0);
                    if dx * dx + dy * dy <= 11.0 * 11.0 {
                        let in_paw = PAW.iter().any(|&(a, b, r)| {
                            let u = x - a;
                            let v = y - b;
                            u * u + v * v <= r * r
                        });
                        if in_paw {
                            r_acc += 255.0;
                            g_acc += 255.0;
                            b_acc += 255.0;
                        } else {
                            r_acc += BRAND[0] as f32;
                            g_acc += BRAND[1] as f32;
                            b_acc += BRAND[2] as f32;
                        }
                        a_acc += 1.0;
                    }
                }
            }
            let (b, g, r, a) = if a_acc > 0.0 {
                (
                    (b_acc / a_acc).round().clamp(0.0, 255.0) as u8,
                    (g_acc / a_acc).round().clamp(0.0, 255.0) as u8,
                    (r_acc / a_acc).round().clamp(0.0, 255.0) as u8,
                    ((a_acc / TOTAL) * 255.0).round().clamp(0.0, 255.0) as u8,
                )
            } else {
                (0, 0, 0, 0)
            };
            buf.extend_from_slice(&[b, g, r, a]);
            if a == 0 {
                mask[row as usize * mask_stride + (px as usize / 8)] |= 1 << (7 - (px % 8));
            }
        }
    }
    buf.extend_from_slice(&mask);
    buf
}

fn parse_version(version: &str) -> [u16; 4] {
    let mut parts = [0u16; 4];
    for (slot, part) in parts.iter_mut().zip(version.split('.')) {
        *slot = part.split('-').next().and_then(|s| s.parse().ok()).unwrap_or(0);
    }
    parts
}

fn build_version_info(version: &str) -> Vec<u8> {
    let [maj, min, pat, rev] = parse_version(version);
    let file_ver_str = format!("{maj}.{min}.{pat}.{rev}");
    let ms = ((maj as u32) << 16) | (min as u32);
    let ls = ((pat as u32) << 16) | (rev as u32);

    let mut fixed = Vec::with_capacity(52);
    for word in [
        0xfeef_04bdu32, // dwSignature
        0x0001_0000,    // dwStrucVersion
        ms,             // dwFileVersionMS
        ls,             // dwFileVersionLS
        ms,             // dwProductVersionMS
        ls,             // dwProductVersionLS
        0x0000_003f,    // dwFileFlagsMask
        0,              // dwFileFlags
        0x0004_0004,    // dwFileOS = VOS_NT_WINDOWS32
        0x0000_0001,    // dwFileType = VFT_APP
        0,              // dwFileSubtype
        0,              // dwFileDateMS
        0,              // dwFileDateLS
    ] {
        fixed.extend_from_slice(&word.to_le_bytes());
    }

    let entries = [
        ("FileDescription", "DeskPaw（桌爪）桌面宠物"),
        ("FileVersion", file_ver_str.as_str()),
        ("InternalName", "deskpaw"),
        ("OriginalFilename", "deskpaw.exe"),
        ("ProductName", "DeskPaw（桌爪）"),
        ("ProductVersion", version),
    ];
    let strings: Vec<Vec<u8>> = entries.iter().map(|&(k, v)| version_string(k, v)).collect();
    let string_table = version_node("040904B0", 1, &[], 0, &strings);
    let string_file_info = version_node("StringFileInfo", 1, &[], 0, &[string_table]);

    let translation = [0x0409u16.to_le_bytes(), 0x04b0u16.to_le_bytes()].concat();
    let var = version_node("Translation", 0, &translation, translation.len() as u16, &[]);
    let var_file_info = version_node("VarFileInfo", 1, &[], 0, &[var]);

    version_node("VS_VERSION_INFO", 0, &fixed, fixed.len() as u16, &[string_file_info, var_file_info])
}

fn version_string(key: &str, value: &str) -> Vec<u8> {
    let utf16: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes: Vec<u8> = utf16.iter().flat_map(|u| u.to_le_bytes()).collect();
    // VS_VERSIONINFO 的 String 节点要求 wValueLength 按 UTF-16 码元计数（含末尾 NUL）。
    version_node(key, 1, &bytes, utf16.len() as u16, &[])
}

fn version_node(key: &str, kind: u16, value: &[u8], value_len: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut node = Vec::new();
    node.extend_from_slice(&0u16.to_le_bytes()); // wLength placeholder
    node.extend_from_slice(&value_len.to_le_bytes());
    node.extend_from_slice(&kind.to_le_bytes());
    for unit in key.encode_utf16().chain(std::iter::once(0)) {
        node.extend_from_slice(&unit.to_le_bytes());
    }
    if !value.is_empty() || !children.is_empty() {
        while node.len() % 4 != 0 {
            node.push(0);
        }
    }
    node.extend_from_slice(value);
    for (idx, child) in children.iter().enumerate() {
        while node.len() % 4 != 0 {
            node.push(0);
        }
        node.extend_from_slice(child);
        if idx + 1 < children.len() {
            while node.len() % 4 != 0 {
                node.push(0);
            }
        }
    }
    let len = (node.len() as u16).to_le_bytes();
    node[0] = len[0];
    node[1] = len[1];
    node
}
