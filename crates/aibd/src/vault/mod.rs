//! 金鑰櫃 (Andy 12-22): the person's API keys, each with the most it may cost in a month, for aibd
//! itself to use. A key is not in the index, nor in anything this module gives out.
//!
//! This is the first part: the index's shape and rules, the money ([`money`]) and whether the
//! provider holds a key to its cap too ([`limit`]). Nothing calls
//! it yet, and no key is kept anywhere by it.
//!
//! - An index that is not whole (another version, an unknown field, a row that breaks a rule, a
//!   file others may read or a link) opens no key: it is never taken as empty and never written
//!   over.
//! - A key used without asking ([`Class::Auto`]) has a cap; the rule is checked when the index is
//!   read too, so a cap taken out of the file does not make a key free.
//! - Where a key may be sent is written here ([`Provider`]), never read from the index.

use serde::{Deserialize, Serialize};
use std::path::Path;

pub mod limit;
pub mod money;

/// The index is this shape.
const INDEX_V: u32 = 1;
/// The largest index read.
const INDEX_MAX: u64 = 256 * 1024;
/// The most characters of a key's name.
pub const LABEL_MAX: usize = 40;

/// Why the vault gives nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultError {
    /// The index is there and is not whole, or not only the person's.
    IndexUnread,
    /// A key used without asking has no cap.
    NoCap,
    /// Something else a row may not be.
    Row,
    /// It could not be written.
    Store,
}

impl VaultError {
    pub fn code(self) -> &'static str {
        match self {
            VaultError::IndexUnread => "vault_index_unread",
            VaultError::NoCap => "vault_no_cap",
            VaultError::Row => "vault_fields",
            VaultError::Store => "vault_store",
        }
    }
}

/// `vk_` and 16 lower-case hex, made by aibd.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct KeyId(String);

impl KeyId {
    pub fn parse(s: &str) -> Option<KeyId> {
        let hex = s.strip_prefix("vk_")?;
        (hex.len() == 16
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then(|| KeyId(s.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for KeyId {
    type Error = &'static str;
    fn try_from(s: String) -> Result<KeyId, &'static str> {
        KeyId::parse(&s).ok_or("not a key id")
    }
}

impl From<KeyId> for String {
    fn from(k: KeyId) -> String {
        k.0
    }
}

/// How a key may be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    /// By aibd without asking, up to its cap.
    Auto,
    /// Only with the person's fingerprint, each time.
    AskEach,
}

/// Whose key it is. A key goes to its host and nowhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    OpenRouter,
}

impl Provider {
    pub fn base(self) -> &'static str {
        match self {
            Provider::OpenRouter => "https://openrouter.ai/api/v1",
        }
    }
}

/// One key as the index has it: never the key, only its last four.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: KeyId,
    pub provider: Provider,
    pub label: String,
    pub last4: String,
    pub class: Class,
    /// Millionths of a US dollar in a month.
    pub cap_micro_usd: Option<u64>,
    pub added_at: u64,
    pub last_used_at: Option<u64>,
    /// Which store has the key.
    pub backend: String,
}

impl Entry {
    /// Whether the row keeps the rules.
    pub fn check(&self) -> Result<(), VaultError> {
        let n = self.label.chars().count();
        if n == 0 || n > LABEL_MAX || self.label.chars().any(char::is_control) {
            return Err(VaultError::Row);
        }
        if self.last4.len() != 4 || !self.last4.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(VaultError::Row);
        }
        if !matches!(self.backend.as_str(), "keychain" | "credman" | "file") {
            return Err(VaultError::Row);
        }
        match (self.class, self.cap_micro_usd) {
            (Class::Auto, None | Some(0)) => Err(VaultError::NoCap),
            _ => Ok(()),
        }
    }
}

/// `<data>/vault/index.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Index {
    pub v: u32,
    /// This data folder's own: a preview's keys and the owner's never share a name in the
    /// system's store.
    pub vault_id: String,
    pub keys: Vec<Entry>,
}

impl Index {
    pub fn new(vault_id: String) -> Index {
        Index {
            v: INDEX_V,
            vault_id,
            keys: Vec::new(),
        }
    }

    /// Every rule of the index and its rows.
    pub fn check(&self) -> Result<(), VaultError> {
        let id = self.vault_id.as_bytes();
        let hex = |b: &u8| b.is_ascii_digit() || (b'a'..=b'f').contains(b);
        if self.v != INDEX_V || id.len() != 16 || !id.iter().all(hex) {
            return Err(VaultError::IndexUnread);
        }
        let mut seen = std::collections::BTreeSet::new();
        for k in &self.keys {
            k.check()?;
            if !seen.insert(&k.id) {
                return Err(VaultError::Row);
            }
        }
        Ok(())
    }

    /// The index at `p`; `Ok(None)`: there is none yet.
    pub fn read(p: &Path) -> Result<Option<Index>, VaultError> {
        let Some(bytes) = read_own(p, INDEX_MAX).map_err(|()| VaultError::IndexUnread)? else {
            return Ok(None);
        };
        let i: Index = serde_json::from_slice(&bytes).map_err(|_| VaultError::IndexUnread)?;
        i.check().map_err(|_| VaultError::IndexUnread)?;
        Ok(Some(i))
    }

