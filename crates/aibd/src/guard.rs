//! Request guard applied to every route (ADR 0003). Order matters:
//! Host (DNS rebinding) -> Origin -> token-in-URL -> bearer token.
//!
//! Since pairing (ADR 0006 §7) the bearer is either the start-up token or a page
//! credential. A page credential never reaches `/api/v1/pair/codes*` (start-up token
//! only), and until it is confirmed it reaches only pair/status, pair/revoke and health.
//! `/api/v1/pair/redeem` accepts only aibd's own origin; every other path accepts aibd's own
//! origin too (the pages it serves post from it; 519d0 11-18 09:3x, 0eed7 VERIFY-workspace H1)
//! and the configured `AIBD_ALLOWED_ORIGINS`; `Origin: null` (the P2 local-file form) is
//! refused everywhere until P2 is built (043dd A4 L1).

use crate::pairing::{PageAccess, Pairing};
use crate::token::Token;
use aib_core::ErrorCode;
use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

pub const HEALTH: &str = "/api/v1/health";
pub const EVENTS: &str = "/api/v1/events";
/// S89-events-push (ADR 0003): the same events as SSE.
pub const EVENTS_STREAM: &str = "/api/v1/events/stream";
pub const METRICS: &str = "/api/v1/metrics";
/// S79-p11c (Windows acceptance 8, ADR 0005): does this machine have thermal protection.
pub const THERMAL: &str = "/api/v1/thermal";
pub const SEATS: &str = "/api/v1/seats";
pub const SEATS_OPEN: &str = "/api/v1/seats/open";
/// S89-input: a person acts on a seat (only `seat_input` for now).
pub const ACT: &str = "/api/v1/act";
/// Any file the person drops on the page, its own bytes (SPEC-paste-any-file-39ac5-1211).
pub const FILE: &str = crate::attach_file::ROUTE;
/// S89-talk-2b: the contact center's reads (writes are act types).
pub const CONTACTS: &str = "/api/v1/contacts";
pub const FLOWS: &str = "/api/v1/flows";
/// N-workspace (7b81e): what this aibd can do, the host box, the progress tree (read only).
pub const VERSION: &str = "/api/v1/version";
/// The persona cards a seat can be opened with (N-workspace wave 3, the page's add-a-seat).
pub const PERSONAS: &str = "/api/v1/personas";
/// 9ad07 12-16 C: the requests waiting for the owner's finger, each with its whole sheet
/// (the owner's page only: [`crate::consent_pending`]).
pub const CONSENT_PENDING: &str = "/api/v1/consent/pending";
/// 待決收齊: everything that waits for the person, in one list (the owner's page only:
/// [`crate::needs`]).
pub const NEEDS: &str = "/api/v1/needs";
/// Every project: the cards and the AI Dev Flow projects (9ad07 12-16 A).
pub const PROJECTS: &str = "/api/v1/projects";
/// N-ws-open-bind: the roles and second brains a page picks when it adds a seat.
pub const ROLES: &str = "/api/v1/roles";
pub const BRAINS: &str = "/api/v1/brains";
pub const BRAIN_CANDIDATES: &str = "/api/v1/brains/candidates";
pub const HOST: &str = "/api/v1/host";
pub const TREE: &str = "/api/v1/tree";
/// N-workspace second wave (7b81e): node × seat × role.
pub const ASSIGNMENTS: &str = "/api/v1/assignments";
pub const NODE_ASSIGNMENTS: &str = "/api/v1/nodes/{id}/assignments";
/// FLOW 1.1 (AI Dev Flow, 做法 r2): every project and one project (reads; its writes are act
/// types, `crate::dev_flow`).
pub const DEV_FLOW_PROJECTS: &str = "/api/v1/dev-flow/projects";
pub const DEV_FLOW_PROJECT: &str = "/api/v1/dev-flow/projects/{id}";
/// FLOW 1.2 (做法 r3 §2): one item, its tickets, its step moves and its time (reads;
/// `crate::dev_flow_api`).
pub const DEV_FLOW_ITEM: &str = "/api/v1/dev-flow/items/{id}";
pub const DEV_FLOW_ITEM_TICKETS: &str = "/api/v1/dev-flow/items/{id}/tickets";
pub const DEV_FLOW_ITEM_STEPS: &str = "/api/v1/dev-flow/items/{id}/steps";
pub const DEV_FLOW_ITEM_SPANS: &str = "/api/v1/dev-flow/items/{id}/spans";
/// FLOW 甲段其餘 §A (5.1.4): a project's items with the tree_rev they were read at (a read;
/// `crate::dev_flow_api`).
pub const DEV_FLOW_PROJECT_ITEMS: &str = "/api/v1/dev-flow/projects/{id}/items";
/// FLOW 2.1 (做法 r2 §1, §2): a rulebook's version, a cell's words as the AI reads them, a
/// project's settings (its ai_lang) (reads; `crate::dev_flow_api`).
pub const DEV_FLOW_RULEBOOK: &str = "/api/v1/dev-flow/rulebooks/{id}";
pub const DEV_FLOW_RULEBOOK_PROMPT: &str = "/api/v1/dev-flow/rulebooks/{id}/cells/{key}/prompt";
pub const DEV_FLOW_PROJECT_SETTINGS: &str = "/api/v1/dev-flow/projects/{id}/settings";
/// FLOW 2.2 (做法 r3 §3, §4): the rulebook list, and the words a task reads at a cell with its
/// own added rules (reads; `crate::dev_flow_api`).
pub const DEV_FLOW_RULEBOOKS: &str = "/api/v1/dev-flow/rulebooks";
/// FLOW 2.6.3: what each version of a rulebook changed from the one before.
pub const DEV_FLOW_RULEBOOK_CHANGES: &str = "/api/v1/dev-flow/rulebooks/{id}/changes";
pub const DEV_FLOW_ITEM_PROMPT: &str = "/api/v1/dev-flow/items/{id}/cells/{key}/prompt";
/// FLOW 3.2.3: a task's 回頭看單 (a read; `crate::dev_flow_lookback`).
pub const DEV_FLOW_ITEM_LOOKBACKS: &str = "/api/v1/dev-flow/items/{id}/lookbacks";
/// FLOW 3.3.3: the 紀錄 of an item and all under it (a read; `crate::dev_flow_timeline`).
pub const DEV_FLOW_ITEM_TIMELINE: &str = "/api/v1/dev-flow/items/{id}/timeline";
/// FLOW 3.3.2: the card of an item (a read; `crate::dev_flow_card`).
pub const DEV_FLOW_ITEM_CARD: &str = "/api/v1/dev-flow/items/{id}/card";
/// FLOW 4.1: a project's talk, its points and its drafts (`dev_flow_talk::talk`).
pub const DEV_FLOW_PROJECT_TALK: &str = "/api/v1/dev-flow/projects/{id}/talk";
/// FLOW 乙段 3.4 其餘: the heat, the build and merge queues, the bypasses and the coordinators
/// (a read; `crate::dev_flow_queue`).
pub const DEV_FLOW_RESOURCES: &str = "/api/v1/dev-flow/resources";
/// FLOW 乙段 6.3: the after-merge cleanup's lists, its trash and what is left for the person
/// (a read, the page's; `crate::dev_flow_afterclean`).
pub const DEV_FLOW_AFTERCLEAN: &str = "/api/v1/dev-flow/afterclean";
/// FLOW 3.3.1 (做法 r3 §1): a project's tree as the left tree draws it: each row's state,
/// progress and AI, and the project's proposals (a read; `crate::dev_flow_board`).
pub const DEV_FLOW_PROJECT_TREE: &str = "/api/v1/dev-flow/projects/{id}/tree";
/// FLOW 3.3.5 (做法 r3 M2): what of a project waits for the person, each thing once (a read;
/// `crate::dev_flow_waiting`).
pub const DEV_FLOW_PROJECT_WAITING: &str = "/api/v1/dev-flow/projects/{id}/waiting";
/// FLOW 3.3.7 (做法 r3 甲): how far every AI of a project is (a read; `crate::dev_flow_seats`).
pub const DEV_FLOW_PROJECT_SEATS: &str = "/api/v1/dev-flow/projects/{id}/seats";
/// What the person does next in a project, and who may be chosen for it (a read;
/// `crate::dev_flow_next`).
pub const DEV_FLOW_PROJECT_NEXT: &str = "/api/v1/dev-flow/projects/{id}/next";
/// FLOW 2.1.4 (做法 r3 乙): what each cell of a project's rulebooks was walked (a read;
/// `crate::dev_flow_cells`).
pub const DEV_FLOW_PROJECT_CELLS: &str = "/api/v1/dev-flow/projects/{id}/cells";
/// FLOW 3.3.6 (做法 r3 §2, §7): every project with its tab, station, the AIs at work and what waits
/// for the person (a read; `crate::dev_flow_board`).
pub const DEV_FLOW_BOARD: &str = "/api/v1/dev-flow/board";
/// FLOW 5.1: a project's breakdown, the tree now and its 先不做 (`dev_flow_split::breakdown`).
pub const DEV_FLOW_PROJECT_BREAKDOWN: &str = "/api/v1/dev-flow/projects/{id}/breakdown";
/// FLOW 5.2.1, 5.2.2: a project's summary rounds and summaries (`dev_flow_summary::summary`).
pub const DEV_FLOW_PROJECT_SUMMARY: &str = "/api/v1/dev-flow/projects/{id}/summary";
/// FLOW 5.2.4: a project's team and its versions (`dev_flow_team::team`).
pub const DEV_FLOW_PROJECT_TEAM: &str = "/api/v1/dev-flow/projects/{id}/team";
/// FLOW 6.2.4: a project's 等你 list, its usage and limit (`dev_flow_four::waits`).
pub const DEV_FLOW_PROJECT_WAITS: &str = "/api/v1/dev-flow/projects/{id}/waits";
/// FLOW 6.2.2: a project's rollbacks and their ends (`dev_flow_rollback::rollbacks`).
pub const DEV_FLOW_PROJECT_ROLLBACKS: &str = "/api/v1/dev-flow/projects/{id}/rollbacks";
/// FLOW 2.4.5 B: whose folder a project is worked in (`dev_flow_move::folder`).
pub const DEV_FLOW_PROJECT_FOLDER: &str = "/api/v1/dev-flow/projects/{id}/folder";
/// FLOW 2.3: a rulebook's version as a graph (`dev_flow_graph::graph`).
pub const DEV_FLOW_RULEBOOK_GRAPH: &str = "/api/v1/dev-flow/rulebooks/{id}/graph";
/// FLOW 2.3.8: where a dragged exit may land, asked once a drag (`dev_flow_graph::connect`).
pub const DEV_FLOW_RULEBOOK_CONNECT: &str = "/api/v1/dev-flow/rulebooks/{id}/graph/can-connect";
/// FLOW 2.3.4: a task's round painted on its version (`dev_flow_graph::item_graph`).
pub const DEV_FLOW_ITEM_GRAPH: &str = "/api/v1/dev-flow/items/{id}/graph";
/// FLOW 2.3.7: on battery, low power mode, read when a page asks (`dev_flow_graph::power`).
pub const POWER: &str = "/api/v1/power";
/// FLOW 乙段 2.5: a council (遇事不決): the page reads all of it, a member seat the question, the
/// summarizer the answers (`dev_flow_council::council`; a seat token may GET it, [`is_council`]).
pub const DEV_FLOW_COUNCIL: &str = "/api/v1/dev-flow/councils/{id}";
/// FLOW 乙段 2.5 §3: the text an outside member would be sent, before its send (the page's).
pub const DEV_FLOW_COUNCIL_OUTSIDE: &str = "/api/v1/dev-flow/councils/{id}/outside";
/// FLOW 乙段 2.5: a project's councils and the combos kept (the page's).
pub const DEV_FLOW_PROJECT_COUNCILS: &str = "/api/v1/dev-flow/projects/{id}/councils";
/// FLOW 2.4: the person's cells (latest versions), the proposals not handled and the four
/// classes (`dev_flow_custom::cells`; the page's).
pub const DEV_FLOW_CUSTOM_CELLS: &str = "/api/v1/dev-flow/custom-cells";
/// FLOW 2.4: one cell's versions and what uses it (`dev_flow_custom::cell`; the page's).
pub const DEV_FLOW_CUSTOM_CELL: &str = "/api/v1/dev-flow/custom-cells/{id}";
/// FLOW 2.4: the 問你 a task waits at and its seats' refused tools (`dev_flow_custom::item`).
pub const DEV_FLOW_ITEM_CUSTOM: &str = "/api/v1/dev-flow/items/{id}/custom";
/// FLOW 2.4.6: who tests a task, or each task of a small item, which of its testers' cells the
/// person may leave out, and the seats that could be named (`dev_flow_testers::testers`; the
/// page's).
pub const DEV_FLOW_ITEM_TESTERS: &str = "/api/v1/dev-flow/items/{id}/testers";
pub const NODE: &str = "/api/v1/nodes/{id}";
/// N-workspace-c4 A: aib-plan's writes while aibd holds the tree (seat token or start-up token).
pub const NODES_PLAN: &str = "/api/v1/nodes/plan";
pub const HOSTS: &str = "/api/v1/hosts";
/// AIB plugin spec v1 r2 §3.2: a plugin's data stream, read by the built-in page only.
pub const PLUGIN_DATA: &str = "/api/v1/plugins/{id}/data/{stream}";
/// N-workspace 第四波 (SPEC §15): one node's tokens, per seat per hour (the board's own count).
pub const NODE_USAGE: &str = "/api/v1/nodes/{id}/usage";
/// §23 上預覽 (a9136 N-pv-up): an item's tree with each 支點's light.
pub const NODE_PREVIEW_TREE: &str = "/api/v1/nodes/{id}/preview-tree";
/// The same tree in 043dd's page shape (`?node=<id>`).
pub const PREVIEW_UP: &str = "/api/v1/preview_up";
pub const DOC: &str = "/api/v1/doc";
/// The stuck-alert plugin's facts of each working seat (COUNCIL-r40-chat-next6 2).
pub const SEAT_WATCH: &str = "/api/v1/seat-watch";
/// A picture on a post, read back by the built-in page (afb95 TABLE-chat-access-afb95-1216 §5).
pub const MEDIA: &str = "/api/v1/media/{id}";
/// A custom slot's own icon, read back by the built-in page (DESIGN-r40-ai-slots §9).
pub const SLOT_ICON: &str = "/api/v1/slot-icons/{id}";
/// A bot's downloaded output, previewed in a sandboxed frame (shared bot core plan §11, batch
/// 6): a frame sends no bearer, so the path's short-lived ticket is the key
/// ([`crate::bot::artifacts::read`]).
pub const BOT_ART: &str = "/api/v1/bot-art/{ticket}";
/// §18 search (a9136 IFACE-search-a9136-1118).
pub const SEARCH: &str = "/api/v1/search";
/// §20 / §20b 預覽清單 (a9136 DESIGN-preview-a9136-1118; Andy 23:2x 不能寫死一個).
pub const PREVIEW: &str = "/api/v1/previews";
/// `aibd ctl preview swap` (Andy 11-21 06:1x; PREREAD-previewswap): the start-up token only.
pub const PREVIEW_SWAP: &str = "/api/v1/previews/{id}/swap";
/// `aibd ctl preview dryrun` (DESIGN-preview-dryrun r1): the start-up token only, from the parent.
pub const PREVIEW_DRYRUN: &str = "/api/v1/previews/{id}/dryrun";
/// Inside a preview: its parent asks the running seats for their handoff before a swap.
pub const PREVIEW_HANDOFF: &str = "/api/v1/preview/handoff";
pub const PREFS: &str = "/api/v1/prefs/{name}";
/// N-now: every seat's status line (a page or the start-up token; a seat token cannot read it).
pub const NOW: &str = "/api/v1/now";
/// S89-talk-2a: one thread of the message library.
/// N-workspace: the threads of many (`?node=`).
pub const THREAD_LIST: &str = "/api/v1/threads";
pub const THREADS: &str = "/api/v1/threads/{thread_id}";
/// N-workspace: the event slots (a page or the start-up token; a seat token cannot read them).
pub const SLOTS: &str = "/api/v1/slots";
/// N-workspace usage: every session's context used (a page or the start-up token).
pub const USAGE: &str = "/api/v1/usage";
pub const SEAT: &str = "/api/v1/seats/{id}";
pub const SEAT_SESSIONS: &str = "/api/v1/seats/{id}/sessions";
/// b58db r42 (Token 曲線): a seat's turn usage summed by hour, the last 168 hours (the built-in
/// page in this pairing only, as a session's turn usage; [`crate::turn_usage::hourly`]).
pub const SEAT_USAGE: &str = "/api/v1/seats/{id}/usage";
/// N-web-worktree r3: the reviewer reads the author seat's tree (tree_read).
pub const SEAT_TREE: &str = "/api/v1/seats/{id}/tree";
pub const SEAT_TREE_LOG: &str = "/api/v1/seats/{id}/tree/log";
pub const SEAT_TREE_DIFF: &str = "/api/v1/seats/{id}/tree/diff";
pub const SESSIONS: &str = "/api/v1/sessions";
pub const SESSION: &str = "/api/v1/sessions/{id}";
pub const SESSION_OUTPUT: &str = "/api/v1/sessions/{id}/output";
/// A session's output segments (001c4 12-11, API-seat-output-segments r2 §2).
pub const SESSION_OUTPUT_SEGMENTS: &str = "/api/v1/sessions/{id}/output/segments";
pub const PAIR_CODES: &str = "/api/v1/pair/codes";
pub const PAIR_CODE: &str = "/api/v1/pair/codes/{id}";
pub const PAIR_CONFIRM: &str = "/api/v1/pair/codes/{id}/confirm";
pub const PAIR_REDEEM: &str = "/api/v1/pair/redeem";
pub const PAIR_STATUS: &str = "/api/v1/pair/status";
pub const PAIR_REVOKE: &str = "/api/v1/pair/revoke";
/// BOUNDARY r3 §3: the owner's finger for a pairing carried over an update, before one action.
pub const PAIR_RECONFIRM: &str = "/api/v1/pair/reconfirm";
/// The code page's box default (SPEC §19b-2): public, read before the page is paired.
pub const PAIR_PREFS: &str = "/api/v1/pair/prefs";
/// SPEC §19f: the code page asks for the code that replaced its expired one (form `code=`).
pub const PAIR_NEXT: &str = "/api/v1/pair/next";
/// A preview's page shows the pass its parent's paired page opened it with (Andy 11-19).
pub const PAIR_PREVIEW: &str = "/api/v1/pair/preview";
/// The code page's 「重新取得配對碼」 (public; our own Origin only, as redeem).
pub const PAIR_REISSUE: &str = "/api/v1/pair/reissue";
/// GAP-repo-register G2 (043dd): a fingerprint ticket's state, so the page tells "not pressed
/// yet" from "refused" without resending the act.
pub const OWNER_TICKET: &str = "/api/v1/owner/tickets/{id}";
/// W-10 (IFACE-w10-session-policy r5): the policy file's state and what a look finds (page token).
pub const SESSION_POLICY: &str = "/api/v1/session-policy";
/// W-7 / ebab8 11-26 03:28: which kind of owner check this machine has (the Windows class of
/// [`crate::owner_probe_win`]); read only: no window, no key made (page token).
pub const OWNER_CHECK: &str = "/api/v1/owner-check";
/// 6770f IFACE-guide r3: the new-user guide's steps (booleans and fixed words only).
pub const GUIDE: &str = "/api/v1/guide";
/// 自訂畫面「看改好的」: a new tab trades its one-time code for a read-only token (public;
/// our own Origin only, as redeem; [`crate::web_preview`]).
pub const WEB_PREVIEW_REDEEM: &str = "/api/v1/web/preview/redeem";

