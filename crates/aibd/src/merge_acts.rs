//! aibd §8 合併類似, slice 8b-3 (DESIGN-merge-6770f-1123.md r1; IFACE-merge-6770f-1123.md r3):
//! the five built-in-page acts `merge_find`, `merge_preview`, `merge_run`, `merge_log`,
//! `merge_undo`.
//!
//! - Every act is restricted to the built-in page of this pairing (`seat_input::act`).
//! - `merge_preview` fills defaults into a canonical `plan` and caches its `plan_sha` for 10 min.
//! - `merge_run` only accepts a cached, unchanged `plan_sha`; persona/brain merges require the
//!   owner's fingerprint (`owner_ok`) with the 12-hex `window_sha12` and no text truncation.
//! - Persona & brain seat switches write `seat_next` (`8b-2` applies at next open/revive);
//!   running seats are never mutated mid-flight.
//! - Every step records `before` and `planned_after` as `pending` before mutating, then `done`;
//!   failure or `merge_undo` rolls back in reverse via `merge_plan::back`.

use crate::api::AppState;
use crate::merge_cut;
use crate::merge_find::{self, Item};
use crate::merge_notes;
use crate::merge_plan::{self, StepState};
use crate::merge_seats;
use aib_store::registry_archive::{ArchivedItem, MergeBatch, MergeStep};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

pub const MERGE_FIND: &str = "merge_find";
pub const MERGE_PREVIEW: &str = "merge_preview";
pub const MERGE_RUN: &str = "merge_run";
pub const MERGE_LOG: &str = "merge_log";
pub const MERGE_UNDO: &str = "merge_undo";

pub const OP_PERSONA: &str = "merge.persona";
pub const OP_BRAIN: &str = "merge.brain";

const PLAN_TTL_SECS: u64 = 600;
const PLAN_CACHE_MAX: usize = 64;
const NAME_MAX_CHARS: usize = 20;
use crate::merge_notes::{
    scan as scan_brain_notes, NotesCheck, MAX_BYTES as NOTES_MAX_BYTES,
    MAX_FILES as NOTES_MAX_FILES,
};
use std::path::{Path, PathBuf};

#[derive(Clone)]
struct CachedPlan {
    #[allow(dead_code)]
    plan: Value,
    expires_at: u64,
}

static PLANS: OnceLock<Mutex<HashMap<String, CachedPlan>>> = OnceLock::new();

fn plan_cache() -> &'static Mutex<HashMap<String, CachedPlan>> {
    PLANS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn now_i64() -> i64 {
    i64::try_from(now_secs()).unwrap_or(i64::MAX)
}

fn err(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"code": code, "reason": code, "message": message})),
    )
        .into_response()
}

fn bad(code: &str, message: &str) -> Response {
    err(StatusCode::BAD_REQUEST, code, message)
}

fn format_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Clean a merged display name: strip control / bidi / invisible format characters (A13 set),
/// trim, and enforce `<= 20` characters.
pub fn clean_name(s: &str) -> Result<String, &'static str> {
    let cleaned: String = s.chars().filter(|c| !format_char(*c)).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.chars().count() > NAME_MAX_CHARS {
        return Err("name");
    }
    Ok(trimmed.to_string())
}

fn only_keys(body: &Value, allowed: &[&str]) -> Result<(), Box<Response>> {
    let Some(obj) = body.as_object() else {
        return Err(Box::new(bad("body", "請求格式不正確")));
    };
    if obj.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(Box::new(bad("body", "包含不認得的欄位")));
    }
    Ok(())
}

fn known_prefixes(_st: &AppState) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(ws) = crate::assign::workspace_db() {
        if let Ok(nodes) = ws.nodes() {
            for n in nodes {
                if n.parent_id.is_none() && !n.title.trim().is_empty() {
                    out.push(n.title);
                }
            }
        }
    }
    for b in aib_seatopen::AIB2_BRANDS {
        out.push((*b).to_string());
    }
    out
}

fn load_live_items(st: &AppState, kind: &str) -> Result<Vec<Item>, Box<Response>> {
    let archived: HashSet<String> = st
        .messages
        .archived_uids(kind)
        .map_err(|_| {
            Box::new(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "store",
                "封存清單讀取失敗",
            ))
        })?
        .into_iter()
        .collect();
    let metas = st.store.seat_metas().map_err(|_| {
        Box::new(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "store",
            "席位資料讀取失敗",
        ))
    })?;
    let data = crate::registry::data_of(st);
    let reg = crate::registry::load(&data).map_err(|_| {
        Box::new(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "registry",
            "清單讀取失敗",
        ))
    })?;

    match kind {
        "persona" => {
            let cards = st.personas.cards().map_err(|_| {
                Box::new(err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "personas",
                    "人格清單讀取失敗",
                ))
            })?;
            let mut used: HashMap<String, u32> = HashMap::new();
            for m in &metas {
                if let Some(p) = m.persona_uid.as_deref() {
                    let resolved = st
                        .messages
                        .alias_resolve(p)
                        .unwrap_or_else(|_| p.to_string());
                    *used.entry(resolved).or_default() += 1;
                }
            }
            let mut items = Vec::new();
            for c in cards {
                if archived.contains(&c.uid) {
                    continue;
                }
                if let Ok(resolved) = st.messages.alias_resolve(&c.uid) {
                    if resolved != c.uid {
                        continue;
                    }
                }
                let u = used.get(&c.uid).copied().unwrap_or(0);
                let builtin = crate::personas::is_builtin(&c);
                items.push(Item {
                    uid: c.uid,
                    name: c.name,
                    used: u,
                    builtin,
                });
            }
            Ok(items)
        }
        "brain" => {
            let mut used: HashMap<String, u32> = HashMap::new();
            for m in &metas {
                if let Some(r) = m.brain_route.as_deref() {
                    *used.entry(r.to_string()).or_default() += 1;
                }
            }
            let items = reg
                .brains
                .into_iter()
                .filter(|b| !archived.contains(&b.uid))
                .map(|b| {
                    let u = b
                        .route_key
                        .as_deref()
                        .and_then(|k| used.get(k))
                        .copied()
                        .unwrap_or(0);
                    Item {
                        uid: b.uid,
                        name: b.name,
                        used: u,
                        builtin: false,
                    }
                })
                .collect();
            Ok(items)
        }
        "role" => {
            let mut used: HashMap<String, u32> = HashMap::new();
            for m in &metas {
                if let Some(r) = m.role.as_deref() {
                    *used.entry(r.to_string()).or_default() += 1;
                }
            }
            if let Some(ws) = crate::assign::workspace_db() {
                if let Ok(rows) = ws.list(None, None) {
                    for r in rows {
                        *used.entry(r.role).or_default() += 1;
                    }
                }
            }
            let mut items = Vec::new();
            for (uid, name, _) in crate::registry::BUILTIN_ROLES {
                if archived.contains(uid) {
                    continue;
                }
                items.push(Item {
                    uid: uid.to_string(),
                    name: name.to_string(),
                    used: used.get(uid).copied().unwrap_or(0),
                    builtin: true,
                });
            }
            for r in reg.roles {
                if archived.contains(&r.uid) {
                    continue;
                }
                let u = used.get(&r.uid).copied().unwrap_or(0);
                items.push(Item {
                    uid: r.uid,
                    name: r.name,
                    used: u,
                    builtin: false,
                });
            }
            Ok(items)
        }
        _ => Err(Box::new(bad("kind", "kind 必須是 persona、brain 或 role"))),
    }
}

/// `merge_find {kind}`.
pub async fn find(st: AppState, body: Value) -> Response {
    if let Err(r) = only_keys(&body, &["type", "kind", "idem_key"]) {
        return *r;
    }
    let Some(kind) = body.get("kind").and_then(Value::as_str).map(str::to_owned) else {
        return bad("kind", "請指定 kind（persona / brain / role）");
    };
    let st2 = st.clone();
    let k2 = kind.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, Box<Response>> {
        let items = load_live_items(&st2, &k2)?;
        let prefixes = known_prefixes(&st2);
        let groups = merge_find::find_similar(&items, &prefixes);
        let json_groups: Vec<Value> = groups
            .into_iter()
            .map(|g| {
                let ticked: Vec<String> = g.ticked().into_iter().map(str::to_owned).collect();
                let items: Vec<Value> = g
                    .items
                    .into_iter()
                    .map(|x| {
                        json!({
                            "uid": x.uid,
                            "name": x.name,
                            "used": x.used,
                            "builtin": x.builtin,
                        })
                    })
                    .collect();
                json!({
                    "items": items,
                    "keep": g.keep,
                    "sure": g.sure,
                    "low": g.low,
                    "ticked": ticked,
                })
            })
            .collect();
        Ok(json!({"kind": k2, "groups": json_groups}))
    })
    .await;
    match res {
        Ok(Ok(v)) => (StatusCode::OK, Json(v)).into_response(),
        Ok(Err(r)) => *r,
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "internal", "查詢失敗"),
    }
}

