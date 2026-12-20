//! `POST /api/v1/act` for the person's category folders of the project and AI pickers
//! (DESIGN-分類夾正式版-9ad07-1215 r2, two reviews passed; the notes to code by in
//! DESIGN-分類夾正式版-9ad07-1215-r2-寫碼附記). The tree is kept by `aib_store::nav_folders` in the
//! message library; this module checks what a page sent, holds the idempotency key, writes, then
//! journals one `nav_folders.changed` event.
//!
//! The folders and the events are two files with no transaction between them (18992 M2, afb95
//! L1): the folders are written first, the event after as best it can (`journaled`), the key
//! finished last. A page reads the tree again whenever its stream comes back or its tab comes to
//! the front, so an event lost in between is made up; a key left in progress is answered
//! `idempotency_conflict`, and the page reads the tree before it tries again with a new key.
//!
//! Built-in page only (18992 M3, afb95 L2): a seat's token gets 403 `page_only` (in
//! `seat_input`), a user folder page 403 `folder_built_in_page_only`. Names are the person's
//! own words: never logged, never in an event.

use crate::api::AppState;
use crate::guard::{request_id, Caller};
use aib_store::{IdemClaim, NavChange, NavTree, NavWrite, NewEvent, Place};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

pub const GET: &str = "folders_get";
pub const ADD: &str = "folder_add";
pub const SET: &str = "folder_set";
pub const DEL: &str = "folder_del";
pub const RESTORE: &str = "folder_restore";
pub const PUT: &str = "folder_put";

/// Every act of this module.
pub const ACTS: [&str; 6] = [GET, ADD, SET, DEL, RESTORE, PUT];

/// A folder's name, in characters, after the ends are trimmed.
pub const NAME_MAX: usize = 40;
/// An item key (a project's id field, a persona's uid), in characters.
pub const KEY_MAX: usize = 128;

/// The body is one of this module's acts.
pub fn is_act(body: &Value) -> bool {
    body.get("type")
        .and_then(Value::as_str)
        .is_some_and(|t| ACTS.contains(&t))
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

/// A format character (Unicode general category Cf: zero-width, bidi controls and the like),
/// or a line / paragraph separator. None of them belongs in a folder's name (afb95 M1): they
/// hide text or turn it around on the page.
pub fn is_hidden_char(c: char) -> bool {
    matches!(c as u32,
        0x00AD
        | 0x0600..=0x0605
        | 0x061C
        | 0x06DD
        | 0x070F
        | 0x0890..=0x0891
        | 0x08E2
        | 0x180E
        | 0x200B..=0x200F
        | 0x2028..=0x202E
        | 0x2060..=0x2064
        | 0x2066..=0x206F
        | 0xFEFF
        | 0xFFF9..=0xFFFB
        | 0x110BD
        | 0x110CD
        | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A
        | 0xE0001
        | 0xE0020..=0xE007F)
}

/// A folder's name as kept: the ends trimmed, 1–[`NAME_MAX`] characters, no control or hidden
/// character. The page sends it in NFC (`String.prototype.normalize`); aibd has no Unicode
/// tables to compose it again, so it keeps what came (待審: a crate for NFC on this side).
pub fn name_of(v: Option<&Value>) -> Result<String, &'static str> {
    let s = v.and_then(Value::as_str).ok_or("folder_name_bad")?.trim();
    let n = s.chars().count();
    if n == 0 || n > NAME_MAX || s.chars().any(|c| c.is_control() || is_hidden_char(c)) {
        return Err("folder_name_bad");
    }
    Ok(s.to_owned())
}

/// A folder id as aibd made it: 1–64 of `A-Za-z0-9_.:-`.
fn folder_id_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b':' | b'-'))
}

/// An item key: 1–[`KEY_MAX`] characters, no control or hidden character, not only spaces; a
/// project's key has no `/` or `\` until its id field is settled (afb95 r2 N2: never a path).
pub fn item_key_ok(tab: &str, s: &str) -> bool {
    let n = s.chars().count();
    (1..=KEY_MAX).contains(&n)
        && !s.trim().is_empty()
        && !s.chars().any(|c| c.is_control() || is_hidden_char(c))
        && !(tab == "proj" && s.contains(['/', '\\']))
}

/// What a page asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Get {
        tab: String,
    },
    Write {
        tab: String,
        if_rev: i64,
        change: NavChange,
    },
}

