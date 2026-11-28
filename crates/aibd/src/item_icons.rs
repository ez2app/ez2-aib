//! An item's own SVG icon, shown only after the owner's fingerprint (Andy 09:3x「svg 要跳驗證才
//! 可用」; DECISION-itemcard-council-ebab8-1128 §十一; 3e53b PRE-READ-item-card-git-skill r5).
//!
//! - The file is `icon.svg` in the item's own folder (a folder plugin, a skill). It is checked
//!   by [`aib_plugin::svg::check`], never rewritten (M9).
//! - Until the owner says yes, the card carries `icon_svg_pending` (its sha and size, no bytes)
//!   and the page draws the built-in icon or the first letter (IC11).
//! - The yes is bound to the item (kind + source + id) and the file's whole sha256 (L11): a byte
//!   changed, or the same drawing in another item, is not shown (IC12, IC13). The page asks only
//!   when the owner presses that item's button (L10), and shows the picture first (the 202's
//!   `preview`).
//! - Once said, the card carries `icon_data`: the file's own bytes as base64, made here, for
//!   `<img src="data:image/svg+xml;base64,…">` only (M8). aibd serves no image/svg+xml route.
//!
//! The fingerprint is the owner's "show it", not the wall: the wall is that it is only ever an
//! `<img>` (r5).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::api::AppState;
use crate::owner_ok::{Ask, Asked};

pub const APPROVE: &str = "item_icon_approve";
pub const OP: &str = "item.icon_approve";
/// The icon file in an item's folder.
pub const FILE: &str = "icon.svg";
const STORE: &str = "approved.json";
/// The most of `approved.json` read (3e53b REVIEW-itemicon N2): past it nothing is taken as said.
pub const MAX_STORE: u64 = 1024 * 1024;
const NOT_APPROVED: &str = "owner_check_not_approved";

type Fail = (StatusCode, &'static str);

/// `<aib home>/state/item-icons`: who said yes to which drawing.
pub fn store_of(aib_home: &Path) -> PathBuf {
    aib_home.join("state").join("item-icons")
}

/// The item a drawing belongs to (L11): its kind, where it comes from, its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: aib_plugin::card::Kind,
    /// `local` (a folder on this computer); a downloaded one will say where from.
    pub source: &'static str,
    pub id: String,
}

fn sha_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// The icon file's bytes: `None` when there is none, `Err` when it is a link, not a plain file,
/// or too big (read to one past the cap, never more).
fn read_icon(folder: &Path) -> Option<Result<Vec<u8>, String>> {
    let p = folder.join(FILE);
    let meta = std::fs::symlink_metadata(&p).ok()?;
    if !meta.file_type().is_file() {
        return Some(Err("not_a_file".into()));
    }
    let mut out = Vec::new();
    let got = std::fs::File::open(&p).and_then(|f| {
        f.take(aib_plugin::svg::MAX_BYTES as u64 + 1)
            .read_to_end(&mut out)
    });
    if got.is_err() {
        return Some(Err("read".into()));
    }
    Some(aib_plugin::svg::check(&out).map(|()| out))
}

fn load(store: &Path) -> Result<Vec<Value>, Fail> {
    if std::fs::symlink_metadata(store).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err((StatusCode::CONFLICT, "icons_link"));
    }
    let mut b = Vec::new();
    let got = std::fs::File::open(store.join(STORE))
        .and_then(|f| f.take(MAX_STORE + 1).read_to_end(&mut b));
    match got {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err((StatusCode::CONFLICT, "icons_index")),
        Ok(n) if n as u64 > MAX_STORE => Err((StatusCode::CONFLICT, "icons_full")),
        Ok(_) => serde_json::from_slice::<Value>(&b)
            .ok()
            .and_then(|v| v["approved"].as_array().cloned())
            .ok_or((StatusCode::CONFLICT, "icons_index")),
    }
}

fn is_approved(list: &[Value], item: &Item, sha: &str) -> bool {
    list.iter().any(|a| {
        a["kind"] == item.kind.word()
            && a["source"] == item.source
            && a["id"] == item.id.as_str()
            && a["sha256"] == sha
    })
}

