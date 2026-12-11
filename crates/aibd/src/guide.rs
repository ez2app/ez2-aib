//! The new-user guide (6770f IFACE-guide-6770f-1126 r3–r4b; ebab8 SPEC-onboarding-projects r4;
//! 3e53b DECISION-onboarding-bounds r3b; f163c PREREAD 1–13). `GET /api/v1/guide` tells the
//! page, for its two lists of steps, whether each step is done: a boolean (or `null`, "can't
//! tell") and a fixed short word, read from what aibd already has. The act `guide_done` writes
//! the one record that the person went through the first list.
//!
//! Nothing decides anything from this module or its record (knife a): no gate, no act and no
//! seat open reads them. A seat open, the login read and the signature check only tell it a
//! fact changed ([`noticed`], [`checked`]; they answer nothing), journalled as [`CHANGED`]. The GET writes nothing and starts nothing (knives b, n, p) but the
//! session policy's own signature look, off the request and one at a time (DECISION-guide-
//! nonblocking-ebab8-1128 §二 2: `checking` until it is known); before the
//! page is paired it says only that aibd is up and pairing is next (knives c, f); every `why`
//! is a word of this file, never a path, an account, a machine or a program's output (knives e,
//! q).

use crate::api::AppState;
use crate::guard::Caller;
use crate::session_policy_setup::LookKind;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The act that writes the record (3e53b's name).
pub const DONE_ACT: &str = "guide_done";
/// `<data>/guide/done`: aibd's own folder, never the user's.
pub const DIR: &str = "guide";
pub const FILE: &str = "done";
/// The journal event of the one write.
pub const EVENT: &str = "guide.done";
/// The record is `{at, source}`; anything longer is not one.
const MAX_RECORD: u64 = 512;

/// The journal event of a fact the guide reads that changed (DECISION-guide-nonblocking-ebab8-
/// 1128 §三 Q4, §七 4; ebab8 11-28 10:23): `{fact, now}`, both words of this file, so a page
/// with the guide put away reads it again only then. Nothing decides anything from it.
pub const CHANGED: &str = "guide.changed";
/// The facts a change of is journalled: a seat open's outcome, claude's login, claude's
/// signature, the guide's own two records.
pub const FACTS: [&str; 4] = ["seat", "login", "claude", "record"];
/// The act that writes "don't remind me again" or takes it back (§三 Q5, a second field
/// beside `done`: "went through the tour" and "chose to hide" never stand in for each other).
pub const HIDE_ACT: &str = "guide_hide";
/// `<data>/guide/hide`: `{at, hide}`.
pub const HIDE_FILE: &str = "hide";

/// The store of the aibd that runs (replaced at each start: tests start several in one process).
static STORE: std::sync::Mutex<Option<std::sync::Arc<aib_store::Store>>> =
    std::sync::Mutex::new(None);
/// What each fact was when it was last seen.
static SEEN: std::sync::Mutex<std::collections::BTreeMap<&'static str, &'static str>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The first list, in order (r3: Windows Hello is part of pairing, no step of its own).
pub const START: [&str; 6] = ["health", "pair", "claude", "allow", "first", "tour"];
/// The second list (r4 / r4b; B2 `host_reach`, B3 `host_handoff`, B4 `site_first` read since 11-28).
pub const HOSTS: [&str; 4] = ["host_add", "host_reach", "host_handoff", "site_first"];

/// The `claude` step while its signature is being checked off the request (DECISION-guide-
/// nonblocking-ebab8-1128 §二 2): not done, not failed, no button (§二 3).
pub const CHECKING: &str = "checking";

/// What the GET reads, gathered once, off the runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// ok / not_found / npm_only / not_logged_in / checking ([`CHECKING`])
    pub claude: &'static str,
    /// ok / no_policy / no_claude
    pub allow: &'static str,
    /// A seat's session has written a line; `None`: the store could not be read.
    pub first: Option<bool>,
    /// A seat's session runs now (r7, fc7f9 B1); a store that cannot say ⇒ false.
    pub open: bool,
    pub record: Record,
    /// aibd's pinned host list names a machine; `None`: the list could not be read.
    pub hosts: Option<bool>,
    /// The `host_reach` step ([`crate::host_reach::guide_word`]): done, why, next act, and when
    /// a listed machine was last reached.
    pub reach: crate::host_reach::Word,
    /// B3 `host_handoff` (a test container a live seat holds) and B4 `site_first` (the signed
    /// sheet's receipt, registered), [`crate::site_receipt`]; read only, nothing connects.
    pub handoff: crate::site_receipt::Step,
    pub site: crate::site_receipt::Step,
    /// The first site's address, once `site_first` is done (only from a domain of its shape).
    pub site_url: Option<String>,
    /// The code of the receipt waiting on `site_first_register` (fc7f9 22:21: the page sends it).
    pub site_code: Option<String>,
    /// "Don't remind me again" is on; `None`: its record cannot be read.
    pub hidden: Option<bool>,
    /// Security warnings (L13): never put away by `hidden` (GO6).
    pub alerts: Vec<&'static str>,
}

/// The record `guide_done` (or the start-up check) wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Record {
    None,
    Done {
        at: String,
        source: String,
    },
    /// There, but not a plain file of the record's shape (r3a: the panel stays lit by `first`).
    Unreadable,
}

fn step(id: &str, done: Option<bool>, why: &str, next: Option<&str>) -> Value {
    let mut v = json!({"id": id, "done": done, "why": why});
    if let (Some(n), false) = (next, done == Some(true)) {
        v["next_act"] = json!(n);
    }
    v
}

fn locked(id: &str) -> Value {
    json!({"id": id, "why": "locked"})
}

/// Before the page is paired: aibd is up, pairing is next, every other step is locked and says
/// nothing of its state; nothing was read to make this.
pub fn unpaired_body() -> Value {
    let mut start = vec![
        step("health", Some(true), "ok", None),
        step("pair", Some(false), "not_paired", Some("pair")),
    ];
    start.extend(START[2..].iter().map(|id| locked(id)));
    json!({
        "projects": [
            {"id": "start", "lit": true, "steps": start},
            {"id": "hosts", "lit": false, "steps": HOSTS.iter().map(|id| locked(id)).collect::<Vec<_>>()},
        ],
        "panel_lit": false,
        "done_at": null,
    })
}

