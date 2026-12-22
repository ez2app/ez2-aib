//! Threads of many (N-workspace; SPEC-workspace-multiseat-519d0-1118 §1.3, §7, §8): one
//! conversation per item of the project tree, where every member reads the same timeline and
//! `@` calls a seat in. No private messages between seats.
//!
//! - `thread_open {node?, title, members: [{seat, role}]}`: a page or a seat opens a thread.
//!   A tree item has one thread (§1.3, second wave): opening an item that has one answers 200
//!   with it (`existing: true`) and adds the members it did not have; the page does this when
//!   an item of the tree is clicked. Without `node` it is a free thread, always new (201);
//!   a page sending `reuse: "title"` gets the earliest free thread of that title instead
//!   (200 `existing: true`, the members it lacked added), new only when there is none.
//!   A seat may only put seats of its own cabin in, and is a member itself (`author` unless
//!   it lists itself). A person is never a member row: every paired page is the person.
//! - `thread_send {thread_id, body, to?: [seat …] | "all", idem_key?}`: a post. The sender is
//!   the credential (a page is `human:<16 hex>`, a seat `seat:<id>`), never a field. `to` are
//!   the seats called (`@`); the other members are `cc` and are only told (b4297: at their
//!   next turn). A seat posts only in threads it is a member of.
//! - Each called seat gets a delivery row of its own, queued with the text (`post_id` in its
//!   item); delivering it is the seat side's (b4297 @ 點名送達). A safe sender (a safe seat,
//!   or a user folder page) never calls a dgrs seat: that row is written `failed`
//!   (`safe_cannot_send_to_dgrs`) so the page shows who could not be reached.
//! - Limits are the thread's (§1.3): one text at most [`BODY_MAX`] bytes; at most
//!   [`PER_MINUTE`] posts a minute; after [`QUIET_LIMIT`] posts in a row with no person, seats
//!   stop (`thread_needs_a_person`) until a person posts.
//! - Reads: `GET /api/v1/threads?node=` (a page) and `GET /api/v1/threads/t_…` (a page;
//!   texts on the built-in page only), `thread_view {thread_id, cursor?}` (a member seat, with
//!   texts: they are its thread's). Events (`thread.opened`, `thread.posted`) carry lengths and
//!   SHA-256, never the text.

use crate::api::AppState;
use crate::guard::request_id;
use aib_store::{Inserted, Member, MessageRow, ThreadRow};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

pub const OPEN: &str = "thread_open";
pub const SEND: &str = "thread_send";
pub const VIEW: &str = "thread_view";
pub const READ: &str = "thread_read";
/// A seat's own list of the threads it is a member of (`thread_list {node?, limit?}`), so its
/// `aibd mcp` can show it where it may post (third wave 3).
pub const LIST: &str = "thread_list";
/// r40 表情 (DESIGN-r40-chat-backend-18992-1215 §2): put or take back an emoji on a post.
pub const REACT: &str = "thread_react";
/// The emoji a post takes, the r40b page's menu, compared as whole strings (afb95 §2 N3: ❤️ is
/// U+2764 U+FE0F, never normalized first).
pub const REACT_EMOJI: [&str; 8] = [
    "\u{1F44D}",
    "\u{2764}\u{FE0F}",
    "\u{1F602}",
    "\u{1F62E}",
    "\u{1F622}",
    "\u{1F64F}",
    "\u{1F389}",
    "\u{1F914}",
];
/// 「認同」 (b58db r41, Andy 02:4x): a reaction of its own, not one of the eight emoji; put on
/// a post the way they are (`thread_react {emoji: "agree"}`), never on one's own post.
pub const AGREE: &str = "agree";

/// What `thread_react` takes, as `capabilities.thread_react` names it: the eight emoji, then
/// [`AGREE`].
pub fn react_kinds() -> Vec<&'static str> {
    REACT_EMOJI.iter().copied().chain([AGREE]).collect()
}

/// At most this many reactions a minute, one sender in one thread (kept in memory: a restart
/// starts it again).
pub const REACT_PER_MINUTE: usize = 30;

/// Longest text of one post (§1.3: 32 KiB).
pub const BODY_MAX: usize = 32 * 1024;
/// Most posts one thread takes in a minute.
pub const PER_MINUTE: usize = 20;
/// Posts in a row with no person after which seats stop (§1.3: 20 rounds).
pub const QUIET_LIMIT: usize = 20;
/// Longest title.
pub const TITLE_MAX: usize = 200;
/// Most members a thread opens with.
pub const MEMBERS_MAX: usize = 32;
/// Roles of a seat on an item (§1.2: 作者 / 審查 / 驗收 / 換上 / 相依 / 旁聽).
pub const ROLES: [&str; 6] = [
    "author", "reviewer", "verifier", "deployer", "depends", "observer",
];

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "code": code, "message": message, "request_id": request_id() })),
    )
        .into_response()
}

fn internal(what: &str) -> Response {
    refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal", what)
}

fn bad(message: &str) -> Response {
    refuse(StatusCode::BAD_REQUEST, "invalid_request", message)
}

pub(crate) fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Who is acting, as the credential says.
#[derive(Debug, Clone)]
pub struct Sender {
    /// `human:<16 hex>` or `seat:<id>`.
    pub key: String,
    /// A seat's mode is not dgrs, or the page is a user folder page.
    pub safe: bool,
    /// The seat's cabin (a page has none).
    pub cabin: Option<String>,
    /// Texts are given back (a seat, or the built-in page).
    pub with_body: bool,
    /// A user folder page (its words are not the person's: shown as 用戶頁, 5d33a M1).
    pub user_page: bool,
    /// A host seat or a 管理網站 seat: it reads the owner's words only ([`host_reads`]).
    pub host: bool,
    /// G13: aibd brings this seat's turn answer back; the post that called it.
    pub auto_reply_to: Option<String>,
    /// G13: the turn was not done, and why (the post is 「沒做成」).
    pub auto_failed: Option<String>,
    /// The turn was not done on its account's limit (9ad07 12-15): `usage_limit` on the post,
    /// `{family, account, resets_at}` ([`crate::reply_back::limit_item`]).
    pub auto_limit: Option<Value>,
}

impl Sender {
    pub(crate) fn is_person(&self) -> bool {
        self.key.starts_with("human:")
    }
}

/// Whether `body` is one of the thread acts.
pub fn is_thread_act(body: &Value) -> bool {
    matches!(
        body.get("type").and_then(Value::as_str),
        Some(OPEN | SEND | VIEW | READ | LIST | REACT)
    )
}

/// `t_` and 16 lowercase hex.
pub fn thread_id_ok(t: &str) -> bool {
    t.strip_prefix("t_").is_some_and(|h| {
        h.len() == 16
            && h.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

/// A member given as `seat:<id>` or a bare seat id ⇒ `seat:<id>`.
fn seat_key(s: &str) -> Option<String> {
    let k = if s.starts_with("seat:") {
        s.to_owned()
    } else {
        format!("seat:{s}")
    };
    crate::messages::key_ok(&k).then_some(k)
}

/// Who a post calls and who it only tells. `to` is `None` (nobody called), `"all"`, or a list
/// of member seats; the sender is never in either list. `Err` is the refusal code.
/// `@all` narrowed to the seats running now: the called ones that are not move to `cc`.
pub fn all_present(
    to: Vec<String>,
    mut cc: Vec<String>,
    live: &[String],
) -> (Vec<String>, Vec<String>) {
    let (run, idle): (Vec<String>, Vec<String>) = to.into_iter().partition(|k| {
        live.iter()
            .any(|l| k.strip_prefix("seat:") == Some(l.as_str()))
    });
    cc.extend(idle);
    cc.sort();
    (run, cc)
}

/// Whether a dgrs seat may read this post's text: only when this machine's dgrs switch is on
/// and its sender was not safe (5d33a PREREAD 2feffc7b M1; the same rule as the catch-up,
/// f0074760 / a85fa439: a post that does not say counts as safe).
pub fn dgrs_reads(p: &MessageRow, switch_on: bool) -> bool {
    switch_on && p.item.get("sender_safe").and_then(Value::as_bool) == Some(false)
}

/// The field a dgrs seat's thread_view carries in place of a post's text it may not read
/// (9ad07 12-17: the post showed a blank body and said no reason; afb95 ruling, L): one line,
/// never any part of the text; `len` and `body_sha256` stay as they are.
pub const WITHHELD: &str = "withheld";
/// The sender was a safe seat (afb95's ruling, verbatim; the English after it).
pub const WITHHELD_SAFE: &str =
    "這則是安全席寫的,這一席讀不到本文 / written by a safe seat; this seat cannot read its text";
/// The post does not say its sender was not safe, so it counts as safe (afb95, verbatim).
pub const WITHHELD_UNSAID: &str = "這則沒有標明寄件的席,當成安全席;這一席讀不到本文 / the post does not say its sender, so it counts as a safe seat's; this seat cannot read its text";
/// The seat reading is raised for a time (DESIGN-perm-four-18992-1219-r4 §一 10).
pub const WITHHELD_RAISED: &str = "這一席暫時提高權限中,別席這段時間寫的先扣住,降回後讀得到 / this seat is raised for a time; what other seats write now is readable once it is back";
/// The sender was not safe, but this machine's dgrs switch is off (afb95, verbatim).
pub const WITHHELD_SWITCH_OFF: &str = "這台的完全權限讀取開關是關的;這一席讀不到這則本文 / this machine's dgrs read switch is off; this seat cannot read this post's text";

/// Why a dgrs seat may not read `p`, asked only when [`dgrs_reads`] said no: a sender that
/// was not safe is held back only by the switch being off.
pub fn withheld_why(p: &MessageRow) -> &'static str {
    // afb95 REVIEW 408d48392e: the Some(false) arm is right only while the switch being off is
    // the one other reason a post is held; a new reason to hold gets its own line, not this one
    match p.item.get("sender_safe").and_then(Value::as_bool) {
        Some(true) => WITHHELD_SAFE,
        None => WITHHELD_UNSAID,
        Some(false) => WITHHELD_SWITCH_OFF,
    }
}

/// Whether `p`'s text is kept from the seat `s` reading it: raised for a time, and another seat
/// (or a user folder page) wrote it since.
fn kept_from_raised(s: &Sender, p: &MessageRow) -> bool {
    let person = p.from_key.starts_with("human:")
        && p.item.get("user_page").and_then(Value::as_bool) != Some(true);
    !s.is_person()
        && p.from_key != s.key
        && !person
        && crate::perm_raise_do::keeps_from(s.key.trim_start_matches("seat:"), p.created_unix)
}

/// Whether a host seat may read this post's text: only the owner's, posted from this run's
/// built-in page (3e53b REVIEW-jia7 B, 11-29: a member reads the whole conversation with
/// thread_view, other seats' words and a limited page's with it; a host seat takes the owner's
/// words only). A seat's post, aibd's own note, a user folder page's or a carried pairing's
/// (`sender_safe`), and a post that does not say: `{len, sha256}` and who posted it.
pub fn host_reads(p: &MessageRow) -> bool {
    let flag = |k: &str| p.item.get(k).and_then(Value::as_bool);
    p.from_key.starts_with("human:")
        && p.item.get("sender_kind").and_then(Value::as_str) == Some("human")
        && flag("sender_safe") == Some(false)
        && flag("user_page") != Some(true)
}

/// A thread object as a host seat reads it: a title is given only when the thread was opened
/// under the built-in page's key of the person (`built_in`, [`crate::person::key_for`]); one a
/// seat, aibd or a user folder page opened (its key is another: 3e53b REVIEW-jia8 L1), or any
/// while that key is not known, is `{len, sha256}`. (A pairing carried over an update opens
/// under the built-in key too: its title is still read.)
fn for_host_reader(o: &mut Value, t: &ThreadRow, built_in: Option<&str>) {
    if built_in.is_some_and(|k| k == t.opened_by) {
        return;
    }
    if let Some(m) = o.as_object_mut() {
        m.insert(
            "title".into(),
            crate::workspace::words_or_hash(&t.title, false),
        );
    }
}

pub fn split_to(
    members: &[String],
    sender: &str,
    to: Option<&Value>,
) -> Result<(Vec<String>, Vec<String>), &'static str> {
    let others: Vec<String> = members.iter().filter(|m| *m != sender).cloned().collect();
    let called: Vec<String> = match to {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::String(s)) if s == "all" => others.clone(),
        Some(Value::Array(a)) => {
            let mut v = BTreeSet::new();
            for x in a {
                let k = x.as_str().and_then(seat_key).ok_or("to_not_a_seat")?;
                if k == sender {
                    continue;
                }
                if !others.contains(&k) {
                    return Err("to_not_a_member");
                }
                v.insert(k);
            }
            v.into_iter().collect()
        }
        Some(_) => return Err("to_not_a_seat"),
    };
    let cc = others.into_iter().filter(|m| !called.contains(m)).collect();
    Ok((called, cc))
}

/// Whether a thread takes one more post now: `recent` is `(created_unix, sender_kind)` of
/// the last posts, newest first. `Err` is the refusal code.
pub fn pace(recent: &[(i64, String)], now: i64, person: bool) -> Result<(), &'static str> {
    if recent.iter().filter(|(t, _)| now - *t < 60).count() >= PER_MINUTE {
        return Err("thread_rate_limited");
    }
    if !person
        && recent.len() >= QUIET_LIMIT
        && recent
            .iter()
            .take(QUIET_LIMIT)
            .all(|(_, k)| k.as_str() != "human")
    {
        return Err("thread_needs_a_person");
    }
    Ok(())
}

/// NR4 (18992 DESIGN-r46-msg-need-wake r2 §3, afb95 L1): what a seat refused by [`pace`] is told,
/// in plain words, and what it can do. The quiet limit is there so the thread waits for a person:
/// its words do not send the seat to another way of talking.
pub fn pace_words(code: &str) -> &'static str {
    match code {
        "thread_needs_a_person" => {
            "not posted: the last 20 posts in this thread are all from seats; seats post here again once a person writes in it"
        }
        "thread_rate_limited" => {
            "not posted: this thread took 20 posts in the last minute; post again in 60 seconds"
        }
        _ => "not posted",
    }
}

/// A host seat is called by the owner alone (Andy 11-29 12:1x; [`crate::seat_send::may_send`]
/// says why): a post a seat wrote, aibd's bringing a seat's answer back included, does not call
/// one. The owner's own post from this run's built-in page does.
pub fn host_person_only(sender_is_person: bool, to_mode: Option<&str>) -> Option<&'static str> {
    if !sender_is_person && to_mode == Some("site") {
        return Some(crate::seat_send::SITE_PERSON_ONLY);
    }
    (!sender_is_person && to_mode == Some("host")).then_some(crate::seat_send::HOST_PERSON_ONLY)
}

/// Why a called seat cannot get a post from this sender, if it cannot. (A page held to safe
/// seats is refused first, by the seat box's own rule: [`crate::seat_input::limited_page_refused`].)
pub fn unreachable(sender_safe: bool, to_mode: Option<&str>) -> Option<&'static str> {
    (sender_safe && to_mode == Some("dgrs")).then_some("safe_cannot_send_to_dgrs")
}

pub(crate) fn digest(t: &str) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(t.as_bytes())
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn thread_object(t: &ThreadRow, members: &[Member]) -> Value {
    json!({
        "thread_id": t.thread_id,
        "node": t.node,
        "title": t.title,
        "opened_by": t.opened_by,
        "created": t.created,
        "members": members.iter().map(|m| json!({"seat": m.member, "role": m.role})).collect::<Vec<_>>(),
    })
}