/// What the card says of the item's own icon: nothing (no file), `icon_svg_refused` (the reason),
/// `icon_svg_pending` (sha and size, no bytes), or `icon_data` once the owner said yes to these
/// very bytes for this very item.
pub fn card_fields(store: &Path, item: &Item, folder: &Path) -> Map<String, Value> {
    let mut m = Map::new();
    match read_icon(folder) {
        None => {}
        Some(Err(why)) => {
            m.insert("icon_svg_refused".into(), json!(why));
        }
        Some(Ok(bytes)) => {
            let sha = sha_hex(&bytes);
            if load(store).is_ok_and(|l| is_approved(&l, item, &sha)) {
                m.insert(
                    "icon_data".into(),
                    json!(base64::engine::general_purpose::STANDARD.encode(&bytes)),
                );
            } else {
                m.insert(
                    "icon_svg_pending".into(),
                    json!({"sha256": sha, "sha8": &sha[..8], "bytes": bytes.len()}),
                );
            }
        }
    }
    m
}

/// Adds [`card_fields`] to a card object.
pub fn add_to_card(card: &mut Value, store: &Path, item: &Item, folder: &Path) {
    if let Some(c) = card.as_object_mut() {
        c.extend(card_fields(store, item, folder));
    }
}

#[derive(Debug)]
pub enum Done {
    Asked {
        asked: Asked,
        item: Item,
        sha8: String,
        bytes: usize,
        /// The drawing for the page's `<img>` before the fingerprint (L11: the owner looks at
        /// the picture, not at the sha).
        preview: String,
    },
    Approved {
        item: Item,
        sha8: String,
    },
    Nothing {
        reason: &'static str,
    },
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn save(store: &Path, list: Vec<Value>) -> Result<(), Fail> {
    let io = |_| (StatusCode::INTERNAL_SERVER_ERROR, "write");
    std::fs::create_dir_all(store).map_err(io)?;
    let tmp = store.join(format!("{STORE}.tmp"));
    let text = serde_json::to_vec_pretty(&json!({"approved": list})).unwrap_or_default();
    std::fs::write(&tmp, text).map_err(io)?;
    std::fs::rename(&tmp, store.join(STORE)).map_err(io)
}

/// `item_icon_approve`: `{item, folder}` from the caller (it read `kind` / `id` and checked the
/// name); the body's `sha256` (from `icon_svg_pending`) when given must be the file's now. The
/// ask carries the item and the whole sha, so a ticket for one item does not do for another
/// (IC14); at the press the file is read again and must still be that sha.
pub fn approve(
    store: &Path,
    item: Item,
    folder: &Path,
    body: &Value,
    by: &str,
    ask: impl FnOnce(&Ask) -> Asked,
    approved: impl FnOnce(&str, &Ask) -> bool,
) -> Result<Done, Fail> {
    let bytes = match read_icon(folder) {
        None => return Err((StatusCode::NOT_FOUND, "no_icon")),
        Some(Err(_)) => return Err((StatusCode::CONFLICT, "icon_refused")),
        Some(Ok(b)) => b,
    };
    let sha = sha_hex(&bytes);
    if body["sha256"].as_str().is_some_and(|s| s != sha) {
        return Err((StatusCode::CONFLICT, "changed"));
    }
    let list = load(store)?;
    // AUDIT-empty-finger §五 1: said already ⇒ nothing asked
    if is_approved(&list, &item, &sha) {
        return Ok(Done::Nothing { reason: "already" });
    }
    let s8 = sha[..8].to_owned();
    let a = Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: format!(
            "{} {} · 自帶圖示 {s8} · {} 位元組",
            item.kind.word(),
            item.id,
            bytes.len()
        ),
        params: serde_json::to_vec(&json!({"kind": item.kind.word(), "source": item.source,
            "id": item.id, "sha256": sha, "sha8": s8, "bytes": bytes.len()}))
        .unwrap_or_default(),
        by: by.to_owned(),
    };
    let Some(ticket) = body["ticket"].as_str() else {
        return Ok(Done::Asked {
            asked: ask(&a),
            preview: base64::engine::general_purpose::STANDARD.encode(&bytes),
            item,
            sha8: s8,
            bytes: bytes.len(),
        });
    };
    if !approved(ticket, &a) {
        return Err((StatusCode::FORBIDDEN, NOT_APPROVED));
    }
    // the yes replaces an older one for the same item (a changed drawing is asked again)
    let mut list: Vec<Value> = list
        .into_iter()
        .filter(|x| {
            !(x["kind"] == item.kind.word()
                && x["source"] == item.source
                && x["id"] == item.id.as_str())
        })
        .collect();
    list.push(
        json!({"kind": item.kind.word(), "source": item.source, "id": item.id,
        "sha256": sha, "at": crate::item_versions::now()}),
    );
    save(store, list)?;
    Ok(Done::Approved { item, sha8: s8 })
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    (status, Json(json!({"ok": false, "reason": reason}))).into_response()
}

