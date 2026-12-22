//! `/api/v1` routes: health (public); event cursor, metrics, seats and sessions
//! (authenticated); pairing (ADR 0006 §7, see `pair_api`).

use crate::guard::{self, error_response, GuardConfig};
use crate::lineage::Lineage;
use crate::pair_api;
use crate::seats;
use crate::sessions;
use aib_core::ErrorCode;
use aib_store::Store;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, MethodRouter};
use axum::{Json, Router};
use serde::Deserialize;
use std::sync::Arc;

pub const API_VERSION: &str = "v1";

#[derive(Clone)]
pub struct AppState {
    pub store: Arc<Store>,
    /// M1 lineage, decided once at start-up by the self-check.
    pub lineage: Arc<Lineage>,
    /// Sessions API state (preview.2).
    pub sessions: Arc<crate::sessions::Sessions>,
    /// Who `POST /api/v1/sessions` may start (M1 gate; from `Config::session_policy`).
    pub session_policy: Arc<crate::config::SessionPolicy>,
    /// The thermal guard (R1, dry run); `None` = no sensor on this machine.
    pub thermal: Option<Arc<crate::thermal::Guard>>,
    /// Persona cards (B4-1b-1): names are looked up here when a seat is shown.
    pub personas: Arc<dyn crate::personas::PersonaSource>,
    /// S89-talk-2b: what the person set about each contact, and the page's sliders.
    pub contacts: Arc<crate::contacts::Book>,
    /// S89-talk-2a: the message library (`<data>/messages.sqlite`, its own file).
    pub messages: Arc<aib_store::MessageDb>,
}

impl AppState {
    /// The session policy in force now: the one the page wrote while aibd runs (W-10, kept by
    /// [`crate::sessions::Sessions::set_policy`]), else the one read at start.
    pub fn policy(&self) -> Arc<crate::config::SessionPolicy> {
        self.sessions
            .policy()
            .unwrap_or_else(|| self.session_policy.clone())
    }
}

/// Facts about this aibd process for `GET /api/v1/health` (043dd S3, PLAN A5): `aib web`
/// and the page tell a restarted aibd apart by `instance_id` / `started_at`. Health is
/// public, so nothing here names a path (the data directory stays behind the token).
struct Process {
    started_at: u64,
    instance_id: String,
}

static PROCESS: std::sync::LazyLock<Result<Process, String>> =
    std::sync::LazyLock::new(|| new_process(getrandom::fill));

/// When this aibd started (Unix seconds), as health says it; `None` when its id could not be
/// made (the ghost-seats box then judges nothing for its grace from now).
pub fn process_started_at() -> Option<u64> {
    PROCESS.as_ref().ok().map(|p| p.started_at)
}

/// A failed random read is an error, not an id of zeros: zeros repeat on every restart,
/// which is what `instance_id` exists to tell apart (a63ab / 043dd A5 L2).
fn new_process(
    fill: impl FnOnce(&mut [u8]) -> Result<(), getrandom::Error>,
) -> Result<Process, String> {
    let mut b = [0u8; 8];
    fill(&mut b).map_err(|e| format!("instance id: {e}"))?;
    Ok(Process {
        started_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        instance_id: b.iter().map(|x| format!("{x:02x}")).collect(),
    })
}

/// aibd calls this before it serves: no instance id, no start (same rule as the token).
pub fn process_ready() -> std::io::Result<()> {
    PROCESS
        .as_ref()
        .map(|_| ())
        .map_err(|e| std::io::Error::other(e.clone()))
}

pub fn router(state: AppState, guard_cfg: Arc<GuardConfig>) -> Router {
    // started_at = when the router was built
    std::sync::LazyLock::force(&PROCESS);
    // only `guard::ROUTES` is mounted: a route cannot be added without that list, and
    // the list is tested to sit under `/api/` (a9136 A3 L1)
    let mut r = Router::new();
    for path in guard::ROUTES {
        if let Some(h) = handlers(path) {
            r = r.route(path, h);
        }
    }
    r.fallback(crate::static_files::fallback)
        .with_state(state)
        // 預覽試跑: inside the guard (a caller is checked first); off, nothing is touched
        .layer(axum::middleware::from_fn(crate::dryrun::mark))
        .layer(axum::middleware::from_fn_with_state(
            guard_cfg,
            guard::guard,
        ))
}