    /// Write it at `p`, where there is none yet or one that is whole. Reading, changing and
    /// writing it is one step for the caller to keep others out of.
    pub fn write(&self, p: &Path) -> Result<(), VaultError> {
        self.check()?;
        Index::read(p)?;
        let bytes = serde_json::to_vec(self).map_err(|_| VaultError::Store)?;
        crate::platform::write_private_file(p, &bytes).map_err(|_| VaultError::Store)
    }
}

/// A file that is only the person's, opened without following a link and looked at once open:
/// at most `max` bytes. `Ok(None)`: it is not there. `Err`: it is, and is not to be trusted.
fn read_own(p: &Path, max: u64) -> Result<Option<Vec<u8>>, ()> {
    use std::io::Read;
    let f = match crate::send_back::open_nofollow(p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    let m = f.metadata().map_err(|_| ())?;
    if !crate::sealed_key::opened_private(&m, p) {
        return Err(());
    }
    let mut b = Vec::new();
    f.take(max + 1).read_to_end(&mut b).map_err(|_| ())?;
    if b.len() as u64 > max {
        return Err(());
    }
    Ok(Some(b))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn entry(id: char, cap: Option<u64>) -> Entry {
        Entry {
            id: KeyId::parse(&format!("vk_{}", id.to_string().repeat(16))).unwrap(),
            provider: Provider::OpenRouter,
            label: "主要".into(),
            last4: "a1b2".into(),
            class: Class::Auto,
            cap_micro_usd: cap,
            added_at: 1,
            last_used_at: None,
            backend: "file".into(),
        }
    }

    fn index(keys: Vec<Entry>) -> Index {
        Index {
            keys,
            ..Index::new("0123456789abcdef".into())
        }
    }

    #[test]
    fn a_key_with_a_cap_is_kept_and_read_back() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("index.json");
        assert_eq!(Index::read(&p), Ok(None), "reason: none_yet");
        let i = index(vec![entry('a', Some(10_000_000)), entry('b', Some(1))]);
        i.write(&p).unwrap();
        assert_eq!(Index::read(&p), Ok(Some(i)), "reason: not_read_back");
    }

    #[test]
    fn a_key_with_no_cap_is_neither_kept_nor_read() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("index.json");
        for cap in [None, Some(0)] {
            assert_eq!(
                index(vec![entry('a', cap)]).write(&p),
                Err(VaultError::NoCap),
                "reason: kept_without_cap"
            );
        }
        assert!(!p.exists(), "reason: written");
        // the cap taken out of the file afterwards
        index(vec![entry('a', Some(5))]).write(&p).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        for to in ["null", "0"] {
            let t = t.replace("\"cap_micro_usd\":5", &format!("\"cap_micro_usd\":{to}"));
            crate::platform::write_private_file(&p, t.as_bytes()).unwrap();
            assert_eq!(
                Index::read(&p),
                Err(VaultError::IndexUnread),
                "reason: used_without_cap"
            );
        }
        // one the person is asked for each time needs none
        let mut e = entry('a', None);
        e.class = Class::AskEach;
        assert_eq!(e.check(), Ok(()));
    }

    #[test]
    fn an_index_that_is_not_whole_gives_nothing_and_is_left_as_it_is() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("index.json");
        index(vec![entry('a', Some(5))]).write(&p).unwrap();
        let good = std::fs::read_to_string(&p).unwrap();
        for (from, to) in [
            ("\"v\":1", "\"v\":2"),
            ("\"v\":1", "\"v\":1,\"more\":1"),
            ("\"added_at\":1", "\"added_at\":1,\"key\":\"x\""),
            ("open_router", "another_place"),
            ("vk_aaaaaaaaaaaaaaaa", "vk_../../../../etcx"),
            ("0123456789abcdef", "x"),
            ("\"backend\":\"file\"", "\"backend\":\"/tmp/x\""),
            ("}]}", "}]"),
            ("主要", ""),
            ("a1b2", "a1b"),
        ] {
            let bad = good.replacen(from, to, 1);
            assert_ne!(bad, good, "{from}");
            crate::platform::write_private_file(&p, bad.as_bytes()).unwrap();
            assert!(Index::read(&p).is_err(), "reason: read_anyway {to}");
            assert!(
                index(Vec::new()).write(&p).is_err(),
                "reason: written_over {to}"
            );
            assert_eq!(std::fs::read_to_string(&p).unwrap(), bad);
        }
        let long = format!("{good}{}", " ".repeat(INDEX_MAX as usize));
        crate::platform::write_private_file(&p, long.as_bytes()).unwrap();
        assert!(Index::read(&p).is_err(), "reason: any_size");
        let twice = index(vec![entry('a', Some(5)), entry('a', Some(9))]);
        assert_eq!(twice.check(), Err(VaultError::Row), "reason: one_id_twice");
    }

    #[cfg(unix)]
    #[test]
    fn an_index_others_can_read_or_a_link_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("index.json");
        index(vec![entry('a', Some(5))]).write(&p).unwrap();
        let link = d.path().join("link.json");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        assert_eq!(
            Index::read(&link),
            Err(VaultError::IndexUnread),
            "reason: through_a_link"
        );
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            Index::read(&p),
            Err(VaultError::IndexUnread),
            "reason: others_can_read_it"
        );
    }
}
