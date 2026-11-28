//! GITHUB 推薦 第一期, aibd's side (DECISION-github-picks-ebab8-1128 r2 r3;
//! IFACE-github-picks-data-c2f0b-1128 r1): the picks list AIB ships, and the owner's own rating
//! and tags of any item (a plugin, a skill, a theme, a pick).
//!
//! - The list is built into aibd (`include_str!`, DECISION r2): a copy on disk is never read,
//!   so no AI on this account can change what the list says. [`PICKS_SHA256`] is the list's sum
//!   written in the code: a change to the list is a change to this file, seen in review.
//! - The owner's rating and tags stay on this computer (`<aib home>/state/picks/mine.json`) and
//!   the page says so (DECISION r1 §3: an AI on this account can change them). Sending a
//!   rating to aib.ez2.app (r3) comes later, behind its own consent card.
//! - Every act here is the built-in page's in this pairing only (seat_input's arm): an AI
//!   seat neither rates nor tags (DECISION r2).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use aib_plugin::picks::{self, Picks};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use crate::api::AppState;

pub const LIST: &str = "pick_list";
pub const RATE: &str = "item_rate";
pub const TAG: &str = "item_tag";

/// The list AIB ships.
pub const SHIPPED: &str = include_str!("../picks/picks.json");
/// [`SHIPPED`]'s sha256: `the_shipped_list_is_the_one_reviewed` fails when the list changes and
/// this does not.
pub const PICKS_SHA256: &str = "b4591b9e648fbff1a70108da8e32a6e3e9b8d94a8ea428f250682d52434903a8";

const STORE: &str = "mine.json";
/// The owner's file is read to one past this, never more.
pub const MAX_STORE: u64 = 1024 * 1024;
/// The kinds an item may be.
pub const KINDS: [&str; 4] = ["plugin", "skill", "theme", "tool"];

type Fail = (StatusCode, &'static str);

/// The shipped list, read once (it is checked by the tests before it ships).
pub fn shipped() -> Result<&'static Picks, Fail> {
    static P: OnceLock<Option<Picks>> = OnceLock::new();
    P.get_or_init(|| picks::parse(SHIPPED).ok())
        .as_ref()
        .ok_or((StatusCode::INTERNAL_SERVER_ERROR, "picks_broken"))
}

/// `<aib home>/state/picks`.
pub fn store_of(aib_home: &Path) -> PathBuf {
    aib_home.join("state").join("picks")
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The owner's ratings and tags, `{"ratings": {"<kind>/<id>": {..}}, "tags": {"<kind>/<id>": [..]}}`.
fn load(store: &Path) -> Result<Map<String, Value>, Fail> {
    if std::fs::symlink_metadata(store).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err((StatusCode::CONFLICT, "picks_link"));
    }
    let mut b = Vec::new();
    let got = std::fs::File::open(store.join(STORE))
        .and_then(|f| f.take(MAX_STORE + 1).read_to_end(&mut b));
    match got {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(_) => Err((StatusCode::CONFLICT, "picks_index")),
        Ok(n) if n as u64 > MAX_STORE => Err((StatusCode::CONFLICT, "picks_full")),
        Ok(_) => serde_json::from_slice::<Value>(&b)
            .ok()
            .and_then(|v| v.as_object().cloned())
            .ok_or((StatusCode::CONFLICT, "picks_index")),
    }
}

fn save(store: &Path, mine: &Map<String, Value>) -> Result<(), Fail> {
    let io = |_| (StatusCode::INTERNAL_SERVER_ERROR, "write");
    let text = serde_json::to_vec_pretty(mine).unwrap_or_default();
    if text.len() as u64 > MAX_STORE {
        return Err((StatusCode::CONFLICT, "picks_full"));
    }
    std::fs::create_dir_all(store).map_err(io)?;
    let tmp = store.join(format!("{STORE}.tmp"));
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, store.join(STORE)).map_err(io)
}

