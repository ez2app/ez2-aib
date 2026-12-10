//! 「把主機交給一位夥伴管」 on the built-in page, read-only half (B3 slice 1; DESIGN-hostmode-
//! 3e53b-1123 r5 §2 / 13.3; IFACE-host-handoff-c2f0b-1128; ebab8 + 3e53b 11-28 21:39 Q1–Q4).
//! `POST /api/v1/act` from the built-in page in this pairing only:
//!
//! - `{"type":"managed_host_list"}`: the machines already handed to a partner (the
//!   `managed_hosts` rows), with the pinned address, user and the host key's fingerprint.
//! - `{"type":"managed_host_candidates","kind":"test"}`: aibd's own pinned test machines
//!   (`<data>/trusted/hosts.json`), each with its name, OS, whether it is already handed over and
//!   why not; never where or as whom (HM14, [`crate::managed_test::candidates`]).
//!
//! - `{"type":"managed_host_add","from":"trusted","name":…,"ticket"?}` (slice 2, 13.7 / 13.8 L5):
//!   the owner's login reads the machine (its host key must be the pinned one), the window shows
//!   the real address, the host key's fingerprint, the partner key's fingerprint and the whole
//!   line; with the approved ticket the machine's `authorized_keys` is read for the snapshot (L6),
//!   the partner line is written by the fixed script and the row is added.
//! - `{"type":"managed_host_remove","id":…,"ticket"?}`: the same read, the window, the fixed
//!   removal of the partner key's marked lines; what the file holds then is compared with the
//!   snapshot and every line added in between is answered as `extra_lines` (HM18).
//!
//! The owner's login is used only for those fixed commands (as `test_host_web`'s, whose ssh
//! helpers these are); the first version hands over Mac test machines only (`/bin/sh` there).
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

pub const LIST: &str = "managed_host_list";
pub const PARTNER_PUBLIC: &str = "managed_host_partner_public";
pub const CANDIDATES: &str = "managed_host_candidates";
pub const ADD: &str = "managed_host_add";

/// Whether `managed_host_add {from:"trusted"}` hands a machine of aibd's test machine list to a
/// partner. Closed (3e53b REVIEW-hostb3 M1, choice 甲; Andy 11-28 21:44): those are the receipt
/// machines, and a partner with a shell there makes their receipts no evidence. Opens only
/// with a reviewed change once the handoff target is the test containers this flow makes.
pub const TRUSTED_HANDOFF_OPEN: bool = false;
pub const REMOVE: &str = "managed_host_remove";

/// The owner operation that writes the partner's line to a test machine (13.8 L5).
pub const OP_ADD: &str = "host.partner_add";
/// The owner operation that takes it away (13.8 L6).
pub const OP_REMOVE: &str = "host.partner_remove";

/// B3 slice 3: every row a host seat is opened with is a handoff target (closed comparison).
pub fn all_handoff_targets(rows: &[aib_store::managed_test::ManagedHost]) -> bool {
    !rows.is_empty()
        && rows
            .iter()
            .all(|h| crate::managed_test::handoff_target(&h.kind))
}

/// The owner operation that opens a host seat with its hosts (B3 slice 3).
pub const OP_OPEN_HOST: &str = "seat.open_host";

