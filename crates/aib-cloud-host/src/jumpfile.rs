// SPDX-License-Identifier: Apache-2.0
//! The jump accounts' key files under a lock of their own (DESIGN-stop-computer-member r3 §2, §6).
//!
//! Every change of `/etc/ssh/authorized_keys/ez2j-<code>` used to need the host lock. Opening a
//! site holds that one for minutes, and one left by a killed operation is taken over by nobody:
//! a stolen computer's key would go on opening sites all that time. So the files have a small
//! lock, held for one read and one write:
//!
//! - who adds, removes or sweeps holds the host lock as before and takes this one around the
//!   write;
//! - who stops a computer or a key takes this one alone, and only takes lines out
//!   ([`take_out`]).
//!
//! A stop writes the stopped list first and takes the lines out second; a whole write
//! ([`write_whole`], [`put_back`]) looks at the list while it holds the lock. Whichever comes
//! first, the line is not there at the end.
//!
//! The order is: the host lock, this lock, the stopped list's. Nobody waits for an earlier one
//! while holding a later one. The system lets this lock go when its holder dies.
//! Linux host only; nothing here is for Windows.

use crate::opstore::Held;
use crate::sshkeywrite::{
    self, dir_safe, read_before, reads_back, swap_in, Before, KeyLines, Owner, WriteBad,
};
use crate::stoplist::{self, Stopped};
use std::fs::{File, OpenOptions, TryLockError};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::Path;

/// The lock's name, next to the stopped list ([`stoplist::DIR`]).
const LOCK: &str = "jump.lock";
/// How many waits a writer gives another one (a tenth of a second each on the host).
const TRIES: u32 = 100;

/// Why the lock was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockBad {
    /// Another writer kept it.
    Busy,
    /// Its file could not be opened.
    Unopened,
}

impl LockBad {
    pub fn word(self) -> &'static str {
        match self {
            LockBad::Busy => "jump_busy",
            LockBad::Unopened => "jump_lock",
        }
    }
}

/// The lock on every jump file, held until dropped.
pub struct JumpLock {
    _file: File,
}

impl JumpLock {
    /// `dir`: [`stoplist::DIR`]; `wait`: one short wait between two tries.
    pub fn take(dir: &Path, wait: &dyn Fn()) -> Result<JumpLock, LockBad> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(dir.join(LOCK))
            .map_err(|_| LockBad::Unopened)?;
        for _ in 0..TRIES {
            match file.try_lock() {
                Ok(()) => return Ok(JumpLock { _file: file }),
                Err(TryLockError::WouldBlock) => wait(),
                Err(TryLockError::Error(_)) => return Err(LockBad::Unopened),
            }
        }
        Err(LockBad::Busy)
    }
}

/// The fingerprints of the keys a line holds (`SHA256:…`, as `ssh-keygen -l` prints them): every
/// word that is a key's body, wherever the options end. A comment line holds none.
pub fn fingerprints(line: &str) -> Vec<String> {
    use base64::Engine as _;
    if line.trim_start().starts_with('#') {
        return Vec::new();
    }
    line.split_ascii_whitespace()
        .filter(|w| w.starts_with("AAAA"))
        .filter_map(|w| base64::engine::general_purpose::STANDARD.decode(w).ok())
        .map(|blob| crate::gate::fingerprint(&blob))
        .collect()
}

/// What [`take_out`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenOut {
    /// How many lines went.
    pub lines: usize,
    /// Which of the keys asked for they held, once each.
    pub keys: Vec<String>,
    /// The lines left, without the empty ones.
    pub left: Vec<String>,
}

/// Takes every line that holds one of `keys` out of the file and reads the rest back, byte for
/// byte as it was. No host lock. A file without such a line, or no file, is left alone.
///
/// It is never put back: a write that does not read back is `Stuck`, since the old file would
/// let the key in again.
pub fn take_out(
    _lock: &JumpLock,
    path: &Path,
    keys: &[String],
    owner: Owner,
    op: &str,
) -> Result<TakenOut, WriteBad> {
    take_out_bare(path, keys, owner, op)
}

