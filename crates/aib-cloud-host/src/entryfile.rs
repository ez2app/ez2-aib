// SPDX-License-Identifier: Apache-2.0
//! The entry's key file under a small lock of its own (DESIGN-card-revoke r4 §3d).
//!
//! `/etc/ssh/ez2-entry/authorized_keys`, root's, 0644: one line per customer's entry key, its
//! forced command naming the tenant (`… customer --tenant <t> …`, [`aib_cloud::roster::entry_lines`]).
//! A stop of one entry key writes its `entry` line on the stopped list first, then takes its line
//! out of this file here ([`take_out`]) and reads the rest back: so a host put back to a version
//! that reads no `entry` line does not let it in either.
//!
//! Only the line of that key **at that tenant** goes: one key may be at two tenants, and a stop at
//! one must not shut the other out. The lock is held for one read and one write; the order is the
//! host lock, the jump files' lock, this one, the stopped list's, and nobody waits for an earlier
//! one while holding a later one. A sheet that writes the file whole does not take it yet: two
//! of them at once is a person's to keep apart. Linux host only; nothing here is for Windows.

use crate::jumpfile::fingerprints;
use crate::sshkeywrite::{dir_safe, read_before, reads_back, swap_in, Before, Owner, WriteBad};
use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

/// The entry's key file on the host.
pub const FILE: &str = "/etc/ssh/ez2-entry/authorized_keys";
/// The lock's name, next to the stopped list ([`crate::stoplist::DIR`]).
const LOCK: &str = "entry.lock";
/// How many waits a writer gives another one (a tenth of a second each on the host).
const TRIES: u32 = 100;

/// The lock on the entry's key file, held until dropped.
pub struct EntryLock {
    _file: File,
}

impl EntryLock {
    /// `dir`: [`crate::stoplist::DIR`]; `wait`: one short wait between two tries.
    pub fn take(dir: &Path, wait: &dyn Fn()) -> Result<EntryLock, &'static str> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(dir.join(LOCK))
            .map_err(|_| "entry_lock")?;
        for _ in 0..TRIES {
            match file.try_lock() {
                Ok(()) => return Ok(EntryLock { _file: file }),
                Err(TryLockError::WouldBlock) => wait(),
                Err(TryLockError::Error(_)) => return Err("entry_lock"),
            }
        }
        Err("entry_busy")
    }
}

/// The tenant a line's forced command names; `None` for a comment, or a line without one.
pub fn tenant_of(line: &str) -> Option<&str> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let mut words = line.split_ascii_whitespace();
    words.find(|w| *w == "--tenant")?;
    let t = words.next()?.split('"').next()?;
    aib_cloud::site::valid_code(t).then_some(t)
}

/// Whether a line lets `fp` in at `tenant`.
pub fn holds(line: &str, tenant: &str, fp: &str) -> bool {
    tenant_of(line) == Some(tenant) && fingerprints(line).iter().any(|f| f == fp)
}

/// The member a line's forced command names; `None` for a comment, or a line without one.
pub fn member_of(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if line.starts_with('#') {
        return None;
    }
    let mut words = line.split_ascii_whitespace();
    words.find(|w| *w == "--member")?;
    let m = words.next()?.split('"').next()?;
    (!m.is_empty()).then_some(m)
}

/// The key a line's forced command names with `--key`; `None` for a comment, or a line without
/// one (the lines written before 0f27eaa83).
pub fn key_arg_of(line: &str) -> Option<&str> {
    let line = line.trim_start();
    if line.starts_with('#') {
        return None;
    }
    let mut words = line.split_ascii_whitespace();
    words.find(|w| *w == "--key")?;
    let k = words.next()?.split('"').next()?;
    (!k.is_empty()).then_some(k)
}

/// One line of the key file at a tenant that may let a member in: its key, and the member and
/// the `--key` its forced command names, `None` when it names none (afb95 REVIEW 0e6a93df0b L1:
/// whether it is closed is asked of the customer command's own rule).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryLine {
    pub fp: String,
    pub member: Option<String>,
    pub key: Option<String>,
}