/// The handlers of one `guard::ROUTES` entry (`None` for any other path, which is
/// never mounted).
pub fn handlers(path: &str) -> Option<MethodRouter<AppState>> {
    use guard::BOT_ART;
    use guard::{
        ACT, ASSIGNMENTS, BRAINS, BRAIN_CANDIDATES, CONSENT_PENDING, CONTACTS, DEV_FLOW_AFTERCLEAN,
        DEV_FLOW_BOARD, DEV_FLOW_COUNCIL, DEV_FLOW_COUNCIL_OUTSIDE, DEV_FLOW_CUSTOM_CELL,
        DEV_FLOW_CUSTOM_CELLS, DEV_FLOW_ITEM, DEV_FLOW_ITEM_CARD, DEV_FLOW_ITEM_CUSTOM,
        DEV_FLOW_ITEM_GRAPH, DEV_FLOW_ITEM_LOOKBACKS, DEV_FLOW_ITEM_PROMPT, DEV_FLOW_ITEM_SPANS,
        DEV_FLOW_ITEM_STEPS, DEV_FLOW_ITEM_TESTERS, DEV_FLOW_ITEM_TICKETS, DEV_FLOW_ITEM_TIMELINE,
        DEV_FLOW_PROJECT, DEV_FLOW_PROJECTS, DEV_FLOW_PROJECT_BREAKDOWN, DEV_FLOW_PROJECT_CELLS,
        DEV_FLOW_PROJECT_COUNCILS, DEV_FLOW_PROJECT_FOLDER, DEV_FLOW_PROJECT_ITEMS,
        DEV_FLOW_PROJECT_NEXT, DEV_FLOW_PROJECT_ROLLBACKS, DEV_FLOW_PROJECT_SEATS,
        DEV_FLOW_PROJECT_SETTINGS, DEV_FLOW_PROJECT_SUMMARY, DEV_FLOW_PROJECT_TALK,
        DEV_FLOW_PROJECT_TEAM, DEV_FLOW_PROJECT_TREE, DEV_FLOW_PROJECT_WAITING,
        DEV_FLOW_PROJECT_WAITS, DEV_FLOW_RESOURCES, DEV_FLOW_RULEBOOK, DEV_FLOW_RULEBOOKS,
        DEV_FLOW_RULEBOOK_CHANGES, DEV_FLOW_RULEBOOK_CONNECT, DEV_FLOW_RULEBOOK_GRAPH,
        DEV_FLOW_RULEBOOK_PROMPT, DOC, EVENTS, EVENTS_STREAM, FILE, FLOWS, GUIDE, HEALTH, HOST,
        HOSTS, MEDIA, METRICS, NEEDS, NODE, NODES_PLAN, NODE_ASSIGNMENTS, NODE_PREVIEW_TREE,
        NODE_USAGE, NOW, OWNER_CHECK, OWNER_TICKET, PAIR_CODE, PAIR_CODES, PAIR_CONFIRM, PAIR_NEXT,
        PAIR_PREFS, PAIR_PREVIEW, PAIR_RECONFIRM, PAIR_REDEEM, PAIR_REISSUE, PAIR_REVOKE,
        PAIR_STATUS, PERSONAS, PLUGIN_DATA, POWER, PREFS, PREVIEW, PREVIEW_DRYRUN, PREVIEW_HANDOFF,
        PREVIEW_SWAP, PREVIEW_UP, PROJECTS, ROLES, SEARCH, SEAT, SEATS, SEATS_OPEN, SEAT_SESSIONS,
        SEAT_TREE, SEAT_TREE_DIFF, SEAT_TREE_LOG, SEAT_USAGE, SEAT_WATCH, SESSION, SESSIONS,
        SESSION_OUTPUT, SESSION_OUTPUT_SEGMENTS, SESSION_POLICY, SLOTS, SLOT_ICON, THERMAL,
        THREADS, THREAD_LIST, TREE, USAGE, VERSION, WEB_PREVIEW_REDEEM,
    };
    let nope = sessions::method_not_allowed;
    Some(match path {
        HEALTH => get(health),
        EVENTS => get(events),
        EVENTS_STREAM => get(crate::events_push::stream),
        METRICS => get(metrics),
        THERMAL => get(thermal),
        SEATS => get(seats::list).post(seats::create).fallback(nope),
        SEATS_OPEN => post(seats::open).fallback(nope),
        // 5b560 12-08: one picture in base64 (media_put) is larger than axum's 2 MB default;
        // only this route takes more, and only from a caller the guard has let through
        ACT => post(crate::seat_input::act)
            .layer(axum::extract::DefaultBodyLimit::max(
                crate::media::ACT_BODY_MAX,
            ))
            .fallback(nope),
        // SPEC-paste-any-file: a file's own bytes, streamed; the route counts them itself (at
        // most 1 GiB, Content-Length a must), so only it has no body limit
        FILE => post(crate::attach_file::put)
            .layer(axum::extract::DefaultBodyLimit::disable())
            .fallback(nope),
        CONTACTS => get(crate::contacts_api::list).fallback(nope),
        FLOWS => get(crate::contacts_api::flows).fallback(nope),
        VERSION => get(crate::workspace::version).fallback(nope),
        PERSONAS => get(crate::workspace::personas).fallback(nope),
        CONSENT_PENDING => get(crate::consent_pending::pending).fallback(nope),
        NEEDS => get(crate::needs::list).fallback(nope),
        PROJECTS => get(crate::projects_api::projects).fallback(nope),
        ROLES => get(crate::registry::roles).fallback(nope),
        BRAINS => get(crate::registry::brains).fallback(nope),
        BRAIN_CANDIDATES => get(crate::registry::brain_candidates).fallback(nope),
        HOST => get(crate::workspace::host).fallback(nope),
        TREE => get(crate::workspace::tree).fallback(nope),
        ASSIGNMENTS => get(crate::assign::list).fallback(nope),
        NODE_ASSIGNMENTS => get(crate::assign::of_node).fallback(nope),
        NODE => get(crate::workspace::node).fallback(nope),
        NODES_PLAN => post(crate::plan_route::plan).fallback(nope),
        HOSTS => get(crate::hosts::list).fallback(nope),
        PLUGIN_DATA => get(crate::host_plugin::data).fallback(nope),
        NODE_USAGE => get(crate::usage::of_node).fallback(nope),
        NODE_PREVIEW_TREE => get(crate::preview_tree::tree).fallback(nope),
        PREVIEW_UP => get(crate::preview_tree::up_tree).fallback(nope),
        DOC => get(crate::docs::read).fallback(nope),
        MEDIA => get(crate::media::read).fallback(nope),
        SLOT_ICON => get(crate::slot_icons::read).fallback(nope),
        // shared bot core plan §11 (batch 6): a bot's downloaded output, by its preview ticket
        BOT_ART => get(crate::bot::artifacts::read).fallback(nope),
        SEAT_WATCH => get(crate::seat_watch::list).fallback(nope),
        SEARCH => get(crate::search::search).fallback(nope),
        PREVIEW => get(crate::preview::status).fallback(nope),
        PREVIEW_SWAP => get(crate::preview_swap::state)
            .post(crate::preview_swap::ask)
            .fallback(nope),
        PREVIEW_DRYRUN => post(crate::dryrun::ctl_act).fallback(nope),
        PREVIEW_HANDOFF => post(crate::preview_swap::handoff).fallback(nope),
        PREFS => get(crate::contacts_api::prefs).fallback(nope),
        NOW => get(crate::seat_now::list).fallback(nope),
        THREAD_LIST => get(crate::threads::list).fallback(nope),
        THREADS => get(crate::messages::thread).fallback(nope),
        SLOTS => get(crate::slots::list).fallback(nope),
        USAGE => get(crate::usage::list).fallback(nope),
        DEV_FLOW_PROJECTS => get(crate::dev_flow::list).fallback(nope),
        DEV_FLOW_PROJECT => get(crate::dev_flow::one).fallback(nope),
        DEV_FLOW_ITEM => get(crate::dev_flow_api::item).fallback(nope),
        DEV_FLOW_ITEM_TICKETS => get(crate::dev_flow_api::tickets).fallback(nope),
        DEV_FLOW_ITEM_STEPS => get(crate::dev_flow_api::steps).fallback(nope),
        DEV_FLOW_ITEM_SPANS => get(crate::dev_flow_api::spans).fallback(nope),
        DEV_FLOW_PROJECT_ITEMS => get(crate::dev_flow_api::project_items).fallback(nope),
        DEV_FLOW_RULEBOOK => get(crate::dev_flow_api::rulebook).fallback(nope),
        DEV_FLOW_RULEBOOK_PROMPT => get(crate::dev_flow_api::rulebook_prompt).fallback(nope),
        DEV_FLOW_PROJECT_SETTINGS => get(crate::dev_flow_api::project_settings).fallback(nope),
        DEV_FLOW_RULEBOOKS => get(crate::dev_flow_api::rulebooks).fallback(nope),
        DEV_FLOW_RULEBOOK_CHANGES => get(crate::dev_flow_api::rulebook_changes).fallback(nope),
        DEV_FLOW_ITEM_PROMPT => get(crate::dev_flow_api::item_prompt).fallback(nope),
        DEV_FLOW_ITEM_LOOKBACKS => get(crate::dev_flow_api::lookbacks).fallback(nope),
        DEV_FLOW_ITEM_TIMELINE => get(crate::dev_flow_timeline::timeline).fallback(nope),
        DEV_FLOW_ITEM_CARD => get(crate::dev_flow_card::card).fallback(nope),
        DEV_FLOW_PROJECT_TALK => get(crate::dev_flow_talk::talk).fallback(nope),
        DEV_FLOW_RESOURCES => get(crate::dev_flow_queue::resources).fallback(nope),
        DEV_FLOW_AFTERCLEAN => get(crate::dev_flow_afterclean::afterclean).fallback(nope),
        DEV_FLOW_PROJECT_TREE => get(crate::dev_flow_board::tree).fallback(nope),
        DEV_FLOW_PROJECT_WAITING => get(crate::dev_flow_board::waiting).fallback(nope),
        DEV_FLOW_PROJECT_SEATS => get(crate::dev_flow_seats::seats).fallback(nope),
        DEV_FLOW_PROJECT_NEXT => get(crate::dev_flow_next::next).fallback(nope),
        DEV_FLOW_PROJECT_CELLS => get(crate::dev_flow_cells::cells).fallback(nope),
        DEV_FLOW_BOARD => get(crate::dev_flow_board::board).fallback(nope),
        DEV_FLOW_PROJECT_BREAKDOWN => get(crate::dev_flow_split::breakdown).fallback(nope),
        DEV_FLOW_PROJECT_SUMMARY => get(crate::dev_flow_summary::summary).fallback(nope),
        DEV_FLOW_PROJECT_TEAM => get(crate::dev_flow_team::team).fallback(nope),
        DEV_FLOW_PROJECT_WAITS => get(crate::dev_flow_four::waits).fallback(nope),
        DEV_FLOW_PROJECT_ROLLBACKS => get(crate::dev_flow_rollback::rollbacks).fallback(nope),
        DEV_FLOW_PROJECT_FOLDER => get(crate::dev_flow_move::folder).fallback(nope),
        DEV_FLOW_RULEBOOK_GRAPH => get(crate::dev_flow_graph::graph).fallback(nope),
        DEV_FLOW_RULEBOOK_CONNECT => get(crate::dev_flow_graph::connect).fallback(nope),
        DEV_FLOW_ITEM_GRAPH => get(crate::dev_flow_graph::item_graph).fallback(nope),
        POWER => get(crate::dev_flow_graph::power).fallback(nope),
        DEV_FLOW_COUNCIL => get(crate::dev_flow_council::council).fallback(nope),
        DEV_FLOW_COUNCIL_OUTSIDE => get(crate::dev_flow_council::outside).fallback(nope),
        DEV_FLOW_PROJECT_COUNCILS => get(crate::dev_flow_council::councils).fallback(nope),
        DEV_FLOW_CUSTOM_CELLS => get(crate::dev_flow_custom::cells).fallback(nope),
        DEV_FLOW_CUSTOM_CELL => get(crate::dev_flow_custom::cell).fallback(nope),
        DEV_FLOW_ITEM_CUSTOM => get(crate::dev_flow_custom::item).fallback(nope),
        DEV_FLOW_ITEM_TESTERS => get(crate::dev_flow_testers::testers).fallback(nope),
        SEAT => get(seats::get_one).delete(seats::archive).fallback(nope),
        SEAT_TREE => get(crate::tree_read::tree).fallback(nope),
        SEAT_TREE_LOG => get(crate::tree_read::log).fallback(nope),
        SEAT_TREE_DIFF => get(crate::tree_read::diff).fallback(nope),
        SEAT_USAGE => get(crate::turn_usage::hourly).fallback(nope),
        SEAT_SESSIONS => get(sessions::list_for_seat)
            .post(sessions::create_for_seat)
            .fallback(nope),
        SESSIONS => get(sessions::list).post(sessions::create).fallback(nope),
        SESSION => get(sessions::get_one)
            .delete(sessions::delete_one)
            .fallback(nope),
        SESSION_OUTPUT => get(sessions::output).fallback(nope),
        SESSION_OUTPUT_SEGMENTS => get(sessions::output_segments).fallback(nope),
        PAIR_CODES => post(pair_api::create_code).fallback(nope),
        PAIR_CODE => get(pair_api::get_code)
            .delete(pair_api::cancel)
            .fallback(nope),
        PAIR_CONFIRM => post(pair_api::confirm).fallback(nope),
        PAIR_REDEEM => post(pair_api::redeem).fallback(nope),
        PAIR_STATUS => get(pair_api::status).fallback(nope),
        PAIR_REVOKE => post(pair_api::revoke).fallback(nope),
        PAIR_RECONFIRM => post(pair_api::reconfirm).fallback(nope),
        PAIR_PREFS => get(pair_api::prefs).fallback(nope),
        PAIR_NEXT => post(pair_api::next).fallback(nope),
        PAIR_PREVIEW => post(pair_api::preview_pass).fallback(nope),
        PAIR_REISSUE => post(pair_api::reissue).fallback(nope),
        OWNER_TICKET => get(crate::owner_ok::ticket_state).fallback(nope),
        SESSION_POLICY => get(crate::session_policy_setup::state).fallback(nope),
        OWNER_CHECK => get(crate::owner_probe_win::state).fallback(nope),
        GUIDE => get(crate::guide::get).fallback(nope),
        WEB_PREVIEW_REDEEM => post(crate::web_preview::redeem).fallback(nope),
        _ => return None,
    })
}

