//! N-workspace (ORDER-workspace-519d0-1118, 7b81e row; SPEC-workspace-multiseat §3 / §9 / §10):
//! three reads the workspace page needs and aibd did not have.
//!
//! - `GET /api/v1/version`: what this aibd can do, so a page shows a provider it cannot open
//!   as present but not pressable (§1.2) and finds a route before calling it. Only grows.
//! - `GET /api/v1/host`: the bottom-left host box (§9): memory and the disk aibd keeps its
//!   data on, CPU count, sessions running and queued. Read the platform's own way through
//!   sysinfo (already aibd's, `platform::physical_memory`); a value that cannot be read is
//!   `null`, never 0. No path is named.
//! - `GET /api/v1/tree?root=&depth=`: the progress tree, read only (§5 step 1: "左欄唯讀接現成進度樹
//!   匯出"), from `<data>/tree.json` (the cabin-plan `data.json` shape: `{asof, nodes:[{id,
//!   parent, kind, title, status, …}]}`). Nothing here writes it; with no file the answer is
//!   `source: "none"` and no nodes. `need` (the person's own words) is given to the built-in
//!   page only, like a thread's body (S89-talk-2a): a user folder page gets its `len` and
//!   `sha256`.

use crate::api::AppState;
use crate::guard::{request_id, Caller};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// The tree file in the data folder.
pub const TREE_FILE: &str = "tree.json";
/// A tree file larger than this is not read (today's is about 1.2 MB).
pub const TREE_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// The deepest `depth` taken; deeper asks get this.
pub const DEPTH_MAX: usize = 64;

/// The data folder, set once by the server at start (like `static_files::set_user_dir`).
static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

/// `<data>/<name>`, once the server set the data folder.
pub fn data_file(name: &str) -> Option<PathBuf> {
    DATA_DIR.get().map(|d| d.join(name))
}

/// N-workspace-c4 C (519d0 11-18 20:07; Andy 20:0x「這應該是 rust 程式化的」): the tree file aibd
/// reads and imports, named by `AIBD_TREE_SOURCE` (aib-plan's own `cabin-plan/data.json`, so
/// nobody copies it into `<data>/tree.json` by hand any more); unset, `<data>/tree.json`.
pub const TREE_SOURCE_ENV: &str = "AIBD_TREE_SOURCE";

/// The tree file for the data folder `dir` (see [`TREE_SOURCE_ENV`]).
pub fn tree_source_in(dir: &Path) -> PathBuf {
    std::env::var_os(TREE_SOURCE_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join(TREE_FILE))
}

/// The tree file, once the server set the data folder (see [`TREE_SOURCE_ENV`]).
pub fn tree_path() -> Option<PathBuf> {
    DATA_DIR.get().map(|d| tree_source_in(d))
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

// ---------------------------------------------------------------- version

/// Whether a seat of this brand can open on this machine, and if not why: aibd drives it
/// (`not_built`), the session policy lists a program for it (`not_set_up`), and that program
/// is there (`not_installed`). Only the code: never the path the policy names.
pub fn brand_ready(
    brand: &str,
    policy: &crate::allowlist::SessionPolicy,
) -> Result<(), &'static str> {
    if !aib_seatopen::PIPE_PROVIDERS.contains(&brand) {
        return Err("not_built");
    }
    let p = policy
        .programs
        .iter()
        .find(|p| p.name == brand)
        .ok_or("not_set_up")?;
    if p.path.is_file() {
        Ok(())
    } else {
        Err("not_installed")
    }
}

/// The `GET /api/v1/version` answer. Brands: AIB 2.0's only (§22), each with whether it
/// opens here and in which modes; the 1.x names of this machine's old set-up are not listed.
/// 519d0 11-19 05:0x / 0eed7 VERIFY-brandhome M1: a brand whose program is there but has no
/// login under the HOME its seats get answers `not_logged_in` (the page has the words). Only
/// whether the login file is there is looked at, never what is in it; Claude on macOS keeps
/// the token in the keychain, so `~/.claude.json` naming an account counts (its key only).
pub fn logged_in(
    brand: &str,
    home: &std::path::Path,
    codex_home: Option<&std::path::Path>,
) -> bool {
    match brand {
        "claude" => {
            home.join(".claude").join(".credentials.json").is_file()
                || std::fs::read(home.join(".claude.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                    .is_some_and(|v| v.get("oauthAccount").is_some_and(Value::is_object))
        }
        "codex" => codex_home
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| home.join(".codex"))
            .join("auth.json")
            .is_file(),
        "grok" => home.join(".grok").join("auth.json").is_file(),
        "agy" => agy_logged_in(home, seat_login_home().as_deref(), agy_token_stored),
        "copilot" => {
            copilot_users(&home.join(".copilot").join("config.json"))
                && copilot_token_stored("copilot-cli")
        }
        _ => true,
    }
}

/// agy 1.5.19 (08de5 11-28; Andy 20:21 「打 agy 可以進」 but read 這台還沒登入): its login goes to
/// the system keychain first and to `~/.gemini/antigravity-cli/antigravity-oauth-token` only
/// when no keychain can be used (its own notes: SSH, Keychain Not Found, a write refused) — a
/// HOME with no login keychain, as every account after the first (5B: an account's folder is
/// its HOME). So: the file under `home` (not read), or, for the seat's own HOME (`seat`, where
/// the login keychain is) only, `keychain` (the item there). An item there says it signed in
/// once, not that the login still works.
pub fn agy_logged_in(
    home: &std::path::Path,
    seat: Option<&std::path::Path>,
    keychain: impl FnOnce() -> bool,
) -> bool {
    home.join(".gemini")
        .join("antigravity-cli")
        .join("antigravity-oauth-token")
        .is_file()
        || (seat == Some(home) && keychain())
}

/// agy's keychain item: service `gemini`, account `antigravity` (agy 1.5.19 on Andy's Mac,
/// 08de5 11-28 21:3x: n=58 read agy as not logged in, `jetski-standalone-oauth-token` was no
/// item's service, account or label, rc 44; asked by candidate names only, attributes only, no
/// `-g` / `-w` and no dump, 3e53b 21:26. The `gemini` + `antigravity` item was last written
/// 20:43 that evening, while Gemini CLI's own login is its `oauth_creds.json`, unchanged since
/// 11-20). Fixed here: never read from a file, the environment or a request.
pub const AGY_KEYCHAIN_SERVICE: &str = "gemini";
/// See [`AGY_KEYCHAIN_SERVICE`].
pub const AGY_KEYCHAIN_ACCOUNT: &str = "antigravity";
/// What agy's item is asked by: both names, one question. agy can split a long token over
/// several items (its executable names `healSplitKeyringToken`); only whether this main item is
/// there is asked: no part of any item is read, and no parts are put back together.
pub const AGY_KEYCHAIN_ITEM: &[(KeyBy, &str)] = &[
    (KeyBy::Service, AGY_KEYCHAIN_SERVICE),
    (KeyBy::Account, AGY_KEYCHAIN_ACCOUNT),
];

/// Is agy's item in the seat HOME's keychain? Its service and account are asked together, so
/// another `gemini` item (another tool's) is not taken for agy's; attributes only, the answer
/// dropped; a yes kept as copilot's ([`TOKEN_TTL`]). Elsewhere: no (Windows' Credential
/// Manager not measured).
pub fn agy_token_stored() -> bool {
    kept_yes(
        &TOKEN_SEEN,
        "agy",
        std::time::Instant::now(),
        TOKEN_TTL,
        || token_asked_by(AGY_KEYCHAIN_ITEM),
    )
}

/// copilot's `config.json` (comment lines first) names who signed in under `loggedInUsers`;
/// the file itself is written at first launch, before any login (copilot 1.0.115, measured
/// 08de5 11-25), so the file being there says nothing. Only that the list has an entry is
/// read; the token is not in it.
pub fn copilot_users(path: &std::path::Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| {
            s.lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .is_some_and(|v| {
            v.get("loggedInUsers")
                .and_then(Value::as_array)
                .is_some_and(|a| !a.is_empty())
        })
}

/// copilot keeps its token in the system credential store (macOS: the keychain item
/// `copilot-cli`, measured 1.0.115; EVIDENCE-brand-copilot §權杖在哪): is item `service`
/// there? Its attributes only are asked (no `-g` / `-w`: the secret is never read) and the
/// answer is dropped. Elsewhere: no (not tried there).
pub fn copilot_token_stored(service: &str) -> bool {
    kept_yes(
        &TOKEN_SEEN,
        service,
        std::time::Instant::now(),
        TOKEN_TTL,
        || token_asked_by(&[(KeyBy::Service, service)]),
    )
}

/// How long a stored copilot token is taken as there without asking the keychain again
/// (DECISION-guide-nonblocking §六: `/version` asked `security` on every read). Only a yes is
/// kept: a login just made is seen on the next read.
pub const TOKEN_TTL: std::time::Duration = std::time::Duration::from_secs(60);

type KeptYes = std::sync::Mutex<Option<HashMap<String, std::time::Instant>>>;
static TOKEN_SEEN: KeptYes = std::sync::Mutex::new(None);

/// `ask` for `key`, unless it said yes less than `ttl` before `now`; a no is never kept.
fn kept_yes(
    seen: &KeptYes,
    key: &str,
    now: std::time::Instant,
    ttl: std::time::Duration,
    ask: impl FnOnce() -> bool,
) -> bool {
    let fresh = seen
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(key).copied())
        .is_some_and(|at| now.saturating_duration_since(at) < ttl);
    if fresh {
        return true;
    }
    let yes = ask();
    let mut g = seen.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if yes {
        m.insert(key.to_owned(), now);
    } else {
        m.remove(key);
    }
    yes
}

/// Which of a keychain item's names [`token_ask_by`] asks by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyBy {
    /// `-s`: the item's service
    Service,
    /// `-a`: the item's account
    Account,
}

/// The keychain asked, every time: is a generic password with every one of `names` there?
fn token_asked_by(names: &[(KeyBy, &str)]) -> bool {
    #[cfg(target_os = "macos")]
    {
        let c = token_ask_by(names, seat_login_home().as_deref());
        let (code, _) =
            crate::gh_view::run_timed(c, &crate::timers::PROVIDER_LOGIN_STATUS_WAIT, None);
        code == Some(0)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = names;
        false
    }
}

/// [`token_ask_by`] the item's service (the tests' name for it).
#[cfg(test)]
fn token_ask(service: &str, home: Option<&std::path::Path>) -> std::process::Command {
    token_ask_by(&[(KeyBy::Service, service)], home)
}

/// `security`'s question for `key`, asked in the keychains of `home`, the HOME the seat's
/// copilot logs in with ([`seat_login_home`]). A preview aibd's own HOME is its folder's, where
/// `security` finds no login keychain (rc 44): copilot read as not logged in on Andy's Mac
/// though it was (ebab8 11-28 20:05 on n=56).
#[cfg(any(target_os = "macos", test))]
fn token_ask_by(names: &[(KeyBy, &str)], home: Option<&std::path::Path>) -> std::process::Command {
    let mut c = std::process::Command::new("/usr/bin/security");
    c.arg("find-generic-password");
    for &(by, key) in names {
        let flag = match by {
            KeyBy::Service => "-s",
            KeyBy::Account => "-a",
        };
        c.args([flag, key]);
    }
    if let Some(h) = home {
        c.env("HOME", h);
    }
    c
}

/// The HOME a seat's provider runs with: the real one handed over inside a preview
/// ([`crate::platform::session::SEAT_HOME_ENV`]), else this aibd's own.
pub fn seat_login_home() -> Option<std::path::PathBuf> {
    let handed = crate::preview::is_preview()
        .then(|| std::env::var(crate::platform::session::SEAT_HOME_ENV).ok())
        .flatten()
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_absolute());
    handed.or_else(|| crate::seats::home_dir(|k| std::env::var(k).ok()))
}

pub fn login_now(brand: &str) -> bool {
    let codex_home = std::env::var("CODEX_HOME")
        .ok()
        .map(std::path::PathBuf::from);
    let yes = seat_login_home().is_some_and(|h| logged_in(brand, &h, codex_home.as_deref()));
    // the guide reads claude's login: a change of it is journalled (guide.changed, §七 4)
    if brand == "claude" {
        crate::guide::noticed("login", if yes { "logged_in" } else { "logged_out" });
    }
    yes
}