/// The window's ask for a host seat (3e53b PRE-READ-host-b2b4 r1 L2): the ticket is bound to
/// the brand, the model, the persona, the mode and every host's id, address and host key
/// fingerprint, so another host, model or persona is another ask.
pub fn open_host_ask(
    provider: &str,
    model: Option<&str>,
    persona_uid: &str,
    persona_name: &str,
    hosts: &[aib_store::managed_test::ManagedHost],
    by: String,
) -> crate::owner_ok::Ask {
    let hs: Vec<Value> = hosts
        .iter()
        .map(|h| {
            json!({"id": h.id, "name": h.name, "addr": h.addr, "port": h.port, "user": h.user,
                "fingerprint": crate::test_host_add::fingerprint(&h.hostkey).unwrap_or_default()})
        })
        .collect();
    let params = json!({
        "kind": "open_host", "provider": provider, "model": model, "persona_uid": persona_uid,
        "persona_name": persona_name, "mode": "host", "hosts": hs,
    });
    let n = hosts.len().to_string();
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_OPEN_HOST,
        resource: crate::owner_ok::fixed_then_name(
            &[provider, persona_uid, "管理主機", n.as_str(), "台"],
            persona_name,
        ),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// A page's 重開 / 換模型 / 清對話 of a host seat (c2f0b DESIGN-host-reopen-owner r1, 3e53b
/// PREREAD-host-reopen-owner 11-29 conditions 1–3): a new ticket each time, never the open's,
/// bound as the open's is (brand, model, persona, every host's id, address and host key
/// fingerprint as they are now) and to the seat and the act; 換模型 binds the new model.
pub fn reopen_host_ask(
    (seat_id, act): (&str, &str),
    provider: &str,
    model: Option<&str>,
    persona_uid: &str,
    persona_name: &str,
    hosts: &[aib_store::managed_test::ManagedHost],
    by: String,
) -> crate::owner_ok::Ask {
    let mut a = open_host_ask(provider, model, persona_uid, persona_name, hosts, by);
    let mut params: Value = serde_json::from_slice(&a.params).unwrap_or_default();
    params["kind"] = json!("reopen_host");
    params["act"] = json!(act);
    params["seat_id"] = json!(seat_id);
    let code: String = seat_id
        .strip_prefix("seat_")
        .unwrap_or(seat_id)
        .chars()
        .take(5)
        .collect();
    let n = hosts.len().to_string();
    a.resource = crate::owner_ok::fixed_then_name(
        &[
            provider,
            persona_uid,
            "重開管主機席",
            code.as_str(),
            act,
            n.as_str(),
            "台",
        ],
        persona_name,
    );
    a.params = serde_json::to_vec(&params).unwrap_or_default();
    a
}

/// One add or removal at a time (the row and the machine's file stay in step).
static ROW_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn refuse(status: StatusCode, reason: &str) -> Response {
    let message = match reason {
        "page_only" => {
            "machines are handed to a partner from the built-in page in this pairing only"
        }
        "pair_carried" => {
            "this page's pairing was carried over an update: pair this page again, then send it again"
        }
        "kind" => "body must be {type, kind}; kind is \"test\" in this version",
        "add_body" => "body must be {type, from:\"trusted\", name, ticket?}",
        "remove_body" => "body must be {type, id, ticket?}",
        "host_not_in_list" => "that machine is not on aibd's test machine list",
        "host_addr_refused" => "that machine's address is one aibd never connects to",
        "host_name_taken" => "that machine is already handed to a partner",
        "handoff_target_pending" => "handing a machine to a partner opens with the test containers this flow makes; not in this version",
        "host_unknown" => "no machine handed to a partner has that id",
        "host_key_unreachable" => "the owner's login to that machine did not answer",
        "host_verify_failed" => "that machine is not the one pinned (address, user or host key)",
        "write_failed" => "the partner's line could not be written on that machine",
        "remove_failed" => "the partner's line could not be taken away on that machine",
        _ => "the machines handed to a partner could not be read",
    };
    let code = match status {
        StatusCode::BAD_REQUEST => "invalid_request",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::CONFLICT => "conflict",
        StatusCode::BAD_GATEWAY => "upstream",
        StatusCode::INTERNAL_SERVER_ERROR => "internal",
        _ => "forbidden",
    };
    (
        status,
        Json(json!({"code": code, "reason": reason, "message": message,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

pub(crate) fn refuse_page_only() -> Response {
    refuse(StatusCode::FORBIDDEN, "page_only")
}

/// The built-in page whose pairing was carried over an update (ebab8 11-29 07:35: Andy pressed
/// 登記 once for nothing, `page_only` read as 「不是內建頁」): refused as before, with a reason
/// of its own, so the page can say 「重新配對」. It says only that this pairing is from before
/// the update, which `GET pair/status` (`carried`) already tells this same page; a page held
/// as a user folder page is still told `page_only` and nothing more.
pub(crate) fn refuse_pair_carried() -> Response {
    refuse(StatusCode::FORBIDDEN, "pair_carried")
}

/// Whether a refusal of `page` is [`refuse_pair_carried`]'s: its pairing was carried over an
/// update and it is not held as a user folder page.
pub(crate) fn only_carried(user_page: bool, carried: bool) -> bool {
    carried && !user_page
}

/// One `managed_hosts` row as the page is told it. `via` is the jump's row id (a `server` row
/// on the same list) or null when reached straight, so the page can hang a site's containers
/// under their server's card (fc7f9 11-29); the jump's user is not said.
fn row(h: &aib_store::managed_test::ManagedHost) -> Value {
    json!({
        "id": h.id, "name": h.name, "addr": h.addr, "port": h.port, "user": h.user,
        "hostkey_sha256": crate::test_host_add::fingerprint(&h.hostkey).unwrap_or_default(),
        "kind": h.kind, "source": h.source, "via": h.via,
    })
}

/// [`row`]s, a server's with its last check (`reach`; null: none that counts). Only shown: nothing is
/// allowed by it ([`crate::host_reach`]).
fn rows_with(
    hs: &[aib_store::managed_test::ManagedHost],
    last: &std::collections::BTreeMap<String, Value>,
) -> Vec<Value> {
    hs.iter()
        .map(|h| {
            let mut v = row(h);
            if h.kind == crate::managed_server::KIND {
                v["reach"] = last.get(&h.name).cloned().unwrap_or_default();
            }
            v
        })
        .collect()
}

fn partner_public_reply(public: String) -> Result<Value, &'static str> {
    let fingerprint = crate::test_host_add::fingerprint(&public).ok_or("bad_public_key")?;
    Ok(json!({"public_key": public, "fingerprint": fingerprint}))
}

pub async fn partner_public(st: AppState) -> Response {
    let data = crate::registry::data_of(&st);
    let result = tokio::task::spawn_blocking(move || {
        let (_, keygen) = crate::test_host_web::programs()?;
        partner_public_reply(crate::managed_test::ensure_partner_key(&data, &keygen)?)
    })
    .await
    .unwrap_or(Err("store"));
    match result {
        Ok(reply) => Json(reply).into_response(),
        Err(why) => refuse(status_of(why), why),
    }
}

pub async fn list(st: AppState) -> Response {
    let (db, data) = (st.messages.clone(), crate::registry::data_of(&st));
    let got = tokio::task::spawn_blocking(move || {
        db.managed_host_list().map(|hs| {
            let last = crate::host_reach::last_in(&data, &crate::managed_server::servers(&hs));
            rows_with(&hs, &last)
        })
    })
    .await;
    match got {
        Ok(Ok(hosts)) => Json(json!({ "hosts": hosts })).into_response(),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "store"),
    }
}

/// `managed_host_candidates`: the test containers this flow made (`kind == test_container`,
/// registered by the step that makes one), never any other kind (3e53b PRE-READ-host-b2b4 r1:
/// a closed comparison, the host they run on is `server` and never offered). Name only.
pub fn container_candidates(rows: &[aib_store::managed_test::ManagedHost]) -> Value {
    let hosts: Vec<Value> = rows
        .iter()
        .filter(|h| crate::managed_test::handoff_target(&h.kind))
        .map(|h| json!({"name": h.name, "os": "linux", "already": false}))
        .collect();
    json!({ "hosts": hosts })
}

pub async fn candidates(st: AppState, body: &Value) -> Response {
    if body.get("kind").and_then(Value::as_str) != Some("test") {
        return refuse(StatusCode::BAD_REQUEST, "kind");
    }
    let db = st.messages.clone();
    match tokio::task::spawn_blocking(move || db.managed_host_list()).await {
        Ok(Ok(rows)) => Json(container_candidates(&rows)).into_response(),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "store"),
    }
}

/// Why a step failed, as the page is told.
fn status_of(why: &str) -> StatusCode {
    match why {
        "host_unknown" => StatusCode::NOT_FOUND,
        "host_key_unreachable"
        | "write_failed"
        | "remove_failed"
        | "remove_unverified"
        | "ssh_words_unknown"
        | "site_key_still_opens" => StatusCode::BAD_GATEWAY,
        "store"
        | "keygen_failed"
        | "key_unsafe"
        | "bad_public_key"
        | "partner_key_half"
        | "no_home"
        | "system_dir_unreadable" => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::CONFLICT,
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct AddRaw {
    #[serde(rename = "type")]
    _kind: String,
    from: String,
    name: String,
    #[serde(default)]
    ticket: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveRaw {
    #[serde(rename = "type")]
    _kind: String,
    id: String,
    #[serde(default)]
    ticket: Option<String>,
}

/// The owner's login to the machine named `name`, read now: it must reach the pinned address,
/// port and user, and the host key it reads must be the pinned one.
fn reach(
    data: &std::path::Path,
    name: &str,
    pinned: (&str, u16, &str, &str),
) -> Result<(crate::test_host_add::Machine, crate::test_host_add::Read), &'static str> {
    let (ssh, _) = crate::test_host_web::programs()?;
    let m = crate::test_host_web::machines_now(data)
        .ok_or("no_home")?
        .into_iter()
        .find(|(n, _)| n == name)
        .and_then(|(_, m)| m.ok())
        .ok_or("host_verify_failed")?;
    let (addr, port, user, _) = pinned;
    if m.hostname != addr || m.port != port || m.user != user {
        return Err("host_verify_failed");
    }
    let r = crate::test_host_web::probe(&ssh, &m).map_err(|_| "host_key_unreachable")?;
    same_key(&r.hostkey, pinned.3)?;
    Ok((m, r))
}

/// The host key the owner's login read must be the pinned one, whole (`host_verify_failed`).
fn same_key(read: &str, pinned: &str) -> Result<(), &'static str> {
    if read.is_empty() || read != pinned {
        return Err("host_verify_failed");
    }
    Ok(())
}

/// One fixed script on `m` through the owner's login, `input` on its standard input.
fn owner_run(
    m: &crate::test_host_add::Machine,
    script: &str,
    input: Option<String>,
) -> Option<(bool, String)> {
    let (ssh, _) = crate::test_host_web::programs().ok()?;
    let (home, _) = crate::test_host_web::owner()?;
    let known = std::path::Path::new(&home).join(".ssh").join("known_hosts");
    let cmd = crate::test_host_add::remote_command(script)?;
    let args = crate::test_host_add::login_args(m, &known, &cmd).ok()?;
    crate::test_host_web::run(&ssh, &args, input)
}

/// The window's ask for `operation` on `m`: the real address, the host key's fingerprint, and
/// for an add the partner key's fingerprint and the whole line (13.8 L5).
fn ask(
    operation: &'static str,
    name: &str,
    m: &crate::test_host_add::Machine,
    hostkey: &str,
    partner: Option<(&str, &str)>,
    by: String,
) -> crate::owner_ok::Ask {
    let fp = crate::test_host_add::fingerprint;
    let mut params = json!({
        "name": name, "hostname": m.hostname, "port": m.port, "user": m.user,
        "hostkey": hostkey, "fingerprint": fp(hostkey).unwrap_or_default(),
    });
    if let Some((public, line)) = partner {
        params["partner_fingerprint"] = json!(fp(public).unwrap_or_default());
        params["line"] = json!(line);
    }
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation,
        resource: format!("{}@{}:{}", m.user, m.hostname, m.port),
        params: serde_json::to_vec(&params).unwrap_or_default(),
        by,
    }
}

/// `h_` and 16 hex.
fn new_id() -> Result<String, &'static str> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|_| "store")?;
    Ok(format!(
        "h_{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

/// `managed_host_add`, for the built-in page `by`.
pub async fn add(st: AppState, body: Value, by: String) -> Response {
    // a managed server by hand (6770f, ebab8 11-28 21:56): registered only, kind server
    if crate::managed_server::is_manual(&body) {
        return crate::managed_server::add(st, body, by).await;
    }
    let Some(req) = serde_json::from_value::<AddRaw>(body)
        .ok()
        .filter(|r| r.from == "trusted" && (1..=64).contains(&r.name.len()))
    else {
        return refuse(StatusCode::BAD_REQUEST, "add_body");
    };
    if !TRUSTED_HANDOFF_OPEN {
        return refuse(StatusCode::CONFLICT, "handoff_target_pending");
    }
    let data = crate::registry::data_of(&st);
    let db = st.messages.clone();
    let (d, name, db2) = (data.clone(), req.name.clone(), db.clone());
    let facts = tokio::task::spawn_blocking(move || {
        let file = d
            .join(crate::trusted_hosts::DIR)
            .join(crate::trusted_hosts::FILE);
        let trusted = crate::trusted_hosts::load(&file)
            .map(|(l, _)| l)
            .map_err(|_| "host_not_in_list")?;
        let own = crate::host_addr::own_addresses().unwrap_or_default();
        let h = crate::managed_test::from_trusted(&trusted, &own, &name)?.clone();
        if db2
            .managed_host_list()
            .map_err(|_| "store")?
            .iter()
            .any(|x| x.name == h.name)
        {
            return Err("host_name_taken");
        }
        let (m, r) = reach(&d, &h.name, (&h.hostname, h.port, &h.user, &h.hostkey))?;
        let (_, keygen) = crate::test_host_web::programs()?;
        let public = crate::managed_test::ensure_partner_key(&d, &keygen)?;
        let words = crate::managed_test::key_words(&public).ok_or("bad_public_key")?;
        let line = crate::managed_test::format_partner_line(&r.from, &words)?;
        Ok((h, m, line, public))
    })
    .await
    .unwrap_or(Err("store"));
    let (h, m, line, public) = match facts {
        Ok(f) => f,
        Err(why) => return refuse(status_of(why), why),
    };
    let a = ask(
        OP_ADD,
        &h.name,
        &m,
        &h.hostkey,
        Some((&public, &line)),
        by.clone(),
    );
    let Some(ticket) = req.ticket else {
        return crate::repos::asked(&a);
    };
    if !crate::owner_ok::approved_for(&ticket, &a) {
        return crate::repos::not_approved();
    }
    let key_path = crate::managed_test::partner_key_path(&data);
    let done = tokio::task::spawn_blocking(move || {
        let _held = ROW_LOCK.lock().map_err(|_| "store")?;
        let before = match owner_run(&m, crate::managed_test::AK_READ, None) {
            Some((true, text)) => text,
            _ => return Err("host_key_unreachable"),
        };
        match owner_run(
            &m,
            crate::managed_test::PARTNER_ADD,
            Some(format!("{line}\n")),
        ) {
            Some((true, out)) if out.trim() == "ADDED 1" => {}
            _ => return Err("write_failed"),
        }
        let row = aib_store::managed_test::ManagedHost {
            id: new_id()?,
            name: h.name.clone(),
            addr: h.hostname.clone(),
            port: h.port,
            user: h.user.clone(),
            hostkey: h.hostkey.clone(),
            // a receipt machine is never a handoff target: even if this path were opened by
            // mistake the row could not be offered, assigned or run on (closed comparison)
            kind: "server".into(),
            source: "trusted".into(),
            key_path: key_path.to_string_lossy().into_owned(),
            added_at: now_unix(),
            added_by: by.clone(),
            via: None,
            hop_user: None,
        };
        let saved = crate::managed_test::save_snapshot(&db, &h.name, &before, row.added_at)
            .and_then(|()| db.managed_host_add(&row));
        if saved.is_err() {
            // no row, no line: take the line away again (best effort, the next add rewrites it)
            let words = crate::managed_test::key_words(&public).unwrap_or_default();
            let _ = owner_run(
                &m,
                crate::managed_test::PARTNER_REMOVE,
                Some(format!("{words}\n")),
            );
            return Err("store");
        }
        Ok((row.id, crate::receipt_link::key_id(&public), by))
    })
    .await
    .unwrap_or(Err("store"));
    match done {
        Ok((id, key_id, by)) => {
            crate::seats::side_event(
                &st,
                "host",
                "host.partner_added",
                json!({"id": id, "name": req.name, "key_id": key_id, "by": by}),
            )
            .await;
            Json(json!({"done": true, "id": id})).into_response()
        }
        Err(why) => refuse(status_of(why), why),
    }
}

/// `managed_host_remove`, for the built-in page `by`.
pub async fn remove(st: AppState, body: Value, by: String) -> Response {
    let Some(req) = serde_json::from_value::<RemoveRaw>(body)
        .ok()
        .filter(|r| (1..=40).contains(&r.id.len()))
    else {
        return refuse(StatusCode::BAD_REQUEST, "remove_body");
    };
    // n=62: a registered site container goes over its jump (the row says so, never the body)
    let (db0, id0) = (st.messages.clone(), req.id.clone());
    let site = tokio::task::spawn_blocking(move || {
        db0.managed_host_get(&id0)
            .ok()
            .flatten()
            .is_some_and(|r| crate::site_revoke::is_site_row(&r))
    })
    .await
    .unwrap_or(false);
    if site {
        return remove_site(st, req.id, req.ticket, by).await;
    }
    let data = crate::registry::data_of(&st);
    let db = st.messages.clone();
    let (d, id, db2) = (data.clone(), req.id.clone(), db.clone());
    let facts = tokio::task::spawn_blocking(move || {
        let row = db2
            .managed_host_get(&id)
            .map_err(|_| "store")?
            .ok_or("host_unknown")?;
        let (m, _) = reach(
            &d,
            &row.name,
            (&row.addr, row.port, &row.user, &row.hostkey),
        )?;
        let (_, keygen) = crate::test_host_web::programs()?;
        let public = crate::managed_test::ensure_partner_key(&d, &keygen)?;
        let words = crate::managed_test::key_words(&public).ok_or("bad_public_key")?;
        Ok((row, m, words))
    })
    .await
    .unwrap_or(Err("store"));
    let (row, m, words) = match facts {
        Ok(f) => f,
        Err(why) => return refuse(status_of(why), why),
    };
    let a = ask(OP_REMOVE, &row.name, &m, &row.hostkey, None, by.clone());
    let Some(ticket) = req.ticket else {
        return crate::repos::asked(&a);
    };
    if !crate::owner_ok::approved_for(&ticket, &a) {
        return crate::repos::not_approved();
    }
    let name = row.name.clone();
    let done = tokio::task::spawn_blocking(move || {
        let _held = ROW_LOCK.lock().map_err(|_| "store")?;
        let out = match owner_run(
            &m,
            crate::managed_test::PARTNER_REMOVE,
            Some(format!("{words}\n")),
        ) {
            Some((true, out)) => out,
            _ => return Err("remove_failed"),
        };
        let now = crate::managed_test::removed_then_file(&out).ok_or("remove_failed")?;
        let outcome = crate::managed_test::revoke_and_diff_from_db(&db, &row.name, now)
            .map_err(|_| "store")?;
        db.managed_host_remove(&row.id).map_err(|_| "store")?;
        // B3 slice 3: it leaves every seat it was assigned to; slice 4: its runs are stopped
        db.seat_hosts_drop_host(&row.id).map_err(|_| "store")?;
        crate::host_exec::stop_host(&row.id);
        Ok(outcome.added)
    })
    .await
    .unwrap_or(Err("store"));
    match done {
        Ok(extra) => {
            crate::seats::side_event(
                &st,
                "host",
                "host.partner_removed",
                json!({"id": req.id, "name": name, "extra": extra.len(), "by": by}),
            )
            .await;
            Json(json!({"done": true, "removed": true, "extra_lines": extra})).into_response()
        }
        Err(why) => refuse(status_of(why), why),
    }
}

/// n=62 `managed_host_remove` of a site container (DESIGN-site-host-revoke-c2f0b-1129 r4): step 0
/// before the window, then its seats lose it and its runs stop whatever comes of it (fail closed),
/// then control / removal / verify over the jump; the row goes only when the key was seen to open
/// the container before and not after.
async fn remove_site(st: AppState, id: String, ticket: Option<String>, by: String) -> Response {
    let data = crate::registry::data_of(&st);
    let db = st.messages.clone();
    let (d, i, db2) = (data.clone(), id.clone(), db.clone());
    // a run is refused only before the window; with the ticket back, a run started while the
    // owner was asked is stopped below, never a refusal (3e53b REVIEW-siterevoke L1)
    let when = if ticket.is_some() {
        crate::site_revoke::When::Approved
    } else {
        crate::site_revoke::When::BeforeWindow
    };
    let planned = tokio::task::spawn_blocking(move || {
        let own = crate::host_addr::own_addresses()?;
        crate::site_revoke::plan(&db2, &d, &own, &i, when)
    })
    .await
    .unwrap_or(Err("store"));
    let plan = match planned {
        Ok(p) => p,
        Err(why) => return refuse(status_of(why), why),
    };
    let a = crate::site_revoke::ask(&plan, by.clone());
    let Some(ticket) = ticket else {
        return crate::repos::asked(&a);
    };
    if !crate::owner_ok::approved_for(&ticket, &a) {
        return crate::repos::not_approved();
    }
    let name = plan.target.name.clone();
    let (d, i) = (data.clone(), id.clone());
    let done = tokio::task::spawn_blocking(move || {
        let _held = ROW_LOCK.lock().map_err(|_| "store")?;
        // read again with the ticket back: a run started while the owner was asked is stopped
        // below, not a refusal (3e53b REVIEW-siterevoke L1); the ticket binds what the window said
        let own = crate::host_addr::own_addresses()?;
        let again =
            crate::site_revoke::plan(&db, &d, &own, &i, crate::site_revoke::When::Approved)?;
        if crate::site_revoke::ask(&again, String::new()).params
            != crate::site_revoke::ask(&plan, String::new()).params
        {
            return Err("site_changed");
        }
        let ssh = crate::host_ssh::system_ssh()?;
        db.seat_hosts_drop_host(&plan.target.id)
            .map_err(|_| "store")?;
        let stopped = crate::host_exec::stop_host(&plan.target.id);
        let ran = crate::site_revoke::carry_out(
            &plan,
            &mut |c| crate::site_revoke::step(&plan, &data, &ssh, c),
            &now_unix,
        );
        // the row goes under the same lock, only when the take-back held
        let gone = ran.is_ok() && db.managed_host_remove(&plan.target.id).is_ok();
        Ok((ran, stopped, gone))
    })
    .await
    .unwrap_or(Err("store"));
    let done = match done {
        Ok((Ok(held), stopped, true)) => Ok((held, stopped)),
        Ok((Ok(held), _, false)) => {
            // 3e53b REVIEW-siterevoke N: the key was seen shut but the row could not be removed:
            // on record as revoked, the row left for the page to show and remove again
            crate::seats::side_event(
                &st,
                "host",
                "host.partner_remove_failed",
                json!({"id": id, "name": name, "by": by, "via": "hop", "why": "store",
                       "steps": held.steps, "seats_dropped": true, "key_seen_shut": true}),
            )
            .await;
            Err("store")
        }
        Ok((Err(f), _, _)) => {
            // 3e53b L2: the attempt is on record (its seats are already gone, the host keeps the
            // login records of the steps it started)
            crate::seats::side_event(
                &st,
                "host",
                "host.partner_remove_failed",
                json!({"id": id, "name": name, "by": by, "via": "hop", "why": f.why,
                       "steps": f.steps, "seats_dropped": true}),
            )
            .await;
            Err(f.why)
        }
        Err(why) => Err(why),
    };
    match done {
        Ok((held, stopped)) => {
            crate::seats::side_event(
                &st,
                "host",
                "host.partner_removed",
                json!({"id": id, "name": name, "by": by, "via": "hop", "verified": true,
                       "steps": held.steps}),
            )
            .await;
            Json(
                json!({"done": true, "removed": true, "verified": true, "path": "hop",
                        "stopped": stopped, "tunnel_left": true,
                        "account_said": held.account_said}),
            )
            .into_response()
        }
        Err(why) => refuse(status_of(why), why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partner_public_response_contains_only_the_public_line_and_fingerprint() {
        let key =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        let reply = super::partner_public_reply(key.into()).unwrap();
        let fingerprint = crate::test_host_add::fingerprint(key).unwrap();
        assert_eq!(
            reply,
            serde_json::json!({"public_key": key, "fingerprint": fingerprint})
        );
        assert!(super::partner_public_reply("not a key".into()).is_err());
    }

    /// 3e53b PRE-READ r1 / REVIEW-hostb3 M1: only a test container this flow made is offered
    /// (a closed comparison: a server row, the host, or any other kind never), and a machine of
    /// aibd's test machine list (a receipt machine) is not handed over in this version.
    #[test]
    fn only_test_containers_are_offered_and_receipt_machines_are_not_handed_over() {
        // black_box: read as the value it is, not folded (clippy assertions_on_constants)
        assert!(
            !std::hint::black_box(TRUSTED_HANDOFF_OPEN),
            "reason: receipt_machine_handed_over"
        );
        let mk = |name: &str, kind: &str| aib_store::managed_test::ManagedHost {
            id: format!("h_{name}"),
            name: name.into(),
            addr: "192.0.2.10".into(),
            port: 22,
            user: "tester".into(),
            hostkey: "ssh-ed25519 AAAA".into(),
            kind: kind.into(),
            source: "trusted".into(),
            key_path: "/d/k".into(),
            added_at: 1,
            added_by: "page:00".into(),
            via: None,
            hop_user: None,
        };
        let v = container_candidates(&[
            mk("box-1", "test_container"),
            mk("host", "server"),
            mk("odd", "test"),
        ]);
        let names: Vec<&str> = v["hosts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|h| h["name"].as_str())
            .collect();
        assert_eq!(names, vec!["box-1"], "reason: not_a_container_offered");
        let text = v.to_string();
        for x in ["192.0.2.10", "tester", "ssh-ed25519"] {
            assert!(!text.contains(x), "reason: candidates_say_where {x}");
        }
    }

    /// 3e53b REVIEW-hostb3 L1: the four acts answer the built-in page in this pairing only;
    /// a user folder page or a pairing carried over an update is refused before anything is read
    /// (the list holds real addresses).
    #[test]
    fn managed_hosts_answer_the_built_in_page_in_this_pairing_only() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let at = src
            .find("            k @ (crate::managed_host_web::LIST\n")
            .expect("reason: arm_moved");
        let arm = &src[at..at + src[at..].find("\n        }\n").unwrap()];
        let gate = arm
            .find("if held_as_user_page(&page).await || page.carried {\n                return crate::managed_host_web::refuse_page_only();")
            .expect("reason: a_user_page_or_a_carried_pairing_reads_managed_hosts");
        let read = arm
            .find("crate::managed_host_web::list(st)")
            .expect("reason: arm_does_not_list");
        assert!(gate < read, "reason: listed_before_the_gate");
        let public = arm
            .find("crate::managed_host_web::partner_public(st)")
            .expect("reason: partner_public_not_dispatched");
        assert!(gate < public, "reason: partner_public_before_the_gate");
    }

    /// B3 slice 3 (3e53b L2): the open's ticket is bound to every host's id, address and host
    /// key fingerprint and to the brand, model and persona: change one and it is another ask.
    #[test]
    fn a_host_seat_ask_is_bound_to_every_host_and_the_whole_open() {
        let mk = |id: &str, addr: &str| aib_store::managed_test::ManagedHost {
            id: id.into(),
            name: format!("box-{id}"),
            addr: addr.into(),
            port: 22,
            user: "tester".into(),
            hostkey: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExampleExam"
                .into(),
            kind: "test_container".into(),
            source: "trusted".into(),
            key_path: "/d/k".into(),
            added_at: 1,
            added_by: "page:00".into(),
            via: None,
            hop_user: None,
        };
        let base = [mk("h_1", "192.0.2.10"), mk("h_2", "192.0.2.11")];
        assert!(all_handoff_targets(&base));
        let mut server = mk("h_3", "192.0.2.12");
        server.kind = "server".into();
        assert!(
            !all_handoff_targets(&[base[0].clone(), server]),
            "reason: server_assigned_to_a_seat"
        );
        assert!(!all_handoff_targets(&[]), "reason: no_hosts_assigned");
        let a = open_host_ask("claude", None, "abcdef", "名", &base, "page:00".into());
        let v: Value = serde_json::from_slice(&a.params).unwrap();
        assert_eq!(v["mode"], "host");
        assert_eq!(
            v["hosts"].as_array().unwrap().len(),
            2,
            "reason: a_host_left_out_of_the_ticket"
        );
        assert!(
            v["hosts"][0]["fingerprint"]
                .as_str()
                .unwrap()
                .starts_with("SHA256:"),
            "reason: no_fingerprint"
        );
        let other = [mk("h_1", "192.0.2.10"), mk("h_2", "192.0.2.99")];
        for b in [
            open_host_ask("claude", None, "abcdef", "名", &base[..1], "page:00".into()),
            open_host_ask("claude", None, "abcdef", "名", &other, "page:00".into()),
            open_host_ask(
                "claude",
                Some("opus"),
                "abcdef",
                "名",
                &base,
                "page:00".into(),
            ),
            open_host_ask("claude", None, "zzzzzz", "名", &base, "page:00".into()),
        ] {
            assert_ne!(
                a.params, b.params,
                "reason: ticket_not_bound_to_the_whole_open"
            );
        }
        // c2f0b DESIGN-host-reopen-owner r1 (3e53b conditions 2, 3): a page's restart of a host
        // seat is its own ask, never the open's, bound to the seat, the act, the model and
        // every host as it is now
        let re = |seat: &str, act: &str, model: Option<&str>, hs: &[_]| {
            reopen_host_ask(
                (seat, act),
                "claude",
                model,
                "abcdef",
                "名",
                hs,
                "page:00".into(),
            )
        };
        let r = re("seat_33ff9a0b1c2d3e4f", "restart", None, &base);
        let rv: Value = serde_json::from_slice(&r.params).unwrap();
        assert_eq!(r.operation, OP_OPEN_HOST);
        assert_eq!(
            rv["kind"], "reopen_host",
            "reason: reopen_passes_for_an_open"
        );
        assert_eq!(rv["seat_id"], "seat_33ff9a0b1c2d3e4f");
        assert_eq!(rv["hosts"], v["hosts"], "reason: reopen_hosts_not_bound");
        assert_ne!(r.params, a.params, "reason: reopen_passes_for_an_open");
        for b in [
            re("seat_44ee8a0b1c2d3e4f", "restart", None, &base),
            re("seat_33ff9a0b1c2d3e4f", "clear", None, &base),
            re("seat_33ff9a0b1c2d3e4f", "model", Some("opus"), &base),
            re("seat_33ff9a0b1c2d3e4f", "restart", None, &other),
            re("seat_33ff9a0b1c2d3e4f", "restart", None, &base[..1]),
        ] {
            assert_ne!(r.params, b.params, "reason: reopen_ticket_not_bound");
        }
        assert!(
            crate::owner_ok::plain_words(OP_OPEN_HOST, &r.params)
                .is_some_and(|w| w.contains("@33ff9") && w.contains("之後不會再逐條問你")),
            "reason: reopen_window_words"
        );
    }

    /// B3 slice 2: a machine whose host key is not the pinned one is not handed over (a key of
    /// the same type, another blob, or none).
    #[test]
    fn only_the_pinned_host_key_is_the_machine() {
        let k = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExampleExam";
        assert_eq!(same_key(k, k), Ok(()));
        for other in [
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOther",
            "",
            "ssh-ed25519",
        ] {
            assert_eq!(
                same_key(other, k),
                Err("host_verify_failed"),
                "reason: other_key_taken {other}"
            );
        }
        assert_eq!(
            same_key("", ""),
            Err("host_verify_failed"),
            "reason: no_key_taken"
        );
    }

    /// B3 slice 1: the list tells the page the pinned address, user and the host key's
    /// fingerprint, never the key path or the whole key line.
    #[test]
    fn a_listed_host_says_where_and_its_fingerprint_not_its_key_file() {
        let h = aib_store::managed_test::ManagedHost {
            id: "h_0123456789abcdef".into(),
            name: "lin-macmini".into(),
            addr: "192.0.2.10".into(),
            port: 22,
            user: "tester".into(),
            hostkey: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExampleExam"
                .into(),
            kind: "test_container".into(),
            source: "trusted".into(),
            key_path: "/d/trusted/partner_test_ed25519".into(),
            added_at: 1,
            added_by: "page:00".into(),
            via: None,
            hop_user: None,
        };
        let v = row(&h);
        assert_eq!(v["addr"], "192.0.2.10");
        assert_eq!(v["port"], 22);
        assert!(
            v["hostkey_sha256"].as_str().unwrap().starts_with("SHA256:"),
            "reason: no_fingerprint {v}"
        );
        let text = v.to_string();
        for x in ["partner_test_ed25519", "AAAAC3NzaC1lZDI1NTE5", "page:00"] {
            assert!(!text.contains(x), "reason: list_says {x}");
        }
        assert!(v["via"].is_null(), "reason: straight_has_via {v}");
        // a server's last check goes with it; another kind of the same name has none
        let last = std::collections::BTreeMap::from([(h.name.clone(), json!({"code": "ok"}))]);
        assert!(rows_with(std::slice::from_ref(&h), &last)[0]
            .get("reach")
            .is_none());
        let s = aib_store::managed_test::ManagedHost {
            kind: crate::managed_server::KIND.into(),
            ..h
        };
        let one = std::slice::from_ref(&s);
        assert_eq!(
            rows_with(one, &last)[0]["reach"]["code"],
            "ok",
            "reason: last_not_told"
        );
        let none = rows_with(one, &std::collections::BTreeMap::new());
        assert_eq!(none[0].get("reach"), Some(&Value::Null));
    }

    /// A site's container says which server row it is reached through (the page hangs it
    /// under that card); the jump's user stays unsaid.
    #[test]
    fn a_site_container_says_its_server_row_not_the_jump_user() {
        let h = aib_store::managed_test::ManagedHost {
            id: "h_00000000000000c1".into(),
            name: "site-a".into(),
            addr: "198.51.100.7".into(),
            port: 22,
            user: "aibpartner".into(),
            hostkey: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleExampleExampleExampleExampleExam"
                .into(),
            kind: "test_container".into(),
            source: "site".into(),
            key_path: "/d/trusted/partner_test_ed25519".into(),
            added_at: 1,
            added_by: "page:00".into(),
            via: Some("h_00000000000000s1".into()),
            hop_user: Some("aibhop".into()),
        };
        let v = row(&h);
        assert_eq!(v["via"], "h_00000000000000s1", "reason: no_via {v}");
        assert!(
            !v.to_string().contains("aibhop"),
            "reason: list_says_hop_user {v}"
        );
    }
}
