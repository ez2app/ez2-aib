// SPDX-License-Identifier: Apache-2.0
//! How far each stop has come (DESIGN-stop-computer-member r3 §4, §5a): small files next to the
//! stopped list. What is to do is the list itself, a line without its `done` mark; a mark that is
//! lost only has its step done again.
//!
//! ```text
//! blocked/sshkey/<tenant>/<key>        nothing new comes in, what was open is cut
//! done/sshkey/<tenant>/<key>           and everything is cleaned
//! done/computer/<c-…>                  every key that goes with the computer is done
//! done/member/<tenant>/<member>        every key that goes with the member is done
//! ```
//! `<key>` is the fingerprint in hex: as `ssh-keygen` prints it, it may hold a `/`. A tenant is a
//! folder of its own, since it may hold a `.`. Who is still to be cut is in [`crate::stopowed`].
//! Linux host only; nothing here is for Windows.

use crate::stoplist::computer_ok;
use crate::stopwhom::Whom;
use aib_cloud::site::valid_code;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

/// How far one key's stop is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Blocked,
    Done,
}

impl Stage {
    fn dir(self) -> &'static str {
        match self {
            Stage::Blocked => "blocked",
            Stage::Done => "done",
        }
    }
}

/// The fingerprint (`SHA256:…`) as 64 hex, `None` when it is not one.
pub(crate) fn key_name(fp: &str) -> Option<String> {
    use base64::Engine as _;
    let raw = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(fp.strip_prefix("SHA256:")?)
        .ok()?;
    (raw.len() == 32).then(|| raw.iter().map(|b| format!("{b:02x}")).collect())
}

/// Where one key's mark is below the folder: the parts are checked, so none leads out of it.
fn key_mark(stage: Stage, tenant: &str, fp: &str) -> Option<[String; 4]> {
    let key = key_name(fp)?;
    valid_code(tenant).then(|| {
        [
            stage.dir().to_owned(),
            "sshkey".to_owned(),
            tenant.to_owned(),
            key,
        ]
    })
}

fn path_of(dir: &Path, parts: &[String]) -> PathBuf {
    parts.iter().fold(dir.to_path_buf(), |p, x| p.join(x))
}

/// Whether the key's stop has come as far as `stage`.
pub fn key_at(dir: &Path, stage: Stage, tenant: &str, fp: &str) -> bool {
    key_mark(stage, tenant, fp).is_some_and(|p| text_at(&path_of(dir, &p)).is_some())
}

/// Writes that it has; `false` when it could not be.
pub fn set_key(dir: &Path, stage: Stage, tenant: &str, fp: &str) -> bool {
    key_mark(stage, tenant, fp).is_some_and(|p| put(dir, &p, "ok\n"))
}

fn whom_mark(whom: &Whom) -> Option<Vec<String>> {
    let parts: &[&str] = match whom {
        Whom::Computer(c) if computer_ok(c) => &["done", "computer", c],
        Whom::Member { tenant, member } if valid_code(tenant) && valid_code(member) => {
            &["done", "member", tenant, member]
        }
        _ => return None,
    };
    Some(parts.iter().map(|p| (*p).to_owned()).collect())
}

/// Whether nothing is left to do for a computer or a member.
pub fn whom_done(dir: &Path, whom: &Whom) -> bool {
    whom_mark(whom).is_some_and(|p| text_at(&path_of(dir, &p)).is_some())
}

/// Writes that; `false` when it could not be.
pub fn set_whom_done(dir: &Path, whom: &Whom) -> bool {
    whom_mark(whom).is_some_and(|p| put(dir, &p, "ok\n"))
}

fn text_at(path: &Path) -> Option<String> {
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    f.take(16).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The folders are made one by one and each is synced into the one above it: a mark that is
/// answered for is there after a power cut. Whole text under a new name, then renamed.
pub(crate) fn put(dir: &Path, parts: &[String], text: &str) -> bool {
    let write = || -> std::io::Result<()> {
        let mut at = dir.to_path_buf();
        for p in &parts[..parts.len() - 1] {
            let next = at.join(p);
            match DirBuilder::new().mode(0o700).create(&next) {
                Ok(()) => File::open(&at)?.sync_all()?,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            at = next;
        }
        // a leading dot: no tenant, key or site has one
        let temp = at.join(format!(".new-{}", std::process::id()));
        match fs::remove_file(&temp) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(&temp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&temp, at.join(&parts[parts.len() - 1]))?;
        File::open(&at)?.sync_all()
    };
    write().is_ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::{Scratch, FP_A, FP_B};

    #[test]
    fn blocked_is_not_done() {
        let s = Scratch::new("marks-stage");
        assert!(set_key(&s.0, Stage::Blocked, "acme", FP_A));
        assert!(key_at(&s.0, Stage::Blocked, "acme", FP_A));
        assert!(
            !key_at(&s.0, Stage::Done, "acme", FP_A),
            "reason: blocked_read_as_done"
        );
        assert!(!key_at(&s.0, Stage::Blocked, "acme", FP_B));
    }

    #[test]
    fn a_fingerprint_with_a_slash_is_one_name() {
        assert!(FP_A.contains('/'));
        let name = key_name(FP_A).unwrap();
        assert_eq!(name.len(), 64);
        assert!(
            name.bytes().all(|b| b.is_ascii_hexdigit()),
            "reason: name_not_hex"
        );
        for bad in ["", "SHA256:", "SHA256:AAAA", "MD5:00", "../x"] {
            assert_eq!(key_name(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_no_code_gets_no_mark() {
        let s = Scratch::new("marks-bad");
        for bad in ["..", "a/b", ""] {
            assert!(!set_key(&s.0, Stage::Done, bad, FP_A), "{bad}");
        }
        assert_eq!(fs::read_dir(&s.0).unwrap().count(), 0);
    }

    #[test]
    fn a_mark_that_cannot_be_written_is_said() {
        let s = Scratch::new("marks-unwritten");
        fs::write(s.0.join("done"), "").unwrap();
        assert!(
            !set_key(&s.0, Stage::Done, "acme", FP_A),
            "reason: unwritten_mark_not_said"
        );
    }
}
