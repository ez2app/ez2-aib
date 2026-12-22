//! The web page's 自動推進 round (519d0 ORDER-webonly-today 第 7 項, Andy 11-20 05:5x「我要今天
//! 可以關閉 終端機 用網頁版 來接替所有開發」): aibd types one sentence to a chosen seat every so
//! many minutes, as the terminal's `/loop` did.
//!
//! - It is a plugin of its own, 「AIB 排程」 ([`PLUGIN`], built in, off until the user turns it on;
//!   Andy 12-23 00:49). Off: every act but a clear answers 409 `plugin_off` (with `kept`, how many
//!   entries the list still has), nothing is sent and nothing written. The list from before there was a switch
//!   stays as it is. On again, a list with entries that go is paused first (`look`,
//!   [`hold_for_a_look`]): its owner sees them and lets them go; the rounds are counted from then.
//! - The list is `<data>/seat_ticks.json`, written only by the built-in page a person paired
//!   (`seat_tick_set` / `seat_tick_clear`; `seat_tick_list` reads it). One entry per seat.
//! - Setting a sentence and letting a paused list go again need the owner's fingerprint
//!   (DESIGN-drive-in-aibd r2 §4, 5d33a 11-21): without a ticket aibd asks (`202 {ticket}`),
//!   with it aibd writes only when the ticket approves this very seat, period and words. The
//!   entry keeps the approved words' SHA-256 and the key's signature (below); words that are
//!   no longer the approved ones are not sent (`seat.tick_skipped {reason:
//!   "changed_since_approved"}`) until approved again. Clearing and pausing need none:
//!   stopping is the safe way.
//! - The words can be a file instead (`seat_tick_set {file}`, DESIGN-drive-in-aibd r2 §1): a
//!   name, never a path, under `<data>/ticks/` (aibd's own folder, which a sandboxed seat does
//!   not write); read when it is sent — a plain file, not a link, at most 8 KB of UTF-8,
//!   cleaned as shown text is. The fingerprint binds the name and the content's SHA-256; a
//!   file that is no longer the approved content is not sent until approved again, and the
//!   window says how many lines differ from the approved copy (`ticks/.approved/<name>`,
//!   kept for that count only). What is typed starts with aibd's own line `[定時:<name> <time>]`.
//! - `seat_tick_list` gives each entry's last round and when the next is due; three rounds in
//!   a row that did not go in are one `seat.tick_stuck`, then one every three more.
//! - An entry runs every so many minutes, or at an hour of this computer's local clock every day
//!   or on some days of the week (`seat_tick_set {daily, days}`). When it is due, what is made
//!   up, and when a sentence typed is done: [`crate::seat_tick_when`], whose rounds are kept in a
//!   file over a restart (Andy 12-22 23:57).
//! - A sentence goes in between turns only (`write_letter`): a seat in a turn, busy, queued,
//!   starting, not running or changing its account gets it on a later pass, and one whose account
//!   is used up when that is free again; however long that is, it is one sentence. A seat whose
//!   mode takes no input, or that is gone, is skipped for that round (one `seat.tick_skipped`).
//! - Money is spent only where the owner let it (`seat_tick_set {pay: true}`, signed): else a seat on
//!   an API key, or a bot paid by use, gets nothing and its round waits ([`holds`]).
//! - `seat.tick_typed` says a sentence was typed; `seat.tick_sent` only that its turn ended with no
//!   error by its program's own result line; `seat.tick_waits` that a round waits for its account;
//!   `seat.tick_ended` any other end (an error, not known, gone on after a cut, given up).
//! - What is typed starts with aibd's own line ([`head`]; one that makes up missed rounds says when
//!   it was meant, [`late`]). The owner's words after it are the signed ones, unchanged: the line is
//!   no part of what is signed, and approvals from before it hold.
//! - A bot seat ([`crate::bot`]) is typed nothing: its sentence is a post of aibd's own in its
//!   newest conversation ([`crate::threads::system_line_to_seat`]), out by the bot's own way and
//!   within its own limits, and done when the bot answered it. None is put in the queue of a paused
//!   bot, nor behind one that has not gone out: once it goes on, one goes for all that were missed.
//! - It types like the page does: only to a seat whose mode takes input (safe, or dgrs with
//!   AIBD_SEAT_INPUT_DGRS=1), through the same line builder.
//! - D5a 只記錄 (DECISION-council-driveweb r1 §3, 519d0 11-21): `seat_tick_set {record_only:
//!   true}` types nothing; each round it would have typed is one `seat.tick_planned` (same
//!   fields as `seat.tick_sent`), with the same between-turns wait and missed ones as one. The
//!   flag is in the signed bytes and the owner's window starts 「只記錄、不送」; turned off in
//!   the file the signature fails, so typing for real is a new fingerprint.
//! - 急停: `seat_tick_pause {on}` stops every sentence at once and keeps the list (the pass ends
//!   at its next wake); clearing an entry stops that seat's.
//! - It is not a person typing: it does not reset the cabin's [`crate::seat_send::ROUND_LIMIT`]
//!   count of seat-to-seat messages (only `type_to_seat` does), so a timed sentence cannot keep
//!   two seats talking past that gate.
//! - The first sentence comes one period after the entry is first seen (or the next time its hour
//!   comes); after a restart the first look is a minute later. The pass runs on
//!   [`crate::timers::SEAT_TICK`] only while the list is not empty, so an aibd nobody asked has
//!   no wakeups.
//! - A list that is there and does not read stops every sentence, is said so and is not written
//!   over ([`LIST_UNREAD`]).
//!
//! Like every local file this list is no defence against an AI on the same account, so the
//! list is not what aibd trusts (GUIDE-same-user-ai-threat-model; DESIGN-drive-in-aibd r3,
//! 5d33a 11-21). An entry carries the owner's key's signature of its seat, period, file name,
//! words' SHA-256, approval time, end (30 days later) and its own id; before each send aibd
//! builds those bytes again from the entry — the operation is this module's constant, never
//! read from the list — and checks the signature with the key it checked at start (never a
//! key from the list or the disk again). No signature (every entry from before this, a text
//! one too), one that does not check out, an id on the revoked list, or one past its end: not
//! sent, and the page offers to approve it again.
//!
//! What this does not stop, said plainly: `seat_ticks_revoked.json` is a local file too — an
//! AI on the account can delete it and put a cleared entry's signed line back, until that
//! signature's 30 days end. The pause is a field of the list: flipping it back lets go only
//! what the owner signed, is unchanged and not ended (5d33a: not worth a signature). A machine
//! with no owner key (the switch off, Windows until its reader is wired) sends nothing.

use crate::api::AppState;
use crate::guard::request_id;
use crate::seat_tick_when::{self as when, Handed, Local, Look, Seen, Step};
use crate::sessions::InputError;
use aib_store::NewEvent;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

/// The built-in plugin these are ([`crate::plugins_page::BUILTIN`]).
pub const PLUGIN: &str = "aib-schedule";
pub const FILE: &str = "seat_ticks.json";
pub const SET: &str = "seat_tick_set";
pub const CLEAR: &str = "seat_tick_clear";
pub const LIST: &str = "seat_tick_list";
/// The page's 急停 (5d33a / 519d0 06:17): `{on: true}` stops every timed sentence at once and
/// keeps the list; `{on: false}` lets them go again.
/// With a `seat_id` that one only.
pub const PAUSE: &str = "seat_tick_pause";
/// The list does not read ([`LIST_UNREAD`]): it is put aside as it is and an empty one begun.
pub const SET_ASIDE: &str = "seat_tick_set_aside";
/// The operations the owner approves: one seat's sentence, and a paused list going again.
pub const OP_SET: &str = "seat.tick_set";
pub const OP_RESUME: &str = "seat.tick_resume";
/// Why a sentence that is not the approved text is not sent.
pub const CHANGED: &str = "changed_since_approved";
/// Why a file entry is not sent yet: its approval is not a signature aibd can check.
pub const UNSIGNED: &str = "unsigned_not_sent";
/// Why a signed entry is not sent: the signature is not the checked key's of this entry, its
/// id was cleared, or its 30 days ended.
pub const BAD_SIG: &str = "bad_signature";
pub const REVOKED: &str = "revoked";
pub const EXPIRED: &str = "expired";
/// The list is there and does not read: nothing is sent from it and nothing written over it.
pub const LIST_UNREAD: &str = "list_unreadable";
/// Why a sentence waits: its mark could not be written, so it might be typed twice.
pub const UNMARKED: &str = "round_not_written";
/// A bot seat nobody has talked to has no conversation to post in.
pub const BOT_NO_TALK: &str = "bot_no_conversation";
/// How long an approval lasts.
pub const VALID_SECS: u64 = 30 * 24 * 3600;
/// The ids cleared or replaced, in aibd's data folder; at most this many (the newest).
pub const REVOKED_FILE: &str = "seat_ticks_revoked.json";
pub const MAX_REVOKED: usize = 4096;

/// The shortest and longest period, in minutes.
pub const MIN_EVERY: u32 = 5;
pub const MAX_EVERY: u32 = 24 * 60;
/// At most this many seats on the list, and this many characters in a sentence.
pub const MAX_TICKS: usize = 32;
pub const MAX_CHARS: usize = 2000;
/// The largest file read.
const MAX_FILE: u64 = 256 * 1024;
/// Where a file sentence lives, in aibd's data folder, and the approved copies under it.
pub const TICKS_DIR: &str = "ticks";
pub const APPROVED_DIR: &str = ".approved";
/// The largest file sentence, and the longest name before `.txt`.
pub const MAX_TICK_FILE: u64 = 8 * 1024;
pub const NAME_MAX: usize = 60;
/// A `seat.tick_stuck` after this many rounds in a row that did not go in, and every so many.
pub const STUCK_EVERY: u32 = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tick {
    pub seat_id: String,
    pub every_min: u32,
    pub text: String,
    #[serde(default)]
    pub set_at: String,
    /// Set with the owner's fingerprint (an entry from before that: false).
    #[serde(default)]
    pub approved: bool,
    /// The SHA-256 of the text the owner approved (lower-case hex; none on an old entry).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text_sha256: String,
    /// The file under `<data>/ticks/` whose content is sent instead of `text` (a name).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// This approval's own id (aibd's), when it was given (unix seconds), the ticket, page and
    /// window words it was given on, and the key's signature of [`entry_binding`] (hex).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub approved_at: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ticket: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub resource: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sig: String,
    /// D5a (DECISION-council-driveweb r1 §3, 519d0 11-21 19:43): only write down what would be
    /// typed (`seat.tick_planned`), type nothing. It is in the signed bytes when true, so
    /// turning it off in the file breaks the signature: sending for real needs a new
    /// fingerprint.
    #[serde(default, skip_serializing_if = "is_false")]
    pub record_only: bool,
    /// Its owner lets it use what is paid for apart (an API key, more than its plan gives). False:
    /// it waits instead ([`holds`]). In the signed bytes when true, so only a fingerprint sets it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pay: bool,
    /// `HH:MM` of this computer's local clock: an entry that runs by the hour, not on a period
    /// (then `every_min` is [`MAX_EVERY`]), and the days of the week it runs on
    /// ([`when::days_ok`]; empty: every day). Both are in the signed bytes when set.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub daily: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub days: String,
    /// Stopped by itself (`seat_tick_pause {seat_id}`): kept and not sent. Not in the signed bytes,
    /// like the list's own `paused`: it can only hold back, or let go what the owner signed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A file sentence's name: 1 to [`NAME_MAX`] of `a-z 0-9 - _`, then `.txt`.
pub fn file_name_ok(name: &str) -> bool {
    name.strip_suffix(".txt").is_some_and(|stem| {
        (1..=NAME_MAX).contains(&stem.len())
            && stem
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    })
}

fn plain(p: &std::path::Path) -> Option<std::fs::Metadata> {
    std::fs::symlink_metadata(p).ok()
}

/// The words in `<dir>/<name>` now: a plain file (neither it nor the folder a link), at most
/// [`MAX_TICK_FILE`] bytes of UTF-8, cleaned ([`crate::dm_import::clean`]), not blank.
pub fn read_file(dir: &std::path::Path, name: &str) -> Result<String, &'static str> {
    if !file_name_ok(name) {
        return Err("file_name");
    }
    if !plain(dir).is_some_and(|m| m.is_dir()) {
        return Err("file_missing");
    }
    let p = dir.join(name);
    let Some(m) = plain(&p) else {
        return Err("file_missing");
    };
    if !m.is_file() {
        return Err("file_bad");
    }
    // one size gate, on what was read: at most one byte past the cap is read (receipt
    // a9136-tk10-a0a3f020b: KT27 did not bite while a second gate on the metadata stood)
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(
            std::fs::File::open(&p).map_err(|_| "file_missing")?,
            MAX_TICK_FILE + 1,
        ),
        &mut bytes,
    )
    .map_err(|_| "file_missing")?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_TICK_FILE {
        return Err("file_bad");
    }
    let text = String::from_utf8(bytes).map_err(|_| "file_bad")?;
    let text = crate::dm_import::clean(&text);
    if text.trim().is_empty() {
        return Err("file_bad");
    }
    Ok(text)
}

/// `<data>/ticks`.
pub fn ticks_dir() -> Option<std::path::PathBuf> {
    crate::workspace::data_file(TICKS_DIR)
}

/// What `t` would send now: its text, or its file's words read from `dir`.
pub fn body_of(t: &Tick, dir: Option<&std::path::Path>) -> Result<String, &'static str> {
    if t.file.is_empty() {
        return Ok(t.text.clone());
    }
    read_file(dir.ok_or("file_missing")?, &t.file)
}

/// The copy of `name` the owner approved last (none, or none to read: empty).
pub fn approved_copy(dir: &std::path::Path, file: &str) -> String {
    if !file_name_ok(file) {
        return String::new();
    }
    let p = dir.join(APPROVED_DIR).join(file);
    match plain(&p) {
        Some(m) if m.is_file() && m.len() <= MAX_TICK_FILE => {
            std::fs::read_to_string(&p).unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// Keep `body` as the approved copy of `name` (only the window's line count reads it).
pub fn keep_approved(dir: &std::path::Path, file: &str, body: &str) -> Result<(), String> {
    if !file_name_ok(file) {
        return Err("file_name".into());
    }
    let d = dir.join(APPROVED_DIR);
    if plain(&d).is_some_and(|m| !m.is_dir()) {
        return Err("approved folder is not a folder".into());
    }
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let tmp = d.join(format!("{file}.tmp"));
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, d.join(file)).map_err(|e| e.to_string())
}

/// How many lines `new` has that `old` has not, and `old` has that `new` has not (a line
/// counts as often as it stands).
pub fn diff_lines(old: &str, new: &str) -> (usize, usize) {
    let mut left: HashMap<&str, i64> = HashMap::new();
    for l in old.lines() {
        *left.entry(l).or_default() += 1;
    }
    let mut added = 0;
    for l in new.lines() {
        match left.get_mut(l) {
            Some(n) if *n > 0 => *n -= 1,
            _ => added += 1,
        }
    }
    let removed: i64 = left.values().sum();
    (added, usize::try_from(removed).unwrap_or(0))
}

/// The line aibd puts before a file's words, so the seat and a person see it is not typed by
/// hand.
pub fn header(name: &str, at: &str) -> String {
    format!("[定時:{name} {at}]")
}

/// The SHA-256 of a sentence as it is typed, lower-case hex.
pub fn text_sha256(text: &str) -> String {
    crate::owner_ok::params_sha256(text.as_bytes())
}

/// The entry a fingerprint approves: it keeps the hash of this very text.
pub fn approved_tick(seat_id: &str, every_min: u32, text: &str, set_at: String) -> Tick {
    Tick {
        seat_id: seat_id.to_owned(),
        every_min,
        text: text.to_owned(),
        set_at,
        approved: true,
        text_sha256: text_sha256(text),
        ..Tick::default()
    }
}

/// The entry a fingerprint approves for a file: the name, and the hash of its words (`body`)
/// as read for the ask.
pub fn approved_file_tick(
    seat_id: &str,
    every_min: u32,
    file: &str,
    body: &str,
    set_at: String,
) -> Tick {
    Tick {
        seat_id: seat_id.to_owned(),
        every_min,
        text: String::new(),
        set_at,
        approved: true,
        text_sha256: text_sha256(body),
        file: file.to_owned(),
        ..Tick::default()
    }
}

/// Whether the entry's words now (`body`) are not the ones whose hash it carries (an entry
/// with no hash kept is changed too).
pub fn changed(t: &Tick, body: &str) -> bool {
    text_sha256(body) != t.text_sha256
}

/// When the entry's approval ends.
pub fn until_of(t: &Tick) -> u64 {
    t.approved_at.saturating_add(VALID_SECS)
}

/// What the key signs for an entry, field by field in this order (the bytes are pinned by a
/// test: a change here ends every approval).
#[derive(Serialize)]
struct SetParams<'a> {
    seat_id: &'a str,
    every_min: u32,
    file: &'a str,
    text_sha256: &'a str,
    at: u64,
    until: u64,
    id: &'a str,
    /// Only when true: an entry that sends keeps the bytes it was signed with before D5a.
    #[serde(skip_serializing_if = "is_false")]
    record_only: bool,
    /// Only when true, for the same reason.
    #[serde(skip_serializing_if = "is_false")]
    pay: bool,
    /// Only when set: an entry on a period keeps the bytes it was signed with before there were
    /// hours, and one signed with an hour is no other entry without it.
    #[serde(skip_serializing_if = "str::is_empty")]
    daily: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    days: &'a str,
}

/// The parameters of an entry's approval, built from the entry itself.
pub fn set_params(t: &Tick) -> Vec<u8> {
    serde_json::to_vec(&SetParams {
        seat_id: &t.seat_id,
        every_min: t.every_min,
        file: &t.file,
        text_sha256: &t.text_sha256,
        at: t.approved_at,
        until: until_of(t),
        id: &t.id,
        record_only: t.record_only,
        pay: t.pay,
        daily: &t.daily,
        days: &t.days,
    })
    .unwrap_or_default()
}

/// The owner ask of an entry with these window words, for the page `by`. The operation is
/// this constant whatever the list says, so no other act's signature fits.
fn ask_of(t: &Tick, resource: String, by: String) -> crate::owner_ok::Ask {
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_SET,
        resource,
        params: set_params(t),
        by,
    }
}