pub fn version_body(dgrs_input: bool, policy: &crate::allowlist::SessionPolicy) -> Value {
    let mut v = version_body_with(dgrs_input, policy, &login_now);
    let note = login_home_note(
        crate::preview::is_preview(),
        std::env::var(crate::platform::session::SEAT_HOME_ENV)
            .ok()
            .as_deref(),
    );
    note_login_home(&mut v, &note);
    // FLOW 1.1 (做法 r2 M2): `capabilities.ai_dev_flow` only while the plugin is on (reads the
    // switches file: this runs off the async threads)
    crate::dev_flow::add_capability(&mut v, crate::dev_flow::plugin_on());
    // §6.14: the bot seats the page lists under their brand, and whether one opens now
    let dir = crate::bridge_cfg::dir();
    let ready = dir
        .as_deref()
        .map_or(Some("mailbox_not_set"), crate::duet_mailbox::not_ready);
    let woke = dir
        .as_deref()
        .map(crate::duet_mailbox::woke_now)
        .unwrap_or_default();
    v["capabilities"]["bots"] = crate::duet_mailbox::bots_row(ready, &woke);
    // batch 5: an API bot's row is open by its own settings and key, not the mailbox's
    crate::bot::api_pass::fill_rows(&mut v["capabilities"]["bots"], dir.as_deref());
    v
}

/// 519d0 N-pv-agree-drive (Andy at 47790): whose HOME a `not_logged_in` is about. Inside a
/// preview the seats get the handed real HOME (`handed`); otherwise this aibd's own HOME
/// (`own`), and an `AIBD_SEAT_HOME` it was started with is not used (`seat_home_ignored`), so
/// the page can say "this aibd's own HOME has no login" rather than "this machine".
pub fn login_home_note(preview: bool, seat_home: Option<&str>) -> Value {
    let given = seat_home.is_some_and(|h| std::path::Path::new(h).is_absolute());
    json!({
        "login_home": if preview && given { "handed" } else { "own" },
        "seat_home_ignored": !preview && seat_home.is_some(),
    })
}

/// Adds [`login_home_note`] to every provider row that says `not_logged_in`.
pub fn note_login_home(v: &mut Value, note: &Value) {
    let Some(rows) = v["capabilities"]["providers"].as_array_mut() else {
        return;
    };
    for r in rows.iter_mut().filter(|r| r["reason"] == "not_logged_in") {
        for k in ["login_home", "seat_home_ignored"] {
            r[k] = note[k].clone();
        }
        if login_seen_file_only(r["id"].as_str().unwrap_or(""), cfg!(target_os = "macos")) {
            r["login_check"] = json!("file_only");
        }
    }
}

/// A brand whose login this system looks for in its file only, not where the provider keeps
/// it here (3e53b REVIEW-agyacct N1: agy keeps its first account's login in the system's
/// credential store, read on macOS only — Windows' Credential Manager not measured): its
/// `not_logged_in` row says `login_check: "file_only"`, so the page says a login that works in
/// the terminal is one AIB does not see yet, and does not ask for another login.
pub fn login_seen_file_only(brand: &str, macos: bool) -> bool {
    brand == "agy" && !macos
}

/// `capabilities.net`: `{provider: {mode: state}}` for every brand and mode a seat may be opened
/// in ([`crate::egress::net_state`]).
pub fn net_caps(os: &str, proxy: bool) -> Value {
    let mut by = serde_json::Map::new();
    for p in aib_seatopen::AIB2_BRANDS {
        let modes: serde_json::Map<String, Value> = aib_seatopen::SEAT_MODES
            .iter()
            .map(|m| {
                (
                    m.to_string(),
                    json!(crate::egress::net_state(os, p, m, proxy)),
                )
            })
            .collect();
        by.insert(p.to_string(), Value::Object(modes));
    }
    Value::Object(by)
}

/// A14 (f163c REVIEW-a14code L2): whether a work seat's network is blocked in this build, the
/// one answer the page ([`mode_net`]) and a seat's open line ([`aib_seatopen::mode_note`]) both
/// take. Today: claude's sandbox keeps commands off the network, codex's profile has
/// `network.enabled=false`. When egress (3e53b, `capabilities.net`) is wired in, this is not
/// read as `net_state(…) == "enforced"`: enforced means "through the proxy, a card asks the
/// owner, a yes connects", not "no network". The answer then has three words (blocked /
/// through the proxy, asks the owner / a hint only), not a yes-no (f163c REVIEW-a14code
/// d5a42b9d N1).
pub fn work_net_blocked() -> bool {
    true
}

/// A14: `{mode: {code, words}}` for every seat mode, from [`aib_seatopen::net_now`].
pub fn mode_net() -> Value {
    let mut m = serde_json::Map::new();
    for mode in aib_seatopen::SEAT_MODES {
        let (code, words) = aib_seatopen::net_now(mode, work_net_blocked());
        m.insert((*mode).to_owned(), json!({"code": code, "words": words}));
    }
    Value::Object(m)
}

pub fn version_body_with(
    dgrs_input: bool,
    policy: &crate::allowlist::SessionPolicy,
    login: &dyn Fn(&str) -> bool,
) -> Value {
    let providers: Vec<Value> = aib_seatopen::AIB2_BRANDS
        .iter()
        .map(|p| {
            // S89-live-2: and in which modes (codex: safe only)
            let modes = aib_seatopen::pipe_modes(p);
            match brand_ready(p, policy).and_then(|()| {
                if login(p) {
                    Ok(())
                } else {
                    Err("not_logged_in")
                }
            }) {
                Ok(()) => json!({"id": p, "open": true, "modes": modes}),
                Err(why) => json!({"id": p, "open": false, "modes": modes, "reason": why}),
            }
        })
        .collect();
    // ebab8 11-28 10:27: whether a login may start from this aibd's page at all (a preview
    // logs in through the aibd that runs it), so the page greys the buttons out first
    let login_reason = crate::preview::is_preview().then_some("login_in_parent");
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        // a local candidate's label (pv19-r3; null on a published build) and when this aibd
        // file was written: the page's top-left hint shows them as a second, grey line
        // (Andy 12-08 18:3x). The page reads this route, not health: r1 / r2 only had the label
        // in health, so the page never saw it (5b560 18:3x)
        "local_label": crate::selfcheck::LOCAL_LABEL,
        "installed_at": crate::selfcheck::installed_at(),
        "api_version": crate::api::API_VERSION,
        "login_allowed": login_reason.is_none(),
        "login_reason": login_reason,
        "preview": crate::preview::is_preview(),
        "preview_name": crate::preview::preview_name(),
        "capabilities": {
            "providers": providers,
            "modes": aib_seatopen::SEAT_MODES,
            // A14 (f163c REVIEW-a14 r0 L1): each mode's network today, the same words a seat is
            // told at open (aib_seatopen::net_now): the page shows these, never its own
            "mode_net": mode_net(),
            // which modes a page may type into (seat_input / message_send)
            "input_modes": if dgrs_input { json!(["safe", "work", "host", "dgrs"]) } else { json!(["safe", "work", "host"]) },
            // B3 slice 3: Windows host seats enabled after W6 hardware verification
            "host_windows_verified": true,
            // ebab8 / 3e53b 22:07: on Windows the mode is shown greyed, "這版 Windows 還不能(要先量
            // W6)", never left out; "on" where it opens now
            "host_mode": host_mode_here(),
            "routes": crate::guard::ROUTES,
            // R2 (DESIGN-r2-output-bytes §3): a session's output read takes `max_bytes`; a page
            // that does not see this reads as before
            "output_max_bytes": true,
            // DESIGN-seat-plugin-skills r1 (9ad07 12-15): a claude seat this aibd starts is given
            // the skills turned on, as plugins; the page's Skill words say so only when this is here
            "seat_plugins": true,
            // b58db r42 (Token 曲線): GET /api/v1/seats/{id}/usage?by=hour; a page that does
            // not see this writes 「—」
            "seat_usage_hourly": true,
            // DESIGN-attach8-drafts-18992 (9ad07 12-18): how many attachments one text carries
            // now, its bounds and the byte limits that stay; the page holds a text to this before
            // it sends and opens the setting on 400 too_many_attachments
            "attach": crate::attach_limit::status_of(crate::attach_limit::max()),
            // r43: POST act seat_brand_set (18992 DESIGN-seat-brand-set r1)
            "seat_brand_set": true,
            // b58db r46: a /clear typed to a claude seat is aibd's own clear
            // ([`crate::seat_clear::typed`]); a page that does not see this types as before
            "typed_clear": true,
            // DESIGN-model-live r1: a claude seat's model is changed live where its session said its
            // models (seat_model_set answers {live, restart, at, from, to})
            "seat_model_live": true,
            // how each brand is given a persona, `{brand: word or null}`: a page says it before the
            // first open, when the persona already goes to that company
            "persona_told": crate::seat_pack::by_brand(),
            // DESIGN-ai-rooms 2.3: `/now` has `rooms` (room, kind, room_since, reviewer, err)
            // and takes `?history=`
            "now_rooms": true,
            // DESIGN-page-perf-backend: the read forms this aibd answers; a page uses one only
            // when it is named here, an older aibd's page reads the old way (b58db R1 / R2)
            "reads": READS,
            // 1a93b GAP §8: the act types a confirmed page may send (crate::seat_input::PAGE_ACTS)
            "acts": crate::seat_input::page_acts(),
            // b58db r41: what thread_react takes (the eight emoji, then "agree" for 認同); a
            // page without "agree" here greys its 認同 button
            "thread_react": crate::threads::react_kinds(),
            // 39ac5 r41: the page preferences this aibd keeps (`lang` from r41)
            "prefs": crate::page_prefs::NAMES,
            // 9ad07 r41 (Andy 「待決裡每則都要有按鈕」): a decide line may carry options, the
            // answers a page draws as buttons; absent on an older aibd
            "now_options": {"min": crate::seat_now::OPTIONS_MIN, "max": crate::seat_now::OPTIONS_MAX, "chars": crate::seat_now::MAX_OPTION},
            // DESIGN-sandboxnet 16.2: per provider and mode, enforced / hint / off; the page
            // picks its network words from this, not from the platform
            "net": net_caps(std::env::consts::OS, crate::egress::PROXY_READY),
            "net_enforced": crate::egress::net_state(std::env::consts::OS, "claude", "work", crate::egress::PROXY_READY) == "enforced",
        },
        // 519d0 11-21 06:45 point 1: what an open that names no model runs on, per brand
        "default_models": crate::default_model::now(),
        // N-workspace-c3: times are shown in this zone, not the machine's (043dd: display_tz)
        "display_tz": crate::display::display_tz(),
    })
}

/// The read forms `capabilities.reads` names: `thread_after` is `GET /api/v1/threads/{t_…}?after=`;
/// `events_latest_cursor`, `events_types` and `events_tail` are `GET /api/v1/events`'s
/// `latest_cursor`, `types=` and `tail=1` (b58db R1).
pub const READS: &[&str] = &[
    "thread_after",
    "events_latest_cursor",
    "events_types",
    "events_tail",
];

pub async fn version(State(st): State<AppState>) -> Response {
    // the login looks read files and may ask the keychain: off the runtime (§六)
    let dgrs = crate::seat_input::dgrs_input_on();
    let policy = st.policy();
    let mut body = match tokio::task::spawn_blocking(move || version_body(dgrs, &policy)).await {
        Ok(b) => b,
        Err(_) => version_body_with(dgrs, &st.policy(), &|_| false),
    };
    // N-web-worktree: the registered repos a dgrs seat may be opened with, names only
    let p = st.sessions.private_dir();
    body["repos"] = Value::Array(crate::repos::names(p.parent().unwrap_or(p)));
    // AI Dev Flow's file not read stops every seat's host and site acts, the plugin on or off:
    // the page says so (2.4 「流程檔打不開要讓人看到」 r3 §1)
    body["dev_flow_file"] = json!(crate::dev_flow_custom::file_state());
    // 043dd 9ea086eb81: the seat modes a repo may be given to
    body["repo_modes"] = json!(crate::repos::REPO_MODES);
    // 043dd (519d0 自測 r3 M3): sessions running at once, so the page says a new seat will
    // queue before it is opened
    body["max_sessions"] = json!(st.sessions.max_running());
    // A13 (DESIGN-a13-model-list-08de5-1123 r1): the models the page may offer, per brand
    let store = st.store.clone();
    let data = p.parent().unwrap_or(p).to_path_buf();
    let got = tokio::task::spawn_blocking(move || {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
            .saturating_sub(30 * 86_400);
        let since = crate::sessions::rfc3339_of_unix(i64::try_from(secs).unwrap_or(0));
        let used = crate::model_list::used_lately(&store.seat_metas().unwrap_or_default(), &since);
        let own: std::collections::BTreeMap<_, _> = ["codex", "agy"]
            .into_iter()
            .filter_map(|b| Some((b.to_owned(), crate::model_list::own_now(b)?)))
            .collect();
        // what seats here said they run (read only: a seat's own saying writes it)
        let mut seen = crate::model_seen::kept(&data);
        // a CLI's list is shown for the account a new seat takes now only (r46 afb95 H2)
        let hidden = seen.only_account(crate::account_relay::new_seat_account);
        // 9ad07 12-18: a list left out is never silent (journalled once a reason)
        crate::model_seen::journal_hidden(&hidden);
        (used, own, seen)
    })
    .await;
    let (used, own, seen) = got.unwrap_or_default();
    crate::model_list::add_to(&mut body, &crate::default_model::now(), &used, &own);
    crate::model_seen::add_to(&mut body, &seen);
    // r45 pv8 (9ad07 12-18): the model a seat is set to has a row with its version
    crate::model_seen::add_set_rows(&mut body, &seen, &used);
    // r41 (9ad07 12-16): model_id / version_label / alias / latest, and what 預設 runs as
    crate::model_catalog::add_to(&mut body, &seen);
    // agy is asked for its models off this request; the page hears when they changed
    let agy_open = body["capabilities"]["providers"]
        .as_array()
        .is_some_and(|ps| ps.iter().any(|p| p["id"] == "agy" && p["open"] == true));
    crate::agy_models::look_again(&st, agy_open);
    Json(body).into_response()
}

