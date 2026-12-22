//! 預覽試跑模式 (DESIGN-preview-dryrun-ebab8-1128 r1; 3e53b PRE-READ-preview-dryrun-3e53b-1128,
//! Andy 11-28 09:0x 建議 #9): a preview build can run the acts that need the owner's fingerprint
//! without the system window and without writing anything, so the flow is walked before Andy is
//! shown it.
//!
//! - The switch is `<pv>/data/dryrun` (`{"id": <preview id>, "on_at": <unix>}`), written only by
//!   `aibd ctl preview dryrun <id> on|off` through the parent ([`ctl_act`], start-up token only).
//!   Only a preview reads it ([`on_in`]): outside a preview, for another preview id, past
//!   [`ON_SECS`], or before this build started (a start removes it, [`at_start`]) it is off.
//! - **None of that is a guard** (3e53b: the env and the file are a same-account AI's to write).
//!   The guard is that a dry path cannot do anything: a ticket asked while dry is marked dry and is
//!   never approved ([`crate::owner_ok::ask_dry`]); while dry no ticket at all is used up, so even
//!   a real one sent again only answers what it would do (M1).
//! - An act answers what it would do only from its real plan, the very list its run takes
//!   ([`PLANNED`], M2); every other act asking the fingerprint answers 501 [`UNSUPPORTED`], and
//!   pairing, re-confirming, grants, a batch and adding a key are refused before they start (M3).
//! - While dry every JSON answer carries `dry_run: true` ([`mark`]); the page reads that, and
//!   [`STATE`], never a note of its own. What each dry act would do goes to [`LOG`]: the act, the
//!   params' hash, `shown` and `would`, never the params themselves (L2).

use std::path::Path;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

/// The switch's file name in the preview's data folder.
pub const FILE: &str = "dryrun";
/// What each dry act would have done, one JSON line each.
pub const LOG: &str = "dryrun.jsonl";
/// The switch turns itself off this long after it was turned on (3e53b L1: not left on overnight).
pub const ON_SECS: u64 = 2 * 3_600;
/// The answer of an act that has no plan of its own yet, or that may never run dry.
pub const UNSUPPORTED: &str = "dry_run_unsupported";
/// The page's act reading the switch.
pub const STATE: &str = "dryrun_state";
/// The band's words (3e53b L1).
pub const BAND: &str = "試跑中:不會跳指紋、不會寫入";
/// The result card's words (3e53b L1).
pub const DONE_WORDS: &str = "試跑:沒有寫入";
/// The owner checks whose act has a plan the run takes as it is (first version, ebab8 09:03).
pub const PLANNED: &[&str] = &[
    crate::disk_clean::OP_APPLY,
    crate::disk_clean::OP_EMPTY,
    crate::perf_page::OP_APPLY,
];
/// Page acts refused while dry before they are looked at (M3): a batch, adding a key.
pub const REFUSED_KINDS: &[&str] = &[crate::owner_batch::KIND, crate::account_relay::ADD];
/// Routes refused while dry before they run (M3): confirming a pairing again or for the first time.
pub const REFUSED_ROUTES: &[&str] = &[crate::guard::PAIR_CONFIRM, crate::guard::PAIR_RECONFIRM];
/// Whether a page act of `kind` is refused (501) before it is looked at: dry and in
/// [`REFUSED_KINDS`].
pub fn refused_kind(kind: Option<&str>, dry: bool) -> bool {
    dry && kind.is_some_and(|k| REFUSED_KINDS.contains(&k))
}
/// The page acts that run while dry (3e53b PRE-READ-pvtry-rejoin L1): reads, each checked to
/// write nothing (08de5 11-28: no file, journal, read mark, cached plan, process or remote change),
/// and the acts with a plan ([`PLANNED`]'s, and the scan they read, which deletes no trash while
/// dry). Any other act answers 501 before it is looked at ([`refused_unlisted`]): what is not
/// listed does not run. Left out as writing: `message_read` / `thread_read` (read marks),
/// `receipt_read` (saves the run), `gh_view` and `net_allow_list` (journal), `verify_preview_get`
/// (reaps), `merge_preview` (a plan a later run takes), `time_saved` (a plugin's program),
/// `persona_proposals` / `net_card_list` (expire on read).
pub const RUNS_DRY: &[&str] = &[
    crate::persona_edit::PERSONA_READ,
    crate::drive_switch::STATUS,
    crate::talk_limit::STATUS,
    crate::attach_limit::STATUS,
    crate::rail_cfg::STATUS,
    crate::hotkeys::GET,
    crate::handoff_latest::KIND,
    crate::test_host_web::LIST,
    crate::account_usage::KIND,
    crate::account_who::KIND,
    crate::relogin_browser::LIST,
    crate::plugins_page::LIST,
    crate::plugins_page::MARKETPLACE_LIST,
    crate::plugins_page::TIER_GET,
    crate::disk_clean::SCAN,
    crate::disk_clean_progress::KIND,
    crate::disk_clean::APPLY,
    crate::disk_clean::EMPTY,
    crate::disk_clean::LOG,
    crate::account_relay::LIST,
    crate::seat_skills::LIST,
    crate::model_seen::MODELS_OF,
    crate::seat_rank::SHOW,
    crate::brain_note::LIST,
    crate::brain_lib::STATUS,
    crate::perm_tpl::LIST,
    crate::perm_tpl::LOG,
    crate::perm_apply::SEAT_LOG,
    crate::merge_acts::MERGE_FIND,
    crate::merge_acts::MERGE_LOG,
    crate::passphrase_keep::STATE,
    crate::receipt_run::LIST,
    crate::verify_run::RECEIPT,
    crate::verify_run::EVENTS,
    crate::seat_tick::LIST,
    crate::provider_login::RELOGIN_STATE,
    crate::skills_page::LIST,
    crate::skills_page::READ,
    crate::skills_page::VERSIONS,
    crate::skills_page::VERSION_READ,
    crate::perf_page::PLAN,
    crate::perf_page::APPLY,
    // 9ad07 12-16: a plugin's settings read (its write is refused while dry)
    crate::plugin_settings::GET,
    crate::rules::GET,
    crate::rules::SET,
    STATE,
];
/// Whether a page act of `kind` is refused (501) before it is looked at: dry and not in
/// [`RUNS_DRY`] (no type at all too).
pub fn refused_unlisted(kind: Option<&str>, dry: bool) -> bool {
    dry && !kind.is_some_and(|k| RUNS_DRY.contains(&k))
}
/// At most this many lines of one `would` go in [`LOG`].
pub const LOG_WOULD_MAX: usize = 50;
/// [`LOG`] is started again past this size (the previous one kept as `dryrun.jsonl.1`).
pub const LOG_MAX_BYTES: u64 = 1_048_576;
/// A JSON answer known to be longer than this is passed on unmarked rather than read whole; one
/// of unknown length that turns out longer is a 500 (3e53b REVIEW-dryrun N4).
const MARK_MAX: usize = 4 * 1_048_576;