/// A post as the page reads it: the message object plus `to`, `cc` and each `@`'s own state.
/// Who has read up to (or past) this post: the readers whose mark sits at or after it
/// (`pos` = the post's place in the order written).
fn readers_of(pos: Option<i64>, marks: &[(String, String, i64)]) -> Vec<String> {
    marks
        .iter()
        .filter(|(_, _, at)| pos.is_some_and(|p| *at >= p))
        .map(|(r, _, _)| r.clone())
        .collect()
}

/// A council post's fields as the page reads them (item key, post key): `kind` is said as
/// `council_kind`, never beside the message's own `kind` (talk_kind).
const COUNCIL_FIELDS: [(&str, &str); 6] = [
    ("kind", "council_kind"),
    ("council", "council"),
    ("members", "members"),
    ("item_id", "item_id"),
    ("verdict", "verdict"),
    ("choice", "choice"),
];

pub(crate) fn post_object(
    p: &MessageRow,
    pos: Option<i64>,
    deliveries: &[MessageRow],
    marks: &[(String, String, i64)],
    me: &str,
    with_body: bool,
) -> Value {
    let mut o = crate::messages::object(p, me, with_body);
    let list = |k: &str| p.item.get(k).cloned().unwrap_or_else(|| json!([]));
    let calls: Vec<Value> = deliveries
        .iter()
        .filter(|d| d.item.get("post_id").and_then(Value::as_str) == Some(&p.message_id))
        .map(|d| {
            let mut c = json!({
                "seat": d.to_key,
                "message_id": d.message_id,
                "state": crate::messages::state_of(&d.item),
                "status": d.item.get("status"),
                "revision": d.rev,
            });
            if let (Some(code), Some(m)) = (d.item.get("failed_code"), c.as_object_mut()) {
                m.insert("failed_code".into(), code.clone());
                // a carried pairing's refusal names its re-confirm key, as the seat box's
                // does (the row kept it and the page never got it: 6de29858cc)
                if let Some(act) = d.item.get("reconfirm_act") {
                    m.insert("reconfirm_act".into(), act.clone());
                }
                // what the sender does next, where the code has words of its own
                if let Some(words) = code.as_str().and_then(crate::seat_send::refusal_help) {
                    m.insert("failed_message".into(), json!(words));
                }
            }
            c
        })
        .collect();
    if let Some(m) = o.as_object_mut() {
        m.insert("to".into(), list("to"));
        m.insert("cc".into(), list("cc"));
        m.insert("calls".into(), json!(calls));
        m.insert("read_by".into(), json!(readers_of(pos, marks)));
        m.insert("sender_kind".into(), json!(p.item.get("sender_kind")));
        // G13 (0eed7 VERIFY-g13 L1): a turn's answer brought back shows as one
        // usage_limit: aibd's own, a turn failed on its account's limit (9ad07 12-15)
        for k in [
            "auto",
            "reply_to",
            "failed",
            "not_running",
            "usage_limit",
            "mood",
        ] {
            if let Some(v) = p.item.get(k) {
                m.insert(k.into(), v.clone());
            }
        }
        // b58db 12-15: a council's own posts say which they are and of which council, so the
        // page draws the meeting card (GET /api/v1/dev-flow/councils/{id}); the ask names its
        // members, a conclusion its verdict. Only aibd writes auto: council (threads_council).
        if p.item.get("auto").and_then(Value::as_str) == Some(crate::threads_council::AUTO) {
            for (from, to) in COUNCIL_FIELDS {
                if let Some(v) = p.item.get(from) {
                    m.insert(to.into(), v.clone());
                }
            }
        }
        // 5b560 12-08: the ids of the pictures a person posted with it; b58db 12-16: and
        // their kind, length and size
        if let Some(ids) = p.item.get("media") {
            m.insert("media".into(), ids.clone());
        }
        if let Some(meta) = p.item.get("media_meta") {
            m.insert("media_meta".into(), meta.clone());
        }
        // 0eed7 VERIFY-oneline2 M1: an imported summary / handoff / document names its file,
        // so the page can open it (GET /api/v1/doc); the title follows the body rule
        if let Some(d) = doc_of(p, with_body) {
            m.insert("doc".into(), d);
        }
    }
    o
}

/// A post's documents: `n` (its place, what GET /api/v1/doc takes), `kind` (the doc wall's
/// name prefix), `root`, and with the words (not on the user page, 5d33a
/// CHECK-userpage-docname: the name can say customer / members) `file`; the title follows the
/// body rule. Only names the doc wall opens (0eed7 r2 N2). `None` when it names none.
fn doc_of(p: &MessageRow, words: bool) -> Option<Value> {
    // one `{…}` or a list, as docs::doc_of reads it
    let docs: Vec<&Value> = match p.item.get("doc")? {
        Value::Array(a) => a.iter().collect(),
        d @ Value::Object(_) => vec![d],
        _ => return None,
    };
    let out: Vec<Value> = docs
        .into_iter()
        .enumerate()
        .filter_map(|(n, d)| {
            // 0eed7 r2 N2: only a name the doc wall opens (no link that answers 403)
            let file = d.get("file")?.as_str().filter(|f| crate::docs::listed(f))?;
            let kind = crate::docs::DOC_KINDS
                .iter()
                .find(|k| file.starts_with(*k))?
                .trim_end_matches('-');
            let title = d.get("title").and_then(Value::as_str).unwrap_or("");
            let mut o = json!({
                "n": n,
                "kind": kind,
                "root": d.get("root").and_then(Value::as_str).unwrap_or("pending"),
                "title": crate::workspace::words_or_hash(title, words),
            });
            if words {
                o["file"] = json!(file);
            }
            Some(o)
        })
        .collect();
    (!out.is_empty()).then(|| json!(out))
}

/// Who is in a thread now. A tree item's thread is that item's own assignments, read at each
/// use (5d33a wave-2 N1: removing an assignment takes the thread away the next time; N2 / C3:
/// a seat on an item above gets nothing); the members written at open are not used for it.
/// A free thread (no node) is the members written when it was opened. When the assignments
/// cannot be read a tree item's thread has no seat (closed rather than open). Blocking.
pub fn members_now(t: &ThreadRow, stored: Vec<Member>) -> Vec<Member> {
    let Some(node) = t.node.as_deref() else {
        return stored;
    };
    let mut out: Vec<Member> = Vec::new();
    for (seat, role) in crate::assign::members_of(node).unwrap_or_default() {
        let Some(member) = seat_key(&seat) else {
            continue;
        };
        if !out.iter().any(|m| m.member == member) {
            out.push(Member { member, role });
        }
    }
    out
}

/// The threads `member` is in now, newest first, at most `lim` (all with `None`, the person):
/// its free threads by the written members, and the threads of the items it is assigned on
/// now (not the members written at open). `node` keeps one item. What a seat may catch up on
/// is this list too (5d33a 7bfb32ab N1). Blocking.
pub fn threads_of(
    db: &aib_store::MessageDb,
    member: Option<&str>,
    node: Option<&str>,
    lim: u32,
) -> aib_store::Result<Vec<ThreadRow>> {
    let Some(me) = member else {
        return db.threads_list(node, None, lim);
    };
    let mut ts: Vec<ThreadRow> = db
        .threads_list(node, Some(me), lim)?
        .into_iter()
        .filter(|t| t.node.is_none())
        .collect();
    let mine = crate::assign::nodes_of(me.trim_start_matches("seat:")).unwrap_or_default();
    for n in mine.iter().filter(|n| node.is_none_or(|x| x == n.as_str())) {
        ts.extend(db.threads_list(Some(n), None, lim)?);
    }
    ts.sort_by(|a, b| (b.last_unix, &b.thread_id).cmp(&(a.last_unix, &a.thread_id)));
    ts.truncate(usize::try_from(lim.clamp(1, aib_store::PAGE_MAX)).unwrap_or(1));
    Ok(ts)
}

/// Whether `member` is in thread `thread_id` now: a call queued before an assignment was
/// removed is not delivered after it (5d33a 7bfb32ab N2; for the catch-up delivery). Blocking.
pub fn is_member_now(
    db: &aib_store::MessageDb,
    thread_id: &str,
    member: &str,
) -> aib_store::Result<bool> {
    let Some(t) = db.thread_get(thread_id)? else {
        return Ok(false);
    };
    let m = members_now(&t, db.thread_members(thread_id)?);
    Ok(m.iter().any(|x| x.member == member))
}

/// The seats that are members of `thread_id` now, in their order, each as its key.
pub(crate) fn seats_now(
    db: &aib_store::MessageDb,
    thread_id: &str,
) -> aib_store::Result<Vec<String>> {
    let Some(t) = db.thread_get(thread_id)? else {
        return Ok(Vec::new());
    };
    let all = members_now(&t, db.thread_members(thread_id)?);
    let seats = all.into_iter().map(|m| m.member);
    Ok(seats.filter(|m| m.starts_with("seat:")).collect())
}

pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> aib_store::Result<T> + Send + 'static,
) -> Option<T> {
    tokio::task::spawn_blocking(f).await.ok()?.ok()
}

async fn seat_metas(st: &AppState) -> Option<Vec<aib_store::SeatMeta>> {
    let store = st.store.clone();
    blocking(move || store.seat_metas()).await
}

/// `thread_open {node?, title, members: [{seat, role}]}`.
pub async fn open_as(st: AppState, s: Sender, body: Value) -> Response {
    let title = body.get("title").and_then(Value::as_str).map(str::trim);
    let Some(title) = title.filter(|t| !t.is_empty() && t.len() <= TITLE_MAX) else {
        return bad("title is 1–200 bytes");
    };
    let node = match body.get("node") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) if !n.is_empty() && n.len() <= 128 => Some(n.clone()),
        Some(_) => return bad("node is the id of a project tree item"),
    };
    // §17-1: the writer gives the kind when it opens the thread
    let category = match body.get("category") {
        None | Some(Value::Null) => None,
        Some(Value::String(k)) if aib_store::CATEGORIES.contains(&k.as_str()) => Some(k.clone()),
        Some(_) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                "category_unknown",
                "category is council, summary, handoff, drive or shadow",
            )
        }
    };
    let list = match body.get("members") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) if a.len() <= MEMBERS_MAX => a.clone(),
        Some(_) => return bad("members is a list of at most 32 {seat, role}"),
    };
    let mut members: Vec<Member> = Vec::new();
    for m in &list {
        let (Some(k), Some(role)) = (
            m.get("seat").and_then(Value::as_str).and_then(seat_key),
            m.get("role").and_then(Value::as_str),
        ) else {
            return bad("a member is {seat, role}");
        };
        if !ROLES.contains(&role) {
            return bad("role is author, reviewer, verifier, deployer, depends or observer");
        }
        if members.iter().any(|x| x.member == k) {
            return bad("a seat is a member once");
        }
        members.push(Member {
            member: k,
            role: role.to_owned(),
        });
    }
    if !s.is_person() && !members.iter().any(|m| m.member == s.key) {
        members.push(Member {
            member: s.key.clone(),
            role: "author".into(),
        });
    }
    let Some(metas) = seat_metas(&st).await else {
        return internal("seats not read");
    };
    for m in &members {
        let id = m.member.trim_start_matches("seat:");
        let Some(meta) = metas.iter().find(|x| x.seat_id == id) else {
            return refuse(
                StatusCode::NOT_FOUND,
                "seat_not_found",
                "a member is not a seat",
            );
        };
        // a seat opens threads with the seats of its cabin only
        if !s.is_person() && meta.cabin != s.cabin {
            return refuse(
                StatusCode::FORBIDDEN,
                "seat_not_in_cabin",
                "a seat opens a thread with the seats of its own cabin",
            );
        }
    }
    // a seat opens a tree item's thread only when it is assigned on that item itself (C3)
    if let (false, Some(n)) = (s.is_person(), node.clone()) {
        let me = s.key.trim_start_matches("seat:").to_owned();
        let on = blocking(move || {
            Ok(crate::assign::members_of(&n)
                .unwrap_or_default()
                .iter()
                .any(|(seat, _)| *seat == me))
        })
        .await;
        if on != Some(true) {
            return refuse(
                StatusCode::FORBIDDEN,
                "not_assigned_here",
                "a seat opens the thread of a tree item it is assigned on",
            );
        }
    }
    let Ok(thread_id) = crate::sessions::new_id("t_") else {
        return internal("no thread id");
    };
    let (now, at) = (crate::sessions::now_rfc3339(), now_unix());
    let t = ThreadRow {
        thread_id,
        node,
        title: title.to_owned(),
        opened_by: s.key.clone(),
        created: now,
        created_unix: at,
        last_unix: at,
    };
    // a tree item's members are its assignments: the list sent is not written (5d33a N3)
    let written = if t.node.is_some() {
        Vec::new()
    } else {
        members.clone()
    };
    // 043dd 02:42: a page reopening its free thread by title adds the seats it lacks
    let by_title = s.is_person() && t.node.is_none() && body.get("reuse") == Some(&json!("title"));
    let (db, t2, m2) = (st.messages.clone(), t.clone(), written);
    let opened = blocking(move || {
        if by_title {
            db.thread_open_by_title(t2, m2)
        } else {
            db.thread_open(t2, m2)
        }
    });
    match opened.await {
        Some(aib_store::Opened::New) => {}
        // the tree item's one thread (§1.3): the page clicked an item that has one
        Some(aib_store::Opened::Existing(found)) => {
            let (db, id) = (st.messages.clone(), found.thread_id.clone());
            let f2 = (*found).clone();
            let Some((all, kind)) = blocking(move || {
                let kind = db.categories_of(std::slice::from_ref(&id))?.remove(&id);
                Ok((members_now(&f2, db.thread_members(&id)?), kind))
            })
            .await
            else {
                return internal("thread not read");
            };
            // the item's thread keeps its own kind
            let mut o = thread_object(&found, &all);
            with_kind(&mut o, kind.as_ref());
            return Json(json!({ "thread": o, "existing": true })).into_response();
        }
        Some(aib_store::Opened::Taken) => {
            return refuse(StatusCode::CONFLICT, "thread_exists", "try again")
        }
        None => return internal("thread not written"),
    }
    if let Some(k) = category.clone() {
        let (db, id) = (st.messages.clone(), t.thread_id.clone());
        if blocking(move || db.thread_set_category(&id, &k))
            .await
            .is_none()
        {
            return internal("thread kind not written");
        }
    }
    // a tree item's thread shows who is in it now (its assignments), not the list sent
    let shown = match t.node {
        None => members.clone(),
        Some(_) => {
            let (t2, m2) = (t.clone(), members.clone());
            blocking(move || Ok(members_now(&t2, m2)))
                .await
                .unwrap_or_default()
        }
    };
    let _ = crate::messages::journal(
        st.store.clone(),
        st.messages.clone(),
        "thread.opened",
        json!({
            "thread_id": t.thread_id, "node": t.node, "opened_by": t.opened_by,
            "category": category,
            "members": shown.iter().map(|m| json!({"seat": m.member, "role": m.role})).collect::<Vec<_>>(),
        }),
        Vec::new(),
    )
    .await;
    let mut o = thread_object(&t, &shown);
    with_kind(&mut o, category.as_ref());
    // 043dd 02:48: `existing` is said both ways, so a page tells this aibd from one without
    // `reuse` (which leaves the key out)
    (
        StatusCode::CREATED,
        Json(json!({ "thread": o, "existing": false })),
    )
        .into_response()
}

