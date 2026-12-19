//! The key that tells one command run again from another (2.1.5 做法 r3 §1): a record holds the
//! command masked, and two masked alike may be two. Beside it goes a digest of the command as it
//! was typed, made with a key of this machine's own (a digest alone would let a short password be
//! guessed back). The key is in no record, and no seat may read it
//! ([`crate::seats::WORK_DENY_NAMES`]).

use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::OnceLock;

/// The key's file in aibd's data folder: 32 bytes, this user's only.
pub const FILE: &str = "runs-key";
const LEN: usize = 32;

/// A key, and the code a record names it by.
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    bytes: [u8; LEN],
    code: String,
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Key({})", self.code)
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

impl Key {
    pub fn new(bytes: [u8; LEN]) -> Key {
        let code = hex(&Sha256::digest(bytes)[..4]);
        Key { bytes, code }
    }

    /// The same for the same command `what` run in the same folder (codex says which; claude
    /// does not, so one run again elsewhere is taken as the same: a known gap).
    pub fn of(&self, folder: Option<&str>, what: &str) -> String {
        let mut h = Sha256::new();
        h.update(self.bytes);
        for part in [folder.unwrap_or(""), what] {
            h.update((part.len() as u64).to_le_bytes());
            h.update(part);
        }
        format!("{}:{}", self.code, hex(&h.finalize()[..8]))
    }

    /// Was `same` made with this key?
    pub fn made(&self, same: &str) -> bool {
        let code = same.split_once(':').map(|(code, _)| code);
        code == Some(self.code.as_str())
    }
}

static KEY: OnceLock<Option<Key>> = OnceLock::new();

/// The key as read at aibd's start; none: no command can be told from another.
pub fn key() -> Option<&'static Key> {
    KEY.get().and_then(Option::as_ref)
}

/// aibd looked for the key at its start and has none: every run is one that cannot be told, and
/// running it again changes nothing.
pub fn missing() -> bool {
    KEY.get().is_some_and(Option::is_none)
}

/// Read the key in `data`, made the first time (once, at aibd start).
pub fn load(data: &Path) {
    let got = read_or_make(&data.join(FILE));
    if let Err(e) = &got {
        tracing::warn!(error = %e, "{FILE} not read: no test run can be told");
    }
    let _ = KEY.set(got.ok());
}

/// `b` in the file `p`, on the disk: a name given to what is not may be left on an empty file
/// when the power goes, and that is no key for good (afb95 on 26759c2bf L3).
fn keep(p: &Path, b: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut f = std::fs::OpenOptions::new().write(true).open(p)?;
    f.write_all(b)?;
    f.sync_all()
}

/// The key in `p`. One that is there and is not a key is left as it is (afb95 r3 L5: never
/// another in its place unsaid). Made whole beside it and then given its name, which only the
/// first of two can do.
fn read_or_make(p: &Path) -> std::io::Result<Key> {
    if !p.try_exists()? {
        let mut b = [0u8; LEN];
        getrandom::fill(&mut b).map_err(std::io::Error::other)?;
        let name = format!("{FILE}.{}", hex(&Sha256::digest(b)[..8]));
        let new = p.with_file_name(name);
        let made = crate::platform::new_private_file(&new)
            .and_then(|()| keep(&new, &b))
            .and_then(|()| std::fs::hard_link(&new, p));
        let _ = std::fs::remove_file(&new);
        match made {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    let b: [u8; LEN] = std::fs::read(p)?
        .try_into()
        .map_err(|_| std::io::Error::other("not a key"))?;
    Ok(Key::new(b))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    #[test]
    fn a_key_is_made_once_and_never_put_over_another() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        let all: Vec<Key> = std::thread::scope(|s| {
            let one = || s.spawn(|| read_or_make(&p).unwrap());
            let all: Vec<_> = (0..8).map(|_| one()).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        assert!(all.iter().all(|k| *k == all[0]), "reason: two_keys");
        let left = std::fs::read_dir(d.path()).unwrap().count();
        assert_eq!(left, 1, "reason: a_key_left_beside");
        std::fs::write(&p, "short").unwrap();
        assert!(read_or_make(&p).is_err(), "reason: broken_key_taken");
        assert_eq!(std::fs::read(&p).unwrap(), b"short", "reason: key_put_over");
    }

    #[test]
    fn the_same_command_is_the_same_with_one_key_in_one_folder() {
        let (a, b) = (Key::new([1; LEN]), Key::new([2; LEN]));
        let long = "cargo test -p aibd a_name_longer_than_the_mask_lets_through";
        let one = a.of(None, &format!("{long}_one"));
        assert_eq!(one, a.of(None, &format!("{long}_one")));
        assert_ne!(one, a.of(None, &format!("{long}_two")), "reason: as_one");
        assert_ne!(a.of(Some("/a"), long), a.of(Some("/b"), long));
        assert_ne!(a.of(Some("ab"), "c"), a.of(Some("a"), "bc"));
        // only what follows the key's own code: the code before it differs with any two keys, so
        // the whole string would differ with the key left out of the digest too
        let digest = |k: &Key| {
            let same = k.of(None, long);
            let (_, digest) = same.split_once(':').expect("reason: no_code_before_it");
            assert!(!digest.is_empty(), "reason: no_digest");
            digest.to_string()
        };
        assert_ne!(digest(&a), digest(&b), "reason: no_key_in_it");
        assert!(a.made(&one) && !b.made(&one), "reason: whose_key");
        assert!(!one.contains("cargo"), "reason: command_kept");
        assert!(!format!("{a:?}").contains("1, 1"), "reason: key_printed");
    }
}
