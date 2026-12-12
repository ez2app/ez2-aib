//! The shortcuts' settings (DESIGN-rail-R2b-hotkeys r2): the page's own three, which work while
//! the page is in front, and the system-wide three (`aib_sys::hotkey`), off until the person
//! turns them on. Kept in `<data>/hotkeys.json`, which no seat may touch
//! ([`crate::seats::WORK_DENY_NAMES`]).
//!
//! `{"keys":{"shot","rec","pick"},"global":{"on","keys":{"rail","ask","shot"}}}`; a key is like
//! `C-S-a`, `""` is the page's default (the page's three) or none (the system-wide three). No two
//! actions share a key, also not across the two groups: the system would take it first.
//!
//! A file that cannot be read, is not this one, or holds anything unknown is the default, so the
//! system-wide keys are off.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const FILE: &str = "hotkeys.json";
pub const SCHEMA: &str = "aib-hotkeys/v1";
/// A key this cannot be (shape, or the system / the browsers use it).
pub const BAD: &str = "hotkey_bad";
/// Another action has this key.
pub const TAKEN: &str = "hotkey_taken";
/// The body is not a set body.
pub const BODY: &str = "hotkey_body";
/// The file could not be written.
pub const STORE: &str = "hotkey_store";
/// What the page uses when one of its three is `""` (ws.js `HK_DEF`), in [`PageKeys`] order.
const PAGE_DEFAULT: [&str; 3] = ["C-S-s", "C-S-v", "C-S-c"];
/// One read-change-write at a time (two windows of the page).
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageKeys {
    pub shot: String,
    pub rec: String,
    pub pick: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlobalKeys {
    pub rail: String,
    pub ask: String,
    pub shot: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Global {
    pub on: bool,
    pub keys: GlobalKeys,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hotkeys {
    pub keys: PageKeys,
    pub global: Global,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    schema: String,
    keys: PageKeys,
    global: Global,
}

/// A set body: the page's three, the system-wide ones, or both; each group whole.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(rename = "type")]
    _type: String,
    keys: Option<PageKeys>,
    global: Option<Global>,
}

impl GlobalKeys {
    /// In the order of [`aib_sys::hotkey::ACTIONS`].
    pub fn slots(&self) -> [&str; 3] {
        [&self.rail, &self.ask, &self.shot]
    }
}

/// A key the page can take while it is in front: what is held in the order `C- A- S- M-`, not
/// Shift alone, then a small letter, a digit or `F1`..`F12`.
fn page_key(text: &str) -> bool {
    let mut rest = text;
    let mut held = 0;
    for p in ["C-", "A-", "S-", "M-"] {
        if let Some(r) = rest.strip_prefix(p) {
            rest = r;
            held += usize::from(p != "S-");
        }
    }
    let key = matches!(rest.as_bytes(), [b'a'..=b'z' | b'0'..=b'9'])
        || (1..=12).any(|n| rest == format!("F{n}"));
    held > 0 && key
}

impl Hotkeys {
    /// Every key is one its group can take, and no two actions have the same.
    fn check(&self) -> Result<(), &'static str> {
        let page = [&self.keys.shot, &self.keys.rec, &self.keys.pick];
        let mut used: Vec<&str> = vec!["A-1", "A-2", "A-3", "A-4", "A-5"]; // the page's commands
        for (k, d) in page.into_iter().zip(PAGE_DEFAULT) {
            if !k.is_empty() && !page_key(k) {
                return Err(BAD);
            }
            used.push(if k.is_empty() { d } else { k });
        }
        for k in self.global.keys.slots() {
            if k.is_empty() {
                continue;
            }
            if aib_sys::hotkey::parse(k).is_none() {
                return Err(BAD);
            }
            used.push(k);
        }
        let twice = used.iter().enumerate().any(|(i, k)| used[..i].contains(k));
        if twice {
            Err(TAKEN)
        } else {
            Ok(())
        }
    }

    /// The arguments for `aibd hotkey-run`; `None` while off or with no key set.
    pub fn run_args(&self) -> Option<[String; 3]> {
        let s = self.global.keys.slots();
        (self.global.on && s.iter().any(|k| !k.is_empty())).then(|| {
            s.map(|k| {
                if k.is_empty() {
                    "-".to_owned()
                } else {
                    k.to_owned()
                }
            })
        })
    }

    /// What the page gets: the settings, and the keys to offer for the system-wide three.
    pub fn status(&self) -> Value {
        json!({"keys": self.keys, "global": self.global, "offer": offer()})
    }
}

/// The keys to offer: ⌃⇧ on a Mac, Ctrl+Alt elsewhere.
fn offer() -> Value {
    if cfg!(target_os = "macos") {
        json!({"rail": "C-S-a", "ask": "C-S-k", "shot": "C-S-x"})
    } else {
        json!({"rail": "C-A-a", "ask": "C-A-k", "shot": "C-A-x"})
    }
}

/// The settings in `data`, or the default.
pub fn read(data: &Path) -> Hotkeys {
    let file = data.join(FILE);
    std::fs::symlink_metadata(&file)
        .is_ok_and(|m| m.is_file() && m.len() <= 4096)
        .then(|| std::fs::read(&file).ok())
        .flatten()
        .and_then(|b| serde_json::from_slice::<Stored>(&b).ok())
        .filter(|s| s.schema == SCHEMA)
        .map(|s| Hotkeys {
            keys: s.keys,
            global: s.global,
        })
        .filter(|h| h.check().is_ok())
        .unwrap_or_default()
}

/// Change the settings in `data` by a set body: all of it or nothing.
pub fn change(data: &Path, body: &Value) -> Result<Hotkeys, &'static str> {
    let raw = Raw::deserialize(body).map_err(|_| BODY)?;
    if raw.keys.is_none() && raw.global.is_none() {
        return Err(BODY);
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut h = read(data);
    h.keys = raw.keys.unwrap_or(h.keys);
    h.global = raw.global.unwrap_or(h.global);
    h.check()?;
    let file = data.join(FILE);
    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(STORE);
    }
    let v = json!({"schema": SCHEMA, "keys": h.keys, "global": h.global});
    let out = serde_json::to_vec(&v).map_err(|_| STORE)?;
    crate::platform::write_private_file(&file, &out).map_err(|_| STORE)?;
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(a: &str, b: &str, c: &str) -> Value {
        json!({"shot": a, "rec": b, "pick": c})
    }
    fn glob(on: bool, a: &str, b: &str, c: &str) -> Value {
        json!({"on": on, "keys": {"rail": a, "ask": b, "shot": c}})
    }

    #[test]
    fn off_until_turned_on_and_kept_over_a_restart() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()).run_args(), None, "reason: on_by_default");
        let set = |b: Value| change(d.path(), &b);
        set(json!({"type": "x", "global": glob(true, "C-A-F8", "", "C-A-9")})).unwrap();
        let h = read(d.path());
        assert_eq!(
            h.run_args(),
            Some(["C-A-F8", "-", "C-A-9"].map(str::to_owned)),
            "reason: not_kept"
        );
        // the other group stays
        set(json!({"type": "x", "keys": keys("C-S-y", "", "")})).unwrap();
        assert_eq!(read(d.path()).global, h.global, "reason: other_group_lost");
        set(json!({"type": "x", "global": glob(false, "C-A-F8", "", "")})).unwrap();
        assert_eq!(read(d.path()).run_args(), None, "reason: still_on");
        set(json!({"type": "x", "global": glob(true, "", "", "")})).unwrap();
        assert_eq!(read(d.path()).run_args(), None, "reason: no_key_started");
    }

    #[test]
    fn a_key_is_refused_when_it_cannot_be_or_another_has_it() {
        let d = tempfile::tempdir().unwrap();
        for (b, why) in [
            (json!({"type": "x"}), BODY),
            (json!({"type": "x", "keys": {"shot": ""}}), BODY),
            (json!({"type": "x", "keys": keys("", "", ""), "y": 1}), BODY),
            (json!({"type": "x", "keys": keys("S-a", "", "")}), BAD),
            (json!({"type": "x", "keys": keys("a", "", "")}), BAD),
            (json!({"type": "x", "keys": keys("S-C-a", "", "")}), BAD),
            (
                json!({"type": "x", "global": glob(true, "C-a", "", "")}),
                BAD,
            ),
            (
                json!({"type": "x", "global": glob(false, "C-a", "", "")}),
                BAD,
            ),
            (json!({"type": "x", "keys": keys("C-S-v", "", "")}), TAKEN),
            (json!({"type": "x", "keys": keys("A-1", "", "")}), TAKEN),
            (
                json!({"type": "x", "global": glob(true, "C-A-9", "C-A-9", "")}),
                TAKEN,
            ),
            // the page's key and a system-wide one: the system would take it first
            (
                json!({"type": "x", "keys": keys("C-A-9", "", ""), "global": glob(true, "C-A-9", "", "")}),
                TAKEN,
            ),
        ] {
            assert_eq!(change(d.path(), &b), Err(why), "reason: odd_key_taken {b}");
        }
        assert!(!d.path().join(FILE).exists(), "reason: refused_set_written");
    }

    #[test]
    fn a_file_that_is_not_right_in_every_part_is_off() {
        let d = tempfile::tempdir().unwrap();
        let good = json!({"schema": SCHEMA, "keys": keys("", "", ""), "global": glob(true, "C-A-9", "", "")});
        let put = |v: &Value| std::fs::write(d.path().join(FILE), v.to_string()).unwrap();
        put(&good);
        assert!(read(d.path()).run_args().is_some());
        for (p, x) in [
            ("/schema", json!("other")),
            ("/global/keys/rail", json!("C-x")),
            ("/global/keys/ask", json!("C-A-9")),
            ("/global/on", json!("yes")),
            ("/keys/rec", json!(1)),
        ] {
            let mut v = good.clone();
            *v.pointer_mut(p).unwrap() = x;
            put(&v);
            assert_eq!(
                read(d.path()),
                Hotkeys::default(),
                "reason: odd_file_on {p}"
            );
        }
        let mut v = good.clone();
        v["more"] = json!(1);
        put(&v);
        assert_eq!(
            read(d.path()),
            Hotkeys::default(),
            "reason: unknown_field_on"
        );
    }

    #[test]
    fn the_offered_keys_can_be_set() {
        let d = tempfile::tempdir().unwrap();
        let o = Hotkeys::default().status()["offer"].clone();
        let b = json!({"type": "x", "global": {"on": true, "keys": o}});
        assert!(change(d.path(), &b).is_ok(), "reason: offer_refused");
    }
}
