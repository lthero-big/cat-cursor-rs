//! 在替换过程的每一步“断电”，检查重启后总能恢复。

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use files::crash::{PowerCut, LEFT, NO_LINKS};
use std::{collections::HashMap, panic::AssertUnwindSafe};

const OLD: &[u8] = b"old program";
const NEW: &[u8] = b"new program, a bit longer";

struct Memory(HashMap<String, Vec<u8>>);

impl Http for Memory {
    fn get(&self, url: &str, sink: &mut dyn FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let name = url.rsplit('/').next().unwrap();
        self.0.get(name).ok_or(Error::Http(404))?.chunks(7).try_for_each(sink)
    }
}

fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

fn server() -> Memory {
    let json = serde_json::json!({
        "app": "demo", "version": "2.0.0", "file": "demo-2.0.0.exe",
        "size": NEW.len(), "sha256": files::hex(&Sha256::digest(NEW)),
    })
    .to_string();
    let signature = files::hex(&key().sign(json.as_bytes()).to_bytes());
    Memory(HashMap::from([
        (MANIFEST.into(), format!("{signature}\n{json}").into_bytes()),
        ("demo-2.0.0.exe".into(), NEW.into()),
    ]))
}

struct Fixture {
    root: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("demo.exe"), OLD).unwrap();
        Self { root }
    }
    fn exe(&self) -> PathBuf {
        self.root.path().join("demo.exe")
    }
    fn updater(&self, current: Version) -> Updater {
        Updater::new(Config {
            app: "demo".into(),
            exe: self.exe(),
            current,
            base_url: "https://example.invalid".into(),
            public_key: key().verifying_key().to_bytes(),
            download_timeout: Duration::from_secs(5),
        })
        .unwrap()
    }
    fn v1(&self) -> Updater {
        self.updater(Version(1, 0, 0))
    }
    fn v2(&self) -> Updater {
        self.updater(Version(2, 0, 0))
    }
    fn program(&self) -> Option<Vec<u8>> {
        fs::read(self.exe()).ok()
    }
    fn leftovers(&self) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.root.path().join("demo.update"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
    fn downloaded(self) -> Self {
        let Check::Available(update) = self.v1().check(&server()).unwrap() else { panic!() };
        self.v1().download(&server(), &update).unwrap();
        self
    }
    fn installed(self) -> Self {
        assert_eq!(self.v1().install().unwrap(), Version(2, 0, 0));
        self
    }
}

/// 在第 `at` 步断电。返回 false 表示动作已经做完，没有那么多步。
fn cut_power(at: usize, action: impl FnOnce()) -> bool {
    LEFT.set(Some(at));
    let result = std::panic::catch_unwind(AssertUnwindSafe(action));
    LEFT.set(None);
    match result {
        Ok(()) => false,
        Err(cause) if cause.is::<PowerCut>() => true,
        Err(cause) => std::panic::resume_unwind(cause),
    }
}

/// 对 `action` 的每一步断电，再对随后 `recover` 的每一步断电，最后用 `verify` 检查。
fn every_cut(prepare: impl Fn() -> Fixture, action: impl Fn(&Fixture), verify: impl Fn(&Fixture, Startup)) {
    for no_links in [false, true] {
        NO_LINKS.set(no_links);
        let mut cuts = 0;
        for at in 0.. {
            let mut finished = false;
            for again in 0.. {
                let fixture = prepare();
                finished = !cut_power(at, || action(&fixture));
                // 支持硬链接时，任何时刻都有完整的程序
                assert!(no_links || fixture.program().is_some(), "第 {at} 步后没有程序");
                let recovered = !cut_power(again, || {
                    fixture.v1().recover().unwrap();
                });
                assert!(no_links || fixture.program().is_some(), "第 {at}/{again} 步后没有程序");
                let startup = fixture.v1().recover().unwrap();
                verify(&fixture, startup);
                if recovered {
                    break;
                }
            }
            if finished {
                break;
            }
            cuts += 1;
        }
        assert!(cuts >= 5, "只断了 {cuts} 次");
    }
    NO_LINKS.set(false);
}

#[test]
fn power_cut_while_downloading() {
    every_cut(
        Fixture::new,
        |f| {
            let Check::Available(update) = f.v1().check(&server()).unwrap() else { panic!() };
            f.v1().download(&server(), &update).unwrap();
        },
        |f, startup| {
            assert_eq!(startup, Startup::Normal);
            assert_eq!(f.program().unwrap(), OLD);
            let Check::Available(update) = f.v1().check(&server()).unwrap() else { panic!() };
            f.v1().download(&server(), &update).unwrap();
            assert_eq!(f.v1().ready().unwrap(), Some(Version(2, 0, 0)));
        },
    );
}

#[test]
fn power_cut_while_installing() {
    every_cut(
        || Fixture::new().downloaded(),
        |f| {
            let _ = f.v1().install().unwrap();
        },
        |f, startup| match startup {
            Startup::Normal => {
                assert_eq!(f.program().unwrap(), OLD);
                // 下载好的文件还在，可以接着装
                f.v1().install().unwrap();
                assert_eq!(f.program().unwrap(), NEW);
            }
            Startup::AwaitingConfirm(version) => {
                assert_eq!(version, Version(2, 0, 0));
                assert_eq!(f.program().unwrap(), NEW);
                f.v1().rollback().unwrap();
                assert_eq!(f.program().unwrap(), OLD);
            }
            other => panic!("{other:?}"),
        },
    );
}