async fn health() -> Json<serde_json::Value> {
    // aibd does not start without it (`process_ready`); a router built without that check
    // answers null, never a made-up id
    let p = PROCESS.as_ref().ok();
    // reads the user's index.html: off the async threads (0eed7 L1 on 3b09b3ba)
    let web_source = tokio::task::spawn_blocking(crate::static_files::web_source)
        .await
        .unwrap_or("none");
    let preview_update = tokio::task::spawn_blocking(crate::preview::preview_update)
        .await
        .ok()
        .flatten();
    let preview_updated = tokio::task::spawn_blocking(crate::preview::preview_updated)
        .await
        .ok()
        .flatten();
    let preview_version = tokio::task::spawn_blocking(crate::preview::preview_version)
        .await
        .unwrap_or((None, None));
    let preview_swaps = tokio::task::spawn_blocking(crate::preview::preview_swaps)
        .await
        .unwrap_or_default();
    Json(serde_json::json!({
        "status": "ok",
        "api_version": API_VERSION,
        // §20: this is a preview build run by another aibd (the page shows 預覽 · 非正式區)
        "preview": crate::preview::is_preview(),
        "preview_name": crate::preview::preview_name(),
        "preview_id": crate::preview::preview_id(),
        // §23b (043dd a9405ae7): {version, behind, nag_secs, since} when a newer build waits
        // for 更新 (N-pv-up P1: from the version record)
        "preview_update": preview_update,
        // §23c: what the last swap brought, for the 「已更新」 line
        "preview_updated": preview_updated,
        "preview_version": preview_version.0,
        "preview_summary": preview_version.1,
        // §23d: the 載入彈窗's 「這次更新」 (who, when, from / to, what)
        "preview_history": crate::preview::history_of(&preview_swaps),
        "preview_swaps": preview_swaps,
        "version": env!("CARGO_PKG_VERSION"),
        // a local candidate's label (pv19-r1), shown by the page next to the version; null on a
        // published build. Never compared: the update check reads `version` (Andy 12-08 17:3x)
        "local_label": crate::selfcheck::LOCAL_LABEL,
        "started_at": p.map(|p| p.started_at),
        "instance_id": p.map(|p| p.instance_id.as_str()),
        // S107-userhtml: who serves `/` (user folder / built-in / none)
        "web_source": web_source,
        // web-live (3e53b PRE-READ-web-live r1): a dev build; the release run refuses `true`.
        // No folder here: health is read without a token and carries no path (043dd S3)
        "web_live": crate::static_files::WEB_LIVE,
        // 結束 AIB(f163c / ebab8 12-04 00:16): a page asked aibd to quit and it is winding down
        // (it serves until its sessions have stopped). Other tabs that heard of the quit keep
        // waiting for the end while this is true; a bool, nothing about who asked
        "quitting": crate::quit::quitting(),
    }))
}