// ---------------------------------------------------------------- personas

/// `GET /api/v1/personas`: the cards a seat can be opened with, `{personas: [{uid,
/// display_name}]}` in the cards file's order (043dd: the add-a-seat picker had only the
/// uids of seats already open). The name only: never where the card text is, nor its hash.
/// Cards that cannot be read: 503 `persona_source_unavailable`, as when a seat is opened.
/// §7-4: each also says `usual_brain`, the uid of the second brain its seats are usually
/// opened with ([`crate::registry::usual_brains`]), or null. `builtin`: the one persona of a
/// machine with no cards file (08de5 11-26, [`crate::personas::builtin_card`]); the page shows
/// it in its own language and marks it built-in.
pub async fn personas(State(st): State<AppState>) -> Response {
    let (src, data, store, db) = (
        st.personas.clone(),
        crate::registry::data_of(&st),
        st.store.clone(),
        st.messages.clone(),
    );
    match tokio::task::spawn_blocking(move || {
        src.cards().map(|c| {
            (
                c,
                crate::registry::usual_of(&data, &store),
                crate::persona_edit::archived_uids(&db, "persona"),
                store.persona_last_open(),
            )
        })
    })
    .await
    {
        // f163c regarch L3: the archived ones unread ⇒ no list, never one showing them live
        Ok(Ok((_, _, None, _))) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code": "internal", "reason": "archived_unreadable",
            "message": "the archived personas cannot be read", "request_id": request_id()})),
        )
            .into_response(),
        // A1: an archived card is listed apart (the page's 已封存 with ↺), not in the picker
        Ok(Ok((cards, usual, Some(gone), last))) => {
            let mut body = personas_body(
                cards
                    .iter()
                    .filter(|c| !gone.contains(&c.uid))
                    .map(|c| (c.uid.as_str(), c.name.as_str())),
                &usual,
            );
            // 9ad07 DESIGN-r40-pick-recent (Andy 12-16 「最近開過」): unread, the key is left out and
            // the page falls back to its own time; the list itself still goes
            match last {
                Ok(last) => with_last_open(&mut body, &last),
                Err(e) => tracing::warn!(error = %e, "last opens unread"),
            }
            body["archived"] = json!(cards
                .iter()
                .filter(|a| gone.contains(&a.uid))
                .map(|a| json!({"uid": a.uid, "display_name": a.name}))
                .collect::<Vec<_>>());
            Json(body).into_response()
        }
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "persona cards unreadable");
            crate::sessions::ApiError::new(
                aib_core::ErrorCode::PersonaSourceUnavailable,
                "the persona cards cannot be read",
            )
            .into_response()
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code": "internal",
            "message": "persona cards not read", "request_id": request_id()})),
        )
            .into_response(),
    }
}

/// Each persona of `body` gets `last_open_at`: when one of its seats last began work
/// (`Store::persona_last_open`, RFC 3339), `null` when none ever did.
pub fn with_last_open(body: &mut Value, last: &std::collections::BTreeMap<String, String>) {
    let Some(list) = body.get_mut("personas").and_then(Value::as_array_mut) else {
        return;
    };
    for p in list {
        let at = p
            .get("uid")
            .and_then(Value::as_str)
            .and_then(|u| last.get(u))
            .cloned();
        p["last_open_at"] = json!(at);
    }
}

/// `GET /api/v1/personas`'s body from `(uid, name)` in the cards' order.
pub fn personas_body<'a>(
    cards: impl Iterator<Item = (&'a str, &'a str)>,
    usual: &std::collections::BTreeMap<String, crate::registry::Usual>,
) -> Value {
    json!({
        "personas": cards
            .map(|(uid, name)| json!({"uid": uid, "display_name": name,
                "builtin": uid == crate::personas::BUILTIN_UID && name == crate::personas::BUILTIN_NAME,
                "usual_brain": usual.get(uid).map(|u| u.brain.as_str())}))
            .collect::<Vec<_>>(),
    })
}

// ---------------------------------------------------------------- host

/// Bytes of memory: total and available now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
}

/// Bytes of the disk the data folder is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Disk {
    pub total: u64,
    pub available: u64,
}

/// Memory now; `None` when it cannot be read (a total of 0 is not a reading).
pub fn memory() -> Option<Memory> {
    let mut s = sysinfo::System::new().ok()?;
    s.refresh_memory();
    let total = s.total_memory();
    (total > 0).then(|| Memory {
        total,
        available: s.available_memory().min(total),
    })
}

/// The disk `p` is on (`None` when it cannot be read).
pub fn disk_of(p: &Path) -> Option<Disk> {
    let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    disk_at(&p).filter(|d| d.total > 0)
}

/// The bytes free on the disk `p` is on (any file the page sends keeps 10 GiB free).
pub(crate) fn free_bytes(p: &Path) -> Option<u64> {
    disk_at(p).map(|d| d.available)
}

/// Unix: ask the filesystem `p` is on, and only it (statvfs). Listing every mount (sysinfo
/// `Disks`) waited on a sleeping network mount for 30 s and more, so `GET /api/v1/host` never
/// answered (lin's OrbStack NFS mount; tests/workspace.rs:86 red 3 runs in 5 at 865edcb6).
#[cfg(unix)]
#[allow(clippy::unnecessary_cast)] // statvfs field types differ by platform (u32 on macOS)
fn disk_at(p: &Path) -> Option<Disk> {
    let s = nix::sys::statvfs::statvfs(p).ok()?;
    let unit = s.fragment_size() as u64;
    let total = (s.blocks() as u64).saturating_mul(unit);
    let available = (s.blocks_available() as u64).saturating_mul(unit);
    Some(Disk {
        total,
        available: available.min(total),
    })
}

/// Windows: the mounted disk whose mount point is the longest prefix of `p` (aib-slice
/// `gc::free_bytes`, 5d33a slice 2 N1).
#[cfg(windows)]
fn disk_at(p: &Path) -> Option<Disk> {
    // Windows canonical paths start `\\?\`, which no mount point (`C:\`) is a prefix of
    let p = match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) => PathBuf::from(s),
        None => p.to_path_buf(),
    };
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|d| p.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| Disk {
            total: d.total_space(),
            available: d.available_space().min(d.total_space()),
        })
}

/// One of the busiest processes: its name, pid and share of the whole machine (%, 0–100).
#[derive(Debug, Clone, PartialEq)]
pub struct Busy {
    pub name: String,
    pub pid: u32,
    pub pct: f64,
}

/// The machine's CPU use now (9ad07 12-15: the r40 bar's CPU cell): `used_pct` of all cores and
/// the [`CPU_TOP`] busiest processes.
#[derive(Debug, Clone, PartialEq)]
pub struct CpuNow {
    pub used_pct: f64,
    pub top: Vec<Busy>,
}

/// How many of the busiest processes `GET /api/v1/host` lists.
pub const CPU_TOP: usize = 5;
/// A read this soon after the last gives the last one again (the page asks every few seconds;
/// listing every process each time is not needed).
const CPU_KEEP: std::time::Duration = std::time::Duration::from_secs(2);
/// A use averaged over more than this since the last read is not "now": none is said and the
/// read starts again from here.
const CPU_STALE: std::time::Duration = std::time::Duration::from_secs(60);

/// Does a read `gap` after the last one give a use? Not before sysinfo's minimum (the counts
/// have not moved), not after [`CPU_STALE`].
pub fn cpu_gap_ok(gap: std::time::Duration) -> bool {
    gap >= sysinfo::MINIMUM_CPU_UPDATE_INTERVAL && gap <= CPU_STALE
}

/// A percentage as said: 0–100, one decimal; not a number: 0.
pub fn pct_said(x: f64) -> f64 {
    if x.is_finite() {
        (x.clamp(0.0, 100.0) * 10.0).round() / 10.0
    } else {
        0.0
    }
}

/// The busiest `n` of `(name, pid, % of one core)` as shares of `cores` cores, highest first
/// (the lower pid first on a tie); a process using nothing is not listed.
pub fn busiest(procs: Vec<(String, u32, f32)>, cores: usize, n: usize) -> Vec<Busy> {
    let cores = f64::from(u32::try_from(cores.max(1)).unwrap_or(u32::MAX));
    let mut all: Vec<Busy> = procs
        .into_iter()
        .map(|(name, pid, one_core)| Busy {
            name,
            pid,
            pct: pct_said(f64::from(one_core) / cores),
        })
        .filter(|b| b.pct > 0.0)
        .collect();
    all.sort_by(|a, b| b.pct.total_cmp(&a.pct).then(a.pid.cmp(&b.pid)));
    all.truncate(n);
    all
}

/// What the CPU reads keep between two `GET /api/v1/host`: sysinfo's counts are differences, so
/// a read gives the use since the read before it, and nothing waits inside a request.
#[derive(Default)]
pub struct CpuReads {
    sys: Option<sysinfo::System>,
    at: Option<std::time::Instant>,
    last: Option<(std::time::Instant, CpuNow)>,
}

/// The use since the last read (`now` is when this one is): the last answer again within
/// [`CPU_KEEP`]; none on the first read or after [`CPU_STALE`] ([`cpu_gap_ok`]).
pub fn cpu_read(r: &mut CpuReads, now: std::time::Instant) -> Option<CpuNow> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate};
    if let Some((t, v)) = &r.last {
        if now.saturating_duration_since(*t) < CPU_KEEP {
            return Some(v.clone());
        }
    }
    if r.sys.is_none() {
        r.sys = sysinfo::System::new().ok();
    }
    let sys = r.sys.as_mut()?;
    sys.refresh_cpu_usage();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_cpu(),
    );
    let prev = r.at.replace(now);
    let Some(gap) = prev.map(|p| now.saturating_duration_since(p)) else {
        r.last = None;
        return None;
    };
    if !cpu_gap_ok(gap) {
        r.last = None;
        return None;
    }
    let procs = sys
        .processes()
        .iter()
        .map(|(pid, p)| {
            (
                p.name().to_string_lossy().into_owned(),
                pid.as_u32(),
                p.cpu_usage(),
            )
        })
        .collect();
    let v = CpuNow {
        used_pct: pct_said(f64::from(sys.global_cpu_usage())),
        top: busiest(procs, sys.cpus().len(), CPU_TOP),
    };
    r.last = Some((now, v.clone()));
    Some(v)
}

/// This aibd's own reads ([`cpu_read`] at this moment).
fn cpu_now() -> Option<CpuNow> {
    static R: std::sync::OnceLock<std::sync::Mutex<CpuReads>> = std::sync::OnceLock::new();
    let mut r = R
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cpu_read(&mut r, std::time::Instant::now())
}

/// `cpu` of `GET /api/v1/host`: `{used_pct, top: [{name, pid, pct}]}`; `null` while not read yet
/// (aibd's first ask, or the last one long ago: the page asks again).
pub fn cpu_json(c: Option<&CpuNow>) -> Value {
    c.map_or(Value::Null, |c| {
        json!({
            "used_pct": c.used_pct,
            "top": c.top.iter().map(|b| json!({"name": b.name, "pid": b.pid, "pct": b.pct})).collect::<Vec<_>>(),
        })
    })
}

/// The `GET /api/v1/host` answer.
pub fn host_body(
    mem: Option<Memory>,
    disk: Option<Disk>,
    cpus: Option<usize>,
    running: usize,
    queued: usize,
) -> Value {
    json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cpus": cpus,
        "memory": mem.map(|m| json!({"total_bytes": m.total, "available_bytes": m.available})),
        "disk": disk.map(|d| json!({"total_bytes": d.total, "available_bytes": d.available})),
        "sessions": {"running": running, "queued": queued},
    })
}

pub async fn host(State(st): State<AppState>) -> Response {
    let (running, queued) = st
        .sessions
        .list()
        .iter()
        .fold((0, 0), |(r, q), s| match s.state {
            "running" => (r + 1, q),
            "pending" => (r, q + 1),
            _ => (r, q),
        });
    let dir = DATA_DIR.get().cloned();
    let read = tokio::task::spawn_blocking(move || {
        (
            memory(),
            dir.as_deref().and_then(disk_of),
            std::thread::available_parallelism().ok().map(usize::from),
            cpu_now(),
        )
    })
    .await;
    let (mem, disk, cpus, cpu) = read.unwrap_or((None, None, None, None));
    let mut body = host_body(mem, disk, cpus, running, queued);
    // 9ad07 12-15: the r40 bar's CPU cell
    body["cpu"] = cpu_json(cpu.as_ref());
    Json(body).into_response()
}

