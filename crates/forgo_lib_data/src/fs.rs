//! Writing files whole or not at all.

use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Replaces the file at `path` with `bytes`, so that a reader sees the old
/// file or the new one, never half of either, and a crash leaves one or
/// the other. The new file keeps the old one's permissions; `path` may be
/// a link, and the file it leads to is the one replaced.
///
/// The bytes go to a temporary file beside it (`.name.<pid>.<n>.tmp`),
/// which is flushed to disk, then renamed over it; on Unix the directory
/// is flushed too, so the rename lasts.
///
/// # Errors
///
/// As the file system's, if `path` doesn't exist or can't be written; the
/// temporary file is removed.
pub fn write_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let path = &std::fs::canonicalize(path)?;
    let permissions = std::fs::metadata(path)?.permissions();
    replace(path, bytes, Some(permissions))
}

/// Writes `bytes` to `path` as [`write_atomically`] does, making the file
/// (and its directories) if it doesn't exist yet.
///
/// # Errors
///
/// As the file system's.
pub fn create_atomically(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    match std::fs::canonicalize(path) {
        Ok(_) => write_atomically(path, bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)?;
            }
            replace(path, bytes, None)
        }
        Err(e) => Err(e),
    }
}

fn replace(
    path: &Path,
    bytes: &[u8],
    permissions: Option<std::fs::Permissions>,
) -> std::io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = path.with_file_name(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        file.write_all(bytes)?;
        if let Some(p) = permissions {
            file.set_permissions(p)?;
        }
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, path)?;
        // The rename itself is durable once the directory is flushed (on
        // Unix; Windows can't open a directory as a file).
        #[cfg(unix)]
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty())
            && let Ok(d) = std::fs::File::open(dir)
        {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}
