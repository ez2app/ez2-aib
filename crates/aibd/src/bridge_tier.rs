//! The bridge sender's tier (DESIGN-bridge-sender-tier-6770f-1203; 3e53b
//! OPINION-bridge-sender-tier 乙 and REVIEW-design-bridge-tier-r0; ebab8 12-03 17:47).
//!
//! A letter a 1.x seat of this cabin writes to the old code of a seat the owner moved into a
//! dgrs web seat comes in through the mirror ([`crate::dm_import::inbox_row`]) from
//! `seat:<1.x code>`, a sender aibd does not know as one of its own seats, so
//! [`crate::seat_send::may_send`] judged it as safe and refused it (`safe_cannot_send_to_dgrs`):
//! after a move the old seat's peers could not reach the new one. Here such a row counts as a
//! dgrs sender's, only when every one of these holds, read again when it is delivered:
//!
//! 1. the row is the mirror's: owner [`crate::import::OWNER`], key exactly `dm:<dm_id>`,
//!    `imported`, `source.via` = [`crate::dm_import::VIA`], to the receiving seat; and the
//!    letter is in the ledger now, under the code it was sent to, its id, sender and code the
//!    row's (another import path writing the same shape still fails here);
//! 2. the letter's sender is a seat (`sender_kind` = `seat`) of the cabin in `bridge.json`
//!    (`sender_hub` = `aihub-<legacy_cabin>`);
//! 3. that sender is a live seat of the cabin (its seat file is in `instances/<cabin>/seats/`)
//!    whose file says `mode` = `dgrs`;
//! 4. the receiving seat is the one the owner moved that very code into (a live
//!    `seat_moves` row for the letter's `dm_to`).
//!
//! Anything else (a person's letter through 1.x, an import, another cabin) is left as it was:
//! no tier, judged as safe. Like every local file these prove nothing against the same account
//! (GUIDE-same-user-ai-threat-model): a program that writes a letter file as a dgrs seat of this
//! cabin can already type to that seat's terminal; what they keep out is every other sender.
use std::path::{Path, PathBuf};

use serde_json::Value;

/// The tier a bridge sender is judged as when all four hold.
pub const DGRS: &str = "dgrs";
/// The 1.x hub name of a cabin's seats (`sender_hub` in a letter).
pub const HUB_PREFIX: &str = "aihub-";
/// A ledger letter larger than this is not read.
pub const LETTER_MAX: u64 = 1024 * 1024;
/// A 1.x seat file read for its mode is at most this (they are a few hundred bytes).
const SEAT_MAX: u64 = 64 * 1024;

/// What the four conditions are judged against, read when the row is delivered.
#[derive(Debug, Default)]
pub struct Facts {
    /// `bridge.json` `legacy_cabin`.
    pub cabin: Option<String>,
    /// The cabin's live seat codes whose 1.x seat file says dgrs.
    pub live_dgrs: Vec<String>,
    /// The old code the receiving seat stands for now (live `seat_moves`).
    pub moved_code: Option<String>,
    /// The ledger letter `<queue>/<dm_to>/<dm_id>.json`, when there.
    pub letter: Option<Value>,
}