/// The bytes the key signed for this entry, built again from the entry.
pub fn entry_binding(t: &Tick) -> Vec<u8> {
    crate::owner_ok::binding(&t.ticket, &ask_of(t, t.resource.clone(), t.by.clone()))
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// What a send is checked against: the time, the owner's key (`verify(bytes, signature)`),
/// the revoked ids.
pub struct Check<'a> {
    pub now: u64,
    pub verify: &'a dyn Fn(&[u8], &[u8]) -> bool,
    pub revoked: &'a [String],
}

/// Whether the entry's signature is the owner's key's of this very entry.
pub fn signed(t: &Tick, c: &Check) -> bool {
    unhex(&t.sig).is_some_and(|sig| !sig.is_empty() && (c.verify)(&entry_binding(t), &sig))
}

/// Why `t` is not sent this period whatever its seat does: its file cannot be read, it has no
/// signature, its words are not the approved ones, the signature does not check out, its id
/// was cleared, or its approval ended.
pub fn held(t: &Tick, body: &Result<String, &'static str>, c: &Check) -> Option<&'static str> {
    let body = match body {
        Ok(b) => b,
        Err(why) => return Some(*why),
    };
    if t.sig.is_empty() {
        return Some(UNSIGNED);
    }
    if changed(t, body) {
        return Some(CHANGED);
    }
    if !signed(t, c) {
        return Some(BAD_SIG);
    }
    if c.revoked.iter().any(|r| r == &t.id) {
        return Some(REVOKED);
    }
    if c.now >= until_of(t) {
        return Some(EXPIRED);
    }
    None
}

/// The list as the page reads it: each entry with `signed` (the key's signature checks out),
/// `not_sent` (why it would not go now, else null), `off` (stopped by itself), `needs_you` (its owner
/// has something to do), `until`, `approved`,
/// `changed_since_approved`, the first 12 of the hash of its words now (none when its file
/// cannot be read), and its rounds: `stuck`, `last_at` / `last`, `next_at` (unix seconds; null
/// before the pass saw it, for an entry by the hour, which has `next_in_days` (0: today at
/// `daily`), and while a round is due), `due_at` (since when a round waits), `waits` (why the round
/// due has not gone in), `free_at` (when the account it waits for is said to be free), `handed_at`
/// (typed, its turn not over), `missed` / `last_missed` (how many rounds it makes up) and `hist`.
/// No signature, ticket or page id leaves aibd.
pub fn shown(
    list: &[Tick],
    dir: Option<&std::path::Path>,
    seen: &HashMap<String, Seen>,
    c: &Check,
    local: Option<Local>,
) -> Vec<Value> {
    list.iter()
        .map(|t| {
            let body = body_of(t, dir);
            let s = seen.get(&t.seat_id).cloned().unwrap_or_default();
            let was_approved = !t.text_sha256.is_empty();
            json!({"seat_id": t.seat_id, "every_min": t.every_min, "text": t.text,
                "file": t.file, "set_at": t.set_at, "approved": t.approved,
                "record_only": t.record_only, "pay": t.pay,
                "signed": signed(t, c), "not_sent": held(t, &body, c),
                "until": (t.approved_at > 0).then(|| until_of(t)),
                "changed_since_approved":
                    was_approved && body.as_ref().is_ok_and(|b| changed(t, b)),
                "file_error": body.as_ref().err(),
                "text_sha12": body.as_ref().ok().map(|b| text_sha256(b)[..12].to_owned()),
                "stuck": s.stuck, "round": s.round, "off": t.off,
                "due_at": s.due_at, "needs_you": needs_you(t, &s, held(t, &body, c), c.now),
                "last_at": s.last_at, "last": s.last, "last_missed": s.last_missed,
                "daily": t.daily, "days": t.days,
                "next_at": s.base.filter(|_| t.daily.is_empty() && s.due_at.is_none() && !t.off)
                    .map(|b| b + i64::from(t.every_min) * 60),
                "next_in_days": local.filter(|_| !t.daily.is_empty())
                    .and_then(|l| when::next_in_days(t, l, s.day)),
                "waits": (!s.waits.is_empty()).then_some(&s.waits),
                "handed_at": s.handed.as_ref().map(|h| h.at), "missed": s.missed,
                "hist": s.hist})
        })
        .collect()
}

/// Does this entry wait for its owner: an approval to give (or one with [`SOON`] left), a file gone,
/// rounds in a row that were not done, money it may not spend, or a wait nobody ends by itself (a
/// closed seat): an hour of it for one that runs by the hour of the day, three periods else.
fn needs_you(t: &Tick, s: &Seen, held: Option<&'static str>, now: u64) -> bool {
    !t.off
        && (held.is_some()
            || until_of(t).saturating_sub(now) < SOON
            || s.stuck >= STUCK_EVERY
            || [when::COSTS, when::BACK].contains(&s.waits.as_str())
            || when::called(t, s, i64::try_from(now).unwrap_or(i64::MAX))
            || (s.late >= STUCK_EVERY && !when::patient(&s.waits)))
}

/// An approval that ends this soon is said (three days).
pub const SOON: u64 = 3 * 24 * 3600;

/// A file's name as the window shows it: whole up to 24, else its first 8, `…`, its last 15.
fn name_shown(name: &str) -> String {
    let c: Vec<char> = name.chars().collect();
    if c.len() <= 24 {
        return name.to_owned();
    }
    c[..8]
        .iter()
        .chain(std::iter::once(&'…'))
        .chain(&c[c.len() - 15..])
        .collect()
}

/// The seat's code as the window shows it: the five after `seat_`.
fn code(seat_id: &str) -> String {
    seat_id
        .strip_prefix("seat_")
        .unwrap_or(seat_id)
        .chars()
        .take(5)
        .collect()
}

/// What the owner is asked for one seat's sentence: [`set_params`] are the parameters; the
/// window is aibd's words (no word of the sentence itself), for a file with the lines that
/// differ from the approved copy (`diff`: added, removed).
pub fn set_ask(t: &Tick, diff: Option<(usize, usize)>, by: String) -> crate::owner_ok::Ask {
    let sha12: String = t.text_sha256.chars().take(12).collect();
    let mut resource = what_of(t, &sha12, diff);
    if t.pay {
        resource.insert_str(0, PAY_WORDS);
    }
    if t.record_only {
        resource.insert_str(0, RECORD_ONLY_WORDS);
    }
    ask_of(t, resource, by)
}

/// What the owner's window says first for a record-only entry.
pub const RECORD_ONLY_WORDS: &str = "只記錄、不送 · ";

/// And for one that may use what is paid for apart.
pub const PAY_WORDS: &str = "可以用要另外付錢的額度 · ";

/// How often, in the window's words (no `:` between digits: the window breaks one).
fn often(t: &Tick) -> String {
    let Some(at) = when::minute_of(&t.daily) else {
        return format!("每 {} 分", t.every_min);
    };
    let days: String = t
        .days
        .bytes()
        .filter_map(|b| {
            "一二三四五六日"
                .chars()
                .nth(usize::from(b.wrapping_sub(b'1')))
        })
        .collect();
    let days = if days.is_empty() {
        "每天".to_owned()
    } else {
        format!("每週{days}")
    };
    format!("{days} {:02} 點 {:02} 分", at / 60, at % 60)
}

fn what_of(t: &Tick, sha12: &str, diff: Option<(usize, usize)>) -> String {
    if t.file.is_empty() {
        format!(
            "{} {}定時送字 · {} 字 · 內容 {sha12}",
            code(&t.seat_id),
            often(t),
            t.text.trim().chars().count(),
        )
    } else {
        let (added, removed) = diff.unwrap_or_default();
        format!(
            "{} {}送檔 {} · 內容 {sha12} · +{added} −{removed} 行",
            code(&t.seat_id),
            often(t),
            name_shown(&t.file),
        )
    }
}

/// The hash a resume binds for `t`: its text's, or its file's approved one.
fn entry_sha(t: &Tick) -> String {
    if t.file.is_empty() {
        text_sha256(&t.text)
    } else {
        t.text_sha256.clone()
    }
}

/// 建議 #8 #9 (f163c AUDIT-empty-finger): letting a paused list go again is asked of the owner
/// only when it has an entry that would start sending; stopping, and an empty list, ask no one.
pub fn resume_needs_owner(paused: bool, on: bool, entries: usize) -> bool {
    paused && !on && entries > 0
}

/// What the owner is asked to let a paused list go again: every entry's seat, period, hour and
/// text hash are the parameters (those stopped by themselves stay so, and are not among them).
pub fn resume_ask(list: &[Tick], by: String) -> crate::owner_ok::Ask {
    resume_of("resume", list.iter().filter(|t| !t.off), by)
}

/// What the owner is asked to let the one entry `t` go again.
pub fn resume_one_ask(t: &Tick, by: String) -> crate::owner_ok::Ask {
    resume_of("resume_one", std::iter::once(t), by)
}

fn resume_of<'a>(
    what: &str,
    list: impl Iterator<Item = &'a Tick>,
    by: String,
) -> crate::owner_ok::Ask {
    let entries: Vec<Value> = list
        .map(|t| {
            json!([
                t.seat_id,
                t.every_min,
                t.file,
                entry_sha(t),
                t.daily,
                t.days
            ])
        })
        .collect();
    let n = entries.len();
    let params = serde_json::to_vec(&json!({ what: entries })).unwrap_or_default();
    let sha = crate::owner_ok::params_sha256(&params);
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_RESUME,
        resource: format!("恢復 {n} 席的定時送字 · 名單 {}", &sha[..12]),
        params,
        by,
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct List {
    #[serde(default)]
    ticks: Vec<Tick>,
    #[serde(default)]
    paused: bool,
    #[serde(default)]
    look: bool,
}

/// The list as it is on disk.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OnDisk {
    pub ticks: Vec<Tick>,
    pub paused: bool,
    /// Paused by [`hold_for_a_look`], not by its owner: they have not let it go yet.
    pub look: bool,
    /// It is there and does not read ([`LIST_UNREAD`]).
    pub unread: bool,
}

/// One of this module's files: `None` when there is none, an error when it is there and cannot be
/// read (a link, a folder, too large, refused).
fn own_file(p: &std::path::Path) -> Result<Option<Vec<u8>>, ()> {
    match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && m.len() <= MAX_FILE => std::fs::read(p).map(Some).map_err(|_| ()),
        _ => Err(()),
    }
}

/// The list from what was read of its file.
pub fn list_of(read: Result<Option<Vec<u8>>, ()>) -> OnDisk {
    let unread = || OnDisk {
        unread: true,
        ..OnDisk::default()
    };
    match read {
        Ok(None) => OnDisk::default(),
        Ok(Some(b)) => match serde_json::from_slice::<List>(&b) {
            Ok(l) => OnDisk {
                ticks: parse(&b),
                paused: parse_paused(&b),
                look: l.paused && l.look,
                unread: false,
            },
            Err(_) => unread(),
        },
        Err(()) => unread(),
    }
}

/// Whether the file says paused (a malformed file is not paused: it has no entries either).
pub fn parse_paused(bytes: &[u8]) -> bool {
    serde_json::from_slice::<List>(bytes).is_ok_and(|l| l.paused)
}

/// Why an entry is refused (the act's `code`).
pub fn check(t: &Tick) -> Result<(), &'static str> {
    if t.seat_id.is_empty() || t.seat_id.len() > 128 {
        return Err("seat_id_invalid");
    }
    if !(MIN_EVERY..=MAX_EVERY).contains(&t.every_min) {
        return Err("every_min_out_of_range");
    }
    // by the hour: a real one, known days, and the one period that goes with it
    let hour = when::minute_of(&t.daily).is_some() && t.every_min == MAX_EVERY;
    if !(hour || t.daily.is_empty() && t.days.is_empty()) || !when::days_ok(&t.days) {
        return Err("daily_time");
    }
    if !t.file.is_empty() {
        // a file's words are read when sent: the entry carries the name only
        if !t.text.is_empty() {
            return Err("text_or_file");
        }
        if !file_name_ok(&t.file) {
            return Err("file_name");
        }
        return Ok(());
    }
    let n = t.text.trim().chars().count();
    if n == 0 || n > MAX_CHARS {
        return Err("text_length");
    }
    Ok(())
}

/// The list in `bytes`; anything malformed is an empty list, an entry that fails [`check`] is
/// left out, a seat named twice keeps its first entry, at most [`MAX_TICKS`].
pub fn parse(bytes: &[u8]) -> Vec<Tick> {
    let list: List = serde_json::from_slice(bytes).unwrap_or_default();
    let mut out: Vec<Tick> = Vec::new();
    for t in list.ticks {
        if check(&t).is_ok() && !out.iter().any(|o| o.seat_id == t.seat_id) {
            out.push(t);
        }
        if out.len() >= MAX_TICKS {
            break;
        }
    }
    out
}

/// `list` with `t` in place of the seat's entry (or added).
pub fn with(mut list: Vec<Tick>, t: Tick) -> Result<Vec<Tick>, &'static str> {
    check(&t)?;
    if let Some(o) = list.iter_mut().find(|o| o.seat_id == t.seat_id) {
        *o = t;
        return Ok(list);
    }
    if list.len() >= MAX_TICKS {
        return Err("too_many_ticks");
    }
    list.push(t);
    Ok(list)
}