/// Every route aibd mounts, and the only list it mounts from (`api::router` walks it;
/// `api::handlers` has no route of its own). The guard skips the bearer check for paths
/// outside `/api/` (static files), so each entry must sit under `/api/`: a route added
/// elsewhere, say `/healthz`, would answer without the token (a9136 A3 L1; tested).
pub const ROUTES: &[&str] = &[
    HEALTH,
    EVENTS,
    EVENTS_STREAM,
    METRICS,
    THERMAL,
    SEATS,
    SEATS_OPEN,
    ACT,
    FILE,
    CONTACTS,
    FLOWS,
    VERSION,
    PERSONAS,
    CONSENT_PENDING,
    NEEDS,
    PROJECTS,
    ROLES,
    BRAINS,
    BRAIN_CANDIDATES,
    HOST,
    TREE,
    ASSIGNMENTS,
    NODE_ASSIGNMENTS,
    DEV_FLOW_PROJECTS,
    DEV_FLOW_PROJECT,
    DEV_FLOW_ITEM,
    DEV_FLOW_ITEM_TICKETS,
    DEV_FLOW_ITEM_STEPS,
    DEV_FLOW_ITEM_SPANS,
    DEV_FLOW_PROJECT_ITEMS,
    DEV_FLOW_RULEBOOK,
    DEV_FLOW_RULEBOOK_PROMPT,
    DEV_FLOW_PROJECT_SETTINGS,
    DEV_FLOW_RULEBOOKS,
    DEV_FLOW_RULEBOOK_CHANGES,
    DEV_FLOW_ITEM_PROMPT,
    DEV_FLOW_ITEM_LOOKBACKS,
    DEV_FLOW_ITEM_TIMELINE,
    DEV_FLOW_ITEM_CARD,
    DEV_FLOW_PROJECT_TALK,
    DEV_FLOW_RESOURCES,
    DEV_FLOW_AFTERCLEAN,
    DEV_FLOW_PROJECT_TREE,
    DEV_FLOW_PROJECT_WAITING,
    DEV_FLOW_PROJECT_SEATS,
    DEV_FLOW_PROJECT_NEXT,
    DEV_FLOW_PROJECT_CELLS,
    DEV_FLOW_BOARD,
    DEV_FLOW_PROJECT_BREAKDOWN,
    DEV_FLOW_PROJECT_SUMMARY,
    DEV_FLOW_PROJECT_TEAM,
    DEV_FLOW_PROJECT_WAITS,
    DEV_FLOW_PROJECT_ROLLBACKS,
    DEV_FLOW_PROJECT_FOLDER,
    DEV_FLOW_RULEBOOK_GRAPH,
    DEV_FLOW_RULEBOOK_CONNECT,
    DEV_FLOW_ITEM_GRAPH,
    POWER,
    DEV_FLOW_COUNCIL,
    DEV_FLOW_COUNCIL_OUTSIDE,
    DEV_FLOW_PROJECT_COUNCILS,
    DEV_FLOW_CUSTOM_CELLS,
    DEV_FLOW_CUSTOM_CELL,
    DEV_FLOW_ITEM_CUSTOM,
    DEV_FLOW_ITEM_TESTERS,
    NODES_PLAN,
    NODE,
    HOSTS,
    PLUGIN_DATA,
    NODE_USAGE,
    NODE_PREVIEW_TREE,
    PREVIEW_UP,
    DOC,
    MEDIA,
    SLOT_ICON,
    BOT_ART,
    SEAT_WATCH,
    SEARCH,
    PREVIEW,
    PREVIEW_SWAP,
    PREVIEW_DRYRUN,
    PREVIEW_HANDOFF,
    PREFS,
    NOW,
    THREAD_LIST,
    THREADS,
    SLOTS,
    USAGE,
    SEAT,
    SEAT_SESSIONS,
    SEAT_USAGE,
    SEAT_TREE,
    SEAT_TREE_LOG,
    SEAT_TREE_DIFF,
    SESSIONS,
    SESSION,
    SESSION_OUTPUT,
    SESSION_OUTPUT_SEGMENTS,
    PAIR_CODES,
    PAIR_CODE,
    PAIR_CONFIRM,
    PAIR_REDEEM,
    PAIR_STATUS,
    PAIR_REVOKE,
    PAIR_RECONFIRM,
    PAIR_PREFS,
    PAIR_NEXT,
    PAIR_PREVIEW,
    PAIR_REISSUE,
    OWNER_TICKET,
    SESSION_POLICY,
    OWNER_CHECK,
    GUIDE,
    WEB_PREVIEW_REDEEM,
];

