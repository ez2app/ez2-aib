//! A file's owner and access list as one SDDL string (`O:…D:…`), read from the OS with
//! `GetNamedSecurityInfoW` + `ConvertSecurityDescriptorToStringSecurityDescriptorW`
//! (`aclapi.h` / `sddl.h`, public). `icacls /save` writes the access list only, never the owner,
//! and another account as owner can rewrite the list whatever it says (3e53b SID review L1).
//! SIDs as numbers or the SDDL two-letter aliases, never account names. Off Windows: none.

use std::path::Path;

/// `O:<owner>D:<access list>` of `path`, or none when either cannot be read (the caller
/// refuses).
#[cfg(windows)]
pub fn file_sddl(path: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{LocalFree, ERROR_SUCCESS};
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
        SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        DACL_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    };
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    if wide[..wide.len() - 1].contains(&0) {
        return None;
    }
    let info = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `wide` is NUL-terminated and lives for the call; the four out-pointers we do not
    // want are null (allowed); `sd` receives a LocalAlloc'd descriptor freed below.
    let rc = unsafe {
        GetNamedSecurityInfoW(
            wide.as_ptr(),
            SE_FILE_OBJECT,
            info,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    if rc != ERROR_SUCCESS || sd.is_null() {
        return None;
    }
    let mut text: windows_sys::core::PWSTR = std::ptr::null_mut();
    let mut len: u32 = 0;
    // SAFETY: `sd` is the valid descriptor just returned; `text` receives a LocalAlloc'd,
    // NUL-terminated string of `len` units (the NUL included), freed below.
    let ok = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SDDL_REVISION_1,
            info,
            &mut text,
            &mut len,
        )
    };
    let out = if ok != 0 && !text.is_null() {
        let n = usize::try_from(len).ok().unwrap_or(0);
        // SAFETY: `text` points at `len` initialised UTF-16 units written by the call above.
        let units = unsafe { std::slice::from_raw_parts(text, n) };
        let units = units.split(|u| *u == 0).next().unwrap_or(&[]);
        String::from_utf16(units).ok()
    } else {
        None
    };
    // SAFETY: allocated by the OS with LocalAlloc for us to free, once; null is allowed.
    unsafe { LocalFree(text.cast()) };
    // SAFETY: the same, for the descriptor.
    unsafe { LocalFree(sd.cast()) };
    out.filter(|s| s.starts_with("O:") && s.contains("D:"))
}

/// No access list read off Windows.
#[cfg(not(windows))]
pub fn file_sddl(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file just made has an owner and an access list, read from the OS (Windows); none
    /// elsewhere; a path that does not exist reads none.
    #[test]
    fn a_files_owner_and_access_list_are_read_from_the_os() {
        let d = std::env::temp_dir().join(format!("aib-winsddl-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let f = d.join("f.txt");
        std::fs::write(&f, b"x").expect("reason: write");
        let s = file_sddl(&f);
        if cfg!(windows) {
            let s = s.expect("reason: sddl_unread");
            assert!(s.starts_with("O:") && s.contains("D:"), "reason: shape {s}");
        } else {
            assert_eq!(s, None);
        }
        assert_eq!(file_sddl(&d.join("missing")), None, "reason: missing_read");
        let _ = std::fs::remove_dir_all(&d);
    }
}