type Bad = (&'static str, String);

fn bad(code: &'static str, m: impl Into<String>) -> Bad {
    (code, m.into())
}

/// `after` absent: the end (`None` for an item: it stays where it is in its folder); `null`:
/// the first; a string: right after that sibling.
fn place_of(o: &Map<String, Value>) -> Result<Option<Place>, Bad> {
    match o.get("after") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(Place::First)),
        Some(Value::String(s)) if !s.is_empty() && s.chars().count() <= KEY_MAX => {
            Ok(Some(Place::After(s.clone())))
        }
        Some(_) => Err(bad("folder_place_bad", "after is null or a sibling's id")),
    }
}

/// `parent_id` / `folder_id` that may be null (the top / not in a folder).
fn opt_folder(o: &Map<String, Value>, k: &str) -> Result<Option<String>, Bad> {
    match o.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if folder_id_ok(s) => Ok(Some(s.clone())),
        Some(_) => Err(bad(
            "folder_not_found",
            format!("{k} is null or a folder id"),
        )),
    }
}

fn need_folder(o: &Map<String, Value>) -> Result<String, Bad> {
    opt_folder(o, "folder_id")?.ok_or_else(|| bad("folder_not_found", "folder_id is needed"))
}

/// Read a body; any key the act does not take is refused (R29). `new_id` names a new folder.
pub fn parse(body: &Value, new_id: impl FnOnce() -> String) -> Result<Ask, Bad> {
    let o = body
        .as_object()
        .ok_or_else(|| bad("invalid_request", "body must be a JSON object"))?;
    let kind = o.get("type").and_then(Value::as_str).unwrap_or("");
    let takes: &[&str] = match kind {
        GET => &["type", "tab"],
        ADD => &[
            "type",
            "tab",
            "if_rev",
            "idempotency_key",
            "parent_id",
            "name",
            "after",
        ],
        SET => &[
            "type",
            "tab",
            "if_rev",
            "idempotency_key",
            "folder_id",
            "name",
            "pinned",
            "parent_id",
            "after",
        ],
        DEL | RESTORE => &["type", "tab", "if_rev", "idempotency_key", "folder_id"],
        PUT => &[
            "type",
            "tab",
            "if_rev",
            "idempotency_key",
            "item_key",
            "folder_id",
            "after",
            "pinned",
        ],
        _ => return Err(bad("unknown_act_type", "not a folder act")),
    };
    if let Some(k) = o.keys().find(|k| !takes.contains(&k.as_str())) {
        return Err(bad("unknown_field", format!("{kind} does not take {k}")));
    }
    let tab = match o.get("tab").and_then(Value::as_str) {
        Some(t) if aib_store::nav_folders::TABS.contains(&t) => t.to_owned(),
        _ => return Err(bad("folder_tab", "tab is proj or ai")),
    };
    if kind == GET {
        return Ok(Ask::Get { tab });
    }
    let if_rev = o
        .get("if_rev")
        .and_then(Value::as_i64)
        .filter(|r| *r >= 0)
        .ok_or_else(|| bad("if_rev", "if_rev is the rev the page read"))?;
    // a null key would pass as no key at all (18992 code L1): a write names a string
    if !o.get("idempotency_key").is_some_and(Value::is_string) {
        return Err(bad(
            "idempotency_key",
            "every folder write has an idempotency_key",
        ));
    }
    let change = match kind {
        ADD => NavChange::Add {
            folder_id: new_id(),
            parent_id: opt_folder(o, "parent_id")?,
            name: name_of(o.get("name")).map_err(|c| bad(c, "the name is 1-40 characters"))?,
            place: place_of(o)?.unwrap_or(Place::End),
        },
        SET => {
            let folder_id = need_folder(o)?;
            let what = ["name", "pinned", "parent_id"]
                .iter()
                .filter(|k| o.contains_key(**k))
                .count();
            if what != 1 || (o.contains_key("after") && !o.contains_key("parent_id")) {
                return Err(bad(
                    "folder_set_one",
                    "folder_set changes one of name, pinned, or parent_id (with after)",
                ));
            }
            if o.contains_key("name") {
                NavChange::Rename {
                    folder_id,
                    name: name_of(o.get("name"))
                        .map_err(|c| bad(c, "the name is 1-40 characters"))?,
                }
            } else if let Some(p) = o.get("pinned") {
                NavChange::Pin {
                    folder_id,
                    pinned: p
                        .as_bool()
                        .ok_or_else(|| bad("invalid_request", "pinned is true or false"))?,
                }
            } else {
                NavChange::Move {
                    folder_id,
                    parent_id: opt_folder(o, "parent_id")?,
                    place: place_of(o)?.unwrap_or(Place::End),
                }
            }
        }
        DEL => NavChange::Delete {
            folder_id: need_folder(o)?,
        },
        RESTORE => NavChange::Restore {
            folder_id: need_folder(o)?,
        },
        _ => {
            // PUT (the match on `kind` above lets no other type through)
            let item_key = match o.get("item_key").and_then(Value::as_str) {
                Some(k) if item_key_ok(&tab, k) => k.to_owned(),
                _ => {
                    return Err(bad(
                        "folder_item_bad",
                        "item_key is a project's id or a persona's uid",
                    ))
                }
            };
            if !o.contains_key("folder_id") {
                return Err(bad("folder_not_found", "folder_id is a folder id or null"));
            }
            let pinned = match o.get("pinned") {
                None => None,
                Some(Value::Bool(b)) => Some(*b),
                Some(_) => return Err(bad("invalid_request", "pinned is true or false")),
            };
            NavChange::Put {
                item_key,
                folder_id: opt_folder(o, "folder_id")?,
                place: place_of(o)?,
                pinned,
            }
        }
    };
    Ok(Ask::Write {
        tab,
        if_rev,
        change,
    })
}

