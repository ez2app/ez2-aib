//! The switch for how many messages one seat may send another in a rolling hour.
//!
//! `POST /api/v1/act`, from the built-in page in this pairing only (as `talk_resume`; a seat's
//! token is refused):
//! - `{"type":"talk_limit_set","level":"standard"|"wide"|"off"}`: one seat may send 60 / 240 /
//!   any number of messages in a rolling hour. Written to `<data>/talk-limit.json`, kept over a
//!   restart, each move journaled as `talk.limit.set` (from, to, who).
//! - `{"type":"talk_limit_set","level":"unlimited","at"?,"until"?,"ticket"?}` (Andy 12-19
//!   「全不設限」, DESIGN-talk-open-18992-1219-r2): for seven days no count of a seat's hour, the
//!   cabin's hour, a pair's rounds or a conversation's posts stops a message. The owner's
//!   fingerprint: without a ticket `202 {ticket, at, until}`, with the three the level moves.
//!   The key's signature is kept in the file; a start takes the level only when it checks.
//! - `{"type":"talk_limit_status"}`: the level now and the limits that stay whatever it is.
//!
//! At the three counted levels the two stops against seats talking without end stay: a cabin's
//! [`crate::seat_send::CABIN_PER_HOUR`] in the hour stops the cabin until a person presses
//! 繼續, and [`crate::seat_send::ROUND_LIMIT`] rounds between two seats with no person typing
//! stops the pair. Like the counts themselves this is a pace, not a security line: a missing,
//! unreadable or foreign file is `standard`.

use std::path::Path;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

pub const SET: &str = "talk_limit_set";
pub const STATUS: &str = "talk_limit_status";
pub const FILE: &str = "talk-limit.json";
pub const SCHEMA: &str = "aib-talk-limit/v1";
/// One seat's hour when the level is `wide`.
pub const WIDE_PER_HOUR: usize = 240;

/// How many messages one seat may send in a rolling hour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Level {
    /// [`crate::seat_send::SEAT_PER_HOUR`] (60).
    #[default]
    Standard,
    /// [`WIDE_PER_HOUR`] (240).
    Wide,
    /// No count per seat; the cabin's hour and the rounds still hold.
    Off,
    /// 全不設限: none of the counts stops a message ([`Open`]); the minute's pace, the same
    /// words ([`crate::talk_same`]) and a brimming account ([`crate::talk_brim`]) do.
    Unlimited,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::Standard => "standard",
            Level::Wide => "wide",
            Level::Off => "off",
            Level::Unlimited => "unlimited",
        }
    }

    pub fn of(w: &str) -> Option<Level> {
        match w {
            "standard" => Some(Level::Standard),
            "wide" => Some(Level::Wide),
            "off" => Some(Level::Off),
            "unlimited" => Some(Level::Unlimited),
            _ => None,
        }
    }

    /// One seat's messages in a rolling hour; `None` = not counted.
    pub fn per_hour(self) -> Option<usize> {
        match self {
            Level::Standard => Some(crate::seat_send::SEAT_PER_HOUR),
            Level::Wide => Some(WIDE_PER_HOUR),
            Level::Off | Level::Unlimited => None,
        }
    }
}

/// The operation the owner approves; alone in its window ([`crate::owner_batch::SIGNED`]).
pub const OP: &str = "talk.unlimited";
/// How long 「全不設限」 holds, down to the local hour it ends in.
pub const DAYS_7: u64 = 7 * 24 * 3600;

/// 「全不設限」 as the owner approved it: what the file keeps and a start checks again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub at: u64,
    pub until: u64,
    pub by: String,
    pub ticket: String,
    /// The window's own words: the approval is rebuilt from them, never from today's wording.
    pub words: String,
    pub sig: String,
}

/// The window's words; `until` as [`crate::touch::hour_of`] says it. At most
/// [`crate::owner_ok::RESOURCE_MAX`] characters, so nothing of it is cut.
pub fn words(until: &str) -> String {
    format!("AI 互傳全不設限到 {until} · 放掉每位/整艙每小時、兩位來回、共同對話則數 · 留每分鐘 6 封 · 用量會增加")
}

