// SPDX-License-Identifier: Apache-2.0
//! G3 (CONTRACT-acmetrade-site-ops-216d5-1201; FLOW-andywin-owner-key-c2f0b-1201 G3): the
//! built-in page's four site-operation acts on an Ez2 host card.
//!
//! - `ez2_site_create_plan {host_id, domain}` / `ez2_site_archive_plan {host_id, site_code}`:
//!   the gate's `site-plan create|archive <target>`, read by [`site_op_sign::parse_plan`] and
//!   kept here ([`PlanStore`]); the page gets `plan_id`, `plan_sha256`, `expires_at`, `summary`.
//! - `ez2_site_lifecycle_apply {host_id, plan_id, plan_sha256, ticket?}`: fingerAct. Without a
//!   ticket: the kept plan checked ([`site_op_sign::ready`]) and the owner's window raised, the
//!   key signing the gate's own bytes ([`site_op_sign::payload`]) ⇒ 202 + ticket. With the
//!   approved ticket: the plan taken once, the signature checked again, `site-apply` sent ⇒
//!   `operation_id`, `state`.
//! - `ez2_site_lifecycle_status {host_id, operation_id}`: the gate's `site-op-status`.
//!
//! Only an owner card (`role == "owner"`) asks; the gate decides again. Nothing the page sends
//! is signed: the page names a plan by id, aibd signs what the gate answered.

use std::sync::OnceLock;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::ez2_host::{endpoint_of, gate_read, load, Row};
use crate::site_op_sign::{self, Action, PlanStore, SiteOpPlan};

pub const CREATE_PLAN: &str = "ez2_site_create_plan";
pub const ARCHIVE_PLAN: &str = "ez2_site_archive_plan";
pub const REMOVE_PLAN: &str = "ez2_site_remove_plan";
pub const APPLY: &str = "ez2_site_lifecycle_apply";
pub const STATUS: &str = "ez2_site_lifecycle_status";
/// fingerAct `{host_id, domain, ticket?}`: plan, Hello and apply in one act (6770f r0 4).
pub const GOLIVE: &str = "ez2_site_golive";
/// The owner-check operation a site operation's fingerprint ticket is kept under
/// ([`crate::owner_ok`]); the key signs the gate's plan bytes, not the ticket's binding.
pub const OP: &str = "host.ez2_site_op";

/// The states `site-op-status` / `site-apply` answer (`waiting_dns`: opened, the owner's A and
/// TXT records not seen yet; CONTRACT 20:57).
pub const STATES: [&str; 6] = [
    "queued",
    "running",
    "succeeded",
    "waiting_dns",
    "failed",
    "needs_recovery",
];

/// The plan's preset as the page shows it (one preset tonight).
pub const PRESET: &str = "WordPress 子站(標準方案)";

fn plans() -> &'static PlanStore {
    static PLANS: OnceLock<PlanStore> = OnceLock::new();
    PLANS.get_or_init(PlanStore::default)
}

pub(crate) fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(crate) fn refuse(code: &str) -> Response {
    let status = match code {
        "store" => StatusCode::INTERNAL_SERVER_ERROR,
        "ez2_host_unknown" | "site_op_plan_unknown" => StatusCode::NOT_FOUND,
        "ez2_too_fast" => StatusCode::TOO_MANY_REQUESTS,
        "ez2_body" | "site_op_bad_target" | "site_op_bad_operation" => StatusCode::BAD_REQUEST,
        "not_approved" => StatusCode::FORBIDDEN,
        _ => StatusCode::CONFLICT,
    };
    (status, Json(json!({"code": code}))).into_response()
}

/// The gate's `operation <id> <state>` first line; anything else is `None`.
pub fn operation_of(lines: &[String]) -> Option<(String, String)> {
    let first = lines.first()?;
    let mut w = first.split(' ');
    let (Some("operation"), Some(op), Some(state), None) = (w.next(), w.next(), w.next(), w.next())
    else {
        return None;
    };
    (op_id_ok(op) && STATES.contains(&state)).then(|| (op.to_owned(), state.to_owned()))
}

/// The page's answer for the gate's `site-op-status` / `site-apply` text: the first line, then
/// only the result words agreed (one each, each in its own grammar); anything else is `None`.
pub fn status_body(lines: &[String]) -> Option<Value> {
    let (op, state) = operation_of(lines)?;
    let mut seen: Vec<&str> = Vec::new();
    let mut result = serde_json::Map::new();
    let mut code = None;
    let (mut txt_name, mut txt_value) = (None, None);
    for line in &lines[1..] {
        let (k, v) = line.split_once(' ')?;
        if seen.contains(&k) || v.is_empty() || v.len() > 160 {
            return None;
        }
        seen.push(k);
        match k {
            "action" if matches!(v, "create" | "archive" | "remove" | "golive") => {
                result.insert(k.into(), json!(v));
            }
            // 6770f r0 4.3: when a golive may be tried again (Unix seconds)
            "retry_after"
                if v.len() <= 12
                    && !v.starts_with('0')
                    && v.bytes().all(|b| b.is_ascii_digit()) =>
            {
                result.insert(k.into(), json!(v.parse::<u64>().ok()?));
            }
            "site_code" if site_op_sign::site_code_ok(v) => {
                result.insert(k.into(), json!(v));
            }
            "domain" if site_op_sign::domain_ok(v) => {
                result.insert(k.into(), json!(v));
            }
            // the gate's own filter for its result words (c2f0b 22:11): at most 64 of
            // [A-Za-z0-9-.:]
            "retain_until"
                if v.len() <= 64
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-.:".contains(&b)) =>
            {
                result.insert(k.into(), json!(v));
            }
            "dns_target"
                if v.parse::<std::net::Ipv4Addr>()
                    .is_ok_and(|ip| ip.to_string() == v) =>
            {
                result.insert(k.into(), json!(v));
            }
            "dns_names" => {
                let names: Vec<&str> = v.split(',').collect();
                if names.len() > 4 || !names.iter().all(|d| site_op_sign::domain_ok(d)) {
                    return None;
                }
                result.insert(k.into(), json!(names));
            }
            "verify_txt_name"
                if v.strip_prefix("_ez2-verify.")
                    .is_some_and(site_op_sign::domain_ok) =>
            {
                txt_name = Some(v);
            }
            "verify_txt_value"
                if (16..=128).contains(&v.len())
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
            {
                txt_value = Some(v);
            }
            "code"
                if v.len() <= 64
                    && v.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') =>
            {
                code = Some(v);
            }
            _ => return None,
        }
    }
    match (txt_name, txt_value) {
        (Some(n), Some(v)) => {
            result.insert("verify_txt".into(), json!({"name": n, "value": v}));
        }
        (None, None) => {}
        _ => return None,
    }
    let mut out = json!({"done": true, "operation_id": op, "state": state});
    if !result.is_empty() {
        out["result"] = Value::Object(result);
    }
    if let Some(c) = code {
        out["code"] = json!(c);
    }
    Some(out)
}