/// Paths reachable without the bearer token (Host/Origin still apply). Redeem is
/// authenticated by the pairing code in its body.
/// Routes answered without any token (the code page runs before pairing).
pub const PUBLIC_PATHS: &[&str] = &[
    HEALTH,
    PAIR_REDEEM,
    PAIR_PREFS,
    PAIR_NEXT,
    PAIR_PREVIEW,
    PAIR_REISSUE,
    WEB_PREVIEW_REDEEM,
];

/// A [`BOT_ART`] path: one plain ticket segment, no more (the handler checks the ticket).
pub fn bot_art_path(path: &str) -> bool {
    path.strip_prefix(crate::bot::artifacts::ROUTE_PREFIX)
        .is_some_and(crate::bot::artifacts::ticket_ok)
}

/// What an unconfirmed page credential may call (ADR 0006 §7); health is public anyway.
const UNCONFIRMED_PATHS: &[&str] = &[PAIR_STATUS, PAIR_REVOKE, GUIDE];

/// Routes whose path may appear in logs: every route (08de5 11-28, n=55: every act was
/// `<unmatched>`, a 403 could not be told from which call). A route with `{…}` is logged as
/// its template, never the path's own segment ([`loggable_path`]). Anything else is logged as
/// `UNMATCHED_PATH`, so a path like `/api/v1/<token>` never reaches the log.
pub const LOGGED_ROUTES: &[&str] = ROUTES;
pub const UNMATCHED_PATH: &str = "<unmatched>";

