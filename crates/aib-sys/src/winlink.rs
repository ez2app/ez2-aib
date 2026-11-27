//! J1 (Windows only; DESIGN-skill-manage-ebab8-1127 r1, 3e53b PRE-READ-skill-manage r1 §2): a
//! directory junction (mount point) from a skill's name in an AI's skills folder to the skill's
//! own folder. A junction needs no Developer Mode and no privilege, and the two never fork (a
//! copy would). `CreateFileW(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)` +
//! `DeviceIoControl(FSCTL_SET_REPARSE_POINT)` with an `IO_REPARSE_TAG_MOUNT_POINT` buffer
//! (`fileapi.h`, `ioapiset.h`, `winioctl.h`, `ntifs.h`: public). Reading one back and taking it
//! away is plain `std` in aibd (`read_link`, `remove_dir`; never `remove_dir_all`). Off Windows
//! [`junction`] refuses: macOS uses a symlink. No `mklink`, no shell.

use std::io;
use std::path::Path;

/// `FSCTL_SET_REPARSE_POINT` (`winioctl.h`).
pub const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
/// `IO_REPARSE_TAG_MOUNT_POINT` (`ntifs.h`): a junction.
pub const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
/// `MAXIMUM_REPARSE_DATA_BUFFER_SIZE` (`ntifs.h`).
pub const MAX_REPARSE_BYTES: usize = 16 * 1024;

const BACKSLASH: u16 = b'\\' as u16;

/// The UTF-16 of an ASCII word.
fn ascii16(s: &str) -> Vec<u16> {
    s.bytes().map(u16::from).collect()
}

/// The drive path a junction may point at: `C:\…`, or the same after `\\?\` (what
/// `canonicalize` gives on Windows). A network path (`\\?\UNC\…`, `\\host\…`), a relative path
/// or one with a NUL is `None`.
pub fn drive_path(target: &[u16]) -> Option<&[u16]> {
    let rest = target
        .strip_prefix(ascii16("\\\\?\\").as_slice())
        .unwrap_or(target);
    let drive = rest
        .first()
        .is_some_and(|c| u8::try_from(*c).is_ok_and(|b| b.is_ascii_alphabetic()));
    let ok = drive
        && rest.get(1) == Some(&u16::from(b':'))
        && rest.get(2) == Some(&BACKSLASH)
        && !rest.contains(&0);
    ok.then_some(rest)
}

/// The mount-point reparse buffer for `target` (see [`drive_path`]): the NT name `\??\C:\…` to
/// follow and `C:\…` to print, each NUL-ended. Plain bytes on every platform, so its layout is
/// tested on the Mac too.
pub fn mount_point_buffer(target: &[u16]) -> Result<Vec<u8>, &'static str> {
    let path = drive_path(target).ok_or("not_a_drive_path")?;
    let mut sub = ascii16("\\??\\");
    sub.extend_from_slice(path);
    let sub_bytes = sub.len() * 2;
    let print_bytes = path.len() * 2;
    // the names, each with its NUL, after the four u16 offsets / lengths
    let data_len = 8 + sub_bytes + 2 + print_bytes + 2;
    if 8 + data_len > MAX_REPARSE_BYTES {
        return Err("too_long");
    }
    let n16 = |n: usize| u16::try_from(n).map_err(|_| "too_long");
    let mut b = Vec::with_capacity(8 + data_len);
    b.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    b.extend_from_slice(&n16(data_len)?.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes()); // Reserved
    b.extend_from_slice(&0u16.to_le_bytes()); // SubstituteNameOffset
    b.extend_from_slice(&n16(sub_bytes)?.to_le_bytes());
    b.extend_from_slice(&n16(sub_bytes + 2)?.to_le_bytes()); // PrintNameOffset
    b.extend_from_slice(&n16(print_bytes)?.to_le_bytes());
    for c in sub.iter().chain(Some(&0)).chain(path).chain(Some(&0)) {
        b.extend_from_slice(&c.to_le_bytes());
    }
    Ok(b)
}

/// Make the new, empty folder `link` a junction to `target` (an absolute drive path, normally
/// `canonicalize`d). `link` must not exist (`create_dir`, not `_all`); when the reparse point
/// cannot be set, the empty folder is taken away again.
#[cfg(windows)]
pub fn junction(link: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let t: Vec<u16> = target.as_os_str().encode_wide().collect();
    let buf = mount_point_buffer(&t).map_err(|w| io::Error::new(io::ErrorKind::InvalidInput, w))?;
    std::fs::create_dir(link)?;
    let set = set_reparse(link, &buf);
    if set.is_err() {
        let _ = std::fs::remove_dir(link);
    }
    set
}