/// The gate's operation id: `YYYYMMDDTHHMMSSZ-` and 8 lowercase hex.
pub fn op_id_ok(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 25
        && b[8] == b'T'
        && &b[15..17] == b"Z-"
        && b[..8].iter().chain(&b[9..15]).all(u8::is_ascii_digit)
        && b[17..]
            .iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
}

/// The gate command a plan act sends, or `None` for a target of the wrong shape. `www` only
/// with a create, one of [`site_op_sign::WWW_MODES`] (6770f r0 1.3: the gate's second word).
pub fn plan_command(action: Action, target: &str, www: Option<&str>) -> Option<String> {
    let ok = match action {
        Action::Create => {
            site_op_sign::domain_ok(target)
                && www.is_none_or(|w| site_op_sign::WWW_MODES.contains(&w))
        }
        Action::Archive | Action::Remove | Action::Golive => {
            site_op_sign::site_code_ok(target) && www.is_none()
        }
    };
    ok.then(|| match www {
        Some(w) => format!("site-plan {} {target} {w}", action.word()),
        None => format!("site-plan {} {target}", action.word()),
    })
}

/// The owner card `id`, unexpired, or why not.
fn owner_row(data: &std::path::Path, id: &str) -> Result<Row, &'static str> {
    let row = load(data)
        .into_iter()
        .find(|r| r.id == id)
        .ok_or("ez2_host_unknown")?;
    if row.role != "owner" {
        return Err("ez2_refused");
    }
    if row.expires_at <= now_unix() {
        return Err("ez2_expired");
    }
    Ok(row)
}

/// One gate call for an owner card, off the async thread.
pub(crate) async fn ask_gate(
    st: &AppState,
    host_id: String,
    line: String,
) -> Result<Vec<String>, &'static str> {
    let data = crate::registry::data_of(st);
    tokio::task::spawn_blocking(move || gate_once(&data, &host_id, &line))
        .await
        .unwrap_or(Err("store"))
}

/// One gate call for the card `host_id` (the body of [`ask_gate`]).
pub(crate) fn gate_once(
    data: &std::path::Path,
    host_id: &str,
    line: &str,
) -> Result<Vec<String>, &'static str> {
    let row = owner_row(data, host_id)?;
    let e = endpoint_of(data).ok_or("ez2_no_endpoint")?;
    let (lines, rc) = gate_read(data, &row, &e, line)?;
    if lines.iter().any(|l| l == "gate_refused") || rc != Some(0) {
        return Err(crate::ez2_host::refused_code(&lines));
    }
    if lines.is_empty() {
        return Err("ez2_unreachable");
    }
    Ok(lines)
}

/// [`ask_gate`] for an apply: a refusal for its 1 s turn is asked again ([`waiting_turn`]),
/// the waits on the registered [`crate::timers::SITE_APPLY_TURN_WAIT`] (ADR 0005).
pub(crate) async fn ask_gate_waiting(
    st: &AppState,
    host_id: String,
    line: String,
) -> Result<Vec<String>, &'static str> {
    let data = crate::registry::data_of(st);
    tokio::task::spawn_blocking(move || {
        let op = crate::timers::SITE_APPLY_TURN_WAIT.begin(None);
        waiting_turn(|| op.tick(), || gate_once(&data, &host_id, &line))
    })
    .await
    .unwrap_or(Err("store"))
}

/// One `entry site <code> …` ask on an owner card's gate, off the async thread: its answer read
/// from its raw bytes ([`crate::site_card_read`]), its turn waited for as [`ask_gate_waiting`].
pub(crate) async fn ask_entry_waiting(
    st: &AppState,
    host_id: String,
    site: aib_cloud::entryline::Code8,
    ask: aib_cloud::entryline::EntryAsk,
) -> Result<crate::site_card_read::Read, &'static str> {
    let data = crate::registry::data_of(st);
    tokio::task::spawn_blocking(move || {
        let (ssh, _) = crate::test_host_web::programs()?;
        entry_waiting_by(&ssh, &data, &host_id, &site, &ask)
    })
    .await
    .unwrap_or(Err("store"))
}