/// The item a body names: `kind` one of [`KINDS`]; a pick's `id` is its `owner/name` and must be
/// on the shipped list, anything else's `id` is a plugin-style name.
fn item_of(body: &Value, list: &Picks) -> Result<String, Fail> {
    let kind = body["kind"]
        .as_str()
        .filter(|k| KINDS.contains(k))
        .ok_or((StatusCode::BAD_REQUEST, "not_found"))?;
    let id = body["id"]
        .as_str()
        .ok_or((StatusCode::BAD_REQUEST, "not_found"))?;
    let known = if kind == "tool" {
        list.listed().any(|p| p.repo == id)
    } else {
        aib_plugin::name_ok(id)
    };
    if !known {
        return Err((StatusCode::NOT_FOUND, "not_found"));
    }
    Ok(format!("{kind}/{id}"))
}

/// `item_rate {kind, id, stars: 1–5 | null, note: text | null}`: `stars` null takes the
/// rating away. `now` is seconds since 1970.
pub fn rate(store: &Path, body: &Value, list: &Picks, now: i64) -> Result<Value, Fail> {
    let key = item_of(body, list)?;
    let stars = match &body["stars"] {
        Value::Null => None,
        v => Some(
            v.as_u64()
                .filter(|s| (1..=5).contains(s))
                .ok_or((StatusCode::BAD_REQUEST, "bad_stars"))?,
        ),
    };
    let note = match &body["note"] {
        Value::Null => None,
        Value::String(s) if s.chars().count() > picks::NOTE_MAX => {
            return Err((StatusCode::BAD_REQUEST, "text_too_long"))
        }
        Value::String(s) if picks::text_ok(s, picks::NOTE_MAX) => Some(s.clone()),
        _ => return Err((StatusCode::BAD_REQUEST, "bad_chars")),
    };
    let _l = lock();
    let mut mine = load(store)?;
    let ratings = mine
        .entry("ratings")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or((StatusCode::CONFLICT, "picks_index"))?;
    let r = match stars {
        None => {
            ratings.remove(&key);
            Value::Null
        }
        Some(s) => {
            let r = json!({"stars": s, "note": note, "at": picks::date_of(now)});
            ratings.insert(key.clone(), r.clone());
            r
        }
    };
    save(store, &mine)?;
    Ok(json!({"done": true, "item": key, "my_rating": r}))
}

/// `item_tag {kind, id, my_tags: [..]}`: the whole set, replacing what was there.
pub fn tag(store: &Path, body: &Value, list: &Picks) -> Result<Value, Fail> {
    let key = item_of(body, list)?;
    let tags: Vec<String> = body["my_tags"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .map(|t| t.as_str().map(str::to_owned))
                .collect::<Option<Vec<String>>>()
        })
        .ok_or((StatusCode::BAD_REQUEST, "bad_chars"))?;
    picks::tags_ok(&tags, picks::MY_TAGS_MAX).map_err(|w| (StatusCode::BAD_REQUEST, w))?;
    let _l = lock();
    let mut mine = load(store)?;
    let all = mine
        .entry("tags")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or((StatusCode::CONFLICT, "picks_index"))?;
    if tags.is_empty() {
        all.remove(&key);
    } else {
        all.insert(key.clone(), json!(tags));
    }
    save(store, &mine)?;
    Ok(json!({"done": true, "item": key, "my_tags": tags}))
}

/// The owner's own rating and tags onto a card that has `kind` and `id`; a store that cannot be
/// read leaves the card as it is (the defaults, `null` and `[]`).
pub fn add_mine(card: &mut Value, mine: &Map<String, Value>) {
    let (Some(k), Some(i)) = (card["kind"].as_str(), card["id"].as_str()) else {
        return;
    };
    let key = format!("{k}/{i}");
    if let Some(r) = mine.get("ratings").and_then(|r| r.get(&key)) {
        card["my_rating"] = r.clone();
    }
    if let Some(t) = mine.get("tags").and_then(|t| t.get(&key)) {
        card["my_tags"] = t.clone();
    }
}

/// The owner's file for [`add_mine`] (empty when it cannot be read).
pub fn mine_of(aib_home: &Path) -> Map<String, Value> {
    mine_at(&store_of(aib_home))
}

/// The same, from the store folder itself.
pub fn mine_at(store: &Path) -> Map<String, Value> {
    load(store).unwrap_or_default()
}

