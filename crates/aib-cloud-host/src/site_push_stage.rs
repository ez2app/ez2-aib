// SPDX-License-Identifier: Apache-2.0
//! `site-push-put <code> <sha256> <size>` (IFACE-site-push-host-aibd-001c4-1208 r1 §1, PLAN-site-pv19
//! r26 §9.3): the gate account takes one package from stdin into its own stage, never root.
//!
//! - Exactly `size` bytes and then the end of input: one byte more or less is refused
//!   (`push_size_mismatch`), and so is a package whose SHA-256 is not the one named first
//!   (`push_sha_mismatch`). Nothing refused stays behind.
//! - At most [`MAX_PKG`] bytes a package (aibd's site_seat.rs packs to the same limit), at most
//!   [`TENANT_QUOTA`] staged a tenant (`push_stage_full`), one put at a time a tenant
//!   (`push_put_busy`), and a staged package is gone after [`PUT_SECS`].
//! - `<stage>/<tenant>/` is the gate account's, 0700; the put id is 128 random bits, never counted
//!   up (r26 §9.3 L2). Another tenant's put id is simply not in this tenant's folder.
//! - Root reads a staged package only through [`staged`] and the worker's own opening (O_NOFOLLOW,
//!   owner and mode checked, the hash counted again): the gate account's word is taken for
//!   nothing.

use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The gate account's stage (0700), one folder a tenant.
pub const STAGE: &str = "/var/lib/ez2-host-gate/push-stage";
/// Root's switch for the v2 actions (IFACE r1 §5, r26 §4 1b L4): there ⇒ open; a signed sheet puts
/// it after the push receipts; never a constant in aibd.
pub const ENABLED_FILE: &str = "/etc/ez2/site-ops-v2-enabled";
/// One package at most (aibd site_seat.rs: 64 MiB).
pub const MAX_PKG: u64 = 64 * 1024 * 1024;
/// What one tenant may have staged at once.
pub const TENANT_QUOTA: u64 = 4 * MAX_PKG;
/// How long a staged package is kept, and how long a put may hold the tenant's turn.
pub const PUT_SECS: u64 = 3600;

const BUSY: &str = ".busy";
const PART: &str = ".part-";
const META: &str = ".meta";

/// What the stage says about one package.
#[derive(Debug, PartialEq, Eq)]
pub struct Staged {
    pub code: String,
    /// the owner card (serial code) that put it: another card of the same tenant does not
    /// get it (afb95 REVIEW-site-push-aibd-r0 M2)
    pub serial: String,
    pub sha256: String,
    pub size: u64,
    pub expires_at: u64,
}

fn lower_hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn kept(p: &Path, uid: u32, dir: bool) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| {
        (if dir {
            m.file_type().is_dir()
        } else {
            m.file_type().is_file()
        }) && m.uid() == uid
            && m.mode() & 0o077 == 0
    })
}

fn open_new(p: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(p)
}

fn read_small(p: &Path, uid: u32) -> Option<String> {
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(p)
        .ok()?;
    let m = f.metadata().ok()?;
    if !m.file_type().is_file() || m.uid() != uid || m.mode() & 0o077 != 0 || m.len() > 256 {
        return None;
    }
    let mut t = String::new();
    f.take(256).read_to_string(&mut t).ok()?;
    Some(t)
}

fn parse_meta(t: &str) -> Option<Staged> {
    let line = t.strip_suffix('\n')?;
    let [code, serial, sha, size, exp] = line.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let staged = Staged {
        code: code.to_owned(),
        serial: serial.to_owned(),
        sha256: sha.to_owned(),
        size: size.parse().ok()?,
        expires_at: exp.parse().ok()?,
    };
    (meta_text(&staged) == t).then_some(staged)
}

fn meta_text(s: &Staged) -> String {
    format!(
        "{} {} {} {} {}\n",
        s.code, s.serial, s.sha256, s.size, s.expires_at
    )
}

/// The tenant's own folder, made 0700 when missing; `None` when the stage or the folder is not
/// the gate account's alone.
fn tenant_dir(stage: &Path, uid: u32, tenant: &str) -> Option<PathBuf> {
    if !kept(stage, uid, true) {
        return None;
    }
    let dir = stage.join(tenant);
    if std::fs::symlink_metadata(&dir).is_err() {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(&dir).ok()?;
    }
    kept(&dir, uid, true).then_some(dir)
}

