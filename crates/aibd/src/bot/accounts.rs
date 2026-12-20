//! Reading a bot's keys (shared bot core plan §7): an API key or a token is read for one call
//! and zeroed when dropped. It never goes into the repository, a log, a letter or the page;
//! the page only ever learns whether one is there ([`KeyStore::has`]).
//!
//! - macOS: the login keychain, read by aibd itself (an item per [`Slot`]).
//! - Windows and Linux: a key file only its owner can read ([`FileStore`]); a file others can
//!   read is refused ([`KeyError::TooOpen`]), not used.
//!
//! Skeleton (batch 2 opens it; batch 4 adds the keychain store, writing a key from the page and
//! the plugin page's cards): the types and signatures the transports read keys through.

use std::path::{Path, PathBuf};

/// The longest key read (API keys and GitHub tokens are far shorter).
pub const KEY_MAX: usize = 512;

/// One key, for one call. It cannot be printed and is zeroed when dropped.
pub struct Key(Vec<u8>);

impl Key {
    /// 1 to [`KEY_MAX`] bytes of `A-Z a-z 0-9 _ - .`: what API keys and tokens are made of. A
    /// value with a quote, a space, a line break or anything else that could end a header or
    /// add a line to curl's config is no key.
    pub fn new(bytes: Vec<u8>) -> Option<Self> {
        let k = Self(bytes);
        let ok = (1..=KEY_MAX).contains(&k.0.len())
            && k.0
                .iter()
                .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
        ok.then_some(k)
    }

    /// The bytes, for the wire only.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(…)")
    }
}

/// Which key: a bot (its row's id) and what the key is for (`api_key`, `github_token`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub bot: &'static str,
    pub what: &'static str,
}

impl Slot {
    /// The keychain item's service.
    pub const SERVICE: &'static str = "app.Ez2.AIB.bot";

    /// The keychain item's account, and the key file's stem: `<bot>.<what>`.
    pub fn name(&self) -> String {
        format!("{}.{}", self.bot, self.what)
    }
}

/// Why a key was not read. None of these carries the key or any part of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// Nothing there.
    Missing,
    /// A key file that someone other than its owner can read (or a link, or too long).
    TooOpen(PathBuf),
    /// There, but not a key (wrong letters) or not readable.
    Unreadable,
}

impl KeyError {
    /// The word the page reads.
    pub fn word(&self) -> &'static str {
        match self {
            KeyError::Missing => "no_key",
            KeyError::TooOpen(_) => "key_file_too_open",
            KeyError::Unreadable => "key_unreadable",
        }
    }
}

/// Where keys are kept. `has` reads no value and raises no window.
pub trait KeyStore: Send + Sync {
    fn has(&self, slot: &Slot) -> bool;
    fn read(&self, slot: &Slot) -> Result<Key, KeyError>;
}

/// Key files in one folder: `<dir>/<bot>.<what>.key`, one key per file, a trailing line break
/// allowed.
pub struct FileStore {
    pub dir: PathBuf,
}

impl FileStore {
    /// The file for a slot.
    pub fn path(&self, slot: &Slot) -> PathBuf {
        self.dir.join(format!("{}.key", slot.name()))
    }
}

impl KeyStore for FileStore {
    fn has(&self, slot: &Slot) -> bool {
        std::fs::symlink_metadata(self.path(slot)).is_ok_and(|m| m.file_type().is_file())
    }

    fn read(&self, slot: &Slot) -> Result<Key, KeyError> {
        read_key_file(&self.path(slot))
    }
}

/// One key file: a plain file (no link) of at most [`KEY_MAX`] bytes plus a line break, and on
/// Unix readable by its owner only.
pub fn read_key_file(path: &Path) -> Result<Key, KeyError> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(KeyError::Missing),
        Err(_) => return Err(KeyError::Unreadable),
    };
    if !meta.file_type().is_file() || meta.len() > KEY_MAX as u64 + 2 {
        return Err(KeyError::TooOpen(path.to_owned()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(KeyError::TooOpen(path.to_owned()));
        }
    }
    let mut bytes = std::fs::read(path).map_err(|_| KeyError::Unreadable)?;
    while bytes.last().is_some_and(|b| matches!(b, b'\n' | b'\r')) {
        bytes.pop();
    }
    Key::new(bytes).ok_or(KeyError::Unreadable)
}

/// The folder for key files under aibd's data folder.
pub fn key_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("bot-keys")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_only_safe_letters_and_never_printed() {
        assert!(Key::new(b"xai-AbC_1.2".to_vec()).is_some());
        assert!(Key::new(Vec::new()).is_none());
        assert!(Key::new(b"a b".to_vec()).is_none() && Key::new(b"a\"b".to_vec()).is_none());
        assert!(Key::new(b"a\nb".to_vec()).is_none());
        assert_eq!(
            format!("{:?}", Key::new(b"secret".to_vec()).unwrap()),
            "Key(…)"
        );
    }

    #[test]
    fn a_key_file_is_read_only_when_private() {
        let d = tempfile::tempdir().unwrap();
        let s = FileStore {
            dir: d.path().to_owned(),
        };
        let slot = Slot {
            bot: "grokapi",
            what: "api_key",
        };
        assert!(!s.has(&slot));
        assert_eq!(s.read(&slot).unwrap_err(), KeyError::Missing);
        let p = s.path(&slot);
        std::fs::write(&p, b"xai-123\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(s.read(&slot).unwrap_err().word(), "key_file_too_open");
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(s.read(&slot).unwrap().expose(), b"xai-123");
    }
}