/// A paired page's answer, from `f` only.
pub fn body(f: &Facts) -> Value {
    let claude = step(
        "claude",
        Some(f.claude == "ok"),
        f.claude,
        match f.claude {
            "not_logged_in" => Some("provider_relogin"),
            _ => Some("provider_install"),
        },
    );
    // §二 3: "?" says a neutral word and never decides a button; never shown as passed
    let claude = if f.claude == CHECKING {
        step("claude", None, CHECKING, None)
    } else {
        claude
    };
    let allow = step(
        "allow",
        Some(f.allow == "ok"),
        f.allow,
        Some("session_policy_init"),
    );
    let first = match f.first {
        Some(true) => step("first", Some(true), "ok", None),
        // r7 (fc7f9 B1): a seat is there and has not spoken ⇒ the chat, not another seat
        Some(false) if f.open => step("first", Some(false), "seat_open", Some("focus_chat")),
        Some(false) => step("first", Some(false), "none_yet", Some("start_claude")),
        // §二 3 (Codex): a store that cannot say does not send anyone to open Claude
        None => step("first", None, "source_error", None),
    };
    let first_done = f.first == Some(true);
    let (tour, panel_lit, done_at) = match &f.record {
        Record::Done { at, .. } => (step("tour", Some(true), "ok", None), true, json!(at)),
        // r3a: a record that cannot be read does not turn an old user's panel dark
        Record::Unreadable => (
            step("tour", None, "source_error", None),
            first_done,
            Value::Null,
        ),
        Record::None if first_done => (
            step("tour", Some(false), "not_yet", Some("open_partner_panel")),
            false,
            Value::Null,
        ),
        Record::None => (
            step("tour", Some(false), "after_first", None),
            false,
            Value::Null,
        ),
    };
    let start_done = f.claude == "ok" && f.allow == "ok" && first_done && panel_lit;
    let host_add = match f.hosts {
        Some(true) => step("host_add", Some(true), "ok", None),
        // ebab8 11-28 22:13: the button opens the 「登記一台伺服器」 form (managed_host_add
        // from:"manual", kind server), not the test machine list
        Some(false) => step("host_add", Some(false), "none", Some("add_server")),
        // §二 3 (Codex): a list that cannot be read does not send anyone to add a host
        None => step("host_add", None, "source_error", None),
    };
    // B2 (DESIGN-host-steps-6770f-1128): what the last `host_reach` check kept; the GET never
    // connects
    let (reach_done, reach_why, reach_next, reach_at) = f.reach;
    // B3 / B4 (IFACE-site-first-6770f-1128): the table, the seats and the sheet's receipt
    let (handoff_done, handoff_why, handoff_next) = f.handoff;
    let (site_done, site_why, site_next) = f.site;
    let hosts = vec![
        host_add,
        step("host_reach", reach_done, reach_why, reach_next),
        step("host_handoff", handoff_done, handoff_why, handoff_next),
        step("site_first", site_done, site_why, site_next),
    ];
    json!({
        "projects": [
            {"id": "start", "lit": true, "steps": [
                step("health", Some(true), "ok", None),
                step("pair", Some(true), "paired", None),
                claude, allow, first, tour,
            ]},
            {"id": "hosts", "lit": start_done, "steps": hosts},
        ],
        "panel_lit": panel_lit,
        "done_at": done_at,
        "reach_at": reach_at,
        "site_url": f.site_url,
        "site_code": f.site_code,
        // §三 Q5: a field of its own; it puts away the tutorial only, never `alerts` (L13, GO6)
        "hidden": f.hidden,
        "alerts": f.alerts,
    })
}

/// The `claude` step's word: the session policy's look found a native program, and the login
/// file the seats read is there.
pub fn claude_word(kind: LookKind, logged_in: impl FnOnce() -> bool) -> &'static str {
    match kind {
        LookKind::Native if logged_in() => "ok",
        LookKind::Native => "not_logged_in",
        LookKind::Npm => "npm_only",
        _ => "not_found",
    }
}

/// The `allow` step's word, from the programs of the session policy in force.
pub fn allow_word(programs: &[String]) -> &'static str {
    if programs.is_empty() {
        "no_policy"
    } else if programs.iter().any(|p| p == "claude") {
        "ok"
    } else {
        "no_claude"
    }
}

/// Has a seat's session written a line? A session of an older aibd by its line events; a new one
/// by its first segment (opened with its first line, 001c4 12-11). `None`: the store could not say.
pub fn spoken(store: &aib_store::Store) -> Option<bool> {
    let old = store
        .a_seat_has_spoken(
            &crate::session_output::aggregate_id(""),
            crate::session_output::LINE,
        )
        .ok()?;
    if old {
        return Some(true);
    }
    store
        .a_seat_has_spoken(
            &crate::output_seg::aggregate_id(""),
            crate::output_seg::SEGMENT,
        )
        .ok()
}

/// Does aibd's pinned host list (`<data>/trusted/hosts.json`, the one `test_host_add` writes;
/// never the user's own `~/.ez2-aib/hosts.json`) name a machine? Only that: no name, no
/// address. `None`: it is there but cannot be read.
pub fn pinned(data: &Path) -> Option<bool> {
    let p = data
        .join(crate::trusted_hosts::DIR)
        .join(crate::trusted_hosts::FILE);
    match std::fs::symlink_metadata(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(false),
        Err(_) => return None,
        Ok(_) => {}
    }
    crate::trusted_hosts::load(&p)
        .ok()
        .map(|(hosts, _)| !hosts.is_empty())
}

/// Everything the GET answers from; reads only.
pub fn gather(
    data: &Path,
    store: &aib_store::Store,
    messages: &aib_store::MessageDb,
    programs: &[String],
) -> Facts {
    use crate::session_policy_setup as sp;
    // the session policy's own look (with L2 + C, placed copy checked at its measured size);
    // a signature not known yet is checked off this request, once at a time, and is
    // `checking` until then (DECISION-guide-nonblocking §二 2)
    let dirs = sp::search_dirs(data);
    let kind = sp::look_or_check("claude", &dirs).map(|l| {
        sp::placed_verified(
            vec![l],
            data,
            aib_seatopen::measured::this_platform(),
            false,
        )[0]
        .kind
    });
    let claude = kind.map_or(CHECKING, |k| {
        claude_word(k, || crate::workspace::login_now("claude"))
    });
    noticed("claude", claude);
    let servers = crate::host_reach::servers_in(messages);
    let (handoff, (site, site_url, site_code)) =
        crate::site_receipt::guide_facts(data, store, messages);
    Facts {
        claude,
        allow: allow_word(programs),
        first: spoken(store),
        open: store.a_seat_is_open().unwrap_or(false),
        record: read_record(data),
        // a receipt test machine or a managed server added by hand (6770f 11-28)
        hosts: pinned(data).map(|t| t || servers.as_ref().is_ok_and(|s| !s.is_empty())),
        reach: crate::host_reach::guide_facts(data, servers),
        handoff,
        site,
        site_url,
        site_code,
        hidden: read_hide(data),
        alerts: alerts_of(kind),
    }
}

/// The security warnings of what was read (L13): a claude whose signature is not its
/// maker's.
pub fn alerts_of(kind: Option<LookKind>) -> Vec<&'static str> {
    match kind {
        Some(LookKind::Unsigned) => vec!["claude_unsigned"],
        _ => Vec::new(),
    }
}

/// Hook the journal of [`CHANGED`] to the store (at start).
pub fn install(store: std::sync::Arc<aib_store::Store>) {
    *STORE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(store);
}

/// Has `fact` changed from what was last seen? The first sight is not a change (the page read
/// the guide when it opened).
pub fn differs(
    seen: &mut std::collections::BTreeMap<&'static str, &'static str>,
    fact: &'static str,
    now: &'static str,
) -> bool {
    seen.insert(fact, now).is_some_and(|was| was != now)
}

/// Was `fact` last seen `checking`? Then its check has ended: that is a change, and the next
/// read takes what it says as the first sight.
pub fn settled(
    seen: &mut std::collections::BTreeMap<&'static str, &'static str>,
    fact: &str,
) -> bool {
    if seen.get(fact) == Some(&CHECKING) {
        seen.remove(fact);
        return true;
    }
    false
}