/// Removes what is past its time; answers the bytes still staged.
fn sweep(dir: &Path, uid: u32, now: u64) -> u64 {
    let mut total = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return u64::MAX;
    };
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        let p = e.path();
        if lower_hex(name, 32) {
            let meta = dir.join(format!("{name}{META}"));
            match read_small(&meta, uid).as_deref().and_then(parse_meta) {
                Some(s) if now < s.expires_at => total += s.size,
                _ => {
                    let _ = std::fs::remove_file(&p);
                    let _ = std::fs::remove_file(&meta);
                }
            }
        } else if let Some(id) = name.strip_suffix(META) {
            if lower_hex(id, 32) && std::fs::symlink_metadata(dir.join(id)).is_err() {
                let _ = std::fs::remove_file(&p);
            }
        } else if name.starts_with(PART) {
            // a put that never finished: its own run removes it; one older than a turn is left
            // over from a gate that was stopped
            let old = e
                .metadata()
                .ok()
                .and_then(|m| u64::try_from(m.mtime()).ok())
                .is_none_or(|t| now.saturating_sub(t) >= PUT_SECS);
            if old {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    total
}

/// The tenant's turn: `.busy` made new, removed when dropped.
struct Turn(PathBuf);

impl Drop for Turn {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn take_turn(dir: &Path, uid: u32, now: u64) -> Result<Turn, &'static str> {
    let p = dir.join(BUSY);
    for _ in 0..2 {
        match open_new(&p) {
            Ok(mut f) => {
                f.write_all(format!("{now}\n").as_bytes())
                    .map_err(|_| "push_put_busy")?;
                return Ok(Turn(p));
            }
            Err(_) => {
                let since =
                    read_small(&p, uid).and_then(|t| t.strip_suffix('\n')?.parse::<u64>().ok());
                if since.is_some_and(|t| now.saturating_sub(t) < PUT_SECS) {
                    return Err("push_put_busy");
                }
                // a turn past its time (or not the gate's own file): taken back once
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    Err("push_put_busy")
}

/// The stage folder and the account it must belong to (the gate's on the host; tests their own).
#[derive(Clone, Copy)]
pub struct Stage<'a> {
    pub dir: &'a Path,
    pub uid: u32,
}

/// Whose put: the gate's `--customer` and the accepted certificate's serial code.
#[derive(Clone, Copy)]
pub struct Who<'a> {
    pub tenant: &'a str,
    pub serial: &'a str,
}

/// One put. `code` is already the tenant's own site (the gate checked it against its table);
/// the answer is the four lines the interface names.
pub fn put(
    at: Stage,
    who: Who,
    code: &str,
    sha256: &str,
    size: &str,
    input: &mut dyn Read,
    now: u64,
) -> Result<String, &'static str> {
    let (stage, uid) = (at.dir, at.uid);
    let size: u64 = match size.parse() {
        Ok(n) if !size.starts_with('0') && n > 0 && size.bytes().all(|b| b.is_ascii_digit()) => n,
        _ => return Err("push_put_bad"),
    };
    if !lower_hex(sha256, 64) {
        return Err("push_put_bad");
    }
    if size > MAX_PKG {
        return Err("push_too_big");
    }
    let dir = tenant_dir(stage, uid, who.tenant).ok_or("push_stage_bad")?;
    let _turn = take_turn(&dir, uid, now)?;
    let held = sweep(&dir, uid, now);
    if held.saturating_add(size) > TENANT_QUOTA {
        return Err("push_stage_full");
    }
    let mut id = [0u8; 16];
    getrandom::fill(&mut id).map_err(|_| "push_stage_bad")?;
    let id = hex(&id);
    let part = dir.join(format!("{PART}{id}"));
    let got = receive(&part, sha256, size, input);
    if let Err(e) = got {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    let staged = Staged {
        code: code.to_owned(),
        serial: who.serial.to_owned(),
        sha256: sha256.to_owned(),
        size,
        expires_at: now + PUT_SECS,
    };
    let meta = dir.join(format!("{id}{META}"));
    let done = open_new(&meta)
        .and_then(|mut f| {
            f.write_all(meta_text(&staged).as_bytes())?;
            f.sync_all()
        })
        .and_then(|()| std::fs::rename(&part, dir.join(&id)))
        .and_then(|()| std::fs::File::open(&dir)?.sync_all());
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
        let _ = std::fs::remove_file(&meta);
        return Err("push_stage_bad");
    }
    Ok(format!(
        "put_id {id}\nsha256 {sha256}\nsize {size}\nexpires_at {}\n",
        staged.expires_at
    ))
}

/// Every refusal word a push answers (IFACE r1 §1 plus push_put_bad / push_stage_bad): the gate
/// prints `gate_refused` and `code <word>`; aibd's GATE_CODES reads
/// fixtures/site-ops/push-refusals.txt, which a test keeps equal to this list.
pub const REFUSALS: [&str; 25] = [
    "push_ops_closed",
    "site_not_yours",
    "push_put_bad",
    "push_stage_bad",
    "push_too_big",
    "push_size_mismatch",
    "push_sha_mismatch",
    "push_put_busy",
    "push_stage_full",
    "push_put_unknown",
    "push_slug_bad",
    "push_kind_bad",
    "push_live_refused",
    "push_site_broken",
    "push_disk_low",
    "push_pkg_bad",
    "push_id_unknown",
    "push_not_latest",
    "push_apply_bad",
    "push_plan_unknown",
    "push_plan_expired",
    "push_sign_needed",
    "push_site_busy",
    "push_rate_limited",
    "push_needs_recovery",
];

/// `site-push-put <code> <sha256> <size>` as the gate runs it: closed unless root's switch is
/// there (`open`), only one of the tenant's own sites, then [`put`].
pub fn gate_put(
    at: Stage,
    open: bool,
    sites: &[&str],
    who: Who,
    words: [&str; 3],
    input: &mut dyn Read,
    now: u64,
) -> Result<String, &'static str> {
    let [code, sha256, size] = words;
    if !open {
        return Err("push_ops_closed");
    }
    if !sites.contains(&code) {
        return Err("site_not_yours");
    }
    put(at, who, code, sha256, size, input, now)
}