/// What the owner is asked.
pub fn ask_of(at: u64, until: u64, words: &str, by: String) -> crate::owner_ok::Ask {
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: words.to_owned(),
        params: serde_json::to_vec(&json!({"level": "unlimited", "at": at, "until": until}))
            .unwrap_or_default(),
        by,
    }
}

/// Whether `at` to `until` is the seven days, less what the whole hour takes off.
fn seven_days(at: u64, until: u64) -> bool {
    until
        .checked_sub(at)
        .is_some_and(|d| (DAYS_7 - 3600..=DAYS_7).contains(&d))
}

/// Whether the times a page brings back with its ticket may be asked for now: the seven days,
/// begun, not over, ending on a whole local hour (`hour` = [`crate::touch::hour_of`]'s start of
/// `until`'s).
fn may_open(at: u64, until: u64, now: u64, hour: u64) -> bool {
    seven_days(at, until) && at <= now && now < until && hour == until
}

/// The file as JSON: `None` when there is none; `file_bad` for a link, one too large or not
/// this shape.
fn file_in(data: &Path) -> Result<Option<Value>, &'static str> {
    let file = data.join(FILE);
    let Ok(m) = std::fs::symlink_metadata(&file) else {
        return Ok(None);
    };
    if !m.is_file() || m.len() > 4096 {
        return Err("file_bad");
    }
    std::fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|v| v["schema"] == SCHEMA && v["level"].as_str().and_then(Level::of).is_some())
        .map(Some)
        .ok_or("file_bad")
}

/// The level in `data`; `standard` when missing, a link, too large or not this shape, and for
/// `unlimited` too: that one is taken by [`open_at_start`] alone, once its signature checks.
pub fn read(data: &Path) -> Level {
    file_in(data)
        .ok()
        .flatten()
        .and_then(|v| v["level"].as_str().and_then(Level::of))
        .filter(|l| *l != Level::Unlimited)
        .unwrap_or_default()
}

/// When a person last closed 「全不設限」 (the file's own word): a conversation's posts with no
/// person count from there.
pub fn quiet_from(data: &Path) -> Option<i64> {
    file_in(data).ok().flatten()?["quiet_from"].as_i64()
}

/// The level this aibd starts with, its data folder's, else `standard`; and [`quiet_from`].
pub fn load() -> (Level, Option<i64>) {
    crate::bridge_cfg::dir()
        .map(|d| (read(&d), quiet_from(&d)))
        .unwrap_or_default()
}

/// Why a written `unlimited` is not in force, and until when it was to be (when it only ended).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dropped {
    pub why: &'static str,
    pub until: Option<u64>,
}

/// The `unlimited` in `data`, checked: `None` = the file says no such thing. `can_sign` and
/// `verify` are the owner check's ([`crate::owner_ok`]).
pub fn read_open(
    data: &Path,
    now: u64,
    can_sign: bool,
    verify: impl Fn(&[u8], &[u8]) -> bool,
) -> Result<Option<Open>, Dropped> {
    let no = |why| Dropped { why, until: None };
    let Some(v) = file_in(data).map_err(no)? else {
        return Ok(None);
    };
    if v["level"] != "unlimited" {
        return Ok(None);
    }
    let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
    let (Some(at), Some(until)) = (v["at"].as_u64(), v["until"].as_u64()) else {
        return Err(no("file_bad"));
    };
    let o = Open {
        at,
        until,
        by: s("by"),
        ticket: s("ticket"),
        words: s("words"),
        sig: s("sig"),
    };
    let sig = unhex(&o.sig).filter(|b| !b.is_empty());
    let (Some(sig), false, false) = (sig, o.ticket.is_empty(), o.words.is_empty()) else {
        return Err(no("unsigned"));
    };
    if !can_sign {
        return Err(no("owner_window_none"));
    }
    let ask = ask_of(at, until, &o.words, o.by.clone());
    if !verify(&crate::owner_ok::binding(&o.ticket, &ask), &sig) {
        return Err(no("signature_bad"));
    }
    if !seven_days(at, until) || at > now || until <= now {
        return Err(Dropped {
            why: "expired",
            until: Some(until),
        });
    }
    Ok(Some(o))
}