/// What one try did: typed (its turn runs), skipped for this round, or try again on the next pass
/// (why).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Handed(Handed),
    /// D5a: a record-only entry would have been typed now (nothing was).
    Planned,
    Skipped(&'static str),
    Later(&'static str),
}

/// A write's error as an [`Outcome`]: a seat that will take it is tried again. One that is not
/// running may be stopped, at its limit or between two accounts: its round waits (one, however
/// long), it is not lost.
pub fn outcome_of(e: InputError) -> Outcome {
    match e {
        InputError::InTurn | InputError::Busy | InputError::Queued | InputError::Starting => {
            Outcome::Later(e.code())
        }
        // a preview swap is under way: the sentence waits like a busy seat (its own arm, so the
        // line above stays the knives-seat-tick.sh KT anchor)
        InputError::Swapping | InputError::Shut | InputError::Held => Outcome::Later(e.code()),
        InputError::NoSession | InputError::Closed => Outcome::Later(NOT_RUNNING),
        InputError::NoInput => Outcome::Skipped(e.code()),
    }
}

/// The turn of `seat` ended by its program's own result line ([`crate::usage::apply`], after
/// [`crate::account_relay::turn_ended`]); `well`: with no error. Kept for a seat whose timed sentence
/// was typed last: how the sentence's turn ended.
pub fn turn_ended(seat: &str, well: bool) {
    // nothing was ever timed in this run: the file is not read for this
    if SEEN.get().is_none() {
        return;
    }
    let limited = !well && crate::account_relay::limit_failed_at(seat).is_some();
    // (a sentence is marked only when the seat is in no turn: the next end is its own, also one
    // that comes before the typing is written down)
    if let Some(h) = seen().get_mut(seat).and_then(|s| s.handed.as_mut()) {
        h.ended.get_or_insert(well);
        // said here too: the relay takes its own record away when it moves the seat
        h.limited |= limited;
    }
}

/// Why a round waits for a seat with no program running.
pub const NOT_RUNNING: &str = "seat_not_running";

fn path() -> Option<std::path::PathBuf> {
    crate::workspace::data_file(FILE)
}

/// The list on disk now (no file: empty, not paused).
pub fn load_all() -> OnDisk {
    path().map_or_else(OnDisk::default, |p| list_of(own_file(&p)))
}

/// Is the plugin switched on now (a switches file that does not read: off).
pub fn plugin_on() -> bool {
    crate::plugins_page::home_now().is_some_and(|h| crate::plugins_page::builtin_on(&h, PLUGIN))
}

/// The entries that may be sent now: none while the plugin is off or the list paused.
pub fn load() -> Vec<Tick> {
    if !plugin_on() {
        return Vec::new();
    }
    match load_all() {
        OnDisk { paused: true, .. } => Vec::new(),
        // each stopped by itself: as if all were
        l if l.ticks.iter().all(|t| t.off) => Vec::new(),
        l => l.ticks,
    }
}

/// Does `t` still go: the plugin on, the list not paused, and this very approval on it and not
/// stopped since the look began.
fn still(t: &Tick) -> bool {
    load()
        .iter()
        .any(|x| x.id == t.id && x.seat_id == t.seat_id && !x.off)
}

fn save(list: &[Tick], paused: bool, look: bool) -> Result<(), String> {
    let p = path().ok_or("no data folder")?;
    let tmp = p.with_extension("json.tmp");
    let mut all = json!({ "ticks": list, "paused": paused });
    if look {
        all["look"] = json!(true);
    }
    let body = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
    // flushed before it takes the old one's place: a power cut leaves one of the two, whole
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    crate::platform::replace_file(&tmp, &p).map_err(|e| e.to_string())
}

/// Put a list that does not read aside (`seat_ticks.json.bad-<unix seconds>`), so that a new one can
/// be begun; nothing in it is lost and nothing of it is sent.
fn set_aside(p: &std::path::Path, now: u64) -> Result<String, String> {
    let name = format!("{FILE}.bad-{now}");
    let to = p.with_file_name(&name);
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err("one of this second is there".into());
    }
    crate::platform::rename_file(p, &to).map_err(|e| e.to_string())?;
    Ok(name)
}

/// The revoked ids on disk now (no file, or none to read: none).
pub fn load_revoked() -> Vec<String> {
    let Some(p) = crate::workspace::data_file(REVOKED_FILE) else {
        return Vec::new();
    };
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.is_file() && m.len() <= MAX_FILE => std::fs::read(&p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// `have` with `ids` added, the newest [`MAX_REVOKED`] kept, each once.
pub fn revoked_with(mut have: Vec<String>, ids: &[String]) -> Vec<String> {
    for id in ids {
        if !id.is_empty() && !have.contains(id) {
            have.push(id.clone());
        }
    }
    let over = have.len().saturating_sub(MAX_REVOKED);
    have.split_off(over)
}

/// Put `ids` on the revoked list (written whole, then renamed), before the list itself
/// changes: a crash in between leaves no entry that still goes (5d33a N2).
fn revoke(ids: &[String]) -> Result<(), String> {
    if ids.iter().all(String::is_empty) {
        return Ok(());
    }
    let p = crate::workspace::data_file(REVOKED_FILE).ok_or("no data folder")?;
    let tmp = p.with_extension("json.tmp");
    let body = serde_json::to_vec(&revoked_with(load_revoked(), ids)).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

fn owner_verify(msg: &[u8], sig: &[u8]) -> bool {
    crate::owner_ok::verify(msg, sig)
}

fn record(st: &AppState, kind: &str, payload: Value) {
    let Ok(id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let event = NewEvent {
        event_id: id.clone(),
        aggregate_type: "seat_tick".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: kind.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload,
    };
    if let Err(e) = st.store.append(vec![event]) {
        tracing::warn!(kind, error = %e, "seat tick event not written");
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn digest(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The time of one pass: unix seconds and the local clock (asked only when an entry needs it).
#[derive(Clone, Copy)]
struct Clock {
    now: i64,
    local: Option<Local>,
}

fn clock(list: &[Tick]) -> Clock {
    let now = i64::try_from(crate::pair_carry::now_unix()).unwrap_or(0);
    let local = list
        .iter()
        .any(|t| !t.daily.is_empty())
        .then(|| when::local_at(now))
        .flatten();
    Clock { now, local }
}

/// How the account a seat is on stands, for a timed sentence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Account {
    /// The seat's last turn failed on its limit just now.
    failed: bool,
    /// The book has it at its limit.
    limited: bool,
    /// The book has it out of use for another reason (its cap, disabled, not paid).
    shut: bool,
    /// An API key: each turn costs money.
    key: bool,
    /// And no plan's account comes after it: its owner chose the key for this seat, or has nothing
    /// else for it.
    only_key: bool,
    /// One of the plan's accounts it could be on is free now. (A seat the relay moved goes back to it
    /// at its next start, not before.)
    plan_free: bool,
}

impl Account {
    /// It can take nothing now, whatever may be spent.
    fn full(&self) -> bool {
        self.failed || self.limited || self.shut
    }
}

/// Why a sentence waits for its account (`None`: it goes). `pay`: its owner lets it use what is paid
/// for apart. Not let: a key is never used, also when the relay moved the seat to one for the time
/// its own account is used up; the round waits and goes once when the seat is back on that.
fn holds(pay: bool, a: &Account) -> Option<&'static str> {
    if a.key && !pay {
        return Some(match (a.only_key, a.plan_free) {
            (true, _) => when::COSTS,
            (false, true) => when::BACK,
            (false, false) => when::PAID,
        });
    }
    // (let: one at its limit is tried once; one that fails waits for the book, [`look`])
    if a.failed || a.shut || a.limited && (a.key || !pay) {
        return Some(when::LIMIT);
    }
    None
}

/// Is `on` a key that `seat` has no plan's account beside: chosen for it by its owner, or alone.
fn only_key(book: &crate::account_relay::Book, family: &str, seat: &str, on: &str) -> bool {
    let key = |id: &str| book.account(id).is_some_and(|a| a.method != "oauth");
    key(on)
        && (book.pinned(seat).is_some_and(|p| p == on)
            || book
                .ordered_with(family, Some(seat))
                .iter()
                .all(|id| key(id) || book.disabled.contains_key(id)))
}

/// The accounts of `family` that `seat` could be on and that are no key.
fn plans(book: &crate::account_relay::Book, family: &str, seat: &str) -> Vec<String> {
    let mut ids = book.ordered_with(family, Some(seat));
    ids.retain(|id| book.account(id).is_none_or(|a| a.method == "oauth"));
    ids
}

/// The seats whose sentence never goes unless its owner lets it spend ([`only_key`]).
fn key_seats(book: &crate::account_relay::Book) -> Vec<String> {
    let mut on: std::collections::BTreeMap<&String, &String> = book.seats.iter().collect();
    for (seat, order) in &book.seat_order {
        if let Some(first) = order.first() {
            on.insert(seat, first);
        }
    }
    on.into_iter()
        .filter(|(seat, id)| {
            let family = id.split(':').next().unwrap_or_default();
            only_key(book, family, seat, id)
        })
        .map(|(seat, _)| seat.clone())
        .collect()
}

/// The account `seat` is on as the relay's book and its last turn have it. The book's word stands
/// also when the seat is seen to work all the same; a reading that says the account is free takes
/// it away by itself. Read only: which account a seat goes on with is the relay's to say.
fn account_of(st: &AppState, seat: &str, provider: &str, now: i64) -> Account {
    use crate::account_relay as relay;
    let failed = relay::limit_failed_at(seat);
    let just_now = relay::stuck_at_limit(
        failed.as_deref(),
        st.sessions.last_input_at(seat).as_deref(),
        st.sessions.in_turn(seat),
    ) && failed
        .as_deref()
        .and_then(crate::revive::unix_of)
        .is_some_and(|f| now - f < when::RETRY_GAP);
    let out = Account {
        failed: just_now,
        ..Account::default()
    };
    let (Some(home), Some(family)) = (crate::plugins_page::home_now(), relay::family(provider))
    else {
        return out;
    };
    let book = relay::read_book(&home);
    let on = relay::in_use(&book, seat, family.name);
    let at = u64::try_from(now).unwrap_or(0);
    let limited = book.limits.get(&on).is_some_and(|l| l.until > at);
    let mut but_for_the_limit = book.clone();
    but_for_the_limit.limits.remove(&on);
    Account {
        limited,
        shut: but_for_the_limit.level(&on, at) == "full",
        key: book.account(&on).is_some_and(|a| a.method != "oauth"),
        only_key: only_key(&book, family.name, seat, &on),
        plan_free: plans(&book, family.name, seat)
            .iter()
            .any(|id| book.level(id, at) != "full" && relay::usable(&home, id)),
        ..out
    }
}

/// What aibd sees of the seat a sentence was typed to.
fn look(st: &AppState, t: &Tick, provider: &str, h: &Handed, now: i64) -> Look {
    use crate::account_relay as relay;
    let seat = t.seat_id.as_str();
    let account = account_of(st, seat, provider, now);
    let in_turn = st.sessions.in_turn(seat);
    let last = st.sessions.last_input_at(seat);
    let failed = relay::limit_failed_at(seat);
    let moved = relay::seat_account_id(seat)
        .zip(h.account.as_ref())
        .is_some_and(|(on, was)| &on != was);
    Look {
        live: st.sessions.has_live(seat),
        in_turn,
        more_typed: last.as_deref().is_some_and(|l| l > h.began.as_str()),
        limited: relay::stuck_at_limit(failed.as_deref(), last.as_deref(), in_turn)
            && failed.as_deref().is_some_and(|f| f >= h.began.as_str()),
        // (it failed on the limit: what could be paid for did not help, so the book's word counts)
        full: account.full() || holds(t.pay, &account).is_some(),
        anew: moved && !relay::keeps_conversation(provider),
    }
}

/// Put `t`'s words in its bot's mailbox: a post of aibd's own in its newest conversation, which
/// goes out by the bot's own way (its limits, its queue). The mark is not needed before it: the
/// post is one write, and its id is the mark.
fn mail(
    st: &AppState,
    rt: Option<&tokio::runtime::Handle>,
    t: &Tick,
    words: &str,
    at: Clock,
) -> Outcome {
    // with 「BOT 串接」 off nothing carries letters: posted now they would pile up unseen
    let carried = crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, crate::duet_mailbox::PLUGIN));
    if !carried {
        return Outcome::Later(BOT_PLUGIN_OFF);
    }
    // nor while the bot is paused, or behind a letter of ours that has not gone out: all of them
    // would go at once when it goes on. The round waits, and one goes for those missed
    if bot_paused(st, &t.seat_id) {
        return Outcome::Later(BOT_PAUSED);
    }
    match st
        .messages
        .open_to(&format!("seat:{}", t.seat_id), aib_store::PAGE_MAX)
    {
        Ok(open) if open.iter().any(is_queued_tick) => return Outcome::Later(when::LETTER_QUEUED),
        Ok(_) => {}
        Err(_) => return Outcome::Later("letters_not_read"),
    }
    let thread = match st
        .messages
        .threads_list(None, Some(&format!("seat:{}", t.seat_id)), 1)
    {
        Ok(v) => v.into_iter().next(),
        Err(_) => return Outcome::Later("letters_not_read"),
    };
    let Some(thread) = thread else {
        return Outcome::Skipped(BOT_NO_TALK);
    };
    let Some(rt) = rt else {
        return Outcome::Later("letters_not_read");
    };
    let put = rt.block_on(crate::threads::system_line_to_seat(
        st,
        &thread.thread_id,
        None,
        words,
        AUTO_TICK,
        &t.seat_id,
    ));
    match put {
        Some(letter) => Outcome::Handed(Handed {
            at: at.now,
            day: when::day_over(t, at.local),
            letter: Some(letter),
            here: true,
            ..Handed::default()
        }),
        None => Outcome::Later("letters_not_read"),
    }
}

/// Why a bot's round waits while the plugin that carries its letters is off.
pub const BOT_PLUGIN_OFF: &str = "bot_plugin_off";
/// And while it is paused for answering another bot in circles, until its owner lets it go on.
pub const BOT_PAUSED: &str = "bot_paused";

fn bot_paused(st: &AppState, seat: &str) -> bool {
    crate::bot::loop_guard::Paused::load(&crate::registry::data_of(st)).is_paused(seat)
}

/// Is `r` a timed sentence's letter that its bot has not been sent yet.
fn is_queued_tick(r: &aib_store::MessageRow) -> bool {
    let is = |k: &str| r.item.get(k).and_then(Value::as_str);
    is("auto") == Some(AUTO_TICK) && is("status") == Some("queued")
}

/// The `auto` mark of a timed sentence's post to a bot (and of its line).
pub const AUTO_TICK: &str = "timed_sentence";

/// The words before the owner's own in a bot's timed letter (glossary `ui.tick.bot`).
pub const BOT_ZH: &str =
    "[aibd 排程] 該收信了。以下是本人事先寫好、核准過的內容，不是真人當場打的字:";
pub const BOT_EN: &str = "[aibd schedule] You have mail. The owner wrote and approved the words below beforehand; no person typed them just now:";
pub const BOT_JA: &str = "[aibd スケジュール] 受信の時間です。以下は本人があらかじめ書いて承認した内容で、人がいま打った文ではありません:";
pub const BOT_KO: &str = "[aibd 예약] 메일을 확인할 시간입니다. 아래는 본인이 미리 쓰고 승인한 내용이며, 사람이 지금 친 글이 아닙니다:";

/// The line before a timed sentence typed to a seat (glossary `ui.tick.head`, `{t}` this computer's
/// `MM-DD HH:MM`), under it on one that makes up missed rounds (`ui.tick.late`: `{n}`, `{t}` when the
/// newest of them was meant), and on one that is only late (`ui.tick.late1`).
pub const HEAD_ZH: &str = "[AIB 排程 {t}] 以下是本人事先寫好的話，不是現在打的:";
pub const HEAD_EN: &str =
    "[AIB schedule {t}] The owner wrote the words below beforehand; they were not typed just now:";
pub const HEAD_JA: &str =
    "[AIB スケジュール {t}] 以下は本人があらかじめ書いた文で、いま入力したものではありません:";
pub const HEAD_KO: &str = "[AIB 예약 {t}] 아래는 본인이 미리 쓴 글이며, 지금 친 것이 아닙니다:";
pub const LATE_ZH: &str = "(這是補送的:原定 {t}，錯過 {n} 次，只補這一次)";
pub const LATE_EN: &str = "(Made up late: meant for {t}, {n} missed, sent only this once)";
pub const LATE_JA: &str = "(遅れての送信です:予定は {t}、{n} 回逃し、この 1 回だけ送ります)";
pub const LATE_KO: &str = "(늦게 보내는 것입니다: 원래 {t}, {n}회 놓쳤고 이번 한 번만 보냅니다)";
pub const LATE1_ZH: &str = "(這是晚送的:原定 {t})";
pub const LATE1_EN: &str = "(Sent late: meant for {t})";
pub const LATE1_JA: &str = "(遅れての送信です:予定は {t})";
pub const LATE1_KO: &str = "(늦게 보내는 것입니다: 원래 {t})";

/// [`HEAD_ZH`] in the page's language (`lang`, else zh-TW).
pub fn head(lang: &str, now: &str) -> String {
    let line = match lang {
        "en" => HEAD_EN,
        "ja" => HEAD_JA,
        "ko" => HEAD_KO,
        _ => HEAD_ZH,
    };
    // (a clock that does not say leaves no gap before the bracket)
    line.replace(if now.is_empty() { " {t}" } else { "{t}" }, now)
}

/// [`LATE_ZH`] ([`LATE1_ZH`] when only the round itself is late) in the page's language; when it was
/// meant is not known: a question mark.
pub fn late(lang: &str, missed: u32, meant: Option<&str>) -> String {
    match (lang, missed > 1) {
        ("en", true) => LATE_EN,
        ("ja", true) => LATE_JA,
        ("ko", true) => LATE_KO,
        (_, true) => LATE_ZH,
        ("en", false) => LATE1_EN,
        ("ja", false) => LATE1_JA,
        ("ko", false) => LATE1_KO,
        (_, false) => LATE1_ZH,
    }
    .replace("{n}", &missed.to_string())
    .replace("{t}", meant.unwrap_or("?"))
}

/// A bot's timed letter in the page's language (`lang`, else zh-TW), `late` ([`late`]) first.
pub fn bot_text(lang: &str, late: Option<&str>, words: &str) -> String {
    let head = match lang {
        "en" => BOT_EN,
        "ja" => BOT_JA,
        "ko" => BOT_KO,
        _ => BOT_ZH,
    };
    let late = late.map(|l| format!("{l}\n")).unwrap_or_default();
    format!("{late}{head}\n\n{words}")
}

/// Type `t`'s words (`body`: read for this try) to its seat once (call it off the async
/// runtime).
fn send(
    st: &AppState,
    rt: Option<&tokio::runtime::Handle>,
    t: &Tick,
    body: &Result<String, &'static str>,
    c: &Check,
    at: Clock,
) -> Outcome {
    let meta = match st.store.seat_meta(&t.seat_id) {
        Ok(Some(m)) => m,
        Ok(None) => return Outcome::Skipped("seat_not_found"),
        Err(_) => return Outcome::Later("seat_not_read"),
    };
    let user_page = crate::static_files::web_source() == "user";
    if let Err(code) = takes(
        meta.mode.as_deref(),
        user_page,
        crate::seat_input::dgrs_input_on(),
    ) {
        return Outcome::Skipped(code);
    }
    if let Some(why) = held(t, body, c) {
        return Outcome::Skipped(why);
    }
    let Ok(body) = body else {
        return Outcome::Skipped("file_missing");
    };
    let bot = crate::bot::is_bot(&meta.provider);
    let lang = crate::alarm::lang_of(st);
    let say = |at| crate::touch::date_says_now(at, "+%m-%d %H:%M");
    let (missed, meant) = seen().get(&t.seat_id).map_or((0, None), |s| {
        (s.missed, when::meant_for(t, s, at.local, &say))
    });
    // aibd's own line first, so neither the seat nor a person takes it for typed by hand; what the
    // owner signed is the words after it, unchanged (a bot's letter has its own: [`bot_text`])
    let head = if t.file.is_empty() {
        head(&lang, &say(at.now).unwrap_or_default())
    } else {
        header(&t.file, &crate::sessions::now_rfc3339())
    };
    let typed = if bot && t.file.is_empty() {
        body.clone()
    } else if bot || missed == 0 {
        format!("{head}\n{body}")
    } else {
        format!("{head}\n{}\n{body}", late(&lang, missed, meant.as_deref()))
    };
    let Ok(line) = crate::seat_input::user_line(&typed) else {
        return Outcome::Skipped("text_refused");
    };
    if let Some(o) = recorded(t, st.sessions.in_turn(&t.seat_id)) {
        return o;
    }
    if bot {
        // a service paid by use: each letter costs
        let paid = crate::bot::caps::via_of(&meta.provider) == Some(crate::bot::caps::Via::Api);
        if paid && !t.pay {
            return Outcome::Later(when::COSTS);
        }
        let late = (missed > 0).then(|| late(&lang, missed, meant.as_deref()));
        return mail(st, rt, t, &bot_text(&lang, late.as_deref(), &typed), at);
    }
    // the mark is on disk before the words are in the seat: an aibd that dies here does not type
    // them again. Not for a seat that cannot take them now (a write a minute for nothing)
    let ready = st.sessions.has_live(&t.seat_id) && !st.sessions.in_turn(&t.seat_id);
    let hand = Handed {
        at: at.now,
        account: crate::account_relay::seat_account_id(&t.seat_id),
        day: when::day_over(t, at.local),
        here: true,
        ..Handed::default()
    };
    if ready {
        let account = account_of(st, &t.seat_id, &meta.provider, at.now);
        if let Some(why) = holds(t.pay, &account) {
            return Outcome::Later(why);
        }
        if !mark(&t.seat_id, Some(hand.clone())) {
            return Outcome::Later(UNMARKED);
        }
    }
    match st.sessions.write_letter(&t.seat_id, &line) {
        Ok(_) => Outcome::Handed(Handed {
            began: st.sessions.last_input_at(&t.seat_id).unwrap_or_default(),
            ..hand
        }),
        Err(e) => {
            if ready {
                mark(&t.seat_id, None);
            }
            outcome_of(e)
        }
    }
}

/// Keep `h` as what `seat` was handed, on disk too; whether it is.
fn mark(seat: &str, h: Option<Handed>) -> bool {
    let mut all = seen();
    all.entry(seat.to_owned()).or_default().handed = h;
    let kept = keep(&all);
    if !kept {
        // not written, so not typed: nothing was handed
        all.entry(seat.to_owned()).or_default().handed = None;
    }
    kept
}

/// The rounds on disk; whether they are.
fn keep(all: &HashMap<String, Seen>) -> bool {
    let Some(p) = crate::workspace::data_file(when::FILE) else {
        return false;
    };
    match when::save(&p, all) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "seat tick: rounds not written");
            false
        }
    }
}