// ---------------------------------------------------------------- tree

#[derive(Debug, Default, Deserialize)]
pub struct TreeQuery {
    root: Option<String>,
    depth: Option<usize>,
}

/// Why a tree file was not read.
#[derive(Debug, PartialEq, Eq)]
pub enum TreeError {
    TooLarge,
    Unreadable,
    Shape,
}

fn sha(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Read and check the file: an object whose `nodes` is an array; `Ok(None)` when absent.
pub fn read_tree(path: &Path) -> Result<Option<Value>, TreeError> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(TreeError::Unreadable),
    };
    if meta.len() > TREE_MAX_BYTES {
        return Err(TreeError::TooLarge);
    }
    let raw = std::fs::read(path).map_err(|_| TreeError::Unreadable)?;
    let v: Value = serde_json::from_slice(&raw).map_err(|_| TreeError::Shape)?;
    if !v.get("nodes").is_some_and(Value::is_array) {
        return Err(TreeError::Shape);
    }
    Ok(Some(v))
}

fn str_of<'a>(n: &'a Value, k: &str) -> Option<&'a str> {
    n.get(k).and_then(Value::as_str)
}

/// One node as the page reads it (SPEC §1.1 names; `station` is the tree's `status`).
fn node_view(n: &Value, order: usize, with_need: bool) -> Value {
    let mut o = Map::new();
    // rev: the table's write count (null for a file node); node_set names it as if_rev
    for k in [
        "id", "parent", "kind", "title", "head", "owner", "reviewer", "rev",
    ] {
        o.insert(k.into(), n.get(k).cloned().unwrap_or(Value::Null));
    }
    o.insert(
        "station".into(),
        n.get("status").cloned().unwrap_or(Value::Null),
    );
    o.insert(
        "with".into(),
        n.get("with")
            .filter(|w| w.is_array())
            .cloned()
            .unwrap_or_else(|| json!([])),
    );
    // SPEC-workspace-multiseat §23-1: 「要靠誰」, the ids aib-plan set --needs wrote (only text)
    let needs: Vec<&str> = n
        .get("needs")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    o.insert("needs".into(), json!(needs));
    o.insert("order".into(), json!(order));
    // N-workspace-c3: the display station and its tag come from aibd (one copy of the rules)
    crate::display::add_to(&mut o, n);
    let need = str_of(n, "need").map(|s| {
        if with_need {
            json!(s)
        } else {
            json!({"len": s.chars().count(), "sha256": sha(s)})
        }
    });
    o.insert("need".into(), need.unwrap_or(Value::Null));
    Value::Object(o)
}

/// The nodes under `root` (all roots when `None`) down to `depth` levels below it, in file
/// order; a node whose id is not a string is skipped; a parent loop is walked once.
/// `None` when `root` names no node.
pub fn select(
    tree: &Value,
    root: Option<&str>,
    depth: Option<usize>,
    with_need: bool,
) -> Option<Vec<Value>> {
    let empty = Vec::new();
    let nodes = tree["nodes"].as_array().unwrap_or(&empty);
    let mut ids: HashMap<&str, usize> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        if let Some(id) = str_of(n, "id") {
            ids.entry(id).or_insert(i);
        }
    }
    let mut kids: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut tops = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        let Some(id) = str_of(n, "id") else { continue };
        if ids.get(id) != Some(&i) {
            continue; // a repeated id: the first one stands
        }
        match str_of(n, "parent").filter(|p| ids.contains_key(p) && *p != id) {
            Some(p) => kids.entry(p).or_default().push(i),
            None => tops.push(i),
        }
    }
    let start = match root {
        Some(r) => vec![*ids.get(r)?],
        None => tops,
    };
    let limit = depth.unwrap_or(DEPTH_MAX).min(DEPTH_MAX);
    let mut seen = HashSet::new();
    let mut q: VecDeque<(usize, usize)> = start.into_iter().map(|i| (i, 0)).collect();
    let mut keep = Vec::new();
    while let Some((i, d)) = q.pop_front() {
        if !seen.insert(i) {
            continue;
        }
        keep.push(i);
        if d < limit {
            if let Some(ks) = str_of(&nodes[i], "id").and_then(|id| kids.get(id)) {
                q.extend(ks.iter().map(|k| (*k, d + 1)));
            }
        }
    }
    keep.sort_unstable();
    Some(
        keep.into_iter()
            .map(|i| node_view(&nodes[i], i, with_need))
            .collect(),
    )
}

/// Whether `need` is given as words: the built-in page and the start-up token; a user folder
/// page (or any page while a user page serves `/`) gets its length and hash.
pub(crate) async fn gives_words(c: &Caller) -> bool {
    match c {
        Caller::Page(p) if p.user_page => false,
        Caller::Page(_) => {
            tokio::task::spawn_blocking(|| crate::static_files::web_source() != "user")
                .await
                .unwrap_or(false)
        }
        _ => true,
    }
}

/// `GET /api/v1/tree?root=&depth=` (a seat token never reaches it: the guard).
pub async fn tree(
    State(st): State<AppState>,
    Extension(c): Extension<Caller>,
    Query(q): Query<TreeQuery>,
) -> Response {
    let with_need = gives_words(&c).await;
    let Some(dir) = DATA_DIR.get().cloned() else {
        return Json(json!({"source": "none", "asof": null, "nodes": []})).into_response();
    };
    let read = tokio::task::spawn_blocking(move || {
        // L2: a write aibd did not make lets go of the tree before it is read
        // 預覽試跑 (ebab8 23:20 (a)): the tree is read as it is; the outside-write check (it lets
        // go of the tree and journals) waits for the switch off
        let tree_while_dry = crate::dryrun::on();
        if let Some(p) = tree_path().filter(|_| !tree_while_dry) {
            crate::plan_route::check_outside(&p, Some(&*st.store));
        }
        // once the nodes are in aibd (AIBD_TREE_IN_DB at a start), the table is the tree
        let (source, t) = match tree_in_db() {
            Some(t) => ("aibd", Some(t)),
            None => ("file", read_tree(&tree_source_in(&dir))?),
        };
        Ok::<_, TreeError>(t.map(|t| {
            let mut picked = select(&t, q.root.as_deref(), q.depth, with_need);
            // 9ad07 12-16: the projects page; a store that cannot be read leaves the keys out
            // (the page reads that as an older aibd), never the tree
            if let (Some(v), Ok((seats, assigned))) =
                (picked.as_mut(), crate::project_seen::read(&st.store))
            {
                let seen = crate::project_seen::seen(&t, &seats, &assigned);
                crate::project_seen::add_to(v, &t, &seen);
            }
            (
                source,
                t.get("asof").cloned().unwrap_or(Value::Null),
                picked,
            )
        }))
    })
    .await;
    match read {
        Ok(Ok(None)) => Json(json!({"source": "none", "asof": null, "nodes": []})).into_response(),
        Ok(Ok(Some((source, asof, Some(nodes))))) => {
            Json(json!({"source": source, "asof": asof, "nodes": nodes})).into_response()
        }
        Ok(Ok(Some((_, _, None)))) => {
            refuse(StatusCode::NOT_FOUND, "node_not_found", "no such node")
        }
        Ok(Err(TreeError::TooLarge)) => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "tree_too_large",
            "the tree file is larger than aibd reads",
        ),
        Ok(Err(_)) | Err(_) => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "tree_unreadable",
            "the tree file could not be read; it was left as it is",
        ),
    }
}

// ---------------------------------------------------------------- tree into aibd

/// The node fields that have their own column; every other field goes to `extra`.
const NODE_COLUMNS: &[&str] = &["id", "parent", "kind", "title", "status", "head", "need"];

