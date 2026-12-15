//! The page's own settings kept by aibd, not by the browser (9ad07 DESIGN-r40-pick-recent-9ad07-1216
//! §資料; plugin spec r4 §3.4 and §4: a page writes no browser storage). This version keeps the two
//! pin lists of the pick pages: `pins_ai` (persona uids, in the person's order) and
//! `pins_project` (project ids).
//!
//! - Read with `GET /api/v1/prefs/{name}` and written with act `prefs_set`, the same route and
//!   act as `contacts_fx` (one shape: `{name, value, revision}`).
//! - Written by the built-in page in this pairing only: a user folder page (an AI can write it)
//!   and a pairing carried over an update are refused (`page_only`).
//! - **One private file**, `<data>/page_prefs.json` (0600, written by
//!   [`crate::platform::write_private_file`]); a broken file answers 503 `store_unreadable` and
//!   is never overwritten. A name this version does not know is kept as it is on every write
//!   (a later aibd's setting survives going back to this one).
//! - **Every write names the revision it read** (`expected_revision`); another is 409
//!   `revision_conflict`. One lock around read-change-write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::contacts::{BookError, Refused};

/// The file, in aibd's data folder.
pub const FILE: &str = "page_prefs.json";
/// The pick-an-AI page's pins (persona uids).
pub const PINS_AI: &str = "pins_ai";
/// The pick-a-project page's pins (project ids).
pub const PINS_PROJECT: &str = "pins_project";
/// The names this version keeps.
pub const NAMES: [&str; 2] = [PINS_AI, PINS_PROJECT];
/// Pins in one list at most.
pub const PINS_MAX: usize = 200;
/// One pin's id at most, in bytes.
pub const PIN_MAX: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    value: Value,
    revision: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Doc {
    version: u32,
    #[serde(default)]
    prefs: BTreeMap<String, Entry>,
}

static LOCK: Mutex<()> = Mutex::new(());

fn path_of(data: &Path) -> PathBuf {
    data.join(FILE)
}

fn load(path: &Path) -> Result<Doc, BookError> {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Doc {
                version: 1,
                prefs: BTreeMap::new(),
            })
        }
        Err(e) => return Err(BookError::Io(e)),
    };
    let doc: Doc = serde_json::from_slice(&bytes)
        .map_err(|e| BookError::Unreadable(format!("{FILE}: {e}")))?;
    if doc.version != 1 {
        return Err(BookError::Unreadable(format!(
            "{FILE}: version {} is not 1",
            doc.version
        )));
    }
    Ok(doc)
}

/// The empty value of `name` (before the person set it).
fn empty(name: &str) -> Value {
    debug_assert!(NAMES.contains(&name));
    json!([])
}

/// `name`'s value and revision (its empty value at revision 0 when never set).
pub fn get(data: &Path, name: &str) -> Result<(Value, u64), BookError> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let doc = load(&path_of(data))?;
    Ok(doc
        .prefs
        .get(name)
        .map_or_else(|| (empty(name), 0), |e| (e.value.clone(), e.revision)))
}

/// Write `value` as `name` if `expected` is its revision now; the new revision.
pub fn set(
    data: &Path,
    name: &str,
    expected: u64,
    value: Value,
) -> Result<Result<u64, Refused>, BookError> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = path_of(data);
    let mut doc = load(&path)?;
    let now = doc.prefs.get(name).map_or(0, |e| e.revision);
    if now != expected {
        return Ok(Err(Refused(
            409,
            "revision_conflict",
            format!("the preference is at revision {now}"),
        )));
    }
    let revision = now + 1;
    doc.prefs.insert(name.to_owned(), Entry { value, revision });
    let bytes =
        serde_json::to_vec_pretty(&doc).map_err(|e| BookError::Io(std::io::Error::other(e)))?;
    crate::platform::write_private_file(&path, &bytes).map_err(BookError::Io)?;
    Ok(Ok(revision))
}