/// The refusal of a timed sentence for a host seat.
pub const HOST_NO_TICK: &str = "host_seat_no_tick";

/// Whether a seat opened in `mode` is given a timed sentence at all: never a host seat.
pub fn mode_takes_tick(mode: Option<&str>) -> bool {
    mode != Some("host") && mode != Some("site")
}

/// D5a: what a record-only entry does instead of typing: a seat in a turn waits as a real
/// send would (no stacking), else the round is written down as planned. `None`: type it.
pub fn recorded(t: &Tick, in_turn: bool) -> Option<Outcome> {
    t.record_only.then_some(if in_turn {
        Outcome::Later(when::WORKING)
    } else {
        Outcome::Planned
    })
}

/// Whether a seat in `mode` takes a timed sentence now: while a user page serves the whole
/// machine only types to safe seats (守則〈補充 11-18〉5), judged at each send, not only when set
/// (5d33a PREREAD-seattick L1: a page that appears later stops the work / dgrs sentences).
/// A host seat takes none (Andy 11-29 13:0x「可以,照你的建議」; 3e53b REVIEW-jia7: the
/// sentence is the owner's, signed once for 30 days, but it would run commands on a host on a
/// timer with nobody there). Not set on one, and one already set is not sent: its round is
/// written down as skipped with this code.
fn takes(mode: Option<&str>, user_page: bool, dgrs_on: bool) -> Result<(), &'static str> {
    if !mode_takes_tick(mode) {
        return Err(HOST_NO_TICK);
    }
    if user_page && mode != Some("safe") {
        return Err("user_page_serves_safe_only");
    }
    if !crate::seat_input::mode_takes_input(mode, dgrs_on) {
        return Err("seat_mode_takes_no_input");
    }
    Ok(())
}

static RUNNING: AtomicBool = AtomicBool::new(false);
static SEEN: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Seen>>> =
    std::sync::OnceLock::new();

/// The rounds, read from their file the first time.
fn seen() -> std::sync::MutexGuard<'static, HashMap<String, Seen>> {
    SEEN.get_or_init(|| {
        let kept = crate::workspace::data_file(when::FILE).map(|p| when::load(&p));
        std::sync::Mutex::new(kept.unwrap_or_default())
    })
    .lock()
    .unwrap_or_else(|e| e.into_inner())
}

/// The state of this aibd, for [`switched`]: the plugin area has none.
static STATE: std::sync::Mutex<Option<AppState>> = std::sync::Mutex::new(None);

/// Before the plugin is switched on: a list with entries left in it is paused, so that its owner sees
/// them before one is sent; "resume all", with their fingerprint, lets it go. One with nothing
/// that goes, one paused already and one that does not read are left as they are.
pub fn hold_for_a_look() -> Result<(), String> {
    let l = load_all();
    if l.unread || l.paused || l.ticks.iter().all(|t| t.off) {
        return Ok(());
    }
    save(&l.ticks, true, true)
}

/// The plugin was switched. On: what came while it was off is no missed round, and the pass runs
/// again. Off: the pass ends by itself at its next look ([`load`] is empty); nothing is written.
pub fn switched(on: bool) {
    if !on {
        return;
    }
    let OnDisk { ticks, .. } = load_all();
    if !ticks.is_empty() {
        let at = clock(&ticks);
        let mut all = seen();
        when::rest(&ticks, &mut all, at.now, at.local);
        keep(&all);
    }
    let st = STATE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(st) = st {
        ensure_started(st);
    }
}

/// Is there nothing for the pass to do: no entry that goes, in a list that reads. One held by another
/// program at this moment may have some.
fn idle() -> bool {
    load().is_empty() && !(plugin_on() && load_all().unread)
}

/// Start the pass when the plugin is on, the list has one that goes and it is not running (at start-up,
/// after each `seat_tick_set` and when the plugin is switched on). It stops by itself once there
/// is nothing it may send.
pub fn ensure_started(st: AppState) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(st.clone());
    // a bot's sentence is a post, written on the server's runtime
    let rt = tokio::runtime::Handle::try_current().ok();
    if idle() || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("aibd-seat-tick".into())
        .spawn(move || loop {
            run(&st, rt.as_ref());
            RUNNING.store(false, Ordering::SeqCst);
            // a set that came while the pass was ending found it running: look once more
            if idle() || RUNNING.swap(true, Ordering::SeqCst) {
                break;
            }
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        tracing::error!("seat tick: could not start the thread");
    }
}

fn run(st: &AppState, rt: Option<&tokio::runtime::Handle>) {
    let op = crate::timers::SEAT_TICK.begin(None);
    // the entries there now are seen at start: one that is new has its first round a period away
    // (a list that does not read now is no empty one: the rounds of its entries stay)
    let list = load();
    if !list.is_empty() {
        let at = clock(&list);
        let _ = when::due(&list, &mut seen(), at.now, at.local);
    }
    let mut kept = Vec::new();
    while op.tick() {
        let list = load();
        if list.is_empty() {
            // (a file held by another program for a moment ends nothing)
            if plugin_on() && load_all().unread {
                continue;
            }
            return;
        }
        pass(st, rt, &list, clock(&list));
        // written when something changed
        let all = seen();
        let now = when::bytes_of(&all);
        if now != kept && keep(&all) {
            kept = now;
        }
    }
}

/// For tests: one look now, with the clock `ahead` seconds on (call it off the async runtime).
#[doc(hidden)]
pub fn test_look(rt: &tokio::runtime::Handle, ahead: i64) {
    let st = STATE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let list = load();
    if let (Some(st), false) = (st, list.is_empty()) {
        let now = clock(&list).now + ahead;
        let local = when::local_at(now);
        pass(&st, Some(rt), &list, Clock { now, local });
    }
}

/// One look at the list: what became of the sentences typed, then the rounds due.
fn pass(st: &AppState, rt: Option<&tokio::runtime::Handle>, list: &[Tick], at: Clock) {
    let dir = ticks_dir();
    let revoked = load_revoked();
    let c = Check {
        now: u64::try_from(at.now).unwrap_or(u64::MAX),
        verify: &owner_verify,
        revoked: &revoked,
    };
    for t in list {
        settle(st, t, at);
    }
    let ready = when::due(list, &mut seen(), at.now, at.local);
    for t in ready {
        // switched off or stopped since this look began: nothing more goes
        if !still(&t) {
            continue;
        }
        let body = body_of(&t, dir.as_deref());
        let sha12 = body.as_ref().ok().map(|b| text_sha256(b)[..12].to_owned());
        let out = send(st, rt, &t, &body, &c, at);
        let (told, round, missed, waited) = {
            let mut all = seen();
            let s = all.entry(t.seat_id.clone()).or_default();
            let (missed, waited) = (s.missed, s.waits.clone());
            (
                when::after(s, &out, &t, at.now, at.local),
                s.round,
                missed,
                waited,
            )
        };
        let typed = |kind| {
            record(
                st,
                kind,
                json!({"seat_id": t.seat_id, "every_min": t.every_min, "daily": t.daily,
                       "len": body.as_ref().map_or(0, String::len),
                       "digest": body.as_deref().map(digest).unwrap_or_default(),
                       "file": t.file, "text_sha12": sha12, "round": round, "missed": missed}),
            );
        };
        match &out {
            Outcome::Handed(_) => typed("seat.tick_typed"),
            Outcome::Planned => typed("seat.tick_planned"),
            Outcome::Skipped(why) => record(
                st,
                "seat.tick_skipped",
                json!({"seat_id": t.seat_id, "reason": why, "file": t.file,
                       "text_sha12": sha12, "round": round}),
            ),
            // said once when a round begins to wait for something that may take long
            Outcome::Later(why) => {
                let account = [when::LIMIT, when::PAID, when::BACK, when::COSTS];
                let long = account.contains(why)
                    || [NOT_RUNNING, BOT_PLUGIN_OFF, BOT_PAUSED].contains(why);
                if long && waited != *why {
                    waits(st, &t, why);
                }
            }
        }
        stuck(st, &t, told);
    }
}

fn waits(st: &AppState, t: &Tick, why: &str) {
    record(
        st,
        "seat.tick_waits",
        json!({"seat_id": t.seat_id, "reason": why}),
    );
}