/// The node rows of a tree file (MODEL-workspace-tree r1): file order; a node whose id is not
/// a string is skipped; a repeated id keeps the first and is returned in the second list (a9136
/// 10:54 b: an event names them); a parent that is the node itself or not in the file makes
/// a root; the fields with no column are kept in `extra`.
pub fn import_rows(tree: &Value, now: &str) -> (Vec<aib_store::NodeRow>, Vec<String>) {
    let empty = Vec::new();
    let nodes = tree["nodes"].as_array().unwrap_or(&empty);
    let mut seen: HashSet<&str> = HashSet::new();
    let mut dropped = Vec::new();
    let ids: HashSet<&str> = nodes.iter().filter_map(|n| str_of(n, "id")).collect();
    let mut rows = Vec::new();
    for n in nodes {
        let Some(id) = str_of(n, "id") else { continue };
        if !seen.insert(id) {
            dropped.push(id.to_owned());
            continue;
        }
        let text = |k: &str| str_of(n, k).map(str::to_owned);
        let parent = str_of(n, "parent").filter(|p| *p != id && ids.contains(p));
        let extra: Map<String, Value> = n
            .as_object()
            .map(|o| {
                o.iter()
                    .filter(|(k, _)| !NODE_COLUMNS.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();
        rows.push(aib_store::NodeRow {
            node_id: id.to_owned(),
            parent_id: parent.map(str::to_owned),
            kind: text("kind").unwrap_or_default(),
            title: text("title").unwrap_or_default(),
            station: text("status"),
            head: text("head"),
            need: text("need"),
            ord: i64::try_from(rows.len()).unwrap_or(i64::MAX),
            rev: 1,
            updated: now.to_owned(),
            extra: Value::Object(extra).to_string(),
        });
    }
    (rows, dropped)
}

/// The rows back in the tree file's shape, so [`select`] reads both alike.
pub fn tree_of_rows(rows: &[aib_store::NodeRow]) -> Value {
    let nodes: Vec<Value> = rows
        .iter()
        .map(|r| {
            let mut o = match serde_json::from_str::<Value>(&r.extra) {
                Ok(Value::Object(m)) => m,
                _ => Map::new(),
            };
            o.insert("id".into(), json!(r.node_id));
            o.insert("parent".into(), json!(r.parent_id));
            o.insert("kind".into(), json!(r.kind));
            o.insert("title".into(), json!(r.title));
            o.insert("status".into(), json!(r.station));
            o.insert("head".into(), json!(r.head));
            o.insert("need".into(), json!(r.need));
            o.insert("rev".into(), json!(r.rev));
            Value::Object(o)
        })
        .collect();
    json!({ "nodes": nodes })
}

/// Set at start when the node table and the tree file disagree (C): the file stays the tree.
static TREE_HELD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// The fields compared between the table and the file (the columns; `extra` and `rev` are
/// aibd's own bookkeeping or free text the old page shows as it is).
/// The compared columns of one row.
type RowKey<'a> = (
    Option<&'a str>,
    &'a str,
    &'a str,
    Option<&'a str>,
    Option<&'a str>,
    Option<&'a str>,
);

fn row_key(r: &aib_store::NodeRow) -> RowKey<'_> {
    (
        r.parent_id.as_deref(),
        r.kind.as_str(),
        r.title.as_str(),
        r.station.as_deref(),
        r.head.as_deref(),
        r.need.as_deref(),
    )
}

/// The table against the file, id by id: `{ok, nodes_db, nodes_file, differ, only_db,
/// only_file}` (each list at most 50 ids, the counts whole). `ok` only when all agree.
pub fn reconcile(rows: &[aib_store::NodeRow], tree: &Value) -> Value {
    let (file_rows, _) = import_rows(tree, "");
    let db: HashMap<&str, &aib_store::NodeRow> =
        rows.iter().map(|r| (r.node_id.as_str(), r)).collect();
    let file: HashMap<&str, &aib_store::NodeRow> =
        file_rows.iter().map(|r| (r.node_id.as_str(), r)).collect();
    let mut differ: Vec<&str> = Vec::new();
    let mut only_file: Vec<&str> = Vec::new();
    for r in &file_rows {
        match db.get(r.node_id.as_str()) {
            Some(d) if row_key(d) == row_key(r) => {}
            Some(_) => differ.push(&r.node_id),
            None => only_file.push(&r.node_id),
        }
    }
    let only_db: Vec<&str> = rows
        .iter()
        .filter(|r| !file.contains_key(r.node_id.as_str()))
        .map(|r| r.node_id.as_str())
        .collect();
    let ok = differ.is_empty() && only_file.is_empty() && only_db.is_empty();
    let cut = |v: &[&str]| v.iter().take(50).map(|s| json!(s)).collect::<Vec<_>>();
    json!({
        "ok": ok,
        "nodes_db": rows.len(),
        "nodes_file": file_rows.len(),
        "differ": differ.len(), "differ_ids": cut(&differ),
        "only_db": only_db.len(), "only_db_ids": cut(&only_db),
        "only_file": only_file.len(), "only_file_ids": cut(&only_file),
    })
}

/// `AIBD_TREE_IN_DB=1`: the tree lives in aibd (off by default until 519d0 sets the day).
fn tree_in_db_on() -> bool {
    std::env::var("AIBD_TREE_IN_DB").as_deref() == Ok("1")
}

/// The tree as aibd knows it now, with where it came from (blocking).
fn current_tree_from() -> Result<Option<(&'static str, Value)>, TreeError> {
    if let Some(t) = tree_in_db() {
        return Ok(Some(("aibd", t)));
    }
    let Some(p) = tree_path() else {
        return Ok(None);
    };
    Ok(read_tree(&p)?.map(|t| ("file", t)))
}

/// Records the card keeps: the tree's `evidence`, one per ` | ` piece, newest first.
pub const RECORDS_MAX: usize = 200;
/// Children the card lists, in tree order.
pub const CHILDREN_MAX: usize = 200;

/// A record's leading time as the tree writes it: `MM-DD` and an optional ` HH:MM` (the
/// minutes may end in `x`, as in `12:2x`); the rest is the text.
fn record_time(e: &str) -> (&str, &str) {
    let b = e.as_bytes();
    let digits = |i: usize, most: usize| {
        let mut j = i;
        while j < b.len() && j - i < most && b[j].is_ascii_digit() {
            j += 1;
        }
        j
    };
    let m = digits(0, 2);
    if m == 0 || m >= b.len() || b[m] != b'-' {
        return ("", e);
    }
    let d = digits(m + 1, 2);
    if d == m + 1 || (d < b.len() && (b[d].is_ascii_digit() || b[d] == b'-')) {
        return ("", e);
    }
    let mut end = d;
    let mut k = d;
    while k < b.len() && b[k] == b' ' {
        k += 1;
    }
    let h = digits(k, 2);
    if k > d && h > k && h < b.len() && b[h] == b':' {
        let mut j = h + 1;
        while j < b.len() && j - h - 1 < 3 && (b[j].is_ascii_digit() || b[j] == b'x') {
            j += 1;
        }
        if j > h + 2 {
            end = j;
        }
    }
    (&e[..end], e[end..].trim_start())
}

/// The seat a record names first (`@` and five hex digits), or "".
fn record_by(text: &str) -> String {
    let b = text.as_bytes();
    for (i, _) in text.match_indices('@') {
        let w = &b[i + 1..];
        let hex = w.iter().take_while(|c| c.is_ascii_hexdigit()).count();
        if hex == 5 {
            return text[i + 1..i + 6].to_string();
        }
    }
    String::new()
}

/// Words to the built-in page; length and hash to a user folder page (the `need` rule).
pub(crate) fn words_or_hash(s: &str, words: bool) -> Value {
    if words {
        json!(s)
    } else {
        json!({"len": s.chars().count(), "sha256": sha(s)})
    }
}

/// The card window's fields (SPEC §15) for node `id` in `tree`: why, updated, eta, who
/// approved and on what, what it waits for, the two platforms, its records (newest first;
/// `kind` is left to the page, which sorts them as the board does) and the items right
/// under it. The free-text fields (why, record text) follow the `need` rule.
pub fn card(tree: &Value, id: &str, words: bool) -> Option<Map<String, Value>> {
    let empty = Vec::new();
    let nodes = tree["nodes"].as_array().unwrap_or(&empty);
    let n = nodes.iter().find(|n| str_of(n, "id") == Some(id))?;
    let mut o = Map::new();
    o.insert(
        "why".into(),
        str_of(n, "why").map_or(Value::Null, |w| words_or_hash(w, words)),
    );
    for (to, from) in [("updated", "updated"), ("eta", "eta"), ("start", "start")] {
        o.insert(to.into(), str_of(n, from).map_or(Value::Null, |v| json!(v)));
    }
    let ap = n.get("approved").filter(|a| a.is_object());
    let ap_str = |k: &str| {
        ap.and_then(|a| str_of(a, k))
            .map_or(Value::Null, |v| json!(v))
    };
    o.insert("approved_by".into(), ap_str("by"));
    o.insert("approved_at".into(), ap_str("at"));
    o.insert("approval_ref".into(), ap_str("pointer"));
    let wait: Vec<Value> = match n.get("after") {
        Some(Value::Array(a)) => a.iter().filter(|v| v.is_string()).cloned().collect(),
        Some(Value::String(s)) if !s.is_empty() => vec![json!(s)],
        _ => Vec::new(),
    };
    o.insert("wait".into(), json!(wait));
    let pf = n.get("platform").filter(|p| p.is_object());
    o.insert(
        "platforms".into(),
        pf.map_or(Value::Null, |p| {
            json!({"mac": p.get("mac").and_then(Value::as_str),
                   "win": p.get("win").and_then(Value::as_str)})
        }),
    );
    let ev = str_of(n, "evidence").unwrap_or("");
    let mut records: Vec<(usize, Value)> = ev
        .split(" | ")
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .enumerate()
        .map(|(i, e)| {
            let (at, text) = record_time(e);
            let by = record_by(text);
            (i, {
                let kinds = crate::record_kind::rules().kinds(e);
                json!({"at": at, "by": by, "kind": kinds.first().copied().unwrap_or("dev"),
                           "kinds": kinds, "text": words_or_hash(text, words)})
            })
        })
        .collect();
    records.reverse();
    let total = records.len();
    let records: Vec<Value> = records
        .into_iter()
        .take(RECORDS_MAX)
        .map(|(_, r)| r)
        .collect();
    o.insert("records".into(), json!(records));
    o.insert("records_total".into(), json!(total));
    let kids: Vec<&Value> = nodes
        .iter()
        .filter(|k| str_of(k, "parent") == Some(id) && str_of(k, "id") != Some(id))
        .collect();
    let children: Vec<Value> = kids
        .iter()
        .take(CHILDREN_MAX)
        .map(|k| {
            let mut c = Map::new();
            c.insert("id".into(), json!(str_of(k, "id")));
            c.insert("title".into(), json!(str_of(k, "title")));
            c.insert("owner".into(), json!(str_of(k, "owner")));
            let station = k.get("status").cloned().unwrap_or(Value::Null);
            c.insert("station".into(), station);
            crate::display::add_to(&mut c, k);
            Value::Object(c)
        })
        .collect();
    o.insert("children".into(), json!(children));
    o.insert("children_total".into(), json!(kids.len()));
    Some(o)
}

/// `GET /api/v1/nodes/{id}` (SPEC §3, §15): one item, as the tree gives it (need only to the
/// built-in page), with the `rev` a `node_set` names and the card window's fields ([`card`]).
pub async fn node(Extension(c): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Response {
    let words = gives_words(&c).await;
    let got = tokio::task::spawn_blocking(move || {
        Ok::<_, TreeError>(current_tree_from()?.map(|(source, t)| {
            let one = select(&t, Some(&id), Some(0), words)
                .and_then(|v| v.into_iter().next())
                .map(|mut n| {
                    if let (Value::Object(m), Some(more)) = (&mut n, card(&t, &id, words)) {
                        m.extend(more);
                        // the ideas that went through on their own (519d0 11-19 09:20 §3)
                        let ideas = crate::consent_cards::node_ideas_now(&id, words);
                        if !ideas.is_empty() {
                            let n_ideas = ideas.len();
                            if let Some(Value::Array(r)) = m.get_mut("records") {
                                let mut all = ideas;
                                all.append(r);
                                *r = all;
                            }
                            if let Some(t) = m.get("records_total").and_then(Value::as_u64) {
                                m.insert("records_total".into(), json!(t + n_ideas as u64));
                            }
                        }
                    }
                    n
                });
            (source, one)
        }))
    })
    .await;
    match got {
        Ok(Ok(Some((source, Some(n))))) => {
            Json(json!({"source": source, "node": n})).into_response()
        }
        Ok(Ok(_)) => refuse(StatusCode::NOT_FOUND, "node_not_found", "no such node"),
        Ok(Err(TreeError::TooLarge)) => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "tree_too_large",
            "the tree file is larger than aibd reads",
        ),
        Ok(Err(_)) | Err(_) => refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "tree_unreadable",
            "the tree file could not be read; it was left as it is",
        ),
    }
}

/// The tree is aibd's: the flag is on and the node table has rows (blocking).
pub fn tree_is_in_aibd() -> bool {
    tree_in_db().is_some()
}

/// The tree in aibd's node table, once it has rows and only while `AIBD_TREE_IN_DB=1`: with
/// the flag off aibd reads the tree file again, so turning it off is the way back.
fn tree_in_db() -> Option<Value> {
    tree_in_db_on().then_some(())?;
    // the start's check found the table and the file apart: the file stays the tree
    if TREE_HELD.get() == Some(&true) || crate::plan_route::held() {
        return None;
    }
    crate::assign::db()
        .and_then(|db| db.nodes().ok())
        .filter(|rows| !rows.is_empty())
        .map(|rows| tree_of_rows(&rows))
}

/// The tree as aibd knows it now: the node table once filled, else the tree file (`None`
/// when neither is there or the file does not read). Blocking: call off the async threads.
pub fn current_tree() -> Option<Value> {
    tree_in_db()
        .or_else(|| tree_path().and_then(|p| read_tree_kept(&p, std::time::SystemTime::now())))
}

/// A tree file read kept for the next ones (9ad07 q_00d1ec79, CPU design 3: the slots list read
/// and parsed it four times a request): its size and mtime then (`None`: not to be used
/// again), the tree, and how many times the file was read.
type KeptTree = (u64, Option<std::time::SystemTime>, Value, u64);

fn kept_trees() -> &'static std::sync::Mutex<HashMap<PathBuf, KeptTree>> {
    static K: std::sync::OnceLock<std::sync::Mutex<HashMap<PathBuf, KeptTree>>> =
        std::sync::OnceLock::new();
    K.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

/// A file read is not kept while the file is younger than this (9ad07 condition a: a write in
/// the same tick as the read would be missed).
const TREE_FRESH: std::time::Duration = std::time::Duration::from_secs(2);

/// [`read_tree`] of `path`, read again only when the file's size or mtime moved; a read of a
/// file changed under [`TREE_FRESH`] ago at `now` is not kept. `None` as [`current_tree`] says.
fn read_tree_kept(path: &Path, now: std::time::SystemTime) -> Option<Value> {
    let Some((len, mtime)) = std::fs::metadata(path)
        .ok()
        .and_then(|m| Some((m.len(), m.modified().ok()?)))
    else {
        return read_tree(path).ok().flatten();
    };
    let mut g = kept_trees().lock().unwrap_or_else(|e| e.into_inner());
    let reads = match g.get(path) {
        Some((l, m, v, _)) if *l == len && *m == Some(mtime) => return Some(v.clone()),
        Some((_, _, _, r)) => *r,
        None => 0,
    };
    let v = read_tree(path).ok().flatten();
    match &v {
        Some(t) => {
            let keep = now.duration_since(mtime).is_ok_and(|age| age >= TREE_FRESH);
            g.insert(
                path.to_path_buf(),
                (len, keep.then_some(mtime), t.clone(), reads + 1),
            );
        }
        None => {
            g.remove(path);
        }
    }
    v
}

/// At start, with `AIBD_TREE_IN_DB=1` only (off by default: aib-plan still writes the file
/// until 519d0 sets the day): fill the node table from `<data>/tree.json` once, and say so
/// in an event — how many came in and the repeated ids that did not (at most 50 named).
pub fn import_at_start(db: &aib_store::WorkspaceDb, store: &aib_store::Store, data_dir: &Path) {
    // A: a marker from an earlier run goes first; it comes back only when this start takes over
    crate::plan_route::unmark(&tree_source_in(data_dir));
    if !tree_in_db_on() {
        return;
    }
    let tree = match read_tree(&tree_source_in(data_dir)) {
        Ok(Some(t)) => t,
        Ok(None) => return,
        Err(e) => {
            tracing::warn!(?e, "tree file not read; nodes not imported");
            return;
        }
    };
    let now = crate::sessions::now_rfc3339();
    let (rows, dropped) = import_rows(&tree, &now);
    let n = rows.len();
    match db.import_nodes(rows) {
        Ok(true) => {
            let ev = crate::sessions::new_id("ev_")
                .ok()
                .map(|id| aib_store::NewEvent {
                    event_id: id.clone(),
                    aggregate_type: "tree".into(),
                    aggregate_id: id,
                    sequence: 1,
                    event_type: "tree.imported".into(),
                    correlation_id: None,
                    occurred_at: now,
                    payload: json!({
                        "imported": n,
                        "dropped": dropped.len(),
                        "dropped_ids": dropped.iter().take(50).collect::<Vec<_>>(),
                    }),
                });
            if !ev.is_some_and(|ev| store.append(vec![ev]).is_ok()) {
                tracing::warn!("tree imported; its event was not written");
            }
            tracing::info!(
                nodes = n,
                dropped = dropped.len(),
                "tree imported into aibd"
            );
        }
        Ok(false) => {}
        Err(e) => tracing::warn!(error = %e, "nodes not imported"),
    }
    // C: whatever the table held before, it must say what the file says now, field by field,
    // or the file stays the tree (aibd says so and does not take over)
    if let Ok(rows) = db.nodes() {
        let r = reconcile(&rows, &tree);
        let ok = r["ok"] == json!(true);
        let _ = TREE_HELD.set(!ok);
        // A: the marker tells aib-plan to write through aibd, only while aibd holds the tree
        let source = tree_source_in(data_dir);
        if ok {
            crate::plan_route::remember(&source);
            crate::plan_route::mark(&source, &data_dir.join("run"));
        }
        let ev = crate::sessions::new_id("ev_")
            .ok()
            .map(|id| aib_store::NewEvent {
                event_id: id.clone(),
                aggregate_type: "tree".into(),
                aggregate_id: id,
                sequence: 1,
                event_type: "tree.reconciled".into(),
                correlation_id: None,
                occurred_at: crate::sessions::now_rfc3339(),
                payload: r.clone(),
            });
        if !ev.is_some_and(|ev| store.append(vec![ev]).is_ok()) {
            tracing::warn!("tree checked; its event was not written");
        }
        if ok {
            tracing::info!(nodes = rows.len(), "tree in aibd matches the file");
        } else {
            tracing::warn!(report = %r, "tree in aibd differs from the file; the file stays the tree");
        }
    }
}