/// [`take_out`] by one who could not open the lock's file ([`LockBad::Unopened`]): taking access
/// away is never held back, but another write at the same moment could bring the line back, so
/// the caller must not say it is done.
pub fn take_out_bare(
    path: &Path,
    keys: &[String],
    owner: Owner,
    op: &str,
) -> Result<TakenOut, WriteBad> {
    dir_safe(path, owner).map_err(WriteBad::Refused)?;
    let was = match read_before(path).map_err(WriteBad::Refused)? {
        Before::Absent => Vec::new(),
        Before::Was(b) => b,
    };
    let (mut kept, mut left, mut lines) = (Vec::with_capacity(was.len()), Vec::new(), 0);
    let mut gone: Vec<String> = Vec::new();
    for raw in was.split_inclusive(|b| *b == b'\n') {
        let line = String::from_utf8_lossy(raw);
        let mut held = fingerprints(&line);
        held.retain(|f| keys.contains(f));
        if !held.is_empty() {
            lines += 1;
            held.retain(|f| !gone.contains(f));
            gone.append(&mut held);
            continue;
        }
        kept.extend_from_slice(raw);
        let line = line.trim_end_matches(['\n', '\r']);
        if !line.is_empty() {
            left.push(line.to_owned());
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
    Ok(TakenOut {
        lines,
        keys: gone,
        left,
    })
}

/// The stopped list as it is now, read by the one who holds the lock.
pub type List<'a> = &'a dyn Fn() -> Result<Stopped, stoplist::Bad>;

fn holds_stopped(line: &str, tenant: &str, list: &Stopped) -> bool {
    fingerprints(line).iter().any(|f| list.ssh_key(tenant, f))
}

/// [`sshkeywrite::write_key_file`] for the jump file of a site of `tenant`: refused when a line
/// holds a key stopped there (`key_stopped`), or when the list cannot be read
/// (`stopped_list_unread`). The lock is held from that look to the read-back.
#[allow(clippy::too_many_arguments)]
pub fn write_whole(
    _lock: &JumpLock,
    held: &Held,
    path: &Path,
    text: &str,
    tenant: &str,
    list: List,
    owner: Owner,
    lines: &dyn KeyLines,
) -> Result<Before, WriteBad> {
    let list = list().map_err(|b| WriteBad::Refused(b.word()))?;
    if text.lines().any(|l| holds_stopped(l, tenant, &list)) {
        return Err(WriteBad::Refused("key_stopped"));
    }
    sshkeywrite::write_key_file(held, path, text, owner, lines)
}

/// Puts back what an add found, without the lines stopped since: a stop between the add's write
/// and this must not be undone by it. When the list cannot be read only the lines still in the
/// file go back, and the answer is `Err` unless that is all of them.
pub fn put_back(
    _lock: &JumpLock,
    held: &Held,
    path: &Path,
    before: &Before,
    tenant: &str,
    list: List,
    owner: Owner,
) -> Result<(), ()> {
    let Before::Was(old) = before else {
        return sshkeywrite::put_back(held, path, before, owner);
    };
    let list = list().ok();
    let now = match read_before(path) {
        Ok(Before::Was(b)) => b,
        _ => Vec::new(),
    };
    let there: Vec<&[u8]> = now.split_inclusive(|b| *b == b'\n').collect();
    let back: Vec<u8> = old
        .split_inclusive(|b| *b == b'\n')
        .filter(|raw| match &list {
            Some(l) => !holds_stopped(&String::from_utf8_lossy(raw), tenant, l),
            None => there.contains(raw),
        })
        .flatten()
        .copied()
        .collect();
    let whole = list.is_some() || back == *old;
    sshkeywrite::put_back(held, path, &Before::Was(back), owner)?;
    if whole {
        Ok(())
    } else {
        Err(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::opstore::{with_held, LockPaths};
    use crate::stoplist::tests::{empty, place, Scratch};
    use crate::stoplist::Kind;
    use std::cell::Cell;
    use std::fs;
    use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
    use std::path::PathBuf;

    const OP: &str = "20261210T010000Z-5a5b5c5f";
    const A: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
    const B: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgIC";

    struct AllRead;
    impl KeyLines for AllRead {
        fn reads(&self, _: &str) -> bool {
            true
        }
    }

    fn fp(body: &str) -> String {
        let f = fingerprints(&format!("ssh-ed25519 {body}"));
        assert_eq!(f.len(), 1);
        f[0].clone()
    }

    fn line(body: &str) -> String {
        format!("restrict,command=\"/usr/sbin/nologin\" ssh-ed25519 {body}\n")
    }

    /// The stopped list's folder, the keys' folder and one jump file holding `text`.
    fn set(name: &str, text: &str) -> (Scratch, PathBuf, Owner) {
        let d = Scratch::new(name);
        fs::set_permissions(&d.0, fs::Permissions::from_mode(0o755)).unwrap();
        empty(&d.0);
        let keys = d.0.join("keys");
        fs::create_dir(&keys).unwrap();
        fs::set_permissions(&keys, fs::Permissions::from_mode(0o755)).unwrap();
        let f = keys.join("ez2j-site3");
        fs::write(&f, text).unwrap();
        let m = fs::metadata(&f).unwrap();
        let o = Owner {
            uid: m.uid(),
            gid: m.gid(),
        };
        (d, f, o)
    }

    fn lock(d: &Scratch) -> JumpLock {
        JumpLock::take(&d.0, &crate::stoplist::tests::short_wait)
            .unwrap_or_else(|e| panic!("reason: lock_not_taken {e:?}"))
    }

    fn locked<T>(d: &Path, f: impl FnOnce(&Held) -> T) -> T {
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        fs::write(&p.boot_id, "0b0b0b0b-0000-4000-8000-000000000003\n").unwrap();
        let pd = p.proc_root.join("4323");
        fs::create_dir_all(&pd).unwrap();
        let stat = format!("4323 (aib-cloud-host) S{} 77 0 0\n", " 0".repeat(18));
        fs::write(pd.join("stat"), stat).unwrap();
        let mut out = None;
        with_held(&p, OP, 4323, |h| {
            out = Some(f(h));
            Ok(())
        })
        .unwrap();
        out.unwrap()
    }

    fn stop(d: &Scratch, tenant: &str, body: &str) {
        let what = [(Kind::SshKey, format!("{tenant}/{}", fp(body)))];
        stoplist::add(&place(&d.0), 7, &what, "test").unwrap();
    }

    /// The fingerprint is ssh-keygen's, found behind options with spaces in them; a comment has
    /// none.
    #[test]
    fn a_line_s_key_is_found_wherever_its_options_end() {
        use sha2::Digest as _;
        let mut blob = b"\0\0\0\x0bssh-ed25519\0\0\0\x20".to_vec();
        blob.extend([1u8; 32]);
        use base64::Engine as _;
        let want = format!(
            "SHA256:{}",
            base64::engine::general_purpose::STANDARD_NO_PAD.encode(sha2::Sha256::digest(&blob))
        );
        for l in [
            format!("ssh-ed25519 {A}"),
            format!("command=\"a b  c\",restrict ssh-ed25519 {A} who@where"),
            format!("restrict\tssh-ed25519\t{A}"),
        ] {
            assert_eq!(
                fingerprints(&l),
                std::slice::from_ref(&want),
                "reason: key_not_found {l}"
            );
        }
        assert!(fingerprints(&format!("# ssh-ed25519 {A}")).is_empty());
        assert!(fingerprints("AAAAnot*base64").is_empty());
    }

    /// Only the key's own lines go; what this program did not write stays byte for byte, the
    /// empty line and a last line without its end too.
    #[test]
    fn taking_a_key_out_leaves_every_other_byte() {
        let odd = format!("# by hand\n\n  {}ssh-rsa odd", line(B));
        let (d, f, o) = set("take", &format!("{}{odd}", line(A)));
        let got = take_out(&lock(&d), &f, &[fp(A)], o, OP).unwrap();
        assert_eq!(got.lines, 1);
        assert_eq!(got.left.len(), 3, "reason: lines_left {:?}", got.left);
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            odd,
            "reason: other_line_changed"
        );
        let ino = fs::metadata(&f).unwrap().ino();
        assert_eq!(take_out(&lock(&d), &f, &[fp(A)], o, OP).unwrap().lines, 0);
        assert_eq!(
            fs::metadata(&f).unwrap().ino(),
            ino,
            "reason: rewritten_for_nothing"
        );
        fs::remove_file(&f).unwrap();
        assert_eq!(take_out(&lock(&d), &f, &[fp(A)], o, OP).unwrap().lines, 0);
        assert!(!f.exists(), "reason: file_made");
    }

    /// A link in the file's place is not followed, and the one it names stays as it is.
    #[test]
    fn a_link_is_not_taken_out_of() {
        let (d, f, o) = set("link", "");
        let other = d.0.join("other");
        fs::write(&other, line(A)).unwrap();
        fs::remove_file(&f).unwrap();
        std::os::unix::fs::symlink(&other, &f).unwrap();
        assert_eq!(
            take_out(&lock(&d), &f, &[fp(A)], o, OP).unwrap_err(),
            WriteBad::Refused("key_file_is_link")
        );
        assert_eq!(fs::read_to_string(&other).unwrap(), line(A));
    }

    /// One holder at a time; a holder that is gone holds nothing.
    #[test]
    fn the_lock_is_one_holder_s_and_goes_with_it() {
        let (d, _, _) = set("lock", "");
        let first = lock(&d);
        let waits = Cell::new(0);
        let got = JumpLock::take(&d.0, &|| waits.set(waits.get() + 1));
        assert_eq!(got.err(), Some(LockBad::Busy), "reason: two_holders");
        assert_eq!(waits.get(), TRIES);
        drop(first);
        drop(lock(&d));
        assert_eq!(
            JumpLock::take(&d.0.join("none"), &|| {}).err(),
            Some(LockBad::Unopened)
        );
    }

    /// A whole write never brings a stopped key in, at its own tenant only; with a list that
    /// cannot be read nothing is written.
    #[test]
    fn a_whole_write_refuses_a_key_stopped_at_that_tenant() {
        let (d, f, o) = set("whole", &line(B));
        let both = format!("{}{}", line(A), line(B));
        let write = |tenant: &str| {
            let at = place(&d.0);
            locked(&d.0, |h| {
                let list = || stoplist::read(&at);
                write_whole(&lock(&d), h, &f, &both, tenant, &list, o, &AllRead)
            })
        };
        stop(&d, "t-aaa", A);
        assert_eq!(
            write("t-aaa"),
            Err(WriteBad::Refused("key_stopped")),
            "reason: stopped_key_written"
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), line(B));
        assert_eq!(
            write("t-bbb"),
            Ok(Before::Was(line(B).into_bytes())),
            "reason: other_tenant_shut_out"
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), both);
        fs::write(&f, line(B)).unwrap();
        fs::write(d.0.join(stoplist::LIST), "").unwrap();
        assert_eq!(
            write("t-bbb"),
            Err(WriteBad::Refused("stopped_list_unread")),
            "reason: written_without_the_list"
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), line(B));
    }

    /// An add that fails puts the file back without a key stopped meanwhile. Without the list:
    /// only what is still there, and never said to be done.
    #[test]
    fn putting_back_never_brings_a_stopped_key_back() {
        let both = format!("{}{}", line(A), line(B));
        let (d, f, o) = set("back", &both);
        let before = read_before(&f).unwrap();
        let back = || {
            let at = place(&d.0);
            locked(&d.0, |h| {
                let list = || stoplist::read(&at);
                put_back(&lock(&d), h, &f, &before, "t-aaa", &list, o)
            })
        };
        fs::write(&f, line(B)).unwrap();
        assert_eq!(back(), Ok(()));
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            both,
            "reason: not_put_back"
        );
        stop(&d, "t-aaa", A);
        take_out(&lock(&d), &f, &[fp(A)], o, OP).unwrap();
        assert_eq!(back(), Ok(()));
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            line(B),
            "reason: stopped_key_back"
        );
        fs::write(d.0.join(stoplist::LIST), "").unwrap();
        assert_eq!(back(), Err(()), "reason: said_done_without_the_list");
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            line(B),
            "reason: key_back_without_the_list"
        );
    }
}