fn seen() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<&'static str, &'static str>>
{
    SEEN.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// `fact` is `now`: journalled when it changed. Blocking (a store write): off the runtime.
pub fn noticed(fact: &'static str, now: &'static str) {
    // 預覽試跑 (3e53b REVIEW-pvtry59 L2): a GET that looks journals nothing while dry, and keeps
    // no "seen" either, so a change is journalled once the switch is off
    let guide_while_dry = crate::dryrun::on();
    if guide_while_dry {
        return;
    }
    let changed_now = differs(&mut seen(), fact, now);
    if changed_now {
        changed(fact, now);
    }
}

/// [`noticed`], journalled in `store` (the caller's own aibd: tests start several in one process).
pub fn noticed_in(store: &aib_store::Store, fact: &'static str, now: &'static str) {
    let changed_now = differs(&mut seen(), fact, now);
    if changed_now {
        changed_in(store, fact, now);
    }
}

/// A check of `fact` that the guide answered `checking` for has ended with `now`. Blocking.
pub fn checked(fact: &str, now: &str) {
    let checked_while_dry = crate::dryrun::on();
    if checked_while_dry {
        return;
    }
    let ended = settled(&mut seen(), fact);
    if ended {
        changed(fact, now);
    }
}

/// The [`CHANGED`] event of `{fact, now}`.
pub fn changed_event(fact: &str, now: &str) -> Option<aib_store::NewEvent> {
    let id = crate::sessions::new_id("ev_").ok()?;
    Some(aib_store::NewEvent {
        event_id: id.clone(),
        aggregate_type: "guide".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: CHANGED.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload: json!({"fact": fact, "now": now}),
    })
}

/// Journal `{fact, now}` in the store of the aibd that runs (the store wakes every open event
/// stream). Blocking. Where the caller has its own aibd's store, [`changed_in`] (tests start
/// several aibd in one process: the hooked one may be another's).
pub fn changed(fact: &str, now: &str) {
    let store = STORE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    if let Some(store) = store {
        changed_in(&store, fact, now);
    }
}

/// Journal `{fact, now}` in `store`. Blocking.
pub fn changed_in(store: &aib_store::Store, fact: &str, now: &str) {
    let Some(ev) = changed_event(fact, now) else {
        return;
    };
    if store.append(vec![ev]).is_err() {
        tracing::warn!(fact, "guide: a change is not journalled");
    }
}

pub fn hide_path(data: &Path) -> PathBuf {
    data.join(DIR).join(HIDE_FILE)
}

/// "Don't remind me again": no record ⇒ off; a record not of its shape, or a link at the
/// folder or the file ⇒ `None` (can't tell).
pub fn read_hide(data: &Path) -> Option<bool> {
    let not_there = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    match std::fs::symlink_metadata(data.join(DIR)) {
        Err(e) if not_there(&e) => return Some(false),
        Ok(m) if m.is_dir() => {}
        _ => return None,
    }
    let p = hide_path(data);
    let m = match std::fs::symlink_metadata(&p) {
        Err(e) if not_there(&e) => return Some(false),
        Err(_) => return None,
        Ok(m) => m,
    };
    if !m.is_file() || m.len() > MAX_RECORD {
        return None;
    }
    let v: Value = serde_json::from_slice(&std::fs::read(&p).ok()?).ok()?;
    is_time(v.get("at")?.as_str()?).then_some(())?;
    v.get("hide")?.as_bool()
}

/// Write "don't remind me again" (`hide`) or take it back, replacing what was there. A folder
/// or a record that is not a plain one is not written over.
pub fn write_hide(data: &Path, at: &str, hide: bool) -> Result<(), &'static str> {
    let dir = data.join(DIR);
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Err("guide_source_error"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir_all(&dir).map_err(|_| "guide_write_failed")?
        }
        Err(_) => return Err("guide_source_error"),
    }
    let p = hide_path(data);
    if let Ok(m) = std::fs::symlink_metadata(&p) {
        if !m.is_file() {
            return Err("guide_source_error");
        }
    }
    let tmp = dir.join(format!(".{HIDE_FILE}.{}", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let text = json!({"at": at, "hide": hide}).to_string();
    crate::session_policy_setup::write_new(&tmp, text.as_bytes())
        .and_then(|()| std::fs::rename(&tmp, &p))
        .map_err(|_| {
            let _ = std::fs::remove_file(&tmp);
            "guide_write_failed"
        })
}

pub fn record_path(data: &Path) -> PathBuf {
    data.join(DIR).join(FILE)
}

/// The record as it is now. The folder and the file must be what they look like: a link at
/// either is not a record.
pub fn read_record(data: &Path) -> Record {
    let not_there = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    match std::fs::symlink_metadata(data.join(DIR)) {
        Err(e) if not_there(&e) => return Record::None,
        Ok(m) if m.file_type().is_dir() => {}
        _ => return Record::Unreadable,
    }
    let p = record_path(data);
    let m = match std::fs::symlink_metadata(&p) {
        Err(e) if not_there(&e) => return Record::None,
        Err(_) => return Record::Unreadable,
        Ok(m) => m,
    };
    if !m.file_type().is_file() || m.len() > MAX_RECORD {
        return Record::Unreadable;
    }
    std::fs::read(&p)
        .ok()
        .and_then(|b| parse_record(&b))
        .unwrap_or(Record::Unreadable)
}

/// `{at, source}`: an RFC 3339 time aibd took, and `opened` (the page's act) or `existing`
/// (the start-up check).
pub fn parse_record(b: &[u8]) -> Option<Record> {
    let v: Value = serde_json::from_slice(b).ok()?;
    let at = v.get("at")?.as_str()?;
    let source = v.get("source")?.as_str()?;
    (is_time(at) && matches!(source, "opened" | "existing")).then(|| Record::Done {
        at: at.to_owned(),
        source: source.to_owned(),
    })
}

fn is_time(s: &str) -> bool {
    (20..=35).contains(&s.len())
        && s.as_bytes()[0].is_ascii_digit()
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b"-:.TZ+".contains(&b))
}

/// Write the record once. A record already there is never replaced (knife i): it is
/// returned as it is, with `false`. A folder that is not a plain folder is not written into.
pub fn write_once(data: &Path, at: &str, source: &str) -> Result<(Record, bool), &'static str> {
    if let Ok(m) = std::fs::symlink_metadata(data.join(DIR)) {
        if !m.file_type().is_dir() {
            return Err("guide_source_error");
        }
    }
    let text = json!({"at": at, "source": source}).to_string();
    match crate::session_policy_setup::write_new(&record_path(data), text.as_bytes()) {
        Ok(()) => Ok((
            Record::Done {
                at: at.to_owned(),
                source: source.to_owned(),
            },
            true,
        )),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => match read_record(data) {
            r @ Record::Done { .. } => Ok((r, false)),
            _ => Err("guide_source_error"),
        },
        Err(_) => Err("guide_write_failed"),
    }
}

/// At aibd's start, once: someone who used AIB before this guide existed is not walked
/// through it again. No record, and a seat has spoken ⇒ the record, as `existing` (knife k: not
/// when no seat has). A new user who finishes the first five steps while aibd runs is not
/// caught by this; they press the last step.
pub fn start_check(data: &Path, spoken: Option<bool>, now: &str) -> Option<Record> {
    if read_record(data) != Record::None || spoken != Some(true) {
        return None;
    }
    match write_once(data, now, "existing") {
        Ok((r, true)) => Some(r),
        _ => None,
    }
}