/// The thread, its members' keys, and whether `s` may read and post in it.
pub(crate) async fn load(
    st: &AppState,
    s: &Sender,
    thread_id: &str,
) -> Result<(ThreadRow, Vec<Member>), Box<Response>> {
    let gone = || refuse(StatusCode::NOT_FOUND, "thread_not_found", "no such thread");
    if !thread_id_ok(thread_id) {
        return Err(Box::new(gone()));
    }
    let (db, id) = (st.messages.clone(), thread_id.to_owned());
    let got = blocking(move || {
        let Some(t) = db.thread_get(&id)? else {
            return Ok(None);
        };
        let m = members_now(&t, db.thread_members(&id)?);
        Ok(Some((t, m)))
    })
    .await;
    let Some(Some((t, members))) = got else {
        return Err(Box::new(gone()));
    };
    if !s.is_person() && !members.iter().any(|m| m.member == s.key) {
        return Err(Box::new(gone()));
    }
    Ok((t, members))
}

/// `reply_to` that is not a post of this thread (afb95 §1 M1: a delivery row of it).
pub const REPLY_NOT_A_POST: &str = "reply_not_a_post";
/// `reply_to` that names no post: none with that id, or one of another thread (the same answer).
pub const REPLY_NOT_FOUND: &str = "reply_not_found";

/// A post's id as aibd makes it ([`crate::sessions::new_id`] with `q_`: 16 lowercase hex).
pub fn post_id_ok(id: &str) -> bool {
    id.len() == 18
        && id.starts_with("q_")
        && id
            .bytes()
            .skip(2)
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The `reply_to` a sender gave, by its form alone (afb95 §1 N1: before any read): none, or a
/// post id; aibd's own bringing back of a turn's answer (`auto`) names what it answers itself,
/// so a body that brings one too is refused (`field_not_allowed`).
pub fn reply_field(v: Option<&Value>, auto: bool) -> Result<Option<String>, &'static str> {
    let r = match v {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(r)) if post_id_ok(r) => r.clone(),
        Some(_) => return Err(REPLY_NOT_A_POST),
    };
    if auto {
        return Err("field_not_allowed");
    }
    Ok(Some(r))
}

/// A mood's fields that are wrong (`mood_invalid`).
pub const MOOD_INVALID: &str = "mood_invalid";
/// At most this many [emoji, word, why] in one post.
pub const MOOD_MAX: usize = 3;

/// A character a mood's field never has (afb95 §3 M1): a control character (a line break
/// included) or a hidden one ([`crate::nav_folders::is_hidden_char`]: bidi, LRM / RLM, zero
/// width, Tag characters); the emoji may join its parts with U+200D, and nothing else hidden.
fn mood_char_bad(c: char, emoji: bool) -> bool {
    c.is_control() || (crate::nav_folders::is_hidden_char(c) && !(emoji && c == '\u{200D}'))
}

/// `mood: [[emoji, word, why], …]` by its form alone (DESIGN-r40-chat-backend §3): 1 to
/// [`MOOD_MAX`]; the emoji 1–16 bytes, not blank; the word 1–12 characters, not blank; why 0–200
/// characters; no field with a [`mood_char_bad`] character. The sender's own words, so the
/// emoji is any (a list would not hold 😤 or 🫠). aibd's bringing back of a turn's answer
/// (`auto`) has none: a body that brings one too is refused (`field_not_allowed`).
pub fn mood_field(v: Option<&Value>, auto: bool) -> Result<Option<Value>, &'static str> {
    let list = match v {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(a)) if (1..=MOOD_MAX).contains(&a.len()) => a,
        Some(_) => return Err(MOOD_INVALID),
    };
    if auto {
        return Err("field_not_allowed");
    }
    for one in list {
        let Some([Value::String(e), Value::String(w), Value::String(y)]) =
            one.as_array().map(Vec::as_slice)
        else {
            return Err(MOOD_INVALID);
        };
        let fits = (1..=16).contains(&e.len())
            && !e.trim().is_empty()
            && (1..=12).contains(&w.chars().count())
            && !w.trim().is_empty()
            && y.chars().count() <= 200
            && !e.chars().any(|c| mood_char_bad(c, true))
            && !w.chars().any(|c| mood_char_bad(c, false))
            && !y.chars().any(|c| mood_char_bad(c, false));
        if !fits {
            return Err(MOOD_INVALID);
        }
    }
    Ok(Some(Value::Array(list.clone())))
}

/// Whether `row` (what `reply_to` names, read by id) is a post of `thread_id`; the order is fixed
/// (afb95 §1 M1): not there, or of another thread, is one and the same 404 (a member cannot tell
/// that an id lives elsewhere, a private letter's row included); a delivery row of this thread
/// (its `to_key` is a seat) is 400.
pub fn reply_target(
    row: Option<&MessageRow>,
    thread_id: &str,
) -> Result<(), (StatusCode, &'static str)> {
    let Some(p) = row else {
        return Err((StatusCode::NOT_FOUND, REPLY_NOT_FOUND));
    };
    if p.thread_id != thread_id {
        return Err((StatusCode::NOT_FOUND, REPLY_NOT_FOUND));
    }
    if p.to_key != thread_id {
        return Err((StatusCode::BAD_REQUEST, REPLY_NOT_A_POST));
    }
    Ok(())
}

/// `thread_send {thread_id, body, to?, idem_key?, reply_to?}`. `reply_to` points, it calls no
/// one: only `to` wakes a seat. The same `idem_key` sent again gives the first post back, its
/// `reply_to` too (only the text is compared).
pub async fn send_as(st: AppState, s: Sender, body: Value) -> Response {
    // C18 (3e53b PREREAD r1 point 1 a): a host seat posts in no conversation. The one fence for
    // every path that posts as a seat, its brought-back turn answer included (reply_back only
    // puts aibd's fixed words in its place); its answers stay in its own window.
    if s.host && !s.is_person() {
        return refuse(
            StatusCode::FORBIDDEN,
            crate::host_exec::HOST_TOOLS_ONLY,
            "a host seat's words stay in its own window",
        );
    }
    // N-ws-doc-link (5d33a CHECKLIST-doc-link D2): a post's document is registered by aibd or
    // the import, never by the sender, or a seat could hand the person's page any file
    if body.get("doc").is_some() {
        return refuse(
            StatusCode::BAD_REQUEST,
            "unknown_field",
            "doc is not set by a post; aibd registers it",
        );
    }
    let (Some(thread_id), Some(text)) = (
        body.get("thread_id").and_then(Value::as_str),
        body.get("body").and_then(Value::as_str),
    ) else {
        return bad("body must be {type, thread_id, body}");
    };
    // §17-4 / 5d33a CHECKLIST-doc-link D2: a post's doc and source are written by aibd and
    // its import only; a page or a seat cannot name a file for the person's page to read
    // `auto` stays here (afb95 REVIEW §1): a post marked auto by aibd is left out of the pace
    // (DESIGN-r40-chat-backend §4), so a sender that could write it would slip QUIET_LIMIT
    // `words_sha` too: a sender that could write it would say the same words past the fourth
    if ["doc", "source", "auto", "words_sha"]
        .iter()
        .any(|k| body.get(*k).is_some())
    {
        return refuse(
            StatusCode::BAD_REQUEST,
            "field_not_allowed",
            "doc, source, auto and words_sha are written by aibd, not sent",
        );
    }
    // r40 回覆某一句 (DESIGN-r40-chat-backend §1): the post it answers, a post of this thread;
    // its form here (afb95 N1), where it is after load() (a non-member learns nothing)
    let reply_to = match reply_field(body.get("reply_to"), s.auto_reply_to.is_some()) {
        Ok(r) => r,
        Err(code) => return refuse(
            StatusCode::BAD_REQUEST,
            code,
            "reply_to is a post of this thread (q_ and 16 hex); a brought-back answer's is aibd's",
        ),
    };
    // r40 情緒 (DESIGN-r40-chat-backend §3, afb95 §3 M1): what the sender says it feels, by its
    // form; aibd brings a turn's answer back with none of its own
    let mood = match mood_field(body.get("mood"), s.auto_reply_to.is_some()) {
        Ok(m) => m,
        Err(code) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                code,
                "mood is 1–3 [emoji, word, why]: emoji 1–16 bytes, word 1–12 characters, why up to 200; no line break or hidden character",
            )
        }
    };
    if text.trim().is_empty() || text.len() > BODY_MAX {
        return refuse(
            StatusCode::PAYLOAD_TOO_LARGE,
            "text_too_long",
            "a post is 1 byte to 32 KiB",
        );
    }
    // DESIGN-attach8-drafts-18992: the person's pictures on a post, at most the page's number (8
    // by default), counted before any is read: past it is 400 too_many_attachments, as
    // seat_input. A seat's own `images` stay 4 (media::SEAT_IMAGES_MAX; 9ad07 12-18)
    if let Some(r) = crate::attach_limit::check(&[body.get("media")]) {
        return r;
    }
    // 5b560 12-08 (Andy 截圖貼上): `media: [id …]`, the person's from the built-in page in this
    // pairing only: each called seat gets the pictures in its own folder and their paths under
    // the words it is typed; the post keeps the ids for the page
    let Ok(media) = crate::media::attach_ids(body.get("media")) else {
        return bad("media must be 1 to 12 picture ids");
    };
    if media.is_some() && !(s.is_person() && !s.safe && s.with_body) {
        return refuse(
            StatusCode::FORBIDDEN,
            "page_only",
            "pictures are posted from the built-in page in this pairing only",
        );
    }
    // §6.14 a Claude Duet (bot) seat's files (`bot_files: [{file, name}]`), the person's from
    // the built-in page, to one bot seat: into its synced attachments folder (duet_attach)
    let bot_files = match crate::duet_attach::files_field(body.get("bot_files")) {
        Ok(f) => f,
        Err(()) => return bad("bot_files must be 1 to 12 {file, name}"),
    };
    if bot_files.is_some() && !(s.is_person() && !s.safe && s.with_body) {
        return refuse(
            StatusCode::FORBIDDEN,
            "page_only",
            "files are posted from the built-in page in this pairing only",
        );
    }
    // DESIGN-seat-images r0 (9ad07 12-16): a seat's own pictures, as bytes it read itself (aibd
    // never opens a path a seat names); a page posts with media, a brought-back answer has none
    let images = match crate::media::seat_images(body.get("images")) {
        Ok(i) => i,
        Err(code) => return crate::media::seat_images_refused(code),
    };
    if images.is_some() && (s.is_person() || media.is_some() || s.auto_reply_to.is_some()) {
        return crate::media::seat_images_refused("images_invalid");
    }
    let idem = match body.get("idem_key") {
        None | Some(Value::Null) => None,
        Some(Value::String(k))
            if (1..=crate::messages::IDEM_MAX).contains(&k.len())
                && k.bytes().all(|b| b.is_ascii_graphic()) =>
        {
            Some(k.clone())
        }
        Some(_) => return bad("idem_key is 1–64 printable characters"),
    };
    let (t, members) = match load(&st, &s, thread_id).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    if let Some(r) = &reply_to {
        let (db, r2) = (st.messages.clone(), r.clone());
        let Some(got) = blocking(move || db.get(&r2)).await else {
            return internal("reply_to not read");
        };
        if let Err((status, code)) = reply_target(got.as_ref(), &t.thread_id) {
            return refuse(status, code, "reply_to is a post of this thread");
        }
    }
    let keys: Vec<String> = members.iter().map(|m| m.member.clone()).collect();
    let (to, cc) = match split_to(&keys, &s.key, body.get("to")) {
        Ok(x) => x,
        Err(code) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                code,
                "to is \"all\" or a list of the thread's member seats; a seat that is not a member cannot be called in by a seat: ask the person in this thread to @ it in (the page puts it on the item)",
            )
        }
    };
    // §5: @all is every seat present (running); the idle members are only told (5d33a
    // PREREAD 2feffc7b N1: calling them would wake them)
    let (to, cc) = if body.get("to").and_then(Value::as_str) == Some("all") {
        all_present(to, cc, &st.sessions.live_seats())
    } else {
        (to, cc)
    };
    let sha = digest(text);
    // the same key from the same sender: the first post, nothing written again
    if let Some(k) = &idem {
        let (db, o, k2) = (st.messages.clone(), s.key.clone(), k.clone());
        match blocking(move || db.by_idem(&o, &k2)).await {
            Some(Some(r)) if r.thread_id == t.thread_id && r.body_sha256 == sha => {
                return answer_post(&st, &s, r, StatusCode::OK, &[]).await
            }
            Some(Some(_)) => {
                return refuse(
                    StatusCode::CONFLICT,
                    "idem_conflict",
                    "this idem_key was used for another text",
                )
            }
            Some(None) => {}
            None => return internal("messages not read"),
        }
    }
    let (db, tid) = (st.messages.clone(), t.thread_id.clone());
    let at = now_unix();
    let Some(recent) = blocking(move || db.recent_posts(&tid, QUIET_LIMIT as u32)).await else {
        return internal("thread not read");
    };
    let open = crate::seat_send::level() == crate::talk_limit::Level::Unlimited;
    // 「全不設限」 alone: a seat's own post (not its turn's answer aibd brings back) with words
    // this conversation had three times within the hour is not posted, before any count
    let words = words_count(&s, open).then(|| crate::talk_same::print_hex(text));
    if let Some(w) = words.clone() {
        let (db, tid) = (st.messages.clone(), t.thread_id.clone());
        let Some(n) = blocking(move || db.same_words_posts(&tid, &w, at - 3600)).await else {
            return internal("thread not read");
        };
        let held = n >= crate::talk_same::TIMES as u64;
        if held {
            crate::seat_send::thread_same_words(&t.thread_id, true);
            let code = crate::talk_same::CODE;
            tracing::info!(why = code, "thread_refused");
            return refuse(StatusCode::TOO_MANY_REQUESTS, code, crate::talk_same::WORDS);
        }
    }
    let looked_at = words.is_some();
    let paced = pace(&recent, at, s.is_person());
    let lifted = quiet_lifted(&recent, open, crate::seat_send::quiet_from());
    if let Err(code) = paced.or_else(|c| if lifted { not_quiet(c) } else { Err(c) }) {
        // NR4: which limit, in aibd's own log (codes only, no text)
        tracing::info!(why = code, "thread_refused");
        return refuse(StatusCode::TOO_MANY_REQUESTS, code, pace_words(code));
    }
    let Some(metas) = seat_metas(&st).await else {
        return internal("seats not read");
    };
    let (to, cc, not_woken) = match called_now(&s, &metas, to, cc).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let Ok(post_id) = crate::sessions::new_id("q_") else {
        return internal("no message id");
    };
    let now = crate::sessions::now_rfc3339();
    let kind = if s.is_person() { "human" } else { "seat" };
    let row =
        |id: String, to_key: String, item: Map<String, Value>, idem: Option<String>| MessageRow {
            message_id: id,
            thread_id: t.thread_id.clone(),
            from_key: s.key.clone(),
            to_key,
            created: now.clone(),
            created_unix: at,
            updated: now.clone(),
            rev: 1,
            item,
            body: Some(text.to_owned()),
            body_sha256: sha.clone(),
            len: i64::try_from(text.len()).unwrap_or(i64::MAX),
            idem_owner: idem.as_ref().map(|_| s.key.clone()),
            idem_key: idem,
            journaled: false,
        };
    let base = |id: &str, status: &str| {
        let mut item = aib_dmq::norm::v2_defaults();
        for (k, v) in [
            ("id", json!(id)),
            ("status", json!(status)),
            ("talk_kind", json!("say")),
            ("sender_seat", json!(s.key)),
            ("sender_kind", json!(kind)),
            ("thread", json!(t.thread_id)),
            ("sent_at", json!(at)),
        ] {
            item.insert(k.into(), v);
        }
        item
    };
    let mut post_item = base(&post_id, "delivered");
    post_item.insert("to".into(), json!(to));
    post_item.insert("cc".into(), json!(cc));
    post_item.insert("node".into(), json!(t.node));
    // 5d33a PREREAD a71bbbdb M1: who may reach a dgrs seat is judged again where a post is
    // read later (catch-up): whether its sender was safe, and a user folder page's words
    // are not the person's
    post_item.insert("sender_safe".into(), json!(s.safe));
    post_item.insert("user_page".into(), json!(s.user_page));
    if let Some(r) = &reply_to {
        post_item.insert("reply_to".into(), json!(r));
    }
    if let Some(origin) = &s.auto_reply_to {
        let auto = if s.auto_failed.is_some() {
            "turn_failed"
        } else {
            "turn_end"
        };
        post_item.insert("auto".into(), json!(auto));
        post_item.insert("reply_to".into(), json!(origin));
        if let Some(why) = &s.auto_failed {
            post_item.insert("failed".into(), json!(why));
        }
        if let (Some(l), Some(_)) = (&s.auto_limit, &s.auto_failed) {
            post_item.insert("usage_limit".into(), l.clone());
        }
    }
    // a seat's pictures, kept once every other check passed (each counted against its rate)
    // afb95 r0 N7: the same post again (its idem_key) came back above, before any picture
    let seat_kept = match images {
        None => None,
        Some(list) => {
            let sizes: Vec<usize> = list.iter().map(Vec::len).collect();
            if !crate::media::seat_rate_take(&s.key, &sizes, std::time::Instant::now()) {
                return crate::media::seat_images_refused("image_rate");
            }
            match crate::media::keep_seat_images(&st, list).await {
                Ok(ids) => Some(ids),
                Err(code) => return crate::media::seat_images_refused(code),
            }
        }
    };
    let media = seat_kept.clone().or(media);
    if let Some(ids) = &media {
        post_item.insert("media".into(), json!(ids));
        // b58db 12-16: each picture's kind, length and size, so the page lays it out before
        // it reads it (`media` stays the ids, as an older page reads them)
        post_item.insert(
            "media_meta".into(),
            json!(crate::media::meta_for(&st, ids).await),
        );
    }
    if let Some(m) = mood {
        post_item.insert("mood".into(), m);
    }
    if let Some(w) = words {
        post_item.insert("words_sha".into(), json!(w));
    }
    let post = row(post_id.clone(), t.thread_id.clone(), post_item, idem);
    let mut deliveries = Vec::new();
    for seat in &to {
        let Ok(id) = crate::sessions::new_id("q_") else {
            if let Some(ids) = seat_kept.clone() {
                crate::media::forget_seat_images(&st, ids).await;
            }
            return internal("no message id");
        };
        let mode = metas
            .iter()
            .find(|m| format!("seat:{}", m.seat_id) == *seat)
            .and_then(|m| m.mode.clone());
        // 暫時提權: judged by what the seat was before its raise; it waits until it is back
        let mode = if s.is_person() {
            mode
        } else {
            crate::perm_raise_do::letters_mode(seat.trim_start_matches("seat:"), mode)
        };
        let mut item = base(&id, "queued");
        item.insert("post_id".into(), json!(post_id));
        item.insert("mode".into(), json!(mode));
        item.insert("delivery".into(), json!("pending"));
        // the called seat's header names a user folder page as 用戶頁 (5d33a 761b8e22 L1)
        item.insert("user_page".into(), json!(s.user_page));
        // fc7f9 11-29 12:04 / 3e53b REVIEW-thread-send-carried M: a page held to safe seats (a
        // user folder page, a pairing carried over an update) reaches safe seats only here
        // too, by the same rule and codes as a seat's own box; a dgrs seat keeps its older code
        let limited = if s.is_person() {
            crate::seat_input::limited_page_refused(
                s.user_page,
                s.safe && !s.user_page,
                mode.as_deref(),
            )
        } else {
            None
        };
        let dgrs = unreachable(s.safe, mode.as_deref())
            .or_else(|| host_person_only(s.is_person(), mode.as_deref()));
        if let Some((code, act)) = limited {
            item.insert("failed".into(), json!(true));
            item.insert("delivery".into(), json!("refused"));
            item.insert("failed_code".into(), json!(dgrs.unwrap_or(code)));
            if let Some(act) = act {
                item.insert("reconfirm_act".into(), json!(act));
            }
        } else if let Some(code) = dgrs {
            item.insert("failed".into(), json!(true));
            item.insert("delivery".into(), json!("refused"));
            item.insert("failed_code".into(), json!(code));
        }
        deliveries.push(row(id, seat.clone(), item, None));
    }
    // the pictures go to each seat that will be typed the post; one that cannot take them
    // sends nothing at all
    if let Some(ids) = &media {
        for d in deliveries
            .iter_mut()
            .filter(|d| d.item.get("delivery").and_then(Value::as_str) == Some("pending"))
        {
            let seat = d.to_key.trim_start_matches("seat:").to_owned();
            match crate::media::attach_to(&st, &seat, ids).await {
                Ok(paths) => {
                    let words = crate::media::with_pictures(text, &paths);
                    d.body_sha256 = digest(&words);
                    d.len = i64::try_from(words.len()).unwrap_or(i64::MAX);
                    d.body = Some(words);
                }
                Err(code) => {
                    // afb95 r0 M3: no post, so none of the seat's pictures stays
                    if let Some(ids) = seat_kept.clone() {
                        crate::media::forget_seat_images(&st, ids).await;
                    }
                    return crate::media::attach_refused(code);
                }
            }
        }
    }
    if let Some(files) = &bot_files {
        if let Err(r) = crate::duet_attach::hand_files(&st, &mut deliveries, files, text).await {
            return *r;
        }
    }
    let (db, p2, d2) = (st.messages.clone(), post.clone(), deliveries.clone());
    let inserted = blocking(move || db.post_insert(p2, d2)).await;
    // a post not written, or one written before (its idem_key again): the seat's pictures kept
    // for this one are on no post and go (afb95 r0 M3)
    if !matches!(inserted, Some(Inserted::New)) {
        if let Some(ids) = seat_kept {
            crate::media::forget_seat_images(&st, ids).await;
        }
    }
    let (post, fresh) = match inserted {
        Some(Inserted::New) => (post, true),
        Some(Inserted::Existing(r)) => (*r, false),
        None => return internal("post not written"),
    };
    if fresh {
        // §6.14 a line to a bot seat goes out now, not at the mailbox's next minute
        crate::bot::queue::kick_for(&deliveries, &metas);
        if looked_at {
            crate::seat_send::thread_same_words(&t.thread_id, false);
        }
        let mut rows = vec![post.clone()];
        rows.extend(deliveries.iter().cloned());
        let _ = crate::messages::journal(
            st.store.clone(),
            st.messages.clone(),
            "thread.posted",
            json!({ "thread_id": t.thread_id, "node": t.node, "post_id": post.message_id,
                    "to": to, "cc": cc }),
            rows,
        )
        .await;
        // r46 ④: a call is an alarm until the called seat posts here; this post answers the
        // sender's own calls in this thread (codes only)
        let (db, tid, pid, from, called) = (
            st.messages.clone(),
            t.thread_id.clone(),
            post.message_id.clone(),
            s.key.clone(),
            to.clone(),
        );
        let _ = tokio::task::spawn_blocking(move || {
            crate::alarm::thread_posted(&db, &tid, &pid, &from, &called, crate::alarm::now_secs());
        })
        .await;
        // the called seats that run get it now; the rest at their start (seat side)
        for seat in &to {
            let id = seat.trim_start_matches("seat:").to_owned();
            tokio::spawn(crate::seat_send::redeliver(st.clone(), id));
        }
        // 0eed7 VERIFY-turnfail L1: a called seat that is not running says so in the thread;
        // only for a new post (a resend of the same idem_key is not fresh: no second note)
        let live = st.sessions.seats_up();
        let asleep: Vec<String> = deliveries
            .iter()
            .filter(|d| d.item.get("delivery") == Some(&json!("pending")))
            .map(|d| d.to_key.trim_start_matches("seat:").to_owned())
            .filter(|id| !live.contains(id))
            // a bot seat runs no process here: its mail carrier takes the line, so no notice
            .filter(|id| {
                !metas
                    .iter()
                    .any(|m| &m.seat_id == id && crate::bot::is_bot(&m.provider))
            })
            .collect();
        if !asleep.is_empty() {
            not_running(&st, &t.thread_id, &post.message_id, &asleep).await;
        }
    }
    answer_post(&st, &s, post, StatusCode::CREATED, &not_woken).await
}

