//! 磁盘操作。每个会改动磁盘的动作前都有 `step()`，测试借它模拟在该处断电。

use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[cfg(not(test))]
pub fn step() {}
#[cfg(test)]
pub use crash::step;

/// 测试用：让第 N 步之前“断电”，或假装文件系统不支持硬链接。
#[cfg(test)]
pub mod crash {
    use std::cell::Cell;
    thread_local! {
        pub static LEFT: Cell<Option<usize>> = const { Cell::new(None) };
        pub static NO_LINKS: Cell<bool> = const { Cell::new(false) };
    }
    pub struct PowerCut;
    pub fn step() {
        match LEFT.get() {
            Some(0) => std::panic::resume_unwind(Box::new(PowerCut)),
            Some(n) => LEFT.set(Some(n - 1)),
            None => {}
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 文件的长度与 SHA-256。
pub fn digest(path: &Path) -> io::Result<(u64, String)> {
    let mut file = File::open(path)?;
    let (mut hash, mut size, mut buf) = (Sha256::new(), 0, vec![0; 64 * 1024]);
    loop {
        match file.read(&mut buf)? {
            0 => return Ok((size, hex(&hash.finalize()))),
            n => {
                hash.update(&buf[..n]);
                size += n as u64;
            }
        }
    }
}

/// 写到临时文件再改名，不会留下写了一半的内容。
pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let temp = path.with_extension("tmp");
    step();
    let mut file = File::create(&temp)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    rename(&temp, path)?;
    Ok(())
}

/// 杀毒软件可能短暂占用刚写好的文件，Windows 上稍等再试。
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    step();
    let mut tries = if cfg!(windows) { 10 } else { 1 };
    loop {
        tries -= 1;
        match fs::rename(from, to) {
            Err(e) if tries > 0 && e.kind() != io::ErrorKind::NotFound => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

/// 删除文件。Windows 不允许删除正在运行的程序，此时改名为 `trash-N`，以后再清理。
pub fn discard(path: &Path) -> io::Result<()> {
    step();
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => rename(path, &unused_trash(path.parent().unwrap())),
        _ => Ok(()),
    }
}

pub fn unused_trash(dir: &Path) -> PathBuf {
    (0..).map(|n| dir.join(format!("trash-{n}"))).find(|p| !p.exists()).unwrap()
}

pub fn empty_trash(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with("trash-") {
            step();
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// 用 `new` 换下 `exe`，换下来的文件放到 `backup`。出错时 `exe` 保持原样。
///
/// 先给旧文件加一个硬链接当备份，再用一次改名直接覆盖，`exe` 这个路径上始终有完整的程序。
/// 文件系统不支持时退回两次改名，中间有极短的时间没有 `exe`，由 `recover` 补救。
pub fn swap(new: &Path, exe: &Path, backup: &Path) -> Result<()> {
    if !exe.exists() {
        return Ok(rename(new, exe)?);
    }
    discard(backup)?;
    if link(exe, backup).is_ok() {
        if rename(new, exe).is_ok() {
            return Ok(());
        }
        discard(backup)?;
    }
    rename(exe, backup)?;
    if let Err(error) = rename(new, exe) {
        rename(backup, exe)?;
        return Err(error.into());
    }
    Ok(())
}

fn link(exe: &Path, backup: &Path) -> io::Result<()> {
    step();
    #[cfg(test)]
    if crash::NO_LINKS.get() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    fs::hard_link(exe, backup)
}

/// 把“没有写入权限”从一般的磁盘错误里分出来。
pub fn writable(result: io::Result<()>, dir: &Path) -> Result<()> {
    result.map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Error::NotWritable(dir.into()),
        _ => e.into(),
    })
}
