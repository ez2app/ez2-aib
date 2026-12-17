//! The bytes free to this user on the disk a path is on (knife-fleet's disk gate, 9ad07 12-18: a
//! run's temp root grew to 17 GB and a test machine fell under its 15 GB line mid-run).
//! macOS / Linux: `statvfs` (`f_bavail * f_frsize`, the blocks a non-root user may take);
//! Windows: `GetDiskFreeSpaceExW` (the bytes free to the caller, quotas counted).
//! Asks the filesystem `p` is on and only it (listing every mount waits on a sleeping network
//! mount, aibd workspace.rs).

use std::io;
use std::path::Path;

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[allow(clippy::unnecessary_cast)] // statvfs field types differ by platform (u32 / u64)
pub fn free_bytes(p: &Path) -> io::Result<u64> {
    use std::os::unix::ffi::OsStrExt;
    let c = std::ffi::CString::new(p.as_os_str().as_bytes())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    // SAFETY: statvfs is plain data; all-zero is a valid value for it.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `c` is a NUL-ended path that lives for the call; `s` is ours to write.
    let r = unsafe { libc::statvfs(c.as_ptr(), &mut s) };
    if r != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((s.f_bavail as u64).saturating_mul(s.f_frsize as u64))
}

#[cfg(windows)]
pub fn free_bytes(p: &Path) -> io::Result<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut avail: u64 = 0;
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that lives for the call; `avail` is ours to
    // write; the two totals are not asked for (null is allowed for them).
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(avail)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn free_bytes(_p: &Path) -> io::Result<u64> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "free space is not read on this platform",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_temp_disk_has_some_free_and_a_missing_path_is_an_error() {
        let f = free_bytes(&std::env::temp_dir()).unwrap();
        assert!(f > 0, "reason: no_free_read");
        assert!(
            free_bytes(&std::env::temp_dir().join("aib-no-such-dir-diskfree")).is_err(),
            "reason: missing_path_read"
        );
    }
}
