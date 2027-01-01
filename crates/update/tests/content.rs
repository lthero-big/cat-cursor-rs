mod common;
use cat_update::{
    content::{self, Status, Store, BUILTIN},
    Config, Error, Version,
};
use common::{
    client, key,
    server::{Fault, Server},
};
use ed25519_dalek::Signer;
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Duration};

fn store(root: &Path, url: &str, builtin: Version) -> Store {
    Store::new(
        Config {
            app: "deskpaw".into(),
            exe: root.join("desk.exe"),
            current: Version(1, 0, 0),
            base_url: url.into(),
            public_key: key().verifying_key().to_bytes(),
            download_timeout: Duration::from_secs(5),
        },
        builtin,
    )
    .unwrap()
}
fn publish(root: &Path, n: u32, app: &str, min: &str, data: &[u8]) {
    let file = format!("deskpaw-content-{n}.0.0.paw");
    let payload = serde_json::json!({
        "app": app, "minimum": min, "version": format!("{n}.0.0"),
        "file": file, "size": data.len(), "sha256": common::hex(&Sha256::digest(data))
    })
    .to_string();
    let sig = common::hex(&key().sign(payload.as_bytes()).to_bytes());
    fs::write(root.join(file), data).unwrap();
    fs::write(root.join("content.manifest"), format!("{sig}\n{payload}")).unwrap();
}
fn entry(name: &str, data: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    for f in [name.as_bytes(), data] {
        out.extend((f.len() as u32).to_le_bytes());
        out.extend(f);
    }
    out
}
const CAT: &str = include_str!("../../core/characters/01-midnight.json");
const HAT: &str = include_str!("../../core/outfits/11-santa-hat.json");

#[test]
fn signed_snapshots_over_local_http() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let server = Server::start(root, 0, Fault::None).unwrap();
    let s = store(root, &server.base_url, BUILTIN);
    let http = client(Duration::from_secs(5));
    assert!(matches!(s.refresh(&*http), Ok(Status::Current)));
    assert!(!root.join("desk.content").exists());
    let mut data = entry("characters/new.json", CAT.replace("midnight", "new-cat").as_bytes());
    data.extend(entry("outfits/new.json", HAT.replace("santa-hat", "new-hat").as_bytes()));
    data.extend(entry("characters/old.json", CAT.replace("Midnight", "Updated").as_bytes()));
    let app = "deskpaw-content";
    publish(root, 1, "deskpaw", "0.1.0", &data);
    assert!(matches!(s.refresh(&*http), Err(Error::BadManifest(_))));
    publish(root, 1, app, "2.0.0", &data);
    assert!(matches!(s.refresh(&*http), Ok(Status::RequiresSoftware(Version(2, 0, 0)))));
    publish(root, 1, app, "0.1.0", &data);
    fs::copy(root.join("content.manifest"), root.join("update.manifest")).unwrap();
    let software = cat_update::Updater::new(Config {
        app: "deskpaw".into(),
        exe: root.join("desk.exe"),
        current: BUILTIN,
        base_url: server.base_url.clone(),
        public_key: key().verifying_key().to_bytes(),
        download_timeout: Duration::from_secs(5),
    })
    .unwrap();
    assert!(matches!(software.check(&*http), Err(Error::BadManifest(_))));
    for fault in [Fault::Truncate, Fault::Tamper] {
        let bad = Server::start(root, 0, fault).unwrap();
        assert!(matches!(
            store(root, &bad.base_url, BUILTIN).refresh(&*http),
            Err(Error::Interrupted | Error::Corrupt)
        ));
    }
    let Status::Installed(c) = s.refresh(&*http).unwrap() else { panic!() };
    assert_eq!(c.selected("new-cat").id, "new-cat");
    assert!(c.wardrobe.get("new-hat").is_some());
    assert_eq!(c.selected("midnight").name, "Updated");
    let upgraded = store(root, &server.base_url, Version(1, 1, 0)).load().unwrap();
    assert_eq!(upgraded.selected("midnight").name, "Midnight");
    assert!(upgraded.wardrobe.get("new-hat").is_some());
    assert!(matches!(s.refresh(&*http), Ok(Status::Current)));
    let manifest = root.join("content.manifest");
    let mut broken = fs::read(&manifest).unwrap();
    broken[0] = b'z';
    fs::write(manifest, broken).unwrap();
    assert!(matches!(s.refresh(&*http), Err(Error::BadSignature)));
    for bad in [
        entry("characters/../x.json", CAT.as_bytes()),
        entry("characters/x.json", &vec![0; 65537]),
        entry("outfits/x.exe", HAT.as_bytes()),
        entry("/characters/x.json", CAT.as_bytes()),
        [entry("characters/a.json", CAT.as_bytes()), entry("characters/b.json", CAT.as_bytes())].concat(),
    ] {
        publish(root, 2, app, "0.1.0", &bad);
        assert!(s.refresh(&*http).is_err());
        assert_eq!(s.load().unwrap().version, Version(1, 0, 0));
    }
    publish(root, 2, app, "0.1.0", &entry("characters/x.json", CAT.as_bytes()));
    fs::write(root.join("desk.content/b.tmp"), b"partial").unwrap();
    assert_eq!(s.load().unwrap().version, Version(1, 0, 0));
    let Status::Installed(next) = s.refresh(&*http).unwrap() else { panic!() };
    assert_ne!(next.selected("new-cat").id, "new-cat");
    assert!(next.wardrobe.get("new-hat").is_none());
    fs::write(root.join("desk.content/b.pack"), b"broken").unwrap();
    assert_eq!(s.load().unwrap().version, Version(1, 0, 0));
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    assert!(matches!(store(root, &url, BUILTIN).refresh(&*http), Err(Error::Offline)));
}