/// Exactly `size` bytes, then the end of input; their hash must be `sha256`.
fn receive(part: &Path, sha256: &str, size: u64, input: &mut dyn Read) -> Result<(), &'static str> {
    let mut f = open_new(part).map_err(|_| "push_stage_bad")?;
    let mut h = Sha256::new();
    let mut left = size;
    let mut buf = vec![0u8; 64 * 1024];
    while left > 0 {
        let want = usize::try_from(left.min(buf.len() as u64)).unwrap_or(buf.len());
        let n = match input.read(&mut buf[..want]) {
            Ok(0) => return Err("push_size_mismatch"),
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err("push_size_mismatch"),
        };
        h.update(&buf[..n]);
        f.write_all(&buf[..n]).map_err(|_| "push_stage_bad")?;
        left -= n as u64;
    }
    let mut one = [0u8; 1];
    loop {
        match input.read(&mut one) {
            Ok(0) => break,
            Ok(_) => return Err("push_size_mismatch"),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err("push_size_mismatch"),
        }
    }
    if hex(&h.finalize()) != sha256 {
        return Err("push_sha_mismatch");
    }
    f.sync_all().map_err(|_| "push_stage_bad")
}

/// A tenant's staged package by its put id, while it is good: `None` for another tenant's id,
/// another owner card's (afb95 M2), one past its time, or anything not the gate account's own
/// file.
pub fn staged(at: Stage, who: Who, put_id: &str, now: u64) -> Option<Staged> {
    let (stage, uid) = (at.dir, at.uid);
    if !lower_hex(put_id, 32) || !kept(stage, uid, true) {
        return None;
    }
    let dir = stage.join(who.tenant);
    if !kept(&dir, uid, true) || !kept(&dir.join(put_id), uid, false) {
        return None;
    }
    let s = parse_meta(&read_small(&dir.join(format!("{put_id}{META}")), uid)?)?;
    let len = std::fs::symlink_metadata(dir.join(put_id)).ok()?.len();
    (now < s.expires_at && len == s.size && s.serial == who.serial).then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch() -> (Scratch, PathBuf) {
        use std::os::unix::fs::DirBuilderExt;
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).unwrap();
        let base = std::env::temp_dir().join(format!("pushstage-{}", hex(&r)));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&base)
            .unwrap();
        let stage = base.join("stage");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&stage)
            .unwrap();
        (Scratch(base), stage)
    }

    fn me() -> u32 {
        // a file this thread makes is this process's user's (tests run side by side: each its own name)
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).unwrap();
        let p = std::env::temp_dir().join(format!("pushstage-me-{}", hex(&r)));
        std::fs::write(&p, b"").unwrap();
        let uid = std::fs::metadata(&p).unwrap().uid();
        std::fs::remove_file(&p).unwrap();
        uid
    }

    fn sha(b: &[u8]) -> String {
        hex(&Sha256::digest(b))
    }

    const NOW: u64 = 1_796_130_600;
    const CARD: &str = "0123456789abcdef";
    const OTHER_CARD: &str = "fedcba9876543210";

    fn who(tenant: &str) -> Who<'_> {
        Who {
            tenant,
            serial: CARD,
        }
    }

    fn put_bytes(
        stage: &Path,
        tenant: &str,
        named: &[u8],
        sent: &[u8],
        size: usize,
    ) -> Result<String, &'static str> {
        put(
            Stage {
                dir: stage,
                uid: me(),
            },
            Who {
                tenant,
                serial: CARD,
            },
            "cdefghij",
            &sha(named),
            &size.to_string(),
            &mut &sent[..],
            NOW,
        )
    }

    fn id_of(answer: &str) -> String {
        answer
            .lines()
            .next()
            .unwrap()
            .strip_prefix("put_id ")
            .unwrap()
            .to_owned()
    }

    #[test]
    fn exactly_the_named_bytes_are_staged_and_answered() {
        let (_s, stage) = scratch();
        let pkg = b"PK\x03\x04 a package";
        let a = put_bytes(&stage, "jiangneng", pkg, pkg, pkg.len()).unwrap();
        let id = id_of(&a);
        assert!(lower_hex(&id, 32), "reason: put_id_shape");
        assert_eq!(
            a,
            format!(
                "put_id {id}\nsha256 {}\nsize {}\nexpires_at {}\n",
                sha(pkg),
                pkg.len(),
                NOW + PUT_SECS
            )
        );
        let s = staged(
            Stage {
                dir: &stage,
                uid: me(),
            },
            who("jiangneng"),
            &id,
            NOW + 1,
        )
        .expect("reason: staged_missing");
        assert_eq!((s.code.as_str(), s.size), ("cdefghij", pkg.len() as u64));
        assert_eq!(
            std::fs::read(stage.join("jiangneng").join(&id)).unwrap(),
            pkg
        );
        // the turn is given back: a second put goes in
        let b = put_bytes(&stage, "jiangneng", pkg, pkg, pkg.len()).unwrap();
        assert_ne!(id_of(&b), id, "reason: put_id_repeats");
    }

    /// r26 §9.3 knives: one byte more or less, or another hash, is refused and leaves nothing.
    #[test]
    fn one_byte_more_or_less_or_another_hash_is_refused() {
        let (_s, stage) = scratch();
        let pkg = b"0123456789";
        let mut more = pkg.to_vec();
        more.push(b'x');
        assert_eq!(
            put_bytes(&stage, "t", pkg, &more, pkg.len()),
            Err("push_size_mismatch"),
            "reason: put_one_more"
        );
        assert_eq!(
            put_bytes(&stage, "t", pkg, &pkg[..9], pkg.len()),
            Err("push_size_mismatch"),
            "reason: put_one_less"
        );
        assert_eq!(
            put_bytes(&stage, "t", b"0123456788", pkg, pkg.len()),
            Err("push_sha_mismatch"),
            "reason: put_sha"
        );
        let left: Vec<_> = std::fs::read_dir(stage.join("t"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(left.is_empty(), "reason: put_leftover {left:?}");
        // and the same bytes, exactly, go in
        assert!(put_bytes(&stage, "t", pkg, pkg, pkg.len()).is_ok());
    }

    #[test]
    fn size_and_hash_words_outside_their_shape_are_refused() {
        let (_s, stage) = scratch();
        let h = sha(b"x");
        let p = |sha: &str, size: &str| {
            put(
                Stage {
                    dir: &stage,
                    uid: me(),
                },
                who("t"),
                "cdefghij",
                sha,
                size,
                &mut &b"x"[..],
                NOW,
            )
        };
        assert!(p(&h, "1").is_ok());
        for bad in ["0", "01", "-1", "+1", "1 ", "", "x"] {
            assert_eq!(
                p(&h, bad),
                Err("push_put_bad"),
                "reason: put_size_word {bad:?}"
            );
        }
        assert_eq!(
            p(&h.to_uppercase(), "1"),
            Err("push_put_bad"),
            "reason: put_sha_upper"
        );
        assert_eq!(
            p(&h[..63], "1"),
            Err("push_put_bad"),
            "reason: put_sha_short"
        );
        assert_eq!(
            p(&h, &MAX_PKG.to_string()).map(|_| ()),
            Err("push_size_mismatch"),
            "the limit itself is allowed (and then one byte is short)"
        );
        assert_eq!(
            p(&h, &(MAX_PKG + 1).to_string()),
            Err("push_too_big"),
            "reason: put_too_big"
        );
    }

    #[test]
    fn one_put_at_a_time_a_tenant_and_a_stale_turn_is_taken_back() {
        let (_s, stage) = scratch();
        let pkg = b"abc";
        let dir = tenant_dir(&stage, me(), "t").unwrap();
        let busy = dir.join(BUSY);
        open_new(&busy)
            .unwrap()
            .write_all(format!("{}\n", NOW - 10).as_bytes())
            .unwrap();
        assert_eq!(
            put_bytes(&stage, "t", pkg, pkg, 3),
            Err("push_put_busy"),
            "reason: put_busy"
        );
        // another tenant is not held up
        assert!(
            put_bytes(&stage, "u", pkg, pkg, 3).is_ok(),
            "reason: busy_other_tenant"
        );
        std::fs::remove_file(&busy).unwrap();
        open_new(&busy)
            .unwrap()
            .write_all(format!("{}\n", NOW - PUT_SECS).as_bytes())
            .unwrap();
        assert!(
            put_bytes(&stage, "t", pkg, pkg, 3).is_ok(),
            "reason: busy_stale_kept"
        );
        assert!(
            std::fs::symlink_metadata(&busy).is_err(),
            "reason: turn_not_given_back"
        );
    }

    #[test]
    fn another_tenants_put_id_and_a_past_one_are_not_staged() {
        let (_s, stage) = scratch();
        let pkg = b"abc";
        let id = id_of(&put_bytes(&stage, "t", pkg, pkg, 3).unwrap());
        assert!(staged(
            Stage {
                dir: &stage,
                uid: me()
            },
            who("t"),
            &id,
            NOW + PUT_SECS - 1
        )
        .is_some());
        assert!(
            staged(
                Stage {
                    dir: &stage,
                    uid: me()
                },
                who("u"),
                &id,
                NOW
            )
            .is_none(),
            "reason: put_other_tenant"
        );
        // afb95 M2: the same tenant, another owner card
        assert!(
            staged(
                Stage {
                    dir: &stage,
                    uid: me()
                },
                Who {
                    tenant: "t",
                    serial: OTHER_CARD
                },
                &id,
                NOW
            )
            .is_none(),
            "reason: put_other_card"
        );
        assert!(
            staged(
                Stage {
                    dir: &stage,
                    uid: me()
                },
                who("t"),
                &id,
                NOW + PUT_SECS
            )
            .is_none(),
            "reason: put_past_time"
        );
        // a later put sweeps it away
        let later = put(
            Stage {
                dir: &stage,
                uid: me(),
            },
            who("t"),
            "cdefghij",
            &sha(pkg),
            "3",
            &mut &pkg[..],
            NOW + PUT_SECS,
        )
        .unwrap();
        assert!(!stage.join("t").join(&id).exists(), "reason: put_not_swept");
        assert!(staged(
            Stage {
                dir: &stage,
                uid: me()
            },
            who("t"),
            &id_of(&later),
            NOW + PUT_SECS
        )
        .is_some());
    }

    #[test]
    fn a_tenant_holds_at_most_its_quota() {
        let (_s, stage) = scratch();
        let dir = tenant_dir(&stage, me(), "t").unwrap();
        // four packages' worth already staged (only their meta lines count; the files are small)
        for i in 0..4u8 {
            let id = hex(&[i; 16]);
            open_new(&dir.join(&id)).unwrap();
            let s = Staged {
                code: "cdefghij".into(),
                serial: CARD.into(),
                sha256: "0".repeat(64),
                size: MAX_PKG - 1,
                expires_at: NOW + 60,
            };
            open_new(&dir.join(format!("{id}{META}")))
                .unwrap()
                .write_all(meta_text(&s).as_bytes())
                .unwrap();
        }
        // 4 × (MAX_PKG − 1) held: 4 more bytes reach the quota exactly, 5 pass it
        assert_eq!(
            put_bytes(&stage, "t", b"abcde", b"abcde", 5),
            Err("push_stage_full"),
            "reason: put_quota"
        );
        assert!(
            put_bytes(&stage, "t", b"abcd", b"abcd", 4).is_ok(),
            "reason: put_quota_edge"
        );
    }

    #[test]
    fn a_stage_others_may_write_is_not_used() {
        use std::os::unix::fs::PermissionsExt;
        let (_s, stage) = scratch();
        std::fs::set_permissions(&stage, std::fs::Permissions::from_mode(0o770)).unwrap();
        assert_eq!(
            put_bytes(&stage, "t", b"a", b"a", 1),
            Err("push_stage_bad"),
            "reason: stage_group_writable"
        );
        std::fs::set_permissions(&stage, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(put_bytes(&stage, "t", b"a", b"a", 1).is_ok());
    }

    /// IFACE r1: the gate's put answer as aibd reads it (put id pinned to `55`×16) and the closed
    /// list of refusal words; the gate moves first, aibd follows these files.
    #[test]
    fn put_answer_and_refusal_words_are_the_shared_fixtures() {
        let (_s, stage) = scratch();
        let at = Stage {
            dir: &stage,
            uid: me(),
        };
        let pkg = b"PK\x03\x04 fixture";
        let words = ["cdefghij", &sha(pkg), &pkg.len().to_string()];
        let a = gate_put(
            at,
            true,
            &["cdefghij"],
            who("jiangneng"),
            [words[0], words[1], words[2]],
            &mut &pkg[..],
            NOW,
        )
        .unwrap();
        let pinned = a.replacen(&id_of(&a), &"55".repeat(16), 1);
        assert_eq!(
            pinned,
            include_str!("../fixtures/site-ops/put-ok.txt"),
            "reason: fixture_put_ok"
        );
        let listed: Vec<&str> = include_str!("../fixtures/site-ops/push-refusals.txt")
            .lines()
            .collect();
        assert_eq!(listed, REFUSALS, "reason: fixture_push_refusals");
    }

    /// Closed until root's switch is there; only the tenant's own sites; each with its good
    /// neighbour.
    #[test]
    fn put_is_closed_without_the_switch_and_only_for_own_sites() {
        let (_s, stage) = scratch();
        let at = Stage {
            dir: &stage,
            uid: me(),
        };
        let h = sha(b"x");
        let go = |open: bool, code: &str| {
            gate_put(
                at,
                open,
                &["cdefghij", "klmnopqr"],
                who("t"),
                [code, &h, "1"],
                &mut &b"x"[..],
                NOW,
            )
        };
        assert_eq!(
            go(false, "cdefghij"),
            Err("push_ops_closed"),
            "reason: put_closed"
        );
        assert_eq!(
            go(true, "stuvwxyz"),
            Err("site_not_yours"),
            "reason: put_other_site"
        );
        assert!(go(true, "klmnopqr").is_ok(), "reason: put_own_site");
        for w in [
            "push_ops_closed",
            "site_not_yours",
            "push_put_bad",
            "push_stage_bad",
            "push_too_big",
            "push_size_mismatch",
            "push_sha_mismatch",
            "push_put_busy",
            "push_stage_full",
        ] {
            assert!(REFUSALS.contains(&w), "reason: refusal_unlisted {w}");
        }
    }
}