/// When the switch in `text` turns off, if it is on for this build: a preview (`preview`), the
/// same preview id, turned on at most [`ON_SECS`] before `now` and not in the future.
pub fn on_in(preview: bool, my_id: Option<&str>, text: Option<&str>, now: u64) -> Option<u64> {
    if !preview {
        return None;
    }
    let v: Value = serde_json::from_str(text?).ok()?;
    let id = v.get("id")?.as_str()?;
    let at = v.get("on_at")?.as_u64()?;
    let until = at.checked_add(ON_SECS)?;
    (Some(id) == my_id && at <= now && now < until).then_some(until)
}

/// The switch's text for preview `id` turned on at `at`.
pub fn switch_text(id: &str, at: u64) -> String {
    format!("{}\n", json!({"id": id, "on_at": at}))
}

#[cfg(test)]
thread_local! {
    static FORCE: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// A unit test's switch on this thread (`Some(until)`), else the file's.
#[cfg(test)]
pub fn test_force(until: Option<u64>) {
    FORCE.with(|f| f.set(until));
}

/// When the switch of this build turns off; none when it is off.
pub fn until() -> Option<u64> {
    #[cfg(test)]
    if let Some(u) = FORCE.with(|f| f.get()) {
        return Some(u);
    }
    if !crate::preview::is_preview() {
        return None;
    }
    let text = crate::workspace::data_file(FILE).and_then(|p| read_small(&p));
    on_in(
        true,
        crate::preview::preview_id().as_deref(),
        text.as_deref(),
        crate::owner_ok::unix_now(),
    )
}

/// Whether this build runs dry now.
pub fn on() -> bool {
    until().is_some()
}

fn read_small(p: &Path) -> Option<String> {
    let m = p.symlink_metadata().ok()?;
    if !m.is_file() || m.len() > 4_096 {
        return None;
    }
    std::fs::read_to_string(p).ok()
}

/// At a preview's start: a switch left from before (another build of the same id, or another id)
/// is removed, so a swapped build starts off (3e53b N1).
pub fn at_start() {
    left_cleared(
        crate::preview::is_preview(),
        crate::workspace::data_file(FILE).as_deref(),
    );
}

/// [`at_start`]'s work: in a preview the switch file `p` is removed; a release build leaves it.
fn left_cleared(preview: bool, p: Option<&std::path::Path>) {
    if let (true, Some(p)) = (preview, p) {
        let _ = std::fs::remove_file(p);
    }
}

/// The 202 of a dry ask ([`crate::owner_ok::ask_dry`]): as the real one, plus `dry_run` and the
/// band's words; no window opened. An act that cannot run dry: 501; any other refusal as the
/// real ask's.
pub fn asked(ask: &crate::owner_ok::Ask, shown: Value) -> Response {
    match crate::owner_ok::ask_dry(ask) {
        crate::owner_ok::Asked::Ticket(t) => {
            let sha = crate::owner_ok::params_sha256(&ask.params);
            let words = crate::owner_ok::plain_words(ask.operation, &ask.params)
                .unwrap_or_else(|| crate::owner_ok::action_words(ask.operation).to_string());
            (
                StatusCode::ACCEPTED,
                Json(
                    json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                    "sha8": sha.get(..8), "words": words, "shown": shown,
                    "dry_run": true, "band": BAND}),
                ),
            )
                .into_response()
        }
        crate::owner_ok::Asked::Unavailable(UNSUPPORTED) => unsupported(),
        crate::owner_ok::Asked::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["request_id"] = json!(crate::guard::request_id());
            v["dry_run"] = json!(true);
            (StatusCode::FORBIDDEN, Json(v)).into_response()
        }
    }
}