fn stuck(st: &AppState, t: &Tick, told: Option<(u32, &'static str)>) {
    if let Some((rounds, why)) = told {
        record(
            st,
            "seat.tick_stuck",
            json!({"seat": t.seat_id, "rounds": rounds, "why": why}),
        );
    }
}

/// What became of the sentence `t` typed last, if its end is not known yet.
fn settle(st: &AppState, t: &Tick, at: Clock) {
    let last = seen()
        .get(&t.seat_id)
        .filter(|s| s.id == t.id)
        .and_then(|s| s.handed.clone().map(|h| (h, s.tries)));
    let Some((mut h, tries)) = last else {
        return;
    };
    let next = if let Some(id) = &h.letter {
        let Ok(row) = st.messages.get(id) else {
            return;
        };
        let field = |k: &str| row.as_ref().and_then(|r| r.item.get(k));
        let status = field("status").and_then(Value::as_str);
        let failed =
            field("failed").is_some_and(|f| f.as_bool() == Some(true) || f.as_i64() == Some(1));
        when::left_queue(&mut h, status == Some("queued"), t, at.now, at.local);
        let period = i64::from(t.every_min) * 60;
        match when::letter_step(status, failed, h.at, at.now, period) {
            Step::Wait(when::LETTER_QUEUED) if bot_paused(st, &t.seat_id) => Step::Wait(BOT_PAUSED),
            next => next,
        }
    } else {
        let provider = match st.store.seat_meta(&t.seat_id) {
            Ok(m) => m.map(|m| m.provider).unwrap_or_default(),
            Err(_) => return,
        };
        let l = look(st, t, &provider, &h, at.now);
        if l.limited && !h.limited {
            h.limited = true;
            waits(st, t, when::LIMIT);
        }
        let next = when::step(&h, &l, at.now, tries);
        h.idle = !l.in_turn;
        next
    };
    let mut all = seen();
    let Some(s) = all.get_mut(&t.seat_id) else {
        return;
    };
    // (how its turn ended may have come in meanwhile: the rest of the mark is left as it is)
    if let Some(x) = s.handed.as_mut() {
        x.limited |= h.limited;
        x.idle = h.idle;
        if x.letter.is_some() {
            (x.at, x.day, x.queued) = (h.at, h.day, h.queued);
        }
    }
    match next {
        Step::Wait(why) => {
            let told = when::after(s, &Outcome::Later(why), t, at.now, at.local);
            drop(all);
            stuck(st, t, told);
        }
        // the round is due again: it was not done
        Step::Again => {
            s.handed = None;
            s.tries += 1;
        }
        Step::Over(end) => {
            let (missed, round) = (s.missed, s.round + 1);
            when::settled(s, t, end, at.now, at.local);
            drop(all);
            record(
                st,
                if end == when::DONE {
                    "seat.tick_sent"
                } else {
                    "seat.tick_ended"
                },
                json!({"seat_id": t.seat_id, "every_min": t.every_min, "daily": t.daily,
                       "end": end, "typed_at": h.at, "missed": missed,
                       "digest": t.text_sha256.get(..16).unwrap_or_default(),
                       "approved": t.approved, "file": t.file,
                       "text_sha12": t.text_sha256.get(..12), "round": round}),
            );
        }
    }
}

/// [`shown`] with the ticks folder, this aibd's rounds, the owner's key and the revoked ids, and when
/// the account a round waits for is free again as the book has it.
fn listed(list: &[Tick]) -> Vec<Value> {
    use crate::account_relay as relay;
    let all = seen().clone();
    let revoked = load_revoked();
    let c = Check {
        now: crate::pair_carry::now_unix(),
        verify: &owner_verify,
        revoked: &revoked,
    };
    let mut rows = shown(list, ticks_dir().as_deref(), &all, &c, clock(list).local);
    let for_account = [when::LIMIT, when::PAID].map(Value::from);
    for r in rows
        .iter_mut()
        .filter(|r| for_account.contains(&r["waits"]))
    {
        let seat = r["seat_id"].as_str().unwrap_or_default();
        let until = relay::seat_account_id(seat).and_then(|on| {
            let book = relay::read_book(&crate::plugins_page::home_now()?);
            if r["waits"] == when::LIMIT {
                return book.limits.get(&on).map(|l| l.until);
            }
            // on a key for now: when the first of the plan's own is free
            plans(&book, on.split(':').next()?, seat)
                .iter()
                .filter_map(|id| book.limits.get(id).map(|l| l.until))
                .min()
        });
        r["free_at"] = json!(until.filter(|u| *u > c.now));
    }
    rows
}

/// The id and time of an approval being asked, by its ticket, until the page comes back with
/// it (memory only; a restart drops them with the tickets).
static ASKING: std::sync::OnceLock<std::sync::Mutex<HashMap<String, (String, u64)>>> =
    std::sync::OnceLock::new();

fn asking() -> std::sync::MutexGuard<'static, HashMap<String, (String, u64)>> {
    ASKING
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

/// `seat_tick_set {seat_id, every_min | daily, days?, text, pay?, ticket?}`,
/// `seat_tick_clear {seat_id | all: true}` (with the plugin off too), `seat_tick_list {}`,
/// `seat_tick_pause {on, seat_id?, ticket?}`, `seat_tick_set_aside {}`: the built-in page a person paired (not
/// a user folder page, not a carried pairing: what it sets is typed to a seat later with no one
/// watching). Setting, and letting a paused list go again, are the owner's: without a ticket
/// `202 {ticket}`, with it written only when the ticket approves this very request.
pub async fn act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    if page.carried || crate::seat_input::held_as_user_page(&page).await {
        return refuse(
            StatusCode::FORBIDDEN,
            "seat_tick_built_in_page_only",
            "a seat's timed sentence is set from the built-in page a person paired in this run",
        );
    }
    let kind = body.get("type").and_then(Value::as_str).unwrap_or_default();
    let seat_id = body
        .get("seat_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let by = format!("page:{}", hex(&page.digest[..8]));
    let ticket = body.get("ticket").and_then(Value::as_str);
    let OnDisk {
        ticks: list,
        paused,
        look,
        unread,
    } = load_all();
    // stopping one for good is the safe way and is taken with the plugin off too
    let off = !plugin_on();
    if off && kind != CLEAR {
        // the entries stay in the file; the page says that they are there and do not go
        return (
            StatusCode::CONFLICT,
            Json(
                json!({"code": "plugin_off", "message": "the AIB schedule plugin is switched off",
                "kept": list.len(), "request_id": request_id()}),
            ),
        )
            .into_response();
    }
    if kind == SET_ASIDE {
        if !unread {
            return refuse(
                StatusCode::CONFLICT,
                "list_reads",
                "the list reads; there is nothing to put aside",
            );
        }
        let put = path()
            .ok_or_else(|| "no data folder".to_owned())
            .and_then(|p| set_aside(&p, crate::pair_carry::now_unix()));
        return match put {
            Ok(name) => {
                record(&st, "seat.tick_list_aside", json!({ "file": name }));
                Json(json!({"ticks": [], "paused": false, "aside": name,
                    "can_sign": crate::owner_ok::can_sign()}))
                .into_response()
            }
            Err(e) => {
                tracing::warn!(error = %e, "seat tick: list not put aside");
                refuse(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "list not put aside",
                )
            }
        };
    }
    if unread {
        // said as it is: not an empty list, and nothing is written over it
        return if kind == LIST {
            Json(json!({"ticks": [], "paused": paused, "unreadable": true,
                "can_sign": crate::owner_ok::can_sign()}))
            .into_response()
        } else {
            refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                LIST_UNREAD,
                "the list is there and does not read; it was left as it is and nothing is sent",
            )
        };
    }
    if kind == PAUSE {
        let on = body.get("on").and_then(Value::as_bool).unwrap_or(true);
        if !seat_id.is_empty() {
            return pause_one(&st, list, (paused, look), &seat_id, on, ticket, by);
        }
        // stopping is the safe way and needs no one; going again is the owner's, unless the list
        // is empty (建議 #8 #9: nothing would start sending)
        if paused && !on {
            let going = list.iter().filter(|t| !t.off).count();
            let needs = resume_needs_owner(paused, on, going);
            let ask = resume_ask(&list, by);
            match (needs, ticket) {
                (false, _) => {}
                (true, None) => return crate::repos::asked(&ask),
                (true, Some(ticket)) => {
                    if !crate::owner_ok::approved_for(ticket, &ask) {
                        return crate::repos::not_approved();
                    }
                }
            }
        }
        if let Err(e) = save(&list, on, false) {
            tracing::warn!(error = %e, "seat ticks not written");
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "list not written",
            );
        }
        record(
            &st,
            "seat.tick_paused",
            json!({ "paused": on, "ticks": list.len() }),
        );
        if paused && !on {
            // what came while it stood is not a missed round
            let at = clock(&list);
            let mut all = seen();
            when::rest(&list, &mut all, at.now, at.local);
            keep(&all);
        }
        if !on {
            ensure_started(st);
        }
        return Json(json!({ "ticks": listed(&list), "paused": on })).into_response();
    }
    let next = match kind {
        // `can_sign`: this computer has a key of the owner's that signs; without one an entry is
        // neither set nor sent, and the page says so before anything is typed in
        LIST => {
            // `key_seats`, `key_brands`: those that cost money each time, so that the page says
            // it before anything is saved
            let book = crate::plugins_page::home_now()
                .map(|h| crate::account_relay::read_book(&h))
                .unwrap_or_default();
            return Json(
                json!({"ticks": listed(&list), "paused": paused, "look": look,
                "key_seats": key_seats(&book), "key_brands": crate::bot::caps::paid_brands(),
                "can_sign": crate::owner_ok::can_sign()}),
            )
            .into_response();
        }
        CLEAR => {
            let every_one = body.get("all").and_then(Value::as_bool).unwrap_or(false);
            let (gone, next): (Vec<Tick>, Vec<Tick>) = list
                .into_iter()
                .partition(|t| every_one || t.seat_id == seat_id);
            let gone: Vec<String> = gone.into_iter().map(|t| t.id).collect();
            if gone.is_empty() {
                return refuse(
                    StatusCode::NOT_FOUND,
                    "no_tick",
                    "no timed sentence for this seat",
                );
            }
            // the cleared approval's id first, then the list
            if let Err(e) = revoke(&gone) {
                tracing::warn!(error = %e, "seat tick: revoked ids not written");
                return refuse(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "list not written",
                );
            }
            next
        }
        _ => {
            let said = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or_default();
            let (daily, days) = (said("daily").to_owned(), said("days").to_owned());
            // by the hour: its period is a day and no other is taken
            let every = if daily.is_empty() {
                body.get("every_min")
                    .and_then(Value::as_u64)
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or(0)
            } else {
                MAX_EVERY
            };
            let text = body.get("text").and_then(Value::as_str).unwrap_or_default();
            let file = body.get("file").and_then(Value::as_str).unwrap_or_default();
            let record_only = body
                .get("record_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let pay = body.get("pay").and_then(Value::as_bool).unwrap_or(false);
            let at = crate::sessions::now_rfc3339();
            // a file is read now: the owner is asked for these very words
            let (t, words) = if file.is_empty() {
                (approved_tick(&seat_id, every, text, at), None)
            } else if !text.is_empty() {
                return refuse(
                    StatusCode::BAD_REQUEST,
                    "text_or_file",
                    "a timed sentence is its text or a file's name, not both",
                );
            } else {
                let Some(dir) = ticks_dir() else {
                    return refuse(StatusCode::BAD_REQUEST, "file_missing", "no such file");
                };
                match read_file(&dir, file) {
                    Ok(b) => (
                        approved_file_tick(&seat_id, every, file, &b, at),
                        Some((dir, b)),
                    ),
                    Err(code) => {
                        return refuse(
                            StatusCode::BAD_REQUEST,
                            code,
                            "the file is a name under aibd's ticks folder: a plain UTF-8 file of at most 8 KB",
                        )
                    }
                }
            };
            let diff = words
                .as_ref()
                .map(|(dir, b)| diff_lines(&approved_copy(dir, file), b));
            let store = st.store.clone();
            let sid = seat_id.clone();
            let meta = tokio::task::spawn_blocking(move || store.seat_meta(&sid))
                .await
                .ok()
                .and_then(Result::ok)
                .flatten();
            let known = meta.is_some();
            if !known {
                return refuse(StatusCode::NOT_FOUND, "seat_not_found", "no such seat");
            }
            // a host seat is given none: refused here, before the owner is asked
            let mode = meta.and_then(|m| m.mode);
            if !mode_takes_tick(mode.as_deref()) {
                return refuse(
                    StatusCode::FORBIDDEN,
                    HOST_NO_TICK,
                    "管理主機的席不接定時送話 (a host seat takes no timed sentence)",
                );
            }
            // the approval's own id and time: new for a first ask, the asked ones for a ticket
            let mut t = t;
            t.record_only = record_only;
            t.pay = pay;
            t.daily = daily;
            t.days = days;
            let asked = ticket.and_then(|k| asking().remove(k));
            let fresh = asked.is_none();
            (t.id, t.approved_at) = match asked {
                Some(a) => a,
                None => (
                    crate::sessions::new_id("tk_").unwrap_or_default(),
                    crate::pair_carry::now_unix(),
                ),
            };
            if t.id.is_empty() {
                return refuse(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "no id for this approval",
                );
            }
            let ask = set_ask(&t, diff, by);
            let replaced: Vec<String> = list
                .iter()
                .filter(|o| o.seat_id == seat_id)
                .map(|o| o.id.clone())
                .collect();
            if let Err(code) = with(list.clone(), t.clone()) {
                return refuse(StatusCode::BAD_REQUEST, code, "timed sentence not set");
            }
            // the entry is good and its seat is there: now it is the owner's to say
            let Some(ticket) = ticket else {
                // a gesture alone leaves nothing to check at each send: said before any window
                let asked = if crate::owner_ok::can_sign() {
                    crate::owner_ok::ask(&ask)
                } else {
                    crate::owner_ok::Asked::Unavailable(crate::owner_ok::UNAVAILABLE)
                };
                return match asked {
                    crate::owner_ok::Asked::Ticket(k) => {
                        let mut a = asking();
                        if a.len() >= MAX_TICKS * 2 {
                            a.clear();
                        }
                        a.insert(k.clone(), (t.id.clone(), t.approved_at));
                        drop(a);
                        (
                            StatusCode::ACCEPTED,
                            Json(json!({"done": false, "ticket": k,
                                "reason": "owner_check_pending"})),
                        )
                            .into_response()
                    }
                    crate::owner_ok::Asked::Unavailable(why) => (
                        StatusCode::FORBIDDEN,
                        Json(json!({"code": "forbidden", "reason": why,
                            "message": "this needs the owner's fingerprint, and it cannot be asked on this machine yet",
                            "request_id": request_id()})),
                    )
                        .into_response(),
                };
            };
            // a ticket this aibd did not hand out for a sentence has no id to sign for
            let sig = if fresh {
                None
            } else {
                crate::owner_ok::approved_signed_for(ticket, &ask)
            };
            let Some(sig) = sig else {
                return crate::repos::not_approved();
            };
            t.ticket = ticket.to_owned();
            t.by = ask.by.clone();
            t.resource = ask.resource.clone();
            t.sig = hex(&sig);
            if let Some((dir, b)) = &words {
                if let Err(e) = keep_approved(dir, file, b) {
                    tracing::warn!(error = %e, "seat tick: approved copy not kept");
                }
            }
            // the replaced approval's id first, then the list
            if let Err(e) = revoke(&replaced) {
                tracing::warn!(error = %e, "seat tick: revoked ids not written");
                return refuse(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "list not written",
                );
            }
            match with(list, t) {
                Ok(l) => l,
                Err(code) => {
                    return refuse(StatusCode::BAD_REQUEST, code, "timed sentence not set")
                }
            }
        }
    };
    // the last of those held for a look is taken off: nothing is left to look at
    let (paused, look) = (
        paused && !(look && next.is_empty()),
        look && !next.is_empty(),
    );
    if let Err(e) = save(&next, paused, look) {
        tracing::warn!(error = %e, "seat ticks not written");
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "list not written",
        );
    }
    if !paused {
        // counted from now, not from the next look: an hour that comes before it is not missed
        let at = clock(&next);
        let _ = when::due(&next, &mut seen(), at.now, at.local);
    }
    let one = next.iter().find(|t| t.seat_id == seat_id);
    record(
        &st,
        if kind == CLEAR {
            "seat.tick_cleared"
        } else {
            "seat.tick_set"
        },
        json!({"seat_id": seat_id, "every_min": one.map(|t| t.every_min),
               "daily": one.map(|t| t.daily.clone()), "days": one.map(|t| t.days.clone()),
               "digest": one.map(|t| digest(&t.text)), "pay": one.map(|t| t.pay),
               "approved": one.map(|t| t.approved),
               "signed": one.map(|t| !t.sig.is_empty()),
               "until": one.filter(|t| t.approved_at > 0).map(until_of),
               "file": one.map(|t| t.file.clone()),
               "text_sha12": one.map(|t| entry_sha(t).chars().take(12).collect::<String>())}),
    );
    ensure_started(st);
    Json(json!({ "ticks": listed(&next), "paused": paused, "look": look })).into_response()
}