#[cfg(windows)]
fn set_reparse(link: &Path, buf: &[u8]) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    let len = u32::try_from(buf.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too_long"))?;
    let wide: Vec<u16> = link.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives for the call; no security
    // attributes, no template; the flags open the folder itself (not what it may point at).
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let mut got = 0u32;
    // SAFETY: `h` is the handle opened above; `buf` is `len` readable bytes for the call; no
    // output buffer, no overlapped I/O.
    let ok = unsafe {
        DeviceIoControl(
            h,
            FSCTL_SET_REPARSE_POINT,
            buf.as_ptr().cast(),
            len,
            std::ptr::null_mut(),
            0,
            &mut got,
            std::ptr::null_mut(),
        )
    };
    let failed = (ok == 0).then(io::Error::last_os_error);
    // SAFETY: `h` was opened above and is closed exactly once.
    unsafe { CloseHandle(h) };
    failed.map_or(Ok(()), Err)
}

/// No junctions off Windows.
#[cfg(not(windows))]
pub fn junction(_link: &Path, _target: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "not_windows"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// J1a: only a drive path is pointed at; `\\?\` is taken off, a network or relative path
    /// is refused.
    #[test]
    fn only_a_drive_path_is_pointed_at() {
        assert_eq!(drive_path(&w("C:\\a\\b")), Some(w("C:\\a\\b").as_slice()));
        assert_eq!(drive_path(&w("\\\\?\\D:\\s")), Some(w("D:\\s").as_slice()));
        for bad in [
            "\\\\?\\UNC\\h\\s",
            "\\\\h\\s",
            "a\\b",
            "C:a",
            "",
            "C:\\a\u{0}b",
        ] {
            assert_eq!(drive_path(&w(bad)), None, "reason: pointed_at {bad:?}");
        }
    }

    /// J1b: the buffer is the documented mount-point layout.
    #[test]
    fn the_buffer_is_the_mount_point_layout() {
        let b = mount_point_buffer(&w("\\\\?\\C:\\s")).unwrap();
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        assert_eq!(
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            IO_REPARSE_TAG_MOUNT_POINT
        );
        // \??\C:\s = 8 units, C:\s = 4 units
        assert_eq!(u16_at(8), 0, "reason: substitute_offset");
        assert_eq!(u16_at(10), 16, "reason: substitute_length");
        assert_eq!(u16_at(12), 18, "reason: print_offset");
        assert_eq!(u16_at(14), 8, "reason: print_length");
        assert_eq!(usize::from(u16_at(4)), b.len() - 8, "reason: data_length");
        let names: Vec<u16> = b[16..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let mut want = w("\\??\\C:\\s");
        want.push(0);
        want.extend(w("C:\\s"));
        want.push(0);
        assert_eq!(names, want);
        let long = format!("C:\\{}", "a".repeat(MAX_REPARSE_BYTES));
        assert_eq!(mount_point_buffer(&w(&long)), Err("too_long"));
    }

    /// J1c (Windows): a junction is made with no privilege, reads back to its folder, and taking
    /// it away with `remove_dir` leaves the folder and its file.
    #[cfg(windows)]
    #[test]
    fn a_junction_is_made_read_back_and_taken_away_leaving_the_folder() {
        let base = std::env::temp_dir().join(format!("aib-j1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("src")).unwrap();
        std::fs::write(base.join("src").join("SKILL.md"), "x").unwrap();
        let target = std::fs::canonicalize(base.join("src")).unwrap();
        let link = base.join("link");
        junction(&link, &target).unwrap();
        let m = std::fs::symlink_metadata(&link).unwrap();
        assert!(m.file_type().is_symlink(), "reason: not_a_name_surrogate");
        let back = std::fs::canonicalize(std::fs::read_link(&link).unwrap()).unwrap();
        assert_eq!(back, target);
        assert_eq!(std::fs::read_to_string(link.join("SKILL.md")).unwrap(), "x");
        assert!(
            junction(&link, &target).is_err(),
            "reason: made_over_something"
        );
        std::fs::remove_dir(&link).unwrap();
        assert!(!link.exists());
        assert_eq!(
            std::fs::read_to_string(target.join("SKILL.md")).unwrap(),
            "x"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }
}