/// The 200 of a dry act sent again with its ticket: what it would do, nothing done; written to
/// [`LOG`] with the act, the params' hash and `shown`.
pub fn would(act: &str, params_sha256: &str, shown: Value, would: Value) -> Response {
    log_line(act, params_sha256, &shown, &would);
    Json(
        json!({"done": false, "dry_run": true, "would": would, "words": DONE_WORDS,
        "shown": shown}),
    )
    .into_response()
}

/// The 501 of an act that cannot run dry.
pub fn unsupported() -> Response {
    (
        StatusCode::NOT_IMPLEMENTED,
        Json(json!({"code": "not_implemented", "reason": UNSUPPORTED,
            "message": "這個動作還不支援試跑", "dry_run": true,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

/// One [`LOG`] line: `would`'s first [`LOG_WOULD_MAX`] lines and how many there were.
pub fn log_value(act: &str, params_sha256: &str, shown: &Value, would: &Value, at: u64) -> Value {
    let cut = |v: &Value| match v {
        Value::Array(a) => Value::Array(a.iter().take(LOG_WOULD_MAX).cloned().collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| {
                    let x = match x {
                        Value::Array(a) => {
                            Value::Array(a.iter().take(LOG_WOULD_MAX).cloned().collect())
                        }
                        other => other.clone(),
                    };
                    (k.clone(), x)
                })
                .collect(),
        ),
        other => other.clone(),
    };
    json!({"at": at, "act": act, "params_sha256": params_sha256, "shown": shown,
        "would": cut(would)})
}

/// Appends `line` to `log`, starting it again (the last kept as `.1`) past [`LOG_MAX_BYTES`].
pub fn append_log(log: &Path, line: &Value) {
    use std::io::Write;
    if log
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        return;
    }
    if log.metadata().is_ok_and(|m| m.len() > LOG_MAX_BYTES) {
        let _ = std::fs::rename(log, log.with_extension("jsonl.1"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        let _ = writeln!(f, "{line}");
    }
}

fn log_line(act: &str, params_sha256: &str, shown: &Value, would: &Value) {
    if let Some(p) = crate::workspace::data_file(LOG) {
        let v = log_value(
            act,
            params_sha256,
            shown,
            would,
            crate::owner_ok::unix_now(),
        );
        append_log(&p, &v);
    }
}

/// The page's [`STATE`]: whether this build runs dry, until when, and the band's words.
pub fn state_value(until: Option<u64>) -> Value {
    match until {
        Some(u) => json!({"dry_run": true, "until": u, "band": BAND}),
        None => json!({"dry_run": false}),
    }
}

/// Every string of `v` overwritten with zero bytes, then dropped (M3: a key sent while dry is
/// kept nowhere).
pub fn wipe(v: Value) {
    match v {
        Value::String(s) => {
            let mut b = s.into_bytes();
            b.fill(0);
            std::hint::black_box(&b);
        }
        Value::Array(a) => a.into_iter().for_each(wipe),
        Value::Object(o) => o.into_iter().for_each(|(k, x)| {
            wipe(Value::String(k));
            wipe(x);
        }),
        _ => {}
    }
}

/// A JSON answer of this build while dry, marked: `dry_run: true` added to an object, and a
/// refusal [`UNSUPPORTED`] (a 403 from [`crate::owner_ok::refusal`]) made the 501 it is.
pub fn marked(status: StatusCode, mut v: Value) -> (StatusCode, Value) {
    let unsupported = v.get("reason").and_then(Value::as_str) == Some(UNSUPPORTED);
    if let Some(o) = v.as_object_mut() {
        o.insert("dry_run".into(), Value::Bool(true));
        if unsupported {
            o.insert("code".into(), json!("not_implemented"));
            o.insert("message".into(), json!("這個動作還不支援試跑"));
        }
    }
    let status = if unsupported {
        StatusCode::NOT_IMPLEMENTED
    } else {
        status
    };
    (status, v)
}

/// Every route's layer: off, nothing is touched; dry, a route [`route_refused`] answers 501
/// before it runs and each JSON answer is [`marked`].
pub async fn mark(req: Request<Body>, next: Next) -> Response {
    if !on() {
        return next.run(req).await;
    }
    let route = req
        .extensions()
        .get::<axum::extract::MatchedPath>()
        .map(|m| m.as_str().to_owned());
    if route_refused(req.method(), route.as_deref()) {
        drop(req);
        return unsupported();
    }
    marked_answer(next.run(req).await).await
}

/// The one route that is not a read and still runs while dry: the page's acts, each checked
/// against [`RUNS_DRY`] there (3e53b PRE-READ-pvtry-rejoin L1: what is not listed does not run).
pub const DRY_WRITE_ROUTES: &[&str] = &[crate::guard::ACT];

/// The GET routes that run while dry as they are (3e53b REVIEW-pvtry59 L2 C1; 08de5 11-28 audit
/// of each handler): they read, and change nothing past an expiry by time. `seats` and
/// `pair_status` drop expired network cards / pairs from memory (the guard does the same on every
/// request); `version` and `guide` journal through the guide's `noticed`, silent while dry.
pub const GET_READS: &[&str] = &[
    crate::guard::HEALTH,
    crate::guard::EVENTS,
    crate::guard::EVENTS_STREAM,
    crate::guard::METRICS,
    crate::guard::THERMAL,
    crate::guard::SEATS,
    crate::guard::CONTACTS,
    crate::guard::FLOWS,
    crate::guard::VERSION,
    crate::guard::PERSONAS,
    crate::guard::CONSENT_PENDING,
    crate::guard::NEEDS,
    crate::guard::PROJECTS,
    crate::guard::ROLES,
    crate::guard::BRAINS,
    crate::guard::BRAIN_CANDIDATES,
    crate::guard::HOST,
    crate::guard::ASSIGNMENTS,
    crate::guard::NODE_ASSIGNMENTS,
    crate::guard::DEV_FLOW_PROJECTS,
    crate::guard::DEV_FLOW_PROJECT,
    crate::guard::DEV_FLOW_ITEM,
    crate::guard::DEV_FLOW_ITEM_TICKETS,
    crate::guard::DEV_FLOW_ITEM_STEPS,
    crate::guard::DEV_FLOW_ITEM_SPANS,
    crate::guard::DEV_FLOW_PROJECT_ITEMS,
    crate::guard::DEV_FLOW_RULEBOOK,
    crate::guard::DEV_FLOW_RULEBOOK_PROMPT,
    crate::guard::DEV_FLOW_PROJECT_SETTINGS,
    crate::guard::DEV_FLOW_RULEBOOKS,
    crate::guard::DEV_FLOW_RULEBOOK_CHANGES,
    crate::guard::DEV_FLOW_ITEM_PROMPT,
    crate::guard::DEV_FLOW_ITEM_LOOKBACKS,
    crate::guard::DEV_FLOW_ITEM_TIMELINE,
    crate::guard::DEV_FLOW_ITEM_CARD,
    crate::guard::DEV_FLOW_PROJECT_TALK,
    crate::guard::DEV_FLOW_RESOURCES,
    crate::guard::DEV_FLOW_AFTERCLEAN,
    crate::guard::DEV_FLOW_PROJECT_TREE,
    crate::guard::DEV_FLOW_PROJECT_WAITING,
    crate::guard::DEV_FLOW_PROJECT_SEATS,
    crate::guard::DEV_FLOW_PROJECT_NEXT,
    crate::guard::DEV_FLOW_PROJECT_CELLS,
    crate::guard::DEV_FLOW_BOARD,
    crate::guard::DEV_FLOW_PROJECT_BREAKDOWN,
    crate::guard::DEV_FLOW_PROJECT_SUMMARY,
    crate::guard::DEV_FLOW_PROJECT_TEAM,
    crate::guard::DEV_FLOW_PROJECT_WAITS,
    crate::guard::DEV_FLOW_PROJECT_ROLLBACKS,
    crate::guard::DEV_FLOW_PROJECT_FOLDER,
    crate::guard::DEV_FLOW_RULEBOOK_GRAPH,
    crate::guard::DEV_FLOW_RULEBOOK_CONNECT,
    crate::guard::DEV_FLOW_ITEM_GRAPH,
    crate::guard::POWER,
    crate::guard::DEV_FLOW_COUNCIL,
    crate::guard::DEV_FLOW_COUNCIL_OUTSIDE,
    crate::guard::DEV_FLOW_PROJECT_COUNCILS,
    crate::guard::DEV_FLOW_CUSTOM_CELLS,
    crate::guard::DEV_FLOW_CUSTOM_CELL,
    crate::guard::DEV_FLOW_ITEM_CUSTOM,
    crate::guard::DEV_FLOW_ITEM_TESTERS,
    crate::guard::NODE,
    crate::guard::NODE_USAGE,
    crate::guard::SEARCH,
    crate::guard::PREVIEW_SWAP,
    crate::guard::PREFS,
    crate::guard::NOW,
    crate::guard::THREAD_LIST,
    crate::guard::THREADS,
    crate::guard::SLOTS,
    crate::guard::USAGE,
    crate::guard::SEAT,
    crate::guard::SEAT_SESSIONS,
    crate::guard::SEAT_USAGE,
    crate::guard::SESSIONS,
    crate::guard::SESSION,
    crate::guard::SESSION_OUTPUT,
    crate::guard::SESSION_OUTPUT_SEGMENTS,
    crate::guard::PAIR_STATUS,
    crate::guard::PAIR_PREFS,
    crate::guard::OWNER_TICKET,
    crate::guard::SESSION_POLICY,
    crate::guard::OWNER_CHECK,
    crate::guard::GUIDE,
    // AIB plugin spec v1 r2 §3.2: the samples kept in memory, read only (the switch's "auto"
    // is decided by the heartbeat act, never here)
    crate::guard::PLUGIN_DATA,
    // afb95 TABLE-chat-access §5: a picture on a post, read only
    crate::guard::MEDIA,
    // DESIGN-r40-ai-slots §9: a slot's icon, read only
    crate::guard::SLOT_ICON,
    // shared bot core plan §11 (batch 6): a bot output's sandboxed preview, read only (its
    // one-time ticket is taken from memory; nothing is written)
    crate::guard::BOT_ART,
    // COUNCIL-r40-chat-next6 2: the seats' facts, read only
    crate::guard::SEAT_WATCH,
];
/// The GET routes that run while dry with their side write skipped (ebab8 23:20 / 23:29 (a),
/// 3e53b 23:29 C2 C3; the page shows them on opening, fc7f9 23:24): `tree` (the outside-write
/// check waits), `hosts` (only the fixed read-only `aib lease status --json` on each machine,
/// 3e53b C3 as made precise 23:29), `previews` (an ended build is noted once off; no auto swap
/// inside a preview), the preview tree and `preview_up` (no scratch folder made; their git reads
/// are local, in a fixed environment that allows no protocol), `doc` and the seat tree's three
/// (the read event is not written).
pub const GET_DRY_SKIPS: &[&str] = &[
    crate::guard::TREE,
    crate::guard::HOSTS,
    crate::guard::PREVIEW,
    crate::guard::NODE_PREVIEW_TREE,
    crate::guard::PREVIEW_UP,
    crate::guard::DOC,
    crate::guard::SEAT_TREE,
    crate::guard::SEAT_TREE_LOG,
    crate::guard::SEAT_TREE_DIFF,
];
/// The GET routes refused while dry (ebab8 23:20 (b)): `pair_code` mints a credential (and takes
/// only the start token: the page does not call it).
pub const GET_WRITES: &[&str] = &[crate::guard::PAIR_CODE];

/// Whether a request is answered 501 before it runs, while dry: [`REFUSED_ROUTES`]; a read of a
/// route in neither [`GET_READS`] nor [`GET_DRY_SKIPS`] (a page's own file, matched by no route,
/// is read); any other method but on [`DRY_WRITE_ROUTES`].
pub fn route_refused(method: &axum::http::Method, route: Option<&str>) -> bool {
    if route.is_some_and(|r| REFUSED_ROUTES.contains(&r)) {
        return true;
    }
    let read = method == axum::http::Method::GET || method == axum::http::Method::HEAD;
    if read {
        return route.is_some_and(|r| !GET_READS.contains(&r) && !GET_DRY_SKIPS.contains(&r));
    }
    !route.is_some_and(|r| DRY_WRITE_ROUTES.contains(&r))
}

/// [`mark`] on an answer: a JSON one gets `dry_run` (and 403 unsupported turns 501); any other,
/// or one known to be past [`MARK_MAX`], goes on as it is.
async fn marked_answer(resp: Response) -> Response {
    use axum::body::HttpBody as _;
    let json = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.starts_with("application/json"));
    if !json {
        return resp;
    }
    let (parts, body) = resp.into_parts();
    if body.size_hint().lower() > MARK_MAX as u64 {
        return Response::from_parts(parts, body);
    }
    let Ok(bytes) = axum::body::to_bytes(body, MARK_MAX).await else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "answer too long").into_response();
    };
    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    let (status, v) = marked(parts.status, v);
    let mut out = Json(v).into_response();
    *out.status_mut() = status;
    for (k, x) in parts.headers.iter() {
        if k != header::CONTENT_LENGTH && k != header::CONTENT_TYPE {
            out.headers_mut().insert(k.clone(), x.clone());
        }
    }
    out
}

/// `POST /api/v1/previews/{id}/dryrun` `{"on": bool}`: the start-up token only, from the parent
/// (never inside a preview); writes or removes `<pv>/data/dryrun` and the event
/// `preview.dryrun`.
pub async fn ctl_act(
    axum::extract::State(st): axum::extract::State<crate::api::AppState>,
    axum::Extension(c): axum::Extension<crate::guard::Caller>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let refuse = |status: StatusCode, code: &str| {
        (status, Json(json!({"code": code, "message": code}))).into_response()
    };
    if let Some((status, code)) = ctl_problem(&c, crate::preview::is_preview(), &body) {
        return refuse(status, code);
    }
    let Some(dir) = crate::preview::preview_dir(&id) else {
        return refuse(StatusCode::BAD_REQUEST, "id_bad");
    };
    if !dir.join("data").is_dir() {
        return refuse(StatusCode::NOT_FOUND, "no_preview");
    }
    let on = body["on"].as_bool().unwrap_or(false);
    let file = dir.join("data").join(FILE);
    let now = crate::owner_ok::unix_now();
    let done = if on {
        std::fs::write(&file, switch_text(&id, now))
    } else {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    };
    if done.is_err() {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "write_failed");
    }
    crate::preview::record(
        &st.store,
        "preview.dryrun",
        json!({"id": id, "on": on, "by": crate::preview::BY_CTL, "at": now}),
    );
    let until = on.then_some(now + ON_SECS);
    Json(json!({"id": id, "dry_run": on, "until": until})).into_response()
}

/// Why `aibd ctl preview dryrun` is refused before anything is looked at.
pub fn ctl_problem(
    c: &crate::guard::Caller,
    in_preview: bool,
    body: &Value,
) -> Option<(StatusCode, &'static str)> {
    if !matches!(c, crate::guard::Caller::StartupToken) {
        return Some((StatusCode::FORBIDDEN, "preview_dryrun_terminal_only"));
    }
    if in_preview {
        return Some((StatusCode::CONFLICT, "in_preview"));
    }
    let Some(o) = body.as_object() else {
        return Some((StatusCode::BAD_REQUEST, "invalid_request"));
    };
    if o.keys().any(|k| k != "on") || !o.get("on").is_some_and(Value::is_boolean) {
        return Some((StatusCode::BAD_REQUEST, "invalid_request"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DR13 DR14 DR15 (3e53b N1, L1): only a preview, only its own id, only for two hours.
    #[test]
    fn the_switch_is_on_only_in_its_own_preview_for_two_hours() {
        let t = switch_text("pv_a", 1_000);
        assert_eq!(
            on_in(true, Some("pv_a"), Some(&t), 1_000),
            Some(1_000 + 7_200)
        );
        assert_eq!(
            on_in(false, Some("pv_a"), Some(&t), 1_000),
            None,
            "reason: dry_outside_a_preview"
        );
        assert_eq!(
            on_in(true, Some("pv_b"), Some(&t), 1_000),
            None,
            "reason: dry_for_another_preview_id"
        );
        assert_eq!(on_in(true, None, Some(&t), 1_000), None);
        assert_eq!(
            on_in(true, Some("pv_a"), Some(&t), 1_000 + 7_200),
            None,
            "reason: dry_past_two_hours"
        );
        assert_eq!(on_in(true, Some("pv_a"), Some(&t), 999), None);
        assert_eq!(on_in(true, Some("pv_a"), None, 1_000), None);
        assert_eq!(on_in(true, Some("pv_a"), Some("on"), 1_000), None);
    }

    /// L2: the log keeps the act, the hash, shown and a cut would; never a param.
    #[test]
    fn the_log_keeps_the_hash_and_a_cut_would() {
        let many: Vec<Value> = (0..80).map(|i| json!({"id": format!("c{i}")})).collect();
        let v = log_value(
            "clean.apply",
            "ab12",
            &json!([]),
            &json!({"move": many, "purge": []}),
            7,
        );
        assert_eq!(
            v["would"]["move"].as_array().map(Vec::len),
            Some(LOG_WOULD_MAX)
        );
        assert_eq!(v["params_sha256"], "ab12");
        assert!(v.get("params").is_none(), "reason: params_in_log");
        let d = tempfile::tempdir().unwrap();
        let log = d.path().join(LOG);
        append_log(&log, &v);
        append_log(&log, &v);
        let text = std::fs::read_to_string(&log).unwrap();
        assert_eq!(text.lines().count(), 2);
    }

    /// DR5 DR12: dry, an object answer says so and an unsupported refusal is a 501.
    #[test]
    fn a_dry_answer_is_marked_and_unsupported_is_501() {
        let (s, v) = marked(StatusCode::OK, json!({"state": "ok"}));
        assert_eq!((s, v["dry_run"].clone()), (StatusCode::OK, json!(true)));
        let (s, v) = marked(
            StatusCode::FORBIDDEN,
            crate::owner_ok::refusal_at(UNSUPPORTED, None),
        );
        assert_eq!(
            s,
            StatusCode::NOT_IMPLEMENTED,
            "reason: unsupported_not_501"
        );
        assert_eq!(v["reason"], UNSUPPORTED);
        let (s, _) = marked(StatusCode::FORBIDDEN, json!({"reason": "not_approved"}));
        assert_eq!(s, StatusCode::FORBIDDEN);
        assert_eq!(state_value(None), json!({"dry_run": false}));
        assert_eq!(state_value(Some(9))["band"], BAND);
    }

    /// ctl: the start-up token from the parent only, `{"on": bool}` only.
    #[test]
    fn only_the_terminal_turns_it_on_from_the_parent() {
        use crate::guard::Caller;
        let ok = json!({"on": true});
        assert_eq!(ctl_problem(&Caller::StartupToken, false, &ok), None);
        assert_eq!(
            ctl_problem(&Caller::Anonymous, false, &ok).map(|x| x.1),
            Some("preview_dryrun_terminal_only")
        );
        assert_eq!(
            ctl_problem(&Caller::StartupToken, true, &ok).map(|x| x.1),
            Some("in_preview")
        );
        assert_eq!(
            ctl_problem(&Caller::StartupToken, false, &json!({"on": "yes"})).map(|x| x.1),
            Some("invalid_request")
        );
        assert_eq!(
            ctl_problem(
                &Caller::StartupToken,
                false,
                &json!({"on": true, "id": "x"})
            )
            .map(|x| x.1),
            Some("invalid_request")
        );
    }

    /// DR6 DR7 (M3): a batch and adding a key are refused while dry before they are looked at,
    /// and so are confirming a pairing and confirming it again; only the planned acts run dry.
    #[test]
    fn trust_acts_never_run_dry() {
        assert!(
            REFUSED_KINDS.contains(&crate::account_relay::ADD),
            "reason: key_added_while_dry"
        );
        assert!(
            REFUSED_KINDS.contains(&crate::owner_batch::KIND),
            "reason: batch_while_dry"
        );
        assert!(
            REFUSED_ROUTES.contains(&crate::guard::PAIR_CONFIRM),
            "reason: pairing_confirmed_while_dry"
        );
        assert!(
            REFUSED_ROUTES.contains(&crate::guard::PAIR_RECONFIRM),
            "reason: pairing_reconfirmed_while_dry"
        );
        assert_eq!(PLANNED.len(), 3, "reason: planned_grew_without_a_plan");
    }

    /// 3e53b REVIEW-dryrun N1: a switch left from before is gone at a preview's start (so a
    /// swapped build starts off); a release build leaves the file alone.
    #[test]
    fn a_left_switch_is_gone_at_start() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join(FILE);
        std::fs::write(&f, switch_text("pv_a", 1_000)).unwrap();
        left_cleared(false, Some(&f));
        assert!(f.exists(), "reason: release_build_touched_the_file");
        left_cleared(true, Some(&f));
        assert!(!f.exists(), "reason: left_switch_kept_at_start");
        let text = std::fs::read_to_string(&f).ok();
        assert_eq!(on_in(true, Some("pv_a"), text.as_deref(), 1_000), None);
    }

    /// 3e53b REVIEW-dryrun N4: a JSON answer past the cap is passed on whole, unmarked, not a
    /// 500; a small one is marked.
    #[tokio::test]
    async fn a_long_answer_goes_on_unmarked() {
        let big = format!("{{\"x\":\"{}\"}}", "a".repeat(MARK_MAX + 10));
        let resp = ([(header::CONTENT_TYPE, "application/json")], big.clone()).into_response();
        let out = marked_answer(resp).await;
        assert_eq!(out.status(), StatusCode::OK, "reason: long_answer_500");
        let got = axum::body::to_bytes(out.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(got.len(), big.len(), "reason: long_answer_cut");
        let small = Json(json!({"a": 1})).into_response();
        let out = marked_answer(small).await;
        let got = axum::body::to_bytes(out.into_body(), usize::MAX)
            .await
            .unwrap();
        let v: Value = serde_json::from_slice(&got).unwrap();
        assert_eq!(v["dry_run"], true, "reason: small_answer_unmarked");
    }

    /// DR7 (3e53b REVIEW-dryrun N2): dry, adding a key is refused before seat_input reaches any
    /// act (add_act, so the credstore, is after the refusal in the source); off it goes on.
    #[test]
    fn a_key_added_while_dry_never_reaches_the_act() {
        assert!(refused_kind(Some(crate::account_relay::ADD), true));
        assert!(refused_kind(Some(crate::owner_batch::KIND), true));
        assert!(!refused_kind(Some(crate::account_relay::ADD), false));
        assert!(!refused_kind(Some(crate::account_relay::LIST), true));
        assert!(!refused_kind(None, true));
        let src = include_str!("seat_input.rs");
        let body = &src[src.find("pub async fn act(").expect("act")..];
        let refused = body
            .find("crate::dryrun::refused_kind(")
            .expect("reason: no_refusal");
        let wiped = body
            .find("crate::dryrun::wipe(body);")
            .expect("reason: not_wiped");
        let first_match = body.find("match kind.as_deref() {").expect("match");
        let add = body
            .find("crate::account_relay::add_act(")
            .expect("add_act");
        assert!(
            refused < wiped && wiped < first_match && first_match < add,
            "reason: key_reached_the_act_while_dry"
        );
    }

    /// 3e53b PRE-READ-pvtry-rejoin L1: while dry only the listed acts run, each a page act;
    /// the writes left out (read marks, a saved run, a journal, a reap, a kept plan, a red
    /// delete, a seat's own order, a guide hidden, a card answered) are refused, any act with no
    /// type too; off nothing is refused here.
    #[test]
    fn while_dry_only_the_listed_acts_run() {
        const GUIDE_HIDE: &str = "guide_hide";
        assert!(
            crate::seat_input::PAGE_ACTS.contains(&GUIDE_HIDE),
            "reason: guide_hide_renamed"
        );
        for k in RUNS_DRY {
            assert!(
                crate::seat_input::PAGE_ACTS.contains(k),
                "reason: listed_not_a_page_act {k}"
            );
            assert!(
                !refused_unlisted(Some(k), true),
                "reason: listed_refused {k}"
            );
        }
        for k in [
            crate::messages::READ,
            // 丙: a refresh writes aibd's usage store
            crate::account_usage::REFRESH,
            crate::threads::READ,
            crate::receipt_run::READ,
            crate::gh_view::KIND,
            crate::net_card_web::ALLOW_LIST,
            crate::net_card_web::ANSWER,
            crate::net_card_web::ALLOW_REVOKE,
            crate::verify_preview::PREVIEW_GET,
            crate::merge_acts::MERGE_PREVIEW,
            crate::time_saved::KIND,
            crate::persona_propose::LIST,
            crate::session_policy_setup::KIND,
            crate::session_policy_add::KIND,
            crate::disk_clean_red::APPLY_RED,
            crate::account_relay::ORDER,
            crate::plugin_settings::SET,
            crate::slot_icons::PUT,
            crate::skills_page::ACCEPT,
            // the guide's hide act by its name: only api / seat_input / server read the guide
            // (guide.rs no_gate_reads_the_guide); still a page act, so a rename turns this red
            GUIDE_HIDE,
            crate::seat_input::KIND,
        ] {
            assert!(
                refused_unlisted(Some(k), true),
                "reason: write_runs_dry {k}"
            );
            assert!(
                !refused_unlisted(Some(k), false),
                "reason: refused_while_off {k}"
            );
        }
        assert!(refused_unlisted(None, true), "reason: untyped_runs_dry");
        // seat_input asks it before any act, and a seat's own acts (a send, its now) never run dry
        let src = include_str!("seat_input.rs");
        let body = &src[src.find("async fn act_typed(").expect("act")..];
        let first_match = body.find("match kind.as_deref() {").expect("match");
        let unlisted = body
            .find("crate::dryrun::refused_unlisted(")
            .expect("reason: unlisted_not_asked");
        assert!(unlisted < first_match, "reason: act_before_the_list");
        let seat = body.find("Caller::Seat(key) => {").expect("seat");
        let seat_dry = body
            .find(concat!(
                "            if crate::dryrun::on() {\n",
                "                drop(body);\n                return crate::dryrun::unsupported();"
            ))
            .expect("reason: seat_acts_run_dry");
        let seat_first = body.find("crate::seat_now::act(").expect("seat_now");
        assert!(
            seat < seat_dry && seat_dry < seat_first,
            "reason: seat_act_before_dry"
        );
    }

    /// 3e53b PRE-READ-pvtry-rejoin L1: while dry every route that is not a read answers 501
    /// before it runs, the page's acts aside (they meet [`RUNS_DRY`]); a read runs.
    #[test]
    fn while_dry_no_route_but_reads_and_acts_runs() {
        use axum::http::Method;
        let refused = |m: Method, r: Option<&str>| route_refused(&m, r);
        assert!(!refused(Method::POST, Some(crate::guard::ACT)));
        assert!(!refused(Method::GET, Some(crate::guard::SEATS)));
        assert!(!refused(Method::HEAD, None));
        assert!(
            refused(Method::POST, Some(crate::guard::SEATS)),
            "reason: seat_made_dry"
        );
        assert!(
            refused(Method::DELETE, Some(crate::guard::SESSION)),
            "reason: session_ended_dry"
        );
        assert!(
            refused(Method::POST, Some(crate::guard::PAIR_CODES)),
            "reason: pair_code_dry"
        );
        assert!(refused(Method::POST, None), "reason: unmatched_post_dry");
        assert!(refused(Method::GET, Some(crate::guard::PAIR_CONFIRM)));
        for r in GET_WRITES {
            assert!(
                refused(Method::GET, Some(r)),
                "reason: writing_get_runs_dry {r}"
            );
            assert!(!GET_READS.contains(r), "reason: both_lists {r}");
            assert!(!GET_DRY_SKIPS.contains(r), "reason: both_lists {r}");
        }
        for r in GET_DRY_SKIPS {
            assert!(
                !refused(Method::GET, Some(r)),
                "reason: skip_get_refused {r}"
            );
            assert!(!GET_READS.contains(r), "reason: both_lists {r}");
        }
        assert!(
            refused(Method::GET, Some("/api/v1/not-listed")),
            "reason: unlisted_get_runs_dry"
        );
    }

    /// ebab8 23:20 (a), 3e53b C2 C3: a GET of [`GET_DRY_SKIPS`] is served while dry with its side
    /// write (or its round to other machines) skipped: each waits on the switch, read before it.
    #[test]
    fn while_dry_a_read_skips_its_side_write() {
        for (name, src, gate, write) in [
            (
                "tree",
                include_str!("workspace.rs"),
                concat!(
                    "        if let Some(p) = tree_path().filter(|_| !tree_",
                    "while_dry) {"
                ),
                "crate::plan_route::check_outside(&p",
            ),
            (
                "preview_tree",
                include_str!("preview_up.rs"),
                concat!("    if !dirs_", "while_dry {"),
                "std::fs::create_dir_all(&home).ok()?",
            ),
            (
                "doc",
                include_str!("docs.rs"),
                concat!("    let ev = ev.filter(|_| !doc_", "while_dry);"),
                "store.append(vec![ev])",
            ),
            (
                "seat_tree",
                include_str!("tree_read.rs"),
                concat!("    if journal_", "while_dry {"),
                "\"worktree.read\",",
            ),
            (
                "previews",
                include_str!("preview.rs"),
                concat!("    if ended.is_some() && reap_", "while_dry {"),
                "\"preview.exited\",",
            ),
        ] {
            let at = src
                .find(gate)
                .unwrap_or_else(|| panic!("reason: side_write_while_dry {name}"));
            let w = src.find(write).expect(write);
            assert!(at < w, "reason: side_write_before_the_switch {name}");
        }
    }

    /// 3e53b REVIEW-pvtry59 L2 C1: every GET route of the router is in exactly one of
    /// [`GET_READS`], [`GET_DRY_SKIPS`] and [`GET_WRITES`]: a new one turns this red until judged.
    #[test]
    fn every_get_route_is_judged() {
        let api = include_str!("api.rs");
        let me = include_str!("dryrun.rs");
        let lists = &me[me.find("pub const GET_READS").expect("reads")..];
        let lists = &lists[..lists.find("pub fn route_refused").expect("end")];
        let table = &api[api.find("Some(match path {").expect("router")..];
        let table = &table[..table.find("_ => return None").expect("end")];
        let mut n = 0;
        for line in table.lines() {
            let Some((name, rest)) = line.trim().split_once(" => ") else {
                continue;
            };
            if !rest.starts_with("get(") {
                continue;
            }
            n += 1;
            let named = [",", "]"]
                .iter()
                .map(|end| lists.matches(&format!("crate::guard::{name}{end}")).count())
                .sum::<usize>();
            assert_eq!(named, 1, "reason: get_not_judged {name}");
        }
        assert_eq!(
            n,
            GET_READS.len() + GET_DRY_SKIPS.len() + GET_WRITES.len(),
            "reason: lists_not_the_router"
        );
        // a look that journals keeps quiet while dry (the guide's, under version and guide)
        let guide = include_str!("guide.rs");
        let at = guide.find("pub fn noticed(fact").expect("noticed");
        let body = &guide[at..at + guide[at..].find("\n}\n").expect("end")];
        let quiet = body
            .find(concat!("if guide_while_dry ", "{"))
            .expect("reason: guide_journals_while_dry");
        assert!(
            quiet < body.find("differs(").expect("differs"),
            "reason: guide_journals_while_dry"
        );
    }

    #[test]
    fn a_key_is_wiped() {
        wipe(json!({"key": "sk-ant-xxxx", "list": ["a"]}));
    }
}