/// S79-p11c (Windows acceptance 8, ADR 0005): whether this machine has thermal protection,
/// for a screen to show. See [`thermal_body`].
async fn thermal(State(st): State<AppState>) -> Json<serde_json::Value> {
    let guard = st.thermal.as_ref().map(|g| g.metrics());
    Json(thermal_body(std::env::consts::OS, guard))
}

/// The `/api/v1/thermal` answer. `supported`:
/// - `true`: the guard runs; `guard` holds its counters (as in `/metrics`);
/// - `false`: a platform with no thermal sensors aibd reads (Windows, Linux): no thermal
///   protection here, sessions are never held back by heat (`state` `unsupported`);
/// - `null`: macOS, but no guard is running (no sensor was readable at start, or its start
///   failed; the log says which) — not claimed as either.
pub fn thermal_body(os: &str, guard: Option<serde_json::Value>) -> serde_json::Value {
    match guard {
        Some(g) => serde_json::json!({"supported": true, "os": os, "state": "on", "guard": g}),
        None if os != "macos" => serde_json::json!({
            "supported": false, "os": os, "state": "unsupported",
            "why": "no thermal protection on this platform (ADR 0005): sessions are not held back by heat"
        }),
        None => serde_json::json!({
            "supported": null, "os": os, "state": "not_running",
            "why": "no thermal guard is running (no sensor read at start, or its start failed: see the log)"
        }),
    }
}