/// Run [`start_check`] off the runtime and journal a write.
pub fn at_start(st: AppState) {
    tokio::spawn(async move {
        let data = crate::registry::data_of(&st);
        let store = st.store.clone();
        let wrote = tokio::task::spawn_blocking(move || {
            start_check(&data, spoken(&store), &crate::sessions::now_rfc3339())
        })
        .await;
        if let Ok(Some(Record::Done { source, .. })) = wrote {
            journal(&st, &source).await;
        }
    });
}

async fn journal(st: &AppState, source: &str) {
    let Ok(id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let ev = aib_store::NewEvent {
        event_id: id.clone(),
        aggregate_type: "guide".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: EVENT.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload: json!({"source": source}),
    };
    let store = st.store.clone();
    if !matches!(
        tokio::task::spawn_blocking(move || {
            let r = store.append(vec![ev]);
            changed_in(&store, "record", "done");
            r
        })
        .await,
        Ok(Ok(_))
    ) {
        tracing::warn!("guide: the record is written, its journal event is not");
    }
}

/// act `guide_hide` `{hide: bool}`, a confirmed page: "don't remind me again" on or off (§三
/// Q5). No fingerprint: a preference, and it puts away the tutorial only (L13).
pub async fn hide_act(st: &AppState, body: Value) -> Response {
    let hide = match body.as_object() {
        Some(o) if o.keys().all(|k| k == "type" || k == "hide") => {
            o.get("hide").and_then(Value::as_bool)
        }
        _ => None,
    };
    let Some(hide) = hide else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "guide_bad_request",
            "hide: true or false, nothing else",
        );
    };
    let data = crate::registry::data_of(st);
    let at = crate::sessions::now_rfc3339();
    let at2 = at.clone();
    let store = st.store.clone();
    let wrote = tokio::task::spawn_blocking(move || {
        write_hide(&data, &at2, hide)?;
        changed_in(&store, "record", if hide { "hidden" } else { "shown" });
        Ok::<(), &'static str>(())
    })
    .await;
    match wrote {
        Ok(Ok(())) => (
            StatusCode::OK,
            Json(json!({"ok": true, "hide": hide, "at": at})),
        )
            .into_response(),
        Ok(Err(code)) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            code,
            "the guide record cannot be read or written",
        ),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "guide write failed",
        ),
    }
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({"code": code, "reason": code, "message": message,
                    "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

/// `GET /api/v1/guide`, behind the token as every route but the public ones: no token is 401
/// (the page then shows the first two steps itself, as [`unpaired_body`] has them). A page
/// credential not confirmed yet gets [`unpaired_body`]; a confirmed page (or the start-up
/// token) the facts.
pub async fn get(State(st): State<AppState>, Extension(c): Extension<Caller>) -> Response {
    let paired = match &c {
        Caller::StartupToken => true,
        Caller::Page(p) => p.confirmed,
        Caller::Anonymous | Caller::Seat(_) => false,
    };
    if !paired {
        return Json(unpaired_body()).into_response();
    }
    let data = crate::registry::data_of(&st);
    let store = st.store.clone();
    let messages = st.messages.clone();
    let programs: Vec<String> = st
        .policy()
        .programs
        .iter()
        .map(|p| p.name.clone())
        .collect();
    match tokio::task::spawn_blocking(move || gather(&data, &store, &messages, &programs)).await {
        Ok(f) => Json(body(&f)).into_response(),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "guide read failed",
        ),
    }
}

/// act `guide_done` (r3 / r3b), a confirmed page: no value is taken from the page, the time
/// is aibd's (knife h). Before a seat has spoken ⇒ 409 `guide_not_ready`, nothing written.
/// Once written, every later press answers the same record.
pub async fn done_act(st: &AppState, body: Value) -> Response {
    match body.as_object() {
        Some(o) if o.keys().all(|k| k == "type") => {}
        _ => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "guide_bad_request",
                "only type: the time is aibd's own",
            )
        }
    }
    let data = crate::registry::data_of(st);
    let store = st.store.clone();
    let done = tokio::task::spawn_blocking(move || match read_record(&data) {
        Record::Done { at, source } => Ok((at, source, false)),
        Record::Unreadable => Err("guide_source_error"),
        Record::None => {
            if spoken(&store) != Some(true) {
                return Err("guide_not_ready");
            }
            match write_once(&data, &crate::sessions::now_rfc3339(), "opened")? {
                (Record::Done { at, source }, fresh) => Ok((at, source, fresh)),
                _ => Err("guide_source_error"),
            }
        }
    })
    .await;
    match done {
        Ok(Ok((at, source, fresh))) => {
            if fresh {
                journal(st, &source).await;
            }
            (
                StatusCode::OK,
                Json(json!({"ok": true, "at": at, "source": source})),
            )
                .into_response()
        }
        Ok(Err("guide_not_ready")) => refuse(
            StatusCode::CONFLICT,
            "guide_not_ready",
            "a seat has not answered yet",
        ),
        Ok(Err(code)) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            code,
            "the guide record cannot be read or written",
        ),
        Err(_) => refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "guide write failed",
        ),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn facts() -> Facts {
        Facts {
            claude: "ok",
            allow: "ok",
            first: Some(true),
            open: false,
            record: Record::Done {
                at: "2026-11-26T05:00:00.000Z".into(),
                source: "opened".into(),
            },
            hosts: Some(false),
            reach: (Some(false), "after_add", None, None),
            handoff: (Some(false), "no_container", None),
            site: (Some(false), "no_server", None),
            site_url: None,
            site_code: None,
            hidden: Some(false),
            alerts: Vec::new(),
        }
    }

    fn steps(v: &Value, project: usize) -> Vec<Value> {
        v["projects"][project]["steps"].as_array().unwrap().clone()
    }

    fn of<'a>(steps: &'a [Value], id: &str) -> &'a Value {
        steps.iter().find(|s| s["id"] == id).unwrap()
    }

    /// knives c / f: before pairing only health and pair carry a state; every other step of
    /// both lists is `locked`, with no `done` and no `next_act`
    #[test]
    fn before_pairing_only_health_and_pair_say_anything() {
        let v = unpaired_body();
        let s = steps(&v, 0);
        let ids: Vec<&str> = s.iter().map(|x| x["id"].as_str().unwrap()).collect();
        assert_eq!(ids, START, "reason: start_order");
        assert_eq!(of(&s, "health")["done"], true);
        assert_eq!(of(&s, "pair")["done"], false);
        assert_eq!(of(&s, "pair")["why"], "not_paired");
        assert_eq!(of(&s, "pair")["next_act"], "pair");
        for x in s.iter().skip(2).chain(steps(&v, 1).iter()) {
            assert_eq!(x["why"], "locked", "reason: unpaired_not_locked {x}");
            assert!(x.get("done").is_none(), "reason: unpaired_done_leaked {x}");
            assert!(
                x.get("next_act").is_none(),
                "reason: unpaired_next_leaked {x}"
            );
        }
        assert_eq!(v["panel_lit"], false);
        assert_eq!(v["done_at"], Value::Null);
        assert_eq!(v["projects"][1]["lit"], false);
    }

    /// knife d: every step's done follows its fact, nothing is fixed
    #[test]
    fn each_step_follows_what_was_read() {
        let v = body(&facts());
        let s = steps(&v, 0);
        for id in START {
            assert_eq!(of(&s, id)["done"], true, "reason: all_done {id}");
            assert!(of(&s, id).get("next_act").is_none(), "{id}");
        }
        assert_eq!(v["panel_lit"], true);
        assert_eq!(v["done_at"], "2026-11-26T05:00:00.000Z");
        assert_eq!(v["projects"][1]["lit"], true, "reason: hosts_lit");

        let mut f = facts();
        f.claude = "not_logged_in";
        let s = steps(&body(&f), 0);
        assert_eq!(of(&s, "claude")["done"], false, "reason: claude_fixed");
        assert_eq!(of(&s, "claude")["next_act"], "provider_relogin");
        f.claude = "not_found";
        assert_eq!(
            of(&steps(&body(&f), 0), "claude")["next_act"],
            "provider_install"
        );

        let mut f = facts();
        f.allow = "no_claude";
        let v = body(&f);
        let s = steps(&v, 0);
        assert_eq!(of(&s, "allow")["done"], false, "reason: allow_fixed");
        assert_eq!(of(&s, "allow")["next_act"], "session_policy_init");
        // f163c 12: a step that stops holding later does not darken the panel
        assert_eq!(v["panel_lit"], true, "reason: panel_follows_steps");
        assert_eq!(v["projects"][1]["lit"], false);

        let mut f = facts();
        f.first = None;
        let s = steps(&body(&f), 0);
        assert_eq!(
            of(&s, "first")["done"],
            Value::Null,
            "reason: unknown_first_decided"
        );
        assert_eq!(of(&s, "first")["why"], "source_error");
        assert!(
            of(&s, "first").get("next_act").is_none(),
            "reason: unknown_first_has_a_button"
        );
    }

    /// GO4 / GO5 (3e53b; DECISION-guide-nonblocking §二 3): a claude being checked, a store or
    /// a host list that cannot say, is never shown done and carries no button; the panel and
    /// the second list stay dark on it
    #[test]
    fn a_fact_not_known_yet_is_neither_done_nor_a_button() {
        let mut f = facts();
        f.claude = CHECKING;
        let v = body(&f);
        let s = steps(&v, 0);
        assert_eq!(
            of(&s, "claude")["done"],
            Value::Null,
            "reason: checking_passed"
        );
        assert_eq!(of(&s, "claude")["why"], "checking");
        assert!(
            of(&s, "claude").get("next_act").is_none(),
            "reason: checking_has_a_button"
        );
        assert_eq!(v["projects"][1]["lit"], false, "reason: checking_lit_hosts");
        let mut f = facts();
        f.hosts = None;
        let s = steps(&body(&f), 1);
        assert_eq!(of(&s, "host_add")["done"], Value::Null);
        assert!(
            of(&s, "host_add").get("next_act").is_none(),
            "reason: unknown_hosts_has_a_button"
        );
    }

    /// r2 / r3: the last step waits for the first answer, then for the press
    #[test]
    fn the_tour_step_waits_for_a_seat_then_for_the_press() {
        let mut f = facts();
        f.record = Record::None;
        f.first = Some(false);
        let s = steps(&body(&f), 0);
        assert_eq!(of(&s, "tour")["why"], "after_first");
        assert!(of(&s, "tour").get("next_act").is_none());
        f.first = Some(true);
        let v = body(&f);
        let s = steps(&v, 0);
        assert_eq!(of(&s, "tour")["why"], "not_yet");
        assert_eq!(of(&s, "tour")["next_act"], "open_partner_panel");
        assert_eq!(v["panel_lit"], false);
        assert_eq!(v["done_at"], Value::Null);
    }

    /// 001c4 12-11: a seat's session whose lines are in segment files (no line events) has
    /// spoken once its first segment is there; a session without a seat, and a seat's session
    /// with none, have not.
    #[test]
    fn a_seat_whose_lines_are_in_segments_has_spoken() {
        use aib_store::{NewEvent, Seat, SessionRow};
        let d = tempfile::tempdir().unwrap();
        let store =
            std::sync::Arc::new(aib_store::Store::open(&d.path().join("aibd.sqlite")).unwrap());
        let at = "2026-12-11T00:00:00.000Z";
        let ev = |agg: &str, kind: &str, ty: &str| NewEvent {
            event_id: format!("ev_{agg}_{kind}"),
            aggregate_type: ty.into(),
            aggregate_id: agg.into(),
            sequence: 1,
            event_type: kind.into(),
            correlation_id: None,
            occurred_at: at.into(),
            payload: serde_json::json!({}),
        };
        store
            .create_seat(
                Seat {
                    seat_id: "seat_a".into(),
                    name: "seat_a".into(),
                    state: "CREATED".into(),
                    revision: 1,
                    created_at: at.into(),
                    updated_at: at.into(),
                },
                ev("seat_a", "seat.created", "seat"),
                None,
                201,
                serde_json::json!({}),
            )
            .unwrap();
        let row = |id: &str, seat: Option<&str>| SessionRow {
            session_id: id.into(),
            seat_id: seat.map(str::to_string),
            pid: 4242,
            argv0: Some("sh".into()),
            argc: 3,
            state: "running".into(),
            holds_slot: seat.is_some(),
            started_at: at.into(),
            ended_at: None,
            ended_by: None,
            exit_code: None,
            signal: None,
            stop_status: None,
            stop_reason: None,
            updated_at: at.into(),
        };
        let free = || -> crate::output_seg::FreeFn {
            Box::new(|_: &std::path::Path| Some(100 * 1024 * 1024 * 1024))
        };
        let line = serde_json::json!({"stream": "stdout", "line": "hi", "cut": false});
        // a session the preview.2 route started (no seat) wrote a line: not a seat
        let route = "s_0000000000000001";
        store
            .session_event(row(route, None), ev(route, "session.started", "session"))
            .unwrap();
        let mut w = crate::output_seg::Writer::with_free(
            store.clone(),
            route,
            crate::output_seg::root(&store).join(route),
            free(),
        );
        w.append("session.output", line.clone());
        assert_eq!(spoken(&store), Some(false), "reason: route_session_counted");
        // a seat's session, still silent
        let sid = "s_0123456789abcdef";
        store
            .session_event(
                row(sid, Some("seat_a")),
                ev(sid, "session.started", "session"),
            )
            .unwrap();
        assert_eq!(spoken(&store), Some(false), "reason: silent_seat_counted");
        let mut w = crate::output_seg::Writer::with_free(
            store.clone(),
            sid,
            crate::output_seg::root(&store).join(sid),
            free(),
        );
        w.append("session.output", line);
        assert_eq!(spoken(&store), Some(true), "reason: segment_line_not_seen");
    }

    /// r7 (fc7f9 B1): a seat open and silent ⇒ focus_chat; spoken or failed ⇒ as before
    #[test]
    fn an_open_seat_that_has_not_spoken_points_at_the_chat() {
        let mut f = facts();
        f.record = Record::None;
        f.first = Some(false);
        let s = steps(&body(&f), 0);
        assert_eq!(of(&s, "first")["why"], "none_yet");
        assert_eq!(of(&s, "first")["next_act"], "start_claude");
        f.open = true;
        let s = steps(&body(&f), 0);
        assert_eq!(of(&s, "first")["why"], "seat_open");
        assert_eq!(of(&s, "first")["next_act"], "focus_chat");
        assert_eq!(of(&s, "first")["done"], false);
        f.first = None;
        let s = steps(&body(&f), 0);
        assert_eq!(of(&s, "first")["why"], "source_error");
        f.first = Some(true);
        let s = steps(&body(&f), 0);
        assert_eq!(of(&s, "first")["why"], "ok");
        assert!(of(&s, "first").get("next_act").is_none());
    }

    /// knife l (r3a): a record that cannot be read leaves the panel lit when a seat has spoken
    #[test]
    fn an_unreadable_record_keeps_an_old_users_panel_lit() {
        let mut f = facts();
        f.record = Record::Unreadable;
        let v = body(&f);
        assert_eq!(v["panel_lit"], true, "reason: broken_record_dark");
        assert_eq!(v["done_at"], Value::Null);
        let s = steps(&v, 0);
        assert_eq!(of(&s, "tour")["done"], Value::Null);
        assert_eq!(of(&s, "tour")["why"], "source_error");
        f.first = Some(false);
        assert_eq!(body(&f)["panel_lit"], false);
    }

    /// B2 (IFACE-host-reach r0): the host_reach step is what the last check kept, as the shared
    /// fixtures say it; the time of the last reach is the body's `reach_at`
    #[test]
    fn host_reach_is_what_the_last_check_kept() {
        let fx: Value =
            serde_json::from_str(include_str!("host_reach.fixtures.json")).expect("json");
        let mut f = facts();
        f.hosts = Some(true);
        f.reach = (Some(true), "ok", None, Some(1_795_870_000));
        let v = body(&f);
        assert_eq!(of(&steps(&v, 1), "host_reach"), &fx["guide_step_done"]);
        assert_eq!(v["reach_at"], fx["guide_reach_at"]);
        f.reach = (Some(false), "not_yet", Some("check_reach"), None);
        let v = body(&f);
        assert_eq!(
            of(&steps(&v, 1), "host_reach"),
            &fx["guide_step_not_yet"],
            "reason: reach_not_read"
        );
        assert_eq!(v["reach_at"], Value::Null);
    }

    /// knife o (r4b): host_add and host_reach are read; the last two are never done in this
    /// version
    #[test]
    fn only_host_add_is_read_in_the_second_list() {
        let mut f = facts();
        let s = steps(&body(&f), 1);
        let ids: Vec<&str> = s.iter().map(|x| x["id"].as_str().unwrap()).collect();
        assert_eq!(ids, HOSTS);
        assert_eq!(of(&s, "host_add")["done"], false);
        assert_eq!(of(&s, "host_add")["why"], "none");
        assert_eq!(of(&s, "host_add")["next_act"], "add_server");
        f.hosts = Some(true);
        let s = steps(&body(&f), 1);
        assert_eq!(of(&s, "host_add")["done"], true, "reason: host_add_fixed");
        // B3 / B4: the last two follow what site_receipt read, word for word
        assert_eq!(
            of(&s, "host_handoff")["done"],
            false,
            "reason: handoff_fixed"
        );
        assert_eq!(of(&s, "host_handoff")["why"], "no_container");
        assert_eq!(of(&s, "site_first")["why"], "no_server");
        assert!(of(&s, "site_first").get("next_act").is_none());
        f.handoff = (Some(true), "ok", None);
        f.site = (Some(false), "not_registered", Some("site_first_register"));
        let v = body(&f);
        let s = steps(&v, 1);
        assert_eq!(
            of(&s, "host_handoff")["done"],
            true,
            "reason: handoff_not_read"
        );
        assert_eq!(of(&s, "site_first")["next_act"], "site_first_register");
        assert_eq!(v["site_url"], Value::Null);
        assert_eq!(v["site_code"], Value::Null);
        f.site_code = Some("s-abc123".into());
        assert_eq!(
            body(&f)["site_code"],
            "s-abc123",
            "reason: site_code_not_passed"
        );
        f.site_code = None;
        f.site = (Some(true), "ok", None);
        f.site_url = Some("https://site-a.example.test".into());
        let v = body(&f);
        assert_eq!(
            of(&steps(&v, 1), "site_first")["done"],
            true,
            "reason: site_not_read"
        );
        assert_eq!(v["site_url"], "https://site-a.example.test");
        f.hosts = None;
        assert_eq!(of(&steps(&body(&f), 1), "host_add")["why"], "source_error");
        assert_eq!(of(&steps(&body(&f), 1), "host_add")["done"], Value::Null);
    }

    /// knife e / q: every word the answer carries is one of this file's
    #[test]
    fn every_why_is_a_fixed_word() {
        const WORDS: &[&str] = &[
            "ok",
            "paired",
            "not_paired",
            "locked",
            "not_found",
            "npm_only",
            "not_logged_in",
            "no_policy",
            "no_claude",
            "none_yet",
            "seat_open",
            "source_error",
            "not_yet",
            "after_first",
            "after_add",
            "none",
            "next_version",
            "checking",
            "no_container",
            "no_seat",
            "no_server",
            "no_receipt",
            "not_registered",
            "not_yet_windows",
        ];
        let mut all = vec![unpaired_body()];
        for claude in ["ok", "not_found", "npm_only", "not_logged_in", CHECKING] {
            for record in [Record::None, Record::Unreadable, facts().record] {
                for hosts in [Some(true), Some(false), None] {
                    all.push(body(&Facts {
                        claude,
                        allow: "no_policy",
                        first: None,
                        open: false,
                        record: record.clone(),
                        hosts,
                        reach: (None, "source_error", None, None),
                        handoff: (None, "source_error", None),
                        site: (None, "source_error", None),
                        site_url: None,
                        site_code: None,
                        hidden: None,
                        alerts: Vec::new(),
                    }));
                }
            }
        }
        for v in &all {
            for p in 0..2 {
                for s in steps(v, p) {
                    let w = s["why"].as_str().unwrap();
                    assert!(WORDS.contains(&w), "reason: why_not_fixed {w}");
                    assert_eq!(
                        s.as_object().unwrap().len(),
                        s.as_object()
                            .unwrap()
                            .keys()
                            .filter(|k| ["id", "done", "why", "next_act"].contains(&k.as_str()))
                            .count(),
                        "reason: extra_field {s}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_words_of_claude_and_allow() {
        assert_eq!(claude_word(LookKind::Native, || true), "ok");
        assert_eq!(claude_word(LookKind::Native, || false), "not_logged_in");
        assert_eq!(claude_word(LookKind::Npm, || true), "npm_only");
        assert_eq!(claude_word(LookKind::Script, || true), "not_found");
        assert_eq!(claude_word(LookKind::NotFound, || true), "not_found");
        assert_eq!(allow_word(&[]), "no_policy");
        assert_eq!(allow_word(&["codex".into()]), "no_claude");
        assert_eq!(allow_word(&["codex".into(), "claude".into()]), "ok");
    }

    /// knife i: the record is written once; a second write answers the first
    #[test]
    fn the_record_is_written_once_and_read_back() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read_record(d.path()), Record::None);
        let (r, fresh) = write_once(d.path(), "2026-11-26T05:00:00.000Z", "opened").unwrap();
        assert!(fresh);
        assert_eq!(read_record(d.path()), r);
        let (again, fresh) = write_once(d.path(), "2026-11-26T06:00:00.000Z", "existing").unwrap();
        assert!(!fresh, "reason: second_write_fresh");
        assert_eq!(again, r, "reason: second_write_replaced");
        assert_eq!(read_record(d.path()), r, "reason: record_overwritten");
    }

    #[test]
    fn a_record_of_another_shape_is_unreadable() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join(DIR)).unwrap();
        for bad in [
            &b"not json"[..],
            br#"{"at":"2026-11-26T05:00:00Z","source":"page"}"#,
            br#"{"at":"/Users/x","source":"opened"}"#,
            br#"{"source":"opened"}"#,
        ] {
            std::fs::write(record_path(d.path()), bad).unwrap();
            assert_eq!(read_record(d.path()), Record::Unreadable, "{bad:?}");
        }
        std::fs::write(
            record_path(d.path()),
            br#"{"at":"2026-11-26T05:00:00Z","source":"existing"}"#,
        )
        .unwrap();
        assert!(matches!(read_record(d.path()), Record::Done { .. }));
        // a record that cannot be read is never replaced by a write
        std::fs::write(record_path(d.path()), b"broken").unwrap();
        assert_eq!(
            write_once(d.path(), "2026-11-26T05:00:00.000Z", "opened"),
            Err("guide_source_error")
        );
        assert_eq!(std::fs::read(record_path(d.path())).unwrap(), b"broken");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_or_record_is_not_a_record_and_not_written_through() {
        let d = tempfile::tempdir().unwrap();
        let elsewhere = d.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        let data = d.path().join("data");
        std::fs::create_dir(&data).unwrap();
        std::os::unix::fs::symlink(&elsewhere, data.join(DIR)).unwrap();
        assert_eq!(read_record(&data), Record::Unreadable);
        assert_eq!(
            write_once(&data, "2026-11-26T05:00:00.000Z", "opened"),
            Err("guide_source_error"),
            "reason: wrote_through_link"
        );
        assert!(!elsewhere.join(FILE).exists());
        std::fs::remove_file(data.join(DIR)).unwrap();
        std::fs::create_dir(data.join(DIR)).unwrap();
        let target = elsewhere.join("rec");
        std::fs::write(
            &target,
            br#"{"at":"2026-11-26T05:00:00Z","source":"opened"}"#,
        )
        .unwrap();
        std::os::unix::fs::symlink(&target, record_path(&data)).unwrap();
        assert_eq!(read_record(&data), Record::Unreadable, "reason: link_read");
    }

    /// knife k: the start-up check writes only when a seat has spoken and nothing is there
    #[test]
    fn the_start_check_writes_only_for_someone_who_used_aib_before() {
        let d = tempfile::tempdir().unwrap();
        let now = "2026-11-26T05:00:00.000Z";
        assert_eq!(start_check(d.path(), Some(false), now), None);
        assert_eq!(start_check(d.path(), None, now), None);
        assert_eq!(
            read_record(d.path()),
            Record::None,
            "reason: start_wrote_new_user"
        );
        let r = start_check(d.path(), Some(true), now).unwrap();
        assert_eq!(
            r,
            Record::Done {
                at: now.into(),
                source: "existing".into()
            }
        );
        assert_eq!(
            start_check(d.path(), Some(true), "2026-11-27T05:00:00.000Z"),
            None
        );
        assert_eq!(read_record(d.path()), r);
    }

    /// knife m: the host step reads aibd's pinned list, never the user's own file
    #[test]
    fn host_add_reads_the_pinned_list_only() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(pinned(d.path()), Some(false));
        let t = d.path().join(crate::trusted_hosts::DIR);
        std::fs::create_dir(&t).unwrap();
        std::fs::write(t.join(crate::trusted_hosts::FILE), b"{").unwrap();
        assert_eq!(pinned(d.path()), None, "reason: broken_list_read");
    }

    /// knives n / p: the code behind the GET runs nothing and connects nowhere
    #[test]
    fn the_guide_starts_nothing_and_connects_nowhere() {
        let src = include_str!("guide.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        for bad in [
            "Command::new",
            "host_ssh",
            "TcpStream",
            "crate::hosts::",
            "probe(",
        ] {
            assert!(!code.contains(bad), "reason: guide_runs {bad}");
        }
    }

    /// knife a: nothing outside this module, its route and its act reads it
    #[test]
    fn no_gate_reads_the_guide() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut hits = Vec::new();
        let mut told = Vec::new();
        let mut stack = vec![src];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") || p.ends_with("guide.rs") {
                    continue;
                }
                let t = std::fs::read_to_string(&p).unwrap();
                for (n, line) in t.lines().enumerate() {
                    // §七 4: telling the guide a fact changed (it answers nothing) is not reading it;
                    // noticed_in is noticed into a given store (seats.rs, 6770f 634c: the opening
                    // aibd's own), still a tell
                    let tells = line.matches("guide::").count() == 1
                        && (line.contains("crate::guide::noticed(")
                            || line.contains("crate::guide::noticed_in(")
                            || line.contains("crate::guide::checked("));
                    if tells {
                        told.push(p.file_name().unwrap().to_string_lossy().into_owned());
                        continue;
                    }
                    if line.contains("guide::") || line.contains("guide/done") {
                        hits.push(format!(
                            "{}:{}: {}",
                            p.file_name().unwrap().to_string_lossy(),
                            n + 1,
                            line.trim()
                        ));
                    }
                }
            }
        }
        // the route, the act's arm and its list entry, and the start-up call only
        let allowed = ["api.rs", "seat_input.rs", "server.rs"];
        let bad: Vec<&String> = hits
            .iter()
            .filter(|h| !allowed.iter().any(|a| h.starts_with(&format!("{a}:"))))
            .collect();
        assert!(bad.is_empty(), "reason: guide_read_elsewhere {bad:?}");
        // api.rs 1, seat_input.rs 4 (two list entries, two arms), server.rs 2 (start-up, hook)
        assert!(hits.len() <= 7, "reason: guide_used_more {hits:?}");
        // the facts it is told: a seat open's outcome, claude's login, a signature check that
        // starts (`checking`, N4) and ends
        told.sort();
        assert_eq!(
            told,
            [
                "seats.rs",
                "session_policy_setup.rs",
                "session_policy_setup.rs",
                "workspace.rs"
            ],
            "reason: guide_told_elsewhere"
        );
        // and what tells it answers nothing back
        let me = include_str!("guide.rs");
        assert!(me.contains("pub fn noticed(fact: &'static str, now: &'static str) {\n"));
        assert!(me.contains("pub fn checked(fact: &str, now: &str) {\n"));
    }

    /// §七 4 (ebab8 11-28 10:23): a fact is journalled when it changes, never at its first
    /// sight, never when it is the same again; a `checking` that ends is a change, and the read
    /// after it starts again from a first sight
    #[test]
    fn a_fact_is_journalled_when_it_changes_and_a_check_that_ends_is_a_change() {
        let mut seen = std::collections::BTreeMap::new();
        assert!(
            !differs(&mut seen, "login", "logged_in"),
            "reason: first_sight_is_change"
        );
        assert!(
            !differs(&mut seen, "login", "logged_in"),
            "reason: same_is_change"
        );
        assert!(
            differs(&mut seen, "login", "logged_out"),
            "reason: change_missed"
        );
        assert!(
            !differs(&mut seen, "seat", "open_ok"),
            "reason: facts_mixed"
        );
        assert!(
            differs(&mut seen, "seat", "open_failed"),
            "reason: change_missed"
        );
        assert!(!settled(&mut seen, "claude"), "reason: settled_unseen");
        assert!(!differs(&mut seen, "claude", CHECKING));
        assert!(settled(&mut seen, "claude"), "reason: check_end_missed");
        assert!(!settled(&mut seen, "claude"), "reason: settled_twice");
        assert!(
            !differs(&mut seen, "claude", "ok"),
            "reason: not_first_sight_after_check"
        );
        assert!(
            differs(&mut seen, "claude", CHECKING),
            "reason: change_missed"
        );
        let ev = changed_event("record", "hidden").unwrap();
        assert_eq!(ev.event_type, "guide.changed");
        assert_eq!(ev.aggregate_type, "guide");
        assert_eq!(ev.payload, json!({"fact": "record", "now": "hidden"}));
        assert_eq!(crate::seats::open_word(StatusCode::CREATED), "open_ok");
        assert_eq!(crate::seats::open_word(StatusCode::CONFLICT), "open_failed");
        assert_eq!(FACTS, ["seat", "login", "claude", "record"]);
    }

    /// N4 (f163c REVIEW-chain 1b78): the guide is said `checking` before the background check
    /// starts, so a check that ends at once still finds `checking` and journals its end; and the
    /// end found after `checking` is a change
    #[test]
    fn checking_is_noted_before_the_check_starts() {
        let src = include_str!("session_policy_setup.rs").replace("\r\n", "\n");
        let code = src.split("\nmod tests {").next().unwrap();
        let noted = code
            .find("    crate::guide::noticed(name, \"checking\");")
            .expect("reason: checking_not_noted");
        let started = code
            .find("    let _ = start_once(&LOOKING, move || {")
            .expect("start");
        assert!(noted < started, "reason: check_started_before_checking");
        assert_eq!(CHECKING, "checking", "reason: checking_word_drifted");
        let mut seen = std::collections::BTreeMap::new();
        assert!(!differs(&mut seen, "claude", CHECKING));
        assert!(settled(&mut seen, "claude"), "reason: quick_end_missed");
    }

    /// §七 4: each fact the guide reads journals its change where it is learned
    #[test]
    fn each_fact_the_guide_reads_journals_its_change_where_it_is_learned() {
        let code = |src: &'static str| {
            src.replace("\r\n", "\n")
                .split("\nmod tests {")
                .next()
                .unwrap()
                .to_owned()
        };
        let me = code(include_str!("guide.rs"));
        for (src, want) in [
            (code(include_str!("session_policy_setup.rs")), "crate::guide::checked(name, ended_word(l.kind, look_quick(name, &dirs).is_some()));"),
            (code(include_str!("workspace.rs")), "crate::guide::noticed(\"login\", if yes { \"logged_in\" } else { \"logged_out\" });"),
            (code(include_str!("seats.rs")), "crate::guide::noticed_in(&store, \"seat\", now)"),
            (code(include_str!("seats.rs")), "let r = open_checked_inner(st, req, key, opened_by).await;"),
            (code(include_str!("server.rs")), "crate::guide::install(state.store.clone());"),
            (code(include_str!("seat_input.rs")), "Some(crate::guide::HIDE_ACT) => return crate::guide::hide_act(&st, body).await,"),
            (me.clone(), "    noticed(\"claude\", claude);"),
            (me.clone(), "            changed_in(&store, \"record\", \"done\");"),
            (me.clone(), "        changed_in(&store, \"record\", if hide { \"hidden\" } else { \"shown\" });"),
            (me.clone(), "    let store = st.store.clone();\n    let wrote = tokio::task::spawn_blocking(move || {\n        write_hide("),
        ] {
            assert!(src.contains(want), "reason: change_not_journalled {want}");
        }
    }

    /// §三 Q5 / L13 / GO6 (3e53b): "don't remind me again" is a field of its own, beside the
    /// tour's record; it changes no step and never puts away a security warning
    #[test]
    fn hiding_the_guide_is_its_own_field_and_never_puts_away_a_warning() {
        assert_eq!(alerts_of(Some(LookKind::Unsigned)), ["claude_unsigned"]);
        for k in [
            None,
            Some(LookKind::Native),
            Some(LookKind::NotFound),
            Some(LookKind::Npm),
        ] {
            assert!(alerts_of(k).is_empty(), "reason: alert_without_cause {k:?}");
        }
        let warn = Facts {
            claude: "not_found",
            alerts: alerts_of(Some(LookKind::Unsigned)),
            record: Record::None,
            ..facts()
        };
        let shown = body(&warn);
        let hidden = body(&Facts {
            hidden: Some(true),
            ..warn.clone()
        });
        assert_eq!(hidden["hidden"], true);
        assert_eq!(shown["hidden"], false);
        assert_eq!(
            hidden["alerts"],
            json!(["claude_unsigned"]),
            "reason: alert_hidden"
        );
        assert_eq!(hidden["done_at"], Value::Null, "reason: hide_is_done");
        assert_eq!(
            hidden["projects"], shown["projects"],
            "reason: hide_changed_steps"
        );
        assert_eq!(hidden["panel_lit"], shown["panel_lit"]);
        let unknown = body(&Facts {
            hidden: None,
            ..warn
        });
        assert_eq!(
            unknown["hidden"],
            Value::Null,
            "reason: unreadable_hide_is_off"
        );
    }

    /// §三 Q5: the hide record is written over (on, off), read as off when missing, and a
    /// record or a folder not of its shape is "can't tell" and is not written over
    #[test]
    fn the_hide_record_is_written_over_and_read_only_when_it_is_one() {
        let d = tempfile::tempdir().unwrap();
        let at = "2026-11-28T03:00:00.000Z";
        assert_eq!(read_hide(d.path()), Some(false));
        write_hide(d.path(), at, true).unwrap();
        assert_eq!(read_hide(d.path()), Some(true));
        write_hide(d.path(), at, false).unwrap();
        assert_eq!(read_hide(d.path()), Some(false), "reason: not_written_over");
        assert_eq!(
            read_record(d.path()),
            Record::None,
            "reason: hide_wrote_done"
        );
        let names: Vec<_> = std::fs::read_dir(d.path().join(DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            names,
            [std::ffi::OsString::from(HIDE_FILE)],
            "reason: temp_left"
        );
        for bad in [
            &b"{\"at\":\"x\",\"hide\":true}"[..],
            b"{\"hide\":true}",
            b"not json",
        ] {
            std::fs::write(hide_path(d.path()), bad).unwrap();
            assert_eq!(read_hide(d.path()), None, "reason: bad_record_read");
        }
        #[cfg(unix)]
        {
            let target = d.path().join("elsewhere");
            std::fs::write(&target, format!("{{\"at\":\"{at}\",\"hide\":true}}")).unwrap();
            std::fs::remove_file(hide_path(d.path())).unwrap();
            std::os::unix::fs::symlink(&target, hide_path(d.path())).unwrap();
            assert_eq!(read_hide(d.path()), None, "reason: link_read");
            assert_eq!(
                write_hide(d.path(), at, false),
                Err("guide_source_error"),
                "reason: link_written"
            );
            assert!(std::fs::read_to_string(&target).unwrap().contains("true"));
        }
    }
}