fn parse_days(v: Option<&Value>) -> Result<Value, &'static str> {
    match v {
        None | Some(Value::Null) => Ok(json!(30)),
        Some(Value::Number(n)) if matches!(n.as_u64(), Some(7 | 30 | 90)) => {
            Ok(Value::Number(n.clone()))
        }
        Some(Value::String(s)) if s == "forever" => Ok(json!("forever")),
        _ => Err("days 必須是 7、30、90 或 \"forever\""),
    }
}

fn parse_notes(v: Option<&Value>) -> Result<&'static str, &'static str> {
    match v {
        None | Some(Value::Null) => Ok("skip"),
        Some(Value::String(s)) if s == "copy" => Ok("copy"),
        Some(Value::String(s)) if s == "skip" => Ok("skip"),
        _ => Err("notes 必須是 copy 或 skip"),
    }
}

fn parse_card(v: Option<&Value>) -> Result<&'static str, &'static str> {
    match v {
        None | Some(Value::Null) => Ok("keep"),
        Some(Value::String(s)) if s == "propose" => Ok("propose"),
        Some(Value::String(s)) if s == "keep" => Ok("keep"),
        _ => Err("card 必須是 propose 或 keep"),
    }
}

fn seats_unread() -> Box<Response> {
    Box::new(err(
        StatusCode::INTERNAL_SERVER_ERROR,
        "store",
        "席位讀取失敗",
    ))
}

/// The route keys of these brains; one with none has no seat on it.
fn routes_of<'a>(st: &AppState, uids: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let data = crate::registry::data_of(st);
    uids.filter_map(|u| crate::registry::brain_route(&data, u).ok())
        .collect()
}

type NormalizedPreview = (Value, Vec<Value>, Vec<String>, usize, Option<u32>);

fn normalize_preview(st: &AppState, body: &Value) -> Result<NormalizedPreview, Box<Response>> {
    only_keys(body, &["type", "kind", "groups", "idem_key"])?;
    let Some(kind) = body.get("kind").and_then(Value::as_str) else {
        return Err(Box::new(bad("kind", "請指定 kind")));
    };
    if !matches!(kind, "persona" | "brain" | "role") {
        return Err(Box::new(bad("kind", "kind 必須是 persona、brain 或 role")));
    }
    let Some(raw_groups) = body.get("groups").and_then(Value::as_array) else {
        return Err(Box::new(bad("groups", "groups 必須是陣列")));
    };
    if raw_groups.is_empty() {
        return Err(Box::new(bad("groups", "請至少選一組")));
    }

    let items = load_live_items(st, kind)?;
    let by_uid: HashMap<String, Item> = items.into_iter().map(|i| (i.uid.clone(), i)).collect();
    let metas = st.store.seat_metas().map_err(|_| seats_unread())?;

    let mut seen_uids: HashSet<String> = HashSet::new();
    let mut norm_groups = Vec::new();
    let mut out_groups = Vec::new();
    let mut steps_text = Vec::new();
    let mut seats_next_open: usize = 0;
    let mut max_days: Option<u32> = Some(0);

    for g in raw_groups {
        only_keys(
            g,
            &[
                "keep",
                "merge",
                "name",
                "seat_to",
                "keep_brain",
                "rebind",
                "notes",
                "days",
                "card",
            ],
        )?;
        let Some(keep) = g.get("keep").and_then(Value::as_str) else {
            return Err(Box::new(bad("keep", "每組都要有 keep")));
        };
        let Some(keep_item) = by_uid.get(keep) else {
            return Err(Box::new(bad("keep", "找不到要留下的項目")));
        };
        if kind == "persona" && keep_item.builtin {
            return Err(Box::new(bad(
                crate::personas::BUILTIN_READ_ONLY,
                "內建人格不能當合併後留下的那張",
            )));
        }
        if !seen_uids.insert(keep.to_string()) {
            return Err(Box::new(bad("groups", "同一個項目不能出現在多組")));
        }
        let Some(merge_arr) = g.get("merge").and_then(Value::as_array) else {
            return Err(Box::new(bad("merge", "merge 必須是陣列")));
        };
        if merge_arr.is_empty() {
            return Err(Box::new(bad("merge", "每組至少要有一個要合併的項目")));
        }
        let mut merge_uids = Vec::new();
        for m in merge_arr {
            let Some(u) = m.as_str() else {
                return Err(Box::new(bad("merge", "merge 項目必須是 uid")));
            };
            if u == keep {
                return Err(Box::new(bad("merge", "keep 不能同時在 merge 裡")));
            }
            let Some(mi) = by_uid.get(u) else {
                return Err(Box::new(bad("merge", "找不到要合併的項目")));
            };
            if mi.builtin {
                return Err(Box::new(bad("merge", "內建角色不能被合併")));
            }
            if !seen_uids.insert(u.to_string()) {
                return Err(Box::new(bad("merge", "同一項目不能重複合併")));
            }
            merge_uids.push(u.to_string());
        }

        let merged_name = match g.get("name") {
            None | Some(Value::Null) => keep_item.name.clone(),
            Some(Value::String(s)) => {
                if s.trim().is_empty() {
                    keep_item.name.clone()
                } else {
                    clean_name(s)
                        .map_err(|_| Box::new(bad("name", "合併後名稱不可超過 20 字或為空")))?
                }
            }
            _ => return Err(Box::new(bad("name", "name 必須是字串"))),
        };

        let days_val = parse_days(g.get("days")).map_err(|msg| Box::new(bad("days", msg)))?;
        if days_val == json!("forever") {
            max_days = None;
        } else if let (Some(cur), Some(d)) = (max_days, days_val.as_u64()) {
            max_days = Some(cur.max(u32::try_from(d).unwrap_or(30)));
        }
        let notes = parse_notes(g.get("notes")).map_err(|msg| Box::new(bad("notes", msg)))?;
        let card = parse_card(g.get("card")).map_err(|msg| Box::new(bad("card", msg)))?;

        let mut brain_stays: Vec<String> = Vec::new();
        let seat_to: BTreeMap<String, String> = match g.get("seat_to") {
            None | Some(Value::Null) => {
                let mut m = BTreeMap::new();
                if kind == "persona" {
                    let merge_set: HashSet<&str> = merge_uids.iter().map(String::as_str).collect();
                    for sm in &metas {
                        if sm
                            .persona_uid
                            .as_deref()
                            .is_some_and(|p| merge_set.contains(p))
                        {
                            m.insert(sm.seat_id.clone(), keep.to_string());
                        }
                    }
                } else if kind == "brain" {
                    let (follow, stay) = merge_seats::on_routes(
                        &st.messages,
                        &metas,
                        &routes_of(st, merge_uids.iter().map(String::as_str)),
                    )
                    .map_err(|_| seats_unread())?;
                    m.extend(follow.into_iter().map(|s| (s, keep.to_string())));
                    brain_stays = stay;
                }
                m
            }
            // which seats a merged brain has is aibd's to say, not the page's
            Some(_) if kind == "brain" => {
                return Err(Box::new(bad("seat_to", "合併第二大腦時不收 seat_to")))
            }
            Some(Value::Object(o)) => {
                let mut m = BTreeMap::new();
                for (sid, v) in o {
                    let Some(target) = v.as_str() else {
                        return Err(Box::new(bad("seat_to", "seat_to 值必須是 uid")));
                    };
                    m.insert(sid.clone(), target.to_string());
                }
                m
            }
            _ => return Err(Box::new(bad("seat_to", "seat_to 必須是物件"))),
        };
        seats_next_open += seat_to.len();

        let keep_brain = match g.get("keep_brain") {
            None | Some(Value::Null) => Value::Null,
            Some(Value::String(s)) => Value::String(s.clone()),
            _ => return Err(Box::new(bad("keep_brain", "keep_brain 必須是字串或 null"))),
        };
        let rebind = match g.get("rebind") {
            None | Some(Value::Null) => json!({}),
            Some(Value::Object(o)) => Value::Object(o.clone()),
            _ => return Err(Box::new(bad("rebind", "rebind 必須是物件"))),
        };

        let mut effects = Vec::new();
        if merged_name != keep_item.name {
            effects.push(json!({"kind": "rename", "name": merged_name, "tag": "合併後名稱", "text": format!("改名為「{merged_name}」")}));
            steps_text.push(format!("改名為「{merged_name}」"));
        }
        if kind == "brain" {
            for sid in seat_to.keys() {
                let code = crate::seats::seat_code(sid);
                let text =
                    format!("@{code} 下次開（包括自動換帳號時）改用第二大腦「{merged_name}」，現在開著的不會中途換");
                steps_text.push(text.clone());
                effects.push(json!({"kind": merge_seats::OP, "seat": code, "name": merged_name, "tag": "換第二大腦", "text": text}));
            }
            for sid in &brain_stays {
                let code = crate::seats::seat_code(sid);
                let text = format!("@{code} 不會重新開啟，還是綁著被併的那個第二大腦");
                steps_text.push(text.clone());
                effects.push(
                    json!({"kind": "seat_brain_stays", "seat": code, "tag": "不換", "text": text}),
                );
            }
        }
        for (sid, target) in seat_to.iter().filter(|_| kind != "brain") {
            let code = crate::seats::seat_code(sid);
            effects.push(json!({"kind": "seat_next", "seat": code, "target": target, "tag": "換人格", "text": format!("@{code} 下次開改用 {target}")}));
            steps_text.push(format!("@{code} 下次開改用 {target}"));
        }
        let keep_label = match days_val.as_u64() {
            Some(d) => format!("封存（{d} 天內可還原）"),
            None => "永久封存".to_string(),
        };
        effects.push(json!({"kind": "archive", "days": days_val.as_u64(), "tag": "封存", "text": keep_label}));
        steps_text.push(keep_label);

        norm_groups.push(json!({
            "keep": keep,
            "merge": merge_uids,
            "name": merged_name,
            "seat_to": seat_to,
            "keep_brain": keep_brain,
            "rebind": rebind,
            "notes": notes,
            "days": days_val,
            "card": card,
        }));
        out_groups.push(json!({
            "keep": keep,
            "merge": merge_uids,
            "effects": effects,
        }));
    }
    steps_text.push("寫進合併紀錄".to_string());

    let plan = json!({
        "kind": kind,
        "groups": norm_groups,
    });
    Ok((plan, out_groups, steps_text, seats_next_open, max_days))
}