/// Counters for diagnosis. `lineage.selfcheck` is `ok`, `failed:<tag>` or
/// `unsupported`; `lineage.failures` counts M1 reads that failed after
/// start-up (a process being gone is not a failure). `pairing` has the
/// pairing channel and failure / rate-limit totals. `thermal` is the guard's
/// dry-run counters, or `null` when this machine has no sensor.
async fn metrics(
    State(st): State<AppState>,
    pairing: Option<axum::extract::Extension<Arc<crate::pairing::Pairing>>>,
) -> Json<serde_json::Value> {
    let pairing = pairing.map(|p| p.0.metrics());
    let thermal = st.thermal.as_ref().map(|g| g.metrics());
    Json(serde_json::json!({
        "lineage": st.lineage.status(), "pairing": pairing, "thermal": thermal
    }))
}

#[derive(Deserialize)]
struct EventsQuery {
    #[serde(default)]
    cursor: i64,
    limit: Option<u32>,
    aggregate_id: Option<String>,
    /// b58db R1: only these types, comma separated ([`events_types`]).
    types: Option<String>,
    /// b58db R1: `1` = the last `limit` events (of `types`), not the first after `cursor`.
    tail: Option<u8>,
}

/// At most this many types in one `types=`.
pub const EVENT_TYPES_MAX: usize = 32;

