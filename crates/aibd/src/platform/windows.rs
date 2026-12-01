//! Windows owner-only ACLs without `unsafe`: the built-in `icacls.exe` (by
//! absolute path) sets a protected DACL with a single full-control entry for
//! the current user's SID, then the result is read back and checked. Any
//! failure is an error, so aibd refuses to start instead of writing a token
//! into a folder other accounts can read (review finding, 11-07).
//!
//! Level: CI-windows (GitHub runner). An interactive check with a second
//! account is still UNVERIFIED-desktop.

use std::fs::OpenOptions;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// `exe` in the system folder the OS names (`GetSystemDirectoryW`), never from aibd's own
/// `SystemRoot`, which a same-account process sets (3e53b SID review L2). Not known ⇒ refused.
fn system32(exe: &str) -> io::Result<PathBuf> {
    aib_sys::sysdir::system_dir()
        .map(|d| d.join(exe))
        .ok_or_else(|| io::Error::other("the system folder is not known"))
}

/// Current user's SID and `DOMAIN\user` name, from `whoami /user /fo csv /nh`.
pub fn current_user() -> io::Result<(String, String)> {
    let o = Command::new(system32("whoami.exe")?)
        .args(["/user", "/fo", "csv", "/nh"])
        .output()?;
    if !o.status.success() {
        return Err(io::Error::other("whoami /user failed"));
    }
    let line = String::from_utf8_lossy(&o.stdout);
    let fields: Vec<String> = line
        .trim()
        .split("\",\"")
        .map(|f| f.trim_matches('"').to_string())
        .collect();
    match fields.as_slice() {
        [name, sid] if sid.starts_with("S-1-") => Ok((sid.clone(), name.clone())),
        _ => Err(io::Error::other("unexpected whoami output")),
    }
}

#[doc(hidden)]
pub fn acl_entries_tool() -> PathBuf {
    // not known ⇒ an empty path, which no Command starts
    system32("icacls.exe").unwrap_or_default()
}

fn icacls(path: &Path, args: &[&str]) -> io::Result<String> {
    let o = Command::new(system32("icacls.exe")?)
        .arg(path)
        .args(args)
        .output()?;
    if !o.status.success() {
        // what icacls itself said (HANDIN-hostwin4 r12: 9 of 10 key_unsafe on andywin with no
        // word of why): its exit code, its arguments and its own lines, cut to 400 bytes
        let said = format!(
            "{} {}",
            String::from_utf8_lossy(&o.stdout).trim(),
            String::from_utf8_lossy(&o.stderr).trim()
        );
        let mut said = said.trim().to_owned();
        if said.len() > 400 {
            let mut cut = 400;
            while !said.is_char_boundary(cut) {
                cut -= 1;
            }
            said.truncate(cut);
        }
        return Err(io::Error::other(format!(
            "icacls {args:?} failed on {} (exit {:?}): {said}",
            path.display(),
            o.status.code()
        )));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// ACL entries of `path` as `icacls` prints them (one `NAME:(perms)` each).
pub fn acl_entries(path: &Path) -> io::Result<Vec<String>> {
    let out = icacls(path, &[])?;
    let shown = path.display().to_string();
    let mut entries = Vec::new();
    for (i, line) in out.lines().enumerate() {
        let l = if i == 0 {
            line.strip_prefix(shown.as_str()).unwrap_or(line)
        } else {
            line
        };
        let l = l.trim();
        if l.contains(":(") {
            entries.push(l.to_string());
        }
    }
    Ok(entries)
}

/// Ok only if the DACL has entries and every one allows the current user alone, judged by SID
/// from the access list in SDDL (andywin r13: names read back from icacls are in the console code
/// page and do not compare). The SDDL is saved into a file beside `path`.
pub fn verify_owner_only(path: &Path) -> io::Result<()> {
    let (sddl, me) = sddl_of(path)?;
    crate::platform::sddl::owner_only(&sddl, &me).map_err(|why| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{}: {why}", path.display()),
        )
    })
}

fn set_owner_only(path: &Path, inherit: bool) -> io::Result<()> {
    let (sid, _) = current_user()?;
    let grant = if inherit {
        format!("*{sid}:(OI)(CI)F")
    } else {
        format!("*{sid}:F")
    };
    // this account as the owner first: an elevated administrator's new file is owned by
    // Administrators, and the owner may rewrite the list (3e53b SID review L1)
    let (before, me) = sddl_of(path)?;
    let owner = crate::platform::sddl::owner_sid(&before)
        .ok_or_else(|| io::Error::other("Windows owner SID could not be read"))?;
    // Changing an already-correct owner may require WRITE_OWNER in a normal desktop.
    if owner != me {
        icacls(path, &["/setowner", &format!("*{sid}")])?;
    }
    icacls(path, &["/inheritance:r", "/grant:r", &grant])?;
    // A parent without inheritable ACEs makes Windows stamp the creator's
    // default DACL (self, SYSTEM, Administrators) onto the new object as
    // *explicit* entries; `/inheritance:r` cannot remove those and
    // `/grant:r` only replaces our own. Remove every other principal, each by
    // its numeric SID (andywin r13: a name read back from icacls is in the
    // console code page and matched no account, exit 1332).
    let (sddl, me) = sddl_of(path)?;
    for sid in crate::platform::sddl::others(&sddl, &me).map_err(io::Error::other)? {
        icacls(path, &["/remove", &format!("*{sid}")])?;
    }
    verify_owner_only(path)
}

/// `path`'s owner and access list in SDDL (`O:…D:…`) and the current user's SID, read from the
/// OS ([`aib_sys::winsddl::file_sddl`]; 3e53b SID review L1: `icacls /save` gave the list only,
/// so another account as owner went unseen). SIDs, not names, so SYSTEM and Administrators are
/// known on any display language; every alias written as its number ([`crate::platform::sddl::numeric`]).
/// Not read ⇒ an error (the caller refuses).
pub fn sddl_of(path: &Path) -> io::Result<(String, String)> {
    let (sid, _) = current_user()?;
    let sddl = aib_sys::winsddl::file_sddl(path).ok_or_else(|| {
        io::Error::other(format!("no owner / access list read: {}", path.display()))
    })?;
    // every SID as a number, the computer-relative aliases (`LA` …) as the OS gives them
    // (#909 CI: the runner's built-in Administrator owns its files as `O:LA`)
    let sddl = crate::platform::sddl::numeric(&sddl, aib_sys::winsddl::alias_sid);
    Ok((sddl, sid))
}

pub fn restrict_dir(p: &Path) -> io::Result<()> {
    set_owner_only(p, true)
}

pub fn private_file_options(_o: &mut OpenOptions) {}

/// Called on the empty temp file before any secret is written into it.
pub fn restrict_file(p: &Path) -> io::Result<()> {
    set_owner_only(p, false)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    #[test]
    fn a_directory_already_owned_by_this_user_is_narrowed_and_verified() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("Windows desktop data");
        std::fs::create_dir(&dir).unwrap();
        let (before, me) = super::sddl_of(&dir).unwrap();
        // An elevated runner can create this under Administrators. Exercise the same
        // precondition as a normal desktop without assuming an account name.
        if crate::platform::sddl::owner_sid(&before).as_deref() != Some(&me) {
            super::icacls(&dir, &["/setowner", &format!("*{me}")]).unwrap();
        }
        let (before, me) = super::sddl_of(&dir).unwrap();
        assert_eq!(
            crate::platform::sddl::owner_sid(&before).as_deref(),
            Some(me.as_str())
        );
        super::restrict_dir(&dir).unwrap();
        super::verify_owner_only(&dir).unwrap();
    }
}