/// `merge_preview {kind, groups[]}`.
pub async fn preview(st: AppState, body: Value) -> Response {
    let st2 = st.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, Box<Response>> {
        let (plan, out_groups, steps, _seats_next, _days) = normalize_preview(&st2, &body)?;
        let sha = merge_plan::plan_sha(&plan);
        let sha12: String = sha.chars().take(12).collect();
        let kind = plan["kind"].as_str().unwrap_or_default();
        let needs_owner = merge_plan::needs_owner(kind);

        let now = now_secs();
        if let Ok(mut cache) = plan_cache().lock() {
            cache.retain(|_, v| v.expires_at > now);
            if cache.len() >= PLAN_CACHE_MAX {
                if let Some(oldest) = cache.keys().next().cloned() {
                    cache.remove(&oldest);
                }
            }
            cache.insert(
                sha.clone(),
                CachedPlan {
                    plan: plan.clone(),
                    expires_at: now + PLAN_TTL_SECS,
                },
            );
        }

        let mut resp = json!({
            "plan_sha": sha,
            "plan": plan,
            "needs_owner": needs_owner,
            "window_sha12": sha12,
            "groups": out_groups,
            "steps": steps,
            "other_hosts": "別台 Mac / Windows 上的副本不會改,那邊的夥伴照舊用舊名",
            // fc7f9 11-26 02:46: codes for the page's four languages; the sentences stay for
            // pages that do not know them yet
            "other_hosts_kind": "other_hosts_unchanged",
        });
        if kind == "brain" {
            let wants_copy = plan["groups"]
                .as_array()
                .is_some_and(|gs| gs.iter().any(|g| g["notes"] == "copy"));
            if wants_copy {
                let mut total = NotesCheck::default();
                if let Ok(root) = crate::brain_note::library() {
                    let data = crate::registry::data_of(&st2);
                    if let Ok(reg) = crate::registry::load(&data) {
                        for g in plan["groups"].as_array().into_iter().flatten() {
                            if g["notes"] != "copy" {
                                continue;
                            }
                            for m in g["merge"].as_array().into_iter().flatten() {
                                if let Some(uid) = m.as_str() {
                                    if let Some(rk) = reg
                                        .brains
                                        .iter()
                                        .find(|b| b.uid == uid)
                                        .and_then(|b| b.route_key.as_deref())
                                    {
                                        if let Ok(rel) = crate::registry::brain_folder(&root, rk) {
                                            let c = scan_brain_notes(&root.join(rel));
                                            total.files += c.files;
                                            total.bytes = total.bytes.saturating_add(c.bytes);
                                            total.cloud_placeholders += c.cloud_placeholders;
                                            total.over_limit |= c.over_limit
                                                || total.files > NOTES_MAX_FILES
                                                || total.bytes > NOTES_MAX_BYTES;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                resp["notes_check"] = json!({
                    "files": total.files,
                    "bytes": total.bytes,
                    "cloud_placeholders": total.cloud_placeholders,
                    "over_limit": total.over_limit,
                });
            }
        }
        if kind == "persona" {
            let n = always_allow_rows(&st2, &merged_uids(&resp["plan"])).map_err(|()| {
                Box::new(err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "net_allow_unreadable",
                    "讀不到網路授權清單",
                ))
            })?;
            resp["net_allow"] = net_allow_part("will_revoke", n);
        }
        Ok(resp)
    })
    .await;
    match res {
        Ok(Ok(v)) => (StatusCode::OK, Json(v)).into_response(),
        Ok(Err(r)) => *r,
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "internal", "預覽失敗"),
    }
}

fn count_seats_and_days(plan: &Value) -> (usize, Option<u32>) {
    let groups = plan["groups"].as_array().map_or(&[][..], Vec::as_slice);
    let mut seats = 0usize;
    let mut max_days: Option<u32> = Some(0);
    for g in groups {
        if let Some(m) = g.get("seat_to").and_then(Value::as_object) {
            seats += m.len();
        }
        if g.get("days") == Some(&json!("forever")) {
            max_days = None;
        } else if let (Some(cur), Some(d)) = (max_days, g.get("days").and_then(Value::as_u64)) {
            max_days = Some(cur.max(u32::try_from(d).unwrap_or(30)));
        }
    }
    (seats, max_days)
}

/// AP23 (ebab8 11-25 12:18 / 15:26): the always-allow network rows whose signed params name
/// one of `uids`. A merged persona's rows are taken back for good (net_allow::revoke_persona);
/// they do not pass to the kept persona. `Err` = the list could not be read: the caller says
/// so, never a count of 0 it does not know.
fn always_allow_rows(st: &AppState, uids: &[&str]) -> Result<usize, ()> {
    let rows = st.messages.net_allow_list().map_err(|_| ())?;
    Ok(rows
        .iter()
        .filter(|r| {
            crate::net_allow::parse_always_params(&r.params)
                .is_some_and(|(uid, ..)| uids.contains(&uid.as_str()))
        })
        .count())
}

/// The uids a persona plan merges away (its groups' `merge` lists).
fn merged_uids(plan: &Value) -> Vec<&str> {
    plan["groups"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["merge"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect()
}

/// The `net_allow` part of a persona merge's answer (ebab8 11-26 02:29: a code and a count;
/// the page writes the words in its four languages). `code` is `will_revoke` (preview),
/// `revoked` (run) or `not_restored` (undo); `count` how many always-allow rows.
fn net_allow_part(code: &'static str, count: usize) -> Value {
    json!({"code": code, "count": count})
}

/// `merge_run {plan_sha, plan, ticket?}`.
pub async fn run(st: AppState, body: Value, by: String) -> Response {
    if let Err(r) = only_keys(&body, &["type", "plan_sha", "plan", "ticket", "idem_key"]) {
        return *r;
    }
    let Some(plan_sha) = body
        .get("plan_sha")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return bad("plan_sha", "請提供 plan_sha");
    };
    let Some(plan) = body.get("plan").cloned() else {
        return bad("plan", "請提供預覽回來的 plan");
    };
    let ticket = body
        .get("ticket")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let computed = merge_plan::plan_sha(&plan);
    if computed != plan_sha {
        return err(
            StatusCode::CONFLICT,
            "plan_changed",
            "計畫內容與預覽不一致，請重新預覽",
        );
    }
    let cached_ok = {
        let now = now_secs();
        plan_cache()
            .lock()
            .ok()
            .and_then(|c| c.get(&plan_sha).filter(|v| v.expires_at > now).cloned())
            .is_some()
    };
    if !cached_ok {
        return err(
            StatusCode::CONFLICT,
            "plan_changed",
            "預覽已過期或不存在，請重新預覽",
        );
    }

    let kind = plan["kind"].as_str().unwrap_or_default().to_owned();
    if !matches!(kind.as_str(), "persona" | "brain" | "role") {
        return bad("kind", "不支援的合併種類");
    }
    let groups_len = plan["groups"].as_array().map_or(0, Vec::len);
    let (seats_next_open, days) = count_seats_and_days(&plan);

    if merge_plan::needs_owner(&kind) {
        let net = if kind == "persona" {
            match always_allow_rows(&st, &merged_uids(&plan)) {
                Ok(n) => n,
                Err(()) => {
                    return err(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "net_allow_unreadable",
                        "讀不到網路授權清單",
                    )
                }
            }
        } else {
            0
        };
        let Some(words) = merge_plan::window_text(
            &kind,
            false,
            groups_len,
            seats_next_open,
            days,
            &plan_sha,
            net,
        ) else {
            return bad("window_too_long", "驗證視窗文字過長");
        };
        let op = if kind == "persona" {
            OP_PERSONA
        } else {
            OP_BRAIN
        };
        let ask = crate::owner_ok::Ask {
            category: aib_approve::category::Category::Command,
            operation: op,
            // M1 (f163c REVIEW-macts): the window shows what is merged, not a hash
            resource: words, // M1 run
            params: serde_json::to_vec(&plan).unwrap_or_default(),
            by: by.clone(),
        };
        match ticket {
            None => return crate::repos::asked(&ask),
            Some(t) => {
                if !crate::owner_ok::approved_for(&t, &ask) {
                    return crate::repos::not_approved();
                }
            }
        }
    }

    let st2 = st.clone();
    let res = tokio::task::spawn_blocking(move || execute_merge(&st2, &plan, &plan_sha, &by)).await;
    match res {
        Ok(Ok(v)) => (StatusCode::OK, Json(v)).into_response(),
        Ok(Err(r)) => *r,
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "internal", "執行失敗"),
    }
}

/// The run's journal (DESIGN-merge §5): every step is written `pending` before it changes
/// anything, numbered from 0 with no gap as `merge_step_pending` requires, then `done`. A
/// journal write that fails stops the run: a step the journal does not hold could not be put
/// back (f163c REVIEW-macts M2: no store error is dropped).
struct Journal<'a> {
    st: &'a AppState,
    batch_id: &'a str,
    seq: i64,
}

impl Journal<'_> {
    fn step(
        &mut self,
        op: &str,
        target: &str,
        before: &Value,
        after: &Value,
        act: impl FnOnce() -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        let s = self.seq;
        self.st
            .messages
            .merge_step_pending(MergeStep {
                batch_id: self.batch_id.to_string(),
                seq: s,
                op: op.to_string(),
                target: target.to_string(),
                before_json: before.to_string(),
                planned_after_json: after.to_string(),
                state: "pending".to_string(),
            })
            .map_err(|_| "merge_journal")?;
        self.seq += 1;
        act()?;
        match self.st.messages.merge_step_state(self.batch_id, s, "done") {
            Ok(true) => Ok(()),
            _ => Err("merge_journal"),
        }
    }
}

/// L1 (f163c REVIEW-macts): what the plan keeps and merges is still there and not archived
/// now (another preview may have run since this one).
fn plan_still_live(st: &AppState, kind: &str, groups: &[Value]) -> Result<(), Box<Response>> {
    let live: HashSet<String> = load_live_items(st, kind)?
        .into_iter()
        .map(|i| i.uid)
        .collect();
    let stale = groups.iter().any(|g| {
        std::iter::once(&g["keep"])
            .chain(g["merge"].as_array().into_iter().flatten())
            .any(|u| u.as_str().is_none_or(|u| !live.contains(u)))
    });
    if stale {
        return Err(Box::new(err(
            StatusCode::CONFLICT,
            "plan_stale",
            "計畫裡有項目已經被封存或拿掉，請重新預覽",
        )));
    }
    Ok(())
}

fn execute_merge(
    st: &AppState,
    plan: &Value,
    plan_sha: &str,
    by: &str,
) -> Result<Value, Box<Response>> {
    let kind = plan["kind"].as_str().unwrap_or_default();
    let groups = plan["groups"]
        .as_array()
        .ok_or_else(|| Box::new(bad("plan", "groups 缺漏")))?;
    plan_still_live(st, kind, groups)?;
    let batch_id = crate::sessions::new_id("mb_").map_err(|_| {
        Box::new(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "無法產生批號",
        ))
    })?;
    let at = now_i64();
    let (_, days) = count_seats_and_days(plan);
    let keep_until = days.map(|d| at + i64::from(d) * 86_400);

    st.messages
        .merge_batch_begin(MergeBatch {
            batch_id: batch_id.clone(),
            kind: kind.to_string(),
            by_key: by.to_string(),
            at,
            state: "run".to_string(),
            plan_json: plan.to_string(),
            plan_sha: plan_sha.to_string(),
            keep_until,
        })
        .map_err(|_| {
            Box::new(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "store",
                "建立批次失敗",
            ))
        })?;

    let data = crate::registry::data_of(st);
    let mut j = Journal {
        st,
        batch_id: &batch_id,
        seq: 0,
    };
    // a seat's note waits, and is then told the brain is archived
    let _notes = (kind == "brain").then(crate::brain_note::hold);
    let ran = run_steps(&mut j, kind, groups, &data, at, keep_until).and_then(|()| {
        match st.messages.merge_batch_state(&batch_id, "done") {
            Ok(true) => Ok(()),
            _ => Err("merge_journal"),
        }
    });
    match ran {
        Ok(()) => {
            // N1: a plan runs once; a second send needs a new preview
            if let Ok(mut c) = plan_cache().lock() {
                c.remove(plan_sha);
            }
            let mut v = json!({
                "batch_id": batch_id,
                "state": "done",
            });
            if kind == "persona" {
                let n = net_revoked_in(st, &batch_id);
                v["net_allow"] = net_allow_part("revoked", n);
            }
            if kind == "brain" {
                let n = st.messages.merge_steps(&batch_id).unwrap_or_default();
                let n = n.iter().filter(|s| s.op == merge_seats::OP).count();
                v["seats"] = merge_seats::part("switch_next_open", n);
            }
            Ok(v)
        }
        Err(code) => {
            // L2: stopped midway ⇒ what was done is put back now, the batch is `failed`
            let back = undo_steps(st, kind, &batch_id);
            let _ = st.messages.merge_batch_state(&batch_id, "failed");
            // N1 (f163c REVIEW-macts da8e773f): say "nothing changed" only when every step
            // went back; else how many did not, and the batch's merge_log lists them
            let left = match &back {
                Ok((kept, _)) => kept.len(),
                Err(()) => usize::MAX,
            };
            let (status, message) = if left != 0 {
                let n = if left == usize::MAX {
                    "步驟讀不到，".to_owned()
                } else {
                    format!("有 {left} 步沒有倒回，")
                };
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("合併中途失敗，{n}請看合併紀錄 {batch_id}"),
                )
            } else if code.starts_with("notes_") || code.starts_with("brain_") {
                (
                    StatusCode::CONFLICT,
                    "筆記複製沒有完成，已全部收回，什麼都沒改".to_owned(),
                )
            } else {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "合併中途失敗，已做的步驟已倒回".to_owned(),
                )
            };
            // AP23: revocation runs last, so this is 0 unless a later revoke step failed;
            // a revoked row never comes back, so the answer says so instead of "all put back"
            let gone = net_revoked_in(st, &batch_id);
            let message = if gone > 0 {
                format!("{message}(撤掉的 {gone} 條「一直允許」網路授權不會恢復)")
            } else {
                message
            };
            Err(Box::new(err(status, code, &message)))
        }
    }
}