/// The seats a seat's post calls now, at 「全不設限」: one whose account is almost full is told,
/// not woken ([`crate::talk_brim`]), and named in the answer; with every called seat such, the
/// 429 and no post. Not called again later: the sender calls it again itself. The person's post
/// and a turn's answer call as ever.
async fn called_now(
    s: &Sender,
    metas: &[aib_store::SeatMeta],
    to: Vec<String>,
    mut cc: Vec<String>,
) -> Result<(Vec<String>, Vec<String>, Vec<Value>), Box<Response>> {
    if s.is_person() || s.auto_reply_to.is_some() {
        return Ok((to, cc, Vec::new()));
    }
    let (mut woken, mut not_woken, mut first) = (Vec::new(), Vec::new(), None);
    for key in to {
        let id = key.trim_start_matches("seat:");
        let held = match metas.iter().find(|m| m.seat_id == id) {
            Some(m) => crate::seat_send::held_by_account(id, &m.provider).await,
            None => None,
        };
        let Some(h) = held else {
            woken.push(key);
            continue;
        };
        not_woken.push(json!({"seat": id, "why": h.why.word(), "until": h.until}));
        // the one that is free first says when to try again
        let sooner =
            |f: &crate::talk_brim::Held| h.until.unwrap_or(u64::MAX) < f.until.unwrap_or(u64::MAX);
        if first.as_ref().is_none_or(sooner) {
            first = Some(h);
        }
        cc.push(key);
    }
    match first {
        Some(h) if woken.is_empty() => {
            tracing::info!(why = crate::talk_brim::CODE, "thread_refused");
            Err(Box::new(crate::seat_send::brim_refused(&h)))
        }
        _ => Ok((woken, cc, not_woken)),
    }
}

/// Whether a post's words are looked at ([`crate::talk_same`]): a seat's own at 「全不設限」, not
/// the person's, nor the answer of its turn that aibd brings back.
fn words_count(s: &Sender, open: bool) -> bool {
    open && !s.is_person() && s.auto_reply_to.is_none()
}

/// Whether the quiet limit does not stop a seat's post: at 「全不設限」, and after a person
/// closed it (`from`) while fewer than [`QUIET_LIMIT`] posts came since.
fn quiet_lifted(recent: &[(i64, String)], open: bool, from: Option<i64>) -> bool {
    open || from.is_some_and(|f| recent.iter().any(|(t, _)| *t < f))
}

/// The quiet limit's refusal lifted; any other stands.
fn not_quiet(code: &'static str) -> Result<(), &'static str> {
    if code == "thread_needs_a_person" {
        Ok(())
    } else {
        Err(code)
    }
}

/// The words of the notice that called seats are not running.
pub fn not_running_text(seats: &[String]) -> String {
    let codes: Vec<String> = seats.iter().map(|s| crate::seats::seat_code(s)).collect();
    format!("{} 沒在跑,開了才會收到", codes.join("、"))
}

/// A post from aibd itself (`system:aibd`, `auto: "not_running"`, calls nobody) under the post
/// `reply_to`: the seats it called are not running, they get it when they start.
async fn not_running(st: &AppState, thread_id: &str, reply_to: &str, seats: &[String]) {
    let text = not_running_text(seats);
    let _ = system_post(
        st,
        thread_id,
        reply_to,
        &text,
        "not_running",
        &[("not_running", json!(seats))],
    )
    .await;
}

/// A post from aibd itself (`system:aibd`, calls nobody) in `thread_id` under `reply_to`,
/// marked `auto` (`not_running`; `decided`: a person answered a seat's ask_person card,
/// [`crate::asks`]). `false` = not written.
pub(crate) async fn system_post(
    st: &AppState,
    thread_id: &str,
    reply_to: &str,
    text: &str,
    auto: &str,
    extra: &[(&str, Value)],
) -> bool {
    let Ok(id) = crate::sessions::new_id("q_") else {
        return false;
    };
    let (now, at) = (crate::sessions::now_rfc3339(), now_unix());
    let mut item = aib_dmq::norm::v2_defaults();
    for (k, v) in [
        ("id", json!(id)),
        ("status", json!("delivered")),
        ("talk_kind", json!("say")),
        ("sender_seat", json!(SYSTEM_KEY)),
        ("sender_kind", json!("system")),
        ("thread", json!(thread_id)),
        ("sent_at", json!(at)),
        ("to", json!([])),
        ("auto", json!(auto)),
        ("reply_to", json!(reply_to)),
    ] {
        item.insert(k.into(), v);
    }
    for (k, v) in extra {
        item.insert((*k).into(), v.clone());
    }
    let sha = digest(text);
    let row = MessageRow {
        message_id: id,
        thread_id: thread_id.to_owned(),
        from_key: SYSTEM_KEY.into(),
        to_key: thread_id.to_owned(),
        created: now.clone(),
        created_unix: at,
        updated: now,
        rev: 1,
        item,
        body: Some(text.to_owned()),
        body_sha256: sha,
        len: i64::try_from(text.len()).unwrap_or(i64::MAX),
        idem_owner: None,
        idem_key: None,
        journaled: false,
    };
    let db = st.messages.clone();
    blocking(move || db.post_insert(row, Vec::new()))
        .await
        .is_some()
}

/// The sender of aibd's own notices in a thread.
pub const SYSTEM_KEY: &str = "system:aibd";

/// A post from aibd itself in `thread_id` that calls one bot seat (batch 7: the stuck reminder
/// and the scheduled wake, shared bot core plan §13, §8): the post (marked `auto`, answering
/// `reply_to` when given) and one line to `seat:<seat>`, queued as any line to a bot, so it goes
/// out by the bot's own way within the shared per-minute limit; the bot's answer comes back
/// under `reply_to` (else this post). The line carries `auto` too, so it starts no stuck spell
/// of its own. `false` = not written.
pub(crate) async fn system_post_to_seat(
    st: &AppState,
    thread_id: &str,
    reply_to: Option<&str>,
    text: &str,
    auto: &str,
    seat: &str,
) -> bool {
    system_line_to_seat(st, thread_id, reply_to, text, auto, seat)
        .await
        .is_some()
}

/// [`system_post_to_seat`], answering the id of the seat's line (`None`: not written), so whoever
/// wrote it can see when it is answered.
pub(crate) async fn system_line_to_seat(
    st: &AppState,
    thread_id: &str,
    reply_to: Option<&str>,
    text: &str,
    auto: &str,
    seat: &str,
) -> Option<String> {
    let post_id = crate::sessions::new_id("q_").ok()?;
    let line_id = crate::sessions::new_id("q_").ok()?;
    let mode = st.store.seat_meta(seat).ok().flatten().and_then(|m| m.mode);
    let call = SeatCall {
        thread_id,
        reply_to,
        text,
        auto,
        seat,
        mode,
    };
    let (post, line) = call.rows(
        post_id,
        line_id.clone(),
        &crate::sessions::now_rfc3339(),
        now_unix(),
    );
    let db = st.messages.clone();
    let wrote = blocking(move || db.post_insert(post, vec![line])).await;
    if matches!(wrote, Some(Inserted::New)) {
        crate::bot::queue::kick();
        Some(line_id)
    } else {
        None
    }
}

/// What [`system_post_to_seat`] writes.
pub(crate) struct SeatCall<'a> {
    pub thread_id: &'a str,
    pub reply_to: Option<&'a str>,
    pub text: &'a str,
    pub auto: &'a str,
    pub seat: &'a str,
    pub mode: Option<String>,
}