/// The HTTP status of a refusal word from the store.
pub fn status_of(why: &str) -> StatusCode {
    match why {
        "folder_not_found" => StatusCode::NOT_FOUND,
        "folder_exists" | "folder_not_deleted" => StatusCode::CONFLICT,
        _ => StatusCode::BAD_REQUEST,
    }
}

pub fn tree_body(t: &NavTree) -> Value {
    json!({
        "tab": t.tab,
        "rev": t.rev,
        "folders": t.folders.iter().map(|f| json!({
            "folder_id": f.folder_id,
            "parent_id": f.parent_id,
            "name": f.name,
            "ord": f.ord,
            "pinned": f.pinned,
        })).collect::<Vec<_>>(),
        "items": t.items.iter().map(|i| json!({
            "item_key": i.item_key,
            "folder_id": i.folder_id,
            "ord": i.ord,
            "pinned": i.pinned,
        })).collect::<Vec<_>>(),
    })
}

fn now_epoch() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// The event a done write journals: the page and its new rev, never a name.
pub fn event_of(tab: &str, rev: i64, by: &str) -> Option<NewEvent> {
    let id = crate::sessions::new_id("ev_").ok()?;
    Some(NewEvent {
        event_id: id.clone(),
        aggregate_type: "nav_folders".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: "nav_folders.changed".into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload: json!({ "tab": tab, "rev": rev, "by": by }),
    })
}

