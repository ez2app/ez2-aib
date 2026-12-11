//! F4 (SPEC-paste-any-file-39ac5-1211 r0; afb95 REVIEW-spec-paste-any-file L1): a file the
//! person dropped on the page is moved from aibd's own folder into a seat's `附件/` and never
//! over a file already there; how many names a file has; the system's "from the internet" mark.
//!
//! - **Move without replacing**: `renameatx_np(RENAME_EXCL)` (macOS), `renameat2(RENAME_NOREPLACE)`
//!   (Linux), each between two open folders; `MoveFileExW` with no flag (Windows: no
//!   `MOVEFILE_REPLACE_EXISTING`, no `MOVEFILE_COPY_ALLOWED`). A name already there is
//!   `AlreadyExists`; another disk is `CrossesDevices` (the caller copies).
//! - **Names of a file**: `GetFileInformationByHandle` → `nNumberOfLinks` (Windows; Unix reads
//!   `st_nlink` with plain `std`).
//! - **Mark**: `fsetxattr(com.apple.quarantine)` on the open file (macOS); Windows writes the
//!   `Zone.Identifier` stream with plain `std` in aibd. A hint only: the wall is that aibd opens
//!   nothing and gives no execute bit.
//!
//! (`stdio.h`, `sys/xattr.h`, `winbase.h`, `fileapi.h`: public.)

use std::io;

/// Move `from` (in the folder `from_dir`) to `to` (in `to_dir`), never over a file at `to`.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn move_no_replace(
    from_dir: std::os::fd::BorrowedFd<'_>,
    from: &std::ffi::CStr,
    to_dir: std::os::fd::BorrowedFd<'_>,
    to: &std::ffi::CStr,
) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    #[cfg(target_os = "macos")]
    // SAFETY: both folders are open for the call; both names are NUL-ended C strings that live
    // for it. RENAME_EXCL: an existing `to` is EEXIST, never replaced.
    let r = unsafe {
        libc::renameatx_np(
            from_dir.as_raw_fd(),
            from.as_ptr(),
            to_dir.as_raw_fd(),
            to.as_ptr(),
            libc::RENAME_EXCL,
        )
    };
    #[cfg(target_os = "linux")]
    // SAFETY: as above; RENAME_NOREPLACE: an existing `to` is EEXIST, never replaced.
    let r = unsafe {
        libc::renameat2(
            from_dir.as_raw_fd(),
            from.as_ptr(),
            to_dir.as_raw_fd(),
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Move `from` to `to`, never over a file at `to` and never to another disk.
#[cfg(windows)]
pub fn move_no_replace(from: &std::path::Path, to: &std::path::Path) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let (f, t) = (
        crate::fileid::wide_path(from)?,
        crate::fileid::wide_path(to)?,
    );
    // SAFETY: two NUL-ended UTF-16 paths that live for the call. Flags 0: no replacing, no
    // copying to another volume.
    let ok = unsafe { MoveFileExW(f.as_ptr(), t.as_ptr(), 0) };
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// How many names (hard links) the open file `f` has.
#[cfg(windows)]
pub fn links(f: &std::fs::File) -> io::Result<u32> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is `f`'s, open for the call; `info` is writable for it.
    let ok = unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(info.nNumberOfLinks)
}

/// The quarantine attribute's name (macOS).
#[cfg(target_os = "macos")]
const QUARANTINE: &std::ffi::CStr = c"com.apple.quarantine";

/// Mark the open file `f` as downloaded (`com.apple.quarantine`: `0083;<hex seconds>;AIB;`), so
/// the system asks before it is opened from Finder.
#[cfg(target_os = "macos")]
pub fn mark_downloaded(f: &std::fs::File, now_secs: u64) -> io::Result<()> {
    use std::os::fd::AsRawFd;
    let v = format!("0083;{now_secs:08x};AIB;");
    // SAFETY: the file is open for the call; the name is a NUL-ended C string and the value a
    // buffer of `v.len()` bytes, both living for it; position 0, no options.
    let r = unsafe {
        libc::fsetxattr(
            f.as_raw_fd(),
            QUARANTINE.as_ptr(),
            v.as_ptr().cast(),
            v.len(),
            0,
            0,
        )
    };
    if r == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The quarantine mark of the open file `f`, as written (`None`: none).
#[cfg(target_os = "macos")]
pub fn downloaded_mark(f: &std::fs::File) -> io::Result<Option<String>> {
    use std::os::fd::AsRawFd;
    let mut buf = [0u8; 256];
    // SAFETY: the file is open for the call; `buf` is writable for its length; position 0, no
    // options.
    let n = unsafe {
        libc::fgetxattr(
            f.as_raw_fd(),
            QUARANTINE.as_ptr(),
            buf.as_mut_ptr().cast(),
            buf.len(),
            0,
            0,
        )
    };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.raw_os_error() == Some(libc::ENOATTR) {
            Ok(None)
        } else {
            Err(e)
        };
    }
    let n = usize::try_from(n).map_err(|_| io::Error::other("size"))?;
    Ok(Some(
        String::from_utf8_lossy(&buf[..n.min(buf.len())]).into_owned(),
    ))
}

#[cfg(all(test, any(target_os = "macos", target_os = "linux")))]
mod tests {
    use super::*;
    use std::os::fd::AsFd;
    use std::path::PathBuf;

    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir()
                .join(format!("aib-sys-attachfile-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(p.join("a")).expect("tmp");
            std::fs::create_dir_all(p.join("b")).expect("tmp");
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A file at the name already is never replaced; a free name is moved to.
    #[test]
    fn a_move_never_replaces_a_file_already_there() {
        let t = Tmp::new("noreplace");
        std::fs::write(t.0.join("a/x"), b"new").unwrap();
        std::fs::write(t.0.join("b/x"), b"old").unwrap();
        let a = std::fs::File::open(t.0.join("a")).unwrap();
        let b = std::fs::File::open(t.0.join("b")).unwrap();
        let e = move_no_replace(a.as_fd(), c"x", b.as_fd(), c"x").expect_err("reason: replaced");
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists, "reason: replaced");
        assert_eq!(
            std::fs::read(t.0.join("b/x")).unwrap(),
            b"old",
            "reason: replaced"
        );
        move_no_replace(a.as_fd(), c"x", b.as_fd(), c"y").unwrap();
        assert_eq!(
            std::fs::read(t.0.join("b/y")).unwrap(),
            b"new",
            "reason: not_moved"
        );
        assert!(!t.0.join("a/x").exists(), "reason: not_moved");
    }

    /// The mark reads back as written (macOS).
    #[cfg(target_os = "macos")]
    #[test]
    fn a_file_is_marked_downloaded() {
        let t = Tmp::new("mark");
        let p = t.0.join("a/m");
        std::fs::write(&p, b"m").unwrap();
        let f = std::fs::File::open(&p).unwrap();
        assert_eq!(downloaded_mark(&f).unwrap(), None);
        mark_downloaded(&f, 0x1234).unwrap();
        assert_eq!(
            downloaded_mark(&f).unwrap().as_deref(),
            Some("0083;00001234;AIB;"),
            "reason: not_marked"
        );
    }
}
