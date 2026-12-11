//! F1 (DESIGN-fileid-6770f-1128 r0; 3e53b PRE-READ-fileid-3e53b-1128 L1–L2 / N2): which file or
//! folder a path names now, so a caller can tell "the one it looked at" from "another one put
//! there since".
//!
//! - **Windows**: `CreateFileW(FILE_READ_ATTRIBUTES, share read | write | delete, OPEN_EXISTING,
//!   FILE_FLAG_BACKUP_SEMANTICS [| FILE_FLAG_OPEN_REPARSE_POINT])`, then on that one handle
//!   `GetFileInformationByHandleEx(FileIdInfo)` (the volume serial and the 128-bit file id,
//!   unique on NTFS and ReFS) and `(FileBasicInfo)` (its attributes): the id and the kind come
//!   from the same open file (L2). The creation time, which `SetFileTime` changes and NTFS name
//!   tunnelling carries over to a new file of the same name, is not used. The handle reads
//!   attributes only and shares everything: it holds nothing back from cargo or a delete; a file
//!   another program opened with no sharing gives an error (the caller refuses).
//! - **Unix**: the device and inode (`lstat` / `stat`).
//!
//! `follow == false` names the path itself: a symlink's own id on Unix; on Windows a path that is
//! a reparse point (a junction, a mount point, a symlink) is an error, never a folder.
//! (`fileapi.h`: public.)

use std::io;
use std::path::Path;

/// What a path names: its volume, its id on that volume, and whether it is a folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileId {
    pub volume: u64,
    pub id: u128,
    pub dir: bool,
}

fn has_nul(p: &Path) -> bool {
    p.as_os_str().as_encoded_bytes().contains(&0)
}

fn nul_error() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "path_has_nul")
}

/// The id of what `p` names now; `follow` = through a link to what it leads to.
#[cfg(unix)]
pub fn of(p: &Path, follow: bool) -> io::Result<FileId> {
    use std::os::unix::fs::MetadataExt;
    if has_nul(p) {
        return Err(nul_error());
    }
    let m = if follow {
        std::fs::metadata(p)?
    } else {
        std::fs::symlink_metadata(p)?
    };
    Ok(FileId {
        volume: m.dev(),
        id: u128::from(m.ino()),
        dir: m.is_dir(),
    })
}

/// `p` as a NUL-ended wide string, with `\\?\` before a long drive path (N2).
#[cfg(windows)]
pub(crate) fn wide_path(p: &Path) -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    if has_nul(p) {
        return Err(nul_error());
    }
    let w: Vec<u16> = p.as_os_str().encode_wide().collect();
    let drive = w.len() >= 3
        && u8::try_from(w[0]).is_ok_and(|b| b.is_ascii_alphabetic())
        && w[1] == u16::from(b':')
        && w[2] == u16::from(b'\\');
    let mut out: Vec<u16> = if drive && w.len() >= 248 {
        "\\\\?\\".encode_utf16().chain(w).collect()
    } else {
        w
    };
    out.push(0);
    Ok(out)
}

/// The id of what `p` names now; `follow` = through a reparse point to what it leads to.
#[cfg(windows)]
pub fn of(p: &Path, follow: bool) -> io::Result<FileId> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileBasicInfo, FileIdInfo, GetFileInformationByHandleEx,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    /// An open handle, closed once when dropped.
    struct Open(HANDLE);
    impl Drop for Open {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a valid handle CreateFileW returned (checked before `Open` is
            // made) and is closed only here, once.
            unsafe { CloseHandle(self.0) };
        }
    }

    let wide = wide_path(p)?;
    let flags = FILE_FLAG_BACKUP_SEMANTICS
        | if follow {
            0
        } else {
            FILE_FLAG_OPEN_REPARSE_POINT
        };
    // SAFETY: `wide` is a NUL-ended UTF-16 path that lives for the call; no security
    // attributes, no template file. Attributes only are asked, every kind of sharing is given.
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            flags,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE || h.is_null() {
        return Err(io::Error::last_os_error());
    }
    let h = Open(h);
    let mut basic = FILE_BASIC_INFO::default();
    let basic_len = u32::try_from(std::mem::size_of::<FILE_BASIC_INFO>())
        .map_err(|_| io::Error::other("size"))?;
    // SAFETY: `h.0` is the open handle; `basic` is a writable FILE_BASIC_INFO of `basic_len`
    // bytes for the call (the class FileBasicInfo fills exactly that struct).
    let ok = unsafe {
        GetFileInformationByHandleEx(
            h.0,
            FileBasicInfo,
            (&mut basic as *mut FILE_BASIC_INFO).cast(),
            basic_len,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if !follow && basic.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "reparse_point"));
    }
    let mut ids = FILE_ID_INFO::default();
    let ids_len =
        u32::try_from(std::mem::size_of::<FILE_ID_INFO>()).map_err(|_| io::Error::other("size"))?;
    // SAFETY: as above, with a writable FILE_ID_INFO of `ids_len` bytes for FileIdInfo.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            h.0,
            FileIdInfo,
            (&mut ids as *mut FILE_ID_INFO).cast(),
            ids_len,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(FileId {
        volume: ids.VolumeSerialNumber,
        id: u128::from_le_bytes(ids.FileId.Identifier),
        dir: basic.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
    })
}