enum Fail {
    Refused(StatusCode, &'static str, String, Option<i64>),
    Internal,
}

/// `POST /api/v1/act` folder acts, from the built-in page (the caller checks that).
pub async fn act(st: AppState, c: Caller, body: Value) -> Response {
    let ask = match parse(&body, || crate::sessions::new_id("nf_").unwrap_or_default()) {
        Ok(a) => a,
        Err((code, msg)) => return refuse(StatusCode::BAD_REQUEST, code, &msg),
    };
    if let Ask::Write {
        change: NavChange::Add { folder_id, .. },
        ..
    } = &ask
    {
        if folder_id.is_empty() {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "no id for the folder",
            );
        }
    }
    let by = crate::contacts_api::page_key(&c).unwrap_or_else(|| "page".into());
    let idem = match crate::nodes::idem_of(&body, &by) {
        Ok(k) => k,
        Err(m) => return refuse(StatusCode::BAD_REQUEST, "idempotency_key", &m),
    };
    let done = tokio::task::spawn_blocking(move || -> Result<Value, Fail> {
        let (tab, if_rev, change) = match ask {
            Ask::Get { tab } => {
                return st
                    .messages
                    .nav_folders(&tab)
                    .map(|t| tree_body(&t))
                    .map_err(|_| Fail::Internal)
            }
            Ask::Write { tab, if_rev, change } => (tab, if_rev, change),
        };
        if let Some(k) = &idem {
            match st.store.idem_claim(k, &crate::sessions::now_rfc3339()) {
                Ok(IdemClaim::Fresh) => {}
                Ok(IdemClaim::Replay { response, .. }) => {
                    let mut again = response;
                    again["replayed"] = json!(true);
                    return Ok(again);
                }
                Ok(IdemClaim::Conflict) => {
                    return Err(Fail::Refused(
                        StatusCode::CONFLICT,
                        "idempotency_conflict",
                        "this idempotency_key was used for a different write".into(),
                        None,
                    ))
                }
                Ok(IdemClaim::InProgress) => {
                    return Err(Fail::Refused(
                        StatusCode::CONFLICT,
                        "idempotency_conflict",
                        "a write with this idempotency_key is still running, or aibd stopped in the middle of it: read the folders, then use a new key".into(),
                        None,
                    ))
                }
                Err(_) => return Err(Fail::Internal),
            }
        }
        let new_id = match &change {
            NavChange::Add { folder_id, .. } => Some(folder_id.clone()),
            _ => None,
        };
        let wrote = match st.messages.nav_folders_change(
            &tab,
            if_rev,
            change,
            now_epoch(),
            &crate::sessions::now_rfc3339(),
            // which projects and personas exist is not read here yet: every row counts as
            // existing and none is cleared (design §1; the lists come with the pickers)
            None,
        ) {
            Ok(NavWrite::Done { rev }) => {
                let journaled = event_of(&tab, rev, &by).is_some_and(|ev| st.store.append(vec![ev]).is_ok());
                let mut out = json!({ "tab": tab, "rev": rev, "journaled": journaled });
                if let Some(id) = new_id {
                    out["folder_id"] = json!(id);
                }
                Ok(out)
            }
            Ok(NavWrite::Stale { rev }) => Err(Fail::Refused(
                StatusCode::CONFLICT,
                "folder_rev_changed",
                format!("the folders are at rev {rev} now; read them again"),
                Some(rev),
            )),
            Ok(NavWrite::Refused(why)) => Err(Fail::Refused(status_of(why), why, "not written".into(), None)),
            Err(_) => Err(Fail::Internal),
        };
        // a done write keeps the key with its answer; a refused one gives it back
        if let Some(k) = &idem {
            let kept = match &wrote {
                Ok(v) => st.store.idem_finish(k, 200, v).is_ok(),
                Err(_) => st.store.idem_release(k).is_ok(),
            };
            if !kept {
                tracing::error!("folder act: the idempotency key was not finished; it stays claimed");
            }
        }
        wrote
    })
    .await;
    match done {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(Fail::Refused(s, code, m, rev))) => {
            let mut b = json!({ "code": code, "message": m, "request_id": request_id() });
            if let Some(r) = rev {
                b["rev"] = json!(r);
            }
            (s, Json(b)).into_response()
        }
        Ok(Err(Fail::Internal)) | Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "the folders were not read or written; see the log",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: Value) -> Result<Ask, &'static str> {
        parse(&v, || "nf_new".into()).map_err(|(c, _)| c)
    }

    fn w(extra: Value) -> Value {
        let mut b = json!({"tab": "ai", "if_rev": 0, "idempotency_key": "k1"});
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    }

    /// Design 4: a key the act does not take is refused (R29), for every act.
    #[test]
    fn a_key_the_act_does_not_take_is_refused() {
        for t in ACTS {
            let b =
                json!({"type": t, "tab": "ai", "if_rev": 0, "idempotency_key": "k", "extra": 1});
            assert_eq!(p(b), Err("unknown_field"), "reason: unknown_key_taken {t}");
        }
    }

    /// Design 4: a name is 1-40 characters with the ends trimmed: 40 taken, 41 refused.
    #[test]
    fn a_name_of_forty_is_taken_and_forty_one_refused() {
        let ok = "分".repeat(40);
        assert_eq!(name_of(Some(&json!(format!("  {ok} ")))), Ok(ok.clone()));
        let long = "分".repeat(41);
        assert_eq!(
            name_of(Some(&json!(long))),
            Err("folder_name_bad"),
            "reason: long_name_taken"
        );
        assert_eq!(
            name_of(Some(&json!("   "))),
            Err("folder_name_bad"),
            "reason: empty_name_taken"
        );
    }

    /// afb95 M1: zero-width, bidi overrides and other hidden characters are refused.
    #[test]
    fn a_name_with_a_hidden_character_is_refused() {
        for c in [
            '\u{200B}',
            '\u{200D}',
            '\u{202E}',
            '\u{2066}',
            '\u{FEFF}',
            '\u{00AD}',
            '\u{2028}',
            '\u{E0041}',
            '\u{7}',
        ] {
            let n = format!("a{c}b");
            assert_eq!(
                name_of(Some(&json!(n))),
                Err("folder_name_bad"),
                "reason: hidden_taken {:04X}",
                c as u32
            );
        }
        assert!(
            name_of(Some(&json!("工作 ✓ 한국 日本"))).is_ok(),
            "reason: plain_refused"
        );
    }

    /// afb95 r2 N2: a project's key with a slash is refused until its id field is settled; a
    /// persona's uid is taken.
    #[test]
    fn a_project_key_with_a_slash_is_refused() {
        for k in ["a/b", "a\\b"] {
            let b = json!({"type": PUT, "tab": "proj", "if_rev": 0, "idempotency_key": "k", "item_key": k, "folder_id": null});
            assert_eq!(p(b), Err("folder_item_bad"), "reason: slash_taken {k}");
        }
        let b = json!({"type": PUT, "tab": "proj", "if_rev": 0, "idempotency_key": "k", "item_key": "proj_1", "folder_id": null});
        assert!(p(b).is_ok());
        let b = json!({"type": PUT, "tab": "ai", "if_rev": 0, "idempotency_key": "k", "item_key": "a/b", "folder_id": null});
        assert!(p(b).is_ok(), "reason: ai_key_refused");
    }

    /// Design 2: a write without its rev or its key is refused; a read needs neither.
    #[test]
    fn a_write_needs_its_rev_and_its_key() {
        assert!(p(json!({"type": GET, "tab": "ai"})).is_ok());
        assert_eq!(p(json!({"type": GET, "tab": "x"})), Err("folder_tab"));
        assert_eq!(
            p(json!({"type": DEL, "tab": "ai", "idempotency_key": "k", "folder_id": "nf_a"})),
            Err("if_rev")
        );
        assert_eq!(
            p(json!({"type": DEL, "tab": "ai", "if_rev": 0, "folder_id": "nf_a"})),
            Err("idempotency_key")
        );
        assert_eq!(
            p(
                json!({"type": DEL, "tab": "ai", "if_rev": 0, "idempotency_key": null, "folder_id": "nf_a"})
            ),
            Err("idempotency_key"),
            "reason: null_key_taken"
        );
    }

    /// folder_set changes one thing; after goes with parent_id.
    #[test]
    fn folder_set_changes_one_thing() {
        let set = |x: Value| {
            let mut b = w(json!({"type": SET, "folder_id": "nf_a"}));
            for (k, v) in x.as_object().unwrap() {
                b[k] = v.clone();
            }
            p(b)
        };
        assert!(matches!(
            set(json!({"name": "x"})),
            Ok(Ask::Write {
                change: NavChange::Rename { .. },
                ..
            })
        ));
        assert!(matches!(
            set(json!({"pinned": true})),
            Ok(Ask::Write {
                change: NavChange::Pin { pinned: true, .. },
                ..
            })
        ));
        assert!(matches!(
            set(json!({"parent_id": null, "after": null})),
            Ok(Ask::Write {
                change: NavChange::Move {
                    parent_id: None,
                    place: Place::First,
                    ..
                },
                ..
            })
        ));
        assert_eq!(
            set(json!({"name": "x", "pinned": true})),
            Err("folder_set_one")
        );
        assert_eq!(set(json!({"after": "nf_b"})), Err("folder_set_one"));
        assert_eq!(set(json!({})), Err("folder_set_one"));
    }

    /// A new folder gets aibd's id, never the page's.
    #[test]
    fn a_new_folder_gets_aibds_id() {
        let b = w(json!({"type": ADD, "name": "工作"}));
        match p(b) {
            Ok(Ask::Write {
                change:
                    NavChange::Add {
                        folder_id,
                        parent_id,
                        place,
                        ..
                    },
                ..
            }) => {
                assert_eq!(
                    (folder_id.as_str(), parent_id, place),
                    ("nf_new", None, Place::End)
                );
            }
            other => panic!("reason: add_not_read {other:?}"),
        }
        let b = w(json!({"type": ADD, "name": "x", "folder_id": "mine"}));
        assert_eq!(p(b), Err("unknown_field"), "reason: page_id_taken");
    }

    /// Design 3: the event says the page and its rev, never a name.
    #[test]
    fn the_event_says_the_page_and_its_rev_and_no_name() {
        let ev = event_of("ai", 7, "human:ab").expect("event");
        assert_eq!(ev.event_type, "nav_folders.changed");
        assert_eq!(ev.aggregate_type, "nav_folders");
        assert_eq!(ev.payload, json!({"tab": "ai", "rev": 7, "by": "human:ab"}));
    }

    /// Design 2: what the store refuses comes back with its status.
    #[test]
    fn a_refusal_has_its_status() {
        assert_eq!(status_of("folder_not_found"), StatusCode::NOT_FOUND);
        assert_eq!(status_of("folder_not_deleted"), StatusCode::CONFLICT);
        assert_eq!(status_of("folder_too_deep"), StatusCode::BAD_REQUEST);
    }
}