/// The `--key` hex of a fingerprint `SHA256:<base64>`, as the roster writes it (tests).
#[cfg(test)]
pub(crate) fn hex_of_fp(fp: &str) -> String {
    use base64::Engine as _;
    const H: &[u8; 16] = b"0123456789abcdef";
    let raw = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(fp.trim_start_matches("SHA256:"))
        .unwrap_or_default();
    raw.iter()
        .flat_map(|b| [H[usize::from(b >> 4)], H[usize::from(b & 15)]])
        .map(char::from)
        .collect()
}

/// A line of `fp` whose tenant does not read: it is never taken out, and may let the key in
/// anywhere (afb95 REVIEW 8bacb383fd N1). The roster writes none; one there is named.
fn untenanted(line: &str, fp: &str) -> bool {
    !line.trim_start().starts_with('#')
        && tenant_of(line).is_none()
        && fingerprints(line).iter().any(|f| f == fp)
}

/// What [`take_out`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// How many lines went.
    pub lines: usize,
    /// How many lines are left, without the empty ones.
    pub left: usize,
}

/// Takes every line of `fp` at `tenant` out of the file and reads the rest back, byte for byte as
/// it was. A file without such a line, or no file, is left alone. Never put back: a write that does
/// not read back is `Stuck`, since the old file would let the key in again.
pub fn take_out(
    _lock: &EntryLock,
    path: &Path,
    tenant: &str,
    fp: &str,
    owner: Owner,
    op: &str,
) -> Result<Taken, WriteBad> {
    dir_safe(path, owner).map_err(WriteBad::Refused)?;
    let was = match read_before(path).map_err(WriteBad::Refused)? {
        Before::Absent => Vec::new(),
        Before::Was(b) => b,
    };
    let (mut kept, mut lines, mut left) = (Vec::with_capacity(was.len()), 0, 0);
    for raw in was.split_inclusive(|b| *b == b'\n') {
        let line = String::from_utf8_lossy(raw);
        if holds(&line, tenant, fp) {
            lines += 1;
            continue;
        }
        kept.extend_from_slice(raw);
        if !line.trim().is_empty() {
            left += 1;
        }
    }
    if lines > 0 {
        match swap_in(path, &kept, owner, op) {
            Ok(()) => {}
            Err(w @ "swap_failed") => return Err(WriteBad::Stuck(w, path.to_path_buf())),
            Err(w) => return Err(WriteBad::Refused(w)),
        }
        if !reads_back(path, owner, Some(&kept)) {
            return Err(WriteBad::Stuck("readback_differs", path.to_path_buf()));
        }
    }
    Ok(Taken { lines, left })
}

/// Whether the file still has a line of `fp` at `tenant`; `Err` when it cannot be read, or when
/// it has a line of `fp` without a tenant that reads (N1).
pub fn still_in(path: &Path, tenant: &str, fp: &str) -> Result<bool, &'static str> {
    Ok(match read_before(path)? {
        Before::Absent => false,
        Before::Was(b) => {
            let text = String::from_utf8_lossy(&b);
            if text.lines().any(|l| untenanted(l, fp)) {
                return Err("entry_line_without_tenant");
            }
            text.lines().any(|l| holds(l, tenant, fp))
        }
    })
}