fn s<'a>(v: &'a serde_json::Map<String, Value>, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn t<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// A letter id as the ledger names its files.
fn id_ok(id: &str) -> bool {
    id.len() > 2
        && id.len() <= 64
        && id.starts_with("q_")
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Condition 1: the row is the mirror's, to `to_seat`, and the ledger has that letter.
fn mirror_row(row: &aib_store::MessageRow, to_seat: &str, letter: Option<&Value>) -> bool {
    let dm_id = s(&row.item, "dm_id");
    let dm_to = s(&row.item, "dm_to");
    let from = row.from_key.strip_prefix("seat:").unwrap_or_default();
    let via = row
        .item
        .get("source")
        .and_then(|v| v.get("via"))
        .and_then(Value::as_str);
    let Some(letter) = letter else {
        return false;
    };
    row.idem_owner.as_deref() == Some(crate::import::OWNER)
        && row.idem_key.as_deref() == Some(format!("{}{dm_id}", crate::dm_import::KEY).as_str())
        && row.item.get("imported").and_then(Value::as_bool) == Some(true)
        && via == Some(crate::dm_import::VIA)
        && row.to_key == format!("seat:{to_seat}")
        && id_ok(dm_id)
        && t(letter, "id") == dm_id
        && t(letter, "seat") == dm_to
        && crate::dm_import::sender_of(letter).as_deref() == Some(from)
}

/// Condition 2: a seat of the cabin in `bridge.json`.
fn cabin_sender(row: &aib_store::MessageRow, letter: Option<&Value>, cabin: Option<&str>) -> bool {
    let (Some(letter), Some(cabin)) = (letter, cabin.filter(|c| !c.is_empty())) else {
        return false;
    };
    s(&row.item, "sender_kind") == "seat"
        && t(letter, "sender_kind") == "seat"
        && t(letter, "sender_hub") == format!("{HUB_PREFIX}{cabin}")
}

/// Condition 3: the sender is a live dgrs seat of the cabin.
fn live_dgrs_sender(row: &aib_store::MessageRow, live_dgrs: &[String]) -> bool {
    let from = row.from_key.strip_prefix("seat:").unwrap_or_default();
    !from.is_empty() && live_dgrs.iter().any(|c| c == from)
}

/// Condition 4: the receiver is the seat that code was moved into.
fn moved_here(row: &aib_store::MessageRow, moved_code: Option<&str>) -> bool {
    let dm_to = s(&row.item, "dm_to");
    !dm_to.is_empty() && moved_code == Some(dm_to)
}

/// The tier `row` (to `to_seat`) is sent with: [`DGRS`] when all four hold, else `None`.
pub fn tier(row: &aib_store::MessageRow, to_seat: &str, f: &Facts) -> Option<&'static str> {
    let letter = f.letter.as_ref();
    (mirror_row(row, to_seat, letter)
        && cabin_sender(row, letter, f.cabin.as_deref())
        && live_dgrs_sender(row, &f.live_dgrs)
        && moved_here(row, f.moved_code.as_deref()))
    .then_some(DGRS)
}