impl SeatCall<'_> {
    /// The post and the seat's line, by their ids, written at `now` (`at` its unix second).
    pub(crate) fn rows(
        &self,
        post_id: String,
        line_id: String,
        now: &str,
        at: i64,
    ) -> (MessageRow, MessageRow) {
        let to = format!("seat:{}", self.seat);
        let item_of = |id: &str, status: &str| {
            let mut item = aib_dmq::norm::v2_defaults();
            for (k, v) in [
                ("id", json!(id)),
                ("status", json!(status)),
                ("talk_kind", json!("say")),
                ("sender_seat", json!(SYSTEM_KEY)),
                ("sender_kind", json!("system")),
                ("thread", json!(self.thread_id)),
                ("sent_at", json!(at)),
                ("auto", json!(self.auto)),
            ] {
                item.insert(k.into(), v);
            }
            item
        };
        let mut post_item = item_of(&post_id, "delivered");
        post_item.insert("to".into(), json!([to]));
        if let Some(r) = self.reply_to {
            post_item.insert("reply_to".to_owned(), json!(r));
        }
        let mut line_item = item_of(&line_id, "queued");
        // the bot's answer goes under the post it did not answer, else under this one
        line_item.insert("post_id".into(), json!(self.reply_to.unwrap_or(&post_id)));
        line_item.insert("mode".into(), json!(self.mode));
        line_item.insert("delivery".into(), json!("pending"));
        let sha = digest(self.text);
        let row = |id: String, to_key: String, item: Map<String, Value>| MessageRow {
            message_id: id,
            thread_id: self.thread_id.to_owned(),
            from_key: SYSTEM_KEY.into(),
            to_key,
            created: now.to_owned(),
            created_unix: at,
            updated: now.to_owned(),
            rev: 1,
            item,
            body: Some(self.text.to_owned()),
            body_sha256: sha.clone(),
            len: i64::try_from(self.text.len()).unwrap_or(i64::MAX),
            idem_owner: None,
            idem_key: None,
            journaled: false,
        };
        (
            row(post_id, self.thread_id.to_owned(), post_item),
            row(line_id, to, line_item),
        )
    }
}

/// The post as its sender reads it; `not_woken` names the called seats it did not wake.
async fn answer_post(
    st: &AppState,
    s: &Sender,
    post: MessageRow,
    status: StatusCode,
    not_woken: &[Value],
) -> Response {
    let (db, tid, pid) = (
        st.messages.clone(),
        post.thread_id.clone(),
        vec![post.message_id.clone()],
    );
    let deliveries = blocking(move || db.deliveries_of(&tid, &pid))
        .await
        .unwrap_or_default();
    let mut out =
        json!({ "post": post_object(&post, None, &deliveries, &[], &s.key, s.with_body) });
    if !not_woken.is_empty() {
        out["not_woken"] = json!(not_woken);
    }
    (status, Json(out)).into_response()
}

/// `thread_read {thread_id, message_id}`: the reader's mark in the thread moves to that post
/// (never back); the page shows each post's readers from these marks. A seat's own delivery
/// rows are moved by the seat side (message_read); this is the timeline's mark only.
pub async fn read_as(st: AppState, s: Sender, body: Value) -> Response {
    let (Some(thread_id), Some(id)) = (
        body.get("thread_id").and_then(Value::as_str),
        body.get("message_id").and_then(Value::as_str),
    ) else {
        return bad("body must be {type, thread_id, message_id}");
    };
    // 5d33a 2a L1: a user folder page reads counts and state; it does not mark the person read
    if s.is_person() && s.safe {
        return refuse(
            StatusCode::FORBIDDEN,
            "read_built_in_page_only",
            "the person marks a thread read on the built-in page",
        );
    }
    // 暫時提權: its marks stay while it is raised, so it is told what it missed once it is back
    if !s.is_person() && crate::perm_raise_do::holds(s.key.trim_start_matches("seat:")).is_some() {
        return refuse(
            StatusCode::CONFLICT,
            "held_until_lowered",
            "this seat is raised for a time; its read marks move once it is back",
        );
    }
    let (t, _) = match load(&st, &s, thread_id).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let (db, tid, me, id) = (
        st.messages.clone(),
        t.thread_id.clone(),
        s.key.clone(),
        id.to_owned(),
    );
    let got = blocking(move || {
        let Some(p) = db
            .get(&id)?
            .filter(|p| p.thread_id == tid && p.to_key == tid)
        else {
            return Ok(None);
        };
        let at = db.position(&p.message_id)?;
        let now = db.read_mark(&tid, &me)?;
        let now_at = match &now {
            Some(m) => db.position(m)?,
            None => None,
        };
        let ahead = matches!((now_at, at), (Some(n), Some(a)) if n >= a);
        // r40 已讀時間 §5: a move forward is kept with its time; never back, never in place
        match (ahead, at) {
            (true, _) => {}
            (false, Some(a)) => {
                let when = crate::sessions::now_rfc3339();
                db.move_read_mark(&tid, &me, &p.message_id, a, &when, now_unix())?;
            }
            (false, None) => db.set_read_mark(&tid, &me, &p.message_id)?,
        }
        Ok(Some(if ahead { now } else { Some(p.message_id) }))
    })
    .await;
    match got {
        Some(Some(upto)) => {
            Json(json!({ "thread_id": t.thread_id, "read_upto": upto })).into_response()
        }
        Some(None) => refuse(
            StatusCode::NOT_FOUND,
            "message_not_found",
            "no such post in this thread",
        ),
        None => internal("read mark not written"),
    }
}

/// A post's reactions as the page reads them: `rx: [{emoji, by, at}]`, oldest first; none, no
/// field.
fn with_reactions(o: &mut Value, message_id: &str, rx: &[aib_store::Reaction]) {
    let mine: Vec<Value> = rx
        .iter()
        .filter(|r| r.message_id == message_id)
        .map(|r| json!({"emoji": r.emoji, "by": r.by, "at": r.at}))
        .collect();
    if let (false, Some(m)) = (mine.is_empty(), o.as_object_mut()) {
        m.insert("rx".into(), json!(mine));
    }
}

/// r40 已讀時間 (DESIGN-r40-chat-backend §5): `read_at: {reader: time | null}` beside `read_by`
/// (unchanged): when each reader first read up to this post, the earliest kept move at or past
/// it (`moves` oldest first); a mark from before the moves were kept is `null`, never now.
fn with_read_at(
    o: &mut Value,
    pos: Option<i64>,
    marks: &[(String, String, i64)],
    moves: &[(String, i64, String)],
    person_times: bool,
) {
    let Some(p) = pos else {
        return;
    };
    let mut at = Map::new();
    for r in readers_of(pos, marks) {
        // the person's times only to whom may see them (9ad07 / afb95 §5 M1): read_by still
        // says the person read it
        if r.starts_with("human:") && !person_times {
            continue;
        }
        let first = moves
            .iter()
            .find(|(who, moved_to, _)| *who == r && *moved_to >= p)
            .map(|(_, _, when)| json!(when));
        at.insert(r, first.unwrap_or(Value::Null));
    }
    if let (false, Some(m)) = (at.is_empty(), o.as_object_mut()) {
        m.insert("read_at".into(), Value::Object(at));
    }
}

/// Whether reader `s` sees the person's read times: the built-in page alone (9ad07 12-15, until
/// Andy says otherwise; afb95 §5 M1: no flag or environment widens it, a change is a reviewed
/// change of this line or a rule of the person's).
pub fn sees_person_times(s: &Sender) -> bool {
    s.is_person() && !s.safe
}

/// Whether one more reaction fits: `seen` are the times (unix seconds) of this sender's in this
/// thread; the ones older than a minute are dropped, and `now` is kept when it fits.
pub fn react_pace(seen: &mut std::collections::VecDeque<i64>, now: i64) -> bool {
    while seen.front().is_some_and(|t| *t <= now - 60) {
        seen.pop_front();
    }
    if seen.len() >= REACT_PER_MINUTE {
        return false;
    }
    seen.push_back(now);
    true
}

type ReactSeen = std::collections::HashMap<(String, String), std::collections::VecDeque<i64>>;
static REACT_SEEN: std::sync::LazyLock<std::sync::Mutex<ReactSeen>> =
    std::sync::LazyLock::new(Default::default);

/// [`react_pace`] for `(who, thread)`; the map is swept of quiet senders when it grows.
fn react_fits(who: &str, thread_id: &str, now: i64) -> bool {
    let Ok(mut m) = REACT_SEEN.lock() else {
        return false;
    };
    if m.len() > 4096 {
        m.retain(|_, v| v.back().is_some_and(|t| *t > now - 60));
    }
    react_pace(
        m.entry((who.to_owned(), thread_id.to_owned())).or_default(),
        now,
    )
}

/// `thread_react {thread_id, message_id, emoji, on}` (DESIGN-r40-chat-backend §2, afb95 REVIEW
/// §2): the person on the built-in page or a member seat puts one of [`REACT_EMOJI`] on a post of
/// the thread (`on: false` takes it back). Idempotent: one row per post, sender and emoji. It
/// calls no one and is no post: no delivery, and the pace of posts (QUIET_LIMIT) does not see it
/// (afb95 N1: a person's emoji is not a person speaking). Only a put is an event (N2).
pub async fn react_as(st: AppState, s: Sender, body: Value) -> Response {
    if s.host && !s.is_person() {
        return refuse(
            StatusCode::FORBIDDEN,
            crate::host_exec::HOST_TOOLS_ONLY,
            "a host seat's words stay in its own window",
        );
    }
    // the same reason as read_as: a user folder page's acts are not the person's
    if s.is_person() && s.safe {
        return refuse(
            StatusCode::FORBIDDEN,
            "react_built_in_page_only",
            "the person reacts on the built-in page",
        );
    }
    let (Some(thread_id), Some(id), Some(emoji)) = (
        body.get("thread_id").and_then(Value::as_str),
        body.get("message_id").and_then(Value::as_str),
        body.get("emoji").and_then(Value::as_str),
    ) else {
        return bad("body must be {type, thread_id, message_id, emoji, on?}");
    };
    let on = match body.get("on") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return bad("on is true or false"),
    };
    if !REACT_EMOJI.contains(&emoji) && emoji != AGREE {
        return refuse(
            StatusCode::BAD_REQUEST,
            "emoji_not_allowed",
            "the emoji is one of the eight of the page's menu, or agree",
        );
    }
    if !post_id_ok(id) {
        return refuse(
            StatusCode::BAD_REQUEST,
            "not_a_post",
            "message_id is a post of this thread (q_ and 16 hex)",
        );
    }
    let (t, _) = match load(&st, &s, thread_id).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    // the very order of reply_to (afb95 §2 M1): not there or another thread's is one 404
    let (db, id2) = (st.messages.clone(), id.to_owned());
    let Some(row) = blocking(move || db.get(&id2)).await else {
        return internal("post not read");
    };
    if let Err((status, code)) = reply_target(row.as_ref(), &t.thread_id) {
        let code = if code == REPLY_NOT_FOUND {
            "message_not_found"
        } else {
            "not_a_post"
        };
        return refuse(status, code, "message_id is a post of this thread");
    }
    // 認同 is someone else agreeing: never put on one's own post (taking it back is let be)
    if emoji == AGREE && on && row.as_ref().is_some_and(|r| r.from_key == s.key) {
        return refuse(
            StatusCode::BAD_REQUEST,
            "agree_own_post",
            "認同 is put on someone else's post",
        );
    }
    let rx_by = s.key.clone();
    if !react_fits(&rx_by, &t.thread_id, now_unix()) {
        return refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "too_many_reactions",
            "at most 30 reactions a minute in one thread",
        );
    }
    let (db, tid, mid, em, at) = (
        st.messages.clone(),
        t.thread_id.clone(),
        id.to_owned(),
        emoji.to_owned(),
        crate::sessions::now_rfc3339(),
    );
    let by = rx_by.clone();
    let Some(changed) =
        blocking(move || db.react_set(&tid, &mid, &by, &em, on, &at, now_unix())).await
    else {
        return internal("reaction not written");
    };
    if changed && on {
        crate::seats::side_event(
            &st,
            "thread_reaction",
            "thread.reacted",
            json!({"thread_id": t.thread_id, "message_id": id, "by": rx_by, "emoji": emoji}),
        )
        .await;
    }
    Json(
        json!({"thread_id": t.thread_id, "message_id": id, "emoji": emoji, "on": on,
                "changed": changed}),
    )
    .into_response()
}

/// `after=` names a post that is not one (its form, or a delivery row of this thread).
pub const AFTER_NOT_A_POST: &str = "after_not_a_post";
/// `after=` names no post of this thread (another thread's looks the same).
pub const AFTER_NOT_FOUND: &str = "after_not_found";

/// Why a thread read's page cannot be asked for: status, code, message.
type PageRefused = (StatusCode, &'static str, &'static str);

/// Which posts a read asks for: the newest page, the page before `cursor`, or (`after=`,
/// DESIGN-page-perf-backend, 9ad07 12-15) only those written after a post of this thread.
fn page_asked(
    cursor: Option<String>,
    after: Option<String>,
) -> Result<(Option<String>, Option<String>), PageRefused> {
    match (cursor, after) {
        (Some(_), Some(_)) => Err((
            StatusCode::BAD_REQUEST,
            "cursor_and_after",
            "read older posts with cursor or newer ones with after, not both",
        )),
        (_, Some(a)) if !post_id_ok(&a) => Err((
            StatusCode::BAD_REQUEST,
            AFTER_NOT_A_POST,
            "after is a post id of this thread",
        )),
        (c, a) => Ok((c, a)),
    }
}