#[test]
fn power_cut_while_rolling_back() {
    every_cut(
        || Fixture::new().downloaded().installed(),
        |f| {
            let _ = f.v2().rollback().unwrap();
        },
        |f, startup| {
            if let Startup::AwaitingConfirm(_) = startup {
                assert_eq!(f.program().unwrap(), NEW);
                f.v2().rollback().unwrap();
            }
            assert_eq!(f.program().unwrap(), OLD);
            assert!(matches!(f.v1().check(&server()).unwrap(), Check::Skipped(Version(2, 0, 0))));
        },
    );
}

#[test]
fn power_cut_while_confirming() {
    every_cut(
        || Fixture::new().downloaded().installed(),
        |f| f.v2().confirm().unwrap(),
        |f, _| {
            assert_eq!(f.program().unwrap(), NEW);
            f.v2().confirm().unwrap();
            assert_eq!(f.v2().recover().unwrap(), Startup::Normal);
            assert_eq!(f.leftovers(), ["lock", "state.json"]);
        },
    );
}

#[test]
fn nothing_is_written_before_the_first_update() {
    let f = Fixture::new();
    assert_eq!(f.v1().recover().unwrap(), Startup::Normal);
    f.v1().confirm().unwrap();
    f.v1().check(&server()).unwrap();
    assert!(matches!(f.v1().rollback(), Err(Error::NothingToRollBack)));
    assert_eq!(fs::read_dir(f.root.path()).unwrap().count(), 1);
}

#[test]
fn files_changed_after_download_are_not_installed() {
    let f = Fixture::new().downloaded();
    let mut data = NEW.to_vec();
    data[3] ^= 1;
    fs::write(f.root.path().join("demo.update/new.exe"), data).unwrap();
    assert_eq!(f.v1().ready().unwrap(), None);
    assert!(matches!(f.v1().install(), Err(Error::NothingToInstall)));
    assert_eq!(f.program().unwrap(), OLD);
}

/// 用户手动装了更新的版本后，之前下载好的旧更新不能再装上。
#[test]
fn staged_update_never_downgrades() {
    let f = Fixture::new().downloaded();
    let newer = f.updater(Version(3, 0, 0));
    assert!(matches!(newer.install(), Err(Error::NothingToInstall)));
    newer.recover().unwrap();
    assert_eq!(f.leftovers(), ["lock"]);
}

#[test]
fn wrong_version_is_not_confirmed() {
    let f = Fixture::new().downloaded().installed();
    assert!(matches!(f.v1().confirm(), Err(Error::WrongVersion { .. })));
    f.v1().rollback().unwrap();
    assert_eq!(f.program().unwrap(), OLD);
}

#[test]
fn a_second_updater_is_refused() {
    let f = Fixture::new().downloaded();
    let updater = f.v1();
    let _lock = updater.lock().unwrap();
    assert!(matches!(f.v1().install(), Err(Error::Busy)));
}

#[test]
fn replacing_the_program_by_hand_ends_the_update() {
    let f = Fixture::new().downloaded().installed();
    fs::write(f.exe(), b"installed by hand").unwrap();
    assert_eq!(f.v1().recover().unwrap(), Startup::Normal);
    assert_eq!(f.program().unwrap(), b"installed by hand");
}

#[test]
fn plain_http_is_only_for_local_tests() {
    let f = Fixture::new();
    for (url, ok) in [
        ("https://example.invalid/x", true),
        ("http://127.0.0.1:8000", true),
        ("http://example.invalid", false),
        ("http://127.0.0.1.example.invalid", false),
    ] {
        let config = Config { base_url: url.into(), ..f.v1().config };
        assert_eq!(Updater::new(config).is_ok(), ok, "{url}");
    }
}

#[test]
fn content_power_cuts_keep_last_complete_snapshot() {
    use content::{Store, BUILTIN};
    let root = tempfile::tempdir().unwrap();
    let store = Store::new(
        Config {
            app: "deskpaw".into(),
            exe: root.path().join("demo.exe"),
            current: Version(1, 0, 0),
            base_url: content::URL.into(),
            public_key: key().verifying_key().to_bytes(),
            download_timeout: Duration::from_secs(5),
        },
        BUILTIN,
    )
    .unwrap();
    let dir = root.path().join("input");
    fs::create_dir_all(dir.join("characters")).unwrap();
    fs::write(dir.join("characters/cat.json"), include_bytes!("../../core/characters/01-midnight.json")).unwrap();
    let body = content::pack(&dir).unwrap();
    let site = |n| {
        let file = format!("deskpaw-content-{n}.0.0.paw");
        let json = serde_json::json!({
            "app": "deskpaw-content", "minimum": "0.1.0", "version": format!("{n}.0.0"),
            "file": file, "size": body.len(), "sha256": files::hex(&Sha256::digest(&body))
        })
        .to_string();
        let sig = files::hex(&key().sign(json.as_bytes()).to_bytes());
        Memory(HashMap::from([
            ("content.manifest".into(), format!("{sig}\n{json}").into_bytes()),
            (file, body.clone()),
        ]))
    };
    store.refresh(&site(1)).unwrap();
    for at in 0..=2 {
        let cut = cut_power(at, || {
            store.refresh(&site(2)).unwrap();
        });
        assert_eq!(cut, at < 2);
        assert_eq!(store.load().unwrap().version, Version(if cut { 1 } else { 2 }, 0, 0));
    }
}