/// The 202 of an ask. N8: the drawing is not on the fingerprint card (`shown`); it is the
/// separate `preview` for the page's own `<img>`.
fn asked_json(t: &str, item: &Item, sha8: &str, bytes: usize, preview: &str) -> Value {
    let shown = json!([
        {"k": "種類", "v": item.kind.word()},
        {"k": "名稱", "v": item.id},
        {"k": "自帶圖示", "v": sha8, "up": true},
        {"k": "大小", "v": format!("{bytes} 位元組")},
        {"k": "", "v": "只當圖片顯示(不會執行裡面的東西)"},
    ]);
    json!({"done": false, "ticket": t, "reason": "owner_check_pending",
        "kind": item.kind.word(), "id": item.id, "sha8": sha8, "hash8": sha8, "bytes": bytes,
        "preview": preview, "shown": shown})
}

/// Which item the body names, and its folder: a folder plugin or a skill (themes are files in
/// AIB's own folder, so not yet).
fn item_of(body: &Value) -> Result<(Item, PathBuf, PathBuf), Fail> {
    let id = body["id"]
        .as_str()
        .ok_or((StatusCode::BAD_REQUEST, "id"))?
        .to_owned();
    match body["kind"].as_str() {
        Some("skill") => {
            if !crate::skills_page::name_ok(&id) {
                return Err((StatusCode::BAD_REQUEST, "id"));
            }
            let home = crate::skills_page::home().ok_or((StatusCode::NOT_FOUND, "no_folder"))?;
            let r = crate::skills_page::roots(&home).map_err(|w| (StatusCode::CONFLICT, w))?;
            let folder = r.source.join(&id);
            Ok((
                Item {
                    kind: aib_plugin::card::Kind::Skill,
                    source: "local",
                    id,
                },
                folder,
                r.icons,
            ))
        }
        Some("plugin") => {
            if !aib_plugin::name_ok(&id) {
                return Err((StatusCode::BAD_REQUEST, "id"));
            }
            let home =
                crate::plugins_page::home_now().ok_or((StatusCode::NOT_FOUND, "no_folder"))?;
            let folder = aib_plugin::plugins_dir(&home).join(&id);
            Ok((
                Item {
                    kind: aib_plugin::card::Kind::Plugin,
                    source: "local",
                    id,
                },
                folder,
                store_of(&home),
            ))
        }
        _ => Err((StatusCode::BAD_REQUEST, "kind")),
    }
}