fn bad(message: impl Into<String>) -> Refused {
    Refused(400, "invalid_request", message.into())
}

/// One pin's id: 1 to [`PIN_MAX`] bytes of ASCII letters, digits, `_ . : -`.
pub fn pin_ok(s: &str) -> bool {
    (1..=PIN_MAX).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

/// `{"type":"prefs_set","name":<pins name>,"expected_revision":n,"value":[id …]}`: the name,
/// the revision and the list (in the person's order: 0 to [`PINS_MAX`] ids, each [`pin_ok`],
/// none twice).
pub fn parse_set(body: &Value) -> Result<(&'static str, u64, Value), Refused> {
    let obj = body
        .as_object()
        .ok_or_else(|| bad("body must be an object"))?;
    for k in obj.keys() {
        if !matches!(k.as_str(), "type" | "name" | "expected_revision" | "value") {
            return Err(bad(format!("unknown field {k}")));
        }
    }
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .and_then(|n| NAMES.iter().find(|x| **x == n).copied())
        .ok_or_else(|| Refused(404, "pref_not_found", "no such preference".into()))?;
    let expected = obj
        .get("expected_revision")
        .and_then(Value::as_u64)
        .ok_or_else(|| bad("expected_revision is required"))?;
    let list = obj
        .get("value")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("value must be a list of ids"))?;
    if list.len() > PINS_MAX {
        return Err(bad(format!("at most {PINS_MAX} pins")));
    }
    let mut seen = std::collections::HashSet::new();
    for v in list {
        let id = v
            .as_str()
            .filter(|s| pin_ok(s))
            .ok_or_else(|| bad("a pin is 1-64 of A-Z a-z 0-9 _ . : -"))?;
        if !seen.insert(id) {
            return Err(bad("a pin is listed once"));
        }
    }
    Ok((name, expected, Value::Array(list.clone())))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    fn ask(name: &str, rev: u64, value: Value) -> Value {
        json!({"type": "prefs_set", "name": name, "expected_revision": rev, "value": value})
    }

    /// afb95 REVIEW-batch-1216 2②: the act's gate reads NAMES, so every name kept here (one
    /// added later too) is set by the built-in page in this pairing only.
    #[test]
    fn every_name_kept_here_is_set_by_the_built_in_page_only() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let at = src
            .find(concat!("Some(crate::contacts_api::", "PREFS_SET) => {"))
            .unwrap();
        let arm = &src[at..at + src[at..].find("\n        }\n").unwrap()];
        assert!(
            arm.contains(concat!(
                ".is_some_and(|n| crate::page_prefs::",
                "NAMES.contains(&n));"
            )),
            "reason: gate_not_by_names"
        );
        assert!(
            arm.contains(concat!(
                "if page.carried || held_as_user_page(",
                "&page).await {"
            )),
            "reason: gate_lets_pages_write"
        );
    }

    /// A pin list is kept in the person's order, by revision; a stale revision is 409 and
    /// changes nothing; the two lists are apart; a broken file is never overwritten.
    #[test]
    fn the_pins_are_kept_in_order_by_revision_and_a_broken_file_is_left() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path();
        assert_eq!(
            get(data, PINS_AI).unwrap(),
            (json!([]), 0),
            "reason: not_empty_at_0"
        );
        let (n, rev, v) = parse_set(&ask(PINS_AI, 0, json!(["un0eba", "p-2"]))).unwrap();
        assert_eq!(set(data, n, rev, v).unwrap().unwrap(), 1);
        assert_eq!(
            get(data, PINS_AI).unwrap(),
            (json!(["un0eba", "p-2"]), 1),
            "reason: order_or_revision"
        );
        // the other order is another value
        let (n, rev, v) = parse_set(&ask(PINS_AI, 1, json!(["p-2", "un0eba"]))).unwrap();
        assert_eq!(set(data, n, rev, v).unwrap().unwrap(), 2);
        assert_eq!(get(data, PINS_AI).unwrap().0, json!(["p-2", "un0eba"]));
        // a stale revision: 409, nothing changed
        let r = set(data, PINS_AI, 1, json!([])).unwrap();
        assert!(
            matches!(&r, Err(Refused(409, "revision_conflict", _))),
            "reason: stale_written {r:?}"
        );
        assert_eq!(get(data, PINS_AI).unwrap().1, 2, "reason: stale_changed");
        // the project list is its own
        assert_eq!(
            get(data, PINS_PROJECT).unwrap(),
            (json!([]), 0),
            "reason: lists_shared"
        );
        // a name of a later aibd is kept on a write
        let raw = std::fs::read_to_string(data.join(FILE)).unwrap();
        let mut doc: Value = serde_json::from_str(&raw).unwrap();
        doc["prefs"]["chatbar"] = json!({"value": {"x": 1}, "revision": 3});
        std::fs::write(data.join(FILE), doc.to_string()).unwrap();
        set(data, PINS_PROJECT, 0, json!(["proj.a"]))
            .unwrap()
            .unwrap();
        let after: Value =
            serde_json::from_str(&std::fs::read_to_string(data.join(FILE)).unwrap()).unwrap();
        assert_eq!(
            after["prefs"]["chatbar"]["revision"], 3,
            "reason: later_name_lost"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(data.join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "reason: readable_by_others {mode:o}");
        }
        // broken: 503 kind, left as it is
        std::fs::write(data.join(FILE), "{not json").unwrap();
        assert!(matches!(get(data, PINS_AI), Err(BookError::Unreadable(_))));
        assert!(matches!(
            set(data, PINS_AI, 2, json!([])),
            Err(BookError::Unreadable(_))
        ));
        assert_eq!(
            std::fs::read_to_string(data.join(FILE)).unwrap(),
            "{not json",
            "reason: broken_overwritten"
        );
    }

    /// Only a list of aibd-shaped ids, each once, at most 200; only the names it keeps; only
    /// the four fields.
    #[test]
    fn a_pin_list_is_ids_each_once() {
        for (body, code) in [
            (ask(PINS_AI, 0, json!("un0eba")), "invalid_request"),
            (ask(PINS_AI, 0, json!(["a", "a"])), "invalid_request"),
            (ask(PINS_AI, 0, json!([""])), "invalid_request"),
            (ask(PINS_AI, 0, json!(["a b"])), "invalid_request"),
            (ask(PINS_AI, 0, json!(["<img>"])), "invalid_request"),
            (
                ask(PINS_AI, 0, json!(["x".repeat(PIN_MAX + 1)])),
                "invalid_request",
            ),
            (ask(PINS_AI, 0, json!([1])), "invalid_request"),
            (ask("pins_other", 0, json!([])), "pref_not_found"),
            (
                json!({"type": "prefs_set", "name": PINS_AI, "value": []}),
                "invalid_request",
            ),
            (
                json!({"type": "prefs_set", "name": PINS_AI, "expected_revision": 0,
                       "value": [], "more": 1}),
                "invalid_request",
            ),
        ] {
            let r = parse_set(&body);
            assert!(
                matches!(&r, Err(Refused(_, c, _)) if *c == code),
                "reason: taken {body} {r:?}"
            );
        }
        let max: Vec<String> = (0..PINS_MAX).map(|i| format!("p{i}")).collect();
        assert!(
            parse_set(&ask(PINS_PROJECT, 0, json!(max))).is_ok(),
            "reason: max_refused"
        );
        let over: Vec<String> = (0..=PINS_MAX).map(|i| format!("p{i}")).collect();
        assert!(
            parse_set(&ask(PINS_PROJECT, 0, json!(over))).is_err(),
            "reason: over_taken"
        );
        assert!(
            parse_set(&ask(
                PINS_AI,
                0,
                json!(["x".repeat(PIN_MAX), "un0eba", "proj.a:b_c-d"])
            ))
            .is_ok(),
            "reason: good_ids_refused"
        );
    }
}