fn run_steps(
    j: &mut Journal<'_>,
    kind: &str,
    groups: &[Value],
    data: &Path,
    at: i64,
    keep_until: Option<i64>,
) -> Result<(), &'static str> {
    let (st, batch_id) = (j.st, j.batch_id);
    if kind == "brain" {
        copy_notes(j, groups, data)?;
    }
    for g in groups {
        let keep = g["keep"].as_str().unwrap_or_default();
        let merge_list = g["merge"].as_array().map_or(&[][..], Vec::as_slice);
        let merged_name = g["name"].as_str().unwrap_or_default();

        for m in merge_list {
            let old_uid = m.as_str().unwrap_or_default();
            j.step(
                "archive",
                old_uid,
                &json!({"archived": false}),
                &json!({"archived": true, "keep": keep}),
                || {
                    st.messages
                        .archive_add(ArchivedItem {
                            kind: kind.to_string(),
                            uid: old_uid.to_string(),
                            archived_at: at,
                            keep_until,
                            reason: "merge".to_string(),
                            batch_id: Some(batch_id.to_string()),
                            copy_dir: None,
                            sha256: None,
                            restored_at: None,
                        })
                        .map_err(|_| "archive_failed")
                },
            )?;
            if kind == "persona" {
                j.step(
                    "alias",
                    old_uid,
                    &json!({"alias": Value::Null}),
                    &json!({"alias": keep}),
                    || {
                        st.messages
                            .alias_set(old_uid, keep, batch_id, at)
                            .map_err(|_| "alias_failed")
                    },
                )?;
            }
        }

        if kind == "persona" {
            for (sid, target) in g
                .get("seat_to")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                let target_uid = target.as_str().unwrap_or(keep);
                // L3: the switch the seat had before (an earlier batch's) is what undo puts back
                let prev = st.messages.seat_next(sid).map_err(|_| "seat_next_failed")?;
                let before = json!({"row": prev.as_ref().map(merge_seats::row_json)});
                j.step(
                    "seat_next_persona",
                    sid,
                    &before,
                    &json!({"persona_next": target_uid}),
                    || {
                        st.messages
                            .seat_next_set(sid, Some(target_uid), None, batch_id, at)
                            .map_err(|_| "seat_next_failed")
                    },
                )?;
            }
        } else if kind == "brain" {
            seats_follow(j, g, keep, at)?;
        } else if kind == "role" {
            let mut reg = crate::registry::load(data).map_err(|_| "registry_failed")?;
            if let Some(i) = reg.roles.iter().position(|r| r.uid == keep) {
                if !merged_name.is_empty() && reg.roles[i].name != merged_name {
                    let old_name =
                        std::mem::replace(&mut reg.roles[i].name, merged_name.to_string());
                    j.step(
                        "role_rename",
                        keep,
                        &json!({"name": old_name}),
                        &json!({"name": merged_name}),
                        || {
                            crate::registry::save_for_merge(data, &reg)
                                .map_err(|_| "role_rename_failed")
                        },
                    )?;
                }
            }
            move_assignments(j, merge_list, keep)?;
        }
    }
    if kind == "persona" {
        // AP23: the merged uids' always-allow rows end last, after every step that can be put
        // back, so a run stopped midway has revoked nothing (revoked rows never come back)
        for g in groups {
            for m in g["merge"].as_array().into_iter().flatten() {
                let old_uid = m.as_str().unwrap_or_default();
                let n = always_allow_rows(st, &[old_uid]).map_err(|()| "net_allow_unreadable")?;
                let now = u64::try_from(at).unwrap_or(0);
                j.step(
                    "net_revoke",
                    old_uid,
                    &json!({"always": n}),
                    &json!({"always": 0}),
                    || {
                        crate::net_allow::revoke_persona(&st.messages, old_uid, now)
                            .map(|_| ())
                            .map_err(|_| "net_revoke_failed")
                    },
                )?;
            }
        }
    }
    Ok(())
}