/// `pick_list {lang}`: the shipped list (a revoked pick is not on it), each with the owner's
/// own rating and tags; `mine` (picks the owner added) comes with `pick_add`, later.
pub fn list(list: &Picks, mine: &Map<String, Value>, lang: &str, now: i64) -> Value {
    let today = picks::date_of(now);
    let builtin: Vec<Value> = list
        .listed()
        .map(|p| {
            let mut c = picks::card_of(p, lang, &today);
            add_mine(&mut c, mine);
            c
        })
        .collect();
    json!({
        "source": "shipped",
        "issued_at": list.issued_at,
        "tag_names": list.tag_names,
        "builtin": builtin,
        "mine": [],
    })
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    (status, Json(json!({"ok": false, "reason": reason}))).into_response()
}

/// The three acts (seat_input has checked the built-in page in this pairing).
pub async fn page_act(_st: AppState, kind: &str, body: Value, _by: String) -> Response {
    let Some(home) = crate::plugins_page::home_now() else {
        return refuse(StatusCode::NOT_FOUND, "no_folder");
    };
    let list = match shipped() {
        Ok(l) => l,
        Err((s, w)) => return refuse(s, w),
    };
    let kind = kind.to_owned();
    let done = tokio::task::spawn_blocking(move || {
        let store = store_of(&home);
        match kind.as_str() {
            LIST => {
                let lang = body["lang"]
                    .as_str()
                    .filter(|l| aib_plugin::card::lang_ok(l))
                    .unwrap_or(aib_plugin::card::DEFAULT_LANG);
                Ok(self::list(
                    list,
                    &load(&store).unwrap_or_default(),
                    lang,
                    now_secs(),
                ))
            }
            RATE => rate(&store, &body, list, now_secs()),
            _ => tag(&store, &body, list),
        }
    })
    .await;
    match done {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err((s, w))) => refuse(s, w),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "read"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// fc7f9 IFACE-github-picks-page Q2: the page's tests read the same fixture; what aibd
    /// answers for its inputs is what the fixture says, field for field.
    #[test]
    fn the_shared_fixture_is_what_aibd_answers() {
        let fx: Value =
            serde_json::from_str(include_str!("../../aib-plugin/src/picks.fixtures.json")).unwrap();
        let input = &fx["input"];
        let now = input["now"].as_i64().unwrap();
        let lang = input["lang"].as_str().unwrap();
        let empty = picks::parse(&input["empty_list"].to_string()).unwrap();
        assert_eq!(
            list(&empty, &Map::new(), lang, now),
            fx["pick_list_empty"],
            "reason: empty_list_drifted"
        );
        let shipped = picks::parse(&input["list"].to_string()).unwrap();
        let d = tempfile::tempdir().unwrap();
        let store = d.path().join("picks");
        let rated = rate(&store, &input["rate"], &shipped, now).unwrap();
        assert_eq!(rated, fx["item_rate"], "reason: item_rate_drifted");
        let got = list(&shipped, &mine_at(&store), lang, now);
        assert_eq!(got, fx["pick_list"], "reason: pick_list_drifted {got}");
    }

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tmp() -> Tmp {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let p = std::env::temp_dir().join(format!("aibd-picks-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }

    const C: &str = "0123456789abcdef0123456789abcdef01234567";
    const NOW: i64 = 1_795_839_000;

    fn a_list() -> Picks {
        picks::parse(&format!(
            r#"{{"schema":"aib-picks/v1","issued_at":"2026-11-28",
            "tag_names":{{"writing":{{"zh-TW":"寫作","en":"Writing","ja":"執筆","ko":"글쓰기"}}}},
            "items":[{{"kind":"tool","repo":"ez2app/demo","source_url":"https://github.com/ez2app/demo",
            "commit":"{C}","added_at":"2026-11-28","title":{{"en":"Demo"}},"updated_at":"2026-11-01"}},
            {{"kind":"tool","repo":"ez2app/gone","source_url":"https://github.com/ez2app/gone",
            "commit":"{C}","added_at":"2026-11-28","title":{{"en":"Gone"}}}}],
            "revoked":[{{"repo":"ez2app/gone","commit":"*","reason":"下架","at":"2026-11-28"}}]}}"#
        ))
        .unwrap()
    }

    /// DECISION r2 / T5: the list that ships is read whole and is the one whose sum is in the
    /// code (a list changed without this file changing fails here).
    #[test]
    fn the_shipped_list_is_the_one_reviewed() {
        let sum: String = Sha256::digest(SHIPPED.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(sum, PICKS_SHA256, "reason: list_changed_without_its_sum");
        let p = shipped().unwrap();
        assert!(p.tag_names.len() >= 4);
        let v = list(p, &Map::new(), "zh-TW", NOW);
        assert_eq!(v["source"], "shipped");
        assert_eq!(v["mine"], json!([]));
    }

    /// IFACE r1 §3: the list leaves a revoked pick out and carries the owner's own rating and
    /// tags; a rating is 1–5 or taken away, a short review is plain text of at most 280.
    #[test]
    fn a_rating_and_tags_are_the_owners_own_and_checked() {
        let t = tmp();
        let store = store_of(&t.0);
        let l = a_list();
        let v = list(&l, &Map::new(), "en", NOW);
        let ids: Vec<&str> = v["builtin"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["ez2app/demo"], "reason: revoked_pick_listed");
        assert_eq!(v["builtin"][0]["stale"], false);

        let body = json!({"kind": "tool", "id": "ez2app/demo", "stars": 4, "note": "好用"});
        let r = rate(&store, &body, &l, NOW).unwrap();
        assert_eq!(r["my_rating"]["stars"], 4);
        assert_eq!(r["my_rating"]["at"], "2026-11-28");
        let tagged = json!({"kind": "skill", "id": "push-chain", "my_tags": ["工作", "git"]});
        tag(&store, &tagged, &l).unwrap();
        let mine = mine_of(&t.0);
        let v = list(&l, &mine, "en", NOW);
        assert_eq!(v["builtin"][0]["my_rating"]["note"], "好用");
        let mut skill = json!({"kind": "skill", "id": "push-chain"});
        add_mine(&mut skill, &mine);
        assert_eq!(skill["my_tags"], json!(["工作", "git"]));

        let e = |b: Value| rate(&store, &b, &l, NOW).unwrap_err().1;
        assert_eq!(
            e(json!({"kind": "tool", "id": "ez2app/demo", "stars": 6})),
            "bad_stars"
        );
        assert_eq!(
            e(json!({"kind": "tool", "id": "ez2app/demo", "stars": 0})),
            "bad_stars"
        );
        assert_eq!(
            e(json!({"kind": "tool", "id": "ez2app/gone", "stars": 3})),
            "not_found"
        );
        assert_eq!(
            e(json!({"kind": "tool", "id": "x/y", "stars": 3})),
            "not_found"
        );
        assert_eq!(
            e(json!({"kind": "app", "id": "a", "stars": 3})),
            "not_found"
        );
        assert_eq!(
            e(json!({"kind": "skill", "id": "../x", "stars": 3})),
            "not_found"
        );
        let long = "字".repeat(picks::NOTE_MAX + 1);
        assert_eq!(
            e(json!({"kind": "skill", "id": "s", "stars": 3, "note": long})),
            "text_too_long"
        );
        assert_eq!(
            e(json!({"kind": "skill", "id": "s", "stars": 3, "note": "a\u{202e}b"})),
            "bad_chars"
        );
        let gone = rate(
            &store,
            &json!({"kind": "tool", "id": "ez2app/demo", "stars": null}),
            &l,
            NOW,
        )
        .unwrap();
        assert_eq!(gone["my_rating"], Value::Null);
        assert!(
            mine_of(&t.0)["ratings"].get("tool/ez2app/demo").is_none(),
            "reason: rating_kept"
        );
        let many: Vec<String> = (0..=picks::MY_TAGS_MAX).map(|i| format!("t{i}")).collect();
        let e = tag(
            &store,
            &json!({"kind": "skill", "id": "s", "my_tags": many}),
            &l,
        )
        .unwrap_err();
        assert_eq!(e.1, "too_many_tags");
    }

    /// The owner's file past its cap, or a link, is not read and not written.
    #[test]
    fn the_owners_file_past_its_cap_or_a_link_is_not_read() {
        let t = tmp();
        let store = store_of(&t.0);
        std::fs::create_dir_all(&store).unwrap();
        let big = format!("{{\"x\":\"{}\"}}", "a".repeat(MAX_STORE as usize));
        std::fs::write(store.join(STORE), big).unwrap();
        let l = a_list();
        let body = json!({"kind": "skill", "id": "s", "stars": 3});
        assert_eq!(rate(&store, &body, &l, NOW).unwrap_err().1, "picks_full");
        assert!(mine_of(&t.0).is_empty());
    }
}
