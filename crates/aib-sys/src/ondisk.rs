//! F2 (f163c REVIEW-chain-6770f-f163c-1b78c277 L2): how much of the disk a file takes, not how
//! long it says it is. A sparse disk image (OrbStack `data.img`, `Docker.raw`) says terabytes and
//! holds a few gigabytes; a page that shows the length sends the owner to clean the wrong thing.
//!
//! - **Unix**: the blocks given to it (`st_blocks`, in 512-byte units, POSIX).
//! - **Windows**: `GetCompressedFileSizeW`, the clusters it holds (sparse and compressed files
//!   both smaller than their length; a dynamic `.vhdx` is its real size either way).
//!
//! When the size on disk cannot be read the length is given: a number too big, never too small.
//! (`fileapi.h`: public.)

use std::fs::Metadata;
use std::path::Path;

/// The bytes the file `p` (with its metadata `m`, not followed through a link) takes on disk.
#[cfg(unix)]
pub fn bytes(_p: &Path, m: &Metadata) -> u64 {
    use std::os::unix::fs::MetadataExt;
    m.blocks().saturating_mul(512)
}

/// The bytes the file `p` (with its metadata `m`, not followed through a link) takes on disk.
#[cfg(windows)]
pub fn bytes(p: &Path, m: &Metadata) -> u64 {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{GetLastError, SetLastError, NO_ERROR};
    use windows_sys::Win32::Storage::FileSystem::{GetCompressedFileSizeW, INVALID_FILE_SIZE};
    let w: Vec<u16> = p.as_os_str().encode_wide().collect();
    if w.contains(&0) {
        return m.len();
    }
    let drive = w.len() >= 3
        && u8::try_from(w[0]).is_ok_and(|b| b.is_ascii_alphabetic())
        && w[1] == u16::from(b':')
        && w[2] == u16::from(b'\\');
    let mut wide: Vec<u16> = if drive && w.len() >= 248 {
        "\\\\?\\".encode_utf16().chain(w).collect()
    } else {
        w
    };
    wide.push(0);
    let mut high: u32 = 0;
    // the last-error value is cleared first so a size of exactly INVALID_FILE_SIZE low bits is
    // told from a failure (the documented way)
    // SAFETY: sets this thread's last-error value; no pointers.
    unsafe { SetLastError(NO_ERROR) };
    // SAFETY: `wide` is a NUL-ended UTF-16 path that lives for the call and `high` a writable
    // u32 for it.
    let low = unsafe { GetCompressedFileSizeW(wide.as_ptr(), &mut high) };
    // SAFETY: reads this thread's last-error value; no pointers.
    let err = unsafe { GetLastError() };
    if low == INVALID_FILE_SIZE && err != NO_ERROR {
        return m.len();
    }
    (u64::from(high) << 32) | u64::from(low)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A folder of the test's own under the temp folder, taken away when dropped.
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!(
                "aib-sys-ondisk-{name}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0)
            ));
            std::fs::create_dir(&p).expect("tmp");
            Tmp(p)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Makes `f` a sparse file where the system needs to be told (Windows: FSCTL_SET_SPARSE);
    /// on Unix a file made longer without writing is sparse already (APFS, ext4).
    fn make_sparse(f: &std::fs::File) {
        #[cfg(windows)]
        {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::IO::DeviceIoControl;
            /// `FSCTL_SET_SPARSE` (`winioctl.h`).
            const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
            let mut ret: u32 = 0;
            // SAFETY: the handle is `f`'s, open for writing, for the call; no buffers in or out.
            let ok = unsafe {
                DeviceIoControl(
                    f.as_raw_handle(),
                    FSCTL_SET_SPARSE,
                    std::ptr::null(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    &mut ret,
                    std::ptr::null_mut(),
                )
            };
            assert_ne!(ok, 0, "set sparse");
        }
        #[cfg(unix)]
        let _ = f;
    }

    /// F2: a 1 GiB sparse file with nothing written takes under 1 MB; a file written in full
    /// takes at least its length (both systems)
    #[test]
    fn a_sparse_file_counts_what_it_holds_not_its_length() {
        let t = Tmp::new("sparse");
        let p = t.0.join("data.img");
        let f = std::fs::File::create(&p).expect("create");
        make_sparse(&f);
        f.set_len(1 << 30).expect("len");
        drop(f);
        let m = std::fs::symlink_metadata(&p).expect("meta");
        assert_eq!(m.len(), 1 << 30);
        let b = bytes(&p, &m);
        assert!(b < 1_000_000, "reason: length_taken_as_size {b}");
        let q = t.0.join("full");
        std::fs::write(&q, vec![7u8; 100_000]).expect("write");
        let m = std::fs::symlink_metadata(&q).expect("meta");
        assert!(bytes(&q, &m) >= 100_000, "reason: written_file_too_small");
    }
}