/// `types=` read: 1–[`EVENT_TYPES_MAX`] names of 1–64 `a-z 0-9 . _ -`, comma separated; `None`
/// for anything else (refused, never read as "every type").
pub fn events_types(raw: &str) -> Option<Vec<String>> {
    let v: Vec<String> = raw.split(',').map(str::to_owned).collect();
    let ok = |t: &String| {
        (1..=64).contains(&t.len())
            && t.bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
    };
    (v.len() <= EVENT_TYPES_MAX && v.iter().all(ok)).then_some(v)
}

/// `GET /api/v1/events?cursor=&limit=&aggregate_id=&types=&tail=`: oldest first; every answer
/// says `latest_cursor`, the newest event's `global_seq` (b58db R1 a: one request, no halving).
/// `types` (R1 b) keeps those types, `next_cursor` where to go on from (a filtered read that
/// came back short went through to `latest_cursor`); `tail=1` is the last `limit` and
/// `next_cursor` is `latest_cursor` (a cursor with it is refused).
async fn events(State(st): State<AppState>, Query(q): Query<EventsQuery>) -> Response {
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let bad = |field: &str| {
        error_response(
            ErrorCode::InvalidRequest,
            &format!("{field} is not one this read takes"),
            &guard::request_id(),
        )
    };
    let types = match q.types.as_deref().map(events_types) {
        None => None,
        Some(Some(t)) => Some(t),
        Some(None) => return bad("types"),
    };
    let tail = match q.tail {
        None | Some(0) => false,
        Some(1) if q.cursor <= 0 => true,
        Some(1) => return bad("cursor with tail"),
        Some(_) => return bad("tail"),
    };
    let store = st.store.clone();
    let cursor = q.cursor.max(0);
    let filtered = q.aggregate_id.is_some() || types.is_some();
    let plain = types.is_none() && !tail;
    let res = tokio::task::spawn_blocking(move || {
        // the newest first: what is read below is never past it
        let upto = store.latest_seq()?;
        let evs = match (plain, q.aggregate_id) {
            (true, Some(id)) => store.events_for_after(&id, cursor, limit)?,
            (true, None) => store.events_after(cursor, limit)?,
            (false, id) => {
                store.events_where(cursor, upto, limit, id.as_deref(), types.as_deref(), tail)?
            }
        };
        Ok::<_, aib_store::StoreError>((upto, evs))
    })
    .await;
    match res {
        Ok(Ok((upto, evs))) => {
            let last = evs.last().map(|e| e.global_seq);
            let short = evs.len() < limit as usize;
            let next = match (plain, tail, short, last) {
                (false, true, _, _) | (false, false, true, _) => upto.max(cursor),
                (_, _, _, Some(l)) => l,
                (_, _, _, None) => cursor,
            };
            // an event written after `upto` by the plain read: the newest is at least it
            let latest = upto.max(last.unwrap_or(0));
            let items: Vec<_> = evs
                .into_iter()
                .map(|e| {
                    serde_json::json!({
                        "global_seq": e.global_seq,
                        "event_id": e.event_id,
                        "aggregate_type": e.aggregate_type,
                        "aggregate_id": e.aggregate_id,
                        "sequence": e.sequence,
                        "type": e.event_type,
                        "schema_version": e.schema_version,
                        "correlation_id": e.correlation_id,
                        "occurred_at": e.occurred_at,
                        "payload": e.payload,
                    })
                })
                .collect();
            let mut body = serde_json::json!({"events": items, "next_cursor": next,
                "latest_cursor": latest});
            if filtered {
                body["filter_applied"] = serde_json::json!(true);
            }
            Json(body).into_response()
        }
        _ => {
            tracing::error!("events read failed");
            error_response(ErrorCode::Internal, "internal error", &guard::request_id())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{new_process, thermal_body};

    /// 3e53b 00:2x condition 4 (12-04): health itself, read right after a page asked, says
    /// quitting, and still does after another ask (one way); a bool, never the count.
    #[tokio::test]
    async fn health_says_quitting_once_a_page_asked_and_keeps_saying_it() {
        crate::quit::count_an_ask_for_a_test();
        let j = super::health().await.0;
        assert_eq!(
            j["quitting"],
            serde_json::json!(true),
            "reason: health_quitting {j}"
        );
        crate::quit::count_an_ask_for_a_test();
        let j = super::health().await.0;
        assert_eq!(
            j["quitting"],
            serde_json::json!(true),
            "reason: health_quitting_stays {j}"
        );
    }

    /// S79-p11c (Windows acceptance 8): Windows / Linux say `unsupported`, never `null` or
    /// a guess; a running guard says `on`; macOS without a guard is not claimed either way.
    #[test]
    fn the_thermal_answer_says_unsupported_where_there_is_no_sensor() {
        for os in ["windows", "linux"] {
            let b = thermal_body(os, None);
            assert_eq!(b["supported"], false, "{b}");
            assert_eq!(b["state"], "unsupported", "{b}");
            assert_eq!(b["os"], os, "{b}");
            assert!(b["why"].as_str().unwrap_or("").contains("ADR 0005"), "{b}");
        }
        let on = thermal_body("macos", Some(serde_json::json!({"t1": "on"})));
        assert_eq!(on["supported"], true, "{on}");
        assert_eq!(on["state"], "on", "{on}");
        assert_eq!(on["guard"]["t1"], "on", "{on}");
        let unknown = thermal_body("macos", None);
        assert!(unknown["supported"].is_null(), "{unknown}");
        assert_eq!(unknown["state"], "not_running", "{unknown}");
    }

    #[test]
    fn instance_id_needs_randomness() {
        // a failed read is an error (zeros would repeat on every restart)
        assert!(new_process(|_| Err(getrandom::Error::UNSUPPORTED)).is_err());
        let p = new_process(|b| {
            b.fill(0xab);
            Ok(())
        })
        .unwrap();
        assert_eq!(p.instance_id, "abababababababab");
    }
}