/// The seats the plan names go to the kept brain at their next open, each as its own step. One
/// that is on none of the merged brains any more (bound to another since the preview) is left.
fn seats_follow(
    j: &mut Journal<'_>,
    group: &Value,
    keep: &str,
    at: i64,
) -> Result<(), &'static str> {
    let (st, batch_id) = (j.st, j.batch_id);
    let Some(seats) = group["seat_to"].as_object().filter(|o| !o.is_empty()) else {
        return Ok(());
    };
    let merged = group["merge"].as_array().into_iter().flatten();
    let routes = routes_of(st, merged.filter_map(Value::as_str));
    let kept = crate::registry::brain_route(&crate::registry::data_of(st), keep)
        .map_err(|_| "brain_unknown")?;
    for sid in seats.keys() {
        let row = st.messages.seat_next(sid).map_err(|_| "seat_next_failed")?;
        let meta = st.store.seat_meta(sid).map_err(|_| "seat_next_failed")?;
        let Some(meta) = meta.filter(|m| {
            merge_seats::next_route(row.as_ref(), m).is_some_and(|r| routes.contains(&r))
        }) else {
            continue;
        };
        let before = merge_seats::before(&st.messages, &st.store, row.as_ref(), &meta)
            .map_err(|_| "seat_next_failed")?;
        j.step(
            merge_seats::OP,
            sid,
            &before,
            &json!({"brain_next": kept}),
            || {
                st.messages
                    .seat_next_set(sid, None, Some(&kept), batch_id, at)
                    .map_err(|_| "seat_next_failed")
            },
        )?;
    }
    Ok(())
}

/// M2 (f163c REVIEW-macts): every assignment on a merged role moves to the kept one as its
/// own step (`before` = the row as it was), so undo can move it back.
fn move_assignments(
    j: &mut Journal<'_>,
    merge_list: &[Value],
    keep: &str,
) -> Result<(), &'static str> {
    let Some(ws) = crate::assign::workspace_db() else {
        return Ok(());
    };
    let merge_set: HashSet<&str> = merge_list.iter().filter_map(Value::as_str).collect();
    let rows = ws.list(None, None).map_err(|_| "role_assign_failed")?;
    for row in rows
        .into_iter()
        .filter(|r| merge_set.contains(r.role.as_str()))
    {
        let keep_was_there = ws
            .list(Some(&row.node_id), Some(&row.seat_id))
            .map_err(|_| "role_assign_failed")?
            .iter()
            .any(|r| r.role == keep);
        let before = json!({
            "node": row.node_id,
            "seat": row.seat_id,
            "role": row.role,
            "created": row.created,
            "by_key": row.by_key,
            "keep_was_there": keep_was_there,
        });
        let seat = row.seat_id.clone();
        j.step(
            "role_assign",
            &seat,
            &before,
            &json!({"role": keep}),
            || {
                ws.remove(&row.node_id, &row.seat_id, &row.role)
                    .map_err(|_| "role_assign_failed")?;
                match ws.add(aib_store::AssignRow {
                    role: keep.to_string(),
                    ..row.clone()
                }) {
                    Ok(aib_store::Added::New | aib_store::Added::Exists) => Ok(()),
                    _ => {
                        let _ = ws.add(row.clone());
                        Err("role_assign_failed")
                    }
                }
            },
        )?;
    }
    Ok(())
}

/// Where a brain's folder is: its route key and the folder under the brain library.
fn brain_dir(
    root: &Path,
    reg: &crate::registry::Registry,
    uid: &str,
) -> Result<(String, PathBuf), &'static str> {
    let rk = reg
        .brains
        .iter()
        .find(|b| b.uid == uid)
        .and_then(|b| b.route_key.clone())
        .ok_or("brain_unknown")?;
    let rel = crate::registry::brain_folder(root, &rk)?;
    Ok((rk, root.join(rel)))
}

type Made = (PathBuf, merge_notes::Copied, PathBuf, i64);

fn copy_all(
    j: &mut Journal<'_>,
    groups: &[Value],
    data: &Path,
    root: &Path,
    reg: &crate::registry::Registry,
    made: &mut Vec<Made>,
) -> Result<(), &'static str> {
    for g in groups.iter().filter(|g| g["notes"] == "copy") {
        let keep = g["keep"].as_str().unwrap_or_default();
        let (keep_rk, keep_dir) = brain_dir(root, reg, keep)?;
        for m in g["merge"].as_array().into_iter().flatten() {
            let old_uid = m.as_str().unwrap_or_default();
            let (rk, dir) = brain_dir(root, reg, old_uid)?;
            let s = j.seq;
            let mpath =
                merge_notes::manifest_path(data, j.batch_id, s).ok_or("notes_copy_failed")?;
            let after = merge_cut::plan(keep, &keep_rk, &rk, j.batch_id, s);
            j.step(
                "notes_copy",
                old_uid,
                &json!({"copied": false}),
                &after,
                || {
                    let c = merge_cut::copy(&dir, &keep_dir, root, &after, &mpath, || {})?;
                    made.push((keep_dir.clone(), c, mpath.clone(), s));
                    Ok(())
                },
            )?;
        }
    }
    Ok(())
}

/// 8c (DESIGN-merge §4b-2): every `notes: copy` group copies its merged brains' notes into the
/// kept brain before anything else in the run changes. One copy failing removes every copy
/// this run made (folders and manifests): a refused run leaves no half copy.
fn copy_notes(j: &mut Journal<'_>, groups: &[Value], data: &Path) -> Result<(), &'static str> {
    if !groups.iter().any(|g| g["notes"] == "copy") {
        return Ok(());
    }
    let root = crate::brain_note::library()?;
    let reg = crate::registry::load(data).map_err(|_| "brain_index_unreadable")?;
    let mut made: Vec<Made> = Vec::new();
    let res = copy_all(j, groups, data, &root, &reg, &mut made);
    if res.is_err() {
        for (keep_dir, c, mpath, s) in made.iter().rev() {
            merge_notes::remove_copy(keep_dir, c);
            let _ = std::fs::remove_file(mpath);
            let _ = j.st.messages.merge_step_state(j.batch_id, *s, "undone");
        }
    }
    res
}

/// The kept brain's folder by its route key, and where a batch's copies go when taken back.
fn kept_dir(keep_rk: &str) -> Option<PathBuf> {
    let root = crate::brain_note::library().ok()?;
    let rel = crate::registry::brain_folder(&root, keep_rk).ok()?;
    Some(root.join(rel))
}

fn undo_dir(data: &Path, batch_id: &str) -> PathBuf {
    data.join("archive").join("merge-undo").join(batch_id)
}

/// Undo one `notes_copy` step: what is still as copied goes to `<data>/archive/merge-undo/`.
fn undo_notes(data: &Path, batch_id: &str, seq: i64) -> Option<merge_notes::TookBack> {
    let mpath = merge_notes::manifest_path(data, batch_id, seq)?;
    let (keep_rk, c) = merge_notes::read_manifest(&mpath)?;
    let keep_dir = kept_dir(&keep_rk)?;
    Some(merge_notes::take_back(
        &keep_dir,
        &c,
        &undo_dir(data, batch_id),
    ))
}

/// AP23: how many always-allow rows a batch's `net_revoke` steps took back. A step left
/// `pending` (revoke_persona stopped partway, or its done mark was not written) counts what is
/// gone since (f163c L1 / c2f0b N1 on 9bfe2f1bc5): `before` minus the rows still there.
fn net_revoked_in(st: &AppState, batch_id: &str) -> usize {
    st.messages
        .merge_steps(batch_id)
        .unwrap_or_default()
        .iter()
        .filter(|s| s.op == "net_revoke")
        .map(|s| {
            let before = serde_json::from_str::<Value>(&s.before_json)
                .ok()
                .and_then(|b| b["always"].as_u64())
                .map_or(0, |n| usize::try_from(n).unwrap_or(0));
            let left = always_allow_rows(st, &[s.target.as_str()]).ok();
            revoked_count(&s.state, before, left)
        })
        .sum()
}

/// One `net_revoke` step's count: a moved step took all of `before`; a pending one took what
/// is no longer there (`left` unread ⇒ the whole `before`, never an under-count).
fn revoked_count(step_state: &str, before: usize, left: Option<usize>) -> usize {
    if step_state == "pending" {
        before.saturating_sub(left.unwrap_or(0))
    } else {
        before
    }
}

fn execute_undo(st: &AppState, batch: &MergeBatch) -> Result<Value, Box<Response>> {
    // ebab8 11-26 01:20 (f163c N1 on 4acd150faf): claim the batch before any step moves; a
    // second undo, or one racing this one, finds it taken
    match st.messages.merge_batch_state(&batch.batch_id, "undoing") {
        Ok(true) => {}
        Ok(false) => {
            return Err(Box::new(err(
                StatusCode::CONFLICT,
                "batch_state",
                "這一批正在還原或已經還原",
            )))
        }
        Err(_) => {
            return Err(Box::new(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "store",
                "批次狀態寫入失敗",
            )))
        }
    }
    let (kept_changed, back_next) = undo_steps(st, &batch.kind, &batch.batch_id).map_err(|()| {
        leave_undoing(&st.messages, &batch.batch_id);
        Box::new(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "store",
            "步驟讀取失敗，這一批可以再按還原",
        ))
    })?;
    let final_state = if kept_changed.is_empty() {
        "undone"
    } else {
        "partial_undo"
    };
    if !matches!(
        st.messages.merge_batch_state(&batch.batch_id, final_state),
        Ok(true)
    ) {
        leave_undoing(&st.messages, &batch.batch_id);
        return Err(Box::new(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "store",
            "步驟已還原，批次狀態沒有寫進去",
        )));
    }
    let retry = kept_changed.iter().filter(|k| k["retry"] == true).count();
    let mut v = json!({
        "batch_id": batch.batch_id,
        "state": final_state,
        "kept_changed": kept_changed,
        "retry": retry,
    });
    if batch.kind == "persona" {
        let n = net_revoked_in(st, &batch.batch_id);
        v["net_allow"] = net_allow_part("not_restored", n);
    }
    if batch.kind == "brain" {
        v["seats"] = merge_seats::part("back_next_open", back_next);
    }
    Ok(v)
}