pub async fn page_act(_st: AppState, body: Value, by: String) -> Response {
    let (item, folder, store) = match item_of(&body) {
        Ok(x) => x,
        Err((s, w)) => return refuse(s, w),
    };
    let done = {
        let _l = lock();
        approve(
            &store,
            item,
            &folder,
            &body,
            &by,
            crate::owner_ok::ask,
            crate::owner_ok::approved_for,
        )
    };
    match done {
        Ok(Done::Asked {
            asked: Asked::Ticket(t),
            item,
            sha8,
            bytes,
            preview,
        }) => (
            StatusCode::ACCEPTED,
            Json(asked_json(&t, &item, &sha8, bytes, &preview)),
        )
            .into_response(),
        Ok(Done::Asked {
            asked: Asked::Unavailable(why),
            ..
        }) => {
            let mut v = crate::owner_ok::refusal(why);
            v["request_id"] = json!(crate::guard::request_id());
            (StatusCode::FORBIDDEN, Json(v)).into_response()
        }
        Ok(Done::Approved { item, sha8 }) => Json(json!({"done": true, "kind": item.kind.word(),
            "id": item.id, "sha8": sha8}))
        .into_response(),
        Ok(Done::Nothing { reason }) => {
            Json(json!({"done": true, "nothing": true, "reason": reason})).into_response()
        }
        Err((_, NOT_APPROVED)) => crate::repos::not_approved(),
        Err((s, w)) => refuse(s, w),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/></svg>"#;
    const BY: &str = "page:test";

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tmp() -> Tmp {
        let p = std::env::temp_dir().join(crate::sessions::new_id("icons_").unwrap());
        std::fs::create_dir_all(p.join("a")).unwrap();
        std::fs::create_dir_all(p.join("b")).unwrap();
        Tmp(p)
    }

    fn item(id: &str) -> Item {
        Item {
            kind: aib_plugin::card::Kind::Skill,
            source: "local",
            id: id.into(),
        }
    }

    /// Asks, keeps the ask, and says yes to the same ask only (as owner_ok does: the params).
    fn yes(t: &Tmp, id: &str, body: &Value) -> Result<Done, Fail> {
        let seen: Mutex<Option<Vec<u8>>> = Mutex::new(None);
        let d = approve(
            &t.0.join("store"),
            item(id),
            &t.0.join(id),
            body,
            BY,
            |a| {
                *seen.lock().unwrap() = Some(a.params.clone());
                Asked::Ticket("t_1".into())
            },
            |_, _| unreachable!(),
        )?;
        let Done::Asked { .. } = d else { return Ok(d) };
        let want = seen.lock().unwrap().clone();
        let mut b = body.clone();
        b["ticket"] = json!("t_1");
        approve(
            &t.0.join("store"),
            item(id),
            &t.0.join(id),
            &b,
            BY,
            |_| unreachable!(),
            |_, a| Some(a.params.clone()) == want,
        )
    }

    fn fields(t: &Tmp, id: &str) -> Map<String, Value> {
        card_fields(&t.0.join("store"), &item(id), &t.0.join(id))
    }

    /// r5 IC10 IC11 IC12: not said ⇒ no bytes; said ⇒ the file's own bytes; a byte changed ⇒
    /// not said again.
    #[test]
    fn an_icon_is_shown_only_once_said_and_as_its_own_bytes() {
        let t = tmp();
        assert!(fields(&t, "a").is_empty(), "reason: no_file_but_said");
        std::fs::write(t.0.join("a").join(FILE), SVG).unwrap();
        let f = fields(&t, "a");
        assert!(f.get("icon_data").is_none(), "reason: shown_before_said");
        assert_eq!(f["icon_svg_pending"]["bytes"], SVG.len());
        let d = yes(&t, "a", &json!({})).unwrap();
        assert!(matches!(d, Done::Approved { .. }), "{d:?}");
        let f = fields(&t, "a");
        let shown = base64::engine::general_purpose::STANDARD
            .decode(f["icon_data"].as_str().unwrap())
            .unwrap();
        assert_eq!(shown, SVG.as_bytes(), "reason: shown_bytes_rewritten");
        assert!(f.get("icon_svg_pending").is_none());
        // said already ⇒ nothing asked
        let again = approve(
            &t.0.join("store"),
            item("a"),
            &t.0.join("a"),
            &json!({}),
            BY,
            |_| panic!("reason: asked_again"),
            |_, _| unreachable!(),
        )
        .unwrap();
        assert!(
            matches!(again, Done::Nothing { reason: "already" }),
            "{again:?}"
        );
        std::fs::write(t.0.join("a").join(FILE), SVG.replace("r=\"9\"", "r=\"8\"")).unwrap();
        let f = fields(&t, "a");
        assert!(f.get("icon_data").is_none(), "reason: changed_but_shown");
        assert!(f.get("icon_svg_pending").is_some());
    }

    /// r5 IC13 IC14: the same drawing in another item is not said; a ticket for one item does
    /// not do for another; a refused drawing is never asked for.
    #[test]
    fn a_yes_is_for_that_item_and_that_drawing_only() {
        let t = tmp();
        std::fs::write(t.0.join("a").join(FILE), SVG).unwrap();
        std::fs::write(t.0.join("b").join(FILE), SVG).unwrap();
        yes(&t, "a", &json!({})).unwrap();
        assert!(
            fields(&t, "b").get("icon_data").is_none(),
            "reason: copied_drawing_shown"
        );
        // the ticket asked for a, pressed for b
        let seen: Mutex<Option<Vec<u8>>> = Mutex::new(None);
        std::fs::write(t.0.join("a").join(FILE), SVG.replace("9", "7")).unwrap();
        approve(
            &t.0.join("store"),
            item("a"),
            &t.0.join("a"),
            &json!({}),
            BY,
            |a| {
                *seen.lock().unwrap() = Some(a.params.clone());
                Asked::Ticket("t_a".into())
            },
            |_, _| unreachable!(),
        )
        .unwrap();
        let want = seen.lock().unwrap().clone();
        let e = approve(
            &t.0.join("store"),
            item("b"),
            &t.0.join("b"),
            &json!({"ticket": "t_a"}),
            BY,
            |_| unreachable!(),
            |_, a| Some(a.params.clone()) == want,
        )
        .unwrap_err();
        assert_eq!(e, (StatusCode::FORBIDDEN, NOT_APPROVED));
        // the page's sha is not the file's now
        let e = yes(&t, "b", &json!({"sha256": "0".repeat(64)})).unwrap_err();
        assert_eq!(e, (StatusCode::CONFLICT, "changed"));
        // a drawing that is not plain is never asked for, and the card says why
        std::fs::write(
            t.0.join("b").join(FILE),
            SVG.replace("<circle", "<script/><circle"),
        )
        .unwrap();
        assert_eq!(fields(&t, "b")["icon_svg_refused"], "element:script");
        let e = approve(
            &t.0.join("store"),
            item("b"),
            &t.0.join("b"),
            &json!({}),
            BY,
            |_| panic!("reason: refused_drawing_asked"),
            |_, _| unreachable!(),
        )
        .unwrap_err();
        assert_eq!(e, (StatusCode::CONFLICT, "icon_refused"));
    }

    /// N8: the fingerprint card's rows carry no picture; the picture is only the preview.
    #[test]
    fn the_fingerprint_card_carries_no_picture() {
        let j = asked_json("t", &item("a"), "abcd1234", 10, "PHN2Zz4=");
        assert_eq!(j["preview"], "PHN2Zz4=");
        assert!(
            !j["shown"].to_string().contains("PHN2Zz4="),
            "reason: picture_on_card"
        );
    }

    /// 3e53b REVIEW-itemicon N2: a yes list past 1 MB is not read, so nothing in it is shown.
    #[test]
    fn a_yes_list_past_its_cap_is_not_read() {
        let t = tmp();
        std::fs::write(t.0.join("a").join(FILE), SVG).unwrap();
        yes(&t, "a", &json!({})).unwrap();
        assert!(fields(&t, "a").get("icon_data").is_some());
        let store = t.0.join("store").join(STORE);
        let mut text = std::fs::read_to_string(&store).unwrap();
        let pad = " ".repeat(MAX_STORE as usize - text.len() + 1);
        text.push_str(&pad);
        std::fs::write(&store, text).unwrap();
        assert!(
            fields(&t, "a").get("icon_data").is_none(),
            "reason: read_past_cap"
        );
        assert_eq!(
            load(&t.0.join("store")).unwrap_err(),
            (StatusCode::CONFLICT, "icons_full")
        );
    }
}
