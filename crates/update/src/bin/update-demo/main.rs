//! 演示更新接口的测试程序：`update-demo <网址> <公钥>`，从标准输入逐行读命令。
//!
//! 版本号写在自己文件的末尾（`DEMO-VERSION=1.2.3`），测试因此不必编译两次就能得到两个版本。

#[cfg(not(windows))]
mod plain_http;

use cat_update::{parse_public_key, Check, Config, Updater, Version};
use std::{io::BufRead, time::Duration};

fn own_version(exe: &std::path::Path) -> Option<Version> {
    let data = std::fs::read(exe).ok()?;
    let tail = String::from_utf8_lossy(&data[data.len().saturating_sub(64)..]).into_owned();
    tail.rsplit_once("DEMO-VERSION=")?.1.parse().ok()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let exe = std::env::current_exe().unwrap();
    let current = own_version(&exe).unwrap_or(Version(0, 0, 0));
    let updater = Updater::new(Config {
        app: "demo".into(),
        exe,
        current,
        base_url: args[1].clone(),
        public_key: parse_public_key(&args[2]).expect("公钥无效"),
        download_timeout: Duration::from_secs(60),
    })
    .unwrap();
    #[cfg(windows)]
    let http = cat_update::WinHttp::new(Duration::from_secs(10));
    #[cfg(not(windows))]
    let http = plain_http::PlainHttp::new(Duration::from_secs(10));

    for line in std::io::stdin().lock().lines() {
        let result = match line.unwrap().trim() {
            "version" => Ok(current.to_string()),
            "recover" => updater.recover().map(|s| format!("{s:?}")),
            "check" => updater.check(&http).map(|c| match c {
                Check::Available(update) => format!("Available({})", update.version()),
                other => format!("{other:?}"),
            }),
            "download" => updater.check(&http).and_then(|c| match c {
                Check::Available(update) => updater.download(&http, &update).map(|()| "done".into()),
                other => Ok(format!("{other:?}")),
            }),
            "install" => updater.install().map(|v| v.to_string()),
            "confirm" => updater.confirm().map(|()| "done".into()),
            "rollback" => updater.rollback().map(|v| v.to_string()),
            "quit" => return,
            other => Ok(format!("未知命令：{other}")),
        };
        match result {
            Ok(text) => println!("{text}"),
            Err(error) => println!("error: {error}"),
        }
    }
}