/// Put a batch's steps back, last first (its undo, or a run that stopped midway); what was
/// changed since and is left alone, and how many seats go back to their brain at their next open.
fn undo_steps(st: &AppState, kind: &str, batch_id: &str) -> Result<(Vec<Value>, usize), ()> {
    let steps = st.messages.merge_steps(batch_id).map_err(|_| ())?;
    let at = now_i64();
    let data = crate::registry::data_of(st);
    let mut kept_changed: Vec<Value> = Vec::new();
    let mut cut = None;
    let mut back_next = 0usize;
    // L1 (f163c REVIEW-macts da8e773f): a step is undone only when the store took the
    // put-back and the journal says so; else it is listed as kept and the batch is partial
    // c2f0b L1 (4acd150faf): `Ok(false)` = the journal did not move the step (no such step,
    // or not in a state that moves): that is not undone either
    let undone = |seq: i64| journal_moved(&st.messages.merge_step_state(batch_id, seq, "undone"));

    for s in steps.iter().rev() {
        let state = match s.state.as_str() {
            "pending" => StepState::Pending,
            "done" => StepState::Done,
            _ => StepState::Undone,
        };
        let before: Value = serde_json::from_str(&s.before_json).unwrap_or(Value::Null);
        let after: Value = serde_json::from_str(&s.planned_after_json).unwrap_or(Value::Null);
        match s.op.as_str() {
            "archive" => {
                let Ok(row) = st.messages.archived(kind, &s.target) else {
                    if state != StepState::Undone {
                        settle(false, || false, &s.target, &mut kept_changed);
                    }
                    continue;
                };
                // an archiving made since (by hand, or another merge) is not this batch's to end
                let is_archived = row
                    .as_ref()
                    .is_some_and(|a| a.batch_id.as_deref() == Some(batch_id));
                if row.is_some() && !is_archived && state == StepState::Done {
                    kept_changed.push(
                        json!({"target": s.target, "kind": "changed_after", "why": "合併後已改過"}),
                    );
                }
                let now_val = json!({"archived": is_archived, "keep": after["keep"]});
                if merge_plan::back(state, &now_val, &before, &after) == merge_plan::Back::Restore {
                    let did = st.messages.archive_restore(kind, &s.target, at).is_ok();
                    settle(did, || undone(s.seq), &s.target, &mut kept_changed);
                }
            }
            "alias" if state != StepState::Undone => {
                let did = st.messages.alias_remove_batch(batch_id).is_ok();
                settle(did, || undone(s.seq), &s.target, &mut kept_changed);
            }
            "seat_next_persona" => {
                // 3e53b L1 (b018c906d6): a row that could not be read is not "no row" - a
                // pending step would be skipped with its row still there; it is kept and listed
                let now = match st.messages.seat_next(&s.target) {
                    Ok(row) => row,
                    Err(_) => {
                        if state != StepState::Undone {
                            settle(false, || false, &s.target, &mut kept_changed);
                        }
                        continue;
                    }
                };
                let planned = after["persona_next"].as_str().unwrap_or_default();
                let ours = now.as_ref().is_some_and(|r| {
                    merge_seats::persona_is_ours(&st.messages, r, batch_id, planned)
                });
                // a run cut before the step's `done` mark, and the seat started since: it was made
                let taken = state == StepState::Pending
                    && !ours
                    && merge_seats::persona_taken(&st.store, &s.target, batch_id, planned);
                let state = if taken { StepState::Done } else { state };
                match (merge_plan::seat_back(state, ours), now) {
                    (merge_plan::SeatBack::Skip, _) => {}
                    (merge_plan::SeatBack::Restore, Some(r)) => {
                        let did = merge_seats::persona_put_back(
                            &st.messages,
                            &r,
                            batch_id,
                            &before["row"],
                        );
                        settle(did, || undone(s.seq), &s.target, &mut kept_changed);
                    }
                    _ => kept_changed.push(json!({
                        "target": s.target,
                        "kind": "seat_switched",
                        "why": "這位已經開會換過，或之後又排了別的換法",
                    })),
                }
            }
            merge_seats::OP if state != StepState::Undone => {
                let did = merge_seats::undo(&st.messages, &st.store, s, state, &before, &after, at);
                match did {
                    merge_seats::Undone::TakenOn => {
                        kept_changed.push(merge_seats::taken_on_entry(&s.target));
                    }
                    merge_seats::Undone::Changed => {
                        kept_changed.push(merge_seats::changed_entry(&s.target));
                    }
                    did => {
                        let took = did != merge_seats::Undone::Failed;
                        back_next += usize::from(did == merge_seats::Undone::BackNextOpen);
                        settle(took, || undone(s.seq), &s.target, &mut kept_changed);
                    }
                }
            }
            "role_rename" => {
                if state == StepState::Undone {
                    continue;
                }
                let Ok(mut reg) = crate::registry::load(&data) else {
                    settle(false, || false, &s.target, &mut kept_changed);
                    continue;
                };
                if let Some(i) = reg.roles.iter().position(|r| r.uid == s.target) {
                    let now_val = json!({"name": reg.roles[i].name});
                    match merge_plan::back(state, &now_val, &before, &after) {
                        merge_plan::Back::Restore => {
                            let mut did = true;
                            if let Some(old) = before["name"].as_str() {
                                reg.roles[i].name = old.to_string();
                                did = crate::registry::save_for_merge(&data, &reg).is_ok();
                            }
                            settle(did, || undone(s.seq), &s.target, &mut kept_changed);
                        }
                        merge_plan::Back::Changed => {
                            kept_changed.push(json!({"target": s.target, "kind": "changed_after", "why": "合併後已改過"}));
                        }
                        merge_plan::Back::Skip => {}
                    }
                }
            }
            "role_assign" if state != StepState::Undone => {
                if undo_assignment(&before, &after, state == StepState::Pending) {
                    settle(true, || undone(s.seq), &s.target, &mut kept_changed);
                } else {
                    kept_changed.push(json!({
                        "target": s.target,
                        "kind": "assign_changed",
                        "why": "這個指派合併後改過，沒有動它",
                    }));
                }
            }
            // AP23: revoked rows stay revoked; the step is closed and execute_undo says how many
            "net_revoke" if state == StepState::Done => {
                // f163c N1 (abce51ed53): a revoke never comes back, so a journal mark that did
                // not take is listed without retry (a second undo would put nothing back)
                if !undone(s.seq) {
                    kept_changed.push(json!({
                        "target": s.target,
                        "kind": "net_not_restored",
                        "why": "收回網路授權這一步沒能記成已還原(授權本來就不恢復)",
                    }));
                }
            }
            "notes_copy" if state == StepState::Pending => {
                let took = merge_notes::manifest_path(&data, batch_id, s.seq).map(|m| {
                    merge_cut::take_back_pending(&after, &m, &undo_dir(&data, batch_id), kept_dir)
                });
                match took {
                    Some(merge_cut::Pending::Took(t)) => {
                        kept_changed.extend(notes_changed(&s.target, &t));
                        settle(true, || undone(s.seq), &s.target, &mut kept_changed);
                    }
                    Some(merge_cut::Pending::Unknown) => {
                        kept_changed.push(merge_cut::unknown_entry(&s.target));
                        settle(true, || undone(s.seq), &s.target, &mut kept_changed);
                    }
                    Some(merge_cut::Pending::Unread) | None => {
                        settle(false, || false, &s.target, &mut kept_changed);
                    }
                }
            }
            // went through its steps above (last first): said to have stopped midway no more
            merge_cut::OP => cut = Some(s.seq),
            "notes_copy" if state == StepState::Done => {
                if let Some(t) = undo_notes(&data, batch_id, s.seq) {
                    kept_changed.extend(notes_changed(&s.target, &t));
                    settle(true, || undone(s.seq), &s.target, &mut kept_changed);
                } else {
                    // the manifest or the brain folder could not be read: nothing taken back
                    settle(false, || undone(s.seq), &s.target, &mut kept_changed);
                }
            }
            _ => {}
        }
    }
    if let Some(seq) = cut {
        let _ = undone(seq);
    }
    Ok((kept_changed, back_next))
}