/// The body of [`ask_entry_waiting`] with the ssh program named (a test names its own).
fn entry_waiting_by(
    ssh: &std::path::Path,
    data: &std::path::Path,
    host_id: &str,
    site: &aib_cloud::entryline::Code8,
    ask: &aib_cloud::entryline::EntryAsk,
) -> Result<crate::site_card_read::Read, &'static str> {
    let row = owner_row(data, host_id)?;
    let e = endpoint_of(data).ok_or("ez2_no_endpoint")?;
    let op = crate::timers::SITE_APPLY_TURN_WAIT.begin(None);
    waiting_turn(
        || op.tick(),
        || {
            let (out, rc) = crate::ez2_host::entry_read_by(ssh, data, &row, &e, site, ask)?;
            crate::site_card_read::read(ask, &out, rc)
        },
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanRaw {
    /// the page sends every act with its `type` (as `RunRaw` / `AddRaw` take it); refused here
    /// by deny_unknown_fields, every plan / apply / status was `ez2_body` (Andy 12-02 03:11)
    #[serde(rename = "type")] // the act's type: plan
    _kind: String,
    host_id: String,
    domain: Option<String>,
    site_code: Option<String>,
    /// create only (6770f r0 1.3): with_www / apex_only / none
    www_mode: Option<String>,
}

/// What the page shows beside the confirm button (the plan's own words).
/// CONTRACT §給頁面 3: fixed fields, every value from the gate's plan or aibd's own words.
/// `zone`: the card's platform zone ([`crate::ez2_host::zone_of`]), for the DNS line.
pub fn summary(p: &SiteOpPlan, zone: Option<&str>) -> Value {
    match p.action {
        Action::Create => json!({
            "action": "create",
            "domain": p.shown_domain(),
            "preset": PRESET,
            "dns_impact": dns_impact(p.shown_domain(), zone),
        }),
        Action::Archive => json!({
            "action": "archive",
            "domain": p.shown_domain(),
            "site_code": p.target,
            "retention_days": p.retention_days.unwrap_or(0),
            "stop_impact": format!(
                "網站會停機,不刪除;網站與資料封存保留 {} 天",
                p.retention_days.unwrap_or(0)
            ),
        }),
        Action::Remove => json!({
            "action": "remove",
            "domain": p.shown_domain(),
            "site_code": p.target,
            "remove_impact": REMOVE_IMPACT,
        }),
        Action::Golive => json!({
            "action": "golive",
            "domain": p.shown_domain(),
            "site_code": p.target,
            "golive_impact": GOLIVE_IMPACT,
        }),
    }
}

/// What a golive plan's card says (6770f r0 4.2): checked again on the host before anything.
pub const GOLIVE_IMPACT: &str =
    "主機會先重查 DNS 驗證記錄、從外面實際連一次,都通過才加上網址與安全憑證、對外公開";

/// What a remove plan's card says goes away (ebab8 04:38 bottom line 2); DNS and licences and
/// "at once" added (f163c L2, Andy 12-02 04:46: no cooling-off).
pub const REMOVE_IMPACT: &str =
    "網站內容、資料庫、封存檔、DNS 記錄與外掛授權都會一起永久移除;按下並通過本人驗證後立即執行,不可還原";

/// What the plan card says when the host sets the DNS itself.
pub const DNS_BY_HOST: &str = "DNS 由主機自動設定,開站完成就能連";

/// Whether `domain` is a name under `zone` (not the zone itself), letter case aside.
fn in_zone(domain: &str, zone: &str) -> bool {
    let (d, z) = (domain.to_ascii_lowercase(), zone.to_ascii_lowercase());
    d.strip_suffix(&z)
        .and_then(|rest| rest.strip_suffix('.'))
        .is_some_and(|label| !label.is_empty())
}

/// CONTRACT 20:36 / 20:57: what opening does to DNS, with the root-domain reminder. A name in
/// the card's platform zone gets its records from the host (ebab8 12-02 04:21: the customer
/// was told to add an A and a TXT record they never need).
pub fn dns_impact(domain: &str, zone: Option<&str>) -> String {
    if zone.is_some_and(|z| in_zone(domain, z)) {
        return DNS_BY_HOST.to_owned();
    }
    let set = "開站完成後要在你的 DNS 加一筆 A 記錄與一筆 TXT 驗證記錄;設好之前網站不會上線";
    if domain.split('.').count() == 2 {
        format!("{set}。既有轉址規則可能仍生效;DNS 檢查不會檢查或變更轉址規則。")
    } else {
        format!("{set}。")
    }
}

/// `ez2_site_create_plan` / `ez2_site_archive_plan` / `ez2_site_remove_plan`.
pub async fn plan(st: AppState, body: Value, action: Action) -> Response {
    let Ok(req) = serde_json::from_value::<PlanRaw>(body) else {
        return refuse("ez2_body");
    };
    let target = match (action, req.domain, req.site_code) {
        (Action::Create, Some(d), None) => d,
        (Action::Archive | Action::Remove | Action::Golive, None, Some(c)) => c,
        _ => return refuse("ez2_body"),
    };
    let Some(line) = plan_command(action, &target, req.www_mode.as_deref()) else {
        return refuse("site_op_bad_target");
    };
    let lines = match ask_gate(&st, req.host_id.clone(), line).await {
        Ok(l) => l,
        Err(why) => return refuse(why),
    };
    let mut text = lines.join("\n");
    text.push('\n');
    let p = match site_op_sign::parse_plan(&text) {
        // a www_mode asked for is the one planned (none asked: the gate's own, or none)
        Ok(p)
            if p.action == action
                && p.target == target
                && req
                    .www_mode
                    .as_ref()
                    .is_none_or(|w| p.www_mode.as_ref() == Some(w)) =>
        {
            p
        }
        Ok(_) => return refuse("site_op_plan_unreadable"),
        Err(why) => return refuse(why),
    };
    let now = now_unix();
    if site_op_sign::ready(&p, &p.plan_id, now).is_err() {
        return refuse("site_op_plan_expired");
    }
    let mut out = json!({
        "done": true,
        "plan_id": p.plan_id,
        "plan_sha256": p.plan_id,
        "expires_at": p.expires_at,
        "summary": summary(&p, crate::ez2_host::zone_of(&req.host_id).as_deref()),
    });
    if let Some(w) = &p.www_mode {
        out["www_mode"] = json!(w);
    }
    // CONTRACT 20:55: the A target and the TXT record, as the gate gave them (shown only)
    if let Some(d) = &p.dns {
        out["dns_target"] = json!(d.target);
        out["dns_names"] = json!(d.names);
        out["verify_txt"] = json!({"name": d.txt_name, "value": d.txt_value});
    }
    plans().keep(&req.host_id, p, now);
    Json(out).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApplyRaw {
    /// the page sends every act with its `type` (as `RunRaw` / `AddRaw` take it); refused here
    /// by deny_unknown_fields, every plan / apply / status was `ez2_body` (Andy 12-02 03:11)
    #[serde(rename = "type")] // the act's type: apply
    _kind: String,
    host_id: String,
    plan_id: String,
    plan_sha256: String,
    ticket: Option<String>,
}

/// The owner check for one kept plan: the same ask when the window is raised and when its
/// ticket is used, so the ticket is bound to this plan's every value.
pub fn ask_for(host_id: &str, p: &SiteOpPlan, by: &str) -> crate::owner_ok::Ask {
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: format!("ez2:{}:{}:{}", host_id, p.action.word(), p.shown_domain()),
        params: site_op_sign::window_params(p),
        by: by.to_owned(),
    }
}

/// `ez2_site_lifecycle_apply` for the built-in page `by`: 202 + ticket first, then the gate.
pub async fn apply(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<ApplyRaw>(body) else {
        return refuse("ez2_body");
    };
    let now = now_unix();
    let Some(p) = plans().peek(&req.host_id, &req.plan_id, now) else {
        return refuse("site_op_plan_unknown");
    };
    if let Err(why) = site_op_sign::ready(&p, &req.plan_sha256, now) {
        return refuse(why);
    }
    let a = ask_for(&req.host_id, &p, &by);
    let Some(ticket) = req.ticket else {
        return asked(&a, site_op_sign::payload(&p).into_bytes());
    };
    apply_kept(&st, req.host_id, &req.plan_id, &a, &ticket).await
}

/// An approved ticket for the kept plan `plan_id`: the plan taken (once), the signature checked,
/// the gate's apply asked; the answer is the operation for the page to poll.
async fn apply_kept(
    st: &AppState,
    host_id: String,
    plan_id: &str,
    a: &crate::owner_ok::Ask,
    ticket: &str,
) -> Response {
    let Some(der) = crate::owner_ok::approved_signed_for(ticket, a) else {
        return crate::repos::not_approved();
    };
    // used once: a second send of the same ticket or plan finds nothing here
    let Some(p) = plans().take(&host_id, plan_id, now_unix()) else {
        return refuse("site_op_plan_unknown");
    };
    if !crate::owner_ok::verify(site_op_sign::payload(&p).as_bytes(), &der) {
        return refuse("site_op_bad_signature");
    }
    // c2f0b 21:44 (WALK-andywin-owner-key-L1 step 2): the signed text and the signature, public
    // both, kept for the gate's own verify to be checked against a real Hello signature
    keep_proof(&crate::registry::data_of(st), &p, &der);
    let line = format!("site-apply {}", site_op_sign::apply_body(&p.plan_id, &der));
    match ask_gate_waiting(st, host_id, line).await {
        Ok(lines) => match status_body(&lines) {
            Some(v) => Json(v).into_response(),
            None => refuse("site_op_unreadable"),
        },
        Err(why) => refuse(why),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoliveRaw {
    #[serde(rename = "type")] // the act's type: golive
    _kind: String,
    host_id: String,
    domain: String,
    ticket: Option<String>,
}

/// `ez2_site_golive {host_id, domain, ticket?}` (6770f r0 4, the page's one fingerAct). Without a
/// ticket: the site's code from this owner card's own `sites` answer, the gate's golive plan for
/// it (its domain the one asked, its state waiting_dns), kept, then 202 + the Hello card. With
/// it: the newest golive plan kept for this card and domain, applied as [`apply`] does; the
/// answer is `{operation_id, state}` for the page to poll (the host waits up to 3 minutes for
/// the certificate, longer than a page request).
pub async fn golive(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<GoliveRaw>(body) else {
        return refuse("ez2_body");
    };
    if !site_op_sign::domain_ok(&req.domain) {
        return refuse("site_op_bad_target");
    }
    let now = now_unix();
    if let Some(ticket) = req.ticket {
        let Some(p) = plans().find(
            &req.host_id,
            |p| p.action == Action::Golive && p.shown_domain() == req.domain,
            now,
        ) else {
            return refuse("site_op_plan_unknown");
        };
        let a = ask_for(&req.host_id, &p, &by);
        return apply_kept(&st, req.host_id, &p.plan_id, &a, &ticket).await;
    }
    let Some(sites) = crate::ez2_host::command("sites", None) else {
        return refuse("store");
    };
    let rows = match ask_gate(&st, req.host_id.clone(), sites).await {
        Ok(lines) => crate::ez2_host::sites_of(&lines),
        Err(why) => return refuse(why),
    };
    let Some(code) = code_of(&rows, &req.domain) else {
        return refuse("site_op_bad_target");
    };
    let Some(line) = plan_command(Action::Golive, &code, None) else {
        return refuse("site_op_bad_target");
    };
    let lines = match ask_gate(&st, req.host_id.clone(), line).await {
        Ok(l) => l,
        Err(why) => return refuse(why),
    };
    let mut text = lines.join("\n");
    text.push('\n');
    let p = match site_op_sign::parse_plan(&text) {
        Ok(p)
            if p.action == Action::Golive && p.target == code && p.shown_domain() == req.domain =>
        {
            p
        }
        Ok(_) => return refuse("site_op_plan_unreadable"),
        Err(why) => return refuse(why),
    };
    if site_op_sign::ready(&p, &p.plan_id, now).is_err() {
        return refuse("site_op_plan_expired");
    }
    let a = ask_for(&req.host_id, &p, &by);
    let msg = site_op_sign::payload(&p).into_bytes();
    plans().keep(&req.host_id, p, now);
    asked(&a, msg)
}

/// The site code the owner's `sites` rows ([`crate::ez2_host::sites_of`]) give `domain`.
pub fn code_of(rows: &Value, domain: &str) -> Option<String> {
    rows.as_array()?.iter().find(|r| r["domain"] == domain)?["site_code"]
        .as_str()
        .filter(|c| site_op_sign::site_code_ok(c))
        .map(str::to_owned)
}

/// How many more times an apply asks the gate after `ez2_too_fast`, each after one tick of
/// [`crate::timers::SITE_APPLY_TURN_WAIT`] (1.1 s, longer than the gate's 1 s turn).
pub const APPLY_TURN_TRIES: usize = 3;

/// f163c L1 (ebab8 12-02 03:4x): by the gate call the plan and the Hello signature are spent, so
/// a same-card read in that second (`ez2_too_fast`: nothing was sent) waits its turn instead of
/// losing them; any other answer is final, and so is the timer's end (`wait` false).
fn waiting_turn<T: PartialEq>(
    mut wait: impl FnMut() -> bool,
    mut ask: impl FnMut() -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let mut got = ask();
    for _ in 0..APPLY_TURN_TRIES {
        if got != Err("ez2_too_fast") || !wait() {
            break;
        }
        got = ask();
    }
    got
}

/// Where [`keep_proof`] writes: `<data>/site-op-proofs/`.
pub const PROOFS: &str = "site-op-proofs";

/// The proof file's three lines: `plan_id`, the signed text and the DER signature in base64.
pub fn proof_text(p: &SiteOpPlan, der: &[u8]) -> String {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    format!(
        "plan_id {}\npayload_b64 {}\nsignature_der_b64 {}\n",
        p.plan_id,
        STANDARD.encode(site_op_sign::payload(p)),
        STANDARD.encode(der)
    )
}

/// `<data>/site-op-proofs/<plan_id>.txt` ([`proof_text`]); a write that fails changes nothing.
fn keep_proof(data: &std::path::Path, p: &SiteOpPlan, der: &[u8]) {
    let dir = data.join(PROOFS);
    if std::fs::create_dir_all(&dir).is_ok() {
        let _ = std::fs::write(dir.join(format!("{}.txt", p.plan_id)), proof_text(p, der));
        prune_proofs(&dir, PROOFS_KEPT);
    }
}

/// How many proof files are kept (f163c N3): the newest, by modification time.
pub const PROOFS_KEPT: usize = 32;

/// Only this module's own files (`<64 hex>.txt`) are counted and removed.
fn prune_proofs(dir: &std::path::Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut mine: Vec<(std::time::SystemTime, std::path::PathBuf)> = rd
        .flatten()
        .filter(|e| {
            e.file_name().to_str().is_some_and(|n| {
                n.strip_suffix(".txt").is_some_and(|h| {
                    h.len() == 64
                        && h.bytes()
                            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                })
            }) && e.file_type().is_ok_and(|t| t.is_file())
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    if mine.len() <= keep {
        return;
    }
    mine.sort_by_key(|e| std::cmp::Reverse(e.0));
    for (_, path) in mine.into_iter().skip(keep) {
        let _ = std::fs::remove_file(path);
    }
}

/// [`crate::repos::asked`] for an ask whose window signs `msg`.
pub(crate) fn asked(a: &crate::owner_ok::Ask, msg: Vec<u8>) -> Response {
    match crate::owner_ok::ask_signing(a, msg) {
        crate::owner_ok::Asked::Ticket(t) => (
            StatusCode::ACCEPTED,
            Json(
                json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                "expires_at": crate::owner_ok::expires_at(&t, None)}),
            ),
        )
            .into_response(),
        crate::owner_ok::Asked::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["request_id"] = json!(crate::guard::request_id());
            (StatusCode::FORBIDDEN, Json(v)).into_response()
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusRaw {
    /// the page sends every act with its `type` (as `RunRaw` / `AddRaw` take it); refused here
    /// by deny_unknown_fields, every plan / apply / status was `ez2_body` (Andy 12-02 03:11)
    #[serde(rename = "type")] // the act's type: status
    _kind: String,
    host_id: String,
    operation_id: String,
}

/// `ez2_site_lifecycle_status`: read only, no fingerprint.
pub async fn status(st: AppState, body: Value) -> Response {
    let Ok(req) = serde_json::from_value::<StatusRaw>(body) else {
        return refuse("ez2_body");
    };
    if !op_id_ok(&req.operation_id) {
        return refuse("site_op_bad_operation");
    }
    let line = format!("site-op-status {}", req.operation_id);
    match ask_gate(&st, req.host_id, line).await {
        Ok(lines) => match status_body(&lines) {
            Some(v) if v["operation_id"] == req.operation_id.as_str() => Json(v).into_response(),
            _ => refuse("site_op_unreadable"),
        },
        Err(why) => refuse(why),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// afb95 12-12 N1: the login card's question goes the whole way by the ssh program: the owner
    /// card only, the line the host reads as ssh's last word, the host's own bytes read back; and
    /// a second one in the same second waits for its turn. (Unix: the stand-in is a script.)
    #[cfg(unix)]
    #[test]
    fn the_administrators_are_asked_for_by_ssh_on_the_owner_card() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data");
        std::fs::create_dir_all(data.join(crate::trusted_hosts::DIR)).unwrap();
        let until = now_unix() + 3600;
        let cards = [
            ("h-n1-own", "shopco", "owner", until),
            ("h-n1-sup", "shopco", "support", until),
        ];
        crate::ez2_host::test_cards(&data, &cards);
        let asked = d.path().join("asked");
        std::fs::write(
            d.path().join("said"),
            include_str!("../../aib-cloud-host/fixtures/site-ops/login-admins.txt"),
        )
        .unwrap();
        let ssh = d.path().join("ssh");
        let script = "#!/bin/sh\nhere=$(dirname \"$0\")\nfor w; do :; done\nprintf '%s\n' \"$w\" >> \"$here/asked\"\ncat \"$here/said\"\n";
        std::fs::write(&ssh, script).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
        let site = aib_cloud::entryline::Code8::new("xean46jw").unwrap();
        let ask = aib_cloud::entryline::EntryAsk::LoginAdmins;
        let go = |id: &str| entry_waiting_by(&ssh, &data, id, &site, &ask);
        assert_eq!(
            go("h-n1-sup").err(),
            Some("ez2_refused"),
            "reason: entry_not_owner_card"
        );
        assert!(!asked.exists(), "reason: entry_not_owner_card");
        for _ in 0..2 {
            let got = go("h-n1-own").and_then(crate::site_login::admins_of);
            let got = got.expect("reason: entry_not_read_back");
            assert!(
                got.admins.iter().any(|a| a.login == "ops"),
                "reason: entry_not_read_back"
            );
        }
        let said = std::fs::read_to_string(&asked).unwrap();
        assert_eq!(
            said, "entry site xean46jw login-admins\nentry site xean46jw login-admins\n",
            "reason: entry_line_sent"
        );
    }

    /// f163c L1: an apply refused for its 1 s turn asks again after a wait (the plan is spent
    /// by then); other refusals are not retried, the retries stop, and so does the timer's end.
    #[test]
    fn an_apply_too_fast_for_its_turn_waits_instead_of_losing_the_plan() {
        let run = |answers: &[Result<Vec<String>, &'static str>], ticks: bool| {
            let (mut asked, mut waited) = (0, 0);
            let got = waiting_turn(
                || {
                    waited += 1;
                    ticks
                },
                || {
                    asked += 1;
                    answers[(asked - 1).min(answers.len() - 1)].clone()
                },
            );
            (asked, waited, got)
        };
        let ok = Ok(vec!["operation x queued".to_owned()]);
        let fast = Err("ez2_too_fast");
        assert_eq!(
            run(&[fast.clone(), fast.clone(), ok.clone()], true),
            (3, 2, ok),
            "reason: no_wait"
        );
        let refused = Err("ez2_refused");
        assert_eq!(
            run(std::slice::from_ref(&refused), true),
            (1, 0, refused),
            "reason: retried_other"
        );
        let n = APPLY_TURN_TRIES;
        assert_eq!(
            run(std::slice::from_ref(&fast), true),
            (1 + n, n, fast.clone()),
            "reason: unbounded"
        );
        assert_eq!(
            run(std::slice::from_ref(&fast), false),
            (1, 1, fast),
            "reason: past_timer_end"
        );
        // the apply asks through it (a call straight to gate_once loses the plan again)
        let src = include_str!("site_op_web.rs");
        let body = |head: &str| {
            let f = &src[src.find(head).unwrap()..];
            f[..f.find("\n}\n").unwrap()].to_owned()
        };
        assert!(
            body("async fn ask_gate_waiting(")
                .contains("waiting_turn(|| op.tick(), || gate_once(&data, &host_id, &line))"),
            "reason: apply_not_waiting"
        );
        assert!(
            // split so this line does not find itself
            src.contains(concat!(
                "    match ask_gate_",
                "waiting(st, host_id, line).await {"
            )),
            "reason: apply_not_waiting"
        );
    }

    const OP_ID: &str = "20261201T213000Z-0a1b2c3d";

    /// The gate's answer goes through `ez2_host::clean` first: its operation id keeps its `T`
    /// and `Z` (subagent trace 12-02 03:3x: every site-apply came back site_op_unreadable).
    #[test]
    fn the_gate_s_cleaned_answer_keeps_its_operation_id() {
        let lines = crate::ez2_host::clean(
            format!("operation {OP_ID} queued\nNoperation x\nnamex Y\n").as_bytes(),
        );
        assert_eq!(
            lines[0],
            format!("operation {OP_ID} queued"),
            "reason: id_kept"
        );
        assert_eq!(
            lines[1], "operation x",
            "reason: other_lines_still_lowercase_only"
        );
        assert_eq!(lines[2], "namex ", "reason: name_prefix_exact");
        assert_eq!(
            operation_of(&lines[..1]),
            Some((OP_ID.to_owned(), "queued".to_owned())),
            "reason: read_after_clean"
        );
        assert!(
            status_body(&lines[..1]).is_some(),
            "reason: status_after_clean"
        );
    }

    /// The page's bodies as `act()` sends them: with `type` (Andy 12-02 03:11, every
    /// plan was `ez2_body`); an unknown field is still refused.
    #[test]
    fn the_page_s_bodies_with_their_type_are_read() {
        let plan = |v: Value| serde_json::from_value::<PlanRaw>(v).is_ok();
        assert!(
            plan(json!({"type": CREATE_PLAN, "host_id": "z_1", "domain": "a.example.com"})),
            "reason: create_plan_with_type"
        );
        assert!(
            plan(json!({"type": ARCHIVE_PLAN, "host_id": "z_1", "site_code": "abcd2345"})),
            "reason: archive_plan_with_type"
        );
        assert!(
            plan(json!({"type": REMOVE_PLAN, "host_id": "z_1", "site_code": "abcd2345"})),
            "reason: remove_plan_with_type"
        );
        assert!(
            serde_json::from_value::<ApplyRaw>(json!({"type": APPLY, "host_id": "z_1",
                "plan_id": "p", "plan_sha256": "p", "ticket": "t"}))
            .is_ok(),
            "reason: apply_with_type"
        );
        assert!(
            serde_json::from_value::<StatusRaw>(json!({"type": STATUS, "host_id": "z_1",
                "operation_id": OP_ID}))
            .is_ok(),
            "reason: status_with_type"
        );
        assert!(
            !plan(
                json!({"type": CREATE_PLAN, "host_id": "z_1", "domain": "a.example.com", "x": 1})
            ),
            "reason: unknown_field_still_refused"
        );
        assert!(
            !plan(json!({"host_id": "z_1", "domain": "a.example.com"})),
            "reason: no_type_refused"
        );
    }

    #[test]
    fn the_gate_s_operation_line_is_read_strictly() {
        let l = |s: &str| vec![s.to_owned()];
        assert_eq!(
            operation_of(&l(&format!("operation {OP_ID} queued"))),
            Some((OP_ID.to_owned(), "queued".to_owned())),
            "reason: queued_read"
        );
        assert_eq!(
            operation_of(&[format!("operation {OP_ID} succeeded"), "site s1".to_owned()]),
            Some((OP_ID.to_owned(), "succeeded".to_owned())),
            "reason: extra_lines_after_first_ok"
        );
        for bad in [
            format!("operation {OP_ID} done"),
            format!("operation {OP_ID} queued x"),
            format!("operations {OP_ID} queued"),
            "operation 20261201T213000Z-0A1B2C3D queued".to_owned(),
            "operation 20261201-213000Z-0a1b2c3d queued".to_owned(),
            String::new(),
        ] {
            assert_eq!(operation_of(&l(&bad)), None, "reason: refused {bad:?}");
        }
        assert_eq!(operation_of(&[]), None, "reason: empty_refused");
    }

    #[test]
    fn a_plan_command_takes_only_its_own_target_shape() {
        assert_eq!(
            plan_command(Action::Create, "jn-ownd-test.sonar-inc.dev", None).as_deref(),
            Some("site-plan create jn-ownd-test.sonar-inc.dev"),
            "reason: create_domain"
        );
        assert_eq!(
            plan_command(Action::Archive, "abcdefg2", None).as_deref(),
            Some("site-plan archive abcdefg2"),
            "reason: archive_code"
        );
        assert_eq!(
            plan_command(Action::Remove, "abcdefg2", None).as_deref(),
            Some("site-plan remove abcdefg2"),
            "reason: remove_code"
        );
        for (a, t) in [
            (Action::Create, "abcdefg2"),
            (Action::Create, "a.example.com;id"),
            (Action::Create, "A.example.com"),
            (Action::Archive, "a.example.com"),
            (Action::Archive, "abcdefg1"),
            (Action::Archive, "abcdefg2 x"),
            (Action::Remove, "a.example.com"),
            (Action::Remove, "abcdefg1"),
            (Action::Remove, "abcdefg2 x"),
        ] {
            assert_eq!(plan_command(a, t, None), None, "reason: refused {t:?}");
        }
        // 6770f r0 1.3 / 4: www_mode is the create's second word; golive takes a site code
        assert_eq!(
            plan_command(Action::Create, "own.example", Some("with_www")).as_deref(),
            Some("site-plan create own.example with_www"),
            "reason: create_www"
        );
        assert_eq!(
            plan_command(Action::Golive, "abcdefg2", None).as_deref(),
            Some("site-plan golive abcdefg2"),
            "reason: golive_code"
        );
        for (a, t, w) in [
            (Action::Create, "own.example", Some("both")),
            (Action::Create, "own.example", Some("with_www x")),
            (Action::Archive, "abcdefg2", Some("none")),
            (Action::Golive, "own.example", None),
            (Action::Golive, "abcdefg2", Some("with_www")),
        ] {
            assert_eq!(plan_command(a, t, w), None, "reason: refused {t:?} {w:?}");
        }
    }

    /// 6770f r0 4: the golive act finds the site's code in the owner's own rows, by domain.
    #[test]
    fn a_golive_finds_its_site_code_in_the_owner_s_rows() {
        let rows = json!([
            {"domain": "own.example", "state": "waiting_dns", "site_code": "abcdefg2"},
            {"domain": "shop.example.com", "state": "running"},
            {"domain": "bad.example", "state": "waiting_dns", "site_code": "ABCDEFG2"},
        ]);
        assert_eq!(
            code_of(&rows, "own.example").as_deref(),
            Some("abcdefg2"),
            "reason: found"
        );
        for d in ["shop.example.com", "bad.example", "other.example"] {
            assert_eq!(code_of(&rows, d), None, "reason: none {d}");
        }
    }

    fn plan_of(action: &str, target: &str, extra: &str) -> SiteOpPlan {
        let id = "03".repeat(32);
        let nonce = "07".repeat(32);
        site_op_sign::parse_plan(&format!(
            "plan_id {id}\nplan_sha256 {id}\ntenant t-zz9zz9\nserial 0123456789abcdef\naction {action}\ntarget {target}\nnonce {nonce}\nexpires_at 1600\n{extra}"
        ))
        .unwrap()
    }

    #[test]
    fn the_owner_window_says_the_plan_s_own_words() {
        let c = plan_of("create", "shop.example.com", "");
        let a = ask_for("z_1", &c, "page:ab");
        assert_eq!(a.operation, super::OP, "reason: op");
        let w = crate::owner_ok::plain_words(a.operation, &a.params).unwrap();
        assert!(
            w.starts_with("Ez2:新增 shop.example.com(客戶 t-zz9zz9;"),
            "reason: create_words {w}"
        );
        assert!(w.contains("計畫 030303030303,"), "reason: plan_short {w}");
        let r = plan_of(
            "archive",
            "abcdefg2",
            "domain shop.example.com\nretention_days 30\n",
        );
        let a = ask_for("z_1", &r, "page:ab");
        let w = crate::owner_ok::plain_words(a.operation, &a.params).unwrap();
        assert!(
            w.starts_with(
                "Ez2:停機並封存 shop.example.com(站碼 abcdefg2;客戶 t-zz9zz9;封存留 30 天;"
            ),
            "reason: archive_words {w}"
        );
        let rm = plan_of(
            "remove",
            "abcdefg2",
            "domain shop.example.com\nstate archived\n",
        );
        let w = crate::owner_ok::plain_words(OP, &ask_for("z_1", &rm, "page:ab").params).unwrap();
        assert!(
            w.starts_with(
                "Ez2:永久刪除 shop.example.com(站碼 abcdefg2;客戶 t-zz9zz9;網站內容、資料庫、封存檔、DNS 記錄與外掛授權一起移除,按下立即執行、不可還原;"
            ),
            "reason: remove_words {w}"
        );
        // 6770f r0 1.3 / 4.1: with_www says where www goes; golive says it goes public
        let ww = site_op_sign::parse_plan(&format!(
            "plan_id {id}\nplan_sha256 {id}\ntenant t-zz9zz9\nserial 0123456789abcdef\naction create\ntarget own.example\nnonce {n}\nexpires_at 1600\nwww_mode with_www\ndns_target 203.0.113.7\ndns_names own.example,www.own.example\nverify_txt_name _ez2-verify.own.example\nverify_txt_value AbCdEf0123456789_-xy\n",
            id = "03".repeat(32),
            n = "07".repeat(32)
        ))
        .unwrap();
        let ww = crate::owner_ok::plain_words(OP, &ask_for("z_1", &ww, "page:ab").params).unwrap();
        assert!(
            ww.starts_with("Ez2:新增 own.example(www.own.example 轉到這裡;客戶 t-zz9zz9;"),
            "reason: with_www_words {ww}"
        );
        let gl = plan_of(
            "golive",
            "abcdefg2",
            "domain own.example\nstate waiting_dns\n",
        );
        let gl = crate::owner_ok::plain_words(OP, &ask_for("z_1", &gl, "page:ab").params).unwrap();
        assert!(
            gl.starts_with("Ez2:讓 own.example 上線、對外公開(站碼 abcdefg2;客戶 t-zz9zz9;"),
            "reason: golive_words {gl}"
        );
        // f163c N1 / L3: the plan's end in this computer's time, never UTC
        assert!(
            !w.contains("UTC") && (w.contains("(本機時間)作廢)") || w.contains("分鐘後作廢)")),
            "reason: remove_until_local {w}"
        );
        // another plan is another ticket: a changed value changes the bound parameters
        let other = plan_of("create", "shop2.example.com", "");
        assert_ne!(
            ask_for("z_1", &c, "page:ab").params,
            ask_for("z_1", &other, "page:ab").params,
            "reason: params_bind_plan"
        );
    }

    #[test]
    fn the_proof_is_the_signed_text_and_the_signature() {
        use base64::engine::general_purpose::STANDARD;
        use base64::Engine;
        let p = plan_of("create", "shop.example.com", "");
        let t = proof_text(&p, &[0x30, 0x02, 0x01]);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines.len(), 3, "reason: three_lines");
        assert_eq!(
            lines[0],
            format!("plan_id {}", "03".repeat(32)),
            "reason: plan_id"
        );
        let text = STANDARD
            .decode(lines[1].strip_prefix("payload_b64 ").unwrap())
            .unwrap();
        assert_eq!(
            text,
            site_op_sign::payload(&p).into_bytes(),
            "reason: payload"
        );
        assert_eq!(
            text.iter().filter(|b| **b == b'\n').count(),
            8,
            "reason: eight_lines"
        );
        assert_eq!(lines[2], "signature_der_b64 MAIB", "reason: signature");
        let dir = std::env::temp_dir().join(format!("sow-proof-{}", std::process::id()));
        keep_proof(&dir, &p, &[0x30, 0x02, 0x01]);
        let kept = std::fs::read_to_string(dir.join(PROOFS).join(format!("{}.txt", p.plan_id)));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(kept.ok().as_deref(), Some(t.as_str()), "reason: kept");
    }

    fn ls(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    /// f163c M1 (12-02): the gate's own apply / status answers for a remove (aib-cloud-host's
    /// dispatch test writes them, fixtures/site-ops/README.md), through `ez2_host::clean` as the
    /// real answer goes, read here unchanged.
    #[test]
    fn the_gate_s_own_remove_answers_read() {
        let read = |t: &str| crate::ez2_host::clean(t.as_bytes());
        let fx_op = "20261201T130000Z-0123abcd";
        let a = read(include_str!(
            "../../aib-cloud-host/fixtures/site-ops/apply-remove.txt"
        ));
        assert_eq!(
            operation_of(&a),
            Some((fx_op.to_owned(), "queued".to_owned())),
            "reason: gate_apply_remove"
        );
        let v = status_body(&read(include_str!(
            "../../aib-cloud-host/fixtures/site-ops/status-remove-succeeded.txt"
        )))
        .unwrap();
        assert_eq!(
            (
                v["state"].as_str(),
                v["result"]["action"].as_str(),
                v["result"]["site_code"].as_str(),
                v["result"]["domain"].as_str()
            ),
            (
                Some("succeeded"),
                Some("remove"),
                Some("abcdefgh"),
                Some("shop.sonar-inc.dev")
            ),
            "reason: gate_status_remove_succeeded"
        );
        // a half-done remove: the gate's own `code` line (6770f c7dc834d85) reaches the page
        let v = status_body(&read(include_str!(
            "../../aib-cloud-host/fixtures/site-ops/status-remove-needs-recovery.txt"
        )))
        .unwrap();
        assert_eq!(
            (
                v["state"].as_str(),
                v["operation_id"].as_str(),
                v["code"].as_str()
            ),
            (Some("needs_recovery"), Some(fx_op), Some("remove_destroy")),
            "reason: gate_status_remove_needs_recovery"
        );
        // f163c L1: a refused remove (the page's most common end) carries its code too
        let v = status_body(&read(include_str!(
            "../../aib-cloud-host/fixtures/site-ops/status-remove-failed.txt"
        )))
        .unwrap();
        assert_eq!(
            (
                v["state"].as_str(),
                v["operation_id"].as_str(),
                v["code"].as_str()
            ),
            (Some("failed"), Some(fx_op), Some("not_archived")),
            "reason: gate_status_remove_failed"
        );
    }

    #[test]
    fn the_status_answer_carries_only_the_agreed_result_words() {
        let first = format!("operation {OP_ID} waiting_dns");
        let v = status_body(&ls(&[
            &first,
            "action create",
            "domain shop.example.com",
            "dns_target 203.0.113.7",
            "dns_names shop.example.com,www.shop.example.com",
            "verify_txt_name _ez2-verify.shop.example.com",
            "verify_txt_value AbCdEf0123456789_-xy",
        ]))
        .unwrap();
        assert_eq!(v["state"], "waiting_dns", "reason: waiting_dns_state");
        assert_eq!(v["result"]["domain"], "shop.example.com", "reason: domain");
        assert_eq!(v["result"]["dns_target"], "203.0.113.7", "reason: target");
        assert_eq!(
            v["result"]["dns_names"],
            json!(["shop.example.com", "www.shop.example.com"]),
            "reason: names"
        );
        assert_eq!(
            v["result"]["verify_txt"],
            json!({"name": "_ez2-verify.shop.example.com", "value": "AbCdEf0123456789_-xy"}),
            "reason: txt"
        );
        let failed = format!("operation {OP_ID} failed");
        let v = status_body(&ls(&[&failed, "code dns_name_taken"])).unwrap();
        assert_eq!(v["code"], "dns_name_taken", "reason: code");
        assert!(v.get("result").is_none(), "reason: no_result");
        let done = format!("operation {OP_ID} succeeded");
        let v = status_body(&ls(&[
            &done,
            "action archive",
            "site_code abcdefg2",
            "retain_until 2026-12-31T00:00:00Z",
        ]))
        .unwrap();
        assert_eq!(
            v["result"]["retain_until"], "2026-12-31T00:00:00Z",
            "reason: retain"
        );
        // remove results as the gate gives them (6770f dd34f6bfe0): success is the site code and
        // domain, like a create; a half-done remove stays needs_recovery with its code
        let v = status_body(&ls(&[
            &done,
            "action remove",
            "site_code abcdefg2",
            "domain shop.example.com",
        ]))
        .unwrap();
        assert_eq!(
            (
                v["result"]["action"].as_str(),
                v["result"]["site_code"].as_str()
            ),
            (Some("remove"), Some("abcdefg2")),
            "reason: removed"
        );
        // 6770f r0 4.3: a golive's result and its retry time
        let failed = format!("operation {OP_ID} failed");
        let v = status_body(&ls(&[
            &failed,
            "action golive",
            "site_code abcdefg2",
            "domain own.example",
            "code cert_backoff",
            "retry_after 1796130600",
        ]))
        .unwrap();
        assert_eq!(
            (
                v["result"]["action"].as_str(),
                v["result"]["retry_after"].as_u64(),
                v["code"].as_str()
            ),
            (Some("golive"), Some(1_796_130_600), Some("cert_backoff")),
            "reason: golive_failed_retry"
        );
        for bad in [
            "retry_after 0179613060",
            "retry_after 17961306x0",
            "retry_after ",
        ] {
            assert!(
                status_body(&ls(&[&failed, bad])).is_none(),
                "reason: retry_after_shape {bad}"
            );
        }
        let half = format!("operation {OP_ID} needs_recovery");
        let v = status_body(&ls(&[&half, "code remove_destroy"])).unwrap();
        assert_eq!(
            (v["state"].as_str(), v["code"].as_str()),
            (Some("needs_recovery"), Some("remove_destroy")),
            "reason: needs_recovery_code"
        );
        // every value the gate itself lets through is read (c2f0b 22:11)
        let wide = format!("retain_until {}", &"aZ09-.:".repeat(10)[..64]);
        assert!(
            status_body(&ls(&[&done, &wide])).is_some(),
            "reason: gate_filter_read"
        );
        let long = format!("retain_until {}", "1".repeat(65));
        for bad in [
            "retain_until 2026/12/31",
            "retain_until 2026_12",
            long.as_str(),
        ] {
            assert_eq!(
                status_body(&ls(&[&done, bad])),
                None,
                "reason: retain_refused {bad}"
            );
        }
        for (why, extra) in [
            ("unknown_key", "owner secret"),
            ("ip_spelling", "dns_target 203.0.113.07"),
            ("code_upper", "code Dns"),
            ("domain_upper", "domain Shop.example.com"),
            (
                "one_txt_half",
                "verify_txt_name _ez2-verify.shop.example.com",
            ),
            ("no_value", "domain"),
        ] {
            assert_eq!(status_body(&ls(&[&done, extra])), None, "reason: {why}");
        }
        assert_eq!(
            status_body(&ls(&[
                &done,
                "domain a.example.com",
                "domain b.example.com"
            ])),
            None,
            "reason: twice"
        );
    }

    #[test]
    fn the_summary_is_the_contract_s_fixed_fields() {
        let rm = summary(
            &plan_of(
                "remove",
                "abcdefg2",
                "domain shop.example.com\nstate archived\n",
            ),
            None,
        );
        assert_eq!(
            rm,
            json!({"action": "remove", "domain": "shop.example.com", "site_code": "abcdefg2",
                "remove_impact": REMOVE_IMPACT}),
            "reason: remove_summary"
        );
        assert!(
            ["封存檔", "DNS 記錄", "外掛授權", "立即執行", "不可還原"]
                .iter()
                .all(|w| REMOVE_IMPACT.contains(w)),
            "reason: remove_says_what_goes"
        );
        let c = summary(&plan_of("create", "shop.example.com", ""), None);
        assert_eq!(c["action"], "create", "reason: c_action");
        assert_eq!(c["domain"], "shop.example.com", "reason: c_domain");
        assert_eq!(c["preset"], PRESET, "reason: preset");
        assert!(
            c["dns_impact"]
                .as_str()
                .is_some_and(|t| !t.contains("轉址")),
            "reason: sub_no_redirect_note"
        );
        let root = summary(&plan_of("create", "sonar-inc.dev", ""), None);
        assert!(
            root["dns_impact"]
                .as_str()
                .is_some_and(|t| t.contains("既有轉址規則可能仍生效")),
            "reason: root_redirect_note"
        );
        let a = summary(
            &plan_of(
                "archive",
                "abcdefg2",
                "domain shop.example.com\nretention_days 30\n",
            ),
            None,
        );
        assert_eq!(a["site_code"], "abcdefg2", "reason: a_code");
        assert_eq!(a["retention_days"], 30, "reason: a_days");
        assert_eq!(a["domain"], "shop.example.com", "reason: a_domain");
        assert!(
            a["stop_impact"]
                .as_str()
                .is_some_and(|t| t.contains("30 天")),
            "reason: a_stop"
        );
    }

    /// ebab8 12-02 04:21: a name in the card's platform zone says the host sets the DNS; any
    /// other name (another zone, a look-alike suffix, the zone itself, no zone read yet) keeps
    /// the A + TXT words.
    #[test]
    fn a_name_in_the_card_s_zone_says_the_host_sets_its_dns() {
        let z = Some("sonar-inc.dev");
        let summary_in = summary(&plan_of("create", "jn-demo-1202.sonar-inc.dev", ""), z);
        assert_eq!(summary_in["dns_impact"], DNS_BY_HOST, "reason: in_zone");
        assert_eq!(
            dns_impact("JN.Sonar-Inc.dev", z),
            DNS_BY_HOST,
            "reason: case"
        );
        for (d, zone) in [
            ("shop.example.com", z),
            ("evilsonar-inc.dev", z),
            ("sonar-inc.dev", z),
            (".sonar-inc.dev", z),
            ("jn-demo-1202.sonar-inc.dev", None),
        ] {
            let t = dns_impact(d, zone);
            assert!(
                t.contains("A 記錄") && t != DNS_BY_HOST,
                "reason: not_in_zone {d} {zone:?}"
            );
        }
    }

    #[test]
    fn only_the_newest_proofs_are_kept_and_nothing_else_is_touched() {
        let dir = std::env::temp_dir().join(format!("sow-prune-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..5u8 {
            let f = dir.join(format!("{}.txt", format!("{i:02x}").repeat(32)));
            std::fs::write(&f, "x").unwrap();
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000 + u64::from(i));
            std::fs::File::options()
                .write(true)
                .open(&f)
                .unwrap()
                .set_modified(at)
                .unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "keep").unwrap();
        prune_proofs(&dir, 2);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            left,
            vec![
                format!("{}.txt", "03".repeat(32)),
                format!("{}.txt", "04".repeat(32)),
                "notes.txt".to_owned()
            ],
            "reason: newest_two_and_others_kept"
        );
    }

    #[test]
    fn the_key_signs_only_the_site_operation_s_text() {
        assert!(
            crate::owner_ok::signing_allowed(OP, b"ez2-site-op-v1\nt\n"),
            "reason: control"
        );
        assert!(
            !crate::owner_ok::signing_allowed(OP, b"aibd/owner-ok/v1\n"),
            "reason: other_text"
        );
        assert!(
            !crate::owner_ok::signing_allowed("repo.register", b"ez2-site-op-v1\nt\n"),
            "reason: other_op"
        );
        let a = ask_for("z_1", &plan_of("create", "shop.example.com", ""), "page:ab");
        assert_eq!(
            crate::owner_ok::ask_signing(&a, b"something else".to_vec()),
            crate::owner_ok::Asked::Unavailable(crate::owner_ok::UNAVAILABLE),
            "reason: refused_before_window"
        );
    }

    #[test]
    fn the_four_acts_are_wired_for_the_built_in_page() {
        let src = include_str!("seat_input.rs");
        for act in [
            "CREATE_PLAN",
            "ARCHIVE_PLAN",
            "REMOVE_PLAN",
            "APPLY",
            "STATUS",
            "GOLIVE",
        ] {
            assert!(
                src.contains(&format!("crate::site_op_web::{act}")),
                "reason: dispatched {act}"
            );
        }
        assert!(crate::owner_ok::WIRED.contains(&super::OP), "reason: wired");
    }
}