/// Query parameter names that look like credentials; any of them is refused.
const CREDENTIAL_PARAMS: &[&str] = &[
    "token",
    "access_token",
    "auth",
    "authorization",
    "bearer",
    "key",
    "api_key",
    "apikey",
];

#[derive(Debug)]
pub struct GuardConfig {
    pub allowed_hosts: Vec<String>,
    pub allowed_origins: Vec<String>,
    pub token: Token,
    /// aibd's own origins (`http://` + each allowed host): the only ones pair/redeem takes, and
    /// taken on every other path too (a page aibd serves posts from them).
    pub own_origins: Vec<String>,
    pub pairing: Arc<Pairing>,
}

/// Who made the request; the guard puts it in the request extensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caller {
    /// No bearer (public paths).
    Anonymous,
    /// The start-up token (owner-only token file).
    StartupToken,
    /// A page credential from pairing.
    Page(PageAccess),
    /// S89-talk-1: a seat's own token ([`crate::seat_token`]); the digest only.
    /// It lists the seats of its cabin and sends to one; nothing else.
    Seat(crate::seat_token::Key),
}

impl GuardConfig {
    pub fn new(port: u16, ipv6: bool, allowed_origins: Vec<String>, token: Token) -> Self {
        let mut allowed_hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        if ipv6 {
            allowed_hosts.push(format!("[::1]:{port}"));
        }
        let own_origins = allowed_hosts
            .iter()
            .map(|h| format!("http://{h}"))
            .collect();
        GuardConfig {
            allowed_hosts,
            allowed_origins,
            token,
            own_origins,
            pairing: Arc::new(Pairing::default()),
        }
    }