/// The cabin's live seat codes whose 1.x seat file says `mode` = `dgrs` (the files
/// [`crate::legacy_send::cabin_seats`] reads; a code the last five of the session uuid).
pub fn cabin_dgrs_seats(instances: &Path, cabin: &str) -> Vec<String> {
    if cabin.is_empty() || cabin.contains(['/', '\\']) || cabin.contains("..") {
        return Vec::new();
    }
    let Ok(files) = std::fs::read_dir(instances.join(cabin).join("seats")) else {
        return Vec::new();
    };
    let mut out: Vec<String> = files
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
        // 3e53b REVIEW-bridgetier N2: as ledger_letter, a plain file (not a link), size capped
        .filter(|f| {
            std::fs::symlink_metadata(f.path()).is_ok_and(|m| m.is_file() && m.len() <= SEAT_MAX)
        })
        .filter_map(|f| std::fs::read(f.path()).ok())
        .filter_map(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|v| t(v, "mode") == DGRS)
        .filter_map(|v| {
            let u = v.get("session_uuid")?.as_str()?;
            let code = u.get(u.len().checked_sub(5)?..)?;
            crate::legacy_send::seat_ok(code).then(|| code.to_owned())
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The ledger letter `<queue>/<dm_to>/<dm_id>.json`: a plain file, not a link, at most
/// [`LETTER_MAX`]; both names checked before the path is made.
pub fn ledger_letter(queue: &Path, dm_to: &str, dm_id: &str) -> Option<Value> {
    if !crate::legacy_send::seat_ok(dm_to) || !id_ok(dm_id) {
        return None;
    }
    let p: PathBuf = queue.join(dm_to).join(format!("{dm_id}.json"));
    let m = std::fs::symlink_metadata(&p).ok()?;
    if !m.is_file() || m.len() > LETTER_MAX {
        return None;
    }
    serde_json::from_slice(&std::fs::read(&p).ok()?).ok()
}

/// [`Facts`] for `row` to `to_seat` now: `bridge.json`, the ledger, the cabin's seat files and
/// the moves table. Blocking (files and sqlite).
pub fn facts_now(db: &aib_store::MessageDb, row: &aib_store::MessageRow, to_seat: &str) -> Facts {
    let cfg = crate::bridge_cfg::now();
    let queue = crate::bridge_cfg::queue_root(&cfg, |k| std::env::var(k).ok());
    let home = queue
        .as_deref()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let cabin = cfg.legacy_cabin.clone();
    let live_dgrs = match (&home, &cabin) {
        (Some(h), Some(c)) => cabin_dgrs_seats(&h.join("instances"), c),
        _ => Vec::new(),
    };
    let letter = queue
        .as_deref()
        .and_then(|q| ledger_letter(q, s(&row.item, "dm_to"), s(&row.item, "dm_id")));
    Facts {
        cabin,
        live_dgrs,
        moved_code: crate::seat_dm::moved_code(db, to_seat),
        letter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CABIN: &str = "20261122-214758-68e1";
    const TO: &str = "seat_217628d9cdc65977";
    /// One way a test breaks a row.
    type Change = Box<dyn Fn(&mut aib_store::MessageRow)>;

    fn row() -> aib_store::MessageRow {
        let item = json!({
            "dm_id": "q_979953157e0db808", "dm_to": "f163c", "imported": true,
            "sender_kind": "seat", "source": {"kind": "dm", "via": "bridge"},
        });
        aib_store::MessageRow {
            message_id: "q_ac9ab856c32aedf7".into(),
            thread_id: "T1".into(),
            from_key: "seat:6770f".into(),
            to_key: format!("seat:{TO}"),
            created: String::new(),
            created_unix: 0,
            updated: String::new(),
            rev: 1,
            item: item.as_object().unwrap().clone(),
            body: Some("x".into()),
            body_sha256: String::new(),
            len: 1,
            idem_owner: Some("import".into()),
            idem_key: Some("dm:q_979953157e0db808".into()),
            journaled: false,
        }
    }

    fn facts() -> Facts {
        Facts {
            cabin: Some(CABIN.into()),
            live_dgrs: vec!["6770f".into(), "ebab8".into()],
            moved_code: Some("f163c".into()),
            letter: Some(json!({
                "id": "q_979953157e0db808", "seat": "f163c", "sender_kind": "seat",
                "sender_seat": "6770f", "sender_hub": format!("aihub-{CABIN}"),
            })),
        }
    }

    #[test]
    fn a_live_dgrs_seat_of_the_cabin_to_a_moved_code_is_dgrs() {
        assert_eq!(
            tier(&row(), TO, &facts()),
            Some(DGRS),
            "reason: all_four_hold"
        );
    }

    /// condition 1: the row is the mirror's own shape
    #[test]
    fn a_row_not_shaped_by_the_mirror_has_no_tier() {
        let cases: Vec<(&str, Change)> = vec![
            (
                "owner",
                Box::new(|r| r.idem_owner = Some("seat:6770f".into())),
            ),
            ("key", Box::new(|r| r.idem_key = Some("dm:q_other".into()))),
            (
                "imported",
                Box::new(|r| {
                    r.item.remove("imported");
                }),
            ),
            (
                "via",
                Box::new(|r| {
                    r.item
                        .insert("source".into(), json!({"kind": "dm", "via": "import"}));
                }),
            ),
            ("to", Box::new(|r| r.to_key = "T1".into())),
        ];
        for (what, change) in cases {
            let mut r = row();
            change(&mut r);
            assert_eq!(tier(&r, TO, &facts()), None, "reason: mirror_row_{what}");
        }
    }

    /// condition 1: the ledger must have that letter, as the row says
    #[test]
    fn a_row_whose_ledger_letter_is_gone_or_other_has_no_tier() {
        let cases: Vec<(&str, Option<Value>)> = vec![
            ("gone", None),
            (
                "id",
                Some(
                    json!({"id": "q_other", "seat": "f163c", "sender_kind": "seat",
                "sender_seat": "6770f", "sender_hub": format!("aihub-{CABIN}")}),
                ),
            ),
            (
                "code",
                Some(json!({"id": "q_979953157e0db808", "seat": "ebab8",
                "sender_kind": "seat", "sender_seat": "6770f",
                "sender_hub": format!("aihub-{CABIN}")})),
            ),
            (
                "sender",
                Some(json!({"id": "q_979953157e0db808", "seat": "f163c",
                "sender_kind": "seat", "sender_seat": "ebab8",
                "sender_hub": format!("aihub-{CABIN}")})),
            ),
        ];
        for (what, letter) in cases {
            let f = Facts { letter, ..facts() };
            assert_eq!(tier(&row(), TO, &f), None, "reason: ledger_{what}");
        }
    }

    /// condition 2: a seat's letter of this cabin
    #[test]
    fn a_person_or_another_cabin_has_no_tier() {
        let mut r = row();
        r.item.insert("sender_kind".into(), json!("human"));
        assert_eq!(tier(&r, TO, &facts()), None, "reason: row_sender_kind");
        // 3e53b REVIEW-bridgetier N1: the row says seat, its ledger letter says a person
        let person = Facts {
            letter: Some(json!({"id": "q_979953157e0db808", "seat": "f163c",
                "sender_kind": "human", "sender_seat": "6770f", "human_id": "h1",
                "sender_hub": format!("aihub-{CABIN}")})),
            ..facts()
        };
        assert_eq!(
            tier(&row(), TO, &person),
            None,
            "reason: ledger_sender_kind"
        );
        let other = Facts {
            letter: Some(json!({"id": "q_979953157e0db808", "seat": "f163c",
                "sender_kind": "seat", "sender_seat": "6770f",
                "sender_hub": "aihub-20261113-035938-dab9"})),
            ..facts()
        };
        assert_eq!(tier(&row(), TO, &other), None, "reason: other_cabin");
        let no_cabin = Facts {
            cabin: None,
            ..facts()
        };
        assert_eq!(tier(&row(), TO, &no_cabin), None, "reason: no_legacy_cabin");
    }

    /// condition 3: a live dgrs seat of the cabin
    #[test]
    fn a_sender_not_a_live_dgrs_seat_has_no_tier() {
        let f = Facts {
            live_dgrs: vec!["ebab8".into()],
            ..facts()
        };
        assert_eq!(tier(&row(), TO, &f), None, "reason: sender_not_live_dgrs");
    }

    /// condition 4: the receiver stands for that code now
    #[test]
    fn a_receiver_not_moved_from_that_code_has_no_tier() {
        let none = Facts {
            moved_code: None,
            ..facts()
        };
        assert_eq!(tier(&row(), TO, &none), None, "reason: not_moved");
        let other = Facts {
            moved_code: Some("c2f0b".into()),
            ..facts()
        };
        assert_eq!(tier(&row(), TO, &other), None, "reason: moved_other_code");
    }

    #[test]
    fn only_dgrs_seat_files_of_the_cabin_count() {
        let d = tempfile::tempdir().unwrap();
        let seats = d.path().join(CABIN).join("seats");
        std::fs::create_dir_all(&seats).unwrap();
        let w = |n: &str, mode: &str, uuid: &str| {
            std::fs::write(
                seats.join(n),
                json!({"mode": mode, "session_uuid": uuid}).to_string(),
            )
            .unwrap();
        };
        w("w4.json", "dgrs", "3d00eebb-e555-4a41-8bf9-ae12d8aebab8");
        w("w5.json", "safe", "3d00eebb-e555-4a41-8bf9-ae12d8a08de5");
        w("w6.json", "dgrs", "bad");
        assert_eq!(cabin_dgrs_seats(d.path(), CABIN), vec!["ebab8".to_owned()]);
        assert!(
            cabin_dgrs_seats(d.path(), "../x").is_empty(),
            "reason: cabin_path"
        );
    }

    /// 3e53b REVIEW-bridgetier N2: a seat file that is a link, or too big, is not read
    #[cfg(unix)] // symlink
    #[test]
    fn a_seat_file_that_is_a_link_or_too_big_is_not_read() {
        let d = tempfile::tempdir().unwrap();
        let seats = d.path().join(CABIN).join("seats");
        std::fs::create_dir_all(&seats).unwrap();
        let real = d.path().join("elsewhere.json");
        std::fs::write(
            &real,
            json!({"mode": "dgrs", "session_uuid": "3d00eebb-e555-4a41-8bf9-ae12d8aebab8"})
                .to_string(),
        )
        .unwrap();
        std::os::unix::fs::symlink(&real, seats.join("w4.json")).unwrap();
        let mut big =
            json!({"mode": "dgrs", "session_uuid": "3d00eebb-e555-4a41-8bf9-ae12d8a08de5"});
        big["pad"] = json!("x".repeat(usize::try_from(SEAT_MAX).unwrap()));
        std::fs::write(seats.join("w5.json"), big.to_string()).unwrap();
        assert!(
            cabin_dgrs_seats(d.path(), CABIN).is_empty(),
            "reason: link_or_big_read {:?}",
            cabin_dgrs_seats(d.path(), CABIN)
        );
    }

    #[test]
    fn a_ledger_letter_is_read_only_by_checked_names() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("f163c")).unwrap();
        std::fs::write(d.path().join("f163c/q_abc.json"), r#"{"id":"q_abc"}"#).unwrap();
        assert!(ledger_letter(d.path(), "f163c", "q_abc").is_some());
        assert!(
            ledger_letter(d.path(), "../x", "q_abc").is_none(),
            "reason: code_checked"
        );
        assert!(
            ledger_letter(d.path(), "f163c", "../q_abc").is_none(),
            "reason: id_checked"
        );
    }
}
