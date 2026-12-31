//! 打包脚本的输出能被程序接受。脚本在 Linux 上运行，使用当场生成的临时密钥。
#![cfg(target_os = "linux")]

mod common;

use cat_update::{parse_public_key, Check, Config, Updater, Version};
use common::{
    client,
    server::{Fault, Server},
};
use std::{fs, path::Path, process::Command, time::Duration};

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let done = Command::new(program).args(args).output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_owned();
    if done.status.success() {
        Ok(text(&done.stdout))
    } else {
        Err(text(&done.stderr))
    }
}

#[test]
fn packaged_update_is_accepted() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts/package-update.sh");
    let temp = tempfile::tempdir().unwrap();
    let path = |name: &str| temp.path().join(name).to_str().unwrap().to_owned();
    let (key, exe, site) = (path("key.pem"), path("demo.exe"), path("site"));
    run("openssl", &["genpkey", "-algorithm", "ed25519", "-out", &key]).unwrap();
    run("chmod", &["600", &key]).unwrap();
    fs::write(path("built"), b"new program").unwrap();
    fs::write(&exe, b"old program").unwrap();

    let public = run(script, &["--key", &key, "--public-key"]).unwrap();
    let package = |key: &str, version: &str| {
        run(script, &["--key", key, "--app", "demo", "--version", version, "--exe", &path("built"), "--out", &site])
    };
    package(&key, "1.2.0").unwrap();
    assert!(package(&key, "1.2").is_err());

    let server = Server::start(Path::new(&site), 0, Fault::None).unwrap();
    let updater = Updater::new(Config {
        app: "demo".into(),
        exe: exe.clone().into(),
        current: Version(1, 1, 9),
        base_url: server.base_url,
        public_key: parse_public_key(&public).unwrap(),
        download_timeout: Duration::from_secs(10),
    })
    .unwrap();
    let http = client(Duration::from_secs(5));
    let Check::Available(update) = updater.check(&*http).unwrap() else { panic!() };
    updater.download(&*http, &update).unwrap();
    updater.install().unwrap();
    assert_eq!(fs::read(&exe).unwrap(), b"new program");

    // 别人能读的私钥、放在仓库里的私钥都会被拒绝
    run("chmod", &["644", &key]).unwrap();
    assert!(package(&key, "1.2.0").unwrap_err().contains("chmod 600"));
    run("chmod", &["600", &key]).unwrap();
    run("git", &["init", "-q", &path("repo")]).unwrap();
    let inside = path("repo/key.pem");
    run("cp", &["-p", &key, &inside]).unwrap();
    assert!(package(&inside, "1.2.0").unwrap_err().contains("git"));
}
