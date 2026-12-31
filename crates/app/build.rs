//! 把清单嵌进 exe：声明按显示器缩放，否则系统会自行拉伸窗口并虚报坐标。
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    let env = |name| std::env::var(name).unwrap_or_default();
    if env("CARGO_CFG_TARGET_OS") == "windows" && env("CARGO_CFG_TARGET_ENV") == "msvc" {
        let manifest = std::path::Path::new(&env("CARGO_MANIFEST_DIR")).join("app.manifest");
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{}", manifest.display());
    }
}