/// The entry for copied notes changed since the merge, when there are any.
fn notes_changed(target: &str, t: &merge_notes::TookBack) -> Option<Value> {
    (!t.changed.is_empty()).then(|| {
        json!({
            "target": target,
            "kind": "notes_changed",
            "why": "複製過去的筆記合併後改過，留在原地",
            "files": t.changed,
        })
    })
}

/// c2f0b L1: a step counts as moved only when the journal says it moved (`Ok(true)`).
fn journal_moved(r: &aib_store::Result<bool>) -> bool {
    matches!(r, Ok(true))
}

/// f163c L1 (abce51ed53): an undo that stops after it claimed the batch hands it back as
/// `partial_undo`, best effort, so a second undo can take it; left `undoing`, one store error
/// would leave the batch never undone. `true` = the store took it.
fn leave_undoing(db: &aib_store::MessageDb, batch_id: &str) -> bool {
    matches!(db.merge_batch_state(batch_id, "partial_undo"), Ok(true))
}

/// The most batches handed back when aibd starts; an undo holds one batch at a time, so more
/// than a few would be a store nobody recognises.
const HAND_BACK_MAX: u32 = 1000;

/// 3e53b L1 (REVIEW-mback62-sec 41f19115): an aibd that was ended (killed, a crash, the
/// machine off) while an undo held a batch left it `undoing` for good: no undo takes an
/// `undoing` batch, so it was neither undone nor able to be. One aibd runs on a machine, so a
/// batch found `undoing` when aibd starts is the last run's, and each is handed back as
/// `partial_undo`, which an undo takes again. A batch found `run` was cut midway the same way
/// ([`merge_cut::hand_back`]). The number handed back.
pub fn hand_back_at_start(db: &aib_store::MessageDb) -> aib_store::Result<usize> {
    let held = db.merge_batches(Some("undoing"), HAND_BACK_MAX)?;
    let cut = db.merge_batches(Some("run"), HAND_BACK_MAX)?;
    let n = held
        .iter()
        .filter(|b| leave_undoing(db, &b.batch_id))
        .count();
    Ok(n + cut
        .iter()
        .filter(|b| merge_cut::hand_back(db, &b.batch_id))
        .count())
}

/// The batch states merge_undo starts from: `done`, or a `partial_undo` tried again.
fn undo_takes(state: &str) -> bool {
    matches!(state, "done" | "partial_undo")
}

/// L1: a put-back counts only when the store took it (`did`) and the step was then marked
/// undone; otherwise the target is listed as kept, so the batch ends `partial_undo`.
fn settle(did: bool, marked: impl FnOnce() -> bool, target: &str, kept: &mut Vec<Value>) {
    if did && marked() {
        return;
    }
    // ebab8 11-26 01:20: a write that failed may take on a second try (`retry`); a target
    // changed since the merge (the other kept entries) stays as it is however often it runs
    kept.push(json!({"target": target, "kind": "write_failed", "why": "這一步還原時寫入失敗，沒有倒回", "retry": true}));
}

/// M2: move one assignment back from the kept role to the merged one; `false` when it was
/// changed since (the merged role's row is back already counts as done). `cut`: the step was
/// left `pending`, so the merged role's row may be gone with the kept one's not there yet.
fn undo_assignment(before: &Value, after: &Value, cut: bool) -> bool {
    let Some(ws) = crate::assign::workspace_db() else {
        return false;
    };
    let (Some(node), Some(seat), Some(old), Some(keep)) = (
        before["node"].as_str(),
        before["seat"].as_str(),
        before["role"].as_str(),
        after["role"].as_str(),
    ) else {
        return false;
    };
    let Ok(rows) = ws.list(Some(node), Some(seat)) else {
        return false;
    };
    let has = |r: &str| rows.iter().any(|x| x.role == r);
    if has(old) {
        return true;
    }
    let keep_was_there = before["keep_was_there"].as_bool().unwrap_or(true);
    if !has(keep) && !keep_was_there && !cut {
        return false;
    }
    let keep_row = rows.iter().find(|x| x.role == keep).cloned();
    // the kept role's row first (the node's limit counts rows), then the merged one's back
    if !keep_was_there && ws.remove(node, seat, keep).is_err() {
        return false;
    }
    let back = ws.add(aib_store::AssignRow {
        node_id: node.to_string(),
        seat_id: seat.to_string(),
        role: old.to_string(),
        created: before["created"].as_str().unwrap_or_default().to_string(),
        by_key: before["by_key"].as_str().unwrap_or_default().to_string(),
    });
    if matches!(back, Ok(aib_store::Added::New | aib_store::Added::Exists)) {
        return true;
    }
    if let (false, Some(k)) = (keep_was_there, keep_row) {
        let _ = ws.add(k);
    }
    false
}

/// `merge_log {limit?, batch_id?}`.
pub async fn log(st: AppState, body: Value) -> Response {
    if let Err(r) = only_keys(&body, &["type", "limit", "batch_id", "idem_key"]) {
        return *r;
    }
    let limit = body
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(20, |n| u32::try_from(n.min(100)).unwrap_or(20));
    let batch_id = body
        .get("batch_id")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let st2 = st.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, Box<Response>> {
        let batches = match batch_id {
            Some(id) => {
                let Some(b) = st2.messages.merge_batch(&id).map_err(|_| {
                    Box::new(err(StatusCode::INTERNAL_SERVER_ERROR, "store", "讀取失敗"))
                })?
                else {
                    return Err(Box::new(err(
                        StatusCode::NOT_FOUND,
                        "batch_unknown",
                        "找不到這一批合併紀錄",
                    )));
                };
                vec![b]
            }
            None => st2.messages.merge_batches(None, limit).map_err(|_| {
                Box::new(err(StatusCode::INTERNAL_SERVER_ERROR, "store", "讀取失敗"))
            })?,
        };
        let now = now_i64();
        let mut out = Vec::with_capacity(batches.len());
        for b in batches {
            let steps = st2.messages.merge_steps(&b.batch_id).unwrap_or_default();
            let can_undo = undo_takes(&b.state) && b.keep_until.is_none_or(|k| now <= k);
            let cut = merge_cut::left(&steps).filter(|_| b.state == "partial_undo");
            let steps_json: Vec<Value> = steps
                .into_iter()
                .map(|s| {
                    json!({
                        "seq": s.seq,
                        "op": s.op,
                        "target": s.target,
                        "state": s.state,
                    })
                })
                .collect();
            let mut row = json!({
                "batch_id": b.batch_id,
                "kind": b.kind,
                "by_key": b.by_key,
                "at": b.at,
                "state": b.state,
                "keep_until": b.keep_until,
                "can_undo": can_undo,
                "steps": steps_json,
            });
            if let Some(n) = cut {
                row["stopped_midway"] = json!(true);
                row["retry"] = json!(n);
            }
            out.push(row);
        }
        Ok(json!({"batches": out}))
    })
    .await;
    match res {
        Ok(Ok(v)) => (StatusCode::OK, Json(v)).into_response(),
        Ok(Err(r)) => *r,
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "internal", "查詢失敗"),
    }
}

