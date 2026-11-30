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
    let scratch = path
        .parent()
        .ok_or_else(|| io::Error::other("no folder to read the access list in"))?;
    let (sddl, me) = sddl_of(path, scratch)?;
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
    icacls(path, &["/inheritance:r", "/grant:r", &grant])?;
    // A parent without inheritable ACEs makes Windows stamp the creator's
    // default DACL (self, SYSTEM, Administrators) onto the new object as
    // *explicit* entries; `/inheritance:r` cannot remove those and
    // `/grant:r` only replaces our own. Remove every other principal, each by
    // its numeric SID (andywin r13: a name read back from icacls is in the
    // console code page and matched no account, exit 1332).
    let scratch = path
        .parent()
        .ok_or_else(|| io::Error::other("no folder to read the access list in"))?;
    let (sddl, me) = sddl_of(path, scratch)?;
    for sid in crate::platform::sddl::others(&sddl, &me).map_err(io::Error::other)? {
        icacls(path, &["/remove", &format!("*{sid}")])?;
    }
    verify_owner_only(path)
}

/// `path`'s access list in SDDL and the current user's SID (partner key renew M5): `icacls /save`
/// writes it (UTF-16) into a file under `scratch`, which is read and removed. SIDs, not names, so
/// SYSTEM and Administrators are known on any display language.
pub fn sddl_of(path: &Path, scratch: &Path) -> io::Result<(String, String)> {
    let (sid, _) = current_user()?;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let out = scratch.join(format!("acl-{}-{nanos}.txt", std::process::id()));
    let saved = icacls(path, &["/save", &out.to_string_lossy(), "/q"]);
    let bytes = std::fs::read(&out);
    let _ = std::fs::remove_file(&out);
    saved?;
    let bytes = bytes?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let text = String::from_utf16_lossy(&units);
    // the line that is the SDDL (the line before it is the file's name, which may hold "D:")
    let sddl = text
        .lines()
        .map(|l| l.trim_start_matches('\u{feff}').trim())
        .rfind(|l| ["D:", "O:", "G:"].iter().any(|p| l.starts_with(p)))
        .ok_or_else(|| io::Error::other("no access list in icacls /save"))?
        .to_owned();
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
