//! 独立于软件更新的内容快照。后台完成全部校验后，主线程可以一次替换整个 Catalog。
use super::*;
use std::io::Read;
mod pack;
use pack::LIMIT;
pub use pack::{decode, pack, Catalog};

pub const URL: &str = "https://github.com/lthero-big/deskpaw/releases/download/content-v1";
pub const BUILTIN: Version = Version(0, 1, 0);
const PURPOSE: &str = "deskpaw-content";
const NAME: &str = "content.manifest";
const SLOTS: [&str; 2] = ["a.pack", "b.pack"];

pub struct Store {
    updater: Updater,
    builtin: Version,
}

pub enum Status {
    /// 尚未发布过内容包（清单 404），不属于失败。
    NoRelease,
    Current,
    RequiresSoftware(Version),
    Installed(Catalog),
}

impl Store {
    /// config.current 是软件版本。内容版本单独比较。
    pub fn new(mut config: Config, builtin: Version) -> Result<Self> {
        config.app = PURPOSE.into();
        let mut updater = Updater::new(config)?;
        updater.dir = updater.config.exe.with_extension("content");
        Ok(Self { updater, builtin })
    }

    fn minimum(m: &Manifest) -> Result<Version> {
        if m.size == 0 || m.size > LIMIT as u64 || m.file != format!("{PURPOSE}-{}.paw", m.version) {
            return Err(Error::Corrupt);
        }
        m.minimum.ok_or_else(|| Error::BadManifest("缺少最低软件版本".into()))
    }

    fn read(&self, slot: &str) -> Result<Catalog> {
        let mut file = File::open(self.updater.path(slot))?;
        let mut len = [0; 4];
        file.read_exact(&mut len)?;
        let len = u32::from_le_bytes(len) as usize;
        if len > MANIFEST_LIMIT {
            return Err(Error::Corrupt);
        }
        let mut signed = vec![0; len];
        file.read_exact(&mut signed)?;
        let m = Manifest::verify(&signed, &self.updater.key, PURPOSE)?;
        if Self::minimum(&m)? > self.updater.config.current {
            return Err(Error::Corrupt);
        }
        let mut data = Vec::new();
        file.take(m.size + 1).read_to_end(&mut data)?;
        if data.len() as u64 != m.size || files::hex(&Sha256::digest(&data)) != m.sha256 {
            return Err(Error::Corrupt);
        }
        decode(&data, m.version, self.builtin)
    }

    fn latest(&self) -> Option<(usize, Catalog)> {
        SLOTS
            .iter()
            .enumerate()
            .filter_map(|(i, name)| self.read(name).ok().map(|c| (i, c)))
            .max_by_key(|(_, c)| c.version)
    }

    /// 没有可用包时调用方沿用内置数据。启动时不联网、不创建目录。
    pub fn load(&self) -> Option<Catalog> {
        if !self.updater.dir.is_dir() {
            return None;
        }
        self.latest().map(|(_, c)| c)
    }

    /// 下载前先确认内容目录可写，避免目录不可写时反复下载。
    pub fn check_writable(&self) -> Result<()> {
        let target = if self.updater.dir.is_dir() {
            self.updater.dir.as_path()
        } else {
            self.updater.config.exe.parent().unwrap()
        };
        let probe = target.join(format!(".content-probe-{}", std::process::id()));
        let created = OpenOptions::new().write(true).create(true).truncate(true).open(&probe).map(drop);
        files::writable(created.and_then(|()| fs::remove_file(&probe)), target)
    }

    pub fn refresh(&self, http: &dyn Http) -> Result<Status> {
        let u = &self.updater;
        let (signed, m) = match u.fetch_manifest(http, NAME) {
            Err(Error::Http(404)) => return Ok(Status::NoRelease),
            other => other?,
        };
        let minimum = Self::minimum(&m)?;
        if self.load().is_some_and(|c| c.version >= m.version) {
            return Ok(Status::Current);
        }
        if minimum > u.config.current {
            return Ok(Status::RequiresSoftware(minimum));
        }
        self.check_writable()?;

        let mut record = Vec::with_capacity(4 + signed.len() + m.size as usize);
        record.extend((signed.len() as u32).to_le_bytes());
        record.extend(signed);
        let start = record.len();
        u.fetch(http, &m.file, u.config.download_timeout, &mut |chunk| {
            if chunk.len() > m.size as usize - (record.len() - start) {
                return Err(Error::Corrupt);
            }
            record.extend(chunk);
            Ok(())
        })?;
        let body = &record[start..];
        if body.len() as u64 != m.size {
            return Err(Error::Interrupted);
        }
        if files::hex(&Sha256::digest(body)) != m.sha256 {
            return Err(Error::Corrupt);
        }
        let catalog = decode(body, m.version, self.builtin)?;

        // 下载时不占锁。提交前重新检查，避免慢请求覆盖另一进程刚装的包。
        let _lock = u.lock()?;
        let target = match self.latest() {
            Some((_, c)) if c.version >= m.version => return Ok(Status::Current),
            Some((i, _)) => 1 - i,
            None => 0,
        };
        write_atomic(&u.path(SLOTS[target]), &record)?;
        Ok(Status::Installed(catalog))
    }
}