/// One thread with its posts, oldest first, at most [`aib_store::PAGE_MAX`]: the newest, those
/// before `cursor` (`next` when older ones remain), or those after the post `after` (`after`
/// is said back, `more_after` when newer ones remain; none new is `posts: []`). With `after`,
/// what changed on older posts (reactions, readers) is not in it: the whole read has that.
pub async fn view_as(
    st: AppState,
    s: Sender,
    thread_id: &str,
    cursor: Option<String>,
    after: Option<String>,
) -> Response {
    let (cursor, after) = match page_asked(cursor, after) {
        Ok(x) => x,
        Err((status, code, why)) => return refuse(status, code, why),
    };
    let (t, members) = match load(&st, &s, thread_id).await {
        Ok(x) => x,
        Err(r) => return *r,
    };
    let dgrs_reader = !s.is_person() && !s.safe;
    let switch_on = crate::seat_input::dgrs_input_on();
    let person_times = sees_person_times(&s);
    let (db, tid, me) = (st.messages.clone(), t.thread_id.clone(), s.key.clone());
    let (store, data) = (st.store.clone(), crate::registry::data_of(&st));
    let newer = after.clone();
    let got = blocking(move || {
        let page = match &newer {
            None => Ok(db.posts_page(&tid, cursor.as_deref(), aib_store::PAGE_MAX)?),
            // the same mapping as reply_to: another thread's post or none is not found, a
            // delivery row of this thread is not a post
            Some(a) => match reply_target(db.get(a)?.as_ref(), &tid) {
                Err((status, _)) => Err(status),
                Ok(()) => match db.position(a)? {
                    Some(edge) => Ok(db.posts_after(&tid, edge, aib_store::PAGE_MAX)?),
                    None => Err(StatusCode::NOT_FOUND),
                },
            },
        };
        let (posts, more) = match page {
            Ok(x) => x,
            Err(status) => return Ok(Err(status)),
        };
        let ids: Vec<String> = posts.iter().map(|p| p.message_id.clone()).collect();
        let deliveries = db.deliveries_of(&tid, &ids)?;
        // how a bot seat's letters stand (bot::queue)
        let bots = crate::bot::queue::seats_of(
            deliveries.iter().map(|d| d.to_key.as_str()),
            &|id| store.seat_meta(id).ok().flatten().map(|m| m.provider),
            &data,
        );
        let mark = db.read_mark(&tid, &me)?;
        let marks = db.read_marks_of(&tid)?;
        let rx = db.reactions_of(&tid)?;
        let moves = db.read_moves_of(&tid)?;
        let pos = posts
            .iter()
            .map(|p| db.position(&p.message_id))
            .collect::<aib_store::Result<Vec<_>>>()?;
        Ok(Ok((
            posts, more, deliveries, bots, mark, marks, pos, rx, moves,
        )))
    })
    .await;
    let (posts, more, deliveries, bots, mark, marks, pos, rx, moves) = match got {
        Some(Ok(x)) => x,
        Some(Err(StatusCode::BAD_REQUEST)) => {
            return refuse(
                StatusCode::BAD_REQUEST,
                AFTER_NOT_A_POST,
                "after is a post of this thread, not a delivery row",
            )
        }
        Some(Err(_)) => {
            return refuse(
                StatusCode::NOT_FOUND,
                AFTER_NOT_FOUND,
                "no such post in this thread",
            )
        }
        None => return internal("thread not read"),
    };
    let mut out = thread_object(&t, &members);
    if s.host {
        for_host_reader(&mut out, &t, crate::person::key_for(false).as_deref());
    }
    let (db, id) = (st.messages.clone(), t.thread_id.clone());
    let kind = blocking(move || Ok(db.categories_of(std::slice::from_ref(&id))?.remove(&id)))
        .await
        .flatten();
    with_kind(&mut out, kind.as_ref());
    if let Some(o) = out.as_object_mut() {
        o.insert(
            "posts".into(),
            json!(posts
                .iter()
                .zip(&pos)
                .map(|(p, at)| {
                    // a dgrs seat reading: a safe sender's text is {len, sha256} only
                    let body = s.with_body && (!dgrs_reader || dgrs_reads(p, switch_on));
                    let held_from_dgrs = s.with_body && !body;
                    let body = body && (!s.host || p.from_key == s.key || host_reads(p));
                    let raised = body && kept_from_raised(&s, p);
                    let body = body && !raised;
                    let mut o = post_object(p, *at, &deliveries, &marks, &s.key, body);
                    if let (true, Some(m)) = (raised, o.as_object_mut()) {
                        m.insert(WITHHELD.into(), json!(WITHHELD_RAISED));
                    }
                    if held_from_dgrs {
                        if let Some(m) = o.as_object_mut() {
                            m.insert(WITHHELD.into(), json!(withheld_why(p)));
                        }
                    }
                    with_bot_calls(&mut o, &deliveries, &bots, now_unix());
                    with_reactions(&mut o, &p.message_id, &rx);
                    with_read_at(&mut o, *at, &marks, &moves, person_times);
                    o
                })
                .collect::<Vec<_>>()),
        );
        if let Some(m) = mark {
            o.insert("read_upto".into(), json!(m));
        }
        match (&after, more) {
            (Some(a), more) => {
                o.insert("after".into(), json!(a));
                if more {
                    o.insert("more_after".into(), json!(true));
                }
            }
            (None, true) => {
                if let Some(first) = posts.first() {
                    o.insert("next".into(), json!(first.message_id));
                }
            }
            (None, false) => {}
        }
    }
    Json(out).into_response()
}

/// Each call of a bot seat also says how its letter stands, as `bot`
/// ([`crate::bot::queue::shown`]): the row's `status` is a program seat's and has no word for
/// late, not sent, or an answer that waits.
fn with_bot_calls(
    o: &mut Value,
    deliveries: &[MessageRow],
    bots: &std::collections::BTreeMap<String, crate::bot::queue::Seat>,
    now: i64,
) {
    for c in o["calls"].as_array_mut().into_iter().flatten() {
        let row = deliveries.iter().find(|d| c["message_id"] == d.message_id);
        if let Some((r, s)) = row.and_then(|r| Some((r, bots.get(&r.to_key)?))) {
            c["bot"] = crate::bot::queue::shown(r, s, now);
        }
    }
}

/// Which kind a list asks for: one of [`aib_store::CATEGORIES`], `none` (threads with no
/// kind), or every thread (left out). Anything else is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Every,
    None,
    Of(String),
}

pub fn kind_asked(q: Option<&str>) -> Option<Kind> {
    match q {
        None | Some("") => Some(Kind::Every),
        Some("none") => Some(Kind::None),
        Some(k) if aib_store::CATEGORIES.contains(&k) => Some(Kind::Of(k.to_owned())),
        Some(_) => None,
    }
}

/// `counts` of a list (§17-2: the page shows them on its tabs, it does not count): `all`, each
/// kind, and `none`; every kind is there, 0 when none.
pub fn counts_object(kinds: &[(String, u64)]) -> Value {
    let mut o = Map::new();
    let all: u64 = kinds.iter().map(|(_, n)| n).sum();
    o.insert("all".into(), json!(all));
    for k in aib_store::CATEGORIES {
        let n = kinds.iter().find(|(x, _)| x == k).map_or(0, |(_, n)| *n);
        o.insert(k.into(), json!(n));
    }
    let none = kinds
        .iter()
        .find(|(x, _)| x.is_empty())
        .map_or(0, |(_, n)| *n);
    o.insert("none".into(), json!(none));
    Value::Object(o)
}

/// Threads newest first: of one item with `node`; a seat sees only those it is a member of.
/// `category` keeps one kind (`none` = no kind); `counts` are of what this reader may read.
pub async fn list_as(
    st: AppState,
    s: Sender,
    node: Option<String>,
    limit: Option<u32>,
    category: Option<String>,
    seat: Option<String>,
) -> Response {
    let Some(kind) = kind_asked(category.as_deref()) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "category_unknown",
            "category is council, summary, handoff, drive, shadow or none",
        );
    };
    if let Some(code) = &seat {
        if !seat_code_ok(code) {
            return refuse(
                StatusCode::BAD_REQUEST,
                "seat_unknown",
                "seat is a seat code: five lower hex digits",
            );
        }
    }
    // a seat token reads only its own threads: no seat= there
    let seat = seat.filter(|_| s.is_person());
    let member = (!s.is_person()).then(|| s.key.clone());
    let host = s.host;
    let built_in = crate::person::key_for(false);
    let db = st.messages.clone();
    let lim = limit.unwrap_or(aib_store::PAGE_MAX);
    let got = blocking(move || {
        let (ts, counts) = match (&member, &seat) {
            // a page asking for one seat (N-web-dmbridge, 043dd 01:39): the threads it is in and
            // its mail-import threads, kept and counted here
            (None, Some(code)) => {
                let all = db.threads_of_seat(code, aib_store::PAGE_MAX)?;
                let all: Vec<ThreadRow> = all
                    .into_iter()
                    .filter(|t| node.is_none() || t.node == node)
                    .collect();
                let ids: Vec<String> = all.iter().map(|t| t.thread_id.clone()).collect();
                let kinds = db.categories_of(&ids)?;
                let mut counts: Vec<(String, u64)> = Vec::new();
                for t in &all {
                    let k = kinds.get(&t.thread_id).cloned().unwrap_or_default();
                    match counts.iter_mut().find(|(x, _)| *x == k) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((k, 1)),
                    }
                }
                let kept = all
                    .into_iter()
                    .filter(|t| match &kind {
                        Kind::Every => true,
                        Kind::None => !kinds.contains_key(&t.thread_id),
                        Kind::Of(k) => kinds.get(&t.thread_id) == Some(k),
                    })
                    .take(usize::try_from(lim.clamp(1, aib_store::PAGE_MAX)).unwrap_or(1))
                    .collect();
                (kept, counts)
            }
            // a page reads every thread: the store picks and counts
            (None, None) => {
                let ts = match &kind {
                    Kind::Every => db.threads_list(node.as_deref(), None, lim)?,
                    Kind::None => db.threads_of_kind(node.as_deref(), None, lim)?,
                    Kind::Of(k) => db.threads_of_kind(node.as_deref(), Some(k), lim)?,
                };
                (ts, db.kind_counts(node.as_deref())?)
            }
            // a seat: only its own threads, then kept and counted here
            (Some(me), _) => {
                let mine = threads_of(&db, Some(me), node.as_deref(), aib_store::PAGE_MAX)?;
                let ids: Vec<String> = mine.iter().map(|t| t.thread_id.clone()).collect();
                let kinds = db.categories_of(&ids)?;
                let mut counts: Vec<(String, u64)> = Vec::new();
                for t in &mine {
                    let k = kinds.get(&t.thread_id).cloned().unwrap_or_default();
                    match counts.iter_mut().find(|(x, _)| *x == k) {
                        Some((_, n)) => *n += 1,
                        None => counts.push((k, 1)),
                    }
                }
                let kept = mine
                    .into_iter()
                    .filter(|t| match &kind {
                        Kind::Every => true,
                        Kind::None => !kinds.contains_key(&t.thread_id),
                        Kind::Of(k) => kinds.get(&t.thread_id) == Some(k),
                    })
                    .take(usize::try_from(lim.clamp(1, aib_store::PAGE_MAX)).unwrap_or(1))
                    .collect();
                (kept, counts)
            }
        };
        let ids: Vec<String> = ts.iter().map(|t: &ThreadRow| t.thread_id.clone()).collect();
        let kinds = db.categories_of(&ids)?;
        let mut out = Vec::new();
        for t in ts {
            let m = members_now(&t, db.thread_members(&t.thread_id)?);
            let mut o = thread_object(&t, &m);
            if host {
                for_host_reader(&mut o, &t, built_in.as_deref());
            }
            with_kind(&mut o, kinds.get(&t.thread_id));
            out.push(o);
        }
        Ok((out, counts))
    })
    .await;
    match got {
        Some((v, counts)) => {
            Json(json!({ "threads": v, "counts": counts_object(&counts) })).into_response()
        }
        None => internal("threads not read"),
    }
}

/// A thread object's `category` (`null` = an ordinary thread).
fn with_kind(o: &mut Value, kind: Option<&String>) {
    if let Some(m) = o.as_object_mut() {
        m.insert("category".into(), json!(kind));
    }
}

/// [`Sender::host`] for a seat: a host seat or a 管理網站 seat reads the owner's words only
/// (afb95 NOTE-site-seat-input-checklist 12-11 item 7).
fn reads_owners_rows_only(meta: Option<&aib_store::SeatMeta>) -> bool {
    crate::seat_send::person_only(meta.and_then(|m| m.mode.as_deref()))
}

/// A seat token's thread act (`thread_open`, `thread_send`, `thread_view`, `thread_read`,
/// `thread_list`: only the threads it is a member of, [`list_as`]).
pub async fn seat_act(st: AppState, seat_id: &str, body: Value) -> Response {
    let store = st.store.clone();
    let id = seat_id.to_owned();
    let meta = blocking(move || store.seat_meta(&id)).await.flatten();
    let s = Sender {
        key: format!("seat:{seat_id}"),
        safe: meta.as_ref().and_then(|m| m.mode.as_deref()) != Some("dgrs"),
        host: reads_owners_rows_only(meta.as_ref()),
        cabin: meta.and_then(|m| m.cabin),
        with_body: true,
        user_page: false,
        auto_reply_to: None,
        auto_failed: None,
        auto_limit: None,
    };
    match body.get("type").and_then(Value::as_str) {
        Some(OPEN) => open_as(st, s, body).await,
        Some(SEND) => send_as(st, s, body).await,
        Some(READ) => read_as(st, s, body).await,
        Some(REACT) => react_as(st, s, body).await,
        Some(LIST) => {
            let node = body.get("node").and_then(Value::as_str).map(str::to_owned);
            let limit = body
                .get("limit")
                .and_then(Value::as_u64)
                .map(|n| n.min(u64::from(aib_store::PAGE_MAX)) as u32);
            let category = body
                .get("category")
                .and_then(Value::as_str)
                .map(str::to_owned);
            list_as(st, s, node, limit, category, None).await
        }
        Some(VIEW) => {
            let Some(t) = body
                .get("thread_id")
                .and_then(Value::as_str)
                .map(str::to_owned)
            else {
                return bad("body must be {type, thread_id}");
            };
            let cursor = body
                .get("cursor")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let after = body.get("after").and_then(Value::as_str).map(str::to_owned);
            view_as(st, s, &t, cursor, after).await
        }
        _ => bad("not a thread act"),
    }
}

/// G13: post `body` (a thread_send) as `seat_id`, marked as its turn answer brought back for
/// `reply_to` (aibd only; a seat or page cannot set it).
pub async fn seat_act_auto(
    st: AppState,
    seat_id: &str,
    body: Value,
    reply_to: &str,
    failed: Option<String>,
    limit: Option<Value>,
) -> Response {
    let store = st.store.clone();
    let id = seat_id.to_owned();
    let meta = blocking(move || store.seat_meta(&id)).await.flatten();
    // C18 (3e53b REVIEW b61e4b8d9e F1): a seat whose record cannot be read (or is not there)
    // brings nothing back; it may be a host seat (fail closed, with its own word)
    if meta.is_none() {
        return refuse(
            StatusCode::FORBIDDEN,
            crate::host_exec::SEAT_RECORD_UNREAD,
            "the seat's record could not be read",
        );
    }
    let s = Sender {
        key: format!("seat:{seat_id}"),
        safe: meta.as_ref().and_then(|m| m.mode.as_deref()) != Some("dgrs"),
        host: reads_owners_rows_only(meta.as_ref()),
        cabin: meta.and_then(|m| m.cabin),
        with_body: true,
        user_page: false,
        auto_reply_to: Some(reply_to.to_owned()),
        auto_failed: failed,
        auto_limit: limit,
    };
    send_as(st, s, body).await
}

/// Whether this page reads the two-seat thread `thread_id` (`seat:<a>~seat:<b>`): a
/// built-in page (never a user folder page, nor any page while one serves `/`), and both
/// seats are of one cabin (519d0 11-18 裁定 2).
pub async fn page_reads_seat_pair(
    st: &AppState,
    page: &crate::pairing::PageAccess,
    thread_id: &str,
) -> bool {
    let Some((a, b)) = crate::messages::ends(thread_id) else {
        return false;
    };
    let (Some(a), Some(b)) = (a.strip_prefix("seat:"), b.strip_prefix("seat:")) else {
        return false;
    };
    if crate::seat_input::held_as_user_page(page).await {
        return false;
    }
    let Some(metas) = seat_metas(st).await else {
        return false;
    };
    let cabin = |id: &str| {
        metas
            .iter()
            .find(|m| m.seat_id == id)
            .map(|m| m.cabin.clone())
    };
    matches!((cabin(a), cabin(b)), (Some(x), Some(y)) if x == y)
}