    /// Use this pairing state (tests pass one with a fake clock).
    pub fn with_pairing(mut self, pairing: Arc<Pairing>) -> Self {
        self.pairing = pairing;
        self
    }
}

/// Under `/api` (bearer rules, `no-store`); everything else is a static file.
pub fn is_api(path: &str) -> bool {
    path == "/api" || path.starts_with("/api/")
}

/// `/api/v1/seats/<one name>/tree`, `…/tree/log` or `…/tree/diff` (a seat token may read these;
/// tree_read decides whether this seat may read that one).
pub fn is_seat_tree(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/api/v1/seats/") else {
        return false;
    };
    let Some((id, tail)) = rest.split_once('/') else {
        return false;
    };
    !id.is_empty() && matches!(tail, "tree" | "tree/log" | "tree/diff")
}

/// `/api/v1/dev-flow/councils/<one id>`: a seat token may read a council (FLOW 乙段 2.5 §2;
/// `dev_flow_council::view_answer` gives a member the question only, the summarizer the
/// answers, anyone else 403).
pub fn is_council(path: &str) -> bool {
    let Some(id) = path.strip_prefix("/api/v1/dev-flow/councils/") else {
        return false;
    };
    !id.is_empty() && !id.contains('/')
}

pub fn request_id() -> String {
    let mut b = [0u8; 8];
    let _ = getrandom::fill(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn error_response(code: ErrorCode, message: &str, request_id: &str) -> Response {
    let status =
        StatusCode::from_u16(code.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let body = serde_json::json!({
        "code": code.as_str(),
        "message": message,
        "request_id": request_id,
    });
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

fn single_header(h: &HeaderMap, name: header::HeaderName) -> Result<Option<&str>, ()> {
    let mut it = h.get_all(name).iter();
    match (it.next(), it.next()) {
        (None, _) => Ok(None),
        (Some(v), None) => v.to_str().map(Some).map_err(|_| ()),
        (Some(_), Some(_)) => Err(()), // duplicated header: refuse rather than guess
    }
}

/// `application/x-www-form-urlencoded` decoding: `+` is a space, `%XX` a byte.
/// Invalid escapes are kept literally (the check below still sees them).
pub(crate) fn form_decode(s: &str) -> String {
    fn hex(c: u8) -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' => {
                match (
                    b.get(i + 1).copied().and_then(hex),
                    b.get(i + 2).copied().and_then(hex),
                ) {
                    (Some(h), Some(l)) => {
                        out.push(h * 16 + l);
                        i += 2;
                    }
                    _ => out.push(b'%'),
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn query_has_credential(query: &str, token: &Token) -> bool {
    // Names: each key decoded twice (`%74oken`, `%2574oken`), case-insensitive.
    let names_hit = query.split('&').any(|pair| {
        let (k, _) = pair.split_once('=').unwrap_or((pair, ""));
        let k = form_decode(&form_decode(k)).to_ascii_lowercase();
        CREDENTIAL_PARAMS.contains(&k.trim())
    });
    // Values: the token itself, raw, encoded once or twice, anywhere.
    let once = form_decode(query);
    let twice = form_decode(&once);
    let value_hit = [query, once.as_str(), twice.as_str()]
        .iter()
        .any(|q| q.contains(token.expose()));
    names_hit || value_hit
}

/// A live page credential anywhere in the path or the query (each segment / value raw,
/// decoded once and twice). Only 43-character candidates (base64url of 32 bytes) are
/// hashed and looked up, so this costs nothing on ordinary URLs (043dd A4 L5).
fn page_credential_in_url(cfg: &GuardConfig, path: &str, query: Option<&str>) -> bool {
    let parts = path
        .split('/')
        .chain(query.into_iter().flat_map(|q| q.split('&')))
        .flat_map(|p| p.split('='));
    for part in parts {
        let once = form_decode(part);
        let twice = form_decode(&once);
        for cand in [part, once.as_str(), twice.as_str()] {
            if cand.len() == 43 && cfg.pairing.access(cand).is_some() {
                return true;
            }
        }
    }
    false
}

/// Reads a preview token never makes: a GET that changes something (audit of 12-11 for 自訂畫面
/// 「看改好的」): `previews` may swap a running preview build, a seat tree's log and diff fetch
/// into the author's repository. (The pairing routes are refused as a whole.) The reads left
/// write only their own audit or housekeeping events (`doc.read`, `worktree.read`,
/// `guide.changed`, the tree's once-a-run outside-write check), as the built-in page's do.
const PREVIEW_NOT_READ: &[&str] = &[PREVIEW, SEAT_TREE_LOG, SEAT_TREE_DIFF];

/// What a preview token may call: a read outside [`preview_may_not_read`], or `POST /act`
/// (where the act handler takes `web_state` only).
fn preview_may(method: &Method, path: &str) -> bool {
    let read = matches!(*method, Method::GET | Method::HEAD) && !preview_may_not_read(path);
    read || (path == ACT && *method == Method::POST)
}

/// Is `path` one a preview token may not read?
fn preview_may_not_read(path: &str) -> bool {
    path.starts_with("/api/v1/pair/")
        || PREVIEW_NOT_READ
            .iter()
            .any(|r| *r == path || is_template_of(r, path))
}

/// Does the path or the query carry a preview code or token ([`crate::web_preview::PREFIX`]),
/// as sent or decoded once or twice?
fn preview_in_url(path: &str, query: Option<&str>) -> bool {
    [path, query.unwrap_or_default()].iter().any(|p| {
        let once = form_decode(p);
        let twice = form_decode(&once);
        [*p, once.as_str(), twice.as_str()]
            .iter()
            .any(|c| crate::web_preview::in_url(c))
    })
}

/// The path as it may be logged: a known route, a route's template (its `{…}` segments in
/// place of the path's: an id or a name never reaches the log), or a fixed placeholder. A
/// route without `{…}` is taken first (`/pair/redeem` is not `/pair/codes/{id}`'s).
pub fn loggable_path(path: &str) -> &'static str {
    LOGGED_ROUTES
        .iter()
        .find(|r| **r == path)
        .or_else(|| LOGGED_ROUTES.iter().find(|r| is_template_of(r, path)))
        .copied()
        .unwrap_or(UNMATCHED_PATH)
}

/// Is `path` `route` with each `{…}` segment one non-empty segment (and `route` has one)?
fn is_template_of(route: &str, path: &str) -> bool {
    let is_slot = |r: &str| r.len() > 2 && r.starts_with('{') && r.ends_with('}');
    let (mut a, mut b) = (route.split('/'), path.split('/'));
    let mut slots = 0;
    loop {
        match (a.next(), b.next()) {
            (None, None) => return slots > 0,
            (Some(r), Some(p)) if is_slot(r) => {
                if p.is_empty() {
                    return false;
                }
                slots += 1;
            }
            (Some(r), Some(p)) if r == p => {}
            _ => return false,
        }
    }
}

/// The act a request was (a known act's name only), put on the response by the act route
/// for the request's log line ([`guard`]).
#[derive(Debug, Clone, Copy)]
pub struct LoggedAct(pub &'static str);

/// The code a request was refused with (a fixed word), put on the response for its log line.
#[derive(Debug, Clone, Copy)]
pub struct LoggedCode(pub &'static str);

/// Placeholder for any non-standard HTTP method in logs.
pub const OTHER_METHOD: &str = "<other>";

/// The method as it may be logged: a standard method, or a fixed
/// placeholder. A method is an arbitrary token on the wire, so a caller could
/// put a secret there (review by @3f312, 11-07).
pub fn loggable_method(m: &Method) -> &'static str {
    const STANDARD: [Method; 9] = [
        Method::GET,
        Method::POST,
        Method::PUT,
        Method::DELETE,
        Method::PATCH,
        Method::HEAD,
        Method::OPTIONS,
        Method::CONNECT,
        Method::TRACE,
    ];
    STANDARD
        .iter()
        .find(|s| *s == m)
        .map(|s| s.as_str())
        .unwrap_or(OTHER_METHOD)
}

pub async fn guard(
    State(cfg): State<Arc<GuardConfig>>,
    mut req: Request<Body>,
    next: Next,
) -> Response {
    let rid = request_id();
    // never log the raw method, path or query: any of them may carry a secret
    let method = loggable_method(req.method());
    let path = loggable_path(req.uri().path());
    let raw_path = req.uri().path().to_string();
    let verdict = check(&cfg, &req);
    let mut resp = match verdict {
        Err((code, msg)) => {
            let touch_failure = if code == ErrorCode::Unauthorized
                && msg == "wrong token"
                && raw_path == PAIR_STATUS
                && *req.method() == Method::GET
            {
                single_header(req.headers(), header::AUTHORIZATION)
                    .ok()
                    .flatten()
                    .and_then(|header| header.strip_prefix("Bearer "))
                    .and_then(|bearer| cfg.pairing.revoked_touch_failure(bearer))
            } else {
                None
            };
            let mut r = match touch_failure {
                Some(reason) => {
                    let retry_at = (reason == "pair_touch_limited")
                        .then(|| cfg.pairing.touch_wait())
                        .flatten()
                        .map(|wait| crate::owner_ok::unix_now() + wait.as_secs().max(1));
                    let mut body = crate::owner_ok::refusal_at(reason, None);
                    if let Some(at) = retry_at {
                        body["retry_at"] = serde_json::json!(at);
                    }
                    body["code"] = serde_json::json!("unauthorized");
                    body["request_id"] = serde_json::json!(rid);
                    (StatusCode::UNAUTHORIZED, axum::Json(body)).into_response()
                }
                None => error_response(code, msg, &rid),
            };
            r.extensions_mut().insert(LoggedCode(code.as_str()));
            r
        }
        Ok(caller) => {
            req.extensions_mut().insert(caller);
            req.extensions_mut().insert(cfg.pairing.clone());
            next.run(req).await
        }
    };
    crate::static_files::api_no_store(&raw_path, &mut resp);
    let act = resp.extensions().get::<LoggedAct>().map_or("-", |a| a.0);
    let code = resp.extensions().get::<LoggedCode>().map_or("-", |c| c.0);
    tracing::info!(request_id = %rid, %method, %path, status = resp.status().as_u16(), act, code, "request");
    resp
}

fn check(cfg: &GuardConfig, req: &Request<Body>) -> Result<Caller, (ErrorCode, &'static str)> {
    let h = req.headers();

    let host = single_header(h, header::HOST)
        .map_err(|_| (ErrorCode::HostNotAllowed, "bad Host header"))?
        .ok_or((ErrorCode::HostNotAllowed, "missing Host header"))?;
    if !cfg
        .allowed_hosts
        .iter()
        .any(|a| a.eq_ignore_ascii_case(host))
    {
        return Err((
            ErrorCode::HostNotAllowed,
            "Host is not this loopback service",
        ));
    }

    let path = req.uri().path();
    let origin = single_header(h, header::ORIGIN)
        .map_err(|_| (ErrorCode::OriginNotAllowed, "bad Origin header"))?;
    if path == PAIR_REDEEM
        || path == PAIR_NEXT
        || path == PAIR_PREVIEW
        || path == PAIR_REISSUE
        || path == WEB_PREVIEW_REDEEM
    {
        // W1: the person types the code into a page aibd serves, so the form comes from our
        // own origin. `null` (the P2 local-file form) is not taken until P2 is built: today
        // it would only let any web page's sandboxed frame fill the failure limit (043dd L1)
        let ok = origin.is_some_and(|o| cfg.own_origins.iter().any(|a| a.eq_ignore_ascii_case(o)));
        if !ok {
            return Err((ErrorCode::OriginNotAllowed, "Origin is not allowed"));
        }
    } else {
        let own = |o: &str| cfg.own_origins.iter().any(|x| x.eq_ignore_ascii_case(o));
        match origin {
            // `null` identifies nothing (sandboxed frames, data: pages, any local file)
            Some("null") => return Err((ErrorCode::OriginNotAllowed, "Origin is not allowed")),
            // H1 (0eed7 VERIFY-workspace-0eed7-2436023c): a browser sends Origin on every POST;
            // the pages aibd serves itself come from its own origin and must reach act
            Some(o) if !cfg.allowed_origins.iter().any(|a| a == o) && !own(o) => {
                return Err((ErrorCode::OriginNotAllowed, "Origin is not allowed"))
            }
            _ => {}
        }
    }

    let raw_path = req.uri().path();
    if [
        raw_path.to_string(),
        form_decode(raw_path),
        form_decode(&form_decode(raw_path)),
    ]
    .iter()
    .any(|p| p.contains(cfg.token.expose()))
    {
        return Err((
            ErrorCode::TokenInUrl,
            "credentials must not be sent in the URL",
        ));
    }
    if let Some(q) = req.uri().query() {
        if query_has_credential(q, &cfg.token) {
            return Err((
                ErrorCode::TokenInUrl,
                "credentials must not be sent in the URL",
            ));
        }
    }

    if page_credential_in_url(cfg, raw_path, req.uri().query())
        || preview_in_url(raw_path, req.uri().query())
    {
        return Err((
            ErrorCode::TokenInUrl,
            "credentials must not be sent in the URL",
        ));
    }

    if path.starts_with("/api/v1/pair/") && req.uri().query().is_some() {
        // pairing codes and credentials travel only in bodies and headers
        return Err((
            ErrorCode::TokenInUrl,
            "credentials must not be sent in the URL",
        ));
    }

    // static files (ADR 0006 §6) are public and identical for every caller
    // shared bot core plan §11 (batch 6): a bot output's preview frame sends no bearer; its
    // path's one-time ticket is the key, checked by the handler (crate::bot::artifacts::read)
    if bot_art_path(path) {
        return Ok(Caller::Anonymous);
    }
    if PUBLIC_PATHS.contains(&path) || !is_api(path) {
        return Ok(Caller::Anonymous);
    }
    let auth = single_header(h, header::AUTHORIZATION)
        .map_err(|_| (ErrorCode::Unauthorized, "bad Authorization header"))?
        .ok_or((ErrorCode::Unauthorized, "missing bearer token"))?;
    let presented = auth
        .strip_prefix("Bearer ")
        .ok_or((ErrorCode::Unauthorized, "expected Bearer token"))?;
    if cfg.token.matches(presented) {
        return Ok(Caller::StartupToken);
    }
    // S89-talk-1 (DECISION-council-seat-talk §驗收刀: a seat token on pair / seats/open ⇒ 403):
    // a seat may only list seats and send (the handlers narrow both to its cabin)
    if let Some(key) = crate::seat_token::tokens().key(presented) {
        // C18 (LIST-host-seat-outbound-tools r1; 3e53b PREREAD P1): a host seat's token runs
        // its host tools through /act and reaches nothing else (no seat list, tree or plan)
        if crate::seat_token::tokens().host_only(&key) {
            if path == ACT && *req.method() == Method::POST {
                return Ok(Caller::Seat(key));
            }
            return Err((
                ErrorCode::PageWriteNotAllowed,
                "a host seat's token only runs its host tools",
            ));
        }
        let ok = (path == SEATS && matches!(*req.method(), Method::GET | Method::HEAD))
            // N-workspace-c4 A (5d33a L1): a seat writes the tree as itself through aib-plan
            || (path == NODES_PLAN && *req.method() == Method::POST)
            // N-web-worktree r3: a seat reads another seat's tree (tree_read checks it is the
            // reviewer on a node both are on)
            || (is_seat_tree(path) && matches!(*req.method(), Method::GET | Method::HEAD))
            // FLOW 乙段 2.5 §2: a member or the summarizer reads its council (only it)
            || (is_council(path) && matches!(*req.method(), Method::GET | Method::HEAD))
            || (path == ACT && *req.method() == Method::POST);
        if !ok {
            return Err((
                ErrorCode::PageWriteNotAllowed,
                "a seat token may only list its cabin's seats and send to them",
            ));
        }
        return Ok(Caller::Seat(key));
    }
    // 自訂畫面「看改好的」: a preview token reads (GET outside pairing) and sends `web_state`
    // through act (the act handler takes nothing else); it ends with the pairing that opened it
    if let Some((digest, parent)) = crate::web_preview::token(presented) {
        if !cfg.pairing.confirmed_digest(parent) {
            return Err((ErrorCode::Unauthorized, "wrong token"));
        }
        if !preview_may(req.method(), path) {
            return Err((ErrorCode::PageWriteNotAllowed, "a preview only reads"));
        }
        return Ok(Caller::Page(crate::pairing::PageAccess {
            digest,
            confirmed: true,
            user_page: false,
            carried: false,
            preview: true,
        }));
    }
    let Some(page) = cfg.pairing.access(presented) else {
        return Err((ErrorCode::Unauthorized, "wrong token"));
    };
    if path == PAIR_CODES || path.starts_with("/api/v1/pair/codes/") {
        return Err((
            ErrorCode::Unauthorized,
            "this endpoint takes the start-up token only",
        ));
    }
    if !page.confirmed && !UNCONFIRMED_PATHS.contains(&path) {
        return Err((
            ErrorCode::PairingUnconfirmed,
            "confirm the short code in the terminal first",
        ));
    }
    // a9136 A4 M1: a page credential stays weaker than the start-up token. Until the
    // launch-profile routes exist (Q2: the page sends a profile name, never argv), a
    // confirmed page may only read, and revoke itself.
    // S89-input: and type to a seat (`POST /api/v1/act`, seat_input only; the handler checks
    // the kind and the confirmation again).
    let reads = matches!(*req.method(), Method::GET | Method::HEAD);
    // BOUNDARY r3 §3: the re-confirm ask (the handler takes carried pairings only)
    if path == PAIR_RECONFIRM && *req.method() == Method::POST {
        return Ok(Caller::Page(page));
    }
    // any file (afb95 REVIEW-spec-paste-any-file Q1): its bytes to `POST /api/v1/file`; the
    // handler refuses a carried pairing and a user folder's page again
    let file = path == FILE && *req.method() == Method::POST;
    if !reads && path != PAIR_REVOKE && path != ACT && !file {
        return Err((
            ErrorCode::PageWriteNotAllowed,
            "the page credential can only read for now",
        ));
    }
    Ok(Caller::Page(page))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 自訂畫面「看改好的」: a preview token never reads a route whose GET changes something.
    #[test]
    fn a_preview_does_not_read_what_writes() {
        for p in [
            "/api/v1/previews",
            "/api/v1/seats/s1/tree/log",
            "/api/v1/seats/s1/tree/diff",
            "/api/v1/pair/status",
            "/api/v1/pair/codes/x",
        ] {
            assert!(preview_may_not_read(p), "reason: preview_reads {p}");
        }
        for p in [
            "/api/v1/seats",
            "/api/v1/seats/s1/tree",
            "/api/v1/tree",
            "/api/v1/now",
        ] {
            assert!(!preview_may_not_read(p), "reason: preview_cannot_read {p}");
        }
        assert!(preview_may(&Method::GET, "/api/v1/seats"));
        assert!(preview_may(&Method::POST, ACT), "reason: preview_no_state");
        for (m, p) in [
            (Method::POST, SESSIONS),
            (Method::POST, PAIR_REVOKE),
            (Method::DELETE, "/api/v1/seats/s1"),
            (Method::PUT, ACT),
            (Method::GET, "/api/v1/previews"),
        ] {
            assert!(!preview_may(&m, p), "reason: preview_reaches {m} {p}");
        }
        assert!(preview_in_url("/api/v1/seats", Some("t=aibpv_x")));
        assert!(
            preview_in_url("/x/aibpv%5Fy", None),
            "reason: decoded_once_missed"
        );
        assert!(!preview_in_url("/api/v1/seats", Some("t=1")));
    }

    /// 08de5 11-28 (n=55: every act and its 403 logged as `<unmatched>`): a route is logged as
    /// itself, one with `{…}` as its template (never the path's segment), a route without one
    /// first, anything else as the placeholder.
    #[test]
    fn a_path_is_logged_as_its_route_or_template_only() {
        assert_eq!(loggable_path("/api/v1/act"), ACT, "reason: act_unmatched");
        assert_eq!(loggable_path("/api/v1/session-policy"), SESSION_POLICY);
        assert_eq!(
            loggable_path("/api/v1/seats/s3cr3t-id"),
            SEAT,
            "reason: template_not_used"
        );
        assert_eq!(
            loggable_path("/api/v1/seats/s3cr3t-id/tree/log"),
            SEAT_TREE_LOG
        );
        assert_eq!(
            loggable_path("/api/v1/pair/redeem"),
            PAIR_REDEEM,
            "reason: fixed_route_taken_as_template"
        );
        for p in [
            "/api/v1/seats/",
            "/api/v1/seats//tree",
            "/api/v1/seats/a/b",
            "/api/v1/nope",
            "/api/v1/act/x",
            "/api/v1/",
        ] {
            assert_eq!(loggable_path(p), UNMATCHED_PATH, "reason: matched {p}");
        }
        assert!(
            !is_template_of(ACT, ACT),
            "reason: route_without_slot_is_template"
        );
    }
}