/// `seat_tick_pause {seat_id, on}`: one entry stopped by itself, or let go again (the owner's, like
/// the whole list's).
fn pause_one(
    st: &AppState,
    mut list: Vec<Tick>,
    (paused, look): (bool, bool),
    seat_id: &str,
    on: bool,
    ticket: Option<&str>,
    by: String,
) -> Response {
    let Some(t) = list.iter_mut().find(|t| t.seat_id == seat_id) else {
        return refuse(
            StatusCode::NOT_FOUND,
            "no_tick",
            "no timed sentence for this seat",
        );
    };
    let again = t.off && !on;
    if again {
        let ask = resume_one_ask(t, by);
        let Some(ticket) = ticket else {
            return crate::repos::asked(&ask);
        };
        if !crate::owner_ok::approved_for(ticket, &ask) {
            return crate::repos::not_approved();
        }
    }
    t.off = on;
    let one = [t.clone()];
    if let Err(e) = save(&list, paused, look) {
        tracing::warn!(error = %e, "seat ticks not written");
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "list not written",
        );
    }
    record(
        st,
        "seat.tick_paused",
        json!({ "paused": on, "seat_id": seat_id }),
    );
    if again {
        let at = clock(&one);
        let mut all = seen();
        when::rest(&one, &mut all, at.now, at.local);
        keep(&all);
    }
    if !on {
        ensure_started(st.clone());
    }
    Json(json!({ "ticks": listed(&list), "paused": paused, "look": look })).into_response()
}