/// F3 (aibd media attach, afb95 REVIEW-pr965-567822b5f2 L1): the path an open file or folder
/// has now, as the system names it (`GetFinalPathNameByHandleW(FILE_NAME_NORMALIZED,
/// VOLUME_NAME_NT)`, e.g. `\Device\HarddiskVolume3\Users\…`): every junction, mount
/// point and symlink on the way already gone through, so two handles under the same folder
/// give the same start. No ending NUL.
#[cfg(windows)]
pub fn final_path(f: &std::fs::File) -> io::Result<Vec<u16>> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFinalPathNameByHandleW, FILE_NAME_NORMALIZED, VOLUME_NAME_NT,
    };
    let mut buf = vec![0u16; 512];
    loop {
        let cap = u32::try_from(buf.len()).map_err(|_| io::Error::other("size"))?;
        // SAFETY: the handle is `f`'s, open for the call; `buf` is writable for `cap` u16s.
        let n = unsafe {
            GetFinalPathNameByHandleW(
                f.as_raw_handle(),
                buf.as_mut_ptr(),
                cap,
                FILE_NAME_NORMALIZED | VOLUME_NAME_NT,
            )
        } as usize;
        if n == 0 {
            return Err(io::Error::last_os_error());
        }
        if n < buf.len() {
            buf.truncate(n);
            return Ok(buf);
        }
        // too small: `n` is the size needed, with its NUL
        if n > 32_768 {
            return Err(io::Error::other("path too long"));
        }
        buf = vec![0u16; n + 1];
    }
}

/// F3: mark an open file to be removed when its last handle closes
/// (`SetFileInformationByHandle(FileDispositionInfo)`; the handle needs `DELETE`). By its handle,
/// never its path: the file removed is the one opened, wherever its name leads now.
#[cfg(windows)]
pub fn remove_open(f: &std::fs::File) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO,
    };
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    let len = u32::try_from(std::mem::size_of::<FILE_DISPOSITION_INFO>())
        .map_err(|_| io::Error::other("size"))?;
    // SAFETY: the handle is `f`'s, open for the call; `info` is a FILE_DISPOSITION_INFO of `len`
    // bytes, read only, for FileDispositionInfo.
    let ok = unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            (&info as *const FILE_DISPOSITION_INFO).cast(),
            len,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder of the test's own under the temp folder, taken away when dropped (aib-sys has
    /// no temp-folder crate).
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "aib-sys-fileid-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            std::fs::create_dir(&p).expect("tmp");
            Tmp(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// FI6: a path with a NUL is refused, never cut at the NUL (both systems).
    #[test]
    fn a_path_with_a_nul_is_refused() {
        let t = Tmp::new("nul");
        let p = t.path().join("a");
        std::fs::create_dir(&p).expect("dir");
        let mut bad = p.clone().into_os_string();
        bad.push("\0x");
        let e = of(Path::new(&bad), false).expect_err("reason: nul_taken");
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(e.to_string(), "path_has_nul");
        assert!(of(&p, false).is_ok_and(|f| f.dir));
    }

    /// FI1 / FI2: a folder taken away and another made under its name is another id; the same
    /// folder read twice is the same id; a path that is not there is an error.
    #[test]
    fn a_folder_put_back_under_the_same_name_is_another_one() {
        let t = Tmp::new("putback");
        let p = t.path().join("target");
        std::fs::create_dir(&p).expect("dir");
        let first = of(&p, false).expect("id");
        assert_eq!(of(&p, false).expect("id"), first);
        std::fs::rename(&p, t.path().join("was")).expect("mv");
        std::fs::create_dir(&p).expect("dir");
        // Windows: the new folder is given the old one's creation time (what SetFileTime or
        // name tunnelling does): it is still another folder
        #[cfg(windows)]
        {
            let old = std::fs::metadata(t.path().join("was"))
                .and_then(|m| m.created())
                .expect("created");
            use std::os::windows::fs::{FileTimesExt, OpenOptionsExt};
            // FILE_FLAG_BACKUP_SEMANTICS: a folder is opened only with it
            let f = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(0x0200_0000)
                .open(&p)
                .expect("open");
            f.set_times(std::fs::FileTimes::new().set_created(old))
                .expect("set created");
        }
        assert_ne!(
            of(&p, false).expect("id"),
            first,
            "reason: put_back_taken_as_same"
        );
        assert!(of(&t.path().join("gone"), false).is_err());
    }

    /// FI5: on Unix the link itself is named unless `follow`.
    #[cfg(unix)]
    #[test]
    fn a_link_is_itself_unless_followed() {
        let t = Tmp::new("link");
        let real = t.path().join("real");
        std::fs::create_dir(&real).expect("dir");
        let link = t.path().join("link");
        std::os::unix::fs::symlink(&real, &link).expect("link");
        let own = of(&link, false).expect("id");
        assert!(!own.dir, "reason: link_taken_as_folder");
        assert_ne!(own, of(&real, false).expect("id"));
        assert_eq!(of(&link, true).expect("id"), of(&real, false).expect("id"));
    }

    /// FI3 / FI4: on Windows a junction is an error unless `follow`, and followed it is the
    /// folder it leads to.
    #[cfg(windows)]
    #[test]
    fn a_junction_is_refused_unless_followed() {
        let t = Tmp::new("junction");
        let real = t.path().join("real");
        std::fs::create_dir(&real).expect("dir");
        let link = t.path().join("link");
        crate::winlink::junction(&link, &real.canonicalize().expect("real")).expect("junction");
        let e = of(&link, false).expect_err("reason: junction_taken_as_folder");
        assert_eq!(e.to_string(), "reparse_point");
        assert_eq!(of(&link, true).expect("id"), of(&real, false).expect("id"));
    }
}