/// `merge_undo {batch_id, ticket?}`.
pub async fn undo(st: AppState, body: Value, by: String) -> Response {
    if let Err(r) = only_keys(&body, &["type", "batch_id", "ticket", "idem_key"]) {
        return *r;
    }
    let Some(batch_id) = body
        .get("batch_id")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        return bad("batch_id", "請指定 batch_id");
    };
    let ticket = body
        .get("ticket")
        .and_then(Value::as_str)
        .map(str::to_owned);

    let batch = match st.messages.merge_batch(&batch_id) {
        Ok(Some(b)) => b,
        Ok(None) => {
            return err(
                StatusCode::NOT_FOUND,
                "batch_unknown",
                "找不到這一批合併紀錄",
            )
        }
        Err(_) => return err(StatusCode::INTERNAL_SERVER_ERROR, "store", "讀取失敗"),
    };
    // a partial undo is undone again: the steps already back are skipped, a failed write is
    // tried once more, a target changed since stays (ebab8 11-26 01:20)
    if !undo_takes(&batch.state) {
        return err(StatusCode::CONFLICT, "batch_state", "這一批目前不能還原");
    }
    let now = now_i64();
    if batch.keep_until.is_some_and(|k| now > k) {
        return err(StatusCode::CONFLICT, "undo_expired", "已經過了還原期限");
    }

    if merge_plan::needs_owner(&batch.kind) {
        let plan: Value = serde_json::from_str(&batch.plan_json).unwrap_or(Value::Null);
        let groups_len = plan["groups"].as_array().map_or(0, Vec::len);
        let (seats_next_open, days) = count_seats_and_days(&plan);
        let net = if batch.kind == "persona" {
            net_revoked_in(&st, &batch.batch_id)
        } else {
            0
        };
        let Some(words) = merge_plan::window_text(
            &batch.kind,
            true,
            groups_len,
            seats_next_open,
            days,
            &batch.plan_sha,
            net,
        ) else {
            return bad("window_too_long", "驗證視窗文字過長");
        };
        let op = if batch.kind == "persona" {
            OP_PERSONA
        } else {
            OP_BRAIN
        };
        let ask = crate::owner_ok::Ask {
            category: aib_approve::category::Category::Command,
            operation: op,
            resource: words, // M1 undo
            params: serde_json::to_vec(&json!({"batch_id": batch.batch_id})).unwrap_or_default(),
            by: by.clone(),
        };
        match ticket {
            None => return crate::repos::asked(&ask),
            Some(t) => {
                if !crate::owner_ok::approved_for(&t, &ask) {
                    return crate::repos::not_approved();
                }
            }
        }
    }

    let st2 = st.clone();
    let res = tokio::task::spawn_blocking(move || execute_undo(&st2, &batch)).await;
    match res {
        Ok(Ok(v)) => (StatusCode::OK, Json(v)).into_response(),
        Ok(Err(r)) => *r,
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "internal", "還原失敗"),
    }
}

#[cfg(test)]
mod tests {
    use super::settle;

    #[test]
    fn a_revoke_stopped_partway_still_counts_the_rows_it_took() {
        // f163c L1 / c2f0b N1 (9bfe2f1bc5): 2 rows, 1 taken, then the store failed
        assert_eq!(
            revoked_count("pending", 2, Some(1)),
            1,
            "reason: partial_revoke_unreported"
        );
        assert_eq!(revoked_count("pending", 2, Some(2)), 0);
        assert_eq!(
            revoked_count("pending", 2, None),
            2,
            "reason: unread_counted_as_none"
        );
        assert_eq!(revoked_count("done", 2, Some(2)), 2);
        assert_eq!(revoked_count("undone", 3, Some(0)), 3);
    }

    #[test]
    fn a_put_back_counts_only_when_the_store_took_it_and_the_journal_says_undone() {
        let mut kept = Vec::new();
        settle(true, || true, "t1", &mut kept);
        assert!(kept.is_empty());
        settle(false, || true, "t2", &mut kept);
        settle(true, || false, "t3", &mut kept);
        let t: Vec<_> = kept.iter().map(|k| k["target"].clone()).collect();
        assert_eq!(t, vec!["t2", "t3"]);
        // ebab8 11-26 01:20: a failed write is one a second undo may still take
        assert!(
            kept.iter().all(|k| k["retry"] == true),
            "reason: write_failure_not_retryable {kept:?}"
        );
        // fc7f9 11-26 02:46: the page writes each kept entry from its kind
        assert!(
            kept.iter().all(|k| k["kind"] == "write_failed"),
            "reason: kept_without_kind {kept:?}"
        );
    }

    #[test]
    fn a_step_counts_as_undone_only_when_the_journal_moved_it() {
        // c2f0b L1 (4acd150faf): Ok(false) = the journal did not move the step
        assert!(journal_moved(&Ok(true)));
        assert!(!journal_moved(&Ok(false)), "reason: ok_false_counted");
        assert!(!journal_moved(&Err(aib_store::StoreError::Invalid("x"))));
    }

    /// 3e53b L1 (REVIEW-mback62-sec 41f19115): what the last aibd left `undoing` is handed
    /// back when aibd starts, and nothing else is touched.
    #[test]
    fn a_batch_the_last_aibd_left_undoing_is_handed_back_at_start() {
        let d = tempfile::tempdir().unwrap();
        let m = aib_store::MessageDb::open(&d.path().join("m.db")).unwrap();
        let all: [(&str, i64); 5] = [
            ("mb_run", 1),
            ("mb_done", 2),
            ("mb_held", 3),
            ("mb_held2", 4),
            ("mb_undone", 5),
        ];
        for (id, at) in all {
            m.merge_batch_begin(MergeBatch {
                batch_id: id.into(),
                kind: "role".into(),
                by_key: "page:test".into(),
                at,
                state: "run".into(),
                plan_json: "{}".into(),
                plan_sha: "0".repeat(64),
                keep_until: None,
            })
            .unwrap();
        }
        for id in ["mb_done", "mb_held", "mb_held2", "mb_undone"] {
            assert!(m.merge_batch_state(id, "done").unwrap());
        }
        for id in ["mb_held", "mb_held2", "mb_undone"] {
            assert!(m.merge_batch_state(id, "undoing").unwrap());
        }
        assert!(m.merge_batch_state("mb_undone", "undone").unwrap());
        assert_eq!(
            hand_back_at_start(&m).unwrap(),
            3,
            "reason: not_handed_back"
        );
        let state = |id: &str| m.merge_batch(id).unwrap().unwrap().state;
        for id in ["mb_held", "mb_held2"] {
            assert_eq!(state(id), "partial_undo", "reason: left_undoing {id}");
            assert!(undo_takes(&state(id)), "reason: never_undone_again {id}");
        }
        // no aibd runs it any more, and it has no step: it did nothing (its steps: merge_cut)
        assert_eq!(
            state("mb_run"),
            "failed",
            "reason: a_cut_batch_left_running"
        );
        assert_eq!(state("mb_done"), "done", "reason: a_done_batch_was_touched");
        assert_eq!(
            state("mb_undone"),
            "undone",
            "reason: an_undone_batch_was_touched"
        );
        // a second start finds nothing held
        assert_eq!(hand_back_at_start(&m).unwrap(), 0);
        // and aibd does it where it opens the store, before it serves anything
        let src = include_str!("server.rs").replace("\r\n", "\n");
        let open = src.find("aib_store::MessageDb::open(&mp)").expect("open");
        let bind = src.find("TcpListener::bind(cfg.bind)").expect("bind");
        // only once this aibd holds the single-instance lock: a second aibd never gets here,
        // so an undo the running one holds is not handed back under it (3e53b N1)
        let lock = src
            .find("let _lock = instance_lock_waiting(&run_dir.join(\"aibd.lock\")).await?;")
            .expect("lock");
        assert!(lock < open, "reason: store_opened_before_the_lock");
        assert!(
            src[open..bind].contains("crate::merge_acts::hand_back_at_start(&db)"),
            "reason: not_run_at_start"
        );
    }

    #[test]
    fn an_undo_that_stops_after_its_claim_hands_the_batch_back_for_another_try() {
        // f163c L1 (abce51ed53): a store error after the claim must not leave it undoing
        let d = tempfile::tempdir().unwrap();
        let m = aib_store::MessageDb::open(&d.path().join("m.db")).unwrap();
        m.merge_batch_begin(MergeBatch {
            batch_id: "mb_1".into(),
            kind: "role".into(),
            by_key: "page:test".into(),
            at: 1,
            state: "run".into(),
            plan_json: "{}".into(),
            plan_sha: "0".repeat(64),
            keep_until: None,
        })
        .unwrap();
        assert!(m.merge_batch_state("mb_1", "done").unwrap());
        assert!(m.merge_batch_state("mb_1", "undoing").unwrap());
        assert!(leave_undoing(&m, "mb_1"), "reason: claim_kept");
        let b = m.merge_batch("mb_1").unwrap().unwrap();
        assert!(
            undo_takes(&b.state),
            "reason: never_undone_again {}",
            b.state
        );
        // nothing to hand back once the batch is not undoing
        assert!(!leave_undoing(&m, "mb_1"));
    }

    #[test]
    fn an_undo_starts_from_a_done_batch_or_a_partial_undo_tried_again() {
        assert!(undo_takes("done"));
        assert!(
            undo_takes("partial_undo"),
            "reason: partial_undo_not_retryable"
        );
        for s in ["run", "failed", "undoing", "undone", ""] {
            assert!(!undo_takes(s), "reason: undo_from_{s}");
        }
    }

    use super::*;

    #[test]
    fn clean_name_strips_invisible_format_chars_and_bounds_length() {
        let bidi = "架構師\u{202E}abc";
        assert_eq!(clean_name(bidi).unwrap(), "架構師abc");
        let twenty = "一二三四五六七八九十一二三四五六七八九十";
        assert_eq!(clean_name(twenty).unwrap(), twenty);
        let twenty_one = "一二三四五六七八九十一二三四五六七八九十一";
        assert_eq!(clean_name(twenty_one), Err("name"));
    }

    #[test]
    fn notes_check_counts_files_and_flags_icloud_placeholders() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.md"), "hello").unwrap();
        std::fs::write(d.path().join(".b.md.icloud"), "placeholder").unwrap();
        let c = scan_brain_notes(d.path());
        assert_eq!(c.files, 1);
        assert_eq!(c.bytes, 5);
        assert_eq!(c.cloud_placeholders, 1);
        assert!(!c.over_limit);
    }
}
