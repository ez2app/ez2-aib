//! `GET /api/v1/projects`: every project Andy has, for the projects page (9ad07 12-16 A, Andy
//! 「全部專案」): the project cards (`<home>/projects/*/card.json`, `aib-project-card/v1`) and the
//! AI Dev Flow projects, each with when it was last worked on and which seats ever worked on it.
//!
//! Read-only: no card is written, nothing is stored, no migration. The cards are read once and
//! kept; a card is read again only when its file's modified time or size changed, or the folder
//! gained or lost a card (R13: one stat per card per request, not a parse).
//!
//! A card names its seats by their five-letter codes (`created_by_seat`,
//! `layers.work_state.owners` as `role@code`, the keys of `layers.work_state.seats`). A code that
//! is a 2.0 seat's (`seat_id[5..10]`) is shown with that seat and its newest session start; any
//! other (a 1.x seat) is shown with `seat: null` and the time the card says it last wrote
//! (`work_state.seats[code].at`, turned to UTC). A 2.0 seat whose `project_uid` is the card's is
//! listed too. `last_open_at` is the latest of those times only (39ac5 / 9ad07 L1 12-16: 「最近」
//! is when an AI really worked on it): `null` for a card no seat ever worked on. The card's own
//! times are separate: `handoff_at` (`handoff.generated_at`), `created_at` (`created_wall_ms`),
//! `card_mtime` (the card file's modified time), each `null` when not there.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

/// The card schema read; a card of any other is skipped.
pub const CARD_SCHEMA: &str = "aib-project-card/v1";

/// A card as this list needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub uid: String,
    pub title: String,
    /// Codes in the order the card names them, each once.
    pub codes: Vec<String>,
    /// `work_state.seats[code].at`, Unix seconds.
    pub code_at: BTreeMap<String, i64>,
    /// `handoff.generated_at` when set, Unix seconds.
    pub handoff_at: Option<i64>,
    /// `created_wall_ms` when set, Unix seconds.
    pub created_at: Option<i64>,
    /// The card file's modified time, Unix seconds.
    pub mtime: Option<i64>,
}

/// A 2.0 seat as this list needs it.
#[derive(Debug, Clone)]
pub struct Seat20 {
    pub seat_id: String,
    /// Newest session start, Unix seconds.
    pub last_start: Option<i64>,
    pub project_uid: Option<String>,
}

/// Unix seconds of an RFC 3339 time with `Z` or a `±HH:MM` offset (a fraction is dropped);
/// none for anything else.
pub fn unix_of_any(t: &str) -> Option<i64> {
    let base = crate::revive::unix_of(t)?;
    let rest = t.get(19..)?;
    let rest = match rest.strip_prefix('.') {
        Some(r) => r.trim_start_matches(|c: char| c.is_ascii_digit()),
        None => rest,
    };
    if rest == "Z" || rest == "z" {
        return Some(base);
    }
    let (sign, hm) = match rest.as_bytes().first()? {
        b'+' => (1, &rest[1..]),
        b'-' => (-1, &rest[1..]),
        _ => return None,
    };
    let b = hm.as_bytes();
    let digit = |i: usize| i64::from(b[i].wrapping_sub(b'0'));
    if b.len() != 5 || b[2] != b':' || ![0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit()) {
        return None;
    }
    let off = (digit(0) * 10 + digit(1)) * 3600 + (digit(3) * 10 + digit(4)) * 60;
    Some(base - sign * off)
}

/// The five-letter code a card or a ticket names: a bare code, `role@code`, or a 2.0 seat id.
pub fn code_of(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s.rsplit('@').next().unwrap_or(s);
    if crate::seats::is_code(s) {
        return Some(s.to_owned());
    }
    let c = s.strip_prefix("seat_")?.get(..5)?;
    crate::seats::is_code(c).then(|| c.to_owned())
}

