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
    /// Keeps `key` in `slot`, replacing one already there (batch 4: the page's key card, after
    /// the owner's fingerprint). A store that cannot keep keys says `key_store`.
    fn write(&self, _slot: &Slot, _key: &Key) -> Result<(), &'static str> {
        Err("key_store")
    }
    /// Removes the key in `slot`; none there is fine.
    fn forget(&self, _slot: &Slot) -> Result<(), &'static str> {
        Err("key_store")
    }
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

    fn write(&self, slot: &Slot, key: &Key) -> Result<(), &'static str> {
        write_key_file(&self.path(slot), key)
    }

    fn forget(&self, slot: &Slot) -> Result<(), &'static str> {
        match std::fs::remove_file(self.path(slot)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("key_store"),
        }
    }
}

/// Writes `key` to `path` through a file beside it that is made owner-only (0600 on Unix)
/// before any byte is in it, then renamed over: a reader sees the old key or the new one,
/// never half of one, and never a moment when others could read it. The folder is made
/// owner-only too (0700), and one that is a link is refused.
pub fn write_key_file(path: &Path, key: &Key) -> Result<(), &'static str> {
    use std::io::Write as _;
    let dir = path.parent().ok_or("key_store")?;
    private_dir(dir)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("key_store")?;
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        o.mode(0o600);
    }
    let r = (|| {
        let mut f = o.open(&tmp).map_err(|_| "key_store")?;
        f.write_all(key.expose()).map_err(|_| "key_store")?;
        f.write_all(b"\n").map_err(|_| "key_store")?;
        f.sync_all().map_err(|_| "key_store")?;
        drop(f);
        std::fs::rename(&tmp, path).map_err(|_| "key_store")
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// The key folder, made when missing with only its owner able to enter it.
fn private_dir(dir: &Path) -> Result<(), &'static str> {
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.file_type().is_dir() => Ok(()),
        Ok(_) => Err("key_store"),
        Err(_) => {
            let mut b = std::fs::DirBuilder::new();
            b.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                b.mode(0o700);
            }
            b.create(dir).map_err(|_| "key_store")
        }
    }
}

/// The login keychain (macOS), read and written by aibd itself through
/// `aib_sys::presence_macos`, the way [`crate::pr_api::Keychain`] keeps GitHub tokens: the
/// item's access list names aibd, and the key is never an argument of a command or a line of a
/// program's standard input (`/usr/bin/security` would be the program the item trusts then).
#[cfg(target_os = "macos")]
pub struct Keychain;

#[cfg(target_os = "macos")]
impl KeyStore for Keychain {
    fn has(&self, slot: &Slot) -> bool {
        aib_sys::presence_macos::password_there(Slot::SERVICE, &slot.name()) == Ok(true)
    }
    fn read(&self, slot: &Slot) -> Result<Key, KeyError> {
        match aib_sys::presence_macos::password(Slot::SERVICE, &slot.name()) {
            Ok(Some(v)) => Key::new(v).ok_or(KeyError::Unreadable),
            Ok(None) => Err(KeyError::Missing),
            Err(_) => Err(KeyError::Unreadable),
        }
    }
    fn write(&self, slot: &Slot, key: &Key) -> Result<(), &'static str> {
        aib_sys::presence_macos::password_store(Slot::SERVICE, &slot.name(), key.expose())
            .map_err(|_| "key_store")
    }
    fn forget(&self, slot: &Slot) -> Result<(), &'static str> {
        aib_sys::presence_macos::password_delete(Slot::SERVICE, &slot.name())
            .map_err(|_| "key_store")
    }
}

/// Where keys are kept on this system: the login keychain on macOS, key files under
/// [`key_dir`] on Windows and Linux.
pub fn store(data_dir: &Path) -> Box<dyn KeyStore> {
    #[cfg(target_os = "macos")]
    {
        let _ = data_dir;
        Box::new(Keychain)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Box::new(FileStore {
            dir: key_dir(data_dir),
        })
    }
}

/// Where keys are kept on this system, as the page says it.
pub fn store_word() -> &'static str {
    if cfg!(target_os = "macos") {
        "keychain"
    } else {
        "key_file"
    }
}

/// What a bot's API key is kept as: the slot of a bot whose letters go by an API. None for a
/// bot that takes no key here (the mailbox uses the GitHub token card) or an unknown id.
pub fn api_slot(bot: &str) -> Option<Slot> {
    let c = crate::bot::of(bot)?;
    (c.via == crate::bot::Via::Api).then_some(Slot {
        bot: c.id,
        what: "api_key",
    })
}

/// The slot's state as the page reads it: `key_set`, or why not ([`KeyError::word`]). A key
/// file is read for its checks (its permissions and letters), and the key is dropped at once.
pub fn key_word(store: &dyn KeyStore, slot: &Slot) -> &'static str {
    if !store.has(slot) {
        return KeyError::Missing.word();
    }
    match store.read(slot) {
        Ok(_) => "key_set",
        Err(e) => e.word(),
    }
}