/// The sender a page is: the person; safe when it is (or `/` is served by) a user page, or
/// when its pairing was carried over an update (S89-pair-carry DECISION §2: it reaches safe
/// seats only, in a conversation too; 5d33a REVIEW-pair-carry-6f21b9a1 N1).
pub async fn page_sender(page: &crate::pairing::PageAccess) -> Sender {
    let user = crate::seat_input::held_as_user_page(page).await;
    Sender {
        key: crate::contacts_api::page_key(&crate::guard::Caller::Page(*page)).unwrap_or_default(),
        safe: user || page.carried,
        cabin: None,
        with_body: !user,
        user_page: user,
        host: false,
        auto_reply_to: None,
        auto_failed: None,
        auto_limit: None,
    }
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct ListQuery {
    node: Option<String>,
    limit: Option<u32>,
    category: Option<String>,
    /// N-web-dmbridge: one seat's threads (a seat code)
    seat: Option<String>,
}

/// A seat code as the ledgers write it: five lower hex digits ([`crate::seats::is_code`]).
fn seat_code_ok(s: &str) -> bool {
    crate::seats::is_code(s)
}

/// `GET /api/v1/threads?node=&limit=&category=&seat=` (a paired page).
pub async fn list(
    axum::extract::State(st): axum::extract::State<AppState>,
    axum::Extension(c): axum::Extension<crate::guard::Caller>,
    axum::extract::Query(q): axum::extract::Query<ListQuery>,
) -> Response {
    let crate::guard::Caller::Page(page) = c else {
        return refuse(
            StatusCode::FORBIDDEN,
            "threads_need_a_page",
            "threads are read by a paired page",
        );
    };
    list_as(
        st,
        page_sender(&page).await,
        q.node,
        q.limit,
        q.category,
        q.seat,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_post_calls_only_members_and_tells_the_rest() {
        let m = keys(&["seat:a", "seat:b", "seat:c"]);
        assert_eq!(
            split_to(&m, "human:0123456789abcdef", None),
            Ok((vec![], keys(&["seat:a", "seat:b", "seat:c"])))
        );
        assert_eq!(
            split_to(&m, "seat:a", Some(&json!("all"))),
            Ok((keys(&["seat:b", "seat:c"]), vec![]))
        );
        assert_eq!(
            split_to(&m, "seat:a", Some(&json!(["c", "seat:a"]))),
            Ok((keys(&["seat:c"]), keys(&["seat:b"])))
        );
        assert_eq!(
            split_to(&m, "seat:a", Some(&json!(["seat:z"]))),
            Err("to_not_a_member")
        );
        assert_eq!(
            split_to(&m, "seat:a", Some(&json!(["a/b"]))),
            Err("to_not_a_seat")
        );
        assert_eq!(
            split_to(&m, "seat:a", Some(&json!(3))),
            Err("to_not_a_seat")
        );
    }

    #[test]
    fn seats_stop_after_twenty_posts_without_a_person_and_a_minute_takes_twenty() {
        let seats: Vec<(i64, String)> = (0..20).map(|i| (1000 - i * 100, "seat".into())).collect();
        assert_eq!(pace(&seats, 5000, false), Err("thread_needs_a_person"));
        assert_eq!(pace(&seats, 5000, true), Ok(()));
        let mut one_person = seats.clone();
        one_person[19].1 = "human".into();
        assert_eq!(pace(&one_person, 5000, false), Ok(()));
        let burst: Vec<(i64, String)> = (0..20).map(|_| (5000, "human".into())).collect();
        assert_eq!(pace(&burst, 5030, true), Err("thread_rate_limited"));
        // NR4: each limit says its own reason; the quiet one never names seat_send
        assert!(pace_words("thread_needs_a_person").contains("once a person writes"));
        assert!(!pace_words("thread_needs_a_person").contains("seat_send"));
        assert!(pace_words("thread_rate_limited").contains("in 60 seconds"));
        assert!(!pace_words("thread_rate_limited").contains("person"));
        assert_eq!(pace(&burst, 5060, true), Ok(()));
    }

    /// 3e53b 30b3176e2a L1: the refused call of a host seat carries the words a seat's letter
    /// is refused with (one function); a code with no words of its own carries none.
    /// TO14, TO15, TO17: the quiet limit is lifted at 「全不設限」, and after a person closed it
    /// until twenty posts came since; the minute's twenty never is.
    #[test]
    fn the_quiet_limit_is_lifted_while_open_and_counts_from_the_closing() {
        let posts: Vec<(i64, String)> = (0..20).map(|i| (1000 - i * 10, "seat".into())).collect();
        assert!(
            quiet_lifted(&posts, true, None),
            "reason: open_kept_the_quiet_limit"
        );
        assert!(
            !quiet_lifted(&posts, false, None),
            "reason: standard_lost_the_quiet_limit"
        );
        assert!(
            quiet_lifted(&posts, false, Some(900)),
            "reason: old_posts_counted"
        );
        assert!(
            !quiet_lifted(&posts, false, Some(810)),
            "reason: closing_lifts_for_good"
        );
        assert_eq!(not_quiet("thread_needs_a_person"), Ok(()));
        assert_eq!(
            not_quiet("thread_rate_limited"),
            Err("thread_rate_limited"),
            "reason: minute_lifted"
        );
    }

    #[test]
    fn a_refused_call_of_a_host_seat_says_what_to_do_next() {
        let row = |id: &str, to: &str, item: Map<String, Value>| MessageRow {
            message_id: id.into(),
            thread_id: "t_1".into(),
            from_key: "seat:a".into(),
            to_key: to.into(),
            created: String::new(),
            created_unix: 0,
            updated: String::new(),
            rev: 1,
            item,
            body: Some("x".into()),
            body_sha256: String::new(),
            len: 1,
            idem_owner: None,
            idem_key: None,
            journaled: false,
        };
        let call = |code: &str| {
            let mut item = Map::new();
            item.insert("post_id".into(), json!("q_p"));
            item.insert("status".into(), json!("queued"));
            item.insert("failed".into(), json!(true));
            item.insert("failed_code".into(), json!(code));
            item
        };
        let post = row("q_p", "t_1", Map::new());
        let mut carried = call("carried_pair_safe_seats_only");
        carried.insert("reconfirm_act".into(), json!("type_host"));
        let calls = [
            row("q_h", "seat:h", call(crate::seat_send::HOST_PERSON_ONLY)),
            row("q_d", "seat:d", call("safe_cannot_send_to_dgrs")),
            row("q_c", "seat:c", carried),
        ];
        let mut o = post_object(&post, None, &calls, &[], "seat:a", true);
        let bots = std::iter::once(("seat:d".to_owned(), crate::bot::queue::Seat::default()));
        with_bot_calls(&mut o, &calls, &bots.collect(), 0);
        assert_eq!(o["calls"][1]["bot"]["status"], "failed", "{o}");
        assert!(o["calls"][0].get("bot").is_none(), "reason: not_a_bot {o}");
        assert_eq!(o["calls"][0]["failed_code"], "host_seat_person_only", "{o}");
        assert_eq!(
            o["calls"][0]["failed_message"],
            json!(crate::seat_send::refusal_words(
                crate::seat_send::HOST_PERSON_ONLY
            )),
            "reason: refused_call_without_words {o}"
        );
        assert_eq!(o["calls"][0]["state"], "failed", "{o}");
        assert_eq!(o["calls"][1]["failed_code"], "safe_cannot_send_to_dgrs");
        assert!(o["calls"][1].get("failed_message").is_none(), "{o}");
        assert!(o["calls"][1].get("reconfirm_act").is_none(), "{o}");
        // a carried pairing's refused call names the key its re-confirm is for
        assert_eq!(
            o["calls"][2]["reconfirm_act"], "type_host",
            "reason: carried_call_without_its_key {o}"
        );
    }

    /// 3e53b REVIEW-jia7 B: what a host seat reads of a conversation: the owner's posts from
    /// this run's built-in page, and a title the owner wrote.
    #[test]
    fn a_host_seat_reads_the_owners_posts_alone() {
        let post = |from: &str, item: Value| MessageRow {
            message_id: "p".into(),
            thread_id: "t_1".into(),
            from_key: from.into(),
            to_key: "t_1".into(),
            created: String::new(),
            created_unix: 0,
            updated: String::new(),
            rev: 1,
            item: item.as_object().cloned().unwrap_or_default(),
            body: Some("x".into()),
            body_sha256: String::new(),
            len: 1,
            idem_owner: None,
            idem_key: None,
            journaled: false,
        };
        let h = "human:0123456789abcdef";
        let own = json!({"sender_kind": "human", "sender_safe": false, "user_page": false});
        assert!(host_reads(&post(h, own)), "reason: the_owners_post_hidden");
        for (why, from, item) in [
            (
                "a_dgrs_seat",
                "seat:d",
                json!({"sender_kind": "seat", "sender_safe": false}),
            ),
            (
                "a_safe_seat",
                "seat:a",
                json!({"sender_kind": "seat", "sender_safe": true}),
            ),
            (
                "a_user_page",
                h,
                json!({"sender_kind": "human", "sender_safe": true, "user_page": true}),
            ),
            (
                "a_carried_pair",
                h,
                json!({"sender_kind": "human", "sender_safe": true, "user_page": false}),
            ),
            ("no_mark", h, json!({"sender_kind": "human"})),
            (
                "aibd",
                "system:aibd",
                json!({"sender_kind": "system", "sender_safe": false}),
            ),
            (
                "a_seat_named_human",
                "seat:x",
                json!({"sender_kind": "human", "sender_safe": false}),
            ),
        ] {
            assert!(
                !host_reads(&post(from, item)),
                "reason: host_seat_reads_{why}"
            );
        }
        // titles
        let thread = |by: &str| ThreadRow {
            thread_id: "t_1".into(),
            node: None,
            title: "別席寫的標題".into(),
            opened_by: by.into(),
            created: String::new(),
            created_unix: 0,
            last_unix: 0,
        };
        let shown = |by: &str, built_in: Option<&str>| {
            let t = thread(by);
            let mut o = thread_object(&t, &[]);
            for_host_reader(&mut o, &t, built_in);
            o["title"].clone()
        };
        assert_eq!(shown(h, Some(h)), json!("別席寫的標題"));
        // a seat's, aibd's, a user folder page's (another human key), and any while the
        // built-in key is not known
        let user = "human:fedcba9876543210";
        for (by, key) in [
            ("seat:a", Some(h)),
            ("system:aibd", Some(h)),
            ("", Some(h)),
            (user, Some(h)),
            (h, None),
        ] {
            let t = shown(by, key);
            assert!(
                t.is_object() && !t.to_string().contains("標題"),
                "reason: title_shown_to_host {by} {t}"
            );
        }
        // the wiring: the view and the list ask, for a host reader (the code above the tests)
        let src = include_str!("threads.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        assert!(
            code.contains("let body = body && (!s.host || p.from_key == s.key || host_reads(p));"),
            "reason: view_does_not_ask"
        );
        assert_eq!(
            code.matches("for_host_reader(&mut o").count(),
            2,
            "reason: view_or_list_title_not_asked"
        );
    }

    /// Andy 11-29 12:1x: in a conversation a host seat is called by the owner alone.
    #[test]
    fn a_seats_post_does_not_call_a_host_seat_and_the_owners_does() {
        assert_eq!(
            host_person_only(false, Some("host")),
            Some("host_seat_person_only")
        );
        assert_eq!(host_person_only(true, Some("host")), None);
        for mode in [Some("safe"), Some("work"), Some("dgrs"), None] {
            assert_eq!(
                host_person_only(false, mode),
                None,
                "reason: other_seat_held {mode:?}"
            );
            assert_eq!(host_person_only(true, mode), None);
        }
        // a page held to safe seats is not "the owner of this run": its own rule refuses it
        assert!(crate::seat_input::limited_page_refused(false, true, Some("host")).is_some());
        assert!(crate::seat_input::limited_page_refused(true, false, Some("host")).is_some());
    }

    #[test]
    fn a_safe_sender_never_reaches_a_dgrs_seat() {
        assert_eq!(
            unreachable(true, Some("dgrs")),
            Some("safe_cannot_send_to_dgrs")
        );
        assert_eq!(unreachable(false, Some("dgrs")), None);
        assert_eq!(unreachable(true, Some("safe")), None);
        assert_eq!(unreachable(true, None), None);
    }

    #[test]
    fn a_thread_id_is_t_and_sixteen_lowercase_hex() {
        assert!(thread_id_ok("t_0123456789abcdef"));
        for bad in [
            "t_0123456789ABCDEF",
            "t_0123",
            "seat:a~seat:b",
            "x_0123456789abcdef",
        ] {
            assert!(!thread_id_ok(bad), "{bad}");
        }
    }

    /// G13 (0eed7 VERIFY-g13 L1): a post brought back at a turn's end says so on the page.
    #[test]
    fn the_not_running_note_names_seats_by_their_code() {
        assert_eq!(
            not_running_text(&["seat_1bc99b1f0a".into(), "7ebca".into()]),
            "1bc99、7ebca 沒在跑,開了才會收到"
        );
    }

    /// DESIGN-r40-chat-backend §1 (afb95 M1): a reply points at a post of its own thread; the
    /// order of the answers is fixed so another thread's ids cannot be told from no id at all.
    #[test]
    fn a_reply_names_a_post_of_its_own_thread_only() {
        let row = |id: &str, thread: &str, to: &str| MessageRow {
            message_id: id.into(),
            thread_id: thread.into(),
            from_key: "human:0123456789abcdef".into(),
            to_key: to.into(),
            created: String::new(),
            created_unix: 0,
            updated: String::new(),
            rev: 1,
            item: serde_json::Map::new(),
            body: Some("x".into()),
            body_sha256: String::new(),
            len: 1,
            idem_owner: None,
            idem_key: None,
            journaled: false,
        };
        let post = row("q_0123456789abcdef", "t_1", "t_1");
        assert_eq!(
            reply_target(Some(&post), "t_1"),
            Ok(()),
            "reason: reply_same_thread_refused"
        );
        let missing = Err((StatusCode::NOT_FOUND, REPLY_NOT_FOUND));
        assert_eq!(reply_target(None, "t_1"), missing);
        assert_eq!(
            reply_target(Some(&post), "t_2"),
            missing,
            "reason: reply_other_thread_told_apart"
        );
        // another thread's delivery row (a letter to a seat) answers as no id at all
        let elsewhere = row("q_1123456789abcdef", "t_2", "seat:a");
        assert_eq!(
            reply_target(Some(&elsewhere), "t_1"),
            missing,
            "reason: reply_other_thread_told_apart"
        );
        let delivery = row("q_2123456789abcdef", "t_1", "seat:a");
        assert_eq!(
            reply_target(Some(&delivery), "t_1"),
            Err((StatusCode::BAD_REQUEST, REPLY_NOT_A_POST)),
            "reason: reply_to_a_delivery_row"
        );
        let id = json!("q_0123456789abcdef");
        assert_eq!(
            reply_field(Some(&id), false),
            Ok(Some("q_0123456789abcdef".into()))
        );
        assert_eq!(reply_field(None, true), Ok(None));
        assert_eq!(reply_field(Some(&Value::Null), false), Ok(None));
        assert_eq!(
            reply_field(Some(&id), true),
            Err("field_not_allowed"),
            "reason: reply_beside_auto"
        );
        assert_eq!(reply_field(Some(&json!(7)), false), Err(REPLY_NOT_A_POST));
        assert_eq!(reply_field(Some(&json!("x")), false), Err(REPLY_NOT_A_POST));
        assert!(post_id_ok("q_0123456789abcdef"));
        for bad in [
            "",
            "q_",
            "q_0123456789abcde",
            "q_0123456789abcdefa",
            "Q_0123456789abcdef",
            "q_0123456789ABCDEF",
            "x_0123456789abcdef",
            "q_0123456789abcdeg",
        ] {
            assert!(!post_id_ok(bad), "reason: reply_id_form {bad}");
        }
    }

    #[test]
    fn a_brought_back_answer_shows_auto_and_reply_to() {
        let mut item = serde_json::Map::new();
        item.insert("auto".into(), json!("turn_end"));
        item.insert("reply_to".into(), json!("msg_0"));
        item.insert("failed".into(), json!("Not logged in"));
        let p = MessageRow {
            message_id: "msg_1".into(),
            thread_id: "t_1".into(),
            from_key: "seat:a".into(),
            to_key: "t_1".into(),
            created: String::new(),
            created_unix: 0,
            updated: String::new(),
            rev: 1,
            item,
            body: Some("x".into()),
            body_sha256: String::new(),
            len: 1,
            idem_owner: None,
            idem_key: None,
            journaled: false,
        };
        let o = post_object(&p, None, &[], &[], "human:0123456789abcdef", true);
        assert_eq!(o["auto"], json!("turn_end"), "reason: auto_not_shown");
        assert_eq!(o["reply_to"], json!("msg_0"));
        assert_eq!(
            o["failed"],
            json!("Not logged in"),
            "reason: failed_not_shown"
        );
    }

    /// 0eed7 VERIFY-oneline2 M1: an imported summary's post names its file for the page.
    #[test]
    fn an_imported_documents_post_names_its_file() {
        let mut item = serde_json::Map::new();
        item.insert(
            "doc".into(),
            // a name with a path in it is not one the doc wall opens (5d33a cc1: RG23)
            json!([{"root": "pending", "file": "SUMMARY-1d-043dd-1113.md", "title": "一天總結"},
                   {"root": "pending", "file": "SUMMARY-x/../../secret.md", "title": "x"}]),
        );
        let p = MessageRow {
            message_id: "msg_1".into(),
            thread_id: "t_1".into(),
            from_key: "seat:a".into(),
            to_key: "t_1".into(),
            created: String::new(),
            created_unix: 0,
            updated: String::new(),
            rev: 1,
            item,
            body: Some("x".into()),
            body_sha256: String::new(),
            len: 1,
            idem_owner: None,
            idem_key: None,
            journaled: false,
        };
        let o = post_object(&p, None, &[], &[], "human:0123456789abcdef", true);
        assert_eq!(
            o["doc"].as_array().map(Vec::len),
            Some(1),
            "reason: path_name_listed {o}"
        );
        assert_eq!(
            o["doc"][0]["file"],
            json!("SUMMARY-1d-043dd-1113.md"),
            "reason: doc_not_shown"
        );
        assert_eq!(o["doc"][0]["title"], json!("一天總結"));
        let o = post_object(&p, None, &[], &[], "human:0123456789abcdef", false);
        assert_eq!(
            o["doc"][0]["title"]["len"],
            json!(4),
            "reason: title_words_shown"
        );
        assert_eq!(
            (
                o["doc"][0].get("file"),
                &o["doc"][0]["n"],
                &o["doc"][0]["kind"]
            ),
            (None, &json!(0), &json!("SUMMARY")),
            "reason: file_name_on_user_page"
        );
        let mut other = p.clone();
        other.item.insert(
            "doc".into(),
            json!([{"file": "notes-a9136.md", "title": "x"}, {"file": "SUMMARY-x.md"}, {"file": "SUMMARY-a/b.md"}]),
        );
        let o = post_object(&other, None, &[], &[], "x", true);
        assert_eq!(
            o["doc"].as_array().map(Vec::len),
            Some(1),
            "reason: unlisted_doc_shown"
        );
        let mut one = p.clone();
        one.item.insert(
            "doc".into(),
            json!({"file": "HANDOFF-a9136-1117.md", "title": "交接"}),
        );
        assert_eq!(
            post_object(&one, None, &[], &[], "x", true)["doc"][0]["kind"],
            json!("HANDOFF"),
            "reason: one_doc_object_dropped"
        );
        let mut bare = p.clone();
        bare.item.clear();
        assert!(post_object(&bare, None, &[], &[], "x", true)
            .get("doc")
            .is_none());
    }

    /// 5d33a 2feffc7b M1: a dgrs seat reads a post's text only from a sender that was not
    /// safe, and only with the switch on; a post that does not say counts as safe.
    #[test]
    fn a_dgrs_seat_reads_no_safe_senders_text() {
        let post = |safe: Option<bool>| {
            let mut item = serde_json::Map::new();
            if let Some(b) = safe {
                item.insert("sender_safe".into(), json!(b));
            }
            MessageRow {
                message_id: "msg_1".into(),
                thread_id: "t_1".into(),
                from_key: "seat:a".into(),
                to_key: String::new(),
                created: String::new(),
                created_unix: 0,
                updated: String::new(),
                rev: 1,
                item,
                body: Some("x".into()),
                body_sha256: String::new(),
                len: 1,
                idem_owner: None,
                idem_key: None,
                journaled: false,
            }
        };
        assert!(dgrs_reads(&post(Some(false)), true));
        assert!(
            !dgrs_reads(&post(Some(true)), true),
            "reason: safe_text_to_dgrs"
        );
        assert!(
            !dgrs_reads(&post(None), true),
            "reason: unsaid_counts_unsafe"
        );
        assert!(
            !dgrs_reads(&post(Some(false)), false),
            "reason: switch_off_reads"
        );
    }

    /// 9ad07 12-17, afb95 ruling: a post a dgrs seat may not read says why in one line.
    #[test]
    fn a_post_held_from_a_dgrs_seat_says_why_in_one_line() {
        let post = |safe: Option<bool>| {
            let mut item = serde_json::Map::new();
            if let Some(b) = safe {
                item.insert("sender_safe".into(), json!(b));
            }
            item
        };
        let why = |safe: Option<bool>| {
            let p = MessageRow {
                message_id: "msg_1".into(),
                thread_id: "t_1".into(),
                from_key: "seat:a".into(),
                to_key: String::new(),
                created: String::new(),
                created_unix: 0,
                updated: String::new(),
                rev: 1,
                item: post(safe),
                body: Some("x".into()),
                body_sha256: String::new(),
                len: 1,
                idem_owner: None,
                idem_key: None,
                journaled: false,
            };
            withheld_why(&p)
        };
        assert_eq!(why(Some(true)), WITHHELD_SAFE, "reason: safe_not_said");
        assert_eq!(why(None), WITHHELD_UNSAID, "reason: unsaid_not_said");
        assert_eq!(
            why(Some(false)),
            WITHHELD_SWITCH_OFF,
            "reason: switch_off_not_said"
        );
        for l in [WITHHELD_SAFE, WITHHELD_UNSAID, WITHHELD_SWITCH_OFF] {
            assert!(!l.contains('\n'), "reason: more_than_one_line");
        }
    }

    /// 5d33a 2feffc7b N1 / SPEC §5: @all calls the seats present; the idle ones are told.
    #[test]
    fn at_all_calls_only_the_seats_running() {
        let (to, cc) = all_present(
            vec!["seat:a".into(), "seat:b".into()],
            vec!["seat:c".into()],
            &["a".into()],
        );
        assert_eq!(to, vec!["seat:a".to_owned()], "reason: idle_seat_called");
        assert_eq!(cc, vec!["seat:b".to_owned(), "seat:c".to_owned()]);
    }

    /// r40 表情 §2: thirty in a minute, the thirty-first refused; a minute on, room again.
    #[test]
    fn thirty_reactions_a_minute_and_a_minute_frees_them() {
        let mut seen = std::collections::VecDeque::new();
        for i in 0..30 {
            assert!(
                react_pace(&mut seen, 1_000 + i / 10),
                "reason: paced_early {i}"
            );
        }
        assert!(!react_pace(&mut seen, 1_003), "reason: react_never_paced");
        assert_eq!(seen.len(), 30, "reason: refused_counted");
        // the first ten were at 1000: at 1060 they are a minute old
        assert!(react_pace(&mut seen, 1_060), "reason: minute_not_freed");
    }

    /// r40 表情 §2 (afb95 N3): the page's menu is the very eight, byte for byte.
    #[test]
    fn the_emoji_are_the_pages_menu() {
        let page = include_str!("../../../apps/web/dist/r40/chat-group40.js");
        let from = page.find("['\u{1F44D}'").expect("reason: menu_moved");
        let list = &page[from + 1..from + page[from..].find(']').unwrap()];
        let menu: Vec<&str> = list.split(',').map(|e| e.trim_matches('\'')).collect();
        assert_eq!(menu, REACT_EMOJI, "reason: menu_differs");
        assert_eq!(
            REACT_EMOJI[1].chars().count(),
            2,
            "reason: heart_normalized"
        );
    }

    /// r40 表情 §2: a post's reactions are its own, oldest first; none, no field.
    #[test]
    fn a_posts_reactions_are_its_own() {
        let r = |m: &str, by: &str, e: &str| aib_store::Reaction {
            message_id: m.into(),
            by: by.into(),
            emoji: e.into(),
            at: "2026-12-15T00:00:00Z".into(),
        };
        let rx = [
            r("q_1", "seat:a", REACT_EMOJI[0]),
            r("q_2", "seat:b", REACT_EMOJI[1]),
        ];
        let mut o = json!({});
        with_reactions(&mut o, "q_1", &rx);
        assert_eq!(
            o["rx"],
            json!([{"emoji": REACT_EMOJI[0], "by": "seat:a", "at": "2026-12-15T00:00:00Z"}]),
            "reason: rx_of_another_post"
        );
        let mut none = json!({});
        with_reactions(&mut none, "q_3", &rx);
        assert!(none.get("rx").is_none(), "reason: empty_rx_written");
    }

    /// r40 情緒 §3 (afb95 §3 M1): 1–3 [emoji, word, why] kept as written; a hidden or control
    /// character in any field refused, the emoji's U+200D aside; none on a brought-back answer.
    #[test]
    fn a_mood_is_three_short_plain_fields() {
        let m = |v: Value| mood_field(Some(&v), false);
        let one = json!([["\u{1F624}", "不服", "被退了三次"]]);
        assert_eq!(
            m(one.clone()),
            Ok(Some(one.clone())),
            "reason: mood_refused"
        );
        let three = json!([
            ["\u{1FAE0}", "融化", ""],
            ["\u{1F468}\u{200D}\u{1F4BB}", "專注", "寫刀"],
            ["\u{2764}\u{FE0F}", "暖", "Andy 說好"]
        ]);
        assert_eq!(
            m(three.clone()),
            Ok(Some(three)),
            "reason: mood_refused zwj"
        );
        assert_eq!(mood_field(None, false), Ok(None));
        assert_eq!(mood_field(Some(&Value::Null), false), Ok(None));
        let four = json!([
            ["a", "b", ""],
            ["a", "b", ""],
            ["a", "b", ""],
            ["a", "b", ""]
        ]);
        let long_word = "一二三四五六七八九十一二三";
        let long_why = "x".repeat(201);
        for bad in [
            json!([]),
            four,
            json!("\u{1F624}"),
            json!([["\u{1F624}", "不服"]]),
            json!([["\u{1F624}", "不服", "", "x"]]),
            json!([["\u{1F624}", 7, ""]]),
            json!([["", "不服", ""]]),
            json!([[" ", "不服", ""]]),
            json!([["\u{1F624}", "", ""]]),
            json!([["\u{1F624}", "  ", ""]]),
            json!([["\u{1F624}\u{1F624}\u{1F624}\u{1F624}\u{1F624}", "多", ""]]),
            json!([["\u{1F624}", long_word, ""]]),
            json!([["\u{1F624}", "不服", long_why]]),
            json!([["\u{1F624}", "不\n服", ""]]),
            json!([["\u{1F624}", "不服", "a\rb"]]),
            json!([["\u{1F624}", "不服", "a\u{202E}b"]]),
            json!([["\u{1F624}", "不服", "a\u{200F}b"]]),
            json!([["\u{1F624}", "不\u{200B}服", ""]]),
            json!([["\u{1F624}", "不服", "看\u{E0041}\u{E0042}"]]),
            json!([["\u{1F624}\u{E0041}", "不服", ""]]),
            json!([["\u{1F624}\u{200F}", "不服", ""]]),
            json!([["\u{1F624}", "不\u{200D}服", ""]]),
        ] {
            assert_eq!(
                m(bad.clone()),
                Err(MOOD_INVALID),
                "reason: mood_taken {bad}"
            );
        }
        assert_eq!(
            mood_field(Some(&one), true),
            Err("field_not_allowed"),
            "reason: mood_on_auto"
        );
        // 12 characters is the word's edge, 200 the why's
        let edge = json!([["\u{1F624}", "一二三四五六七八九十一二", "y".repeat(200)]]);
        assert!(m(edge).is_ok(), "reason: mood_edge_refused");
    }

    /// r40 已讀時間 §5: read to the 2nd post, then to the 5th: posts 1–2 have the first time,
    /// 3–5 the second; a reader with no kept move is null; one not that far has no entry.
    #[test]
    fn a_readers_time_is_its_first_move_at_or_past_the_post() {
        let marks = vec![
            ("human:a".to_owned(), "q_5".to_owned(), 5),
            ("seat:old".to_owned(), "q_3".to_owned(), 3),
            ("seat:short".to_owned(), "q_1".to_owned(), 1),
        ];
        let moves = vec![
            ("human:a".to_owned(), 2, "T1".to_owned()),
            ("seat:short".to_owned(), 1, "T0".to_owned()),
            ("human:a".to_owned(), 5, "T2".to_owned()),
        ];
        let at = |p: i64| {
            let mut o = json!({});
            with_read_at(&mut o, Some(p), &marks, &moves, true);
            o["read_at"].clone()
        };
        assert_eq!(at(1)["human:a"], "T1", "reason: not_the_first_move");
        assert_eq!(at(2)["human:a"], "T1", "reason: not_the_first_move");
        assert_eq!(at(3)["human:a"], "T2", "reason: an_earlier_move_named");
        assert_eq!(at(5)["human:a"], "T2");
        assert_eq!(at(3)["seat:old"], Value::Null, "reason: no_move_not_null");
        assert!(at(3).get("seat:short").is_none(), "reason: not_read_named");
        assert_eq!(at(1)["seat:short"], "T0");
        let mut none = json!({});
        with_read_at(&mut none, None, &marks, &moves, true);
        assert!(none.get("read_at").is_none());
        // a seat or a user folder page: no person's time, the seats' still
        let mut seat_view = json!({});
        with_read_at(&mut seat_view, Some(1), &marks, &moves, false);
        assert!(
            seat_view["read_at"].get("human:a").is_none(),
            "reason: person_time_to_a_seat {seat_view}"
        );
        assert_eq!(
            seat_view["read_at"]["seat:short"], "T0",
            "reason: seat_time_hidden"
        );
        let mut only_person = json!({});
        with_read_at(&mut only_person, Some(5), &marks, &moves, false);
        assert!(
            only_person.get("read_at").is_none(),
            "reason: empty_read_at"
        );
    }

    /// TO35: an answer aibd brings back is not stopped for its words; a seat's own post is, at
    /// 「全不設限」 alone.
    #[test]
    fn only_a_seats_own_post_has_its_words_looked_at() {
        let who = |key: &str, carried: Option<&str>| Sender {
            key: key.into(),
            safe: false,
            cabin: None,
            with_body: true,
            user_page: false,
            host: false,
            auto_reply_to: carried.map(str::to_owned),
            auto_failed: None,
            auto_limit: None,
        };
        assert!(words_count(&who("seat:a", None), true));
        assert!(!words_count(&who("seat:a", None), false));
        assert!(
            !words_count(&who("seat:a", Some("q_1")), true),
            "reason: carried_answer_looked_at"
        );
        assert!(
            !words_count(&who("human:0123456789abcdef", None), true),
            "reason: person_looked_at"
        );
    }

    /// 9ad07 / afb95 §5 M1: the built-in page sees the person's read times; a seat or a user
    /// folder page does not.
    #[test]
    fn the_persons_read_times_are_the_built_in_pages() {
        let who = |key: &str, safe: bool| Sender {
            key: key.into(),
            safe,
            cabin: None,
            with_body: true,
            user_page: safe,
            host: false,
            auto_reply_to: None,
            auto_failed: None,
            auto_limit: None,
        };
        let page = who("human:0123456789abcdef", false);
        let user = who("human:0123456789abcdef", true);
        let seat = who("seat:a", false);
        assert!(sees_person_times(&page), "reason: built_in_page_refused");
        assert!(
            !sees_person_times(&user),
            "reason: person_time_to_user_page"
        );
        assert!(!sees_person_times(&seat), "reason: person_time_to_a_seat");
    }
}