/// A card's body as [`Card`]; `mtime` is the file's modified time. None: not a v1 card.
pub fn card_of(dir_name: &str, v: &Value, mtime: Option<i64>) -> Option<Card> {
    if v.get("schema").and_then(Value::as_str) != Some(CARD_SCHEMA) {
        return None;
    }
    let s = |p: &str| {
        v.pointer(p)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let uid = s("/project_uid")
        .map(str::to_owned)
        .unwrap_or_else(|| dir_name.trim_start_matches("proj:").to_owned());
    let title = s("/title")
        .map(str::to_owned)
        .unwrap_or_else(|| uid.clone());
    let mut codes: Vec<String> = Vec::new();
    let mut add = |c: Option<String>| {
        if let Some(c) = c {
            if !codes.contains(&c) {
                codes.push(c);
            }
        }
    };
    add(s("/created_by_seat").and_then(code_of));
    let ws = v.pointer("/layers/work_state");
    for o in ws
        .and_then(|w| w.get("owners"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        add(o.as_str().and_then(code_of));
    }
    let mut code_at = BTreeMap::new();
    if let Some(m) = ws.and_then(|w| w.get("seats")).and_then(Value::as_object) {
        for (k, e) in m {
            let Some(c) = code_of(k) else { continue };
            add(Some(c.clone()));
            if let Some(at) = e.get("at").and_then(Value::as_str).and_then(unix_of_any) {
                code_at.insert(c, at);
            }
        }
    }
    let handoff_at = s("/layers/handoff/generated_at").and_then(unix_of_any);
    let wall = v.get("created_wall_ms");
    let wall_ms = wall.and_then(Value::as_i64).or_else(|| {
        wall.and_then(Value::as_str)
            .and_then(|w| w.trim().parse().ok())
    });
    let created_at = wall_ms.filter(|ms| *ms > 0).map(|ms| ms / 1000);
    Some(Card {
        uid,
        title,
        codes,
        code_at,
        handoff_at,
        created_at,
        mtime,
    })
}

/// One card's `{uid, title, last_open_at, seats_ever, source, handoff_at, created_at,
/// card_mtime}`.
pub fn card_json(card: &Card, seats: &[Seat20]) -> Value {
    let mut ever: Vec<(Option<String>, String, Option<i64>)> = Vec::new();
    for code in &card.codes {
        let mine = seats
            .iter()
            .filter(|s| s.seat_id.get(5..10) == Some(code.as_str()));
        let newest = mine.max_by_key(|s| s.last_start);
        let at = newest
            .and_then(|s| s.last_start)
            .max(card.code_at.get(code).copied());
        ever.push((newest.map(|s| s.seat_id.clone()), code.clone(), at));
    }
    for s in seats
        .iter()
        .filter(|s| s.project_uid.as_deref() == Some(card.uid.as_str()))
    {
        if ever
            .iter()
            .any(|e| e.0.as_deref() == Some(s.seat_id.as_str()))
        {
            continue;
        }
        let code = s.seat_id.get(5..10).unwrap_or_default().to_owned();
        ever.push((Some(s.seat_id.clone()), code, s.last_start));
    }
    let last = ever.iter().filter_map(|e| e.2).max();
    let mut v = listed(&card.uid, &card.title, "card", last, ever);
    let at = |t: Option<i64>| t.map(crate::sessions::rfc3339_of_unix);
    v["handoff_at"] = json!(at(card.handoff_at));
    v["created_at"] = json!(at(card.created_at));
    v["card_mtime"] = json!(at(card.mtime));
    v
}

fn listed(
    uid: &str,
    title: &str,
    source: &str,
    last: Option<i64>,
    mut ever: Vec<(Option<String>, String, Option<i64>)>,
) -> Value {
    ever.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
    let at = |t: Option<i64>| t.map(crate::sessions::rfc3339_of_unix);
    json!({
        "uid": uid,
        "title": title,
        "last_open_at": at(last),
        "seats_ever": ever
            .into_iter()
            .map(|(seat, code, t)| json!({ "seat": seat, "code": code, "at": at(t) }))
            .collect::<Vec<_>>(),
        "source": source,
    })
}

/// A dev-flow project's row (its own fields kept) with `uid`, `title`, `last_open_at`,
/// `seats_ever`, `source`: the seats its tickets name, and the 2.0 seats opened from it
/// (`seat_meta.project_uid`, 39ac5 12-16 walk: a seat opened from a dev-flow project was not
/// listed) at their newest session start.
pub fn dev_flow_json(
    row: Value,
    seats_ever: &[(String, String)],
    last_step: Option<&str>,
    seats: &[Seat20],
) -> Value {
    let text = |k: &str| {
        row.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let (id, name, created) = (text("id"), text("name"), text("created_at"));
    let mut ever = seats_ever
        .iter()
        .map(|(who, at)| {
            let seat = who.starts_with("seat_").then(|| who.clone());
            (seat, code_of(who).unwrap_or_default(), unix_of_any(at))
        })
        .collect::<Vec<_>>();
    for s in seats
        .iter()
        .filter(|s| s.project_uid.as_deref() == Some(id.as_str()))
    {
        match ever
            .iter_mut()
            .find(|e| e.0.as_deref() == Some(s.seat_id.as_str()))
        {
            Some(e) => e.2 = e.2.max(s.last_start),
            None => {
                let code = s.seat_id.get(5..10).unwrap_or_default().to_owned();
                ever.push((Some(s.seat_id.clone()), code, s.last_start));
            }
        }
    }
    let last = ever
        .iter()
        .filter_map(|e| e.2)
        .chain(last_step.and_then(unix_of_any))
        .chain(unix_of_any(&created))
        .max();
    let mut v = listed(&id, &name, "dev-flow", last, ever);
    if let (Some(o), Value::Object(r)) = (v.as_object_mut(), row) {
        for (k, x) in r {
            o.entry(k).or_insert(x);
        }
    }
    v
}

/// The newest first; none last; then by uid.
pub fn sort(list: &mut [Value]) {
    let key = |v: &Value| v["last_open_at"].as_str().map(str::to_owned);
    list.sort_by(|a, b| {
        key(b)
            .cmp(&key(a))
            .then_with(|| a["uid"].as_str().cmp(&b["uid"].as_str()))
    });
}

// ---- the cards, kept ----

/// A card file's identity: modified time (ns) and size.
type Stamp = (u128, u64);

#[derive(Default)]
struct Kept {
    root: PathBuf,
    cards: BTreeMap<String, (Stamp, Option<Card>)>,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

/// How many card files were parsed since start (tests: a card unchanged is not read again).
static PARSED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn parsed() -> u64 {
    PARSED.load(std::sync::atomic::Ordering::Relaxed)
}

fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    let t = m
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some((t, m.len()))
}

/// The cards under `root` (`<home>/projects`), by folder name; read again only when changed.
pub fn cards(root: &Path) -> Vec<Card> {
    let mut g = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let kept = g.get_or_insert_with(Kept::default);
    if kept.root != root {
        *kept = Kept {
            root: root.to_owned(),
            cards: BTreeMap::new(),
        };
    }
    let mut seen = BTreeSet::new();
    for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let file = e.path().join("card.json");
        let Some(st) = stamp(&file) else { continue };
        seen.insert(name.clone());
        if kept.cards.get(&name).is_some_and(|(s, _)| *s == st) {
            continue;
        }
        PARSED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let card = std::fs::read(&file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .and_then(|v| card_of(&name, &v, i64::try_from(st.0 / 1_000_000_000).ok()));
        kept.cards.insert(name, (st, card));
    }
    kept.cards.retain(|k, _| seen.contains(k));
    kept.cards.values().filter_map(|(_, c)| c.clone()).collect()
}

fn seats_now(store: &aib_store::Store) -> aib_store::Result<Vec<Seat20>> {
    let last = store.seat_last_starts()?;
    let uid: HashMap<String, Option<String>> = store
        .seat_metas()?
        .into_iter()
        .map(|m| (m.seat_id, m.project_uid))
        .collect();
    Ok(store
        .seats()?
        .into_iter()
        .map(|s| Seat20 {
            last_start: last.get(&s.seat_id).and_then(|t| unix_of_any(t)),
            project_uid: uid.get(&s.seat_id).cloned().flatten(),
            seat_id: s.seat_id,
        })
        .collect())
}

/// The dev-flow projects (none while the plugin is off or its file not open).
fn dev_flow_now(seats: &[Seat20]) -> Vec<Value> {
    let Ok(db) = crate::dev_flow::gate(crate::dev_flow::plugin_on(), crate::dev_flow::opened())
    else {
        return Vec::new();
    };
    let Ok(rows) = db.projects() else {
        return Vec::new();
    };
    let hidden = db.chat_hidden().map(|h| h.1).unwrap_or_default();
    rows.iter()
        .filter(|p| !hidden.contains(&p.id))
        .map(|p| {
            let ever = db.seats_ever(&p.id).unwrap_or_default();
            let last = db.last_step_at(&p.id).ok().flatten();
            dev_flow_json(
                crate::dev_flow::project_json(p),
                &ever,
                last.as_deref(),
                seats,
            )
        })
        .collect()
}

/// A project uid's shape (9ad07 12-16 seat open): 1–128 of `A-Z a-z 0-9 : _ . -`.
pub fn uid_shape(p: &str) -> bool {
    (1..=128).contains(&p.len())
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'.' | b'-'))
}

/// Does `uid` name a project card under `<home>/projects` or an AI Dev Flow project now?
/// Blocking (the cards are read as [`cards`] reads them; the dev-flow file).
pub fn known(home: Option<&Path>, uid: &str) -> bool {
    if home.is_some_and(|h| cards(&h.join("projects")).iter().any(|c| c.uid == uid)) {
        return true;
    }
    crate::dev_flow::gate(crate::dev_flow::plugin_on(), crate::dev_flow::opened())
        .ok()
        .and_then(|db| db.project(uid).ok().flatten())
        .is_some()
}

/// The whole list; blocking.
pub fn list(store: &aib_store::Store, home: Option<&Path>) -> aib_store::Result<Vec<Value>> {
    let seats = seats_now(store)?;
    let mut out: Vec<Value> = match home {
        Some(h) => cards(&h.join("projects"))
            .iter()
            .map(|c| card_json(c, &seats))
            .collect(),
        None => Vec::new(),
    };
    out.extend(dev_flow_now(&seats));
    sort(&mut out);
    Ok(out)
}

/// `GET /api/v1/projects`.
pub async fn projects(State(st): State<AppState>) -> Response {
    let store = st.store.clone();
    let read = move || list(&store, crate::plugins_page::home_now().as_deref());
    match tokio::task::spawn_blocking(read).await {
        Ok(Ok(v)) => Json(Value::Array(v)).into_response(),
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "projects not read");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "code": "projects_unreadable", "message": "the seats could not be read; see the log", "request_id": crate::guard::request_id() })),
            )
                .into_response()
        }
        Err(_) => crate::dev_flow::not_finished().into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_with_an_offset_is_turned_to_utc() {
        assert_eq!(unix_of_any("1970-01-01T00:00:10Z"), Some(10));
        assert_eq!(unix_of_any("1970-01-01T00:00:10.123Z"), Some(10));
        assert_eq!(
            unix_of_any("1970-01-01T00:00:10-04:00"),
            Some(10 + 4 * 3600)
        );
        assert_eq!(unix_of_any("1970-01-01T05:30:00+05:30"), Some(0));
        assert_eq!(unix_of_any("1970-01-01T00:00:10"), None);
        assert_eq!(unix_of_any("1970-01-01T00:00:10+0400"), None);
        assert_eq!(unix_of_any(""), None);
    }

    #[test]
    fn a_code_is_found_bare_after_a_role_or_in_a_seat_id() {
        assert_eq!(code_of("a1b2c").as_deref(), Some("a1b2c"));
        assert_eq!(code_of("pm@a1b2c").as_deref(), Some("a1b2c"));
        assert_eq!(code_of("seat_a1b2c0000000000").as_deref(), Some("a1b2c"));
        assert_eq!(code_of("_manual"), None);
        assert_eq!(code_of("A1B2C"), None);
        assert_eq!(code_of(""), None);
    }

    fn card() -> Value {
        json!({
            "schema": CARD_SCHEMA,
            "project_uid": "proj:aaa",
            "title": "Alpha",
            "created_by_seat": "c0de1",
            "created_wall_ms": "1000000",
            "layers": {
                "handoff": { "generated_at": "" },
                "work_state": {
                    "owners": ["pm@c0de2", "c0de1"],
                    "seats": {
                        "c0de3": { "at": "1970-01-02T00:00:00-01:00" },
                        "_manual": { "at": "1999-01-01T00:00:00Z" }
                    }
                }
            }
        })
    }

    #[test]
    fn a_card_names_each_seat_once_and_its_times() {
        let c = card_of("proj:aaa", &card(), Some(50)).expect("a v1 card");
        assert_eq!(c.uid, "proj:aaa");
        assert_eq!(c.title, "Alpha");
        assert_eq!(c.codes, ["c0de1", "c0de2", "c0de3"]);
        assert_eq!(c.code_at.get("c0de3"), Some(&(86_400 + 3600)));
        assert_eq!(c.handoff_at, None, "an empty generated_at is no time");
        assert_eq!((c.created_at, c.mtime), (Some(1000), Some(50)));
        let mut handed = card();
        handed["layers"]["handoff"]["generated_at"] = json!("1970-01-01T00:10:00+00:00");
        let h = card_of("proj:aaa", &handed, None).expect("a v1 card");
        assert_eq!(h.handoff_at, Some(600), "reason: handoff_not_read");
        let mut other = card();
        other["schema"] = json!("aib-project-card/v2");
        assert_eq!(card_of("proj:aaa", &other, None), None);
    }

    #[test]
    fn a_code_of_a_seat_now_is_that_seat_and_any_other_is_null() {
        let c = card_of("proj:aaa", &card(), Some(50)).expect("a v1 card");
        let seats = [
            Seat20 {
                seat_id: "seat_c0de2ffff".into(),
                last_start: Some(200_000),
                project_uid: None,
            },
            Seat20 {
                seat_id: "seat_beef1ffff".into(),
                last_start: Some(300_000),
                project_uid: Some("proj:aaa".into()),
            },
            Seat20 {
                seat_id: "seat_beef2ffff".into(),
                last_start: Some(900_000),
                project_uid: Some("proj:bbb".into()),
            },
        ];
        let v = card_json(&c, &seats);
        assert_eq!(v["source"], "card");
        assert_eq!(v["last_open_at"], crate::sessions::rfc3339_of_unix(300_000));
        let ever = v["seats_ever"].as_array().expect("a list");
        let rows: Vec<(Value, Value)> = ever
            .iter()
            .map(|e| (e["seat"].clone(), e["code"].clone()))
            .collect();
        assert_eq!(
            rows,
            [
                (json!("seat_beef1ffff"), json!("beef1")),
                (json!("seat_c0de2ffff"), json!("c0de2")),
                (Value::Null, json!("c0de3")),
                (Value::Null, json!("c0de1")),
            ]
        );
        assert_eq!(
            ever[2]["at"],
            crate::sessions::rfc3339_of_unix(86_400 + 3600)
        );
        assert_eq!(ever[3]["at"], Value::Null);
        let alone = card_json(&c, &[]);
        assert_eq!(
            alone["last_open_at"],
            crate::sessions::rfc3339_of_unix(86_400 + 3600)
        );
        // 39ac5 / 9ad07 L1: a card no seat worked on was never opened; its own times apart
        let mut bare = card();
        bare["created_by_seat"] = json!("");
        bare["layers"]["work_state"] = json!({});
        let b = card_json(
            &card_of("proj:aaa", &bare, Some(50)).expect("a v1 card"),
            &[],
        );
        assert_eq!(
            b["last_open_at"],
            Value::Null,
            "reason: card_never_opened {b}"
        );
        assert_eq!(b["card_mtime"], crate::sessions::rfc3339_of_unix(50));
        assert_eq!(b["created_at"], crate::sessions::rfc3339_of_unix(1000));
        assert_eq!(b["handoff_at"], Value::Null);
    }

    #[test]
    fn a_dev_flow_project_keeps_its_fields_and_says_when_it_last_moved() {
        let row =
            json!({ "id": "p1", "name": "Beta", "created_at": "1970-01-01T00:00:05Z", "rev": 3 });
        let ever = [(
            "seat_d00d1ffff".to_owned(),
            "1970-01-01T00:01:00Z".to_owned(),
        )];
        let v = dev_flow_json(row.clone(), &ever, Some("1970-01-01T00:02:00Z"), &[]);
        assert_eq!(v["uid"], "p1");
        assert_eq!(v["title"], "Beta");
        assert_eq!(v["rev"], 3);
        assert_eq!(v["source"], "dev-flow");
        assert_eq!(v["last_open_at"], crate::sessions::rfc3339_of_unix(120));
        assert_eq!(v["seats_ever"][0]["seat"], "seat_d00d1ffff");
        assert_eq!(v["seats_ever"][0]["code"], "d00d1");
        let fresh = dev_flow_json(row.clone(), &[], None, &[]);
        assert_eq!(fresh["last_open_at"], crate::sessions::rfc3339_of_unix(5));
        // 39ac5 12-16 walk: a 2.0 seat opened from it is listed, at its newest session start
        let seats = [
            Seat20 {
                seat_id: "seat_d00d1ffff".into(),
                last_start: Some(300),
                project_uid: Some("p1".into()),
            },
            Seat20 {
                seat_id: "seat_beef3ffff".into(),
                last_start: Some(200),
                project_uid: Some("p1".into()),
            },
            Seat20 {
                seat_id: "seat_beef4ffff".into(),
                last_start: Some(900),
                project_uid: Some("p2".into()),
            },
        ];
        let opened = dev_flow_json(row, &ever, None, &seats);
        let rows: Vec<(Value, Value)> = opened["seats_ever"]
            .as_array()
            .expect("a list")
            .iter()
            .map(|e| (e["seat"].clone(), e["at"].clone()))
            .collect();
        assert_eq!(
            rows,
            [
                (
                    json!("seat_d00d1ffff"),
                    json!(crate::sessions::rfc3339_of_unix(300))
                ),
                (
                    json!("seat_beef3ffff"),
                    json!(crate::sessions::rfc3339_of_unix(200))
                ),
            ],
            "reason: opened_seat_not_listed"
        );
        assert_eq!(
            opened["last_open_at"],
            crate::sessions::rfc3339_of_unix(300)
        );
    }

    #[test]
    fn a_project_uid_is_a_short_plain_word() {
        assert!(uid_shape("proj:0a1b2c3d4e5f6a7b"));
        assert!(uid_shape("p1.a_b-c"));
        assert!(!uid_shape(""));
        assert!(!uid_shape("proj one"));
        assert!(!uid_shape("proj/../x"));
        assert!(uid_shape(&"a".repeat(128)));
        assert!(!uid_shape(&"a".repeat(129)));
    }

    #[test]
    fn the_newest_comes_first_and_one_never_opened_last() {
        let mut l = vec![
            json!({ "uid": "b", "last_open_at": null }),
            json!({ "uid": "a", "last_open_at": "1970-01-01T00:00:01.000Z" }),
            json!({ "uid": "c", "last_open_at": "1970-01-01T00:00:02.000Z" }),
        ];
        sort(&mut l);
        let uids: Vec<&str> = l.iter().filter_map(|v| v["uid"].as_str()).collect();
        assert_eq!(uids, ["c", "a", "b"]);
    }
}