/// The GitHub side of the mailbox, as the plugin page's shared area reads it (no value read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubState {
    /// `owner/name` of the mailbox repository and its pull request, when the settings read.
    pub mailbox: Option<(String, u64)>,
    /// The settings are there but do not read.
    pub unreadable: bool,
    /// A token is where the settings say.
    pub token: bool,
    /// The settings name at least one login whose replies count (Andy 12-22).
    pub authors: bool,
    /// The mailbox's last pass stopped on this ([`crate::duet_mailbox::last_stop`]).
    pub stop: Option<String>,
}

/// Whether there is a GitHub token for the mailbox settings `s`: its `token_file` when it names
/// one (read for its checks only), else the repository's keychain item (macOS).
pub fn github_token_there(s: &crate::duet_mailbox::Settings) -> bool {
    match &s.token_file {
        Some(f) => crate::duet_mailbox::token_from_file(f).is_some(),
        None => {
            #[cfg(target_os = "macos")]
            {
                use crate::pr_api::Secrets as _;
                crate::pr_api::item_of(&s.repo).is_some_and(|(service, account)| {
                    crate::pr_api::Keychain.has(&service, &account)
                })
            }
            #[cfg(not(target_os = "macos"))]
            {
                false
            }
        }
    }
}

/// [`GithubState`] from the mailbox settings in `data_dir`.
pub fn github_state(data_dir: &Path) -> GithubState {
    match crate::duet_mailbox::Settings::load(data_dir) {
        Ok(Some(s)) => GithubState {
            token: github_token_there(&s),
            mailbox: Some((s.repo.clone(), s.pr)),
            unreadable: false,
            authors: !s.authors.is_empty(),
            stop: crate::duet_mailbox::last_stop(data_dir),
        },
        Ok(None) => GithubState {
            mailbox: None,
            unreadable: false,
            token: false,
            authors: false,
            stop: None,
        },
        Err(_) => GithubState {
            mailbox: None,
            unreadable: true,
            token: false,
            authors: false,
            stop: None,
        },
    }
}

/// The GitHub token for the mailbox settings `s`, for one check.
pub fn github_token(s: &crate::duet_mailbox::Settings) -> Option<crate::pr_api::Token> {
    match &s.token_file {
        Some(f) => crate::duet_mailbox::token_from_file(f),
        None => {
            #[cfg(target_os = "macos")]
            {
                use crate::pr_api::Secrets as _;
                let (service, account) = crate::pr_api::item_of(&s.repo)?;
                crate::pr_api::Keychain.get(&service, &account)
            }
            #[cfg(not(target_os = "macos"))]
            {
                None
            }
        }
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
    #[test]
    fn a_key_is_written_owner_only_and_replaced_whole() {
        let d = tempfile::tempdir().unwrap();
        let s = FileStore {
            dir: key_dir(d.path()),
        };
        let slot = api_slot("grokapi").unwrap();
        assert_eq!(slot.name(), "grokapi.api_key");
        assert_eq!(key_word(&s, &slot), "no_key");
        s.write(&slot, &Key::new(b"xai-first0000".to_vec()).unwrap())
            .unwrap();
        assert_eq!(key_word(&s, &slot), "key_set");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let m = std::fs::metadata(s.path(&slot)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
            let m = std::fs::metadata(&s.dir).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o700);
        }
        s.write(&slot, &Key::new(b"xai-second000".to_vec()).unwrap())
            .unwrap();
        assert_eq!(s.read(&slot).unwrap().expose(), b"xai-second000");
        // nothing but the key file is left in the folder
        assert_eq!(std::fs::read_dir(&s.dir).unwrap().count(), 1);
        s.forget(&slot).unwrap();
        s.forget(&slot).unwrap();
        assert_eq!(key_word(&s, &slot), "no_key");
    }

    #[test]
    fn only_api_bots_have_a_key_slot() {
        assert!(api_slot("grokapi").is_some());
        assert!(api_slot(crate::bot::DUET).is_none());
        assert!(api_slot("codexbot").is_none());
        assert!(api_slot("../x").is_none() && api_slot("").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_neither_read_nor_written_through() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, d.path().join("bot-keys")).unwrap();
        let s = FileStore {
            dir: key_dir(d.path()),
        };
        let slot = api_slot("grokapi").unwrap();
        assert!(s
            .write(&slot, &Key::new(b"xai-k".to_vec()).unwrap())
            .is_err());
        assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0);
    }

    #[test]
    fn no_mailbox_settings_is_not_set() {
        let d = tempfile::tempdir().unwrap();
        let g = github_state(d.path());
        assert_eq!(g.mailbox, None);
        assert!(!g.token && !g.unreadable);
        std::fs::write(d.path().join(crate::duet_mailbox::SETTINGS_FILE), b"{").unwrap();
        assert!(github_state(d.path()).unreadable);
    }
}
