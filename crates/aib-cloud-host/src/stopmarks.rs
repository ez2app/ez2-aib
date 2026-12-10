// SPDX-License-Identifier: Apache-2.0
//! How far each stop has come (DESIGN-stop-computer-member r3 §4, §5a): small files next to the
//! stopped list. What is to do is the list itself, a line without its `done` mark; a mark that is
//! lost only has its step done again.
//!
//! ```text
//! blocked/sshkey/<tenant>/<key>        nothing new comes in, what was open is cut
//! done/sshkey/<tenant>/<key>           and everything is cleaned
//! cut/<tenant>/<key>/<site>            "due": to be cut there; "done": cut there
//! ```
//! `<key>` is the fingerprint in hex: as `ssh-keygen` prints it, it may hold a `/`. A tenant and a
//! site are folders and names of their own, since both may hold a `.`.
//!
//! `due` is written before a line is taken out. A line of an add that was killed half-way is at a
//! site neither the roster nor the source file names; once the line is gone, nothing but this
//! mark says that the site is still to be cut.
//! Linux host only; nothing here is for Windows.

use aib_cloud::site::valid_code;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

/// Whether a key's connections at a site are still to be cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cut {
    Due,
    Done,
}

impl Cut {
    fn text(self) -> &'static str {
        match self {
            Cut::Due => "due\n",
            Cut::Done => "done\n",
        }
    }
}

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

fn cut_mark(tenant: &str, fp: &str, site: &str) -> Option<[String; 4]> {
    let key = key_name(fp)?;
    (valid_code(tenant) && valid_code(site))
        .then(|| ["cut".to_owned(), tenant.to_owned(), key, site.to_owned()])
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

/// What the mark for this key at this site says; `None` when there is none. A mark that reads as
/// neither is still to be cut.
pub fn cut_at(dir: &Path, tenant: &str, fp: &str, site: &str) -> Option<Cut> {
    let text = text_at(&path_of(dir, &cut_mark(tenant, fp, site)?))?;
    Some(if text == Cut::Done.text() {
        Cut::Done
    } else {
        Cut::Due
    })
}

/// Writes it; `false` when it could not be.
pub fn set_cut(dir: &Path, tenant: &str, fp: &str, site: &str, cut: Cut) -> bool {
    cut_mark(tenant, fp, site).is_some_and(|p| put(dir, &p, cut.text()))
}

/// The sites that have a cut mark for this key, due or done: every one it was shut out of.
/// `None` when they cannot be read; no mark at all is none.
pub fn cut_sites(dir: &Path, tenant: &str, fp: &str) -> Option<Vec<String>> {
    let mut parts = cut_mark(tenant, fp, "xx")?.to_vec();
    parts.pop();
    let names = match fs::read_dir(path_of(dir, &parts)) {
        Ok(n) => n,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Vec::new()),
        Err(_) => return None,
    };
    let mut sites = Vec::new();
    for n in names {
        let name = n.ok()?.file_name().into_string().ok()?;
        // a temporary file a killed run left starts with a dot: no site does
        if valid_code(&name) {
            sites.push(name);
        }
    }
    sites.sort();
    Some(sites)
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
    fn a_mark_is_one_keys_at_one_site_of_one_tenant() {
        let s = Scratch::new("marks-one");
        assert_eq!(cut_at(&s.0, "acme", FP_A, "shop"), None);
        assert!(set_cut(&s.0, "acme", FP_A, "shop", Cut::Due));
        assert_eq!(cut_at(&s.0, "acme", FP_A, "shop"), Some(Cut::Due));
        assert!(set_cut(&s.0, "acme", FP_A, "shop", Cut::Done));
        assert_eq!(
            cut_at(&s.0, "acme", FP_A, "shop"),
            Some(Cut::Done),
            "reason: done_not_kept"
        );
        for (t, k, c) in [
            ("acme", FP_B, "shop"),
            ("acme", FP_A, "blog"),
            ("other", FP_A, "shop"),
        ] {
            assert_eq!(cut_at(&s.0, t, k, c), None, "reason: mark_shared {t} {c}");
        }
    }

    #[test]
    fn the_marked_sites_are_one_keys_due_and_done() {
        let s = Scratch::new("marks-sites");
        assert_eq!(cut_sites(&s.0, "acme", FP_A), Some(vec![]));
        assert!(set_cut(&s.0, "acme", FP_A, "shop", Cut::Done));
        assert!(set_cut(&s.0, "acme", FP_A, "blog", Cut::Due));
        assert!(set_cut(&s.0, "acme", FP_B, "other", Cut::Due));
        let mut p = path_of(&s.0, &cut_mark("acme", FP_A, "shop").unwrap());
        p.set_file_name(".new-7");
        fs::write(&p, "").unwrap();
        assert_eq!(
            cut_sites(&s.0, "acme", FP_A),
            Some(vec!["blog".to_owned(), "shop".to_owned()]),
            "reason: marked_sites_differ"
        );
        fs::write(s.0.join("plain"), "").unwrap();
        assert_eq!(cut_sites(&s.0.join("plain"), "acme", FP_A), None);
    }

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
            assert!(!set_cut(&s.0, bad, FP_A, "shop", Cut::Due), "{bad}");
            assert!(!set_cut(&s.0, "acme", FP_A, bad, Cut::Due), "{bad}");
            assert!(!set_key(&s.0, Stage::Done, bad, FP_A), "{bad}");
        }
        assert_eq!(fs::read_dir(&s.0).unwrap().count(), 0);
    }

    #[test]
    fn a_mark_cut_short_is_still_due() {
        let s = Scratch::new("marks-short");
        assert!(set_cut(&s.0, "acme", FP_A, "shop", Cut::Done));
        let p = path_of(&s.0, &cut_mark("acme", FP_A, "shop").unwrap());
        fs::write(&p, "do").unwrap();
        assert_eq!(
            cut_at(&s.0, "acme", FP_A, "shop"),
            Some(Cut::Due),
            "reason: short_mark_read_as_cut"
        );
    }

    #[test]
    fn a_mark_that_cannot_be_written_is_said() {
        let s = Scratch::new("marks-unwritten");
        fs::write(s.0.join("cut"), "").unwrap();
        assert!(
            !set_cut(&s.0, "acme", FP_A, "shop", Cut::Done),
            "reason: unwritten_mark_not_said"
        );
    }
}
