//! C1 (6770f IFACE-account-relay r1; 3e53b PRE-READ-multi-account M2): one secret kept under a
//! service name and an account name in the system's own store: the login keychain on macOS
//! (`presence_macos` K2–K4), the Credential Manager on Windows (`CredWriteW` / `CredReadW` /
//! `CredDeleteW`, a generic credential named `<service>:<account>`, kept on this machine).
//!
//! What it is for, said as it is: the secret is not a plain file on disk. It is no wall against
//! a program of the same user, which can ask the same store (the keychain may ask the person
//! first; the Credential Manager does not).

/// Why a store call failed: the platform's own code, or `0` when the call could not be made
/// (a name the store cannot take, no store on this platform).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreError(pub i32);

/// The longest secret kept (the Credential Manager's generic blob limit is 5 × 512 bytes).
pub const VALUE_MAX: usize = 2560;

/// The Credential Manager target for `service` / `account` (also the name it is shown under).
pub fn target(service: &str, account: &str) -> String {
    format!("{service}:{account}")
}

/// Keeps `value`, replacing the one already there.
/// Does the store take `value` (not empty, not over [`VALUE_MAX`])?
pub fn fits(value: &[u8]) -> bool {
    !value.is_empty() && value.len() <= VALUE_MAX
}

pub fn put(service: &str, account: &str, value: &[u8]) -> Result<(), StoreError> {
    if !fits(value) {
        return Err(StoreError(0));
    }
    imp::put(service, account, value)
}

/// The kept value; `None` when there is none.
pub fn get(service: &str, account: &str) -> Result<Option<Vec<u8>>, StoreError> {
    imp::get(service, account)
}

/// Deletes the kept value; none there is not an error.
pub fn delete(service: &str, account: &str) -> Result<(), StoreError> {
    imp::delete(service, account)
}

#[cfg(target_os = "macos")]
mod imp {
    use super::StoreError;
    use crate::presence_macos as k;

    pub fn put(service: &str, account: &str, value: &[u8]) -> Result<(), StoreError> {
        k::password_store(service, account, value).map_err(StoreError)
    }

    pub fn get(service: &str, account: &str) -> Result<Option<Vec<u8>>, StoreError> {
        k::password(service, account).map_err(StoreError)
    }

    pub fn delete(service: &str, account: &str) -> Result<(), StoreError> {
        k::password_delete(service, account).map_err(StoreError)
    }
}

#[cfg(windows)]
mod imp {
    use super::{target, StoreError};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND, FILETIME};
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn last() -> StoreError {
        // SAFETY: no arguments; reads this thread's last error.
        StoreError(unsafe { GetLastError() } as i32)
    }

    pub fn put(service: &str, account: &str, value: &[u8]) -> Result<(), StoreError> {
        let mut name = wide(&target(service, account));
        let mut user = wide(account);
        let mut blob = value.to_vec();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            CredentialBlobSize: u32::try_from(blob.len()).map_err(|_| StoreError(0))?,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user.as_mut_ptr(),
        };
        // SAFETY: `cred` points at live buffers that outlive the call; the system copies them.
        let ok = unsafe { CredWriteW(&raw const cred, 0) };
        blob.fill(0);
        if ok != 0 {
            Ok(())
        } else {
            Err(last())
        }
    }

    pub fn get(service: &str, account: &str) -> Result<Option<Vec<u8>>, StoreError> {
        let name = wide(&target(service, account));
        let mut out: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `name` is a live NUL-ended wide string; `out` receives a buffer we free below.
        let ok = unsafe { CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &raw mut out) };
        if ok == 0 {
            let e = last();
            return if e.0 == ERROR_NOT_FOUND as i32 {
                Ok(None)
            } else {
                Err(e)
            };
        }
        if out.is_null() {
            return Err(StoreError(0));
        }
        // SAFETY: `out` is the live credential the call returned (not null, checked above).
        let c = unsafe { &*out };
        let n = c.CredentialBlobSize as usize;
        let v = if c.CredentialBlob.is_null() || n == 0 {
            Vec::new()
        } else {
            // SAFETY: the credential's blob is `CredentialBlobSize` bytes, live until CredFree.
            unsafe { std::slice::from_raw_parts(c.CredentialBlob, n) }.to_vec()
        };
        // SAFETY: `out` came from CredReadW and is freed once, after its blob was copied.
        unsafe { CredFree(out.cast()) };
        Ok(Some(v))
    }

    pub fn delete(service: &str, account: &str) -> Result<(), StoreError> {
        let name = wide(&target(service, account));
        // SAFETY: `name` is a live NUL-ended wide string.
        let ok = unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok != 0 {
            return Ok(());
        }
        let e = last();
        if e.0 == ERROR_NOT_FOUND as i32 {
            Ok(())
        } else {
            Err(e)
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::StoreError;

    pub fn put(_: &str, _: &str, _: &[u8]) -> Result<(), StoreError> {
        Err(StoreError(0))
    }

    pub fn get(_: &str, _: &str) -> Result<Option<Vec<u8>>, StoreError> {
        Err(StoreError(0))
    }

    pub fn delete(_: &str, _: &str) -> Result<(), StoreError> {
        Err(StoreError(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_or_too_long_secret_is_not_kept() {
        // never the system's store here: only what put checks first
        assert!(!fits(b""));
        assert!(fits(&[b'x'; VALUE_MAX]));
        assert!(
            !fits(&vec![b'x'; VALUE_MAX + 1]),
            "reason: over_the_blob_limit"
        );
        assert_eq!(
            target("ez2-aibd-acct", "codex:ab12"),
            "ez2-aibd-acct:codex:ab12"
        );
    }
}
