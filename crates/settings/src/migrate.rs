//! Migrate settings from the legacy directory into the new directory via
//! copy-to-staging and atomic directory rename, leaving the legacy directory intact.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub enum Migration {
    /// No migration was needed (no legacy data, or new directory already has files).
    NotNeeded(PathBuf),
    /// Legacy data was copied and atomically moved into the new directory.
    Migrated(PathBuf),
    /// Migration failed; fall back to the legacy directory without creating the new one.
    Fallback { dir: PathBuf, error: io::Error },
}

impl Migration {
    pub fn dir(&self) -> &Path {
        match self {
            Self::NotNeeded(dir) | Self::Migrated(dir) | Self::Fallback { dir, .. } => dir,
        }
    }
}

/// Returns the temporary staging directory path next to `new_dir`.
pub fn staging_dir(new_dir: &Path) -> PathBuf {
    let mut name = new_dir.file_name().unwrap_or_default().to_os_string();
    name.push(".migrating");
    new_dir.with_file_name(name)
}

/// Prepare the settings directory, migrating from `old_dir` to `new_dir` if needed.
///
/// - Preserves `old_dir` untouched.
/// - Skips if `new_dir` already contains any entries.
/// - Removes an empty `new_dir` before renaming the completed staging copy.
/// - Removes any leftover staging directory from an interrupted run and re-copies.
/// - On failure, cleans up the staging directory and falls back to `old_dir`
///   without creating `new_dir`, so the next startup can retry.
pub fn prepare(old_dir: &Path, new_dir: &Path) -> Migration {
    prepare_with(old_dir, new_dir, copy_file_synced)
}

/// Testable entry point allowing callers to inject file copy behavior.
pub fn prepare_with<F>(old_dir: &Path, new_dir: &Path, mut copy_file: F) -> Migration
where
    F: FnMut(&Path, &Path) -> io::Result<()>,
{
    let old_has_files = match dir_has_entries(old_dir) {
        Ok(Some(true)) => true,
        Ok(_) => return Migration::NotNeeded(new_dir.to_path_buf()),
        Err(error) => {
            // If old_dir cannot be inspected, fall through only if it does not exist.
            if error.kind() == io::ErrorKind::NotFound {
                return Migration::NotNeeded(new_dir.to_path_buf());
            }
            return Migration::Fallback { dir: old_dir.to_path_buf(), error };
        }
    };
    debug_assert!(old_has_files);

    match dir_has_entries(new_dir) {
        Ok(Some(true)) => return Migration::NotNeeded(new_dir.to_path_buf()),
        Ok(Some(false)) | Ok(None) => {}
        Err(error) => {
            return Migration::Fallback { dir: old_dir.to_path_buf(), error };
        }
    }

    let staging = staging_dir(new_dir);
    match copy_and_swap(old_dir, new_dir, &staging, &mut copy_file) {
        Ok(()) => Migration::Migrated(new_dir.to_path_buf()),
        Err(error) => {
            let _ = remove_path(&staging);
            Migration::Fallback { dir: old_dir.to_path_buf(), error }
        }
    }
}

/// Returns:
/// - `Ok(None)` if path does not exist,
/// - `Ok(Some(false))` if path is an empty directory,
/// - `Ok(Some(true))` if path is a non-empty directory,
/// - `Err(_)` if path exists as a non-directory or cannot be read.
fn dir_has_entries(path: &Path) -> io::Result<Option<bool>> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !meta.is_dir() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("路径不是目录：{}", path.display())));
    }
    let mut entries = fs::read_dir(path)?;
    Ok(Some(entries.next().transpose()?.is_some()))
}

fn remove_path(path: &Path) -> io::Result<()> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn copy_and_swap<F>(old_dir: &Path, new_dir: &Path, staging: &Path, copy_file: &mut F) -> io::Result<()>
where
    F: FnMut(&Path, &Path) -> io::Result<()>,
{
    if let Some(parent) = new_dir.parent() {
        fs::create_dir_all(parent)?;
    }
    remove_path(staging)?;
    fs::create_dir(staging)?;
    copy_tree(old_dir, staging, copy_file)?;

    // Remove empty target directory if present so rename succeeds on all platforms.
    match fs::symlink_metadata(new_dir) {
        Ok(meta) if meta.is_dir() => fs::remove_dir(new_dir)?,
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("目标路径不是目录：{}", new_dir.display()),
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    fs::rename(staging, new_dir)?;
    Ok(())
}

fn copy_tree<F>(src: &Path, dst: &Path, copy_file: &mut F) -> io::Result<()>
where
    F: FnMut(&Path, &Path) -> io::Result<()>,
{
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(".tmp") {
            continue;
        }
        let from = entry.path();
        let meta = fs::symlink_metadata(&from)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        let to = dst.join(name);
        if meta.is_dir() {
            fs::create_dir(&to)?;
            copy_tree(&from, &to, copy_file)?;
        } else if meta.is_file() {
            copy_file(&from, &to)?;
        }
    }
    Ok(())
}

fn copy_file_synced(from: &Path, to: &Path) -> io::Result<()> {
    let mut input = fs::File::open(from)?;
    let mut output = fs::File::create(to)?;
    io::copy(&mut input, &mut output)?;
    output.sync_all()?;
    Ok(())
}