/// The lines at `tenant` that may let `member` in, each once, whatever the roster says (afb95
/// REVIEW 8bacb383fd L1): the lines naming the member, and the lines naming no member, as those
/// written before P4-a (roster.rs `entry_args_before`): whose they are cannot be told (b3c15782c
/// L1). Each with the member and the `--key` it names. `Err` when the file does not read, or has
/// a key's line without a tenant that reads (b3c15782c N1).
pub fn member_keys(
    path: &Path,
    tenant: &str,
    member: &str,
) -> Result<Vec<EntryLine>, &'static str> {
    let mut out: Vec<EntryLine> = Vec::new();
    if let Before::Was(b) = read_before(path)? {
        for l in String::from_utf8_lossy(&b).lines() {
            if fingerprints(l).iter().any(|f| untenanted(l, f)) {
                return Err("entry_line_without_tenant");
            }
            if tenant_of(l) != Some(tenant) {
                continue;
            }
            let named = match member_of(l) {
                Some(m) if m == member => Some(m.to_owned()),
                Some(_) => continue,
                None => None,
            };
            for fp in fingerprints(l) {
                let key = key_arg_of(l).map(str::to_owned);
                let e = EntryLine {
                    fp,
                    member: named.clone(),
                    key,
                };
                if !out.contains(&e) {
                    out.push(e);
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::Scratch;
    use std::fs;
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    use std::path::PathBuf;

    const OP: &str = "20261211T010000Z-5a5b5c5f";
    const A: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
    const B: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIC";
    const C: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMD";

    fn fp(body: &str) -> String {
        fingerprints(&format!("ssh-ed25519 {body}"))[0].clone()
    }

    /// Each line's key, and whether it names the member.
    fn named(got: Result<Vec<EntryLine>, &str>) -> Vec<(String, bool)> {
        got.unwrap()
            .into_iter()
            .map(|e| (e.fp, e.member.is_some()))
            .collect()
    }

    fn line(tenant: &str, body: &str, member: &str) -> String {
        format!(
            "command=\"sudo -n /usr/local/sbin/aib-cloud-host customer --tenant {tenant} --roles owner --member {member}\",restrict ssh-ed25519 {body} {member}\n"
        )
    }

    /// A folder for the lock, the entry's folder and its file holding `text`.
    fn set(text: &str) -> (Scratch, PathBuf, Owner) {
        let d = Scratch::new("entry");
        let dir = d.0.join("ez2-entry");
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let f = dir.join("authorized_keys");
        fs::write(&f, text).unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o644)).unwrap();
        let m = fs::metadata(&f).unwrap();
        let o = Owner {
            uid: m.uid(),
            gid: m.gid(),
        };
        (d, f, o)
    }

    /// One key's line at one tenant goes; the same key at another tenant, and other keys, stay
    /// word for word.
    #[test]
    fn only_that_key_at_that_tenant_goes() {
        let others = format!(
            "{}{}# a note\n",
            line("t-bbb", A, "m-01"),
            line("t-aaa", B, "m-02")
        );
        let text = format!("{}{others}", line("t-aaa", A, "m-01"));
        let (d, f, o) = set(&text);
        let lock = EntryLock::take(&d.0, &|| {}).unwrap();
        let t = take_out(&lock, &f, "t-aaa", &fp(A), o, OP).unwrap();
        assert_eq!(t, Taken { lines: 1, left: 3 });
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            others,
            "reason: rest_word_for_word"
        );
        assert!(!still_in(&f, "t-aaa", &fp(A)).unwrap());
        assert!(
            still_in(&f, "t-bbb", &fp(A)).unwrap(),
            "reason: other_tenant_kept"
        );
        let again = take_out(&lock, &f, "t-aaa", &fp(A), o, OP).unwrap();
        assert_eq!(again.lines, 0, "reason: nothing_twice");
    }

    /// The tenant is the forced command's, not a word somewhere else on the line.
    #[test]
    fn the_tenant_is_the_commands() {
        assert_eq!(tenant_of(&line("t-aaa", A, "m-01")), Some("t-aaa"));
        assert_eq!(tenant_of(&format!("# {}", line("t-aaa", A, "m-01"))), None);
        assert_eq!(
            tenant_of("command=\"x --tenant T/1\" ssh-ed25519 AAAA"),
            None
        );
        let last =
            format!("command=\"customer --roles owner --tenant t-aaa\",restrict ssh-ed25519 {A}");
        assert_eq!(tenant_of(&last), Some("t-aaa"), "reason: quote_cut");
        assert!(!holds(&line("t-aaa", B, "m-01"), "t-aaa", &fp(A)));
    }

    /// A file that is not root's folder's, or is a link, is not written.
    #[test]
    fn an_unsafe_place_is_refused() {
        let (d, f, o) = set(&line("t-aaa", A, "m-01"));
        let lock = EntryLock::take(&d.0, &|| {}).unwrap();
        fs::set_permissions(f.parent().unwrap(), fs::Permissions::from_mode(0o777)).unwrap();
        let r = take_out(&lock, &f, "t-aaa", &fp(A), o, OP);
        assert_eq!(r, Err(WriteBad::Refused("key_dir_unsafe")));
        assert!(
            still_in(&f, "t-aaa", &fp(A)).unwrap(),
            "reason: nothing_written"
        );
    }

    /// N1: a line of the key without a tenant that reads is named, not passed over; a comment
    /// is not a line.
    #[test]
    fn a_line_without_its_tenant_is_named() {
        let bare = format!("ssh-ed25519 {A} bare\n");
        let (d, f, o) = set(&format!("{}{bare}", line("t-aaa", A, "m-01")));
        let lock = EntryLock::take(&d.0, &|| {}).unwrap();
        assert_eq!(
            take_out(&lock, &f, "t-aaa", &fp(A), o, OP).unwrap().lines,
            1
        );
        assert_eq!(
            still_in(&f, "t-aaa", &fp(A)),
            Err("entry_line_without_tenant")
        );
        assert_eq!(
            still_in(&f, "t-aaa", &fp(B)),
            Ok(false),
            "reason: other_key"
        );
        let (_d, f, _) = set(&format!("# {bare}"));
        assert_eq!(still_in(&f, "t-aaa", &fp(A)), Ok(false), "reason: comment");
    }

    /// L1: the keys a member's lines at a tenant hold, whatever the roster says; another member,
    /// another tenant, a member whose name only begins the same and a comment are not theirs.
    #[test]
    fn a_members_lines_are_found() {
        let text = [
            line("t-aaa", A, "m-01"),
            line("t-aaa", B, "m-01"),
            line("t-aaa", A, "m-01"),
            line("t-aaa", C, "m-011"),
            line("t-bbb", C, "m-01"),
            format!("# {}", line("t-aaa", C, "m-01")),
        ]
        .concat();
        let (_d, f, _) = set(&text);
        assert_eq!(
            named(member_keys(&f, "t-aaa", "m-01")),
            vec![(fp(A), true), (fp(B), true)]
        );
        assert_eq!(member_keys(&f, "t-ccc", "m-01"), Ok(Vec::new()));
        let hex = hex_of_fp(&fp(A));
        let keyed = format!(
            "command=\"sudo -n /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --roles owner --key {hex} --member m-01\",restrict ssh-ed25519 {A} m-01\n"
        );
        let (_d, f, _) = set(&keyed);
        let got = member_keys(&f, "t-aaa", "m-01").unwrap();
        assert_eq!(got[0].key, Some(hex.clone()), "reason: key_read");
        assert_eq!(crate::customercmd::fp_of_hex(&hex), Some(fp(A)));
        assert_eq!(member_of(&line("t-aaa", A, "m-01")), Some("m-01"));
        let (_d, f, _) = set("");
        fs::remove_file(&f).unwrap();
        assert_eq!(
            member_keys(&f, "t-aaa", "m-01"),
            Ok(Vec::new()),
            "reason: no_file"
        );
    }

    /// b3c15782c L1: a line written before P4-a names no member; at the tenant it may be anyone's,
    /// so it is the member's too, said as not named. A line naming another member is not.
    #[test]
    fn an_old_line_without_its_member_is_open() {
        let old = format!(
            "command=\"sudo -n /usr/local/sbin/aib-cloud-host customer --tenant t-aaa --roles owner\",restrict ssh-ed25519 {C} old\n"
        );
        let text = [line("t-aaa", A, "m-02"), old, line("t-aaa", B, "m-01")].concat();
        let (_d, f, _) = set(&text);
        assert_eq!(
            named(member_keys(&f, "t-aaa", "m-01")),
            vec![(fp(C), false), (fp(B), true)],
            "reason: old_line_open"
        );
        let plain = format!("ssh-ed25519 {C} plain\n");
        let (_d, f, _) = set(&plain);
        assert_eq!(
            member_keys(&f, "t-aaa", "m-01"),
            Err("entry_line_without_tenant"),
            "reason: untenanted_named"
        );
    }

    /// A second writer waits, and is told when it waited too long.
    #[test]
    fn one_writer_at_a_time() {
        let (d, _, _) = set("");
        let held = EntryLock::take(&d.0, &|| {}).unwrap();
        assert_eq!(EntryLock::take(&d.0, &|| {}).err(), Some("entry_busy"));
        drop(held);
        // its word when it fails: `entry_lock` is the open or the lock call, `entry_busy` the
        // other writer (001c4 r9: one red on macOS)
        assert_eq!(EntryLock::take(&d.0, &|| {}).err(), None);
    }
}
