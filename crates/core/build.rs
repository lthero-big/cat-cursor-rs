//! 把 `characters/` 和 `outfits/` 里的文件收进程序，这样加角色和服装不用改代码。

use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    collect("characters");
    collect("outfits");
    collect("moves");
    collect("sets");
    collect("toys");
    collect("footprints");
}

fn collect(folder: &str) {
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join(folder);
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut files: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("读不了目录 {folder}（{e}）"))
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json" || e == "png"))
        .collect();
    files.sort();
    let mut out = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for p in files {
        println!("cargo:rerun-if-changed={}", p.display());
        let name = p.file_name().unwrap().to_str().expect("文件名必须是 UTF-8");
        writeln!(out, "    ({name:?}, include_bytes!({:?})),", p.to_str().unwrap()).unwrap();
    }
    out.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join(format!("{folder}.rs")), out).unwrap();
}