/// B3 slice 4: whether a host seat opens on this computer: `on`, or `not_yet_windows` until
/// W6 is measured on Windows hardware (ssh path, the run file's ACL read by Windows OpenSSH,
/// claude.exe with no built-in tool, the Job Object kill, the run files removed).
pub fn host_mode_here() -> &'static str {
    if aib_seatopen::pipe_modes("claude").contains(&"host") {
        "on"
    } else {
        "not_yet_windows"
    }
}
#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    fn tree_reads(p: &Path) -> u64 {
        kept_trees().lock().unwrap().get(p).map_or(0, |k| k.3)
    }

    fn mtime_of(p: &Path) -> std::time::SystemTime {
        std::fs::metadata(p).unwrap().modified().unwrap()
    }

    fn write_at(p: &Path, id: &str, at: std::time::SystemTime) {
        std::fs::write(p, json!({"nodes": [{"id": id}]}).to_string()).unwrap();
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(at)
            .unwrap();
    }

    /// 9ad07 q_00d1ec79, CPU design 3: the tree file is read again only when its size or mtime
    /// moved; what it gives is what reading every time gives; a read of a file changed under
    /// 2 s ago is not kept; a removed file is no tree.
    #[test]
    fn the_tree_file_is_read_again_only_when_it_changes() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("tree.json");
        let t0 = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        write_at(&p, "N-a", t0);
        let later = |p: &Path| mtime_of(p) + TREE_FRESH;
        assert_eq!(
            read_tree_kept(&p, later(&p)),
            read_tree(&p).unwrap(),
            "reason: tree_differs"
        );
        read_tree_kept(&p, later(&p));
        read_tree_kept(&p, later(&p));
        assert_eq!(tree_reads(&p), 1, "reason: unchanged_tree_reread");
        // written again, the same size: its mtime tells
        write_at(&p, "N-b", t0 + std::time::Duration::from_secs(7));
        assert_eq!(
            read_tree_kept(&p, later(&p)).unwrap()["nodes"][0]["id"],
            "N-b",
            "reason: changed_tree_missed"
        );
        assert_eq!(tree_reads(&p), 2, "reason: unchanged_tree_reread");
        // a file changed under 2 s ago: read each time until it is older
        write_at(&p, "N-c", t0 + std::time::Duration::from_secs(9));
        let young = mtime_of(&p) + std::time::Duration::from_secs(1);
        read_tree_kept(&p, young);
        read_tree_kept(&p, young);
        assert_eq!(tree_reads(&p), 4, "reason: young_tree_kept");
        std::fs::remove_file(&p).unwrap();
        assert!(
            read_tree_kept(&p, later(d.path())).is_none(),
            "reason: removed_tree_kept"
        );
    }

    /// 9ad07 DESIGN-r40-pick-recent: each persona says when it was last opened, its own; one
    /// never opened says null (the key is there).
    #[test]
    fn each_persona_says_its_own_last_open() {
        let mut body = personas_body(
            [("p1", "一"), ("p2", "二")].into_iter(),
            &std::collections::BTreeMap::new(),
        );
        let last: std::collections::BTreeMap<String, String> =
            [("p2".to_owned(), "2026-12-16T00:07:21Z".to_owned())].into();
        with_last_open(&mut body, &last);
        assert!(
            body["personas"][0]["last_open_at"].is_null(),
            "reason: never_opened_dated {body}"
        );
        assert!(
            body["personas"][0].get("last_open_at").is_some(),
            "reason: key_left_out {body}"
        );
        assert_eq!(
            body["personas"][1]["last_open_at"], "2026-12-16T00:07:21Z",
            "reason: not_its_own {body}"
        );
    }

    /// A14 (f163c REVIEW-a14 r0 L1): the page's network words for a mode are the words that
    /// mode's seat is told at open, from one place.
    #[test]
    fn the_page_and_the_seat_say_the_same_network() {
        let v = version_body_with(false, &policy_with(&[]), &|_| true);
        // ebab8 11-28 10:27: the page knows before it asks whether a login may start here
        assert_eq!(v["login_allowed"], !crate::preview::is_preview());
        assert_eq!(
            v["login_reason"].is_null(),
            !crate::preview::is_preview(),
            "reason: login_flag_missing"
        );
        for mode in aib_seatopen::SEAT_MODES {
            let w = v["capabilities"]["mode_net"][*mode]["words"]
                .as_str()
                .unwrap();
            assert!(
                aib_seatopen::mode_note(mode, work_net_blocked()).contains(w),
                "reason: page_and_seat_differ {mode} {w}"
            );
        }
        assert_eq!(v["capabilities"]["mode_net"]["safe"]["code"], "none");
        assert_eq!(v["capabilities"]["mode_net"]["dgrs"]["code"], "open");
        // L2: the page's work network is what aibd says, not a word fixed in aib-seatopen
        let work = if work_net_blocked() {
            "blocked"
        } else {
            "open"
        };
        assert_eq!(v["capabilities"]["mode_net"]["work"]["code"], work);
    }

    /// N-workspace-c4 C: the table and the file agree field by field, or the start keeps the
    /// file as the tree.
    #[test]
    fn the_table_and_the_file_are_checked_id_by_id() {
        let file = json!({"nodes": [
            {"id": "A", "parent": null, "kind": "goal", "title": "主線", "status": "開發中"},
            {"id": "A-c1", "parent": "A", "title": "卡", "status": "未驗", "head": "abc", "evidence": "x"}
        ]});
        let (rows, _) = import_rows(&file, "t");
        let r = reconcile(&rows, &file);
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(
            (r["nodes_db"].as_u64(), r["nodes_file"].as_u64()),
            (Some(2), Some(2))
        );
        // aib-plan moved a card the table did not hear about
        let mut moved = rows.clone();
        moved[1].station = Some("審過未推".into());
        let r = reconcile(&moved, &file);
        assert_eq!(
            (r["ok"].as_bool(), r["differ"].as_u64()),
            (Some(false), Some(1)),
            "reason: differ_unseen"
        );
        assert_eq!(r["differ_ids"][0], "A-c1");
        // a card only the file has, a card only the table has
        let r = reconcile(&rows[..1], &file);
        assert_eq!(
            (r["ok"].as_bool(), r["only_file"].as_u64()),
            (Some(false), Some(1)),
            "reason: missing_unseen"
        );
        let mut more = rows.clone();
        more.push(aib_store::NodeRow {
            node_id: "A-c2".into(),
            ..rows[1].clone()
        });
        let r = reconcile(&more, &file);
        assert_eq!(
            (r["ok"].as_bool(), r["only_db"].as_u64()),
            (Some(false), Some(1))
        );
        // free text in extra (evidence) and rev are not compared
        let mut noted = rows.clone();
        noted[1].extra = json!({"evidence": "y"}).to_string();
        noted[1].rev = 9;
        assert_eq!(reconcile(&noted, &file)["ok"], true);
    }

    fn card_tree() -> Value {
        json!({"nodes": [
            {"id": "N-ws", "parent": "G7", "title": "工作台", "status": "開發中",
             "why": "Andy 要", "updated": "11-18", "eta": "11-19",
             "approved": {"at": "11-18 09:2x", "by": "Andy", "pointer": "ORDER-x.md"},
             "after": ["node:N-a"], "platform": {"mac": "綠", "win": "未驗"},
             "evidence": "11-17 總結 @519d0 | 11-18 12:2x 新的 @7b81e 做 | 沒有時間"},
            {"id": "c1", "parent": "N-ws", "title": "樹", "status": "實作中", "owner": "7b81e"},
            {"id": "c2", "parent": "N-ws", "title": "主機"},
            {"id": "gc", "parent": "c1", "title": "孫"}
        ]})
    }

    #[test]
    fn the_card_has_every_field_records_newest_first_and_the_items_right_under() {
        let c = card(&card_tree(), "N-ws", true).unwrap();
        assert_eq!(c["why"], "Andy 要");
        assert_eq!(c["approved_by"], "Andy");
        assert_eq!(c["approval_ref"], "ORDER-x.md");
        assert_eq!(c["wait"], json!(["node:N-a"]));
        assert_eq!(c["platforms"]["win"], "未驗");
        let r = c["records"].as_array().unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(r[0]["text"], "沒有時間", "reason: records_not_newest_first");
        assert_eq!(r[1]["at"], "11-18 12:2x");
        assert_eq!(r[1]["by"], "7b81e");
        assert_eq!(r[1]["text"], "新的 @7b81e 做");
        assert_eq!(r[2]["at"], "11-17");
        assert_eq!(r[2]["kind"], "sum", "reason: record_kind_missing");
        assert_eq!(r[1]["kind"], "dev");
        let k = c["children"].as_array().unwrap();
        assert_eq!(k.len(), 2, "reason: grandchild_listed {k:?}");
        assert_eq!(k[0]["station"], "實作中");
        assert_eq!(k[0]["owner"], "7b81e", "reason: child_owner_missing");
    }

    #[test]
    fn a_user_folder_page_gets_no_words_of_why_or_records() {
        let c = card(&card_tree(), "N-ws", false).unwrap();
        assert_eq!(c["why"]["len"], 6, "reason: why_words_to_user_page"); // "Andy 要": 6 chars
        let r = c["records"].as_array().unwrap();
        assert!(
            r[1]["text"]["sha256"].is_string(),
            "reason: record_words_to_user_page"
        );
        assert_eq!(r[1]["at"], "11-18 12:2x");
    }

    #[test]
    fn a_record_time_is_only_a_month_day_and_clock() {
        assert_eq!(record_time("11-18 12:2x 字"), ("11-18 12:2x", "字"));
        assert_eq!(record_time("11-18 字"), ("11-18", "字"));
        assert_eq!(record_time("2026-11-18 字"), ("", "2026-11-18 字"));
        assert_eq!(record_time("#855 字"), ("", "#855 字"));
        assert_eq!(record_time("1-2-3"), ("", "1-2-3"));
        assert_eq!(record_by("見 @abcde1 與 @519d0"), "519d0");
    }

    fn t() -> Value {
        json!({"asof": "11-18", "nodes": [
            {"id": "V", "parent": null, "kind": "vision", "title": "總綱", "status": null},
            {"id": "G7", "parent": "V", "kind": "group", "title": "G7", "with": ["a9136"]},
            {"id": "N-ws", "parent": "G7", "kind": "item", "title": "工作台", "status": "開發中",
             "need": "無條件", "owner": "519d0"},
            {"id": "T1", "parent": "N-ws", "kind": "task", "title": "樹"},
            {"id": "loopA", "parent": "loopB", "title": "a"},
            {"id": "loopB", "parent": "loopA", "title": "b"},
            {"id": "self", "parent": "self", "title": "自己"},
            {"id": 7, "parent": "V", "title": "數字 id"},
            {"id": "N-ws", "parent": "V", "title": "重複的 id"},
            {"id": "lost", "parent": "nobody", "title": "父不在"}
        ]})
    }

    fn ids(v: &[Value]) -> Vec<&str> {
        v.iter().map(|n| n["id"].as_str().unwrap()).collect()
    }

    #[test]
    fn the_tree_is_read_in_file_order_under_a_root_to_a_depth() {
        let all = select(&t(), None, None, true).unwrap();
        // a node whose parent is itself or not in the file is a root; a loop with no way in
        // is not reached; a repeated id keeps the first; a number id is skipped
        assert_eq!(ids(&all), ["V", "G7", "N-ws", "T1", "self", "lost"]);
        let sub = select(&t(), Some("G7"), Some(1), true).unwrap();
        assert_eq!(ids(&sub), ["G7", "N-ws"], "reason: depth_not_kept");
        let loop_ = select(&t(), Some("loopA"), None, true).unwrap();
        assert_eq!(ids(&loop_), ["loopA", "loopB"], "reason: loop_walked_twice");
        assert_eq!(select(&t(), Some("nope"), None, true), None);
        let n = &sub[1];
        assert_eq!(n["station"], "開發中");
        assert_eq!(n["order"], 2);
        assert_eq!(n["owner"], "519d0");
        assert_eq!(n["with"], json!([]));
        assert_eq!(sub[0]["with"], json!(["a9136"]));
        assert_eq!(n["need"], "無條件");
    }

    /// N-workspace-c3 + N-pv-needs: GET nodes / tree give the display station, its tag and the
    /// 「要靠誰」 ids from aibd (the page and stations-gen do not work them out).
    #[test]
    fn a_node_carries_its_display_station_tag_and_needs() {
        let tree = json!({"nodes": [
            {"id": "A", "parent": null, "status": "實查不通過", "needs": ["B", 7, "C"]},
            {"id": "B", "parent": "A", "status": "未驗", "verify_fail": {"sev": "H"}},
            {"id": "C", "parent": "A", "status": "未驗", "verify_fail": {"sev": "H", "closed": true}}
        ]});
        let v = select(&tree, None, None, true).unwrap();
        assert_eq!(v[0]["display_station"], "開發中");
        assert_eq!(v[0]["tag"]["text"], "實查不通過");
        assert_eq!(v[0]["station"], "實查不通過", "reason: station_rewritten");
        assert_eq!(v[0]["needs"], json!(["B", "C"]), "reason: needs_lost");
        assert_eq!(v[1]["display_station"], "未驗");
        assert_eq!(v[1]["tag"]["text"], "驗不通過");
        assert_eq!(v[1]["broken"], true);
        assert_eq!(v[2]["tag"], Value::Null, "reason: closed_fail_tagged");
        assert_eq!(v[2]["needs"], json!([]));
    }

    #[test]
    fn a_tree_file_becomes_rows_once_per_id_and_reads_back_alike() {
        let (rows, dropped) = import_rows(&t(), "now");
        let ids: Vec<&str> = rows.iter().map(|r| r.node_id.as_str()).collect();
        assert_eq!(
            ids,
            ["V", "G7", "N-ws", "T1", "loopA", "loopB", "self", "lost"],
            "reason: order_or_skip"
        );
        assert_eq!(dropped, ["N-ws"], "reason: repeat_not_named");
        let by = |id: &str| rows.iter().find(|r| r.node_id == id).unwrap();
        assert_eq!(by("N-ws").parent_id.as_deref(), Some("G7"));
        assert_eq!(by("N-ws").station.as_deref(), Some("開發中"));
        assert_eq!(by("N-ws").need.as_deref(), Some("無條件"));
        assert_eq!(by("self").parent_id, None, "reason: self_parent_kept");
        assert_eq!(by("lost").parent_id, None, "reason: missing_parent_kept");
        assert_eq!(by("loopA").parent_id.as_deref(), Some("loopB"));
        let extra: Value = serde_json::from_str(&by("G7").extra).unwrap();
        assert_eq!(extra, json!({"with": ["a9136"]}), "reason: extra_lost");
        assert_eq!(by("T1").ord, 3);
        // back in the file's shape, the same walk gives the same nodes
        let back = tree_of_rows(&rows);
        let a = select(&t(), Some("G7"), None, true).unwrap();
        let mut b = select(&back, Some("G7"), None, true).unwrap();
        // the only field a row adds: its rev, which node_set names
        for n in &mut b {
            assert_eq!(n["rev"], 1);
            n["rev"] = Value::Null;
        }
        assert_eq!(a, b, "reason: table_reads_otherwise");
    }

    #[test]
    fn a_user_page_gets_the_length_and_hash_of_the_persons_words() {
        let sub = select(&t(), Some("N-ws"), Some(0), false).unwrap();
        assert_eq!(sub[0]["need"]["len"], 3);
        assert_eq!(sub[0]["need"]["sha256"], sha("無條件"));
        assert!(
            !sub[0].to_string().contains("無條件"),
            "reason: words_to_user_page"
        );
    }

    #[test]
    fn a_tree_file_is_absent_too_large_or_not_a_tree() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(TREE_FILE);
        assert_eq!(read_tree(&p), Ok(None));
        std::fs::write(&p, b"{\"nodes\": {}}").unwrap();
        assert_eq!(read_tree(&p), Err(TreeError::Shape));
        std::fs::write(&p, b"not json").unwrap();
        assert_eq!(read_tree(&p), Err(TreeError::Shape));
        std::fs::write(&p, t().to_string()).unwrap();
        assert!(read_tree(&p).unwrap().is_some());
        let f = std::fs::File::options().write(true).open(&p).unwrap();
        f.set_len(TREE_MAX_BYTES + 1).unwrap();
        assert_eq!(read_tree(&p), Err(TreeError::TooLarge));
    }

    #[test]
    fn the_host_box_says_null_for_what_it_could_not_read() {
        let v = host_body(None, None, None, 2, 1);
        assert_eq!(v["memory"], Value::Null);
        assert_eq!(v["disk"], Value::Null);
        assert_eq!(v["cpus"], Value::Null);
        assert_eq!(v["sessions"], json!({"running": 2, "queued": 1}));
        let v = host_body(
            Some(Memory {
                total: 16,
                available: 4,
            }),
            Some(Disk {
                total: 100,
                available: 40,
            }),
            Some(8),
            0,
            0,
        );
        assert_eq!(v["memory"]["available_bytes"], 4);
        assert_eq!(v["disk"]["total_bytes"], 100);
        assert_eq!(v["os"], std::env::consts::OS);
    }

    /// 9ad07 12-15 (the r40 bar's CPU cell): the use is the difference between two reads, so the
    /// first says none, a read within CPU_KEEP gives the last again, one long after says none
    /// and starts again; the busiest are shares of the whole machine, highest first, at most
    /// CPU_TOP, none at 0; a percentage is 0–100 with one decimal.
    #[test]
    fn the_cpu_use_is_read_between_two_asks_and_the_busiest_are_listed() {
        let t0 = std::time::Instant::now();
        let s = std::time::Duration::from_secs;
        let mut r = CpuReads::default();
        assert_eq!(cpu_read(&mut r, t0), None, "reason: first_read_guessed");
        let v = cpu_read(&mut r, t0 + s(5)).expect("reason: second_read_none");
        assert!((0.0..=100.0).contains(&v.used_pct), "reason: pct_out {v:?}");
        assert!(v.top.len() <= CPU_TOP, "reason: too_many_top");
        // what is kept is given as kept (a mark no read of this machine gives)
        let kept = CpuNow {
            used_pct: 99.9,
            top: vec![Busy {
                name: "kept-mark".into(),
                pid: u32::MAX,
                pct: 99.9,
            }],
        };
        r.last = Some((t0 + s(5), kept.clone()));
        assert_eq!(
            cpu_read(&mut r, t0 + s(6)),
            Some(kept),
            "reason: kept_not_given"
        );
        assert_eq!(
            cpu_read(&mut r, t0 + s(6) + CPU_STALE + s(1)),
            None,
            "reason: stale_use_said"
        );
        assert!(
            cpu_read(&mut r, t0 + s(6) + CPU_STALE + s(4)).is_some(),
            "reason: no_read_after_stale"
        );
        assert!(
            !cpu_gap_ok(std::time::Duration::ZERO),
            "reason: no_gap_read"
        );
        assert!(cpu_gap_ok(s(5)));
        assert!(!cpu_gap_ok(CPU_STALE + s(1)), "reason: stale_use_said");

        let procs = vec![
            ("idle".to_owned(), 7, 0.0),
            ("b".to_owned(), 30, 200.0),
            ("a".to_owned(), 20, 200.0),
            ("c".to_owned(), 40, 50.0),
            ("d".to_owned(), 50, 10.0),
            ("e".to_owned(), 60, 5.0),
            ("f".to_owned(), 70, 1.0),
        ];
        let top = busiest(procs, 4, CPU_TOP);
        let said: Vec<(&str, u32, f64)> = top
            .iter()
            .map(|b| (b.name.as_str(), b.pid, b.pct))
            .collect();
        assert_eq!(
            said,
            vec![
                ("a", 20, 50.0),
                ("b", 30, 50.0),
                ("c", 40, 12.5),
                ("d", 50, 2.5),
                ("e", 60, 1.3),
            ],
            "reason: busiest_wrong"
        );
        assert_eq!(pct_said(f64::NAN), 0.0);
        assert_eq!(pct_said(140.0), 100.0, "reason: pct_over_100");
        assert_eq!(pct_said(-3.0), 0.0);
        assert_eq!(pct_said(12.34), 12.3);
        assert_eq!(cpu_json(None), Value::Null);
        let j = cpu_json(Some(&CpuNow {
            used_pct: 37.5,
            top: vec![Busy {
                name: "cargo".into(),
                pid: 9,
                pct: 20.0,
            }],
        }));
        assert_eq!(
            j,
            json!({"used_pct": 37.5, "top": [{"name": "cargo", "pid": 9, "pct": 20.0}]}),
            "reason: cpu_json_shape"
        );
        // the answer carries it
        let src = include_str!("workspace.rs").replace("\r\n", "\n");
        let at = src.find("pub async fn host(").expect("reason: host_moved");
        let host = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(
            host.contains(concat!("body[\"cpu\"] = cpu_", "json(cpu.as_ref());")),
            "reason: cpu_not_in_host"
        );
    }

    #[test]
    fn this_machine_reads_its_memory_and_the_disk_of_a_folder() {
        let m = memory().expect("memory is readable on macOS, Windows and Linux");
        assert!(m.total > 0 && m.available <= m.total);
        let dir = tempfile::tempdir().unwrap();
        let d = disk_of(dir.path()).expect("the temp folder sits on a mounted disk");
        assert!(d.total > 0 && d.available <= d.total);
    }

    fn policy_with(programs: &[(&str, std::path::PathBuf)]) -> crate::allowlist::SessionPolicy {
        crate::allowlist::SessionPolicy {
            programs: programs
                .iter()
                .map(|(n, p)| crate::allowlist::Program {
                    name: (*n).to_owned(),
                    path: p.clone(),
                    signer: None,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn version_names_what_opens_and_what_a_page_types_into() {
        let dir = tempfile::tempdir().unwrap();
        let claude = dir.path().join("claude");
        std::fs::write(&claude, b"").unwrap();
        // codex listed where nothing is (a Windows-shaped name too: only is_file decides)
        let pol = policy_with(&[
            ("claude", claude),
            ("codex", dir.path().join("bin").join("codex.exe")),
        ]);
        let v = version_body_with(false, &pol, &|_| true);
        let ps = v["capabilities"]["providers"].as_array().unwrap();
        assert_eq!(
            ps,
            &vec![
                json!({"id": "claude", "open": true, "modes": aib_seatopen::pipe_modes("claude")}),
                json!({"id": "codex", "open": false, "modes": aib_seatopen::pipe_modes("codex"), "reason": "not_installed"}),
                json!({"id": "grok", "open": false, "modes": aib_seatopen::pipe_modes("grok"), "reason": "not_set_up"}),
                json!({"id": "copilot", "open": false, "modes": aib_seatopen::pipe_modes("copilot"), "reason": "not_set_up"}),
                json!({"id": "agy", "open": false, "modes": aib_seatopen::pipe_modes("agy"), "reason": "not_set_up"}),
            ],
            "reason: brands_are_aib2_only_each_ready_or_why"
        );
        assert!(
            !v.to_string().contains(&dir.path().display().to_string()),
            "reason: version_names_a_path"
        );
        assert_eq!(
            v["capabilities"]["input_modes"],
            json!(["safe", "work", "host"])
        );
        assert_eq!(v["capabilities"]["host_windows_verified"], true);
        assert_eq!(v["capabilities"]["host_mode"], "on");
        // DESIGN-sandboxnet 16.2: the page's network words come from here
        assert_eq!(
            v["capabilities"]["net"],
            net_caps(std::env::consts::OS, crate::egress::PROXY_READY),
            "reason: version_has_no_net"
        );
        assert_eq!(
            v["capabilities"]["net_enforced"],
            json!(false),
            "reason: enforced_before_proxy"
        );
        let w = net_caps("windows", true);
        assert_eq!(
            w["claude"]["work"], "hint",
            "reason: windows_work_not_a_hint"
        );
        assert_eq!(w["claude"]["safe"], "off");
        assert_eq!(net_caps("macos", true)["claude"]["work"], "enforced");
        assert_eq!(w["codex"]["work"], "off", "reason: codex_given_network");
        let acts = v["capabilities"]["acts"]
            .as_array()
            .expect("reason: version_has_no_acts");
        for a in ["seat_input", "node_set", "seat_send_back", "receipt_list"] {
            assert!(acts.iter().any(|x| x == a), "reason: act_not_listed {a}");
        }
        assert_eq!(
            acts.len(),
            crate::seat_input::page_acts().len(),
            "reason: acts_not_the_list"
        );
        assert_eq!(
            version_body_with(true, &pol, &|_| true)["capabilities"]["input_modes"],
            json!(["safe", "work", "host", "dgrs"])
        );
        assert!(v["capabilities"]["routes"]
            .as_array()
            .unwrap()
            .contains(&json!(crate::guard::TREE)));
        assert_eq!(
            v["capabilities"]["reads"],
            json!([
                "thread_after",
                "events_latest_cursor",
                "events_types",
                "events_tail"
            ]),
            "reason: reads_not_named"
        );
    }

    #[test]
    fn the_page_is_told_how_each_brand_is_given_a_persona() {
        let v = version_body_with(false, &policy_with(&[]), &|_| false);
        assert_eq!(
            v["capabilities"]["persona_told"],
            crate::seat_pack::by_brand(),
            "reason: persona_way_not_said"
        );
    }

    #[test]
    fn the_old_set_ups_names_are_never_brands() {
        let v = version_body_with(false, &policy_with(&[]), &|_| true);
        let ids: Vec<&str> = v["capabilities"]["providers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            ["claude", "codex", "grok", "copilot", "agy"],
            "reason: brands_not_aib2_only"
        );
        for old in [
            "openrouterjev",
            "typesafe",
            "nvidia",
            "openrouter",
            "deepseek",
            "musebot",
        ] {
            assert!(!v.to_string().contains(old), "reason: old_name_shown {old}");
        }
        // nothing listed for them here: not set up
        assert_eq!(brand_ready("claude", &policy_with(&[])), Err("not_set_up"));
        assert_eq!(brand_ready("grok", &policy_with(&[])), Err("not_set_up"));
        assert_eq!(brand_ready("copilot", &policy_with(&[])), Err("not_set_up"));
        assert_eq!(brand_ready("agy", &policy_with(&[])), Err("not_set_up"));
        assert_eq!(brand_ready("gemini", &policy_with(&[])), Err("not_built"));
    }

    #[test]
    fn the_fifth_brand_opens_once_set_up_and_logged_in() {
        // B4 (Andy 11-28 「應該支援五種」): agy opens safe seats like the other four
        let dir = tempfile::tempdir().unwrap();
        let agy = dir.path().join("agy");
        std::fs::write(&agy, b"").unwrap();
        let pol = policy_with(&[("agy", agy)]);
        let row = |v: &Value| {
            v["capabilities"]["providers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["id"] == "agy")
                .cloned()
        };
        let modes = if cfg!(target_os = "macos") {
            json!(["safe", "work"])
        } else {
            json!(["safe"])
        };
        assert_eq!(
            row(&version_body_with(false, &pol, &|_| true)),
            Some(json!({"id": "agy", "open": true, "modes": modes})),
            "reason: fifth_brand_not_open"
        );
        assert_eq!(
            row(&version_body_with(false, &pol, &|b| b != "agy")),
            Some(json!({"id": "agy", "open": false, "modes": modes, "reason": "not_logged_in"}))
        );
    }

    #[test]
    fn agy_off_macos_is_told_as_looked_for_in_its_file_only() {
        assert!(
            login_seen_file_only("agy", false),
            "reason: agy_windows_not_told"
        );
        assert!(
            !login_seen_file_only("agy", true),
            "reason: agy_macos_told_file_only"
        );
        assert!(!login_seen_file_only("grok", false));
    }

    #[test]
    fn agy_is_logged_in_by_its_file_or_by_the_seat_home_s_keychain_only() {
        let t = tempfile::tempdir().unwrap();
        let first = t.path().join("real");
        let second = t.path().join("accounts").join("2");
        let asked = std::cell::Cell::new(0);
        let yes = || {
            asked.set(asked.get() + 1);
            true
        };
        // the seat's own HOME: the keychain item is the login (agy 1.5.19 on macOS)
        assert!(
            agy_logged_in(&first, Some(&first), yes),
            "reason: agy_keychain_login_not_seen"
        );
        assert!(
            !agy_logged_in(&first, Some(&first), || false),
            "reason: agy_no_login_seen"
        );
        // an account after the first has no login keychain: the seat's item is not its login
        assert!(
            !agy_logged_in(&second, Some(&first), yes),
            "reason: agy_other_account_took_seat_keychain"
        );
        assert_eq!(asked.get(), 1, "reason: agy_keychain_asked_for_other_home");
        // its file there (the keychain not asked)
        let d = second.join(".gemini").join("antigravity-cli");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("antigravity-oauth-token"), b"x").unwrap();
        assert!(
            agy_logged_in(&second, Some(&first), || unreachable!()),
            "reason: agy_file_login_not_seen"
        );
    }

    #[test]
    fn a_brand_without_a_login_under_the_seat_home_is_not_logged_in() {
        let h = tempfile::tempdir().unwrap();
        assert!(!logged_in("claude", h.path(), None));
        assert!(!logged_in("codex", h.path(), None));
        assert!(!logged_in("grok", h.path(), None));
        assert!(!logged_in("copilot", h.path(), None));
        // agy 1.5.19 (08de5 11-28): signed in = its token file there (never read)
        assert!(!logged_in("agy", h.path(), None));
        let agy_dir = h.path().join(".gemini").join("antigravity-cli");
        std::fs::create_dir_all(&agy_dir).unwrap();
        assert!(
            !logged_in("agy", h.path(), None),
            "reason: agy_folder_alone"
        );
        std::fs::write(agy_dir.join("antigravity-oauth-token"), b"x").unwrap();
        assert!(
            logged_in("agy", h.path(), None),
            "reason: agy_signed_in_not_seen"
        );
        // copilot (ebab8 q_17279e54): the file is there from the first launch; only a name
        // under loggedInUsers counts, and its token in the credential store
        std::fs::create_dir(h.path().join(".copilot")).unwrap();
        let cfg = h.path().join(".copilot").join("config.json");
        std::fs::write(&cfg, "// managed automatically\n{\"firstLaunchAt\": \"x\"}").unwrap();
        assert!(!copilot_users(&cfg), "reason: copilot_config_file_alone");
        assert!(
            !logged_in("copilot", h.path(), None),
            "reason: copilot_config_file_alone"
        );
        std::fs::write(&cfg, "// managed automatically\n{\"loggedInUsers\": []}").unwrap();
        assert!(!copilot_users(&cfg), "reason: copilot_no_user");
        std::fs::write(
            &cfg,
            "// managed automatically\n{\"loggedInUsers\": [{\"host\": \"https://github.com\", \"login\": \"u\"}]}",
        )
        .unwrap();
        assert!(copilot_users(&cfg), "reason: copilot_user_not_read");
        // an item that is not there is not a stored token (the probe's no is read as no)
        assert!(
            !copilot_token_stored("aibd-test-no-such-item-08de5"),
            "reason: copilot_token_missing_read_as_stored"
        );
        // asked in the seat's HOME, never this aibd's own (a preview's is its folder's)
        let c = token_ask("copilot-cli", Some(std::path::Path::new("/Users/real")));
        assert!(
            c.get_envs()
                .any(|(k, v)| k == "HOME" && v == Some(std::ffi::OsStr::new("/Users/real"))),
            "reason: keychain_asked_in_own_home"
        );
        // the item's attributes only: no -g / -w ever added (3e53b 00aa N1); no seat HOME
        // handed over (not a preview) leaves this aibd's own
        let args: Vec<_> = c.get_args().collect();
        assert_eq!(
            args,
            ["find-generic-password", "-s", "copilot-cli"],
            "reason: keychain_reads_secret"
        );
        assert_eq!(
            token_ask("copilot-cli", None).get_envs().count(),
            0,
            "reason: home_set_with_none"
        );
        // agy (08de5 11-28 21:3x): its item's service and account asked together, attributes only
        let a = token_ask_by(AGY_KEYCHAIN_ITEM, Some(h.path()));
        let args: Vec<_> = a.get_args().collect();
        assert_eq!(
            args,
            ["find-generic-password", "-s", "gemini", "-a", "antigravity"],
            "reason: agy_keychain_reads_secret_or_another_item"
        );
        // claude: the account named in ~/.claude.json (macOS keychain) or the credentials file
        std::fs::write(
            h.path().join(".claude.json"),
            br#"{"oauthAccount": {"x": 1}}"#,
        )
        .unwrap();
        assert!(logged_in("claude", h.path(), None));
        std::fs::write(h.path().join(".claude.json"), br#"{"oauthAccount": null}"#).unwrap();
        assert!(!logged_in("claude", h.path(), None));
        std::fs::create_dir(h.path().join(".claude")).unwrap();
        std::fs::write(h.path().join(".claude").join(".credentials.json"), b"{}").unwrap();
        assert!(logged_in("claude", h.path(), None));
        // codex: auth.json under ~/.codex, or under CODEX_HOME when that is set
        std::fs::create_dir(h.path().join(".codex")).unwrap();
        std::fs::write(h.path().join(".codex").join("auth.json"), b"{}").unwrap();
        assert!(logged_in("codex", h.path(), None));
        let other = tempfile::tempdir().unwrap();
        assert!(!logged_in("codex", h.path(), Some(other.path())));
        // the version answer says so
        let prog = h.path().join("claude");
        std::fs::write(&prog, b"").unwrap();
        let v = version_body_with(false, &policy_with(&[("claude", prog)]), &|_| false);
        assert_eq!(v["capabilities"]["providers"][0]["reason"], "not_logged_in");
    }

    /// 519d0 N-pv-agree-drive: a not_logged_in says whose HOME it looked in, and that a
    /// hand-started (not preview) aibd does not use the AIBD_SEAT_HOME it was given.
    #[test]
    fn a_missing_login_says_whose_home_and_an_ignored_seat_home() {
        // an absolute path in this platform's shape: `/real` has no drive, so on Windows
        // `Path::is_absolute` says no and the handed HOME would read as not given
        let real = if cfg!(windows) { r"C:\real" } else { "/real" };
        let n = login_home_note(false, Some(real));
        assert_eq!(n["login_home"], "own", "reason: not_preview_handed");
        assert_eq!(n["seat_home_ignored"], true, "reason: ignored_not_said");
        let n = login_home_note(true, Some(real));
        assert_eq!(n["login_home"], "handed");
        assert_eq!(n["seat_home_ignored"], false);
        let n = login_home_note(true, Some("rel"));
        assert_eq!(n["login_home"], "own", "reason: relative_home_taken");
        let n = login_home_note(false, None);
        assert_eq!(n["seat_home_ignored"], false);
        let mut v = json!({"capabilities": {"providers": [
            {"id": "claude", "open": false, "reason": "not_logged_in"},
            {"id": "codex", "open": true}
        ]}});
        note_login_home(&mut v, &login_home_note(false, Some(real)));
        assert_eq!(v["capabilities"]["providers"][0]["login_home"], "own");
        assert_eq!(v["capabilities"]["providers"][0]["seat_home_ignored"], true);
        assert!(
            v["capabilities"]["providers"][1]
                .get("login_home")
                .is_none(),
            "reason: open_row_noted"
        );
    }

    /// §六: a stored copilot token is asked of the keychain once a minute, a missing one on
    /// every read (a login just made is seen at once)
    #[test]
    fn a_stored_token_is_asked_once_a_minute_and_a_missing_one_every_time() {
        static SEEN: KeptYes = std::sync::Mutex::new(None);
        let n = std::sync::atomic::AtomicUsize::new(0);
        let ask = |yes: bool| {
            n.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            yes
        };
        let count = || n.load(std::sync::atomic::Ordering::SeqCst);
        let t0 = std::time::Instant::now();
        assert!(!kept_yes(&SEEN, "s", t0, TOKEN_TTL, || ask(false)));
        assert!(!kept_yes(&SEEN, "s", t0, TOKEN_TTL, || ask(false)));
        assert_eq!(count(), 2, "reason: a_missing_token_was_kept");
        assert!(kept_yes(&SEEN, "s", t0, TOKEN_TTL, || ask(true)));
        assert!(kept_yes(&SEEN, "s", t0, TOKEN_TTL, || ask(false)));
        assert_eq!(count(), 3, "reason: keychain_asked_on_every_read");
        assert!(!kept_yes(&SEEN, "s", t0 + TOKEN_TTL, TOKEN_TTL, || ask(
            false
        )));
        assert_eq!(count(), 4, "reason: kept_past_a_minute");
        assert!(!kept_yes(&SEEN, "s", t0, TOKEN_TTL, || ask(false)));
        assert_eq!(count(), 5, "reason: a_no_did_not_drop_the_yes");
        // /version reads it off the runtime
        let src = include_str!("workspace.rs").replace("\r\n", "\n");
        let code = src.split("\nmod tests {").next().unwrap();
        assert!(
            code.contains("tokio::task::spawn_blocking(move || version_body(dgrs, &policy))"),
            "reason: version_on_the_runtime"
        );
    }
}
