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

/// The numeric SID (`S-1-…`) the OS gives an SDDL two-letter alias, `ConvertStringSidToSidW`
/// then `ConvertSidToStringSidW` (`sddl.h`, public). The aliases relative to this computer or
/// its domain (`LA` the built-in Administrator, `LG`, `DA` …) have no fixed number: the GitHub
/// Windows runner's account is the built-in Administrator and its files' owner reads `O:LA`
/// (#909 CI, ebab8 12-01 09:17). Not two capital letters, or not known to the OS ⇒ none.
#[cfg(windows)]
pub fn alias_sid(alias: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSidToSidW,
    };
    use windows_sys::Win32::Security::PSID;
    if alias.len() != 2 || !alias.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let wide: Vec<u16> = alias.encode_utf16().chain(std::iter::once(0)).collect();
    let mut sid: PSID = std::ptr::null_mut();
    // SAFETY: `wide` is NUL-terminated and lives for the call; `sid` receives a LocalAlloc'd SID
    // freed below.
    let ok = unsafe { ConvertStringSidToSidW(wide.as_ptr(), &mut sid) };
    if ok == 0 || sid.is_null() {
        return None;
    }
    let mut text: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: `sid` is the valid SID just made; `text` receives a LocalAlloc'd, NUL-terminated
    // string freed below.
    let ok = unsafe { ConvertSidToStringSidW(sid, &mut text) };
    let out = if ok != 0 && !text.is_null() {
        // a SID string is at most 184 units (15 sub-authorities); stop at its NUL
        let mut n = 0usize;
        while n < 256 {
            // SAFETY: `text` is NUL-terminated and `n` is not past its NUL (the loop stops there).
            let at = unsafe { text.add(n) };
            // SAFETY: `at` points at a unit of that string.
            if unsafe { *at } == 0 {
                break;
            }
            n += 1;
        }
        // SAFETY: the `n` units before the NUL were written by the call above.
        let units = unsafe { std::slice::from_raw_parts(text, n) };
        String::from_utf16(units).ok()
    } else {
        None
    };
    // SAFETY: allocated by the OS with LocalAlloc for us to free, once; null is allowed.
    unsafe { LocalFree(text.cast()) };
    // SAFETY: the same, for the SID.
    unsafe { LocalFree(sid.cast()) };
    out.filter(|s| s.starts_with("S-1-"))
}

/// A SID's bytes (as `GetTokenInformation(TokenUser)` gives them) as `S-1-…` text, by
/// `ConvertSidToStringSidW`; not a valid SID ⇒ none.
#[cfg(windows)]
pub fn sid_text(sid: &[u8]) -> Option<String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::IsValidSid;
    // a SID is 8 bytes then 4 per sub-authority, their count in byte 1 (3e53b N2)
    if sid.len() < 8 || sid.len() != 8 + 4 * usize::from(sid[1]) {
        return None;
    }
    let mut own = sid.to_vec();
    let psid = own.as_mut_ptr().cast();
    // SAFETY: `psid` points at `own`, at least 8 bytes, which lives for both calls.
    if unsafe { IsValidSid(psid) } == 0 {
        return None;
    }
    let mut text: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: a valid SID; `text` receives a LocalAlloc'd, NUL-terminated string freed below.
    let ok = unsafe { ConvertSidToStringSidW(psid, &mut text) };
    let out = if ok != 0 && !text.is_null() {
        let mut n = 0usize;
        while n < 256 {
            // SAFETY: `text` is NUL-terminated and `n` is not past its NUL (the loop stops there).
            let at = unsafe { text.add(n) };
            // SAFETY: `at` points at a unit of that string.
            if unsafe { *at } == 0 {
                break;
            }
            n += 1;
        }
        // SAFETY: the `n` units before the NUL were written by the call above.
        let units = unsafe { std::slice::from_raw_parts(text, n) };
        String::from_utf16(units).ok()
    } else {
        None
    };
    // SAFETY: allocated by the OS with LocalAlloc for us to free, once; null is allowed.
    unsafe { LocalFree(text.cast()) };
    out.filter(|s| s.starts_with("S-1-"))
}

/// No alias is resolved off Windows.
#[cfg(not(windows))]
pub fn alias_sid(_alias: &str) -> Option<String> {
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

    /// The OS turns a fixed alias into its number and a computer-relative one (`LA`, the
    /// built-in Administrator) into this computer's `S-1-5-21-…-500`; not an alias ⇒ none.
    #[test]
    fn an_sddl_alias_is_read_as_the_number_the_os_gives_it() {
        if cfg!(windows) {
            assert_eq!(
                alias_sid("BA").as_deref(),
                Some("S-1-5-32-544"),
                "reason: ba"
            );
            assert_eq!(alias_sid("SY").as_deref(), Some("S-1-5-18"), "reason: sy");
            let la = alias_sid("LA").expect("reason: la_unread");
            assert!(
                la.starts_with("S-1-5-21-") && la.ends_with("-500"),
                "reason: la_shape {la}"
            );
        } else {
            assert_eq!(alias_sid("BA"), None, "reason: off_windows");
        }
        for not in ["", "B", "ba", "BAX", "S-1-5-18", "B\0"] {
            assert_eq!(alias_sid(not), None, "reason: not_alias {not:?}");
        }
    }
}