#[test]
fn picture_requires_decodable_bounded_png() {
    let mut c: serde_json::Value = serde_json::from_str(CAT).unwrap();
    c["kind"] = "picture".into();
    for field in ["body", "coat", "ears", "eyes", "tail"] {
        c.as_object_mut().unwrap().remove(field);
    }
    c["picture"] = serde_json::json!({"file":"x.png","placement":"centered"});
    let json = entry("characters/x.json", c.to_string().as_bytes());
    for width in [0, 32, 1025] {
        let mut png = std::io::Cursor::new(Vec::new());
        if width > 0 {
            image::RgbaImage::new(width, 32).write_to(&mut png, image::ImageFormat::Png).unwrap();
        } else {
            png.get_mut().extend(b"\x89PNG\r\n\x1a\n");
        }
        let mut data = json.clone();
        data.extend(entry("characters/x.png", png.get_ref()));
        let result = content::decode(&data, Version(1, 0, 0), BUILTIN);
        assert_eq!(result.is_ok(), width == 32, "{:?}", result.err());
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "单独运行，测量目录初始化，不含 Windows 窗口和 GPU"]
fn startup() {
    let root = tempfile::tempdir().unwrap();
    let s = store(root.path(), content::URL, BUILTIN);
    let measure = |label: &str| {
        let mut times = Vec::new();
        for _ in 0..101 {
            let start = std::time::Instant::now();
            let loaded = if label == "baseline" { None } else { s.load() };
            if loaded.is_none() {
                std::hint::black_box(cat_core::builtins());
                std::hint::black_box(cat_core::Wardrobe::builtin());
            }
            times.push(start.elapsed());
            if times.len() == 101 {
                let stat = fs::read_to_string("/proc/self/status").unwrap();
                times.sort();
                println!("{label} {:?} {}", times[50], stat.lines().find(|line| line.starts_with("VmRSS:")).unwrap());
                std::hint::black_box(&loaded);
            }
        }
    };
    measure("baseline");
    measure("empty");
    let site = tempfile::tempdir().unwrap();
    let server = Server::start(site.path(), 0, Fault::None).unwrap();
    let mut data = entry("characters/c.json", CAT.replace("midnight", "new-cat").as_bytes());
    data.extend(entry("outfits/h.json", HAT.replace("santa-hat", "new-hat").as_bytes()));
    publish(site.path(), 1, "deskpaw-content", "0.1.0", &data);
    store(root.path(), &server.base_url, BUILTIN).refresh(&*client(Duration::from_secs(5))).unwrap();
    measure("installed");
}
