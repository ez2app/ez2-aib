//! Putting a new file in place so a power cut cannot leave half of it (DESIGN-durable-replace-
//! c2f0b-1128 r1; 3e53b PRE-READ-durable-replace 0/0/1/2). aibd writes a temp file beside the
//! target and renames it over; without a flush the rename can reach the disk before the bytes do,
//! and without a folder flush the rename itself can be lost.
//!
//! - [`sync_file`]: the file's bytes to the disk. Opened for writing (not truncated, not
//!   created): Windows' `FlushFileBuffers` needs `GENERIC_WRITE` and refuses a read-only handle
//!   (3e53b L1). On macOS std's `sync_all` is `F_FULLFSYNC` (past the drive's cache).
//! - [`replace`]: [`sync_file`] on the temp file, then the rename. Unix: `rename`, then the
//!   folder is flushed. Windows: `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING |
//!   MOVEFILE_WRITE_THROUGH` (returns once the move is on the disk; Windows has no folder flush).
//! - [`rename`]: the same without flushing the file, for a name change of a file whose bytes did
//!   not change (`.prev` swaps).
//!
//! A failed folder flush is not an error: the rename has happened, and a caller told it failed
//! would remove a temp file that is no longer there. It is handed back in [`Placed`] for the
//! caller to log (3e53b Q1).

use std::io;
use std::path::Path;

/// What [`replace`] / [`rename`] did after the file was in place.
#[derive(Debug)]
pub struct Placed {
    /// Unix: the folder flush failed (the file is in place). Always `None` on Windows.
    pub dir_sync: Option<io::Error>,
}

/// Flush `p`'s bytes to the disk.
pub fn sync_file(p: &Path) -> io::Result<()> {
    #[cfg(test)]
    seen::note("file", p);
    std::fs::OpenOptions::new().write(true).open(p)?.sync_all()
}

/// Flush `tmp`, then put it at `dst` (replacing what is there). On an error `tmp` is left for the
/// caller to remove; `dst` is untouched unless the move itself happened.
pub fn replace(tmp: &Path, dst: &Path) -> io::Result<Placed> {
    sync_file(tmp)?;
    rename(tmp, dst)
}

/// Rename `from` to `dst` (replacing it) and make the rename itself survive a power cut.
pub fn rename(from: &Path, dst: &Path) -> io::Result<Placed> {
    move_durable(from, dst)?;
    Ok(Placed {
        dir_sync: sync_parent(dst).err(),
    })
}

#[cfg(windows)]
fn move_durable(from: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let a: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let b: Vec<u16> = dst.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: both are NUL-terminated UTF-16 paths that live for the whole call; the flags are
    // two documented MOVEFILE_ values.
    let ok = unsafe {
        MoveFileExW(
            a.as_ptr(),
            b.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn move_durable(from: &Path, dst: &Path) -> io::Result<()> {
    std::fs::rename(from, dst)
}

#[cfg(windows)]
fn sync_parent(_dst: &Path) -> io::Result<()> {
    // MOVEFILE_WRITE_THROUGH already waited for the move; a folder cannot be flushed here
    Ok(())
}

#[cfg(not(windows))]
fn sync_parent(dst: &Path) -> io::Result<()> {
    let dir = match dst.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    #[cfg(test)]
    seen::note("dir", dir);
    std::fs::File::open(dir)?.sync_all()
}

/// Test hook: which paths were flushed, in order (this thread only).
#[cfg(test)]
pub(crate) mod seen {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    thread_local! {
        static SEEN: RefCell<Vec<(&'static str, PathBuf)>> = const { RefCell::new(Vec::new()) };
    }
    pub fn note(kind: &'static str, p: &Path) {
        SEEN.with(|s| s.borrow_mut().push((kind, p.to_path_buf())));
    }
    pub fn take() -> Vec<(&'static str, PathBuf)> {
        SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("aib-durable-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn replace_puts_the_new_bytes_in_place_and_the_temp_is_gone() {
        let d = tmpdir("new");
        let (tmp, dst) = (d.join("a.tmp"), d.join("a"));
        std::fs::write(&tmp, b"new").unwrap();
        let _ = seen::take();
        let placed = replace(&tmp, &dst).unwrap();
        assert!(placed.dir_sync.is_none());
        assert_eq!(std::fs::read(&dst).unwrap(), b"new");
        assert!(!tmp.exists());
        let s = seen::take();
        assert_eq!(
            s.first(),
            Some(&("file", tmp.clone())),
            "the temp file is flushed first"
        );
        #[cfg(not(windows))]
        assert_eq!(s.get(1), Some(&("dir", d.clone())), "then its folder");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn replace_over_an_existing_file() {
        let d = tmpdir("over");
        let (tmp, dst) = (d.join("b.tmp"), d.join("b"));
        std::fs::write(&dst, b"old").unwrap();
        std::fs::write(&tmp, b"newer").unwrap();
        replace(&tmp, &dst).unwrap();
        assert_eq!(std::fs::read(&dst).unwrap(), b"newer");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_temp_is_an_error_and_the_target_is_untouched() {
        let d = tmpdir("missing");
        let dst = d.join("c");
        std::fs::write(&dst, b"keep").unwrap();
        assert!(replace(&d.join("c.tmp"), &dst).is_err());
        assert_eq!(std::fs::read(&dst).unwrap(), b"keep");
        let _ = std::fs::remove_dir_all(&d);
    }

    // 3e53b L1: the flush opens for writing. On Windows a read-only handle cannot be flushed
    // (FlushFileBuffers needs GENERIC_WRITE), so a plain file must flush, and a file marked
    // read-only is refused instead of looking flushed. Windows only: as root on Unix a read-only
    // mode does not stop the open.
    #[cfg(windows)]
    #[test]
    fn a_read_only_open_is_not_what_sync_uses() {
        let d = tmpdir("ro");
        let p = d.join("ro");
        std::fs::write(&p, b"x").unwrap();
        let mut perm = std::fs::metadata(&p).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&p, perm.clone()).unwrap();
        assert!(sync_file(&p).is_err());
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        std::fs::set_permissions(&p, perm).unwrap();
        assert!(sync_file(&p).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rename_keeps_the_bytes_and_flushes_the_folder() {
        let d = tmpdir("ren");
        let (a, b) = (d.join("x"), d.join("x.prev"));
        std::fs::write(&a, b"same").unwrap();
        let _ = seen::take();
        rename(&a, &b).unwrap();
        assert_eq!(std::fs::read(&b).unwrap(), b"same");
        let s = seen::take();
        assert!(
            s.iter().all(|(k, _)| *k != "file"),
            "a rename does not flush the file"
        );
        #[cfg(not(windows))]
        assert_eq!(s, vec![("dir", d.clone())]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