/// One move of the level at a time: the level read, the file written and the level in memory
/// changed belong together. Two at once could leave the file at 「全不設限」 and the memory at
/// another, and the next start would open it again (afb95 REVIEW-talk-open-code L1).
static MOVES: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The turn to move the level; what moves it takes it by reference, so it is held throughout.
pub struct Turn(#[allow(dead_code)] tokio::sync::MutexGuard<'static, ()>);

/// Wait for the moves before this one. Never held while the owner's window is open: a press on
/// a lower level must not wait for it.
pub async fn turn() -> Turn {
    Turn(MOVES.lock().await)
}

/// Take the `unlimited` the data folder keeps, once the owner check is settled for this start
/// (the server, after it: before, its signature could not be checked). Blocking, in its turn.
pub fn open_at_start(_turn: &Turn) {
    let Some(data) = crate::bridge_cfg::dir() else {
        return;
    };
    let now = crate::pair_carry::now_unix();
    let can = crate::owner_ok::can_sign();
    match read_open(&data, now, can, crate::owner_ok::verify) {
        Ok(None) => {}
        Ok(Some(o)) => {
            let said = crate::touch::hour_of(o.until).1;
            crate::seat_send::open_level(o.at, o.until, &said);
        }
        Err(d) => {
            tracing::warn!(why = d.why, "the talk limit 「unlimited」 is not taken");
            let said = d.until.map(|t| crate::touch::hour_of(t).1);
            crate::seat_send::open_dropped(d, said.as_deref());
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Write one of the three counted levels, who moved it and when.
pub fn write(data: &Path, level: Level, by: &str, at: u64) -> Result<(), &'static str> {
    write_as(data, level, by, at, None, None)
}

/// [`write`] with what 「全不設限」 adds: its approval while it is on, and when a person last
/// closed it.
pub fn write_as(
    data: &Path,
    level: Level,
    by: &str,
    at: u64,
    quiet_from: Option<i64>,
    open: Option<&Open>,
) -> Result<(), &'static str> {
    let file = data.join(FILE);
    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("talk_limit_store");
    }
    let mut v = json!({"schema": SCHEMA, "level": level.word(), "by": by, "at": at});
    if let Some(t) = quiet_from {
        v["quiet_from"] = json!(t);
    }
    if let Some(o) = open {
        v["until"] = json!(o.until);
        v["ticket"] = json!(o.ticket);
        v["words"] = json!(o.words);
        v["sig"] = json!(o.sig);
    }
    let body = serde_json::to_vec(&v).map_err(|_| "talk_limit_store")?;
    crate::platform::write_private_file(&file, &body).map_err(|_| "talk_limit_store")
}

/// Whether a page may move or read the switch: the built-in page in this pairing only; a user
/// folder page (HTML an AI can write) and a pairing carried over an update may not.
pub fn page_may_move(user_page: bool, carried: bool) -> bool {
    !user_page && !carried
}

/// What a set body asks for: the level, and for `unlimited` the times and the ticket the page
/// brings back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub level: Level,
    pub back: Option<(u64, u64, String)>,
}

/// `{level, at?, until?, ticket?}` of a set body (nothing else taken; the three come together,
/// and with `unlimited` only).
pub fn parse(body: &Value) -> Option<Wanted> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "level" | "at" | "until" | "ticket"))
    {
        return None;
    }
    let level = Level::of(o.get("level")?.as_str()?)?;
    let back = match (o.get("at"), o.get("until"), o.get("ticket")) {
        (None, None, None) => None,
        (Some(at), Some(until), Some(t)) if level == Level::Unlimited => {
            Some((at.as_u64()?, until.as_u64()?, t.as_str()?.to_owned()))
        }
        _ => return None,
    };
    Some(Wanted { level, back })
}