/// Whether `kind` is one of this module's acts.
pub fn is_act(kind: Option<&str>) -> bool {
    matches!(kind, Some(SET | CLEAR | LIST | PAUSE | SET_ASIDE))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(seat: &str, every: u32, text: &str) -> Tick {
        Tick {
            seat_id: seat.into(),
            every_min: every,
            text: text.into(),
            set_at: String::new(),
            ..Tick::default()
        }
    }
    fn now_of(t: &Tick) -> Result<String, &'static str> {
        Ok(t.text.clone())
    }

    use crate::touch::{KeyDevice, KeyFiles, KeyPresence, Presence, PUBLIC_KEY_LEN};

    /// A key whose signature is its public key and then the message: another key's does not
    /// check out.
    struct Dev(u8);
    impl KeyDevice for Dev {
        fn probe(&self, _: &[u8]) -> Result<(), &'static str> {
            Ok(())
        }
        fn public_key(&self, _: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
            Ok([self.0; PUBLIC_KEY_LEN])
        }
        fn sign(&self, _: &[u8], _: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str> {
            Ok([&[self.0; PUBLIC_KEY_LEN][..], msg].concat())
        }
        fn verify(&self, public: &[u8; PUBLIC_KEY_LEN], msg: &[u8], sig: &[u8]) -> bool {
            sig == [&public[..], msg].concat()
        }
    }
    fn key(n: u8) -> KeyPresence {
        let files = KeyFiles {
            blob: vec![1],
            public: [n; PUBLIC_KEY_LEN],
        };
        KeyPresence::new(Box::new(Dev(n)), files).unwrap()
    }
    const BY: &str = "page:0123abcd";
    /// `t` approved at `at` by the key `k`, as the act writes it.
    fn sign(mut t: Tick, k: &KeyPresence, at: u64) -> Tick {
        t.id = "tk_1".into();
        t.approved_at = at;
        t.ticket = "ot_1".into();
        t.by = BY.into();
        t.resource = set_ask(&t, None, BY.into()).resource;
        let mut sig = Vec::new();
        k.ask_until_keep(
            "r",
            &entry_binding(&t),
            std::time::Duration::from_secs(1),
            &mut sig,
        )
        .unwrap();
        t.sig = hex(&sig);
        t
    }

    #[test]
    fn the_fingerprint_binds_the_seat_the_period_and_the_text() {
        let t = approved_tick("seat_abcde12345", 20, "繼續", String::new());
        let a = set_ask(&t, None, "page:0123abcd".into());
        assert_eq!(a.operation, OP_SET);
        assert!(
            crate::owner_ok::WIRED.contains(&OP_SET) && crate::owner_ok::WIRED.contains(&OP_RESUME),
            "reason: tick_ask_raises_no_window"
        );
        assert!(crate::owner_ok::page_category(a.category));
        let sha = text_sha256("繼續");
        assert_eq!(sha.len(), 64);
        assert_eq!(
            a.resource,
            format!("abcde 每 20 分定時送字 · 2 字 · 內容 {}", &sha[..12]),
            "reason: window_words"
        );
        assert!(a.resource.chars().count() <= crate::owner_ok::RESOURCE_MAX);
        assert!(!a.resource.contains("繼續"), "reason: sentence_in_window");
        let other = |seat: &str, every: u32, text: &str| {
            set_ask(
                &approved_tick(seat, every, text, String::new()),
                None,
                a.by.clone(),
            )
            .params
        };
        assert_eq!(other("seat_abcde12345", 20, "繼續"), a.params);
        assert_ne!(
            other("seat_zzzzz12345", 20, "繼續"),
            a.params,
            "reason: seat_not_bound"
        );
        assert_ne!(
            other("seat_abcde12345", 30, "繼續"),
            a.params,
            "reason: period_not_bound"
        );
        assert_ne!(
            other("seat_abcde12345", 20, "繼續。"),
            a.params,
            "reason: text_not_bound"
        );
        // letting a paused list go again binds every entry
        let list = vec![t.clone(), tick("seat_b", 30, "y")];
        let r = resume_ask(&list, "page:0123abcd".into());
        assert_eq!(r.operation, OP_RESUME);
        assert!(
            r.resource.starts_with("恢復 2 席的定時送字"),
            "{}",
            r.resource
        );
        let mut edited = list.clone();
        edited[1].text = "z".into();
        assert_ne!(
            resume_ask(&edited, r.by.clone()).params,
            r.params,
            "reason: resume_not_bound_to_text"
        );
        assert_ne!(
            resume_ask(&list[..1], r.by.clone()).params,
            r.params,
            "reason: resume_not_bound_to_list"
        );
    }

    #[test]
    fn a_text_that_is_not_the_approved_one_is_not_sent() {
        let k = key(4);
        let v = |m: &[u8], s: &[u8]| k.verify(m, s);
        let c = Check {
            now: 2000,
            verify: &v,
            revoked: &[],
        };
        let t = approved_tick("seat_a", 20, "繼續", String::new());
        assert!(t.approved, "reason: approval_not_kept");
        assert_eq!(
            t.text_sha256,
            text_sha256("繼續"),
            "reason: approved_hash_not_kept"
        );
        let t = sign(t, &k, 1000);
        assert_eq!(
            held(&t, &now_of(&t), &c),
            None,
            "reason: approved_text_held"
        );
        // the text in the list was edited after the fingerprint
        let mut edited = t.clone();
        edited.text = "刪掉全部".into();
        assert!(changed(&edited, &edited.text));
        assert_eq!(
            held(&edited, &now_of(&edited), &c),
            Some(CHANGED),
            "reason: changed_text_sent"
        );
        // an approval with no hash kept approves no text
        let mut bare = t.clone();
        bare.text_sha256 = String::new();
        assert_eq!(
            held(&bare, &now_of(&bare), &c),
            Some(CHANGED),
            "reason: no_hash_sent"
        );
        let old = tick("seat_o", 20, "x");
        let v = shown(&[t.clone(), edited, old], None, &HashMap::new(), &c, None);
        assert_eq!(
            (&v[0]["approved"], &v[0]["changed_since_approved"]),
            (&json!(true), &json!(false))
        );
        assert_eq!(
            v[1]["changed_since_approved"],
            json!(true),
            "reason: change_not_listed"
        );
        assert_eq!(
            (&v[2]["approved"], &v[2]["changed_since_approved"]),
            (&json!(false), &json!(false)),
            "reason: old_entry_listed_approved"
        );
        assert_eq!(v[0]["text_sha12"], json!(&t.text_sha256[..12]));
        // the file keeps every field; an old file reads as not approved
        let b = serde_json::to_vec(&json!({ "ticks": [t.clone()] })).unwrap();
        assert_eq!(parse(&b), vec![t], "reason: approval_lost_in_file");
        let old = parse(br#"{"ticks":[{"seat_id":"a","every_min":20,"text":"x"}]}"#);
        assert!(!old[0].approved && old[0].text_sha256.is_empty() && old[0].sig.is_empty());
    }

    /// D5a: a record-only entry says so in what the owner signs and in the window; turning it
    /// off in the file breaks the signature, so typing for real needs a new fingerprint.
    #[test]
    fn a_record_only_entry_is_signed_as_one_and_cannot_be_turned_into_a_send() {
        let k = key(6);
        let v = |m: &[u8], s: &[u8]| k.verify(m, s);
        let at = 1000;
        let c = Check {
            now: at + 1,
            verify: &v,
            revoked: &[],
        };
        let mut t = approved_tick("seat_a", 20, "繼續", String::new());
        t.record_only = true;
        let t = sign(t, &k, at);
        assert!(signed(&t, &c), "reason: record_only_not_signed");
        assert!(
            String::from_utf8(set_params(&t))
                .unwrap()
                .ends_with(r#","record_only":true}"#),
            "reason: record_only_not_in_signed_bytes"
        );
        assert!(
            t.resource.starts_with(RECORD_ONLY_WORDS),
            "reason: window_hides_record_only {}",
            t.resource
        );
        let mut flipped = t.clone();
        flipped.record_only = false;
        assert!(
            !signed(&flipped, &c),
            "reason: flipped_to_send_still_signed"
        );
        assert!(held(&flipped, &now_of(&flipped), &c).is_some());
        // the list keeps it, and the page sees it
        let back = parse(&serde_json::to_vec(&json!({"ticks": [t]})).unwrap());
        assert!(back[0].record_only, "reason: record_only_dropped_by_list");
    }

    /// D5a: a record-only round types nothing; a seat in its turn waits as a real send does.
    #[test]
    fn a_record_only_round_is_written_down_not_typed() {
        let mut t = approved_tick("seat_a", 20, "繼續", String::new());
        assert_eq!(recorded(&t, false), None, "reason: send_entry_held");
        t.record_only = true;
        assert_eq!(recorded(&t, false), Some(Outcome::Planned));
        assert_eq!(
            recorded(&t, true),
            Some(Outcome::Later(when::WORKING)),
            "reason: stacked_on_turn"
        );
        let mut s = Seen::default();
        assert_eq!(when::after(&mut s, &Outcome::Planned, &t, 1200, None), None);
        assert_eq!(
            (s.last.as_str(), s.round, s.base),
            ("planned", 1, Some(1200))
        );
    }

    /// D5a: the send asks [`recorded`] before it types (the typing needs a running seat, which
    /// a unit test has not; the order is read from the source).
    #[test]
    fn a_send_asks_whether_it_only_records_before_it_types() {
        let src = include_str!("seat_tick.rs").replace("\r\n", "\n");
        let body = &src[src.find("\nfn send(\n    st: &AppState").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        let ask = body
            .find("if let Some(o) = recorded(t, st.sessions.in_turn(&t.seat_id)) {")
            .expect("reason: send_does_not_ask_recorded");
        let typed = body.find("write_letter").unwrap();
        assert!(ask < typed, "reason: typed_before_recorded");
        let posted = body.find("return mail(").unwrap();
        assert!(ask < posted, "reason: posted_before_recorded");
        // a bot paid by use gets a letter only where its owner let the sentence spend
        let paid = body.find("if paid && !t.pay {").expect("reason: bot_paid");
        assert!(ask < paid && paid < posted, "reason: posted_before_paid");
        // the mark is on disk before the words are in the seat, and a full account is asked first
        let full = body
            .find("if let Some(why) = holds(t.pay, &account) {")
            .unwrap();
        let mark = body
            .find("if !mark(&t.seat_id, Some(hand.clone())) {")
            .unwrap();
        assert!(full < mark && mark < typed, "reason: typed_before_marked");
    }

    #[test]
    fn only_an_entry_the_owners_key_signed_is_sent() {
        let k = key(4);
        let v = |m: &[u8], s: &[u8]| k.verify(m, s);
        let at = 1000;
        let c = Check {
            now: at + 1,
            verify: &v,
            revoked: &[],
        };
        let t = sign(approved_tick("seat_a", 20, "繼續", String::new()), &k, at);
        assert_eq!(held(&t, &now_of(&t), &c), None, "reason: signed_entry_held");
        assert!(signed(&t, &c));
        // what the key signed, byte for byte: a change here ends every approval
        let sha = text_sha256("繼續");
        let params = format!(
            r#"{{"seat_id":"seat_a","every_min":20,"file":"","text_sha256":"{sha}","at":1000,"until":2593000,"id":"tk_1"}}"#
        );
        assert_eq!(
            String::from_utf8(set_params(&t)).unwrap(),
            params,
            "reason: signed_bytes_moved"
        );
        assert_eq!(
            String::from_utf8(entry_binding(&t)).unwrap(),
            format!(
                "aibd/owner-ok/v1\not_1\nseat.tick_set\n{}\n{}\npage:0123abcd\n",
                t.resource,
                crate::owner_ok::params_sha256(params.as_bytes())
            ),
            "reason: binding_moved"
        );
        // no signature: an entry from before, or one written into the list by hand
        let unsigned = approved_tick("seat_a", 20, "繼續", String::new());
        assert_eq!(
            held(&unsigned, &now_of(&unsigned), &c),
            Some(UNSIGNED),
            "reason: unsigned_sent"
        );
        let old = tick("seat_o", 20, "x");
        assert_eq!(
            held(&old, &now_of(&old), &c),
            Some(UNSIGNED),
            "reason: old_entry_sent"
        );
        // anything the key signed, edited in the list
        type Edit = (&'static str, fn(&mut Tick));
        let edits: [Edit; 7] = [
            ("seat_edited", |t| t.seat_id = "seat_b".into()),
            ("period_edited", |t| t.every_min = 5),
            ("file_edited", |t| t.file = "a.txt".into()),
            ("time_edited", |t| t.approved_at += 86_400),
            ("id_edited", |t| t.id = "tk_2".into()),
            ("sig_cut", |t| t.sig.truncate(10)),
            ("sig_not_hex", |t| t.sig = "zz".into()),
        ];
        for (why, f) in edits {
            let mut e = t.clone();
            f(&mut e);
            assert_eq!(
                held(&e, &Ok("繼續".into()), &c),
                Some(BAD_SIG),
                "reason: {why}_sent"
            );
        }
        // a signature by a key that is not the one checked at start (a key put in the list
        // or on the disk is never read)
        let other = sign(
            approved_tick("seat_a", 20, "繼續", String::new()),
            &key(9),
            at,
        );
        assert_eq!(
            held(&other, &now_of(&other), &c),
            Some(BAD_SIG),
            "reason: other_key_taken"
        );
        // the owner's signature for another act, with these very parameters
        let mut borrowed = t.clone();
        let mut ask = ask_of(&t, t.resource.clone(), BY.into());
        ask.operation = OP_RESUME;
        let mut sig = Vec::new();
        k.ask_until_keep(
            "r",
            &crate::owner_ok::binding(&t.ticket, &ask),
            std::time::Duration::from_secs(1),
            &mut sig,
        )
        .unwrap();
        borrowed.sig = hex(&sig);
        assert_eq!(
            held(&borrowed, &now_of(&borrowed), &c),
            Some(BAD_SIG),
            "reason: other_acts_signature_taken"
        );
        // a cleared approval put back into the list
        let revoked = ["tk_0".to_owned(), "tk_1".to_owned()];
        let gone = Check {
            now: at + 1,
            verify: &v,
            revoked: &revoked,
        };
        assert_eq!(
            held(&t, &now_of(&t), &gone),
            Some(REVOKED),
            "reason: revoked_sent"
        );
        // thirty days, then it is asked again
        let last = Check {
            now: at + VALID_SECS - 1,
            verify: &v,
            revoked: &[],
        };
        assert_eq!(held(&t, &now_of(&t), &last), None);
        let ended = Check {
            now: at + VALID_SECS,
            verify: &v,
            revoked: &[],
        };
        assert_eq!(
            held(&t, &now_of(&t), &ended),
            Some(EXPIRED),
            "reason: ended_approval_sent"
        );
        // what the page reads, and nothing of the signature
        let l = shown(
            &[t.clone(), unsigned, other],
            None,
            &HashMap::new(),
            &c,
            None,
        );
        assert_eq!(
            (&l[0]["signed"], &l[0]["not_sent"], &l[0]["until"]),
            (&json!(true), &Value::Null, &json!(at + VALID_SECS))
        );
        assert_eq!(
            (&l[1]["signed"], &l[1]["not_sent"]),
            (&json!(false), &json!(UNSIGNED)),
            "reason: unsigned_listed_signed"
        );
        assert_eq!(
            (&l[2]["signed"], &l[2]["not_sent"]),
            (&json!(false), &json!(BAD_SIG))
        );
        let text = l[0].to_string();
        for secret in [t.sig.as_str(), "ot_1", BY] {
            assert!(!text.contains(secret), "reason: leaked {secret}");
        }
        // the revoked list keeps each id once, the newest
        assert_eq!(
            revoked_with(vec!["a".into()], &["a".into(), String::new(), "b".into()]),
            ["a", "b"]
        );
        let many: Vec<String> = (0..MAX_REVOKED + 2).map(|i| format!("tk_{i}")).collect();
        let kept = revoked_with(many, &["new".into()]);
        assert_eq!(kept.len(), MAX_REVOKED);
        assert_eq!(
            kept.last().map(String::as_str),
            Some("new"),
            "reason: newest_revoked_dropped"
        );
        assert_eq!(unhex("00ff"), Some(vec![0, 255]));
        assert_eq!(unhex("0"), None);
    }

    #[test]
    fn an_entry_needs_a_seat_a_period_in_range_and_a_sentence() {
        assert_eq!(check(&tick("s", 20, "繼續")), Ok(()));
        assert_eq!(check(&tick("", 20, "x")), Err("seat_id_invalid"));
        assert_eq!(
            check(&tick("s", MIN_EVERY - 1, "x")),
            Err("every_min_out_of_range")
        );
        assert_eq!(
            check(&tick("s", MAX_EVERY + 1, "x")),
            Err("every_min_out_of_range")
        );
        assert_eq!(check(&tick("s", 20, "  ")), Err("text_length"));
        let long = "字".repeat(MAX_CHARS + 1);
        assert_eq!(check(&tick("s", 20, &long)), Err("text_length"));
    }

    #[test]
    fn the_file_keeps_good_entries_once_per_seat_and_a_bad_file_is_empty() {
        let b = br#"{"ticks":[{"seat_id":"a","every_min":20,"text":"x"},
            {"seat_id":"a","every_min":30,"text":"y"},
            {"seat_id":"b","every_min":1,"text":"z"},
            {"seat_id":"c","every_min":60,"text":"w"}]}"#;
        let l = parse(b);
        assert_eq!(l.len(), 2, "reason: bad_or_twice_kept {l:?}");
        assert_eq!((l[0].seat_id.as_str(), l[0].every_min), ("a", 20));
        assert_eq!(l[1].seat_id, "c");
        assert!(parse(b"not json").is_empty());
        assert!(
            parse_paused(br#"{"ticks":[],"paused":true}"#),
            "reason: pause_not_read"
        );
        assert!(!parse_paused(b"not json") && !parse_paused(br#"{"ticks":[]}"#));
        // held for a look only while it is paused; a file from before does not say
        let look = |b: &[u8]| list_of(Ok(Some(b.to_vec()))).look;
        assert!(look(br#"{"ticks":[],"paused":true,"look":true}"#));
        assert!(!look(br#"{"ticks":[],"paused":false,"look":true}"#));
        assert!(!look(br#"{"ticks":[],"paused":true}"#));
        let many: Vec<Value> = (0..MAX_TICKS + 3)
            .map(|i| json!({"seat_id": format!("s{i}"), "every_min": 20, "text": "x"}))
            .collect();
        let b = serde_json::to_vec(&json!({ "ticks": many })).unwrap();
        assert_eq!(parse(&b).len(), MAX_TICKS);
    }

    #[test]
    fn setting_replaces_the_seats_entry_and_the_list_has_a_limit() {
        let l = with(vec![tick("a", 20, "x")], tick("a", 30, "y")).unwrap();
        assert_eq!(l, vec![tick("a", 30, "y")], "reason: not_replaced");
        let full: Vec<Tick> = (0..MAX_TICKS)
            .map(|i| tick(&format!("s{i}"), 20, "x"))
            .collect();
        assert_eq!(
            with(full.clone(), tick("new", 20, "x")),
            Err("too_many_ticks")
        );
        assert!(
            with(full, tick("s0", 25, "x")).is_ok(),
            "reason: replace_refused_when_full"
        );
        assert_eq!(
            with(vec![], tick("a", 2, "x")),
            Err("every_min_out_of_range")
        );
    }

    #[test]
    fn a_seat_that_will_take_it_soon_is_tried_again_and_one_that_never_will_is_not() {
        for e in [
            InputError::InTurn,
            InputError::Busy,
            InputError::Queued,
            InputError::Starting,
        ] {
            assert_eq!(
                outcome_of(e),
                Outcome::Later(e.code()),
                "reason: retry_dropped {e:?}"
            );
        }
        // stopped, or between two accounts: the round is kept until it runs again
        for e in [InputError::NoSession, InputError::Closed] {
            assert_eq!(
                outcome_of(e),
                Outcome::Later(NOT_RUNNING),
                "reason: round_lost {e:?}"
            );
        }
        assert_eq!(
            outcome_of(InputError::NoInput),
            Outcome::Skipped("seat_takes_no_input")
        );
        assert!(is_act(Some(SET)) && is_act(Some(CLEAR)) && is_act(Some(LIST)));
        assert!(is_act(Some(PAUSE)), "reason: pause_not_an_act");
        assert!(!is_act(Some("seat_input")) && !is_act(None));
    }

    /// Andy 11-29 13:0x: a host seat takes no timed sentence: not sent to one whatever else
    /// is so, and the set asks the seat's mode before it asks the owner.
    #[test]
    fn a_host_seat_takes_no_timed_sentence() {
        assert!(!mode_takes_tick(Some("host")), "reason: host_seat_ticked");
        for mode in [Some("safe"), Some("work"), Some("dgrs"), None] {
            assert!(mode_takes_tick(mode), "reason: tick_refused {mode:?}");
        }
        for (user_page, dgrs_on) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(
                takes(Some("host"), user_page, dgrs_on),
                Err(HOST_NO_TICK),
                "reason: host_seat_sent_a_tick"
            );
        }
        // the others are as they were
        assert_eq!(takes(Some("safe"), false, false), Ok(()));
        assert_eq!(takes(Some("work"), false, false), Ok(()));
        let src = include_str!("seat_tick.rs");
        let act = &src[src.find("pub async fn act(").unwrap_or(0)..];
        let (gate, ask) = (
            act.find("if !mode_takes_tick(mode.as_deref()) {"),
            act.find("let ask = set_ask(&t, diff, by);"),
        );
        assert!(
            gate.is_some() && gate < ask,
            "reason: owner_asked_before_the_mode {gate:?} {ask:?}"
        );
    }

    #[test]
    fn a_user_page_that_appears_later_stops_all_but_safe_seats() {
        assert_eq!(takes(Some("work"), false, false), Ok(()));
        assert_eq!(takes(Some("safe"), true, false), Ok(()));
        assert_eq!(
            takes(Some("work"), true, false),
            Err("user_page_serves_safe_only"),
            "reason: user_page_work_typed"
        );
        assert_eq!(
            takes(Some("dgrs"), true, true),
            Err("user_page_serves_safe_only"),
            "reason: user_page_dgrs_typed"
        );
        assert_eq!(
            takes(Some("dgrs"), false, false),
            Err("seat_mode_takes_no_input")
        );
    }

    #[test]
    fn a_file_is_a_name_under_the_ticks_folder_read_whole_and_clean() {
        for ok in ["drive.txt", "a.txt", "plan-519d0_1.txt"] {
            assert!(file_name_ok(ok), "reason: name_refused {ok}");
        }
        let long = format!("{}.txt", "a".repeat(NAME_MAX + 1));
        for bad in [
            "",
            ".txt",
            "a.md",
            "A.txt",
            "../a.txt",
            "a/b.txt",
            "a\\b.txt",
            "a b.txt",
            ".approved",
            long.as_str(),
        ] {
            assert!(!file_name_ok(bad), "reason: name_taken {bad}");
        }
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join(TICKS_DIR);
        assert_eq!(
            read_file(&dir, "a.txt"),
            Err("file_missing"),
            "reason: no_folder"
        );
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_file(&dir, "a.txt"), Err("file_missing"));
        assert_eq!(
            read_file(&dir, "../a.txt"),
            Err("file_name"),
            "reason: path_read"
        );
        std::fs::write(
            dir.join("a.txt"),
            "第一行\n\u{1b}[31m第二行\u{1b}[0m\u{200b}\n",
        )
        .unwrap();
        assert_eq!(
            read_file(&dir, "a.txt").as_deref(),
            Ok("第一行\n第二行\n"),
            "reason: not_cleaned"
        );
        std::fs::write(dir.join("blank.txt"), " \n\n").unwrap();
        assert_eq!(read_file(&dir, "blank.txt"), Err("file_bad"));
        std::fs::write(dir.join("bin.txt"), [0xff, 0xfe, 0x41]).unwrap();
        assert_eq!(
            read_file(&dir, "bin.txt"),
            Err("file_bad"),
            "reason: not_utf8_read"
        );
        let cap = usize::try_from(MAX_TICK_FILE).unwrap();
        std::fs::write(dir.join("big.txt"), "a".repeat(cap + 1)).unwrap();
        assert_eq!(
            read_file(&dir, "big.txt"),
            Err("file_bad"),
            "reason: big_file_read"
        );
        std::fs::write(dir.join("full.txt"), "a".repeat(cap)).unwrap();
        assert!(read_file(&dir, "full.txt").is_ok());
        std::fs::create_dir(dir.join("dir.txt")).unwrap();
        assert_eq!(read_file(&dir, "dir.txt"), Err("file_bad"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("a.txt"), dir.join("link.txt")).unwrap();
            assert_eq!(
                read_file(&dir, "link.txt"),
                Err("file_bad"),
                "reason: link_followed"
            );
            let other = d.path().join("elsewhere");
            std::os::unix::fs::symlink(&dir, &other).unwrap();
            assert_eq!(
                read_file(&other, "a.txt"),
                Err("file_missing"),
                "reason: linked_folder_read"
            );
        }
        // an entry is its text or a file's name, never both
        let mut t = tick("s", 20, "");
        t.file = "a.txt".into();
        assert_eq!(check(&t), Ok(()));
        assert_eq!(body_of(&t, Some(&dir)).as_deref(), Ok("第一行\n第二行\n"));
        assert_eq!(body_of(&t, None), Err("file_missing"));
        t.text = "x".into();
        assert_eq!(check(&t), Err("text_or_file"), "reason: both_taken");
        t.text.clear();
        t.file = "../a.txt".into();
        assert_eq!(check(&t), Err("file_name"), "reason: path_listed");
        assert_eq!(
            header("a.txt", "2026-11-21T01:00:00Z"),
            "[定時:a.txt 2026-11-21T01:00:00Z]"
        );
    }

    #[test]
    fn a_file_that_is_not_the_approved_content_is_not_sent() {
        let body = "每 20 分做一輪\n先讀信\n";
        let t = approved_file_tick("seat_abcde12345", 20, "drive.txt", body, String::new());
        assert!(t.approved && t.text.is_empty());
        assert_eq!(
            t.text_sha256,
            text_sha256(body),
            "reason: approved_content_hash_not_kept"
        );
        let k = key(4);
        let v = |m: &[u8], s: &[u8]| k.verify(m, s);
        let c = Check {
            now: 2000,
            verify: &v,
            revoked: &[],
        };
        // approved and unchanged, but not signed: not sent
        assert_eq!(
            held(&t, &Ok(body.to_owned()), &c),
            Some(UNSIGNED),
            "reason: unsigned_file_sent"
        );
        let s = sign(t.clone(), &k, 1000);
        assert_eq!(held(&s, &Ok(body.to_owned()), &c), None);
        assert_eq!(
            held(&s, &Ok(format!("{body}再刪掉全部\n")), &c),
            Some(CHANGED),
            "reason: changed_file_sent"
        );
        assert_eq!(
            held(&s, &Err("file_missing"), &c),
            Some("file_missing"),
            "reason: unreadable_file_sent"
        );
        // the signature is for this file's name
        let mut renamed = s.clone();
        renamed.file = "other.txt".into();
        assert_eq!(
            held(&renamed, &Ok(body.to_owned()), &c),
            Some(BAD_SIG),
            "reason: renamed_file_sent"
        );
        // the fingerprint binds the name and the content; the window counts the lines
        let a = set_ask(&t, Some((2, 0)), "page:0123abcd".into());
        assert_eq!(
            a.resource,
            format!(
                "abcde 每 20 分送檔 drive.txt · 內容 {} · +2 −0 行",
                &t.text_sha256[..12]
            ),
            "reason: window_words"
        );
        let ask = |file: &str, body: &str| {
            set_ask(
                &approved_file_tick("seat_abcde12345", 20, file, body, String::new()),
                None,
                a.by.clone(),
            )
            .params
        };
        assert_eq!(ask("drive.txt", body), a.params);
        assert_ne!(
            ask("other.txt", body),
            a.params,
            "reason: file_name_not_bound"
        );
        assert_ne!(
            ask("drive.txt", "別的字\n"),
            a.params,
            "reason: file_content_not_bound"
        );
        let long = format!("{}.txt", "n".repeat(NAME_MAX));
        let w = set_ask(
            &approved_file_tick("seat_abcde12345", 1440, &long, body, String::new()),
            Some((999, 999)),
            a.by.clone(),
        );
        assert!(
            w.resource.chars().count() <= crate::owner_ok::RESOURCE_MAX,
            "reason: window_cut {}",
            w.resource
        );
        // resuming binds a file entry's name and approved hash
        let r = resume_ask(std::slice::from_ref(&t), a.by.clone());
        let mut renamed = t.clone();
        renamed.file = "other.txt".into();
        assert_ne!(
            resume_ask(&[renamed], a.by.clone()).params,
            r.params,
            "reason: resume_not_bound_to_file"
        );
        // lines that differ from the approved copy
        assert_eq!(diff_lines("", "a\nb\n"), (2, 0));
        assert_eq!(diff_lines("a\nb\n", "a\nb\n"), (0, 0));
        assert_eq!(diff_lines("a\nb\nb\n", "a\nb\nc\n"), (1, 1));
        let d = tempfile::tempdir().unwrap();
        assert_eq!(approved_copy(d.path(), "drive.txt"), "");
        keep_approved(d.path(), "drive.txt", body).unwrap();
        assert_eq!(
            approved_copy(d.path(), "drive.txt"),
            body,
            "reason: approved_copy_not_kept"
        );
        assert!(keep_approved(d.path(), "../x.txt", body).is_err());
        // the page sees the change, and a file that cannot be read
        let dir = d.path().join(TICKS_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("drive.txt"), body).unwrap();
        let v = shown(
            std::slice::from_ref(&t),
            Some(&dir),
            &HashMap::new(),
            &c,
            None,
        );
        assert_eq!(
            (&v[0]["file"], &v[0]["changed_since_approved"]),
            (&json!("drive.txt"), &json!(false))
        );
        assert_eq!(v[0]["signed"], json!(false), "reason: listed_as_signed");
        std::fs::write(dir.join("drive.txt"), "改了\n").unwrap();
        let v = shown(
            std::slice::from_ref(&t),
            Some(&dir),
            &HashMap::new(),
            &c,
            None,
        );
        assert_eq!(
            v[0]["changed_since_approved"],
            json!(true),
            "reason: file_change_not_listed"
        );
        std::fs::remove_file(dir.join("drive.txt")).unwrap();
        let v = shown(
            std::slice::from_ref(&t),
            Some(&dir),
            &HashMap::new(),
            &c,
            None,
        );
        assert_eq!(v[0]["file_error"], json!("file_missing"));
        assert_eq!(v[0]["text_sha12"], Value::Null);
    }

    /// 建議 #8 #9 (f163c AUDIT-empty-finger): a paused list with nothing in it goes again with no
    /// window; one with an entry asks the owner; pausing never asks.
    #[test]
    fn an_empty_paused_list_goes_again_without_asking() {
        assert!(
            !resume_needs_owner(true, false, 0),
            "reason: empty_list_asked"
        );
        assert!(
            resume_needs_owner(true, false, 1),
            "reason: list_with_an_entry_not_asked"
        );
        assert!(!resume_needs_owner(false, true, 3), "reason: pause_asked");
        assert!(!resume_needs_owner(false, false, 3));
        // 3e53b REVIEW-emptyfinger N2: going again approves nothing. An entry put in the list
        // afterwards without the owner's signature is not sent: each entry needs its own
        let k = key(4);
        let v = |m: &[u8], s: &[u8]| k.verify(m, s);
        let c = Check {
            now: 1001,
            verify: &v,
            revoked: &[],
        };
        let added = approved_tick("seat_a", 20, "繼續", String::new());
        assert_eq!(
            held(&added, &now_of(&added), &c),
            Some(UNSIGNED),
            "reason: unsigned_entry_sent_after_going_again"
        );
        let signed_one = sign(approved_tick("seat_a", 20, "繼續", String::new()), &k, 1000);
        assert_eq!(held(&signed_one, &now_of(&signed_one), &c), None);
    }

    /// By the hour: in the signed bytes and the window; the entries signed before there were hours
    /// keep their bytes, and taking an hour out, putting one in or moving it breaks the signature.
    #[test]
    fn an_hour_is_signed_and_old_signatures_stay_what_they_were() {
        let k = key(4);
        let v = |m: &[u8], s: &[u8]| k.verify(m, s);
        let c = Check {
            now: 2000,
            verify: &v,
            revoked: &[],
        };
        let mut t = approved_tick("seat_abcde12345", MAX_EVERY, "早安", String::new());
        let plain = sign(t.clone(), &k, 1000);
        t.daily = "09:05".into();
        t.days = "135".into();
        let t = sign(t, &k, 1000);
        assert_eq!(held(&t, &now_of(&t), &c), None, "reason: hour_held");
        assert!(
            String::from_utf8(set_params(&t))
                .unwrap()
                .ends_with(r#","daily":"09:05","days":"135"}"#),
            "reason: hour_not_in_signed_bytes"
        );
        assert!(
            t.resource
                .starts_with("abcde 每週一三五 09 點 05 分定時送字 · 2 字"),
            "reason: hour_not_in_window {}",
            t.resource
        );
        assert_eq!(
            crate::owner_ok::object_shown(&t.resource),
            t.resource,
            "reason: window_breaks_the_hour"
        );
        type Edit = (&'static str, fn(&mut Tick));
        let edits: [Edit; 4] = [
            ("hour_moved", |t| t.daily = "03:00".into()),
            ("days_widened", |t| t.days = String::new()),
            ("days_moved", |t| t.days = "24".into()),
            ("hour_taken_out", |t| {
                t.daily = String::new();
                t.days = String::new();
            }),
        ];
        for (why, f) in edits {
            let mut e = t.clone();
            f(&mut e);
            assert_eq!(
                held(&e, &now_of(&e), &c),
                Some(BAD_SIG),
                "reason: {why}_sent"
            );
        }
        // one signed for every day's worth of minutes is not one at an hour
        assert_eq!(held(&plain, &now_of(&plain), &c), None);
        let mut put = plain;
        put.daily = "09:05".into();
        assert_eq!(
            held(&put, &now_of(&put), &c),
            Some(BAD_SIG),
            "reason: hour_put_in_sent"
        );
        // letting a paused list go again binds the hour too
        let mut moved = t.clone();
        moved.daily = "10:00".into();
        assert_ne!(
            resume_ask(std::slice::from_ref(&t), BY.into()).params,
            resume_ask(&[moved], BY.into()).params,
            "reason: resume_not_bound_to_the_hour"
        );
        // the list keeps it; an hour that is none, days alone or a period beside it are refused
        let back = parse(&serde_json::to_vec(&json!({"ticks": [t.clone()]})).unwrap());
        assert_eq!(back, vec![t.clone()]);
        let odd: [Edit; 4] = [
            ("bad_hour", |t| t.daily = "24:00".into()),
            ("bad_days", |t| t.days = "31".into()),
            ("days_alone", |t| t.daily = String::new()),
            ("a_period_beside_it", |t| t.every_min = 20),
        ];
        for (why, f) in odd {
            let mut e = t.clone();
            f(&mut e);
            assert_eq!(check(&e), Err("daily_time"), "reason: took_{why}");
        }
        let mut every = t.clone();
        every.days = String::new();
        assert!(set_ask(&every, None, BY.into())
            .resource
            .contains(" 每天 09 點 05 分定時送字 "));
    }

    /// A file that is there and does not read is not an empty one: nothing goes, and the page is
    /// told.
    #[test]
    fn a_list_that_does_not_read_is_not_an_empty_one() {
        let none = list_of(Ok(None));
        assert!(!none.unread && none.ticks.is_empty() && !none.paused);
        for bad in [Err(()), Ok(Some(b"{\"ticks\":[".to_vec()))] {
            let l = list_of(bad);
            assert!(l.unread && l.ticks.is_empty(), "reason: list_said_empty");
        }
        let d = tempfile::tempdir().unwrap();
        assert_eq!(own_file(&d.path().join("no")), Ok(None));
        assert_eq!(own_file(d.path()), Err(()), "reason: a_folder_read");
    }

    #[test]
    fn a_bots_letter_says_it_is_aibds_and_when_it_makes_up_missed_rounds() {
        let t = bot_text("zh-TW", None, "整理待辦");
        assert!(t.starts_with("[aibd 排程]") && t.ends_with("\n\n整理待辦"));
        let made_up = late("zh-TW", 3, Some("12-23 09:00"));
        let l = bot_text("zh-TW", Some(&made_up), "整理待辦");
        assert!(
            l.starts_with("(這是補送的:原定 12-23 09:00，錯過 3 次") && l.contains("[aibd 排程]"),
            "reason: not_said_made_up {l}"
        );
        for (lang, head) in [
            ("en", BOT_EN),
            ("ja", BOT_JA),
            ("ko", BOT_KO),
            ("xx", BOT_ZH),
        ] {
            assert!(
                bot_text(lang, None, "x").starts_with(head),
                "reason: {lang}"
            );
        }
    }

    /// The line before the owner's words: aibd's own, the words after it as they were signed.
    #[test]
    fn a_typed_sentence_says_it_is_scheduled_and_when_one_made_up_was_meant() {
        assert_eq!(
            head("zh-TW", "12-23 09:00"),
            HEAD_ZH.replace("{t}", "12-23 09:00")
        );
        assert!(head("en", "").starts_with("[AIB schedule] "));
        let l = late("zh-TW", 3, Some("12-22 09:00"));
        assert!(
            l.contains("12-22 09:00") && l.contains("錯過 3 次"),
            "reason: not_said_made_up {l}"
        );
        for lang in crate::alarm::LANGS {
            for s in [head(lang, "x"), late(lang, 1, None)] {
                assert!(!s.contains('{') && !s.contains('\n'), "reason: {lang} {s}");
            }
        }
        // what is signed is the owner's words alone: an approval from before the line holds
        let t = approved_tick("seat_a", 20, "繼續", String::new());
        assert!(!changed(&t, "繼續"));
    }

    /// Nothing is spent that its owner did not let the sentence spend: not on a key the relay moved
    /// the seat to, nor on the one it always has.
    #[test]
    fn a_paid_key_is_used_only_where_its_owner_let_it() {
        use crate::account_relay::{Account as Acct, Book, Disabled, Limit};
        let none = Account::default();
        assert_eq!((holds(false, &none), holds(true, &none)), (None, None));
        let key = Account { key: true, ..none };
        assert_eq!(
            holds(false, &key),
            Some(when::PAID),
            "reason: a_key_used_unasked"
        );
        let back = Account {
            plan_free: true,
            ..key
        };
        assert_eq!(holds(false, &back), Some(when::BACK));
        let only = Account {
            only_key: true,
            ..back
        };
        assert_eq!(holds(false, &only), Some(when::COSTS));
        for a in [key, back, only] {
            assert_eq!(holds(true, &a), None, "reason: held_though_let");
        }
        // at its limit: only one that is let goes, and none where no money helps
        let limited = Account {
            limited: true,
            ..none
        };
        assert_eq!(
            (holds(false, &limited), holds(true, &limited)),
            (Some(when::LIMIT), None),
            "reason: sent_at_the_limit"
        );
        for a in [
            Account {
                key: true,
                ..limited
            },
            Account { shut: true, ..none },
            Account {
                failed: true,
                ..none
            },
        ] {
            assert_eq!(holds(true, &a), Some(when::LIMIT), "reason: {a:?}");
            assert!(a.full());
        }
        // which it is, by the book
        let acct = |id: &str, method: &str| Acct {
            id: id.into(),
            family: "claude".into(),
            label: id.into(),
            method: method.into(),
            key_last4: None,
            added_at: 0,
        };
        let (first, k) = ("claude:first", "claude:k");
        let mut b = Book::default();
        b.accounts.push(acct(k, "api_key"));
        b.seats.insert("s".into(), k.into());
        b.limits.insert(first.into(), Limit { until: 900 });
        assert!(!only_key(&b, "claude", "s", k), "reason: a_moved_seat");
        assert!(!only_key(&b, "claude", "s", first));
        assert!(key_seats(&b).is_empty());
        assert_eq!(plans(&b, "claude", "s"), vec![first.to_owned()]);
        // its owner chose the key for it, or there is nothing else
        let mut pinned = b.clone();
        pinned.seat_order.insert("s".into(), vec![k.into()]);
        assert!(only_key(&pinned, "claude", "s", k), "reason: a_chosen_key");
        assert_eq!(key_seats(&pinned), vec!["s".to_owned()]);
        b.disabled.insert(
            first.into(),
            Disabled {
                at: 1,
                by: "p".into(),
                lease_left: Vec::new(),
            },
        );
        assert_eq!(key_seats(&b), vec!["s".to_owned()]);
        assert_eq!(crate::bot::caps::paid_brands(), vec!["grokapi"]);
    }

    /// Whether it may spend is the owner's: said in the window, bound by the signature, and an entry
    /// from before there was the question keeps its approval and spends nothing.
    #[test]
    fn whether_it_may_spend_is_signed_and_said_in_the_window() {
        let t = tick("seat_a", 20, "x");
        let mut p = t.clone();
        p.pay = true;
        assert_ne!(set_params(&t), set_params(&p), "reason: pay_not_signed");
        assert!(!String::from_utf8(set_params(&t)).unwrap().contains("pay"));
        let said = |t: &Tick| set_ask(t, None, "p".into()).resource;
        assert!(said(&p).starts_with(PAY_WORDS), "reason: pay_not_said");
        assert!(!said(&t).contains(PAY_WORDS));
        p.record_only = true;
        assert!(said(&p).starts_with(&format!("{RECORD_ONLY_WORDS}{PAY_WORDS}")));
        let old: Tick = serde_json::from_value(serde_json::to_value(&t).unwrap()).unwrap();
        assert!(!old.pay && !serde_json::to_string(&t).unwrap().contains("pay"));
    }

    #[test]
    fn what_waits_for_its_owner_is_marked_and_a_patient_wait_is_not() {
        let mut t = tick("seat_a", 20, "x");
        t.approved_at = 1000;
        let far = 1000 + VALID_SECS - SOON;
        let s = Seen::default();
        assert!(!needs_you(&t, &s, None, far));
        assert!(
            needs_you(&t, &s, None, far + 1),
            "reason: end_of_approval_not_said"
        );
        assert!(needs_you(&t, &s, Some(EXPIRED), far));
        let of = |stuck, late, waits: &str| Seen {
            stuck,
            late,
            waits: waits.into(),
            ..Seen::default()
        };
        assert!(needs_you(&t, &of(3, 0, ""), None, far));
        assert!(needs_you(&t, &of(0, 3, NOT_RUNNING), None, far));
        for why in [when::COSTS, when::BACK] {
            assert!(
                needs_you(&t, &of(0, 0, why), None, far),
                "reason: money_not_asked_for {why}"
            );
        }
        for why in [when::LIMIT, when::PAID, when::WORKING] {
            assert!(
                !needs_you(&t, &of(0, 99, why), None, far),
                "reason: a_patient_wait_calls {why}"
            );
        }
        t.off = true;
        assert!(
            !needs_you(&t, &of(9, 0, ""), Some(EXPIRED), far),
            "reason: a_stopped_one_calls"
        );
    }

    #[test]
    fn one_stopped_by_itself_is_asked_for_by_itself_and_changes_no_other_ask() {
        let (a, mut b) = (tick("seat_a", 20, "甲"), tick("seat_b", 30, "乙"));
        let all = resume_ask(&[a.clone(), b.clone()], "p".into());
        b.off = true;
        let rest = resume_ask(&[a.clone(), b.clone()], "p".into());
        assert_ne!(all.params, rest.params, "reason: a_stopped_one_let_go_too");
        assert_eq!(
            rest.params,
            resume_ask(std::slice::from_ref(&a), "p".into()).params,
            "reason: other_bytes_than_before"
        );
        let one = resume_one_ask(&a, "p".into());
        assert_ne!(one.params, rest.params, "reason: one_yes_for_both");
        assert_eq!(one.operation, OP_RESUME);
        // kept in the file, and an entry from before it is not stopped
        let kept: Tick = serde_json::from_value(serde_json::to_value(&b).unwrap()).unwrap();
        assert!(kept.off);
        assert!(!serde_json::to_string(&a).unwrap().contains("off"));
        // it is not in the signed bytes
        assert_eq!(set_params(&b), set_params(&tick("seat_b", 30, "乙")));
    }

    #[test]
    fn a_list_put_aside_keeps_its_bytes_and_is_never_put_over_another() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        std::fs::write(&p, "{\"ticks\": [").unwrap();
        let name = set_aside(&p, 7).unwrap();
        assert!(!p.exists());
        assert_eq!(
            std::fs::read_to_string(d.path().join(&name)).unwrap(),
            "{\"ticks\": ["
        );
        std::fs::write(&p, "again").unwrap();
        assert!(set_aside(&p, 7).is_err(), "reason: put_over_another");
        assert!(p.exists());
    }

    /// R22: the fixed words exist in the four languages, as the glossary has them.
    #[test]
    fn the_fixed_words_are_the_glossarys() {
        let g: Value =
            serde_json::from_str(include_str!("../../../docs/i18n/GLOSSARY-aib2.json")).unwrap();
        let terms = g["terms"].as_array().unwrap();
        for (key, words) in [
            ("ui.tick.bot", [BOT_ZH, BOT_EN, BOT_JA, BOT_KO]),
            ("ui.tick.head", [HEAD_ZH, HEAD_EN, HEAD_JA, HEAD_KO]),
            ("ui.tick.late", [LATE_ZH, LATE_EN, LATE_JA, LATE_KO]),
            ("ui.tick.late1", [LATE1_ZH, LATE1_EN, LATE1_JA, LATE1_KO]),
        ] {
            let t = terms
                .iter()
                .find(|t| t["key"] == key)
                .unwrap_or_else(|| panic!("reason: not_in_glossary {key}"));
            for (lang, w) in crate::alarm::LANGS.iter().zip(words) {
                assert_eq!(t[*lang], w, "reason: differs {key} {lang}");
            }
        }
    }
}