/// What the page shows: the level, one seat's hour (`null` = not counted) and the two stops
/// that stay (`null` at `unlimited`, where neither stops).
pub fn status_of(level: Level) -> Value {
    let open = level == Level::Unlimited;
    json!({
        "level": level.word(),
        "levels": ["standard", "wide", "off"],
        "seat_per_hour": level.per_hour(),
        "cabin_per_hour": (!open).then_some(crate::seat_send::CABIN_PER_HOUR),
        "round_limit": (!open).then_some(crate::seat_send::ROUND_LIMIT),
        "thread_quiet_limit": (!open).then_some(crate::threads::QUIET_LIMIT),
        "per_minute": crate::seat_send::PER_MINUTE,
    })
}

/// [`status_of`] now, and 「全不設限」: whether this machine offers it (a window whose yes is
/// signed), since when and until when it holds, why a written one is not in force, and what
/// would stop were the level standard again.
fn status_now() -> Value {
    let n = crate::seat_send::open_now();
    let mut v = status_of(n.level);
    let can = crate::owner_ok::can_sign();
    v["offered"] = json!(can);
    v["not_offered_why"] = json!((!can).then_some("owner_window_none"));
    v["since"] = json!(n.since);
    v["until"] = json!(n.until);
    v["dropped"] = json!(n.dropped);
    v["stops_if_standard"] = json!({"cabin": false, "pairs": n.pairs});
    v
}

fn refuse(status: StatusCode, reason: &str, message: &str) -> Response {
    let code = match status {
        StatusCode::BAD_REQUEST => "invalid_request",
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

/// The reason of a 「全不設限」 closed here and not in the file.
pub const CLOSED_NOT_KEPT: &str = "talk_limit_closed_not_kept";

fn not_written() -> Response {
    refuse(
        StatusCode::INTERNAL_SERVER_ERROR,
        "talk_limit_store",
        "the switch could not be written",
    )
}

/// The first press on 「全不設限」: the window, and the times it names for the page to bring back.
async fn ask_open(by: String) -> Response {
    let now = crate::pair_carry::now_unix();
    let hour = tokio::task::spawn_blocking(move || crate::touch::hour_of(now + DAYS_7)).await;
    let Ok((until, said)) = hour else {
        return not_written();
    };
    match crate::owner_ok::ask(&ask_of(now, until, &words(&said), by)) {
        crate::owner_ok::Asked::Ticket(t) => {
            let ends = crate::owner_ok::expires_at(&t, None);
            let body = json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                "expires_at": ends, "at": now, "until": until});
            (StatusCode::ACCEPTED, Json(body)).into_response()
        }
        no => crate::repos::asked_as(no),
    }
}

/// The approval the page brings back, as the file keeps it.
async fn approved(at: u64, until: u64, ticket: String, by: String) -> Result<Open, Box<Response>> {
    let hour = tokio::task::spawn_blocking(move || crate::touch::hour_of(until)).await;
    let Ok((start, said)) = hour else {
        return Err(Box::new(not_written()));
    };
    if !may_open(at, until, crate::pair_carry::now_unix(), start) {
        return Err(Box::new(refuse(
            StatusCode::BAD_REQUEST,
            "talk_limit_period",
            "at and until are the ones the first answer gave, and not over yet",
        )));
    }
    let words = words(&said);
    let ask = ask_of(at, until, &words, by.clone());
    let Some(sig) = crate::owner_ok::approved_signed_for(&ticket, &ask) else {
        return Err(Box::new(crate::repos::not_approved()));
    };
    Ok(Open {
        at,
        until,
        by,
        ticket,
        words,
        sig: hex(&sig),
    })
}

/// `talk_limit_set`, for the built-in page `by` (`page:<pair>`).
pub async fn set(st: AppState, body: Value, by: String) -> Response {
    let Some(Wanted { level, back }) = parse(&body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "talk_limit_body",
            "body must be {type, level: standard|wide|off} or {type, level: unlimited, at?, until?, ticket?} (the three together)",
        );
    };
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(
            StatusCode::FORBIDDEN,
            "talk_limit_off",
            "aibd has no data folder for the switch here",
        );
    };
    let mut open = None;
    if level == Level::Unlimited {
        // a yes nothing signs could not be checked at the next start: not offered at all
        if !crate::owner_ok::can_sign() {
            return refuse(
                StatusCode::FORBIDDEN,
                "owner_window_none",
                "this level needs the owner's signed yes; turn on the owner check in the settings first",
            );
        }
        let Some((at, until, ticket)) = back else {
            return ask_open(by).await;
        };
        match approved(at, until, ticket, by.clone()).await {
            Ok(o) => open = Some(o),
            Err(r) => return *r,
        }
    }
    let turn = turn().await;
    move_to(&st, &turn, &data, level, open, by).await
}

/// The move itself, in its turn: read the level, write the file, change the memory, journal it.
async fn move_to(
    st: &AppState,
    _turn: &Turn,
    data: &Path,
    level: Level,
    open: Option<Open>,
    by: String,
) -> Response {
    let now = crate::pair_carry::now_unix();
    let at = open.as_ref().map_or(now, |o| o.at);
    let was = crate::seat_send::level();
    // closing 「全不設限」 is a person's press: the conversations count from here; the three
    // other levels keep the mark there is
    let closes = was == Level::Unlimited && level != Level::Unlimited;
    let quiet = if closes {
        i64::try_from(now).ok()
    } else {
        crate::seat_send::quiet_from()
    };
    // towards fewer letters: in force before the file is written, and whether or not it is
    // (aeb5c REVIEW-talk-open-code L3)
    if closes {
        crate::seat_send::set_level(level, quiet);
    }
    let (data, b2, o2) = (data.to_owned(), by.clone(), open.clone());
    let wrote = tokio::task::spawn_blocking(move || {
        write_as(&data, level, &b2, at, quiet, o2.as_ref())?;
        Ok::<_, &'static str>(o2.map(|o| crate::touch::hour_of(o.until).1))
    })
    .await;
    let Ok(Ok(said)) = wrote else {
        if !closes {
            return not_written();
        }
        let event = json!({"from": was.word(), "to": level.word(), "by": by, "at": now,
            "kept": false});
        crate::seats::side_event(st, SET, "talk.limit.set", event).await;
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            CLOSED_NOT_KEPT,
            "closed now, but it could not be kept: started again, AIB may open it again (這次關了,但存不進去,重開 AIB 可能又會打開)",
        );
    };
    let from = match (&open, &said) {
        _ if closes => was,
        (Some(o), Some(said)) => crate::seat_send::open_level(o.at, o.until, said),
        _ => crate::seat_send::set_level(level, quiet),
    };
    let mut event = json!({"from": from.word(), "to": level.word(), "by": by, "at": now});
    if let Some(o) = &open {
        event["until"] = json!(o.until);
        event["ticket"] = json!(o.ticket);
    }
    crate::seats::side_event(st, SET, "talk.limit.set", event).await;
    let mut out = status_now();
    out["done"] = json!(true);
    out["from"] = json!(from.word());
    Json(out).into_response()
}

/// `talk_limit_status`, for the built-in page.
pub async fn status() -> Response {
    Json(status_now()).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_built_in_page_in_this_pairing() {
        assert!(page_may_move(false, false));
        assert!(!page_may_move(true, false), "reason: user_page_may_move");
        assert!(!page_may_move(false, true), "reason: carried_pair_may_move");
        assert!(!page_may_move(true, true));
    }

    #[test]
    fn levels_and_body() {
        assert_eq!(Level::Standard.per_hour(), Some(60));
        assert_eq!(Level::Wide.per_hour(), Some(240));
        assert_eq!(Level::Off.per_hour(), None);
        for w in ["standard", "wide", "off"] {
            assert_eq!(Level::of(w).map(Level::word), Some(w));
        }
        assert_eq!(
            parse(&json!({"type": SET, "level": "wide"})),
            Some(Wanted {
                level: Level::Wide,
                back: None
            })
        );
        assert_eq!(parse(&json!({"type": SET, "level": "huge"})), None);
        assert_eq!(parse(&json!({"type": SET})), None);
        assert_eq!(
            parse(&json!({"type": SET, "level": "off", "cabin": 0})),
            None
        );
        let s = status_of(Level::Off);
        assert_eq!(s["seat_per_hour"], Value::Null);
        assert_eq!(s["cabin_per_hour"], 360);
        assert_eq!(s["round_limit"], 40);
    }

    /// The level written is the level read after a restart; a missing, foreign or linked file
    /// is `standard`.
    #[test]
    fn kept_over_a_restart() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), Level::Standard);
        write(d.path(), Level::Wide, "page:00", 1).unwrap();
        assert_eq!(read(d.path()), Level::Wide);
        write(d.path(), Level::Off, "page:00", 2).unwrap();
        assert_eq!(read(d.path()), Level::Off);
        std::fs::write(d.path().join(FILE), r#"{"schema":"x","level":"off"}"#).unwrap();
        assert_eq!(read(d.path()), Level::Standard);
        std::fs::write(d.path().join(FILE), "not json").unwrap();
        assert_eq!(read(d.path()), Level::Standard);
    }

    /// TO13: the times and the ticket come together, with `unlimited` only.
    #[test]
    fn the_times_come_with_the_ticket_and_this_level_only() {
        let p = |v: Value| parse(&v);
        let all = json!({"type": SET, "level": "unlimited", "at": 1, "until": 2, "ticket": "t"});
        assert_eq!(
            p(all.clone()).unwrap().back,
            Some((1, 2, "t".to_owned())),
            "reason: ticket_not_read"
        );
        assert!(p(json!({"type": SET, "level": "unlimited"})).is_some());
        let mut other = all.clone();
        other["level"] = json!("wide");
        assert_eq!(p(other), None, "reason: times_taken_with_another_level");
        for k in ["at", "until", "ticket"] {
            let mut v = all.clone();
            v.as_object_mut().unwrap().remove(k);
            assert_eq!(p(v), None, "reason: half_the_times_taken {k}");
        }
    }

    /// TO3: what the page brings back is the seven days, begun, not over, to a whole hour.
    #[test]
    fn only_the_seven_days_the_first_answer_gave() {
        let until = 1_800_000_000;
        let at = until - DAYS_7 + 1200;
        assert!(may_open(at, until, at + 5, until));
        assert!(
            !may_open(at, until + 3600, at + 5, until + 3600),
            "reason: longer_taken"
        );
        assert!(
            !may_open(at, until, at + 5, until - 60),
            "reason: not_a_whole_hour_taken"
        );
        assert!(
            !may_open(at, until, at - 1, until),
            "reason: not_begun_taken"
        );
        assert!(!may_open(at, until, until, until), "reason: over_taken");
        assert!(!may_open(until, at, at, at), "reason: backwards_taken");
    }

    /// TO22: the window shows every word, on the longest date and where the hour is UTC's.
    #[test]
    fn the_windows_words_are_shown_whole() {
        for said in ["12/26 13 點", "12/26 23 點(UTC)"] {
            let w = words(said);
            assert!(
                w.chars().count() <= crate::owner_ok::RESOURCE_MAX,
                "reason: too_long {w}"
            );
            assert_eq!(
                crate::owner_ok::object_shown(&w),
                w,
                "reason: window_says_other_words"
            );
        }
    }

    const NOW: u64 = 1_800_000_000;

    fn open() -> Open {
        Open {
            at: NOW - 600,
            until: NOW - 600 + DAYS_7,
            by: "page:00".into(),
            ticket: "ot_1".into(),
            words: words("1/22 8 點"),
            sig: "ab".into(),
        }
    }

    fn keep(d: &Path, o: &Open) {
        write_as(d, Level::Unlimited, &o.by, o.at, None, Some(o)).unwrap();
    }

    /// A key that signed exactly `o`'s approval.
    fn key(o: &Open) -> impl Fn(&[u8], &[u8]) -> bool {
        let ask = ask_of(o.at, o.until, &o.words, o.by.clone());
        let m = crate::owner_ok::binding(&o.ticket, &ask);
        move |msg, sig| msg == m && sig == [0xab]
    }

    fn why(d: &Path, now: u64, can: bool, o: &Open) -> Result<bool, &'static str> {
        read_open(d, now, can, key(o))
            .map(|x| x.is_some())
            .map_err(|e| e.why)
    }

    /// TO5, TO6, TO7, TO8, TO11, TO49: the file alone opens nothing; signed and not over, it
    /// holds over a restart; every signed part changed, it does not; an older aibd's way to read
    /// the file says `standard`.
    #[test]
    fn a_start_takes_only_what_the_owner_signed() {
        let d = tempfile::tempdir().unwrap();
        let o = open();
        assert_eq!(
            why(d.path(), NOW, true, &o),
            Ok(false),
            "reason: no_file_opened"
        );
        keep(d.path(), &o);
        assert_eq!(
            read(d.path()),
            Level::Standard,
            "reason: opened_without_the_key"
        );
        assert_eq!(
            why(d.path(), NOW, true, &o),
            Ok(true),
            "reason: signed_not_taken"
        );
        assert_eq!(why(d.path(), NOW, false, &o), Err("owner_window_none"));
        assert_eq!(
            why(d.path(), o.until, true, &o),
            Err("expired"),
            "reason: over_taken"
        );
        assert_eq!(why(d.path(), o.at - 1, true, &o), Err("expired"));
        let mut changed = Vec::new();
        for i in 0..5 {
            let mut x = o.clone();
            match i {
                0 => x.until += 3600,
                1 => x.by = "page:11".into(),
                2 => x.ticket = "ot_2".into(),
                3 => x.words = words("1/29 8 點"),
                _ => x.at += 1,
            }
            changed.push(x);
        }
        for x in changed {
            keep(d.path(), &x);
            assert_eq!(
                why(d.path(), NOW, true, &o),
                Err("signature_bad"),
                "reason: changed_file_taken {x:?}"
            );
        }
        let bare = Open {
            sig: String::new(),
            ..o.clone()
        };
        keep(d.path(), &bare);
        assert_eq!(
            why(d.path(), NOW, true, &o),
            Err("unsigned"),
            "reason: unsigned_taken"
        );
    }

    /// afb95 N3: a lawful signature of another operation, the file's every word the same, is
    /// not this one's.
    #[test]
    fn another_operations_signature_is_not_this_ones() {
        let d = tempfile::tempdir().unwrap();
        let o = open();
        keep(d.path(), &o);
        let mut other = ask_of(o.at, o.until, &o.words, o.by.clone());
        other.operation = crate::drive_switch::OP;
        let m = crate::owner_ok::binding(&o.ticket, &other);
        let got = read_open(d.path(), NOW, true, move |msg, _| msg == m);
        assert_eq!(
            got.unwrap_err().why,
            "signature_bad",
            "reason: other_operation_taken"
        );
    }

    /// TO12: a link, a file too large, one of another shape: `standard`, and why.
    #[test]
    fn a_file_that_is_not_this_ones_says_why() {
        let d = tempfile::tempdir().unwrap();
        let o = open();
        let f = d.path().join(FILE);
        std::fs::write(&f, "not json").unwrap();
        assert_eq!(
            why(d.path(), NOW, true, &o),
            Err("file_bad"),
            "reason: bad_shape_silent"
        );
        std::fs::write(&f, " ".repeat(5000)).unwrap();
        assert_eq!(
            why(d.path(), NOW, true, &o),
            Err("file_bad"),
            "reason: too_large_read"
        );
        #[cfg(unix)]
        {
            let real = tempfile::tempdir().unwrap();
            keep(real.path(), &o);
            std::fs::remove_file(&f).unwrap();
            std::os::unix::fs::symlink(real.path().join(FILE), &f).unwrap();
            assert_eq!(
                why(d.path(), NOW, true, &o),
                Err("file_bad"),
                "reason: link_followed"
            );
        }
    }

    /// aeb5c N2: the closing moment is the file's, so it is there after a restart.
    #[test]
    fn the_closing_moment_is_kept_in_the_file() {
        let d = tempfile::tempdir().unwrap();
        write_as(d.path(), Level::Standard, "page:00", 9, Some(9), None).unwrap();
        assert_eq!(
            quiet_from(d.path()),
            Some(9),
            "reason: closing_moment_not_kept"
        );
        write(d.path(), Level::Wide, "page:00", 10).unwrap();
        assert_eq!(quiet_from(d.path()), None);
    }
}
