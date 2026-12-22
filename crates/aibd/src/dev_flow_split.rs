//! AI Dev Flow 5.1.1-5.1.3, a confirmed draft broken down into four layers (FLOW 5.1 做法 r3;
//! aeb5c r1 / r2, 18992 r1): 總綱 (outline) → 大項目 (major) → 小項目 (minor) → 任務 (task),
//! kept as items of the project's tree ([`aib_store::flow`] version 13, `V_SPLIT`).
//!
//! - When a draft is confirmed (4.1 `dev_flow.draft.locked`) aibd sends the project's breaker
//!   (拆解席: the collector unless the page named another, a member of the talk's thread) fixed
//!   words with the draft's ids only ([`split_words`]); `dev_flow_breakdown_ask {project,
//!   idem_key}` (the built-in page, 重拆) sends them again.
//! - `dev_flow_breakdown_submit {project, draft_version, items, rows_skipped?, idem_key}` (the
//!   breaker's token only; anyone else 403 `not_breaker`): the whole tree at once, checked by
//!   aibd ([`check_tree`]; 400 with the item's index, key and the rule), written as the
//!   project's next breakdown version in one transaction with one event
//!   `dev_flow.breakdown.made` (18992 r1 L2). A minor item says which rows of this draft
//!   version it comes from (`from_rows`, R33: aibd checks them in the draft, it does not take
//!   the AI's word) and which part of them (`part`); a row of the draft no minor item names and
//!   `rows_skipped` does not explain is 400 `row_dropped` (aeb5c r1 M2). More than 3 lines of
//!   怎麼試 is taken and marked 太大. `needs` (要先有) name keys of the same tree, never the item,
//!   one above or under it, never a round (400 `needs_cycle` with it). Items marked
//!   `shared_base` go first among their siblings; where the AI's order said otherwise the
//!   answer has `order_hint`. Once a task is claimed, no breakdown is taken (409
//!   `already_started`).
//! - `dev_flow_breaker_set {project, seat, idem_key}` (the built-in page): another breaker, a
//!   member of the thread now (400 `breaker_not_member`, 18992 r1 N1).
//! - `dev_flow_how_to_test_confirm {item, sha256, ticket?, idem_key}` (the built-in page): the
//!   owner's window ([`OP_TESTS_CONFIRM`], R24) locks a minor item's 怎麼試; a breakdown that
//!   changes it is 403 `how_to_test_locked`.
//! - The order: `dev_flow_item_move` (甲段 5.1.4) keeps a broken-down item among its siblings
//!   (400 `move_across_parents`); numbers 1, 1.1, 1.1.1 are counted by the page, never kept.
//! - `dev_flow_item_defer {item, reason?, tree_rev, running_ok?, running_seen?, idem_key}` and
//!   `dev_flow_item_undefer {item, tree_rev, idem_key}` (the built-in page): 先不做 and 加回來, a
//!   row each, in the store's one transaction. A task a seat works now is 409 `item_running`
//!   with its cell until the page sends `running_ok: true` (the person's 確認, aeb5c r1 M1) with
//!   the tasks the question named (`running_seen`, 3.3.9: one it did not name is asked about
//!   again); then its spans end as `interrupted` in the 先不做's own transaction (18992 r1 L3)
//!   and the seat gets a 請停 note. 加回來 opens the cell's span again and tells the seat.
//! - `dev_flow_item_skip {item, rev, why, idem_key}` (the built-in page): the same 先不做, asked
//!   by a page opened before 3.3.8, at the item's own rev; nothing writes `skip_at` any more.
//! - `dev_flow_item_needs_set {item, needs, active?, idem_key}` (the built-in page).
//! - Read: `GET /api/v1/dev-flow/projects/{id}/breakdown[?version=N]`: the tree now (the one
//!   function [`current_tree`] the tree read, the claims and 5.2 use, 18992 r1 L1) with the
//!   breakdown's keys, marks, 要先有, 先不做 and the totals; an older version's items as it made
//!   them with `version`.

use crate::api::AppState;
use crate::dev_flow::{
    body_sha, gate, journal_new, not_finished, opened, plugin_on, read_failed, Opened, Refused,
};
use crate::dev_flow_api::{
    asked_body, bad, check_idem, id_ok, idem_conflict, item_json, kept, kept_text, key_of, parse,
    refusal_of, replayed, said, seat_ok, sha256_hex, window_said, with_request_id, wrote,
    AibdWindow, Fresh, OwnerWindow, Said, WindowSaid,
};
use crate::dev_flow_brand::cannot_work;
use crate::dev_flow_resume::Note;
use crate::dev_flow_rulebook::{word, Lang, AI_LANG_DEFAULT};
use crate::dev_flow_steps::{CLAIM, CODE, LOOKBACK, REVIEW};
use crate::dev_flow_time::{Keeper, SpanAt};
use crate::guard::Caller;
use crate::owner_ok::Ask;
use aib_approve::category::Category;
use aib_core::flowrec::SpanKind;
use aib_store::flow::{
    layers::Layers, needs_round, BreakdownRow, BreakerRow, DeferAct, DeferAt, DeferRow, FlowDb,
    FlowRefused, FlowTable, ItemMark, ItemRow, NewBreakdown, PrereqRow, PrereqSet, QueueRow,
    ReqKey, SpanWrite, SplitItem, SplitView, TalkRow, TestsLock, Tree, UndeferAct, Wrote, BY_FLOW,
    DEFER, LEVEL_MAJOR, LEVEL_MINOR, LEVEL_OUTLINE, LEVEL_TASK, MARK_SPLIT_KEY, MARK_TESTS_LOCKED,
    MARK_TOO_BIG,
};
use aib_store::{MessageDb, Store};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, PoisonError};

/// The breaker hands in the whole tree (the breaker's token only).
pub const BREAKDOWN_SUBMIT: &str = "dev_flow_breakdown_submit";
/// The page's 重拆: the breaker's fixed words again.
pub const BREAKDOWN_ASK: &str = "dev_flow_breakdown_ask";
/// Name another breaker, a member of the thread now (the built-in page).
pub const BREAKER_SET: &str = "dev_flow_breaker_set";
/// The person's 確認怎麼試 of a minor item (the built-in page; the owner's window).
pub const TESTS_CONFIRM: &str = "dev_flow_how_to_test_confirm";
/// 先不做 an item and all under it (the built-in page).
pub const ITEM_DEFER: &str = "dev_flow_item_defer";
/// 先不做 as a page opened before 3.3.8 sends it: done as [`ITEM_DEFER`] (the built-in page).
pub const ITEM_SKIP: &str = "dev_flow_item_skip";
/// 加回來 (the built-in page).
pub const ITEM_UNDEFER: &str = "dev_flow_item_undefer";
/// Name or take off a 要先有 (the built-in page).
pub const NEEDS_SET: &str = "dev_flow_item_needs_set";
/// The breaker reads the tree it works on (the breaker's token only, 2.4.5 A): its team and its
/// next breakdown are made of this.
pub const BREAKDOWN_READ: &str = "dev_flow_breakdown_read";
/// The owner check's operation of 確認怎麼試 (on [`crate::owner_ok::WIRED`]).
pub const OP_TESTS_CONFIRM: &str = "dev_flow.how_to_test_confirm";
/// The window's fixed words of 確認怎麼試, before the 怎麼試's 8 characters.
pub const TESTS_WORDS: &str = "確認怎麼試";
/// The breakdown there is was made of a draft older than the one confirmed last.
pub const BREAKDOWN_OUTDATED: &str = "breakdown_outdated";
/// How much of the item's name the window shows after the fixed words.
pub const TESTS_NAME_SHOWN: usize = 20;

/// 18992 r1 L2 (R29): the most items one breakdown takes.
pub const ITEMS_MAX: usize = 500;
/// The longest name or part, in characters.
pub const NAME_MAX: usize = 200;
/// The longest line of 怎麼試, in characters.
pub const TEST_LINE_MAX: usize = 300;
/// The most lines of 怎麼試 one item takes (more than [`TOO_BIG_LINES`] is marked 太大).
pub const TEST_LINES_MAX: usize = 20;
/// More lines of 怎麼試 than this: taken and marked 太大 (第 6 節小項目第 4 條).
pub const TOO_BIG_LINES: usize = 3;
/// Minutes an item may be expected to take.
pub const MINUTES_MIN: i64 = 1;
pub const MINUTES_MAX: i64 = 6000;
/// The most 要先有 one item names.
pub const NEEDS_MAX: usize = 20;
/// The longest reason of a 先不做 or a row's why, in characters.
pub const REASON_MAX: usize = 200;

/// The four layers as a breakdown names them, by level (1-4).
pub const LEVELS: [(&str, i64); 4] = [
    ("outline", LEVEL_OUTLINE),
    ("major", LEVEL_MAJOR),
    ("minor", LEVEL_MINOR),
    ("task", LEVEL_TASK),
];

/// A task's cells in their order: 第 N 格 is the place here and 1.
pub const CELLS: [&str; 4] = [CLAIM, CODE, REVIEW, LOOKBACK];
/// A span the 先不做 ended (18992 r1 L3: 中斷).
pub const INTERRUPTED: &str = "interrupted";

pub const BREAKDOWN_ID_PREFIX: &str = "dfb_";
/// How many hex digits follow it ([`crate::sessions::new_id`]).
const BREAKDOWN_ID_HEX: usize = 16;

/// The id of the `n`th item (from 1) the breakdown `base` made.
fn made_id(base: &str, n: usize) -> String {
    format!("{base}-{n}")
}

/// Whether `id` is one [`made_id`] makes: the breakdown's own id, one hyphen and a number a
/// breakdown can hold, written the one way. Such an id goes in a letter of the flow's.
pub fn made_id_ok(id: &str) -> bool {
    let Some((base, n)) = id.split_once('-') else {
        return false;
    };
    let hex = base.strip_prefix(BREAKDOWN_ID_PREFIX).unwrap_or_default();
    let low = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    let nth = n.parse::<usize>().ok().filter(|x| x.to_string() == n);
    hex.len() == BREAKDOWN_ID_HEX
        && hex.bytes().all(low)
        && nth.is_some_and(|x| (1..=ITEMS_MAX).contains(&x))
}
pub const DEFER_ID_PREFIX: &str = "dfx_";
pub const NEEDS_ID_PREFIX: &str = "dfn_";
pub const BREAKER_ID_PREFIX: &str = "dfk_";
pub const LOCK_ID_PREFIX: &str = "dfl_";
pub const ASK_ID_PREFIX: &str = "dfa_";

/// The send key of the breaker's fixed words: this and the draft's id (once a draft).
pub const SPLIT_KEY_PREFIX: &str = "flow-split:";
/// The send key of a 請停: this, the 先不做's id and the span's.
pub const STOP_KEY_PREFIX: &str = "flow-stop:";

// ---- who may send what ----

/// The acts of the breakdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAct {
    Submit,
    Ask,
    BreakerSet,
    TestsConfirm,
    Defer,
    Skip,
    Undefer,
    NeedsSet,
    Read,
}

impl SplitAct {
    pub const ALL: [SplitAct; 9] = [
        SplitAct::Submit,
        SplitAct::Ask,
        SplitAct::BreakerSet,
        SplitAct::TestsConfirm,
        SplitAct::Defer,
        SplitAct::Skip,
        SplitAct::Undefer,
        SplitAct::NeedsSet,
        SplitAct::Read,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SplitAct::Submit => BREAKDOWN_SUBMIT,
            SplitAct::Ask => BREAKDOWN_ASK,
            SplitAct::BreakerSet => BREAKER_SET,
            SplitAct::TestsConfirm => TESTS_CONFIRM,
            SplitAct::Defer => ITEM_DEFER,
            SplitAct::Skip => ITEM_SKIP,
            SplitAct::Undefer => ITEM_UNDEFER,
            SplitAct::NeedsSet => NEEDS_SET,
            SplitAct::Read => BREAKDOWN_READ,
        }
    }

    /// The act `body`'s `type` names, if it is one of these.
    pub fn of(body: &Value) -> Option<SplitAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        SplitAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// Who may send an act of the breakdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitWho {
    /// The project's breaker's token only: the page and any other seat are 403 `not_breaker`.
    Breaker,
    /// The built-in page in this pairing only: a seat's token is 403 `page_only`.
    PageOnly,
}

/// The one table of who may send which: the breaker hands in the tree and reads it; the order, 先不做,
/// 要先有, the breaker and 確認怎麼試 are the person's (第 6 節「由你決定」).
pub fn who_may(act: SplitAct) -> SplitWho {
    match act {
        SplitAct::Submit => SplitWho::Breaker,
        SplitAct::Ask => SplitWho::PageOnly,
        SplitAct::BreakerSet => SplitWho::PageOnly,
        SplitAct::TestsConfirm => SplitWho::PageOnly,
        SplitAct::Defer => SplitWho::PageOnly,
        SplitAct::Skip => SplitWho::PageOnly,
        SplitAct::Undefer => SplitWho::PageOnly,
        SplitAct::NeedsSet => SplitWho::PageOnly,
        SplitAct::Read => SplitWho::Breaker,
    }
}

/// Whether `body` is one of these acts.
pub fn is_split_act(body: &Value) -> bool {
    SplitAct::of(body).is_some()
}

fn page_only() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "page_only",
        "this AI Dev Flow act is the built-in page's",
    )
}

const NOT_BREAKER: &str =
    "only the project's breaker, a member of its thread now, hands in the breakdown";

/// 403 `not_breaker`: before anything of the tree is read.
fn not_breaker() -> Refused {
    Refused::new(StatusCode::FORBIDDEN, "not_breaker", NOT_BREAKER)
}

#[cfg(test)]
thread_local! {
    /// Tests only: what happens between an act's checks and its write (afb95 REVIEW ef01b0ff7
    /// L1, 18992 REVIEW 5.1 碼 L1), once.
    static BETWEEN: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    /// Tests only: what happens between the question's check and the plan of what ends (afb95
    /// 3.3.9 做法 r1 M1), once.
    static BEFORE_PLAN: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
}

/// Tests only: `item` put aside as before 3.3.8, by `skip_at`, which nothing writes any more.
#[cfg(test)]
pub(crate) fn skip_the_older_way(db: &FlowDb, item: &str, why: &str) {
    let c = rusqlite::Connection::open(db.path()).expect("raw");
    let wait = std::time::Duration::from_secs(5);
    c.busy_timeout(wait).expect("busy");
    let q = "UPDATE items SET skip_at = 't', skip_why = ?2, rev = rev + 1 WHERE id = ?1";
    let n = c.execute(q, rusqlite::params![item, why]).expect("write");
    assert_eq!(n, 1, "reason: no_such_item");
}

#[cfg(test)]
fn between() {
    if let Some(f) = BETWEEN.with(|b| b.borrow_mut().take()) {
        f();
    }
}

#[cfg(test)]
fn before_plan() {
    if let Some(f) = BEFORE_PLAN.with(|b| b.borrow_mut().take()) {
        f();
    }
}

/// The refusal a seat's token gets for `body` before anything is read ([`who_may`]).
pub(crate) fn seat_refusal(body: &Value) -> Option<Refused> {
    let act = SplitAct::of(body)?;
    match who_may(act) {
        SplitWho::Breaker => None,
        SplitWho::PageOnly => Some(page_only()),
    }
}

// ---- what an answer is made with ----

/// What an act's answer is made with: the plugin's switch, the file, the main database (the
/// events), the message library (the talk's thread and its members), the owner's window, the
/// spans' keeper and the notes to send once the answer is made.
pub(crate) struct SplitCx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    pub(crate) msgs: &'a MessageDb,
    pub(crate) window: &'a dyn OwnerWindow,
    /// None: no span is ended or opened (R25), and a running task is not put aside.
    pub(crate) keeper: Option<Arc<Keeper>>,
    pub(crate) tell: &'a RefCell<Vec<Note>>,
}

impl SplitCx<'_> {
    fn db(&self) -> Result<Arc<FlowDb>, Refused> {
        gate(self.on, self.opened.clone())
    }

    /// Whether `member` (`seat:<id>`) is in the thread now; not read is not a member (R25).
    fn member_now(&self, thread_id: &str, member: &str) -> bool {
        crate::threads::is_member_now(self.msgs, thread_id, member).unwrap_or(false)
    }

    fn tell(&self, n: Note) {
        self.tell.borrow_mut().push(n);
    }
}

/// The tree now (18992 5.1 r1 L1): the latest breakdown's items and those the page added since,
/// as [`FlowDb::tree`] reads them with the store's one current-tree query. The tree read, a
/// claim (in the ticket's own transaction) and 5.2 read this, never every item of the project.
pub fn current_tree(db: &FlowDb, project: &str) -> aib_store::Result<Option<Tree>> {
    db.tree(project)
}

/// The same key answered before: its first answer, or 409 `idem_conflict`; none: not sent yet.
fn seen(db: &FlowDb, key: &ReqKey) -> Result<Option<Said>, Refused> {
    match db.request(&key.who, &key.req_key).map_err(read_failed)? {
        None => Ok(None),
        Some((sha, first)) if sha == key.body_sha => Ok(Some(replayed(&first))),
        Some(_) => Err(idem_conflict()),
    }
}

/// One line of text: 1-`max` characters, trimmed, no control or direction character.
fn line_ok(s: &str, max: usize) -> bool {
    let n = s.chars().count();
    let odd = |c: char| c.is_control() || aib_plugin::info::is_direction_control(c);
    (1..=max).contains(&n) && s.trim() == s && !s.chars().any(odd)
}

fn answer(status: StatusCode, v: Value) -> Said {
    Ok(with_request_id(status, v))
}

fn refused_as(r: FlowRefused) -> Said {
    let (status, v) = refusal_of(&r);
    answer(status, v)
}

// ---- the breaker ----

/// The project's breaker now: the page's last choice or the talk's collector, whether it is a
/// member of the thread now, and the page's row when it named one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BreakerNow {
    pub(crate) seat: String,
    pub(crate) member: bool,
    /// It has the flow's tool; without it no breakdown ever comes from it.
    pub(crate) can: bool,
    pub(crate) named: Option<BreakerRow>,
}

fn breaker_now(
    cx: &SplitCx<'_>,
    db: &FlowDb,
    project: &str,
) -> Result<Option<BreakerNow>, Refused> {
    breaker_of(db, cx.msgs, cx.store, project)
}

/// The project's breaker now, read with the message library (5.2.4's 組隊 is the breaker's too):
/// the one named, else the one that collects. Where that one has no tool of the flow (a talk opened
/// for the person to write the points), the first member of the talk that has.
pub(crate) fn breaker_of(
    db: &FlowDb,
    msgs: &MessageDb,
    store: &Store,
    project: &str,
) -> Result<Option<BreakerNow>, Refused> {
    let Some(talk) = db.talk(project).map_err(read_failed)? else {
        return Ok(None);
    };
    let named = db.breaker(project).map_err(read_failed)?;
    let seat = match &named {
        Some(b) => b.breaker.clone(),
        None => by_default(msgs, store, &talk),
    };
    let member = crate::threads::is_member_now(msgs, &talk.thread_id, &seat).unwrap_or(false);
    Ok(Some(BreakerNow {
        can: !cannot_work(store, id_of(&seat)),
        seat,
        member,
        named,
    }))
}

/// The id in a seat's key.
fn id_of(key: &str) -> &str {
    key.strip_prefix("seat:").unwrap_or(key)
}

/// Who breaks a draft down with nobody named for it ([`breaker_of`]); members not read: who
/// collects, as the read says it cannot.
fn by_default(msgs: &MessageDb, store: &Store, talk: &TalkRow) -> String {
    if !cannot_work(store, id_of(&talk.collector)) {
        return talk.collector.clone();
    }
    let all = crate::threads::seats_now(msgs, &talk.thread_id).unwrap_or_default();
    let works = |s: &&String| crate::dev_flow_brand::works_now(store, id_of(s));
    let first = all.iter().find(works);
    first.unwrap_or(&talk.collector).clone()
}

fn no_talk() -> Said {
    answer(
        StatusCode::NOT_FOUND,
        json!({ "code": "no_talk", "message": "this project has no talk yet; open it first" }),
    )
}

/// The breaker's fixed words (zh-TW, aibd's own; ids only, R32): what to read, what to hand in,
/// by the names the tool it has takes (`dev_flow_tool::DOS`), and the rules aibd does not check (第 3、5、6 條, 人看).
pub fn split_words(project: &str, draft_id: &str, version: i64) -> String {
    format!(
        "請拆這個專案的草稿：專案 {project},草稿第 {version} 版(id {draft_id})。\
         用工具 dev_flow:先 do=talk_read 讀草稿(每列的 point 就是那一列的 id)，\
         再 do=breakdown(就是 {BREAKDOWN_SUBMIT})一次交整棵樹：\
         總綱(outline)→ 大項目(major)→ 小項目(minor)→ 任務(task)。\
         每個小項目寫 from_rows(草稿列的 id)和 part(完成那句話的哪一部分);\
         一個任務要一個 AI 做得完;共用的底層單獨一項、標 shared_base;\
         有存檔的要有「重新打開還在」的怎麼試;怎麼試每項最多 3 行，多了會標太大;\
         沒拆的草稿列放進 rows_skipped 寫為什麼;要先有哪幾項寫在 needs。"
    )
}

/// The note of the latest confirmed draft to the breaker, if there is one to send: a project
/// with a talk, a locked latest draft and no claim yet.
fn split_note(cx: &SplitCx<'_>, db: &FlowDb, project: &str) -> Result<Option<Note>, Refused> {
    let drafts = db.drafts(project).map_err(read_failed)?;
    let Some(d) = drafts.last().filter(|d| d.lock.is_some()) else {
        return Ok(None);
    };
    let Some(b) = breaker_now(cx, db, project)? else {
        return Ok(None);
    };
    let Some(seat) = b.seat.strip_prefix("seat:") else {
        return Ok(None);
    };
    Ok(Some(Note {
        seat: seat.to_owned(),
        text: split_words(project, &d.id, d.version),
        key: format!("{SPLIT_KEY_PREFIX}{}", d.id),
    }))
}

/// After 確認草稿 (dev_flow_talk's page act, an answer 200): the breaker's fixed words, once a
/// draft (the send key is the draft's id, so a replayed confirm sends nothing new).
pub async fn draft_locked(st: &AppState, project: String) {
    let (store, msgs) = (st.store.clone(), st.messages.clone());
    let got = tokio::task::spawn_blocking(move || {
        let tell = RefCell::new(Vec::new());
        let cx = SplitCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            msgs: &msgs,
            window: &AibdWindow,
            keeper: None,
            tell: &tell,
        };
        let db = cx.db().ok()?;
        split_note(&cx, &db, &project).ok().flatten()
    })
    .await;
    if let Ok(Some(n)) = got {
        send_note(st, &n).await;
    }
}

/// A note of the breakdown, once under its key, in the flow's own voice. Not sent is logged:
/// what the act wrote stands all the same.
async fn send_note(st: &AppState, n: &Note) {
    match crate::seat_send::flow_send(st, &n.seat, &n.text, &n.key).await {
        Ok(s) => tracing::info!(seat = %n.seat, state = %s.state, again = s.again,
            "dev-flow: the breakdown's note sent"),
        Err(code) => {
            tracing::warn!(seat = %n.seat, code, "dev-flow: the breakdown's note not sent")
        }
    }
}

// ---- the bodies ----

/// `dev_flow_breakdown_submit`'s body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    draft_version: i64,
    items: Vec<ItemIn>,
    #[serde(default)]
    rows_skipped: Vec<SkipIn>,
    idem_key: String,
}

/// One item of a breakdown as the AI hands it in.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ItemIn {
    key: String,
    #[serde(default)]
    parent_key: Option<String>,
    level: String,
    name: String,
    #[serde(default)]
    from_rows: Vec<String>,
    #[serde(default)]
    part: Option<String>,
    #[serde(default)]
    how_to_test: Vec<String>,
    #[serde(default)]
    minutes: Option<i64>,
    #[serde(default)]
    shared_base: bool,
    #[serde(default)]
    needs: Vec<String>,
}

/// A row of the draft the AI did not break down, and why.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SkipIn {
    row: String,
    why: String,
}

/// `dev_flow_breakdown_ask`'s body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AskBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    idem_key: String,
}

/// `dev_flow_breaker_set`'s body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BreakerBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    seat: String,
    /// One not in the talk joins it first.
    #[serde(default)]
    join: bool,
    idem_key: String,
}

/// `dev_flow_how_to_test_confirm`'s body: the hash the page shows; `ticket` the window's on
/// the resend.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TestsBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    sha256: String,
    #[serde(default)]
    ticket: Option<String>,
    idem_key: String,
}

/// `dev_flow_item_defer`'s body: `running_ok` is the person's 確認 of a task a seat works now.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeferBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    #[serde(default)]
    reason: Option<String>,
    tree_rev: i64,
    #[serde(default)]
    running_ok: bool,
    #[serde(default)]
    running_seen: Option<Vec<Named>>,
    idem_key: String,
}

/// A task as the page's question named it (3.3.9): only held against what is worked now, word
/// for word; never kept, never logged.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    item: String,
    who: String,
    cell: String,
}

/// `dev_flow_item_skip`'s body: the item put aside at its own `rev`, and why.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SkipBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    rev: i64,
    why: String,
    idem_key: String,
}

/// `dev_flow_item_undefer`'s body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UndeferBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    tree_rev: i64,
    idem_key: String,
}

/// `dev_flow_item_needs_set`'s body: `active` false takes the 要先有 off.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NeedsBody {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    needs: String,
    #[serde(default = "yes")]
    active: bool,
    idem_key: String,
}

/// `dev_flow_breakdown_read`'s body: nothing is written, so no key.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TreeReadBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
}

/// The body read as a breakdown (a test's way to ask which keys it takes).
#[cfg(test)]
pub(crate) fn parsed(body: &Value) -> Result<(), Refused> {
    parse::<SubmitBody>(body, SUBMIT_TAKES).map(drop)
}

fn yes() -> bool {
    true
}

const SUBMIT_TAKES: &str = "type, project, draft_version, items (key, parent_key, level, name, \
                            from_rows, part, how_to_test, minutes, shared_base, needs), \
                            rows_skipped (row, why), idem_key";
const ASK_TAKES: &str = "type, project, idem_key";
const BREAKER_TAKES: &str = "type, project, seat, join, idem_key";
const TESTS_TAKES: &str = "type, item, sha256, ticket, idem_key";
const DEFER_TAKES: &str = "type, item, reason, tree_rev, running_ok, running_seen, idem_key";
const SKIP_TAKES: &str = "type, item, rev, why, idem_key";
const UNDEFER_TAKES: &str = "type, item, tree_rev, idem_key";
const NEEDS_TAKES: &str = "type, item, needs, active, idem_key";
const READ_TAKES: &str = "type, project";

// ---- 5.1.1: the tree checked ----

/// A breakdown aibd checked: its items in the order they are written (a parent before its
/// children, siblings in their order), the 要先有 as item ids, and what the breakdown row keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Checked {
    items: Vec<SplitItem>,
    needs: Vec<(String, String)>,
    tree_json: String,
    rows_skipped_json: String,
}

/// 400 `breakdown_invalid`: the item's place in `items`, its key and the rule it breaks.
fn off(index: usize, key: &str, rule: &str, message: &str) -> (StatusCode, Value) {
    (
        StatusCode::BAD_REQUEST,
        json!({
            "code": "breakdown_invalid",
            "message": message,
            "index": index,
            "key": key,
            "rule": rule,
        }),
    )
}

fn level_of(word: &str) -> Option<i64> {
    LEVELS.iter().find(|(w, _)| *w == word).map(|(_, l)| *l)
}

/// The keys above `key` (its parent, the parent's, …), by `parent_key`.
fn above(items: &[ItemIn], at: &HashMap<&str, usize>, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut now = at.get(key).and_then(|i| items[*i].parent_key.clone());
    while let Some(k) = now {
        if out.contains(&k) || out.len() > LEVELS.len() {
            break;
        }
        now = at
            .get(k.as_str())
            .and_then(|i| items[*i].parent_key.clone());
        out.push(k);
    }
    out
}

/// One item's own fields (第 6 節小項目第 1、4 條; 18992 r1 L2 limits).
fn check_item(
    i: usize,
    it: &ItemIn,
    level: i64,
    rows: &[String],
) -> Result<(), (StatusCode, Value)> {
    let k = it.key.as_str();
    if !line_ok(&it.name, NAME_MAX) {
        return Err(off(
            i,
            k,
            "name",
            "name is 1-200 characters, trimmed, one line",
        ));
    }
    match &it.part {
        Some(p) if !line_ok(p, NAME_MAX) => {
            return Err(off(
                i,
                k,
                "part",
                "part is 1-200 characters, trimmed, one line",
            ));
        }
        None if level == LEVEL_MINOR => {
            return Err(off(
                i,
                k,
                "part",
                "a minor item says which part of the rows it does",
            ));
        }
        _ => {}
    }
    if level == LEVEL_MINOR && it.from_rows.is_empty() {
        return Err(off(
            i,
            k,
            "from_rows",
            "a minor item names the draft rows it comes from",
        ));
    }
    if it.from_rows.iter().any(|r| !rows.contains(r)) {
        return Err(off(
            i,
            k,
            "from_rows_not_in_draft",
            "from_rows are rows of this draft version",
        ));
    }
    if it.how_to_test.len() > TEST_LINES_MAX {
        return Err(off(
            i,
            k,
            "how_to_test_lines",
            "how_to_test is at most 20 lines",
        ));
    }
    if it.how_to_test.iter().any(|l| !line_ok(l, TEST_LINE_MAX)) {
        return Err(off(
            i,
            k,
            "how_to_test_line",
            "a line of how_to_test is 1-300 characters, trimmed",
        ));
    }
    if it
        .minutes
        .is_some_and(|m| !(MINUTES_MIN..=MINUTES_MAX).contains(&m))
    {
        return Err(off(i, k, "minutes", "minutes is 1-6000"));
    }
    if it.needs.len() > NEEDS_MAX {
        return Err(off(i, k, "needs_count", "an item needs at most 20 others"));
    }
    Ok(())
}

/// The four layers' relations: one outline, each other item under an item of the layer above.
fn check_layers(
    items: &[ItemIn],
    at: &HashMap<&str, usize>,
) -> Result<Vec<i64>, (StatusCode, Value)> {
    let mut levels = Vec::with_capacity(items.len());
    let mut outlines = 0;
    for (i, it) in items.iter().enumerate() {
        let k = it.key.as_str();
        let Some(level) = level_of(&it.level) else {
            return Err(off(i, k, "level", "level is outline, major, minor or task"));
        };
        if level == LEVEL_OUTLINE {
            outlines += 1;
            if outlines > 1 {
                return Err(off(i, k, "outline_one", "a breakdown has one outline"));
            }
            if it.parent_key.is_some() {
                return Err(off(i, k, "parent", "the outline is under nothing"));
            }
        } else {
            let Some(p) = it.parent_key.as_deref().and_then(|p| at.get(p)) else {
                return Err(off(
                    i,
                    k,
                    "parent",
                    "parent_key is the key of an item handed in",
                ));
            };
            if level_of(&items[*p].level) != Some(level - 1) {
                return Err(off(
                    i,
                    k,
                    "parent_level",
                    "a major is under the outline, a minor under a major, a task under a minor",
                ));
            }
        }
        levels.push(level);
    }
    if outlines == 0 {
        return Err(off(0, "", "outline_one", "a breakdown has one outline"));
    }
    Ok(levels)
}

/// 要先有 (r3): keys of the tree, never the item itself or one above or under it, never a
/// round (400 `needs_cycle` with it).
fn check_needs(items: &[ItemIn], at: &HashMap<&str, usize>) -> Result<(), (StatusCode, Value)> {
    let mut edges: Vec<(String, String)> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let k = it.key.as_str();
        let up = above(items, at, k);
        for n in &it.needs {
            if !at.contains_key(n.as_str()) {
                return Err(off(
                    i,
                    k,
                    "needs_unknown",
                    "needs are keys of items handed in",
                ));
            }
            if n == &it.key {
                return Err(off(i, k, "needs_self", "an item does not need itself"));
            }
            if up.contains(n) || above(items, at, n).iter().any(|a| a == k) {
                return Err(off(
                    i,
                    k,
                    "needs_related",
                    "an item does not need one above or under it",
                ));
            }
            edges.push((it.key.clone(), n.clone()));
        }
    }
    let tree: Vec<(String, Option<String>)> = items
        .iter()
        .map(|i| (i.key.clone(), i.parent_key.clone()))
        .collect();
    if let Some(round) = needs_round(&tree, &edges) {
        return Err((
            StatusCode::BAD_REQUEST,
            json!({
                "code": "needs_cycle",
                "message": "these needs go round; take one off",
                "round": round,
            }),
        ));
    }
    Ok(())
}

/// aeb5c r1 M2: every row of the draft is named by a minor item's `from_rows` or explained in
/// `rows_skipped`; else 400 `row_dropped` with those rows.
fn check_rows(
    items: &[ItemIn],
    levels: &[i64],
    skipped: &[SkipIn],
    rows: &[String],
) -> Result<(), (StatusCode, Value)> {
    let mut said: BTreeSet<&str> = BTreeSet::new();
    for (i, s) in skipped.iter().enumerate() {
        if !rows.contains(&s.row) {
            return Err(off(
                i,
                &s.row,
                "rows_skipped_row",
                "rows_skipped names rows of this draft version",
            ));
        }
        if !said.insert(s.row.as_str()) {
            return Err(off(
                i,
                &s.row,
                "rows_skipped_twice",
                "a row is skipped once",
            ));
        }
        if !line_ok(&s.why, REASON_MAX) {
            return Err(off(
                i,
                &s.row,
                "rows_skipped_why",
                "why is 1-200 characters, trimmed",
            ));
        }
    }
    let named: BTreeSet<&str> = items
        .iter()
        .zip(levels)
        .filter(|(_, l)| **l == LEVEL_MINOR)
        .flat_map(|(it, _)| it.from_rows.iter().map(String::as_str))
        .collect();
    let dropped: Vec<&String> = rows
        .iter()
        .filter(|r| !named.contains(r.as_str()) && !said.contains(r.as_str()))
        .collect();
    if !dropped.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            json!({
                "code": "row_dropped",
                "message": "each row of the draft is in a minor item's from_rows or rows_skipped",
                "rows": dropped,
            }),
        ));
    }
    Ok(())
}

/// The breakdown aibd checks before anything is written (做法 r3 §1; aeb5c r1 M2; 18992 r1 L2):
/// the limits, the four layers, the keys, the rows of this draft version, 要先有; the items get
/// ids `<base>-<n>` (n their place as handed in) and are ordered with `shared_base` first among
/// their siblings (`order_hint` says where that moved the AI's order).
fn check_tree(
    items: &[ItemIn],
    skipped: &[SkipIn],
    rows: &[String],
    base: &str,
) -> Result<Checked, (StatusCode, Value)> {
    if items.is_empty() || items.len() > ITEMS_MAX {
        return Err(off(0, "", "items", "a breakdown is 1-500 items"));
    }
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        if !id_ok(&it.key) {
            return Err(off(
                i,
                &it.key,
                "key",
                "a key is 1-64 letters, digits, _ or -",
            ));
        }
        if at.insert(it.key.as_str(), i).is_some() {
            return Err(off(i, &it.key, "key_twice", "each key is handed in once"));
        }
    }
    let levels = check_layers(items, &at)?;
    for (i, it) in items.iter().enumerate() {
        check_item(i, it, levels[i], rows)?;
    }
    check_needs(items, &at)?;
    check_rows(items, &levels, skipped, rows)?;
    let id_of = |i: usize| made_id(base, i + 1);
    // siblings by parent, as handed in; shared_base first (第 5 條), the rest as they came
    let mut kids: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        let parent = it.parent_key.as_deref().and_then(|p| at.get(p).copied());
        kids.entry(parent).or_default().push(i);
    }
    let mut hints: Vec<Value> = Vec::new();
    for (parent, list) in &mut kids {
        let given: Vec<usize> = list.clone();
        list.sort_by_key(|i| !items[*i].shared_base);
        if *list != given {
            let keys = |l: &[usize]| l.iter().map(|i| items[*i].key.clone()).collect::<Vec<_>>();
            hints.push(json!({
                "parent_key": parent.as_ref().map(|p| items[*p].key.clone()),
                "given": keys(&given),
                "kept": keys(list.as_slice()),
            }));
        }
    }
    // a parent before its children: the outline, then each list under it, depth first
    let mut order: Vec<usize> = Vec::with_capacity(items.len());
    let mut stack: Vec<usize> = kids.get(&None).cloned().unwrap_or_default();
    stack.reverse();
    while let Some(i) = stack.pop() {
        order.push(i);
        if let Some(list) = kids.get(&Some(i)) {
            stack.extend(list.iter().rev());
        }
    }
    let out: Vec<SplitItem> = order
        .iter()
        .map(|&i| {
            let it = &items[i];
            SplitItem {
                id: id_of(i),
                key: it.key.clone(),
                parent: it
                    .parent_key
                    .as_deref()
                    .and_then(|p| at.get(p))
                    .map(|p| id_of(*p)),
                level: levels[i],
                name: it.name.clone(),
                how_to_test: it.how_to_test.join("\n"),
                est_min: it.minutes,
                too_big: it.how_to_test.len() > TOO_BIG_LINES,
            }
        })
        .collect();
    let needs: Vec<(String, String)> = items
        .iter()
        .enumerate()
        .flat_map(|(i, it)| {
            it.needs
                .iter()
                .filter_map(|n| at.get(n.as_str()).map(|j| (id_of(i), id_of(*j))))
                .collect::<Vec<_>>()
        })
        .collect();
    let kept_items: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            json!({
                "key": it.key,
                "id": id_of(i),
                "from_rows": it.from_rows,
                "part": it.part,
                "shared_base": it.shared_base,
                "needs": it.needs,
            })
        })
        .collect();
    let skipped_json: Vec<Value> = skipped
        .iter()
        .map(|s| json!({ "row": s.row, "why": s.why }))
        .collect();
    Ok(Checked {
        items: out,
        needs,
        tree_json: json!({ "items": kept_items, "order_hint": hints }).to_string(),
        rows_skipped_json: Value::Array(skipped_json).to_string(),
    })
}

/// The rows of draft `version`, if it is the project's latest and confirmed: 404
/// `draft_not_found`, 409 `draft_changed` (not the latest) or `draft_not_confirmed` else.
fn draft_rows_of(
    db: &FlowDb,
    project: &str,
    version: i64,
) -> Result<Result<Vec<String>, Said>, Refused> {
    let drafts = db.drafts(project).map_err(read_failed)?;
    let Some(d) = drafts.iter().find(|d| d.version == version) else {
        return Ok(Err(answer(
            StatusCode::NOT_FOUND,
            json!({ "code": "draft_not_found", "message": "no such draft version" }),
        )));
    };
    if drafts.last().map(|l| l.version) != Some(version) {
        return Ok(Err(answer(
            StatusCode::CONFLICT,
            json!({
                "code": "draft_changed",
                "message": "this is not the latest draft; read it again",
            }),
        )));
    }
    if d.lock.is_none() {
        return Ok(Err(answer(
            StatusCode::CONFLICT,
            json!({
                "code": "draft_not_confirmed",
                "message": "a draft is broken down once the person confirmed it",
            }),
        )));
    }
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(&d.rows_json) else {
        return Err(Refused::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "draft_unreadable",
            "this draft's rows could not be read; nothing is written",
        ));
    };
    Ok(Ok(rows
        .iter()
        .filter_map(|r| r["point"].as_str().map(str::to_owned))
        .collect()))
}

fn order_hint_of(tree_json: &str) -> Value {
    serde_json::from_str::<Value>(tree_json)
        .map(|v| v["order_hint"].clone())
        .unwrap_or(Value::Null)
}

fn breakdown_said(b: &BreakdownRow) -> Value {
    json!({
        "breakdown": {
            "id": b.id,
            "project": b.project,
            "version": b.version,
            "draft_version": b.draft_version,
            "who": b.who,
            "at": b.at,
        },
        "order_hint": order_hint_of(&b.tree_json),
    })
}

fn breakdown_done(b: &BreakdownRow) -> String {
    kept_text(StatusCode::OK, &breakdown_said(b))
}

/// `dev_flow_breakdown_submit` from the breaker's token (`seat` the token's).
fn submit_answer(cx: &SplitCx<'_>, seat: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: SubmitBody = parse(body, SUBMIT_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) || b.draft_version < 1 {
        return Err(bad(
            "invalid_request",
            "project is an id, draft_version 1 or more",
        ));
    }
    let who = format!("seat:{seat}");
    let key = key_of(&who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    // the breaker, a member of the thread now (18992 r1 N1), before anything of the tree
    let Some(breaker) = breaker_now(cx, &db, &b.project)? else {
        return Err(not_breaker());
    };
    if breaker.seat != who || !breaker.member {
        return Err(not_breaker());
    }
    let rows = match draft_rows_of(&db, &b.project, b.draft_version)? {
        Ok(rows) => rows,
        Err(said) => return said,
    };
    let c = match check_tree(&b.items, &b.rows_skipped, &rows, &fresh.id) {
        Ok(c) => c,
        Err((status, v)) => return answer(status, v),
    };
    let nb = NewBreakdown {
        id: fresh.id,
        project: b.project,
        draft_version: b.draft_version,
        breaker_row: breaker.named.map(|n| n.id),
        tree_json: c.tree_json,
        rows_skipped_json: c.rows_skipped_json,
        who,
        at: fresh.now,
        items: c.items,
        needs: c.needs,
    };
    #[cfg(test)]
    between();
    let w = db
        .submit_breakdown(nb, key, kept, sha256_hex, breakdown_done)
        .map_err(read_failed)?;
    if let Wrote::New(row) = &w {
        journal_new(&db, cx.store, FlowTable::Breakdowns, &row.id);
    }
    wrote(w, |row| breakdown_said(&row))
}

/// 重拆 (the page): the breaker's fixed words of the latest confirmed draft, again. Nothing is
/// written; the note's key is this request's, so the same request sends it once.
fn ask_answer(cx: &SplitCx<'_>, who: &str, body: &Value) -> Said {
    let db = cx.db()?;
    let b: AskBody = parse(body, ASK_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    if db.project(&b.project).map_err(read_failed)?.is_none() {
        return refused_as(FlowRefused::ProjectMissing);
    }
    if db
        .split_view(&b.project)
        .map_err(read_failed)?
        .is_some_and(|v| v.started)
    {
        return refused_as(FlowRefused::AlreadyStarted);
    }
    let Some(breaker) = breaker_now(cx, &db, &b.project)? else {
        return no_talk();
    };
    let Some(mut n) = split_note(cx, &db, &b.project)? else {
        return answer(
            StatusCode::CONFLICT,
            json!({
                "code": "draft_not_confirmed",
                "message": "the latest draft is not confirmed yet",
            }),
        );
    };
    let once = sha256_hex(&format!("{who}\n{}", b.idem_key));
    n.key = format!("{}:{}", n.key, once.get(..16).unwrap_or(&once));
    let seat = breaker.seat.clone();
    cx.tell(n);
    answer(
        StatusCode::OK,
        json!({ "asked": { "seat": seat, "member": breaker.member } }),
    )
}

/// The latest confirmed draft of `project`, where what is broken down is an older one and nobody
/// claimed yet: its items are not worked, the breaker breaks the new draft down first. Once a
/// task is claimed no breakdown is taken any more, and the one there is goes on.
pub(crate) fn outdated(db: &FlowDb, project: &str) -> aib_store::Result<Option<i64>> {
    let made = db.split_view(project)?.and_then(|v| v.breakdown);
    let Some(made) = made.map(|b| b.draft_version) else {
        return Ok(None);
    };
    let drafts = db.drafts(project)?;
    let locked = drafts.iter().filter(|d| d.lock.is_some());
    let last = locked.map(|d| d.version).max().filter(|v| *v > made);
    Ok(match last {
        Some(v) if !db.started(project)? => Some(v),
        _ => None,
    })
}

/// Whether the latest draft is confirmed and not broken down yet, with no task claimed: the
/// breaker's turn.
fn to_break(db: &FlowDb, project: &str) -> Result<bool, Refused> {
    let drafts = db.drafts(project).map_err(read_failed)?;
    if drafts.last().is_none_or(|d| d.lock.is_none()) {
        return Ok(false);
    }
    let made = db.split_view(project).map_err(read_failed)?;
    if made.is_some_and(|v| v.breakdown.is_none()) {
        return Ok(true);
    }
    Ok(outdated(db, project).map_err(read_failed)?.is_some())
}

/// 409 `breakdown_outdated` for what would begin work on a breakdown of an older draft
/// ([`outdated`]): no finger is asked for it and nobody is set to it.
pub(crate) fn not_outdated(db: &FlowDb, project: &str) -> Result<(), Refused> {
    match outdated(db, project).map_err(read_failed)? {
        None => Ok(()),
        Some(_) => Err(Refused::new(
            StatusCode::CONFLICT,
            BREAKDOWN_OUTDATED,
            "a newer draft is confirmed and this breakdown is of the one before: the breaker \
             breaks the new one down first",
        )),
    }
}

fn breaker_json(b: &BreakerRow) -> Value {
    json!({ "seat": b.breaker, "set_by": b.set_by, "at": b.at })
}

fn breaker_done(b: &BreakerRow) -> String {
    kept_text(StatusCode::OK, &json!({ "breaker": breaker_json(b) }))
}

/// `dev_flow_breaker_set` (the page): a member of the thread now only (18992 r1 N1), or one the
/// person lets join it in the same press (`join`).
fn breaker_answer(cx: &SplitCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: BreakerBody = parse(body, BREAKER_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) || !seat_ok(&b.seat) {
        return Err(bad("invalid_request", "project is an id, seat a seat's id"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(talk) = db.talk(&b.project).map_err(read_failed)? else {
        return no_talk();
    };
    let breaker = format!("seat:{}", b.seat);
    // first: one that could not hand the breakdown in is not let into the talk for it
    if cannot_work(cx.store, &b.seat) {
        return Err(bad(
            "breaker_cannot_break",
            "a seat opened so has no tool to hand a breakdown in with; name one that has",
        ));
    }
    if b.join {
        crate::dev_flow_talk::join(cx.store, cx.msgs, &talk.thread_id, &b.seat, &fresh.now)?;
    }
    if !cx.member_now(&talk.thread_id, &breaker) {
        return Err(bad(
            "breaker_not_member",
            "the breaker is a member of the project's thread",
        ));
    }
    let project = b.project.clone();
    let row = BreakerRow {
        id: fresh.id,
        project: b.project,
        breaker,
        set_by: who.to_owned(),
        at: fresh.now,
    };
    let w = db
        .set_breaker(row, key, kept, breaker_done)
        .map_err(read_failed)?;
    // the draft waits to be broken down: the one named now is told, as at 確認草稿
    if let (Wrote::New(row), true) = (&w, to_break(&db, &project)?) {
        if let Some(mut n) = split_note(cx, &db, &project)? {
            n.key = format!("{}:{}", n.key, row.id);
            cx.tell(n);
        }
    }
    wrote(w, |b| json!({ "breaker": breaker_json(&b) }))
}

// ---- 5.1.1 第 2 條: 確認怎麼試 ----

/// The 怎麼試's hash the window binds: of the item's 怎麼試 as kept.
pub fn tests_sha(item: &ItemRow) -> String {
    sha256_hex(&item.how_to_test)
}

/// The window's object: the fixed words and the 怎麼試's first 8 characters, then the item's
/// name cleaned and cut to [`TESTS_NAME_SHOWN`].
pub fn tests_object(name: &str, sha: &str) -> String {
    let names = crate::owner_ok::object_shown(name);
    let sha8 = sha.get(..8).unwrap_or(sha);
    let tests = format!("怎麼試 {sha8}");
    crate::owner_ok::fixed_then_cut(&[TESTS_WORDS, &tests], &names, TESTS_NAME_SHOWN)
}

/// What the owner approves for 確認怎麼試, made by aibd from the file: the item and its 怎麼試's
/// whole SHA-256. Never a word of the page's.
fn tests_params(item: &str, sha: &str) -> Vec<u8> {
    let p = json!({ "item": item, "how_to_test_sha256": sha });
    serde_json::to_vec(&p).unwrap_or_default()
}

fn tests_ask(item: &ItemRow, sha: &str, by: &str) -> Ask {
    Ask {
        category: Category::ProjectRuling,
        operation: OP_TESTS_CONFIRM,
        resource: tests_object(&item.name, sha),
        params: tests_params(&item.id, sha),
        by: by.to_owned(),
    }
}

/// The body's hash without `ticket`: the send with the ticket is the same request.
fn sha_without_ticket(body: &Value) -> String {
    let mut b = body.clone();
    if let Some(o) = b.as_object_mut() {
        o.remove("ticket");
    }
    body_sha(&b)
}

/// A window's end other than approved (each of the moment: nothing kept under the key).
fn window_end(said: &WindowSaid, ask: &Ask, sha: &str) -> (StatusCode, Value) {
    let refused = |status: StatusCode, code: &str, message: &str| {
        (status, json!({ "code": code, "message": message }))
    };
    match said {
        WindowSaid::Asked(t) => (StatusCode::ACCEPTED, asked_body(t, ask, sha)),
        WindowSaid::Pending(t) => (StatusCode::ACCEPTED, asked_body(t, ask, sha)),
        WindowSaid::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["code"] = json!(why);
            (StatusCode::FORBIDDEN, v)
        }
        WindowSaid::Denied => refused(
            StatusCode::FORBIDDEN,
            "denied",
            "the owner said no; nothing changed",
        ),
        WindowSaid::Expired => refused(
            StatusCode::FORBIDDEN,
            "expired",
            "the ticket is out of time or not this page's; press again",
        ),
        WindowSaid::ContentChanged => refusal_of(&FlowRefused::TestsChanged),
        WindowSaid::Approved => refused(StatusCode::OK, "approved", "approved"),
    }
}

fn mark_json(m: &ItemMark) -> Value {
    json!({ "item": m.item, "sha256": m.value, "at": m.at })
}

fn mark_done(m: &ItemMark) -> String {
    kept_text(StatusCode::OK, &json!({ "locked": mark_json(m) }))
}

/// The last 怎麼試 lock of `item` in `marks`, if any.
fn lock_of<'a>(marks: &'a [ItemMark], item: &str) -> Option<&'a ItemMark> {
    marks
        .iter()
        .rev()
        .find(|m| m.item == item && m.kind == MARK_TESTS_LOCKED)
}

/// The small items of `v`'s breakdown whose 怎麼試 the person has not confirmed, in the order of
/// the items; one with none written has nothing to confirm.
pub(crate) fn tests_unconfirmed(v: &SplitView) -> Vec<&str> {
    let layers = Layers::of(&v.items, &v.broken);
    let confirmed = |i: &ItemRow| lock_of(&v.marks, &i.id).is_some_and(|m| m.value == tests_sha(i));
    let minors = v.items.iter().filter(|i| layers.is_split_minor(i));
    let left = minors.filter(|i| !i.how_to_test.trim().is_empty() && !confirmed(i));
    left.map(|i| i.id.as_str()).collect()
}

/// `dev_flow_how_to_test_confirm` (the page): a minor item of the tree now; the window shows
/// the fixed words and the 怎麼試's 8 characters and binds the item and the whole hash. The same
/// 怎麼試 locked already is 200 `already` with no window.
fn tests_answer(cx: &SplitCx<'_>, key_who: &str, by: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: TestsBody = parse(body, TESTS_TAKES)?;
    check_idem(&b.idem_key)?;
    let sha_ok = b.sha256.len() == 64 && b.sha256.bytes().all(|c| c.is_ascii_hexdigit());
    let ticket_bad = matches!(&b.ticket, Some(t) if !crate::owner_ok::ticket_ok(t));
    if !id_ok(&b.item) || !sha_ok || ticket_bad {
        return Err(bad(
            "invalid_request",
            "item is an id, sha256 64 hex, ticket a ticket",
        ));
    }
    let key = key_of(key_who, b.idem_key, sha_without_ticket(body), &fresh.now);
    // the same key answered before: that answer, and no window (a 202 is never kept)
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(item) = db.item(&b.item).map_err(read_failed)? else {
        return refused_as(FlowRefused::ItemMissing);
    };
    let tree = current_tree(&db, &item.project).map_err(read_failed)?;
    let minor = |t: &Tree| Layers::of(&t.items, &t.broken).is_split_minor(&item);
    if !tree.as_ref().is_some_and(minor) {
        return Err(bad(
            "not_minor",
            "怎麼試 is confirmed on a minor item (小項目)",
        ));
    }
    // afb95 REVIEW ef01b0ff7 N1: an older breakdown's item opens no window
    let in_tree = tree.is_some_and(|t| t.items.iter().any(|i| i.id == item.id));
    if !in_tree {
        return refused_as(FlowRefused::NotCurrent);
    }
    not_outdated(&db, &item.project)?;
    let sha = tests_sha(&item);
    if sha != b.sha256 {
        return refused_as(FlowRefused::TestsChanged);
    }
    let marks = db
        .split_view(&item.project)
        .map_err(read_failed)?
        .map(|v| v.marks)
        .unwrap_or_default();
    if let Some(m) = lock_of(&marks, &item.id).filter(|m| m.value == sha) {
        return answer(
            StatusCode::OK,
            json!({ "locked": mark_json(m), "already": true }),
        );
    }
    let ask = tests_ask(&item, &sha, by);
    let said = window_said(cx.window, b.ticket.as_deref(), &ask);
    if said != WindowSaid::Approved {
        let (status, v) = window_end(&said, &ask, &sha);
        return answer(status, v);
    }
    let l = TestsLock {
        id: fresh.id,
        item: item.id,
        how_to_test: item.how_to_test,
        sha256: sha,
    };
    let w = db
        .lock_tests(l, key, kept, mark_done)
        .map_err(read_failed)?;
    wrote(w, |m| json!({ "locked": mark_json(&m) }))
}

// ---- 5.1.3: 先不做 and 加回來 ----

/// A task a seat works now: its span, the seat, the cell and 第 N 格.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Running {
    pub(crate) item: String,
    pub(crate) span: String,
    pub(crate) who: String,
    pub(crate) cell: String,
    pub(crate) n: usize,
}

impl Running {
    fn json(&self) -> Value {
        json!({ "item": self.item, "who": self.who, "cell": self.cell, "n": self.n })
    }
}

/// A task worked now as the question names it: its cell by its kind too, and by the name the
/// person gave it (18992 on 780960807 N1).
fn running_json(db: &FlowDb, r: &Running) -> Result<Value, Refused> {
    let mut v = r.json();
    let at = crate::dev_flow_card::standing(db, &r.item).map_err(read_failed)?;
    if let Some(at) = at.filter(|at| at.get("cell") == v.get("cell")) {
        for k in ["kind", "name"] {
            if let Some(x) = at.get(k) {
                v[k] = x.clone();
            }
        }
    }
    Ok(v)
}

/// 第 N 格 of `cell` (0: not one of the task's cells).
pub fn cell_n(cell: &str) -> usize {
    CELLS.iter().position(|c| *c == cell).map_or(0, |p| p + 1)
}

/// `item` and every item under it in the tree now.
fn under(tree: &Tree, item: &str) -> Vec<String> {
    let mut out = vec![item.to_owned()];
    let mut i = 0;
    while i < out.len() {
        let at = out[i].clone();
        for it in tree
            .items
            .iter()
            .filter(|x| x.parent.as_deref() == Some(at.as_str()))
        {
            if !out.contains(&it.id) {
                out.push(it.id.clone());
            }
        }
        i += 1;
    }
    out
}

/// The tasks under `item` (it too) a seat works now, and the run of every item under it (the
/// 先不做's own write refuses a span of one opened since, 18992 REVIEW 5.1 碼 L1).
fn running_under(db: &FlowDb, item: &ItemRow) -> Result<(Vec<Running>, Vec<String>), Refused> {
    let Some(tree) = current_tree(db, &item.project).map_err(read_failed)? else {
        return Ok((Vec::new(), Vec::new()));
    };
    let runs: Vec<String> = under(&tree, &item.id)
        .iter()
        .map(|id| format!("{}{id}", crate::dev_flow_api::RUN_PREFIX))
        .collect();
    let open = db.open_spans().map_err(read_failed)?;
    let running: Vec<Running> = open
        .into_iter()
        .filter(|s| runs.contains(&s.run))
        .map(|s| Running {
            item: s
                .run
                .strip_prefix(crate::dev_flow_api::RUN_PREFIX)
                .unwrap_or(&s.run)
                .to_owned(),
            span: s.id,
            n: cell_n(&s.cell),
            who: s.who,
            cell: s.cell,
        })
        .collect();
    Ok((running, runs))
}

fn defer_json(d: &DeferRow) -> Value {
    json!({
        "id": d.id,
        "item": d.item,
        "action": d.action,
        "reason": d.reason,
        "parent": d.parent,
        "position": d.position,
        "who": d.who,
        "at": d.at,
    })
}

fn defers_said(rows: &[DeferRow], also: (&str, &Value)) -> Value {
    let rows: Vec<Value> = rows.iter().map(defer_json).collect();
    let mut v = json!({ "defers": rows });
    v[also.0] = also.1.clone();
    v
}

/// The 請停 to a seat whose task was put aside (aeb5c r1 M1, as 3.4's urgent stop: not a hard
/// stop; the work folder and branch stay).
pub fn stop_words(item: &str, cell: &str) -> String {
    format!(
        "請停：任務 {item} 先不做了，你正在做「{cell}」。停在下一個能停的地方，\
         工作夾和分支照留，不要刪。加回來時會再通知你，回到同一格接著做。"
    )
}

/// A cell as the 請停 names it: the name the person gave it, else the built-in word, else its
/// key (3.3.9, aeb5c r1 L4). `v`: [`running_json`]'s.
fn cell_said(v: &Value) -> String {
    if let Some(own) = v["name"].as_str() {
        return own.to_owned();
    }
    let key = v["kind"].as_str().or(v["cell"].as_str());
    let key = key.unwrap_or_default();
    let zh = Lang::parse(AI_LANG_DEFAULT);
    let said = zh.and_then(|l| word(&format!("ui.devflow.cell.{key}"), l));
    said.unwrap_or(key).to_owned()
}

/// 409 `item_running`: the tasks worked now; nothing written.
fn still_running(shown: &[Value]) -> Said {
    answer(
        StatusCode::CONFLICT,
        json!({
            "code": "item_running",
            "message": "a seat works this task now; confirm to stop it and put it aside",
            "running": shown,
        }),
    )
}

/// 3.3.9: whether a task worked now is not among those the question named, by the task, the
/// seat and the cell; each such one is marked `new` in `shown`.
fn not_named(running: &[Running], named: &[Named], shown: &mut [Value]) -> bool {
    let named: BTreeSet<(&str, &str, &str)> = named
        .iter()
        .map(|n| (n.item.as_str(), n.who.as_str(), n.cell.as_str()))
        .collect();
    let mut any = false;
    for (r, v) in running.iter().zip(shown) {
        if !named.contains(&(r.item.as_str(), r.who.as_str(), r.cell.as_str())) {
            v["new"] = json!(true);
            any = true;
        }
    }
    any
}

/// `dev_flow_item_defer` (the page). A task a seat works now is 409 `item_running` with its
/// cells until the page sends `running_ok` (the person's 確認) with what the question named
/// ([`not_named`]; a page opened before 3.3.9 names nothing); then its spans end as
/// [`INTERRUPTED`] in the 先不做's own transaction (18992 r1 L3), and once that committed the
/// seat gets 請停.
fn defer_answer(cx: &SplitCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: DeferBody = parse(body, DEFER_TAKES)?;
    check_idem(&b.idem_key)?;
    let reason = b.reason.as_deref().map(str::trim).filter(|r| !r.is_empty());
    if !id_ok(&b.item) || reason.is_some_and(|r| !line_ok(r, REASON_MAX)) {
        return Err(bad(
            "invalid_request",
            "item is an id, reason 0-200 characters on one line",
        ));
    }
    if b.running_seen.is_some() && !b.running_ok {
        return Err(bad(
            "invalid_request",
            "running_seen goes with running_ok only",
        ));
    }
    let asked = PutAside {
        item: b.item,
        reason: reason.map(str::to_owned),
        at: DeferAt::Tree(b.tree_rev),
        running_ok: b.running_ok,
        named: b.running_seen,
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    put_aside(cx, &db, who, asked, key, fresh.id)
}

/// `dev_flow_item_skip` (3.3.8): what a page opened before it still sends. It is a 先不做 as the
/// other: the item's own rev is checked in its write, its reason is needed, and it has no way to
/// say `running_ok`, so a task worked now stays 409 `item_running`.
fn skip_answer(cx: &SplitCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: SkipBody = parse(body, SKIP_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    if !line_ok(&b.why, REASON_MAX) {
        return Err(bad(
            "why",
            "why is 1-200 characters, trimmed, no control characters",
        ));
    }
    let asked = PutAside {
        item: b.item,
        reason: Some(b.why),
        at: DeferAt::Item(b.rev),
        running_ok: false,
        named: None,
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    put_aside(cx, &db, who, asked, key, fresh.id)
}

/// A 先不做 as either act asks it.
struct PutAside {
    item: String,
    reason: Option<String>,
    at: DeferAt,
    running_ok: bool,
    /// What the question named; None: a page opened before 3.3.9.
    named: Option<Vec<Named>>,
}

/// The one 先不做 (3.3.8): `id` the first row's.
fn put_aside(
    cx: &SplitCx<'_>,
    db: &FlowDb,
    who: &str,
    b: PutAside,
    key: ReqKey,
    id: String,
) -> Said {
    if let Some(first) = seen(db, &key)? {
        return first;
    }
    let Some(item) = db.item(&b.item).map_err(read_failed)? else {
        return refused_as(FlowRefused::ItemMissing);
    };
    let (running, runs) = running_under(db, &item)?;
    let mut shown: Vec<Value> = Vec::with_capacity(running.len());
    for r in &running {
        shown.push(running_json(db, r)?);
    }
    if !running.is_empty() && !b.running_ok {
        return still_running(&shown);
    }
    let named = b.named.as_deref();
    if named.is_some_and(|n| not_named(&running, n, &mut shown)) {
        return still_running(&shown);
    }
    #[cfg(test)]
    before_plan();
    let planned = if running.is_empty() {
        None
    } else {
        let Some(k) = cx.keeper.as_ref() else {
            return Err(Refused::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "dev_flow_unavailable",
                "the spans' keeper is not running; a task worked now is not put aside",
            ));
        };
        let spans: Vec<String> = running.iter().map(|r| r.span.clone()).collect();
        let p = k
            .plan_end(&spans, Some(INTERRUPTED.to_owned()))
            .map_err(|_| not_finished())?;
        Some(p)
    };
    // one that ended by itself since the read is not stopped, nor told to (afb95 3.3.9 r3 N1)
    let ends = |r: &Running| {
        let p = planned.as_ref();
        p.is_some_and(|p| p.close.iter().any(|c| c.id == r.span))
    };
    let (running, shown): (Vec<Running>, Vec<Value>) = running
        .into_iter()
        .zip(shown)
        .filter(|(r, _)| ends(r))
        .unzip();
    let cells: Vec<String> = shown.iter().map(cell_said).collect();
    // 18992 r1 L3: the places these tasks hold in a 3.4 queue go in the 先不做's own write
    let tasks: BTreeSet<String> = runs
        .iter()
        .filter_map(|r| r.strip_prefix(crate::dev_flow_api::RUN_PREFIX))
        .map(str::to_owned)
        .collect();
    let d = DeferAct {
        id,
        item: item.id,
        reason: b.reason,
        at: b.at,
        who: who.to_owned(),
        close: planned
            .as_ref()
            .map(|p| p.close.clone())
            .unwrap_or_default(),
        runs,
    };
    let stopped = Value::Array(shown);
    let kept_stopped = stopped.clone();
    let done = move |rows: &[DeferRow]| {
        kept_text(
            StatusCode::OK,
            &defers_said(rows, ("stopped", &kept_stopped)),
        )
    };
    let released: Arc<std::sync::Mutex<Vec<QueueRow>>> = Arc::default();
    let kept_released = released.clone();
    let at_ms = crate::dev_flow_resource::wall_now();
    let release = move |queue: &[QueueRow]| {
        let out = crate::dev_flow_queue::released_for(queue, &tasks, at_ms);
        let mut seen = kept_released.lock().unwrap_or_else(PoisonError::into_inner);
        seen.clone_from(&out);
        out
    };
    #[cfg(test)]
    between();
    let w = db
        .defer_item(d, key, kept, done, release)
        .map_err(read_failed)?;
    if let Wrote::New(rows) = &w {
        if let (Some(k), Some(p)) = (cx.keeper.as_ref(), planned.as_ref()) {
            k.planned_written(p);
        }
        let mut seen = released.lock().unwrap_or_else(PoisonError::into_inner);
        let gone = std::mem::take(&mut *seen);
        drop(seen);
        crate::dev_flow_queue::deferred_released(gone);
        let first = rows.first().map(|r| r.id.clone()).unwrap_or_default();
        for (r, cell) in running.iter().zip(&cells) {
            let Some(seat) = r.who.strip_prefix("seat:") else {
                continue;
            };
            cx.tell(Note {
                seat: seat.to_owned(),
                text: stop_words(&r.item, cell),
                key: format!("{STOP_KEY_PREFIX}{first}:{}", r.span),
            });
        }
    }
    wrote(w, |rows| defers_said(&rows, ("stopped", &stopped)))
}

/// A task's span the 先不做 ended, opened again in the same cell if the task is still there and
/// the seat works nothing else now (加回來 回到原本那一格, aeb5c r1 M1): the seat and its cell.
fn resume(db: &FlowDb, keeper: &Arc<Keeper>, item: &str) -> Option<Running> {
    let run = format!("{}{item}", crate::dev_flow_api::RUN_PREFIX);
    let last = db.spans_of(&run).ok()?.pop()?;
    if last.end_at.is_none() || last.result.as_deref() != Some(INTERRUPTED) {
        return None;
    }
    let cell_now = db.last_step(item).ok()?.map(|s| s.to_cell);
    if cell_now.as_deref().unwrap_or(CLAIM) != last.cell {
        return None;
    }
    // a seat at another task meanwhile keeps it: its span is not ended for this one
    if db.open_spans().ok()?.iter().any(|r| r.who == last.who) {
        return None;
    }
    let at = SpanAt {
        run,
        cell: last.cell.clone(),
        who: last.who.clone(),
    };
    match keeper.open(&at, SpanKind::Work) {
        Ok(SpanWrite::Done) => Some(Running {
            item: item.to_owned(),
            span: String::new(),
            n: cell_n(&last.cell),
            who: last.who,
            cell: last.cell,
        }),
        _ => None,
    }
}

/// The tasks 加回來 may open again: every item under each item brought back, in the tree now,
/// that is not put aside still, itself or above (18992 REVIEW 5.1 碼 M1: a major's tasks the
/// 先不做 stopped come back; one the person put aside on its own stays).
fn back_tasks(db: &FlowDb, rows: &[DeferRow]) -> Result<Vec<String>, Refused> {
    let Some(first) = rows.first() else {
        return Ok(Vec::new());
    };
    let Some(tree) = current_tree(db, &first.project).map_err(read_failed)? else {
        return Ok(Vec::new());
    };
    let view = db.split_view(&first.project).map_err(read_failed)?;
    let defers = view.map(|v| v.defers).unwrap_or_default();
    let aside = last_defers(&defers);
    let mut out: Vec<String> = Vec::new();
    for r in rows {
        for id in under(&tree, &r.item) {
            if !out.contains(&id) && !out_now(&tree.items, &aside, &id) {
                out.push(id);
            }
        }
    }
    Ok(out)
}

/// `dev_flow_item_undefer` (the page): the store brings it back to the place it had, with the
/// flow's own 先不做 above it (aeb5c r1 M3); each task under it whose span the 先不做 ended
/// opens again in its cell. Its seat is called by what it is to do now (`dev_flow_desk`).
fn undefer_answer(cx: &SplitCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: UndeferBody = parse(body, UNDEFER_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) {
        return Err(bad("invalid_request", "item is an id"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let d = UndeferAct {
        id: fresh.id,
        item: b.item,
        tree_rev: b.tree_rev,
        who: who.to_owned(),
    };
    let done =
        |rows: &[DeferRow]| kept_text(StatusCode::OK, &defers_said(rows, ("resumed", &json!([]))));
    let w = db.undefer_item(d, key, kept, done).map_err(read_failed)?;
    let mut resumed: Vec<Value> = Vec::new();
    if let (Wrote::New(rows), Some(k)) = (&w, cx.keeper.as_ref()) {
        // written already: a read that fails now opens nothing again, the answer stands
        for item in back_tasks(&db, rows).unwrap_or_default() {
            resumed.extend(resume(&db, k, &item).map(|back| back.json()));
        }
    }
    wrote(w, |rows| {
        defers_said(&rows, ("resumed", &Value::Array(resumed)))
    })
}

fn prereq_json(p: &PrereqRow) -> Value {
    json!({
        "id": p.id,
        "item": p.item,
        "needs": p.needs,
        "breakdown_version": p.breakdown_version,
        "active": p.active,
        "who": p.who,
        "at": p.at,
    })
}

fn prereq_done(p: &PrereqRow) -> String {
    kept_text(StatusCode::OK, &json!({ "need": prereq_json(p) }))
}

/// `dev_flow_item_needs_set` (the page; r3): a new row, never a change of an old one.
fn needs_answer(cx: &SplitCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: NeedsBody = parse(body, NEEDS_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.item) || !id_ok(&b.needs) {
        return Err(bad("invalid_request", "item and needs are ids"));
    }
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let s = PrereqSet {
        id: fresh.id,
        item: b.item,
        needs: b.needs,
        active: b.active,
        who: who.to_owned(),
    };
    let w = db
        .set_prereq(s, key, kept, prereq_done)
        .map_err(read_failed)?;
    wrote(w, |p| json!({ "need": prereq_json(&p) }))
}

// ---- the read ----

/// A breakdown's own words of each item (its key, rows, part, shared_base), by item id.
pub(crate) fn kept_of(b: Option<&BreakdownRow>) -> HashMap<String, Value> {
    let Some(b) = b else {
        return HashMap::new();
    };
    let v: Value = serde_json::from_str(&b.tree_json).unwrap_or_else(|e| {
        tracing::warn!(error = %e, project = %b.project, "dev-flow: a breakdown's words not read");
        Value::Null
    });
    v["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|i| Some((i["id"].as_str()?.to_owned(), i.clone())))
                .collect()
        })
        .unwrap_or_default()
}

/// Each item's last 先不做 or 加回來 row (`defers` in the order written).
fn last_defers(defers: &[DeferRow]) -> HashMap<&str, &DeferRow> {
    let mut last: HashMap<&str, &DeferRow> = HashMap::new();
    for d in defers {
        last.insert(d.item.as_str(), d);
    }
    last
}

/// How `it` is put aside itself, as the project's read and the card say it (3.3.8): its reason,
/// when, and whether the flow did it on its own (`by_flow`). `defers` in the order written.
pub(crate) fn aside_of(it: &ItemRow, defers: &[DeferRow]) -> Option<Value> {
    let last = defers.iter().rev().find(|d| d.item == it.id);
    if let Some(d) = last.filter(|d| d.action == DEFER) {
        let by_flow = d.who == BY_FLOW;
        return Some(json!({ "reason": d.reason, "at": d.at, "by_flow": by_flow }));
    }
    // by the older way (`skip_at`)
    let at = it.skip_at.as_ref()?;
    Some(json!({ "reason": it.skip_why, "at": at, "by_flow": false }))
}

/// Whether `id` or an item above it is put aside now.
fn out_now(items: &[ItemRow], aside: &HashMap<&str, &DeferRow>, id: &str) -> bool {
    let mut at = Some(id.to_owned());
    let mut steps = 0;
    while let Some(x) = at {
        let row = items.iter().find(|i| i.id == x);
        let skipped = row.is_some_and(|i| i.skip_at.is_some());
        if skipped || aside.get(x.as_str()).is_some_and(|d| d.action == DEFER) {
            return true;
        }
        steps += 1;
        if steps > LEVELS.len() {
            return false;
        }
        at = row.and_then(|i| i.parent.clone());
    }
    false
}

fn breakdown_json(b: &BreakdownRow) -> Value {
    let skipped: Value = serde_json::from_str(&b.rows_skipped_json).unwrap_or(Value::Null);
    json!({
        "id": b.id,
        "version": b.version,
        "draft_version": b.draft_version,
        "who": b.who,
        "at": b.at,
        "rows_skipped": skipped,
        "order_hint": order_hint_of(&b.tree_json),
    })
}

/// One item as the page shows it: the item, what it is in the tree (`layer`), its breakdown's
/// words and its marks, and its 先不做.
fn split_item_json(
    it: &ItemRow,
    kept: &HashMap<String, Value>,
    marks: &[ItemMark],
    last: &HashMap<&str, &DeferRow>,
    layers: &Layers<'_>,
) -> Value {
    let mark = |kind: &str| {
        marks
            .iter()
            .rev()
            .find(|m| m.item == it.id && m.kind == kind)
            .map(|m| m.value.clone())
    };
    let own = kept.get(&it.id);
    let deferred = last
        .get(it.id.as_str())
        .filter(|d| d.action == DEFER)
        .map(|d| defer_json(d));
    // put aside by the older way: said the same, so 加回來 is there for it too
    let skipped = || {
        let at = it.skip_at.as_ref()?;
        Some(json!({ "item": it.id, "action": DEFER, "reason": it.skip_why, "at": at }))
    };
    let sha = tests_sha(it);
    let locked = lock_of(marks, &it.id).is_some_and(|m| m.value == sha);
    let mut v = item_json(it);
    if let Some(l) = layers.layer(it) {
        v["layer"] = json!(l.as_str());
    }
    v["key"] = json!(mark(MARK_SPLIT_KEY));
    v["from_rows"] = own.map_or(json!([]), |o| o["from_rows"].clone());
    v["part"] = own.map_or(Value::Null, |o| o["part"].clone());
    v["shared_base"] = own.map_or(json!(false), |o| o["shared_base"].clone());
    v["too_big"] = json!(mark(MARK_TOO_BIG).is_some());
    v["tests_sha256"] = json!(sha);
    v["tests_locked"] = json!(locked);
    v["deferred"] = deferred.or_else(skipped).unwrap_or(Value::Null);
    v
}

/// The tree now with what 5.1 keeps beside it, and the totals of the line at the bottom (tasks
/// to do and their minutes; tasks put aside and theirs), counted from the items (§2).
pub(crate) fn view_json(v: &SplitView, breaker: Option<&BreakerNow>) -> Value {
    let kept = kept_of(v.breakdown.as_ref());
    let last = last_defers(&v.defers);
    let layers = Layers::of(&v.items, &v.broken);
    let items: Vec<Value> = v
        .items
        .iter()
        .map(|it| split_item_json(it, &kept, &v.marks, &last, &layers))
        .collect();
    let (mut tasks, mut minutes, mut aside, mut aside_minutes) = (0, 0, 0, 0);
    for it in layers.tasks() {
        if out_now(&v.items, &last, &it.id) {
            aside += 1;
            aside_minutes += it.est_min.unwrap_or(0);
        } else {
            tasks += 1;
            minutes += it.est_min.unwrap_or(0);
        }
    }
    let needs: Vec<Value> = v.prereqs.iter().map(prereq_json).collect();
    let defers: Vec<Value> = v.defers.iter().map(defer_json).collect();
    json!({
        "project": v.project.id,
        "tree_rev": v.project.tree_rev,
        "breakdown": v.breakdown.as_ref().map(breakdown_json),
        "versions": v.versions,
        "items": items,
        "needs": needs,
        "defers": defers,
        "breaker": breaker.map(|b| json!({
            "seat": b.seat,
            "member": b.member,
            "can": b.can,
            "set_by": b.named.as_ref().map(|n| n.set_by.clone()),
        })),
        "started": v.started,
        "by_flow": BY_FLOW,
        "totals": {
            "tasks": tasks,
            "minutes": minutes,
            "deferred": aside,
            "deferred_minutes": aside_minutes,
        },
    })
}

/// The read of the route: the tree now, or (`version`) an older breakdown's items as it made
/// them.
fn read_answer(cx: &SplitCx<'_>, id: &str, version: Option<i64>) -> Said {
    let db = cx.db()?;
    if let Some(n) = version {
        let Some(b) = db.breakdown(id, n).map_err(read_failed)? else {
            return answer(
                StatusCode::NOT_FOUND,
                json!({ "code": "breakdown_not_found", "message": "no such breakdown version" }),
            );
        };
        let items: Vec<Value> = db
            .breakdown_items(id, n)
            .map_err(read_failed)?
            .iter()
            .map(item_json)
            .collect();
        let v = json!({ "project": id, "breakdown": breakdown_json(&b), "items": items });
        return Ok((StatusCode::OK, v));
    }
    let Some(v) = db.split_view(id).map_err(read_failed)? else {
        return refused_as(FlowRefused::ProjectMissing);
    };
    let breaker = breaker_now(cx, &db, id)?;
    let mut said = view_json(&v, breaker.as_ref());
    said["to_break"] = json!(to_break(&db, id)?);
    let aside: HashSet<String> = crate::dev_flow_summary::TreeNow::of(&v)
        .out
        .into_iter()
        .collect();
    let unsure = tests_unconfirmed(&v).into_iter();
    let unsure: Vec<&str> = unsure.filter(|i| !aside.contains(*i)).collect();
    said["tests_unconfirmed"] = json!(unsure);
    said["can_break"] = json!(crate::dev_flow_talk::can_collect(cx.store));
    Ok((StatusCode::OK, said))
}

/// `dev_flow_breakdown_read`: the tree now for its breaker, a member of the thread now (2.4.5
/// 做法 r2 §2). No project, no breaker yet and not the breaker are one and the same 403 (afb95
/// r2 N2); who the breaker is, the page's marks and the notes of a 先不做 are not given.
fn tree_read_answer(cx: &SplitCx<'_>, seat: &str, body: &Value) -> Said {
    let db = cx.db()?;
    let b: TreeReadBody = parse(body, READ_TAKES)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    let who = format!("seat:{seat}");
    let breaker = breaker_now(cx, &db, &b.project)?;
    if !breaker.is_some_and(|n| n.seat == who && n.member) {
        return Err(not_breaker());
    }
    let Some(v) = db.split_view(&b.project).map_err(read_failed)? else {
        return Err(not_breaker());
    };
    let out = crate::dev_flow_summary::TreeNow::of(&v).out;
    let items: Vec<Value> = v
        .items
        .iter()
        .map(|it| {
            let needs = v.prereqs.iter().filter(|p| p.active && p.item == it.id);
            json!({
                "id": it.id,
                "level": level_word(it.level),
                "parent": it.parent,
                "name": it.name,
                "needs": needs.map(|p| p.needs.as_str()).collect::<Vec<_>>(),
                "deferred": out.contains(&it.id),
            })
        })
        .collect();
    let made = v.breakdown.as_ref();
    let v = json!({
        "project": b.project,
        "breakdown_version": made.map(|m| m.version),
        "draft_version": made.map(|m| m.draft_version),
        "items": items,
        "data": true,
    });
    Ok((StatusCode::OK, v))
}

/// A level as a breakdown names it.
fn level_word(level: i64) -> &'static str {
    let named = LEVELS.iter().find(|(_, l)| *l == level);
    named.map_or("", |(w, _)| w)
}

// ---- the answers by who sends ----

/// A page act of the breakdown (`key` the page's in `requests`, `by` the window's).
pub(crate) fn page_answer(
    act: SplitAct,
    cx: &SplitCx<'_>,
    key: &str,
    by: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    match act {
        SplitAct::Submit => Err(not_breaker()),
        SplitAct::Read => Err(not_breaker()),
        SplitAct::Ask => ask_answer(cx, key, body),
        SplitAct::BreakerSet => breaker_answer(cx, key, body, fresh),
        SplitAct::TestsConfirm => tests_answer(cx, key, by, body, fresh),
        SplitAct::Defer => defer_answer(cx, key, body, fresh),
        SplitAct::Skip => skip_answer(cx, key, body, fresh),
        SplitAct::Undefer => undefer_answer(cx, key, body, fresh),
        SplitAct::NeedsSet => needs_answer(cx, key, body, fresh),
    }
}

/// A seat token's act: [`who_may`] first, then the breakdown.
pub(crate) fn seat_answer(cx: &SplitCx<'_>, seat: &str, body: &Value, fresh: Fresh) -> Said {
    if let Some(r) = seat_refusal(body) {
        return Err(r);
    }
    match SplitAct::of(body) {
        Some(SplitAct::Submit) => submit_answer(cx, seat, body, fresh),
        Some(SplitAct::Read) => tree_read_answer(cx, seat, body),
        Some(_) => Err(page_only()),
        None => Err(bad("invalid_request", "not an act of the breakdown")),
    }
}

/// The prefix of the row an act makes.
pub(crate) fn id_prefix(act: SplitAct) -> &'static str {
    match act {
        SplitAct::Submit => BREAKDOWN_ID_PREFIX,
        SplitAct::Ask => ASK_ID_PREFIX,
        SplitAct::BreakerSet => BREAKER_ID_PREFIX,
        SplitAct::TestsConfirm => LOCK_ID_PREFIX,
        SplitAct::Defer => DEFER_ID_PREFIX,
        SplitAct::Skip => DEFER_ID_PREFIX,
        SplitAct::Undefer => DEFER_ID_PREFIX,
        SplitAct::NeedsSet => NEEDS_ID_PREFIX,
        SplitAct::Read => BREAKDOWN_ID_PREFIX,
    }
}

fn fresh_for(act: SplitAct) -> Option<Fresh> {
    let id = crate::sessions::new_id(id_prefix(act)).ok()?;
    Some(Fresh {
        id,
        now: crate::sessions::now_rfc3339(),
    })
}

/// Run `f` with this aibd's context, off the async threads; then send the notes it left.
async fn with_cx(st: &AppState, f: impl FnOnce(&SplitCx<'_>) -> Said + Send + 'static) -> Said {
    let (store, msgs) = (st.store.clone(), st.messages.clone());
    let got = tokio::task::spawn_blocking(move || {
        let tell = RefCell::new(Vec::new());
        let said = {
            let cx = SplitCx {
                on: plugin_on(),
                opened: opened(),
                store: &store,
                msgs: &msgs,
                window: &AibdWindow,
                keeper: crate::dev_flow_time::keeper(),
                tell: &tell,
            };
            f(&cx)
        };
        (said, tell.into_inner())
    })
    .await;
    let (said, notes) = got.unwrap_or_else(|_| (Err(not_finished()), Vec::new()));
    for n in &notes {
        send_note(st, n).await;
    }
    said
}

/// The page's key in `requests` and `by` for the owner's window, as the other acts make them.
fn page_who(page: &crate::pairing::PageAccess) -> Option<(String, String)> {
    let by = format!(
        "page:{}",
        page.digest[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let key = crate::contacts_api::page_key(&Caller::Page(*page))?;
    Some((key, by))
}

/// A page's act of the breakdown (seat_input let only the built-in page in this pairing through).
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some((key, by)) = page_who(&page) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Some(act) = SplitAct::of(&body) else {
        return bad("invalid_request", "not an act of the breakdown").into_response();
    };
    let Some(fresh) = fresh_for(act) else {
        return not_finished().into_response();
    };
    said(with_cx(&st, move |cx| page_answer(act, cx, &key, &by, &body, fresh)).await)
}

/// The breaker's read with what a team may choose from beside it (2.4.5, afb95 L1); `choices` is
/// asked for only when the read was answered.
fn with_choices(said: Said, choices: impl FnOnce() -> Value) -> Said {
    let (status, mut v) = said?;
    if status == StatusCode::OK {
        v["choices"] = choices();
    }
    Ok((status, v))
}

/// A seat token's act of the breakdown (seat_input: after the host and site seats' closed lists).
pub async fn seat_act(st: AppState, seat: String, body: Value) -> Response {
    if let Some(r) = seat_refusal(&body) {
        return r.into_response();
    }
    let Some(fresh) = fresh_for(SplitAct::Submit) else {
        return not_finished().into_response();
    };
    let reads = SplitAct::of(&body) == Some(SplitAct::Read);
    let (data, personas) = (crate::registry::data_of(&st), st.personas.clone());
    let policy = st.policy();
    let work = move |cx: &SplitCx<'_>| {
        let got = seat_answer(cx, &seat, &body, fresh);
        if !reads {
            return got;
        }
        let choices = || crate::dev_flow_team::choices_now(&data, &*personas, &policy);
        with_choices(got, choices)
    };
    said(with_cx(&st, work).await)
}

/// `GET /api/v1/dev-flow/projects/{id}/breakdown[?version=N]`: the tree now, or an older
/// version's items. Another key, or a version that is not 1 or more, is 400 (R29).
pub async fn breakdown(
    axum::extract::State(st): axum::extract::State<AppState>,
    UrlPath(id): UrlPath<String>,
    axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
) -> Response {
    if q.keys().any(|k| k != "version") {
        return bad("unknown_field", "only version is taken").into_response();
    }
    let version = match q.get("version").map(|v| v.parse::<i64>()) {
        None => None,
        Some(Ok(n)) if n >= 1 => Some(n),
        Some(_) => return bad("invalid_request", "version is 1 or more").into_response(),
    };
    if !id_ok(&id) {
        return bad("invalid_request", "project is an id").into_response();
    }
    said(with_cx(&st, move |cx| read_answer(cx, &id, version)).await)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_flow_api::{FlowAct, PageWho, ITEM_MOVE};
    use crate::owner_ok::{Asked, Owner, State, WindowGate};
    use aib_core::flowrec::event::BREAKDOWN_MADE;
    use aib_core::ports::BootClock;
    use aib_store::flow::{
        DraftLock, DraftRow, Filer, ItemEdit, NewEstimate, NewPoint, NewRole, NewTicket, PointRow,
        Put, Role, StepRow, StepWrite, TalkRow, TicketKind, PERSON, POINT_DECIDED, POINT_NOT_THIS,
        SOURCE_HUMAN_PAGE,
    };
    use aib_store::{Member, ThreadRow};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const BY: &str = "page:0011223344556677";
    const A: &str = "seat_a1";
    const B: &str = "seat_b1";
    const THREAD: &str = "t_00112233aabbccdd";

    /// The stand-in window (R27): answers from its list (a yes when it is empty) and keeps what
    /// it showed.
    struct Says {
        answers: Mutex<Vec<Result<(), &'static str>>>,
        shown: Mutex<Vec<String>>,
    }

    impl crate::touch::Presence for Says {
        fn ask(&self, reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
            self.shown.lock().expect("shown").push(reason.to_owned());
            let mut a = self.answers.lock().expect("answers");
            if a.is_empty() {
                Ok(())
            } else {
                a.remove(0)
            }
        }
    }

    struct Open;

    impl WindowGate for Open {
        fn open(&self) -> Result<(), &'static str> {
            Ok(())
        }

        fn closed(&self, _yes: bool) {}
    }

    /// owner_ok's own Owner with the stand-in window, its window run inline.
    struct Stand(Arc<Owner>);

    impl OwnerWindow for Stand {
        fn ask(&self, ask: &Ask) -> Asked {
            self.0.ask(ask, |f| f())
        }

        fn state(&self, ticket: &str, by: &str) -> State {
            self.0.state(ticket, by)
        }

        fn approved_for(&self, ticket: &str, ask: &Ask) -> bool {
            self.0.approved_for(ticket, ask)
        }
    }

    struct Boot;

    impl BootClock for Boot {
        fn boot_ms(&self) -> Option<u64> {
            Some(5_000)
        }
    }

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        msgs: Arc<MessageDb>,
        stand: Stand,
        says: Arc<Says>,
        keeper: Arc<Keeper>,
        tell: RefCell<Vec<Note>>,
        n: AtomicUsize,
        _dir: tempfile::TempDir,
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store open"));
        let msgs = Arc::new(MessageDb::open(&dir.path().join("messages.sqlite")).expect("msgs"));
        let says = Arc::new(Says {
            answers: Mutex::new(Vec::new()),
            shown: Mutex::default(),
        });
        let owner =
            Owner::new(says.clone(), Arc::new(Open), crate::owner_ok::unix_now).dry_by(|| false);
        let wall: crate::dev_flow_time::Wall = Arc::new(|| 1_797_000_000_000_i64);
        let keeper = Keeper::new(db.clone(), Arc::new(Boot), wall, false);
        Here {
            db,
            store,
            msgs,
            stand: Stand(Arc::new(owner)),
            says,
            keeper,
            tell: RefCell::new(Vec::new()),
            n: AtomicUsize::new(0),
            _dir: dir,
        }
    }

    fn key(who: &str, k: &str) -> ReqKey {
        ReqKey {
            who: who.to_owned(),
            req_key: k.to_owned(),
            body_sha: k.to_owned(),
            at: AT.to_owned(),
        }
    }

    fn talk_kept(t: &TalkRow) -> String {
        t.id.clone()
    }

    fn point_kept(p: &PointRow) -> String {
        p.id.clone()
    }

    fn draft_kept(d: &DraftRow) -> String {
        d.id.clone()
    }

    impl Here {
        fn cx(&self) -> SplitCx<'_> {
            SplitCx {
                on: true,
                opened: Ok(self.db.clone()),
                store: &self.store,
                msgs: &self.msgs,
                window: &self.stand,
                keeper: Some(self.keeper.clone()),
                tell: &self.tell,
            }
        }

        fn fresh(&self, act: SplitAct) -> Fresh {
            let n = self.n.fetch_add(1, Ordering::SeqCst);
            Fresh {
                id: format!("{}{n}", id_prefix(act)),
                now: AT.to_owned(),
            }
        }

        /// The built-in page's act.
        fn page(&self, body: &Value) -> Said {
            let act = SplitAct::of(body).expect("reason: not_a_split_act");
            page_answer(act, &self.cx(), PAGE, BY, body, self.fresh(act))
        }

        /// A seat token's act.
        fn seat(&self, seat: &str, body: &Value) -> Said {
            seat_answer(&self.cx(), seat, body, self.fresh(SplitAct::Submit))
        }

        /// 甲段's move from the page (dev_flow_api's own act).
        fn moved(&self, body: &Value) -> Said {
            self.flow_act(FlowAct::ItemMove, body)
        }

        /// The page's act of dev_flow_api's own.
        fn flow_act(&self, act: FlowAct, body: &Value) -> Said {
            let tell = RefCell::new(None);
            let cx = crate::dev_flow_api::Cx {
                on: true,
                opened: Ok(self.db.clone()),
                store: &self.store,
                window: &self.stand,
                tell: &tell,
                steps: None,
            };
            let who = PageWho {
                key: PAGE.to_owned(),
                by: BY.to_owned(),
            };
            let n = self.n.fetch_add(1, Ordering::SeqCst);
            let fresh = Fresh {
                id: format!("dfi_m{n}"),
                now: AT.to_owned(),
            };
            crate::dev_flow_api::page_answer(act, &cx, &who, body, fresh)
        }

        /// The tree now as the route reads it.
        fn view(&self, p: &str) -> Value {
            ok(read_answer(&self.cx(), p, None))
        }

        /// A project with its talk ([`THREAD`], `members`, the first the collector), points
        /// `q1` and `q2` (the person's, settled) and its draft version 1 confirmed.
        fn ready(&self, members: &[&str]) -> String {
            self.ready_as(members[0], members)
        }

        /// [`Here::ready`] with `collector` as the talk's collector, in `members` or not.
        fn ready_as(&self, collector: &str, members: &[&str]) -> String {
            let b = json!({
                "type": crate::dev_flow::CREATE,
                "name": "Kiwi Orchard",
                "idem_key": "p",
            });
            let v = crate::dev_flow::create_answer(
                true,
                Ok(self.db.clone()),
                &self.store,
                PAGE,
                &b,
                "dfp_1".to_owned(),
                AT.to_owned(),
            )
            .expect("create");
            let p = text(&v["project"]["id"]);
            self.thread(members);
            let t = TalkRow {
                id: "dfc_1".to_owned(),
                project: p.clone(),
                thread_id: THREAD.to_owned(),
                collector: format!("seat:{collector}"),
                set_by: PAGE.to_owned(),
                at: AT.to_owned(),
            };
            let got = self
                .db
                .open_talk(t, key(PAGE, "t1"), talk_kept)
                .expect("talk");
            assert!(matches!(got, Put::New(_)), "reason: talk_not_opened");
            self.point(&p, "dfq_1", 1, POINT_DECIDED, "付款要串綠界。");
            self.point(&p, "dfq_2", 1, POINT_DECIDED, "要開發票。");
            self.confirmed(&p, "dfd_1");
            p
        }

        fn thread(&self, members: &[&str]) {
            let t = ThreadRow {
                thread_id: THREAD.to_owned(),
                node: None,
                title: "Kiwi Orchard".to_owned(),
                opened_by: PAGE.to_owned(),
                created: AT.to_owned(),
                created_unix: 1,
                last_unix: 1,
            };
            let m = members
                .iter()
                .map(|s| Member {
                    member: format!("seat:{s}"),
                    role: "author".to_owned(),
                })
                .collect();
            self.msgs.thread_open(t, m).expect("thread");
        }

        fn point(&self, p: &str, id: &str, rev: i64, state: &str, words: &str) {
            let row = PointRow {
                id: id.to_owned(),
                rev,
                project: p.to_owned(),
                text: words.to_owned(),
                state: state.to_owned(),
                source: SOURCE_HUMAN_PAGE.to_owned(),
                post_id: None,
                quote: None,
                who: PERSON.to_owned(),
                at: AT.to_owned(),
            };
            let after = (rev > 1).then_some(rev - 1);
            let k = format!("{id}-{rev}");
            let got = self
                .db
                .put_point(NewPoint { row, after }, None, key(PAGE, &k), point_kept)
                .expect("point");
            assert!(matches!(got, Put::New(_)), "reason: point_not_put {id}");
        }

        /// The next draft version made and confirmed.
        fn confirmed(&self, p: &str, id: &str) -> i64 {
            confirm_next(&self.db, p, id)
        }

        /// The id of the item keyed `k` in the tree now.
        fn id(&self, p: &str, k: &str) -> String {
            let v = self.view(p);
            let items = v["items"].as_array().expect("items");
            let it = items.iter().find(|i| i["key"] == k);
            text(&it.expect("reason: no_such_key")["id"])
        }

        fn tree_rev(&self, p: &str) -> i64 {
            self.view(p)["tree_rev"].as_i64().expect("tree_rev")
        }

        /// A seat works the task `item` in `cell` now: the step there and its work span.
        fn working(&self, item: &str, cell: &str, seat: &str) {
            let step = StepRow {
                id: format!("dfm_{item}"),
                item: item.to_owned(),
                from_cell: CLAIM.to_owned(),
                to_cell: cell.to_owned(),
                ruleset: "r1".to_owned(),
                ruleset_version: 1,
                ticket: None,
                prompt: String::new(),
                at: AT.to_owned(),
            };
            let w = StepWrite {
                after: None,
                step,
                close: Vec::new(),
                open: Vec::new(),
                lang: None,
                own: None,
                backfill: None,
                gate: None,
                tested: None,
                over: Vec::new(),
            };
            assert!(
                self.db.move_step(w).expect("step"),
                "reason: step_not_moved"
            );
            let at = SpanAt {
                run: format!("{}{item}", crate::dev_flow_api::RUN_PREFIX),
                cell: cell.to_owned(),
                who: format!("seat:{seat}"),
            };
            let opened = self.keeper.open(&at, SpanKind::Work).expect("span");
            assert_eq!(opened, SpanWrite::Done, "reason: span_not_opened");
        }

        fn notes(&self) -> Vec<Note> {
            self.tell.replace(Vec::new())
        }
    }

    /// The next draft version of `p` made and confirmed (a test's own, or one made between an
    /// act's checks and its write).
    fn confirm_next(db: &FlowDb, p: &str, id: &str) -> i64 {
        let d = DraftRow {
            id: id.to_owned(),
            project: p.to_owned(),
            version: 0,
            rows_json: String::new(),
            sha256: String::new(),
            made_at: AT.to_owned(),
            lock: None,
        };
        let rows = crate::dev_flow_talk::draft_rows;
        let made = db
            .make_draft(d, key(PAGE, id), rows, draft_kept)
            .expect("make");
        let Put::New(d) = made else {
            panic!("reason: draft_not_made");
        };
        let lock = DraftLock {
            who: PERSON.to_owned(),
            at: AT.to_owned(),
        };
        let k = format!("{id}-lock");
        let (v, sha) = (d.version, d.sha256);
        let locked = db
            .lock_draft(p.to_owned(), v, sha, lock, key(PAGE, &k), draft_kept)
            .expect("lock");
        assert!(matches!(locked, Put::New(_)), "reason: draft_not_locked");
        v
    }

    fn text(v: &Value) -> String {
        v.as_str().expect("reason: not_text").to_owned()
    }

    fn ok(s: Said) -> Value {
        match s {
            Ok((StatusCode::OK, v)) => v,
            Ok((status, v)) => panic!("answered {status} {v}"),
            Err(r) => panic!("refused {} {}", r.code, r.message),
        }
    }

    /// The status and code of an answer.
    fn code(s: &Said) -> (StatusCode, String) {
        match s {
            Ok((status, v)) => (*status, v["code"].as_str().unwrap_or_default().to_owned()),
            Err(r) => (r.status, r.code.to_owned()),
        }
    }

    fn item(k: &str, parent: Option<&str>, level: &str) -> Value {
        json!({
            "key": k,
            "parent_key": parent,
            "level": level,
            "name": format!("做 {k}"),
            "how_to_test": [format!("{k} 打開還在")],
            "minutes": 30,
        })
    }

    fn minor(k: &str, parent: &str, rows: &[&str]) -> Value {
        let mut v = item(k, Some(parent), "minor");
        v["from_rows"] = json!(rows);
        v["part"] = json!(format!("{k} 那一部分"));
        v
    }

    /// The tree of the tests: one outline, two majors, a minor under each, two tasks under s1
    /// and one under s2; the minors name the draft's two rows.
    fn tree() -> Vec<Value> {
        vec![
            item("o", None, "outline"),
            item("m1", Some("o"), "major"),
            item("m2", Some("o"), "major"),
            minor("s1", "m1", &["dfq_1"]),
            minor("s2", "m2", &["dfq_2"]),
            item("t1", Some("s1"), "task"),
            item("t2", Some("s1"), "task"),
            item("t3", Some("s2"), "task"),
        ]
    }

    fn submit(p: &str, version: i64, items: Vec<Value>, k: &str) -> Value {
        json!({
            "type": BREAKDOWN_SUBMIT,
            "project": p,
            "draft_version": version,
            "items": items,
            "idem_key": k,
        })
    }

    fn defer(item: &str, tree_rev: i64, k: &str) -> Value {
        json!({ "type": ITEM_DEFER, "item": item, "tree_rev": tree_rev, "idem_key": k })
    }

    fn undefer(item: &str, tree_rev: i64, k: &str) -> Value {
        json!({ "type": ITEM_UNDEFER, "item": item, "tree_rev": tree_rev, "idem_key": k })
    }

    fn keys_of(v: &Value) -> Vec<String> {
        v["items"]
            .as_array()
            .expect("items")
            .iter()
            .filter_map(|i| i["key"].as_str().map(str::to_owned))
            .collect()
    }

    fn deferred(v: &Value, k: &str) -> Option<Value> {
        let items = v["items"].as_array().expect("items");
        let it = items.iter().find(|i| i["key"] == k)?;
        (!it["deferred"].is_null()).then(|| it["deferred"].clone())
    }

    // DSP-card (3.3.2 做法 r3 §3) the card's 真人需求: a minor's own rows word for word with who
    // agreed; a task has those of the minor above it and says so; an outline none, nothing guessed
    #[test]
    fn a_task_card_has_the_words_of_the_item_above_it() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let card = |k: &str| {
            let id = h.id(&p, k);
            let db = Ok(h.db.clone());
            let got = crate::dev_flow_card::card_answer(true, db, &h.store, &id, &|_| None);
            ok(got)
        };
        let s1 = card("s1")["ask"].clone();
        assert_eq!(s1["from_parent"], false);
        assert_eq!(s1["part"], "s1 那一部分");
        let rows = s1["rows"].as_array().expect("reason: no_words");
        assert_eq!(rows.len(), 1, "reason: not_its_rows_alone");
        assert_eq!(rows[0]["quote"], "付款要串綠界。");
        assert_eq!(rows[0]["said_by"], "you");
        assert_eq!(s1["agreed"]["by"], PERSON);
        let t3 = card("t3");
        let ask = &t3["ask"];
        assert_eq!(ask["from_parent"], true, "reason: not_said_as_from_above");
        assert_eq!(ask["from"], json!(h.id(&p, "s2")));
        assert_eq!(ask["rows"][0]["quote"], "要開發票。");
        assert_eq!(t3["up"].as_array().map(Vec::len), Some(3));
        assert!(card("o").get("ask").is_none(), "reason: words_guessed");
        // 18992 讀取碼 r1 L1: one added by hand under s1 has those of s1; one under o none
        let by_hand = |under: &str, level: i64, k: &str| {
            let b = json!({
                "type": crate::dev_flow_api::ITEM_ADD,
                "project": p,
                "parent": h.id(&p, under),
                "name": "by hand",
                "how_to_test": "open it",
                "idem_key": k,
            });
            let v = ok(h.flow_act(FlowAct::ItemAdd, &b));
            assert_eq!(v["item"]["level"], level);
            let db = Ok(h.db.clone());
            let id = text(&v["item"]["id"]);
            let got = crate::dev_flow_card::card_answer(true, db, &h.store, &id, &|_| None);
            ok(got)
        };
        let added = by_hand("s1", 4, "a1");
        assert_eq!(
            added["ask"]["from_parent"], true,
            "reason: not_said_as_from_above"
        );
        assert_eq!(added["ask"]["from"], json!(h.id(&p, "s1")));
        assert!(
            by_hand("o", 2, "a2").get("ask").is_none(),
            "reason: words_guessed"
        );
        // L4: the estimate says how many tasks have none
        let s1 = card("s1")["basics"].clone();
        assert_eq!(s1["est_min"], 60);
        assert_eq!(s1["est_missing"], 1, "reason: estimate_taken_as_whole");
        assert!(card("s2")["basics"].get("est_missing").is_none());
    }

    /// `seat` named to write `item`.
    fn writes(h: &Here, item: &str, seat: &str) {
        let r = NewRole {
            id: format!("r-{item}"),
            item: item.to_owned(),
            role: Role::Write,
            seat: seat.to_owned(),
            active: true,
            set_by: BY.to_owned(),
            at: AT.to_owned(),
        };
        let k = format!("r-{item}");
        let w = h.db.assign(r, key(PAGE, &k), kept, |r| r.id.clone());
        assert!(matches!(w.expect("assign"), Wrote::New(_)));
    }

    fn left_tree(h: &Here, p: &str) -> Value {
        let db = Ok(h.db.clone());
        ok(crate::dev_flow_board::tree_answer(true, db, &h.store, p))
    }

    fn on_board(h: &Here) -> Value {
        let db = Ok(h.db.clone());
        ok(crate::dev_flow_board::board_answer(true, db, &h.store))["projects"][0].clone()
    }

    // DLY7 (3.3.6; aeb5c r1 L4, r2 L1) how many tasks there are is one number in the left tree,
    // on the board, on the card and in a 回頭看: a small item still empty is none, one put aside
    // by the person, itself or above it, is not counted. Each row says its own layer
    #[test]
    fn the_four_places_count_the_same_tasks_of_a_broken_down_tree() {
        let h = here();
        let p = h.ready(&[A]);
        let mut items = tree();
        items.push(item("t4", Some("s1"), "task"));
        ok(h.seat(A, &submit(&p, 1, items, "b1")));
        let empty = json!({
            "type": crate::dev_flow_api::ITEM_ADD, "project": p, "parent": h.id(&p, "m1"),
            "name": "not yet", "how_to_test": "open it", "idem_key": "e1",
        });
        let empty = text(&ok(h.flow_act(FlowAct::ItemAdd, &empty))["item"]["id"]);
        for k in ["t1", "t2", "t3", "t4"] {
            writes(&h, &h.id(&p, k), B);
        }
        ok(h.page(&defer(&h.id(&p, "t2"), h.tree_rev(&p), "d1")));
        ok(h.page(&defer(&h.id(&p, "s2"), h.tree_rev(&p), "d2")));
        let tree = left_tree(&h, &p);
        assert_eq!(tree["progress"]["total"], 2, "reason: left_tree_count");
        assert_eq!(on_board(&h)["total"], 2, "reason: board_count");
        let o = h.id(&p, "o");
        let db = Ok(h.db.clone());
        let got = crate::dev_flow_card::card_answer(true, db, &h.store, &o, &|_| None);
        let card = ok(got);
        assert_eq!(card["places"]["total"], 2, "reason: card_count");
        let t1 = h.db.item(&h.id(&p, "t1")).expect("read").expect("t1");
        let now = crate::dev_flow_lookback::reckon(&h.db, &t1, A).expect("reckon");
        assert_eq!(now.others_now[0]["total"], 2, "reason: lookback_count");
        let row = |id: &str| {
            let rows = tree["rows"].as_array().expect("rows");
            let one = rows.iter().find(|r| r["id"] == id);
            one.expect("reason: no_row").clone()
        };
        let layers: Vec<Value> = ["o", "m1", "s1", "t1"]
            .iter()
            .map(|k| row(&h.id(&p, k))["layer"].clone())
            .collect();
        assert_eq!(json!(layers), json!(["outline", "major", "minor", "task"]));
        for k in ["o", "m1", "s1"] {
            let has = row(&h.id(&p, k))["progress"]["total"].clone();
            assert_eq!(has, 2, "reason: no_progress_of {k}");
        }
        assert_eq!(row(&empty)["task"], false, "reason: empty_taken_as_a_task");
        assert!(row(&empty).get("progress").is_none(), "reason: bar_of_none");
        let aside = row(&h.id(&p, "t3"))["state"].clone();
        assert_eq!(aside, "cancelled", "reason: put_aside_still_running");
    }

    // DLY8 (3.3.6) what was proposed under a small item broken down again since is `stale`: it
    // waits for nobody, and no window is asked for it
    #[test]
    fn a_proposal_of_an_older_breakdown_waits_for_nobody() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let s1 = h.id(&p, "s1");
        writes(&h, &s1, A);
        let b = json!({
            "type": crate::dev_flow_api::TASK_PROPOSE, "parent": s1, "name": "one more",
            "how_to_test": "open it", "idem_key": "q1",
        });
        let q = text(&ok(h.flow_act(FlowAct::TaskPropose, &b))["proposal"]["id"]);
        let e = NewEstimate {
            id: "e1".to_owned(),
            proposal: q.clone(),
            proposal_rev: 1,
            minutes: 30,
            why: "one file".to_owned(),
            who: A.to_owned(),
        };
        let w = h.db.estimate(e, key(A, "e1"), kept, |r| r.id.clone());
        assert!(matches!(w.expect("estimate"), Wrote::New(_)));
        assert!(left_tree(&h, &p)["proposals"][0].get("stale").is_none());
        assert_eq!(on_board(&h)["waiting"]["agree"], 1);
        ok(h.seat(A, &submit(&p, 1, tree(), "b2")));
        let shown = left_tree(&h, &p)["proposals"][0].clone();
        assert_eq!(shown["stale"], true, "reason: not_said_as_old");
        assert_eq!(
            on_board(&h)["waiting"]["agree"],
            0,
            "reason: still_waited_for"
        );
        let take = json!({
            "type": crate::dev_flow_api::TASK_ACCEPT, "proposal": q, "rev": 1, "idem_key": "a1",
        });
        let got = code(&h.flow_act(FlowAct::TaskAccept, &take));
        let gone = (StatusCode::CONFLICT, "not_current".to_owned());
        assert_eq!(got, gone, "reason: a_window_for_an_old_one");
        // proposed again under the new small item: the old one is not listed any more
        let s1 = h.id(&p, "s1");
        let b = json!({
            "type": crate::dev_flow_api::TASK_PROPOSE, "parent": s1, "name": "one more",
            "how_to_test": "open it", "idem_key": "q2",
        });
        ok(h.flow_act(FlowAct::TaskPropose, &b));
        let left = left_tree(&h, &p)["proposals"].clone();
        let left = left.as_array().expect("proposals");
        assert_eq!(left.len(), 1, "reason: the_old_one_stays");
        assert!(left[0].get("stale").is_none(), "reason: the_new_one_gone");
    }

    // DLY10 (aeb5c on 690b3721f M1) a small item put aside: what was proposed under it waits for
    // nobody and opens no window, by the check the write makes; brought back, it waits again
    #[test]
    fn a_proposal_under_a_small_item_put_aside_waits_for_nobody() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let s1 = h.id(&p, "s1");
        writes(&h, &s1, A);
        let b = json!({
            "type": crate::dev_flow_api::TASK_PROPOSE, "parent": s1, "name": "one more",
            "how_to_test": "open it", "idem_key": "q1",
        });
        let q = text(&ok(h.flow_act(FlowAct::TaskPropose, &b))["proposal"]["id"]);
        let e = NewEstimate {
            id: "e1".to_owned(),
            proposal: q.clone(),
            proposal_rev: 1,
            minutes: 30,
            why: "one file".to_owned(),
            who: A.to_owned(),
        };
        let w = h.db.estimate(e, key(A, "e1"), kept, |r| r.id.clone());
        assert!(matches!(w.expect("estimate"), Wrote::New(_)));
        let agree = || on_board(&h)["waiting"]["agree"].clone();
        assert_eq!(agree(), 1);
        ok(h.page(&defer(&s1, h.tree_rev(&p), "d1")));
        assert_eq!(agree(), 0, "reason: waits_with_no_button");
        let take = json!({
            "type": crate::dev_flow_api::TASK_ACCEPT, "proposal": q, "rev": 1, "idem_key": "a1",
        });
        let got = code(&h.flow_act(FlowAct::TaskAccept, &take));
        let aside = (StatusCode::CONFLICT, "item_deferred".to_owned());
        assert_eq!(got, aside, "reason: refused_after_the_fingerprint");
        ok(h.page(&undefer(&s1, h.tree_rev(&p), "u1")));
        assert_eq!(agree(), 1, "reason: not_back");
    }

    // DLY11 (18992 on 690b3721f L2, fda665d43 L1) a small or a main item still empty keeps what
    // is above it from being done: once nothing else does, the row above names it; not one put
    // aside, nor while a task is still to do
    #[test]
    fn the_row_above_names_the_small_item_still_empty() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (m1, s1) = (h.id(&p, "m1"), h.id(&p, "s1"));
        let empty = json!({
            "type": crate::dev_flow_api::ITEM_ADD, "project": p, "parent": m1,
            "name": "not yet", "how_to_test": "open it", "idem_key": "e1",
        });
        let empty = text(&ok(h.flow_act(FlowAct::ItemAdd, &empty))["item"]["id"]);
        let named = |id: &str| {
            let tree = left_tree(&h, &p);
            let rows = tree["rows"].as_array().expect("rows");
            let one = rows.iter().find(|r| r["id"] == json!(id));
            one.expect("reason: no_row").get("empty").cloned()
        };
        assert_eq!(named(&m1), None, "reason: named_with_tasks_to_do");
        ok(h.page(&defer(&s1, h.tree_rev(&p), "d1")));
        assert_eq!(named(&m1), Some(json!(["not yet"])), "reason: not_named");
        ok(h.page(&defer(&empty, h.tree_rev(&p), "d2")));
        assert_eq!(named(&m1), None, "reason: one_put_aside_named");
        // a main item with no small item under it, the only one left
        let o = h.id(&p, "o");
        let major = json!({
            "type": crate::dev_flow_api::ITEM_ADD, "project": p, "parent": o,
            "name": "no parts", "how_to_test": "open it", "idem_key": "e2",
        });
        ok(h.flow_act(FlowAct::ItemAdd, &major));
        // m1 went with the last of its small items
        ok(h.page(&defer(&h.id(&p, "m2"), h.tree_rev(&p), "d3")));
        assert_eq!(named(&o), Some(json!(["no parts"])), "reason: main_unnamed");
    }

    // DLY9 (3.3.6 r3) the main item of a broken-down tree is the major one: the next task and
    // the share done are of that one; a task of the same seat under another is not its next
    #[test]
    fn a_lookback_keeps_to_the_major_item_of_the_task() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let of = |k: &str| h.db.item(&h.id(&p, k)).expect("read").expect("item");
        writes(&h, &of("t1").id, A);
        writes(&h, &of("t3").id, A);
        let next = |k: &str| crate::dev_flow_lookback::next_task(&h.db, &of(k), A).expect("next");
        assert_eq!(next("t1"), None, "reason: next_under_another_major");
        writes(&h, &of("t2").id, A);
        assert_eq!(next("t1"), Some(of("t2").id), "reason: not_its_next");
    }

    // DSP-again (18992 讀取碼 r1 L1, N2) after a 重拆 the new item has the words, and the old one
    // neither a card nor a timeline
    #[test]
    fn an_item_of_the_breakdown_before_has_no_card_and_no_timeline() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let old = h.id(&p, "s1");
        ok(h.seat(A, &submit(&p, 1, tree(), "b2")));
        let new = h.id(&p, "s1");
        assert_ne!(old, new, "precondition: the_same_item");
        let card = |id: &str| {
            let db = Ok(h.db.clone());
            crate::dev_flow_card::card_answer(true, db, &h.store, id, &|_| None)
        };
        let line = |id: &str| {
            let db = Ok(h.db.clone());
            crate::dev_flow_timeline::timeline_answer(true, db, &h.store, id, &HashMap::new())
        };
        assert_eq!(ok(card(&new))["ask"]["rows"][0]["quote"], "付款要串綠界。");
        assert_eq!(ok(line(&new))["counts"]["words"], 1);
        let gone = (StatusCode::NOT_FOUND, "not_found".to_owned());
        assert_eq!(code(&card(&old)), gone);
        assert_eq!(
            code(&line(&old)),
            gone,
            "reason: a_timeline_of_what_is_not_there"
        );
        // a page left open on the old one writes no note nobody would read (18992 r2 L2)
        let note = |id: &str, k: &str| {
            let b = json!({
                "type": crate::dev_flow_notes::NOTE_ADD, "item": id, "text": "blue", "idem_key": k,
            });
            h.flow_act(FlowAct::NoteAdd, &b)
        };
        assert_eq!(code(&note(&old, "n1")), gone, "reason: a_note_nobody_reads");
        ok(note(&new, "n2"));
    }

    // DSP-line (3.3.3 做法 r3 §4; 18992 讀取碼 r1 M1) the 紀錄 has the person's words the
    // breakdown names for the item itself and when the draft was agreed to, each once; a task
    // that names none has neither (the card shows those of the item above)
    #[test]
    fn the_timeline_has_the_words_and_the_agreed_draft_once() {
        let h = here();
        let p = h.ready(&[A]);
        let mut items = tree();
        // two items name the same row
        items[4]["from_rows"] = json!(["dfq_1", "dfq_2"]);
        ok(h.seat(A, &submit(&p, 1, items, "b1")));
        let read = |k: &str| {
            let db = Ok(h.db.clone());
            let id = h.id(&p, k);
            ok(crate::dev_flow_timeline::timeline_answer(
                true,
                db,
                &h.store,
                &id,
                &HashMap::new(),
            ))
        };
        let s1 = read("s1");
        assert_eq!(s1["counts"]["words"], 1, "reason: not_what_was_said");
        assert_eq!(s1["counts"]["agree"], 1, "reason: not_when_agreed");
        let lines = s1["lines"].as_array().expect("reason: no_lines");
        let said = lines.iter().find(|l| l["what"] == "said");
        assert_eq!(said.expect("reason: no_said")["text"], "付款要串綠界。");
        let agreed = lines.iter().find(|l| l["what"] == "draft_ok");
        let agreed = agreed.expect("reason: no_draft_ok");
        assert_eq!(
            (&agreed["by"], &agreed["version"]),
            (&json!(PERSON), &json!(1))
        );
        let o = read("o");
        assert_eq!(o["counts"]["words"], 2, "reason: the_same_words_twice");
        assert_eq!(o["counts"]["agree"], 1);
        let t1 = read("t1");
        assert_eq!(
            t1["counts"]["words"], 0,
            "reason: the_words_of_the_item_above"
        );
        assert_eq!(t1["counts"]["agree"], 0);
    }

    // DSP1 (5.1.1) the breaker's breakdown is the four layers: the tree now reads them with
    // their keys, rows and part; more than 3 lines of 怎麼試 are taken and marked 太大; a
    // shared_base item goes first among its siblings with an order_hint; one event; all of it
    // there after a reopen
    #[test]
    fn a_breakdown_from_the_breaker_is_four_layers_and_reads_again() {
        let h = here();
        let p = h.ready(&[A]);
        let mut items = tree();
        items[2]["shared_base"] = json!(true);
        items[7]["how_to_test"] = json!(["一", "二", "三", "四"]);
        let v = ok(h.seat(A, &submit(&p, 1, items, "b1")));
        assert_eq!(v["breakdown"]["version"], 1);
        assert_eq!(
            v["order_hint"][0]["kept"],
            json!(["m2", "m1"]),
            "reason: no_order_hint"
        );
        let view = h.view(&p);
        assert_eq!(
            keys_of(&view),
            ["o", "m2", "m1", "s1", "s2", "t1", "t2", "t3"],
            "reason: not_four_layers"
        );
        let levels: Vec<i64> = view["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|i| i["level"].as_i64().unwrap_or(0))
            .collect();
        assert_eq!(levels, [1, 2, 2, 3, 3, 4, 4, 4]);
        let s1 = &view["items"][3];
        assert_eq!(s1["from_rows"], json!(["dfq_1"]));
        assert_eq!(s1["part"], "s1 那一部分");
        assert_eq!(
            view["items"][7]["too_big"], true,
            "reason: too_big_not_marked"
        );
        assert_eq!(view["items"][5]["too_big"], false);
        assert_eq!(view["totals"]["tasks"], 3);
        assert_eq!(view["totals"]["minutes"], 90);
        let agg = crate::dev_flow::aggregate_of(&p);
        let events = h.store.events_of(&agg, 0, 50).expect("events");
        let made = events
            .iter()
            .filter(|e| e.event_type == BREAKDOWN_MADE)
            .count();
        assert_eq!(made, 1, "reason: not_one_event");
        // reopened, the tree is there as it was
        let path = h.db.path().to_owned();
        let before = h.db.split_view(&p).expect("view");
        drop(h.keeper);
        drop(h.db);
        let db = crate::dev_flow::open_at(&path).expect("reopen");
        assert_eq!(
            db.split_view(&p).expect("view"),
            before,
            "reason: breakdown_lost"
        );
    }

    // DSP2 (5.1.1 第 1 條, R33) a minor item names rows of this draft version: none, or a row
    // only an older version had, is 400 with the key and the rule
    #[test]
    fn a_minor_item_names_rows_of_this_draft_version() {
        let h = here();
        let p = h.ready(&[A]);
        let mut items = tree();
        items[3]["from_rows"] = json!([]);
        let got = h.seat(A, &submit(&p, 1, items, "b1"));
        assert_eq!(
            code(&got),
            (StatusCode::BAD_REQUEST, "breakdown_invalid".to_owned())
        );
        let v = got.expect("answer").1;
        assert_eq!(
            (v["key"].clone(), v["rule"].clone()),
            (json!("s1"), json!("from_rows"))
        );
        assert_eq!(v["index"], 3);
        // q1 is left out of version 2: naming it is naming an older version's row
        h.point(&p, "dfq_1", 2, POINT_NOT_THIS, "付款要串綠界。");
        h.point(&p, "dfq_3", 1, POINT_DECIDED, "要能退款。");
        let v2 = h.confirmed(&p, "dfd_2");
        let mut items = tree();
        items[4]["from_rows"] = json!(["dfq_2", "dfq_3"]);
        let got = h.seat(A, &submit(&p, v2, items, "b2"));
        let v = got.expect("answer").1;
        assert_eq!(v["rule"], "from_rows_not_in_draft", "reason: old_row_taken");
        assert_eq!(v["key"], "s1");
        let old = h.seat(A, &submit(&p, 1, tree(), "b3"));
        assert_eq!(
            code(&old),
            (StatusCode::CONFLICT, "draft_changed".to_owned())
        );
        assert!(
            h.db.breakdown(&p, 1).expect("read").is_none(),
            "reason: written"
        );
    }

    // DSP3 (做法 r3 §1; 18992 r1 N1) the breaker only, a member of the thread now: another seat
    // and the page are 403 not_breaker; the page names a member only
    #[test]
    fn only_the_breaker_hands_in_the_breakdown() {
        let h = here();
        let p = h.ready(&[A, B]);
        let not = (StatusCode::FORBIDDEN, "not_breaker".to_owned());
        assert_eq!(
            code(&h.seat(B, &submit(&p, 1, tree(), "b1"))),
            not,
            "reason: other_seat"
        );
        assert_eq!(
            code(&h.page(&submit(&p, 1, tree(), "b2"))),
            not,
            "reason: page_hands_in"
        );
        let set = |seat: &str, k: &str| json!({ "type": BREAKER_SET, "project": p, "seat": seat, "idem_key": k });
        let out = h.page(&set("seat_c1", "k1"));
        assert_eq!(
            code(&out),
            (StatusCode::BAD_REQUEST, "breaker_not_member".to_owned())
        );
        // let in by the person in the same press; one that is not open is not
        crate::dev_flow_api::tests::seat_in(&h.store, "seat_c1");
        let mut join = set("seat_c1", "k3");
        join["join"] = json!(true);
        assert_eq!(ok(h.page(&join))["breaker"]["seat"], "seat:seat_c1");
        join["seat"] = json!("seat_never");
        join["idem_key"] = json!("k4");
        let gone = (StatusCode::CONFLICT, "seat_not_open".to_owned());
        assert_eq!(code(&h.page(&join)), gone, "reason: nobody_let_in");
        // nor one that could not hand a breakdown in: read-only, of the machine, of no such tool
        let unable = [("claude", "safe"), ("claude", "host"), ("grok", "work")];
        for (i, (brand, mode)) in unable.into_iter().enumerate() {
            let s = format!("seat_u{i}");
            crate::dev_flow_api::tests::seat_as(&h.store, &s, brand, mode);
            join["seat"] = json!(s);
            join["idem_key"] = json!(format!("u{i}"));
            let no = (StatusCode::BAD_REQUEST, "breaker_cannot_break".to_owned());
            assert_eq!(code(&h.page(&join)), no, "reason: let_in {brand} {mode}");
            let member = format!("seat:{s}");
            let there = h.cx().member_now(THREAD, &member);
            assert!(!there, "reason: in_the_talk_all_the_same {brand} {mode}");
        }
        ok(h.page(&set(B, "k2")));
        assert_eq!(
            code(&h.seat(A, &submit(&p, 1, tree(), "b3"))),
            not,
            "reason: old_breaker"
        );
        ok(h.seat(B, &submit(&p, 1, tree(), "b4")));
        assert_eq!(h.view(&p)["breaker"]["seat"], format!("seat:{B}"));
        assert_eq!(h.view(&p)["breaker"]["member"], true);
    }

    // DSP4 (aeb5c r1 M2) every row of the draft is named or skipped with a why: one neither is
    // 400 row_dropped with the row; skipped, it is taken and the page has the why
    #[test]
    fn a_row_neither_broken_down_nor_skipped_is_refused() {
        let h = here();
        let p = h.ready(&[A]);
        let mut items = tree();
        items[4]["from_rows"] = json!(["dfq_1"]);
        let got = h.seat(A, &submit(&p, 1, items.clone(), "b1"));
        assert_eq!(
            code(&got),
            (StatusCode::BAD_REQUEST, "row_dropped".to_owned())
        );
        assert_eq!(
            got.expect("answer").1["rows"],
            json!(["dfq_2"]),
            "reason: row_dropped"
        );
        let mut body = submit(&p, 1, items, "b2");
        body["rows_skipped"] = json!([{ "row": "dfq_2", "why": "發票下一版做" }]);
        ok(h.seat(A, &body));
        let skipped = &h.view(&p)["breakdown"]["rows_skipped"];
        assert_eq!(skipped, &json!([{ "row": "dfq_2", "why": "發票下一版做" }]));
    }

    // DSP5 (18992 r1 L2, R29) the limits: 501 items, a name of 201 characters, 6001 minutes, a
    // level not of the four, an unknown key: 400, and no table has a row more
    #[test]
    fn a_breakdown_past_its_limits_is_refused_and_nothing_is_written() {
        let h = here();
        let p = h.ready(&[A]);
        let mut many = tree();
        for n in 0..ITEMS_MAX {
            many.push(item(&format!("x{n}"), Some("s2"), "task"));
        }
        let rule = |items: Vec<Value>, k: &str| {
            let got = h.seat(A, &submit(&p, 1, items, k));
            assert_eq!(
                got.as_ref().map(|r| r.0).ok(),
                Some(StatusCode::BAD_REQUEST)
            );
            text(&got.expect("answer").1["rule"])
        };
        assert_eq!(rule(many, "b1"), "items", "reason: items_not_capped");
        let mut long = tree();
        long[1]["name"] = json!("長".repeat(NAME_MAX + 1));
        assert_eq!(rule(long, "b2"), "name");
        let mut slow = tree();
        slow[5]["minutes"] = json!(MINUTES_MAX + 1);
        assert_eq!(rule(slow, "b3"), "minutes");
        let mut odd = tree();
        odd[5]["level"] = json!("subtask");
        assert_eq!(rule(odd, "b4"), "level");
        let mut under = tree();
        under[5]["parent_key"] = json!("m1");
        assert_eq!(rule(under, "b5"), "parent_level");
        let mut extra = submit(&p, 1, tree(), "b6");
        extra["items"][0]["owner"] = json!("me");
        let got = h.seat(A, &extra);
        assert_eq!(
            code(&got),
            (StatusCode::BAD_REQUEST, "unknown_field".to_owned())
        );
        assert!(
            h.db.breakdown(&p, 1).expect("read").is_none(),
            "reason: written"
        );
        assert!(h.view(&p)["items"].as_array().expect("items").is_empty());
    }

    // DSP6 (r3) 要先有: an unknown key, the item's parent, a round are 400; one in force is read
    // with the tree; the page names another, a seat may not, a round by the page is 400 too
    #[test]
    fn needs_are_keys_of_the_tree_and_never_a_round() {
        let h = here();
        let p = h.ready(&[A]);
        let with = |i: usize, needs: Value| {
            let mut items = tree();
            items[i]["needs"] = needs;
            items
        };
        let rule_of = |got: Said| text(&got.expect("answer").1["rule"]);
        let unknown = h.seat(A, &submit(&p, 1, with(5, json!(["zz"])), "b1"));
        assert_eq!(rule_of(unknown), "needs_unknown");
        let parent = h.seat(A, &submit(&p, 1, with(5, json!(["s1"])), "b2"));
        assert_eq!(rule_of(parent), "needs_related");
        let mut round = with(5, json!(["t3"]));
        round[7]["needs"] = json!(["t1"]);
        let got = h.seat(A, &submit(&p, 1, round, "b3"));
        assert_eq!(
            code(&got),
            (StatusCode::BAD_REQUEST, "needs_cycle".to_owned())
        );
        assert!(got.expect("answer").1["round"]
            .as_array()
            .is_some_and(|r| r.len() == 3));
        ok(h.seat(A, &submit(&p, 1, with(5, json!(["t3"])), "b4")));
        let (t1, t2, t3) = (h.id(&p, "t1"), h.id(&p, "t2"), h.id(&p, "t3"));
        let needs = h.view(&p)["needs"].clone();
        assert_eq!(needs[0]["item"], json!(t1));
        assert_eq!(needs[0]["needs"], json!(t3));
        let set = |a: &str, b: &str, k: &str| json!({ "type": NEEDS_SET, "item": a, "needs": b, "idem_key": k });
        ok(h.page(&set(&t2, &t3, "n1")));
        let back = h.page(&set(&t3, &t1, "n2"));
        assert_eq!(
            code(&back),
            (StatusCode::BAD_REQUEST, "needs_cycle".to_owned())
        );
        let seat = h.seat(A, &set(&t3, &t2, "n3"));
        assert_eq!(code(&seat), (StatusCode::FORBIDDEN, "page_only".to_owned()));
        assert_eq!(h.view(&p)["needs"].as_array().map(Vec::len), Some(2));
    }

    // DSP7 (5.1.1 重拆; 18992 r1 L1) a second breakdown is version 2: the tree now is its items
    // only, version 1 still reads; once a task is claimed, 重拆 is 409 already_started
    #[test]
    fn the_tree_now_is_the_latest_breakdown_and_a_claim_closes_it() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let first = h.id(&p, "t1");
        let mut items = tree();
        items.push(item("t4", Some("s2"), "task"));
        let v = ok(h.seat(A, &submit(&p, 1, items, "b2")));
        assert_eq!(v["breakdown"]["version"], 2);
        let now = h.view(&p);
        assert_eq!(
            now["items"].as_array().map(Vec::len),
            Some(9),
            "reason: two_versions"
        );
        assert_ne!(h.id(&p, "t1"), first, "reason: old_item_in_tree");
        let tree_now = current_tree(&h.db, &p).expect("tree").expect("project");
        assert_eq!(tree_now.items.len(), 9, "reason: tree_reads_every_item");
        let old = ok(read_answer(&h.cx(), &p, Some(1)));
        assert_eq!(
            old["items"].as_array().map(Vec::len),
            Some(8),
            "reason: old_version_lost"
        );
        // 18992 REVIEW 5.1 碼 N1: version 1's item moves nothing
        let old_parent = h.db.item(&first).expect("read").and_then(|i| i.parent);
        let mv = json!({
            "type": ITEM_MOVE, "item": first, "parent": old_parent, "position": 1,
            "tree_rev": h.tree_rev(&p), "idem_key": "mv1",
        });
        let not_current = (StatusCode::CONFLICT, "not_current".to_owned());
        assert_eq!(code(&h.moved(&mv)), not_current, "reason: old_item_moved");
        // a claim on version 1's task is not of the tree now; one on version 2's closes 重拆
        let claim = |id: &str, item: &str| NewTicket {
            id: id.to_owned(),
            item: item.to_owned(),
            kind: TicketKind::Claim,
            body: "claim".to_owned(),
            at: AT.to_owned(),
        };
        let old_claim =
            h.db.file_ticket(
                claim("dft_1", &first),
                Filer::Person,
                key(PAGE, "c1"),
                kept,
                |t| t.id.clone(),
            )
            .expect("file");
        assert_eq!(old_claim, Wrote::Refused(FlowRefused::NotCurrent));
        let t1 = h.id(&p, "t1");
        let filed =
            h.db.file_ticket(
                claim("dft_2", &t1),
                Filer::Person,
                key(PAGE, "c2"),
                kept,
                |t| t.id.clone(),
            )
            .expect("file");
        assert!(matches!(filed, Wrote::New(_)), "reason: claim_not_filed");
        let again = h.seat(A, &submit(&p, 1, tree(), "b3"));
        assert_eq!(
            code(&again),
            (StatusCode::CONFLICT, "already_started".to_owned())
        );
        assert!(
            h.db.breakdown(&p, 3).expect("read").is_none(),
            "reason: written"
        );
    }

    // DSP8 (5.1.1 第 2 條, R24) 確認怎麼試 asks the owner's window and locks the minor item's
    // 怎麼試; a breakdown that changes it is 403 how_to_test_locked, one that keeps it is taken
    #[test]
    fn a_confirmed_how_to_test_is_not_the_ais_to_change() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let s1 = h.id(&p, "s1");
        let sha = text(&h.view(&p)["items"][3]["tests_sha256"]);
        let body = json!({ "type": TESTS_CONFIRM, "item": s1, "sha256": sha, "idem_key": "c1" });
        let got = h.page(&body);
        let ticket = match &got {
            Ok((StatusCode::ACCEPTED, v)) => text(&v["ticket"]),
            other => panic!("reason: not_asked {:?}", code(other)),
        };
        let shown = h.says.shown.lock().expect("shown").clone();
        assert!(
            shown.iter().any(|s| s.contains(TESTS_WORDS)),
            "reason: window_words"
        );
        let mut again = body.clone();
        again["ticket"] = json!(ticket);
        ok(h.page(&again));
        assert_eq!(h.view(&p)["items"][3]["tests_locked"], true);
        let mut changed = tree();
        changed[3]["how_to_test"] = json!(["改過的試法"]);
        let got = h.seat(A, &submit(&p, 1, changed, "b2"));
        assert_eq!(
            code(&got),
            (StatusCode::FORBIDDEN, "how_to_test_locked".to_owned())
        );
        ok(h.seat(A, &submit(&p, 1, tree(), "b3")));
        assert_eq!(
            h.view(&p)["items"][3]["tests_locked"],
            true,
            "reason: lock_not_kept"
        );
        // 18992 REVIEW 5.1 碼 N2: 怎麼試 changed on the page since is not locked, on the page
        // nor for a breakdown
        let s1 = h.id(&p, "s1");
        let rev = h.db.item(&s1).expect("read").expect("s1").rev;
        let e = ItemEdit {
            id: s1.clone(),
            rev,
            name: None,
            how_to_test: Some("人改過的試法".to_owned()),
            est_min: None,
            tests: None,
        };
        let edited = h.db.edit_item(e, key(PAGE, "e1"), kept, |i| i.id.clone());
        assert!(matches!(edited, Ok(Wrote::New(_))), "reason: not_edited");
        assert_eq!(
            h.view(&p)["items"][3]["tests_locked"],
            false,
            "reason: lock_after_edit"
        );
        let mut anew = tree();
        anew[3]["how_to_test"] = json!(["AI 的新試法"]);
        let taken = h.seat(A, &submit(&p, 1, anew, "b4"));
        assert_eq!(
            code(&taken).0,
            StatusCode::OK,
            "reason: lock_kept_after_edit"
        );
        let task = h.id(&p, "t1");
        let not = json!({ "type": TESTS_CONFIRM, "item": task, "sha256": sha, "idem_key": "c2" });
        assert_eq!(
            code(&h.page(&not)),
            (StatusCode::BAD_REQUEST, "not_minor".to_owned())
        );
    }

    // DSP9 (5.1.2) 1.2 before 1.1 among the same parent: the order is the tree's after a reopen;
    // to another parent is 400 move_across_parents; at an old tree_rev 409 revision_mismatch
    #[test]
    fn a_broken_down_item_moves_among_its_siblings_only() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (t1, t2, rev) = (h.id(&p, "t1"), h.id(&p, "t2"), h.tree_rev(&p));
        let s1 = h.id(&p, "s1");
        let mv = |item: &str, parent: &str, rev: i64, k: &str| {
            json!({
                "type": ITEM_MOVE, "item": item, "parent": parent, "position": 1,
                "tree_rev": rev, "idem_key": k,
            })
        };
        ok(h.moved(&mv(&t2, &s1, rev, "m1")));
        assert_eq!(
            keys_of(&h.view(&p))[5..7],
            ["t2".to_owned(), "t1".to_owned()]
        );
        let stale = h.moved(&mv(&t1, &s1, rev, "m2"));
        assert_eq!(
            code(&stale),
            (StatusCode::CONFLICT, "revision_mismatch".to_owned())
        );
        let s2 = h.id(&p, "s2");
        let across = h.moved(&mv(&t1, &s2, h.tree_rev(&p), "m3"));
        assert_eq!(
            code(&across),
            (StatusCode::BAD_REQUEST, "move_across_parents".to_owned())
        );
        let path = h.db.path().to_owned();
        drop(h.keeper);
        drop(h.db);
        let db = crate::dev_flow::open_at(&path).expect("reopen");
        let ids: Vec<String> = current_tree(&db, &p)
            .expect("tree")
            .expect("project")
            .items
            .into_iter()
            .filter(|i| i.parent.as_deref() == Some(s1.as_str()))
            .map(|i| i.id)
            .collect();
        assert_eq!(ids, [t2, t1], "reason: order_lost");
    }

    // DSP10 (5.1.3) 先不做 a major: it and all under it go aside, the totals say so; a task the
    // person put aside under it is 409 parent_deferred; 加回來 puts the major back at its place
    #[test]
    fn a_deferred_major_takes_all_under_it_and_comes_back_to_its_place() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (m1, t1) = (h.id(&p, "m1"), h.id(&p, "t1"));
        ok(h.page(&defer(&t1, h.tree_rev(&p), "d0")));
        let mut body = defer(&m1, h.tree_rev(&p), "d1");
        body["reason"] = json!("先做發票");
        ok(h.page(&body));
        let v = h.view(&p);
        assert_eq!(deferred(&v, "m1").expect("m1")["reason"], "先做發票");
        assert_eq!(v["totals"]["tasks"], 1, "reason: under_not_aside");
        assert_eq!(v["totals"]["deferred"], 2);
        assert_eq!(v["totals"]["deferred_minutes"], 60);
        let child = h.page(&undefer(&t1, h.tree_rev(&p), "u1"));
        assert_eq!(
            code(&child),
            (StatusCode::CONFLICT, "parent_deferred".to_owned())
        );
        ok(h.page(&undefer(&m1, h.tree_rev(&p), "u2")));
        let v = h.view(&p);
        assert!(deferred(&v, "m1").is_none(), "reason: not_back");
        assert_eq!(
            keys_of(&v)[1..3],
            ["m1".to_owned(), "m2".to_owned()],
            "reason: place"
        );
        assert_eq!(v["totals"]["tasks"], 2);
        assert!(deferred(&v, "t1").is_some(), "reason: own_defer_lost");
        let seat = h.seat(A, &defer(&m1, h.tree_rev(&p), "d2"));
        assert_eq!(code(&seat), (StatusCode::FORBIDDEN, "page_only".to_owned()));
    }

    // DSP11 (aeb5c r1 M3) every task of a minor put aside: the minor (and the major it was the
    // only one of) goes aside as the flow's own; 加回來 of one task brings them back with it,
    // the other task stays aside
    #[test]
    fn a_task_brought_back_brings_back_the_minor_the_flow_put_aside() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (t1, t2) = (h.id(&p, "t1"), h.id(&p, "t2"));
        ok(h.page(&defer(&t1, h.tree_rev(&p), "d1")));
        ok(h.page(&defer(&t2, h.tree_rev(&p), "d2")));
        let v = h.view(&p);
        let s1 = deferred(&v, "s1").expect("reason: minor_not_aside");
        assert_eq!(s1["who"], BY_FLOW);
        assert_eq!(s1["reason"], aib_store::flow::WHY_ALL_TASKS);
        let back = ok(h.page(&undefer(&t1, h.tree_rev(&p), "u1")));
        assert_eq!(
            back["defers"].as_array().map(Vec::len),
            Some(3),
            "reason: minor_not_back"
        );
        let v = h.view(&p);
        assert!(deferred(&v, "s1").is_none(), "reason: minor_still_aside");
        assert!(deferred(&v, "m1").is_none(), "reason: major_still_aside");
        assert!(deferred(&v, "t1").is_none());
        assert!(deferred(&v, "t2").is_some(), "reason: other_task_back");
    }

    // DSP12 (aeb5c r1 L1) one major stays: the last major put aside, or a task whose 先不做
    // would take the last major with it, is 409 last_major and no row is written
    #[test]
    fn the_last_major_stays_even_through_the_flows_own() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let m1 = h.id(&p, "m1");
        ok(h.page(&defer(&m1, h.tree_rev(&p), "d1")));
        let rows = h.view(&p)["defers"].as_array().map(Vec::len);
        let m2 = h.id(&p, "m2");
        let last = h.page(&defer(&m2, h.tree_rev(&p), "d2"));
        assert_eq!(code(&last), (StatusCode::CONFLICT, "last_major".to_owned()));
        let t3 = h.id(&p, "t3");
        let through = h.page(&defer(&t3, h.tree_rev(&p), "d3"));
        let last_major = (StatusCode::CONFLICT, "last_major".to_owned());
        assert_eq!(
            code(&through),
            last_major,
            "reason: cascade_took_the_last_major"
        );
        assert_eq!(
            h.view(&p)["defers"].as_array().map(Vec::len),
            rows,
            "reason: written"
        );
    }

    // DSP13 (aeb5c r1 M1; 18992 r1 L3) a task a seat works in 第 3 格: 409 item_running with
    // the cell until the person confirms; then its span ends interrupted in the 先不做's own
    // write, the seat gets 請停, a later ticket is 409 item_deferred and no held step moves it;
    // 加回來 opens 第 3 格 again
    #[test]
    fn a_task_worked_now_is_stopped_and_comes_back_to_its_cell() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let t1 = h.id(&p, "t1");
        h.working(&t1, REVIEW, A);
        let rev = h.tree_rev(&p);
        let asked = h.page(&defer(&t1, rev, "d1"));
        assert_eq!(
            code(&asked),
            (StatusCode::CONFLICT, "item_running".to_owned())
        );
        assert_eq!(
            asked.expect("answer").1["running"][0]["n"],
            3,
            "reason: not_cell_3"
        );
        assert_eq!(
            h.db.open_spans().expect("spans").len(),
            1,
            "reason: ended_unasked"
        );
        let mut sure = defer(&t1, rev, "d2");
        sure["running_ok"] = json!(true);
        let v = ok(h.page(&sure));
        assert_eq!(v["stopped"][0]["cell"], REVIEW);
        assert!(
            h.db.open_spans().expect("spans").is_empty(),
            "reason: span_runs"
        );
        let run = format!("{}{t1}", crate::dev_flow_api::RUN_PREFIX);
        let spans = h.db.spans_of(&run).expect("spans");
        assert_eq!(spans[0].result.as_deref(), Some(INTERRUPTED));
        let notes = h.notes();
        assert_eq!(notes.len(), 1, "reason: no_stop");
        assert_eq!(notes[0].seat, A);
        assert!(
            notes[0].text.contains("你正在做「審成果(另一個 AI)」"),
            "reason: stop_without_cell {}",
            notes[0].text
        );
        let t = NewTicket {
            id: "dft_9".to_owned(),
            item: t1.clone(),
            kind: TicketKind::Done,
            body: "done".to_owned(),
            at: AT.to_owned(),
        };
        let filed =
            h.db.file_ticket(
                t,
                Filer::Seat(A.to_owned()),
                key("seat:a", "t9"),
                kept,
                |t| t.id.clone(),
            )
            .expect("file");
        assert_eq!(filed, Wrote::Refused(FlowRefused::ItemDeferred));
        // a step held for space does not move a task put aside either
        let held = StepWrite {
            after: h.db.last_step(&t1).expect("step").map(|s| s.id),
            step: StepRow {
                id: "dfm_held".to_owned(),
                item: t1.clone(),
                from_cell: REVIEW.to_owned(),
                to_cell: CODE.to_owned(),
                ruleset: "r1".to_owned(),
                ruleset_version: 1,
                ticket: None,
                prompt: String::new(),
                at: AT.to_owned(),
            },
            close: Vec::new(),
            open: Vec::new(),
            lang: None,
            own: None,
            backfill: None,
            gate: None,
            tested: None,
            over: Vec::new(),
        };
        assert!(
            !h.db.move_step(held).expect("step"),
            "reason: held_step_moved"
        );
        let back = ok(h.page(&undefer(&t1, h.tree_rev(&p), "u1")));
        assert_eq!(back["resumed"][0]["n"], 3, "reason: not_back_in_cell_3");
        let open = h.db.open_spans().expect("spans");
        assert_eq!(
            (open[0].cell.as_str(), open[0].who.clone()),
            (REVIEW, format!("seat:{A}"))
        );
        // its seat is called by what it is to do now (the desk), never by a letter of this act's
        assert!(h.notes().is_empty(), "reason: told_twice");
    }

    // DSP14 (5.1.1) a confirmed draft's fixed words name its ids and the act, never a word of
    // the talk (R32)
    #[test]
    fn the_breaker_is_told_with_ids_only() {
        let h = here();
        let p = h.ready(&[A]);
        let n = split_note(&h.cx(), &h.db, &p)
            .expect("note")
            .expect("reason: no_note");
        assert_eq!(n.seat, A);
        assert_eq!(n.key, format!("{SPLIT_KEY_PREFIX}dfd_1"));
        assert!(n.text.contains(BREAKDOWN_SUBMIT) && n.text.contains("dfd_1"));
        // it has one tool, and no `do` but the ones that tool lists
        for word in n.text.split("do=").skip(1) {
            let name: String = (word.chars())
                .take_while(|c| c.is_ascii_lowercase() || *c == '_')
                .collect();
            let known = crate::dev_flow_tool::DOS.iter().any(|d| d.name == name);
            assert!(known, "reason: no_such_do {name}");
        }
        for what in ["do=talk_read", "do=breakdown"] {
            assert!(n.text.contains(what), "reason: not_told {what}");
        }
        assert!(!n.text.contains("綠界"), "reason: talk_words_in_note");
        ok(h.page(&json!({ "type": BREAKDOWN_ASK, "project": p, "idem_key": "a1" })));
        assert_eq!(h.notes().len(), 1, "reason: ask_not_sent");
    }

    /// A seat as the page opens it.
    fn opened_as(h: &Here, id: &str, provider: &str, mode: &str) {
        let seat = aib_store::Seat {
            seat_id: id.to_owned(),
            name: id.to_owned(),
            state: "CREATED".to_owned(),
            revision: 1,
            created_at: AT.to_owned(),
            updated_at: AT.to_owned(),
        };
        let meta = aib_store::SeatMeta {
            seat_id: id.to_owned(),
            provider: provider.to_owned(),
            role: None,
            cwd: "x".to_owned(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: None,
            brain_route: None,
            updated_at: AT.to_owned(),
            mode: Some(mode.to_owned()),
            axis_id: None,
            cabin: None,
        };
        let made = aib_store::NewEvent {
            event_id: format!("evt_{id}"),
            aggregate_type: "seat".to_owned(),
            aggregate_id: id.to_owned(),
            sequence: 1,
            event_type: "seat.created".to_owned(),
            correlation_id: None,
            occurred_at: AT.to_owned(),
            payload: json!({}),
        };
        let got = h
            .store
            .create_seat_with_meta(seat, meta, made, None, 201, json!({}));
        assert!(got.is_ok(), "precondition: seat");
    }

    // DSP21 (DNW82) one that collects with no tool of the flow (a talk the person writes the points
    // of) breaks nothing down: the first member that has the tool does, and is the one told; with
    // none, it is said; one that has none is not named, and one named while a draft waits is told
    #[test]
    fn who_breaks_it_down_is_one_that_can() {
        let h = here();
        opened_as(&h, "seat_n0", "claude", "safe");
        opened_as(&h, "seat_n1", "claude", "safe");
        opened_as(&h, "seat_y1", "claude", "work");
        opened_as(&h, "seat_y2", "claude", "work");
        let p = h.ready(&["seat_n0", "seat_n1", "seat_y1", "seat_y2"]);
        let v = h.view(&p);
        assert_eq!(
            v["breaker"]["seat"], "seat:seat_y1",
            "reason: one_that_cannot"
        );
        assert_eq!(v["breaker"]["can"], true);
        assert_eq!(v["to_break"], true, "reason: nothing_to_ask_for");
        assert_eq!(v["can_break"], json!(["seat_y1", "seat_y2"]));
        let n = split_note(&h.cx(), &h.db, &p).expect("note");
        assert_eq!(n.expect("note").seat, "seat_y1", "reason: told_another");
        let set =
            |s: &str, k: &str| json!({"type": BREAKER_SET, "project": p, "seat": s, "idem_key": k});
        let no = code(&h.page(&set("seat_n1", "s1")));
        assert_eq!(no.1, "breaker_cannot_break", "reason: named_all_the_same");
        assert!(h.notes().is_empty(), "reason: told_when_refused");
        ok(h.page(&set("seat_y2", "s2")));
        let told = h.notes();
        assert_eq!(told.len(), 1, "reason: named_and_not_told");
        assert_eq!(told[0].seat, "seat_y2");
        ok(h.page(&set("seat_y2", "s2")));
        assert!(h.notes().is_empty(), "reason: told_twice");
        ok(h.seat("seat_y2", &submit(&p, 1, tree(), "b1")));
        let v = h.view(&p);
        assert_eq!(v["to_break"], false, "reason: asked_again_for_it");
        let left = v["tests_unconfirmed"].as_array().map(Vec::len);
        assert!(
            left > Some(0),
            "reason: team_made_with_no_word_of_it {left:?}"
        );
        ok(h.page(&set("seat_y1", "s3")));
        assert!(h.notes().is_empty(), "reason: told_with_nothing_to_break");
    }

    // DSP22 (DNW82) nobody in the talk has the tool: it is said, not waited for
    #[test]
    fn nobody_that_can_break_it_down_is_said() {
        let h = here();
        opened_as(&h, "seat_n0", "claude", "safe");
        let p = h.ready(&["seat_n0"]);
        let v = h.view(&p);
        assert_eq!(v["breaker"]["seat"], "seat:seat_n0");
        assert_eq!(v["breaker"]["can"], false, "reason: waited_for_for_ever");
        assert_eq!(v["can_break"], json!([]));
    }

    // DSP15 the one table of who may send which, and every act on the page's list and the
    // capabilities
    #[test]
    fn every_act_is_listed_once_with_who_may_send_it() {
        for act in SplitAct::ALL {
            assert_eq!(SplitAct::of(&json!({ "type": act.name() })), Some(act));
            assert!(crate::dev_flow_api::ACTS.contains(&act.name()));
            assert!(crate::seat_input::PAGE_ACTS.contains(&act.name()));
            let seat = seat_refusal(&json!({ "type": act.name() }));
            assert_eq!(seat.is_none(), who_may(act) == SplitWho::Breaker);
        }
        assert!(crate::dev_flow_api::READS.contains(&crate::guard::DEV_FLOW_PROJECT_BREAKDOWN));
        assert!(crate::guard::ROUTES.contains(&crate::guard::DEV_FLOW_PROJECT_BREAKDOWN));
    }

    // DSP16 the doc names every act and field of the breakdown that is there (`split_field`)
    #[test]
    fn every_split_act_and_field_in_the_doc_exists() {
        let doc = include_str!("../docs/dev-flow-api.md");
        let takes = [
            (BREAKDOWN_SUBMIT, SUBMIT_TAKES),
            (BREAKDOWN_ASK, ASK_TAKES),
            (BREAKER_SET, BREAKER_TAKES),
            (TESTS_CONFIRM, TESTS_TAKES),
            (ITEM_DEFER, DEFER_TAKES),
            (ITEM_SKIP, SKIP_TAKES),
            (ITEM_UNDEFER, UNDEFER_TAKES),
            (NEEDS_SET, NEEDS_TAKES),
            (BREAKDOWN_READ, READ_TAKES),
        ];
        let mut fields = 0;
        for span in doc.split('`').skip(1).step_by(2) {
            let Some(f) = span.strip_prefix("split_field ") else {
                continue;
            };
            let (act, field) = f.split_once('.').expect("reason: field_without_act");
            let t = takes.iter().find(|(a, _)| *a == act);
            let words = t
                .map(|(_, w)| w.replace(['(', ')'], ","))
                .unwrap_or_default();
            let named = words.split(',').any(|w| w.trim() == field);
            assert!(named, "reason: doc_field_missing {act}.{field}");
            fields += 1;
        }
        assert!(fields >= 20, "reason: doc_not_read");
        for (act, _) in takes {
            assert!(
                doc.contains(&format!("`act {act}`")),
                "reason: doc_act_missing {act}"
            );
        }
        assert!(doc.contains("`GET /api/v1/dev-flow/projects/{id}/breakdown`"));
    }

    // DSP17 (5.1.2, R16, R22) the page's breakdown: the route and every act, each word in four
    // languages, read again on the events, never on a timer, text only
    #[test]
    fn the_page_shows_the_breakdown_from_the_route_and_its_events() {
        let js = include_str!("../../../apps/web/dist/dev-flow-split.js");
        let html = include_str!("../../../apps/web/dist/dev-flow.html");
        assert!(
            html.contains("dev-flow-split.js"),
            "reason: page_not_loaded"
        );
        assert!(js.contains("/breakdown"), "reason: route_not_read");
        // Skip comes only from a page opened before 3.3.8; this page puts aside with Defer
        let skip = format!("'{}'", SplitAct::Skip.name());
        assert!(!js.contains(&skip), "reason: skip_still_sent");
        for act in SplitAct::ALL {
            if who_may(act) == SplitWho::PageOnly && act != SplitAct::Skip {
                assert!(
                    js.contains(&format!("'{}'", act.name())),
                    "reason: act {}",
                    act.name()
                );
            }
        }
        assert!(
            js.contains("'dev_flow.breakdown.made'"),
            "reason: event_not_read"
        );
        assert!(!js.contains("setInterval"), "reason: polls");
        assert!(!js.contains("innerHTML"), "reason: html_from_words");
        for lang in ["'zh-TW'", "'en'", "'ja'", "'ko'"] {
            assert!(js.contains(lang), "reason: lang {lang}");
        }
        assert!(
            js.contains("altKey") && js.contains("ArrowUp"),
            "reason: no_keys"
        );
        // 18992 REVIEW 5.1 碼 L2: 重拆 asks first, with what it clears
        let again = "    S.againAsk = true; draw();\n  });";
        assert!(js.contains(again), "reason: again_without_confirm");
        assert!(
            js.contains("fill(W.again_sure, { d, n })"),
            "reason: again_without_counts"
        );
        // the page's words are the glossary's ui.devflow.split.*, four languages each
        let glossary = include_str!("../../../docs/i18n/GLOSSARY-aib2.json");
        let g: Value = serde_json::from_str(glossary).expect("json");
        let terms = g["terms"].as_array().expect("terms");
        let mut n = 0;
        for t in terms.iter().filter(|t| {
            t["key"]
                .as_str()
                .is_some_and(|k| k.starts_with("ui.devflow.split."))
        }) {
            for lang in ["zh-TW", "en", "ja", "ko"] {
                let w = t[lang].as_str().expect("reason: term_without_lang");
                assert!(
                    js.contains(w),
                    "reason: page_word_differs {} {lang}",
                    t["key"]
                );
            }
            n += 1;
        }
        assert!(n >= 50, "reason: glossary_not_read");
    }

    // DSP18 (afb95 REVIEW ef01b0ff7 L1) the breaker and the draft aibd checked are read again
    // in the write: another breaker named, or a newer draft confirmed, between the checks and
    // the write is 409 and nothing is written
    #[test]
    fn a_breakdown_checked_before_a_new_breaker_or_draft_is_not_written() {
        let h = here();
        let p = h.ready(&[A, B]);
        let (db, q) = (h.db.clone(), p.clone());
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move || {
                let row = BreakerRow {
                    id: "dfk_between".to_owned(),
                    project: q,
                    breaker: format!("seat:{B}"),
                    set_by: PAGE.to_owned(),
                    at: AT.to_owned(),
                };
                let w = db.set_breaker(row, key(PAGE, "k-between"), kept, |b| b.id.clone());
                assert!(matches!(w, Ok(Wrote::New(_))), "reason: breaker_not_set");
            }));
        });
        let got = h.seat(A, &submit(&p, 1, tree(), "b1"));
        let changed = (StatusCode::CONFLICT, "breaker_changed".to_owned());
        assert_eq!(code(&got), changed, "reason: old_breaker_written");
        assert!(
            h.db.breakdown(&p, 1).expect("read").is_none(),
            "reason: written"
        );
        let (db, q) = (h.db.clone(), p.clone());
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move || {
                assert_eq!(confirm_next(&db, &q, "dfd_2"), 2, "reason: draft_not_made");
            }));
        });
        let got = h.seat(B, &submit(&p, 1, tree(), "b2"));
        let changed = (StatusCode::CONFLICT, "draft_changed".to_owned());
        assert_eq!(code(&got), changed, "reason: old_draft_written");
        assert!(
            h.db.breakdown(&p, 1).expect("read").is_none(),
            "reason: written"
        );
    }

    // DSP19 (afb95 REVIEW ef01b0ff7 L2) a breaker not in the thread now (the collector, gone
    // from it) hands in nothing: 403 not_breaker, nothing written
    #[test]
    fn a_breaker_out_of_the_thread_hands_in_nothing() {
        let h = here();
        let p = h.ready_as(A, &[B]);
        let got = h.seat(A, &submit(&p, 1, tree(), "b1"));
        let not = (StatusCode::FORBIDDEN, "not_breaker".to_owned());
        assert_eq!(code(&got), not, "reason: out_of_the_thread");
        assert!(
            h.db.breakdown(&p, 1).expect("read").is_none(),
            "reason: written"
        );
        assert_eq!(h.view(&p)["breaker"]["member"], false);
    }

    // DSP20 (afb95 REVIEW ef01b0ff7 L3) a seat's token sends none of the page's acts, naming
    // itself the breaker above all: each is 403 page_only and no row of the breakdown's tables
    // is written
    #[test]
    fn a_seat_token_sends_none_of_the_pages_acts() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b0")));
        let (s1, t1, t2) = (h.id(&p, "s1"), h.id(&p, "t1"), h.id(&p, "t2"));
        let rev = h.tree_rev(&p);
        let sha = text(&h.view(&p)["items"][3]["tests_sha256"]);
        let before = h.db.split_view(&p).expect("view");
        let page_only = (StatusCode::FORBIDDEN, "page_only".to_owned());
        for act in SplitAct::ALL {
            if who_may(act) != SplitWho::PageOnly {
                continue;
            }
            let mut body = match act {
                SplitAct::Submit => submit(&p, 1, tree(), "x"),
                SplitAct::Ask => json!({ "project": p }),
                SplitAct::BreakerSet => json!({ "project": p, "seat": A }),
                SplitAct::TestsConfirm => json!({ "item": s1, "sha256": sha }),
                SplitAct::Defer => json!({ "item": t1, "tree_rev": rev }),
                SplitAct::Skip => json!({ "item": t1, "rev": 1 }),
                SplitAct::Undefer => json!({ "item": t1, "tree_rev": rev }),
                SplitAct::NeedsSet => json!({ "item": t1, "needs": t2 }),
                SplitAct::Read => json!({ "project": p }),
            };
            body["type"] = json!(act.name());
            body["idem_key"] = json!(format!("s-{}", act.name()));
            let got = h.seat(A, &body);
            assert_eq!(code(&got), page_only, "reason: seat_sent {}", act.name());
        }
        assert_eq!(
            h.db.split_view(&p).expect("view"),
            before,
            "reason: written"
        );
    }

    // 2.4.5 T3 the tree now, to its breaker only: another member, the page, no such project, no
    // breaker yet and one put out of the thread are one and the same 403, and nothing is written
    #[test]
    fn the_breaker_alone_reads_the_tree() {
        let h = here();
        let p = h.ready(&[A, B]);
        let read = |p: &str| json!({ "type": BREAKDOWN_READ, "project": p });
        let none = ok(h.seat(A, &read(&p)));
        assert!(none["breakdown_version"].is_null(), "{none}");
        ok(h.seat(A, &submit(&p, 1, tree(), "b0")));
        let (t1, m1) = (h.id(&p, "t1"), h.id(&p, "m1"));
        ok(h.page(&defer(&m1, h.tree_rev(&p), "d0")));
        let before = h.db.split_view(&p).expect("view");
        let v = ok(h.seat(A, &read(&p)));
        assert_eq!(v["breakdown_version"], 1);
        let items = v["items"].as_array().expect("items");
        let had = before.as_ref().expect("a breakdown").items.len();
        assert_eq!(items.len(), had, "reason: items_left_out");
        let one = items.iter().find(|i| i["id"] == json!(t1)).expect("t1");
        assert_eq!(one["level"], "task");
        assert_eq!(one["deferred"], true, "reason: not_said_deferred");
        assert!(v.get("breaker").is_none() && v.get("defers").is_none());
        let refused = |s: Said| {
            let r = s.expect_err("reason: read");
            (r.status, r.code, r.message)
        };
        let want = refused(h.seat(B, &read(&p)));
        assert_eq!((want.0, want.1), (StatusCode::FORBIDDEN, "not_breaker"));
        assert_eq!(refused(h.page(&read(&p))), want);
        assert_eq!(refused(h.seat(A, &read("dfp_none"))), want);
        assert_eq!(h.db.split_view(&p).expect("view"), before);
        // the roles and personas to choose from come with a read answered, and are not even
        // asked for when it is refused (afb95 L1)
        let with = ok(with_choices(
            h.seat(A, &read(&p)),
            || json!({ "roles": [] }),
        ));
        assert_eq!(with["choices"], json!({ "roles": [] }));
        let no = with_choices(h.seat(B, &read(&p)), || panic!("reason: choices_read"));
        assert_eq!(refused(no), want);
    }

    // DSP21 (afb95 REVIEW ef01b0ff7 N1) 確認怎麼試 of an older breakdown's minor item: 409
    // not_current before any window
    #[test]
    fn an_older_trees_minor_asks_no_window() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let old = h.id(&p, "s1");
        let sha = text(&h.view(&p)["items"][3]["tests_sha256"]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b2")));
        let body = json!({ "type": TESTS_CONFIRM, "item": old, "sha256": sha, "idem_key": "c1" });
        let not_current = (StatusCode::CONFLICT, "not_current".to_owned());
        assert_eq!(code(&h.page(&body)), not_current, "reason: old_item_asked");
        assert!(
            h.says.shown.lock().expect("shown").is_empty(),
            "reason: window_shown"
        );
    }

    // DSP22 (18992 REVIEW 5.1 碼 M1) a major put aside with a task worked in 第 3 格 under it:
    // 加回來 of the major opens that task's span in review_other again and tells its seat, a
    // note a task; a task the person put aside on its own stays aside and opens nothing
    #[test]
    fn a_major_brought_back_brings_its_stopped_tasks_back_to_their_cells() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (m1, t1, t2) = (h.id(&p, "m1"), h.id(&p, "t1"), h.id(&p, "t2"));
        h.working(&t2, CODE, B);
        let mut own = defer(&t2, h.tree_rev(&p), "d0");
        own["running_ok"] = json!(true);
        ok(h.page(&own));
        h.working(&t1, REVIEW, A);
        let mut sure = defer(&m1, h.tree_rev(&p), "d1");
        sure["running_ok"] = json!(true);
        ok(h.page(&sure));
        assert!(
            h.db.open_spans().expect("spans").is_empty(),
            "reason: span_runs"
        );
        h.notes();
        let back = ok(h.page(&undefer(&m1, h.tree_rev(&p), "u1")));
        let resumed = back["resumed"].as_array().expect("resumed");
        assert_eq!(resumed.len(), 1, "reason: not_one_task_back");
        assert_eq!(resumed[0]["item"], json!(t1), "reason: task_not_back");
        assert_eq!(resumed[0]["n"], 3);
        let open = h.db.open_spans().expect("spans");
        assert_eq!(open.len(), 1, "reason: own_defer_opened");
        assert_eq!(
            (open[0].cell.as_str(), open[0].who.clone()),
            (REVIEW, format!("seat:{A}"))
        );
        // the desk calls it (dev_flow_desk), not a note of its own
        assert!(h.notes().is_empty(), "reason: told_twice");
        assert!(
            deferred(&h.view(&p), "t2").is_some(),
            "reason: own_defer_lost"
        );
    }

    // DSP23 (18992 REVIEW 5.1 碼 L1) a span opened under the item after aibd read the running
    // ones: the 先不做 is 409 step_moved and writes nothing; both spans still run
    #[test]
    fn a_span_opened_after_the_read_stops_the_defer() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (s1, t1, t2) = (h.id(&p, "s1"), h.id(&p, "t1"), h.id(&p, "t2"));
        h.working(&t1, REVIEW, A);
        let keeper = h.keeper.clone();
        let run = format!("{}{t2}", crate::dev_flow_api::RUN_PREFIX);
        BETWEEN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move || {
                let at = SpanAt {
                    run,
                    cell: CODE.to_owned(),
                    who: format!("seat:{B}"),
                };
                let opened = keeper.open(&at, SpanKind::Work).expect("span");
                assert_eq!(opened, SpanWrite::Done, "reason: span_not_opened");
            }));
        });
        let rows = h.view(&p)["defers"].as_array().map(Vec::len);
        let mut sure = defer(&s1, h.tree_rev(&p), "d1");
        sure["running_ok"] = json!(true);
        let got = h.page(&sure);
        let moved = (StatusCode::CONFLICT, "step_moved".to_owned());
        assert_eq!(code(&got), moved, "reason: span_left_running");
        assert_eq!(
            h.view(&p)["defers"].as_array().map(Vec::len),
            rows,
            "reason: written"
        );
        assert_eq!(
            h.db.open_spans().expect("spans").len(),
            2,
            "reason: span_ended"
        );
    }

    /// A 3.4 build-queue row on this machine (`at_ms` its order in the tests).
    fn queue_row(n: i64, kind: &str, seat: &str, task: &str, project: &str) -> QueueRow {
        QueueRow {
            id: format!("dfq_t{n}"),
            kind: kind.to_owned(),
            lane: crate::dev_flow_queue::BUILD.to_owned(),
            host: crate::dev_flow_queue::LOCAL_HOST.to_owned(),
            project: project.to_owned(),
            task: task.to_owned(),
            seat: seat.to_owned(),
            urgent: false,
            said: None,
            word: None,
            wrote_by: seat.to_owned(),
            at_ms: 1_797_000_000_000 + n,
            at: AT.to_owned(),
        }
    }

    // DSP42 (18992 r1 L3, REVIEW 5.1 碼 N5) 先不做 lets the queue places of its tasks go: the
    // seat holding the build turn for t1 and the one waiting for t2 each get a release row aibd
    // wrote, in the 先不做's own write; the seat waiting for t3 gets the turn by plan; 加回來
    // joins nobody again
    #[test]
    fn a_deferred_task_lets_its_queue_place_go() {
        use aib_store::flow::{Q_JOIN, Q_RELEASE, Q_TURN};
        const C: &str = "seat_c1";
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (s1, t1) = (h.id(&p, "s1"), h.id(&p, "t1"));
        let (t2, t3) = (h.id(&p, "t2"), h.id(&p, "t3"));
        h.working(&t1, REVIEW, A);
        let rows = vec![
            queue_row(1, Q_JOIN, A, &t1, &p),
            queue_row(2, Q_TURN, A, &t1, &p),
            queue_row(3, Q_JOIN, B, &t2, &p),
            queue_row(4, Q_JOIN, C, &t3, &p),
        ];
        let written = h.db.add_queue_events(rows, None).expect("queue");
        assert!(written, "reason: queue_not_written");
        let mut sure = defer(&s1, h.tree_rev(&p), "d1");
        sure["running_ok"] = json!(true);
        ok(h.page(&sure));
        let read = h.db.queue_events().expect("queue");
        let released: Vec<&QueueRow> = read.iter().filter(|r| r.kind == Q_RELEASE).collect();
        let seats: BTreeSet<&str> = released.iter().map(|r| r.seat.as_str()).collect();
        assert_eq!(seats, BTreeSet::from([A, B]), "reason: place_kept");
        let aibds = released.iter().all(|r| r.wrote_by == "aibd");
        assert!(aibds, "reason: not_aibds");
        let q = crate::dev_flow_queue::Queues::of(&read);
        let left: Vec<&str> = q.places.iter().map(|p| p.seat.as_str()).collect();
        assert_eq!(left, [C], "reason: place_kept");
        let mins = crate::dev_flow_queue::medians(&read);
        let (cold, here_still) = (|_: &str| false, |_: &str, _: &str| false);
        let moves = crate::dev_flow_queue::plan(&q, &mins, &cold, &here_still, 0);
        let turn = crate::dev_flow_queue::Move::Turn(C.to_owned());
        assert_eq!(moves, [turn], "reason: next_no_turn");
        let n = read.len();
        ok(h.page(&undefer(&s1, h.tree_rev(&p), "u1")));
        let again = h.db.queue_events().expect("queue");
        assert_eq!(again.len(), n, "reason: joined_again");
    }

    fn skip(item: &str, rev: i64, k: &str) -> Value {
        json!({ "type": ITEM_SKIP, "item": item, "rev": rev, "why": "later", "idem_key": k })
    }

    // DSK2 (3.3.8) what a page opened before 3.3.8 sends is the same 先不做: at another rev of the
    // item 409 revision_mismatch, on a task worked now 409 item_running, neither writes; taken,
    // a row of `defers` and never `skip_at`, and the same key has the first answer again
    #[test]
    fn an_older_pages_act_is_the_same_put_aside() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let (t1, t2) = (h.id(&p, "t1"), h.id(&p, "t2"));
        let row = |id: &str| h.db.item(id).expect("read").expect("reason: no_item");
        let rows = || h.view(&p)["defers"].as_array().map(Vec::len);
        let rev = row(&t1).rev;
        let stale = h.page(&skip(&t1, rev + 1, "k1"));
        let want = (StatusCode::CONFLICT, "revision_mismatch".to_owned());
        assert_eq!(code(&stale), want, "reason: old_rev_taken");
        assert_eq!(rows(), Some(0), "reason: written");
        h.working(&t1, REVIEW, A);
        let busy = h.page(&skip(&t1, rev, "k2"));
        let want = (StatusCode::CONFLICT, "item_running".to_owned());
        assert_eq!(code(&busy), want, "reason: stopped_unasked");
        assert_eq!(rows(), Some(0), "reason: written");
        assert_eq!(h.db.open_spans().expect("spans").len(), 1);
        let body = skip(&t2, row(&t2).rev, "k3");
        let first = ok(h.page(&body));
        assert_eq!(first["defers"][0]["reason"], "later");
        assert_eq!(row(&t2).skip_at, None, "reason: the_older_way_written");
        assert_eq!(ok(h.page(&body)), first, "reason: another_answer");
        assert_eq!(rows(), Some(1), "reason: put_aside_twice");
    }

    // DSK4, DSK5 (3.3.8) what was put aside by the older way counts: the other task put aside, all
    // above goes too; the other major put aside, the last one stays
    #[test]
    fn what_was_put_aside_the_older_way_counts() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        skip_the_older_way(&h.db, &h.id(&p, "t1"), "later");
        ok(h.page(&defer(&h.id(&p, "t2"), h.tree_rev(&p), "d1")));
        let s1 = deferred(&h.view(&p), "s1").expect("reason: minor_not_aside");
        assert_eq!(s1["who"], BY_FLOW);
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        skip_the_older_way(&h.db, &h.id(&p, "m1"), "later");
        let last = h.page(&defer(&h.id(&p, "m2"), h.tree_rev(&p), "d1"));
        let want = (StatusCode::CONFLICT, "last_major".to_owned());
        assert_eq!(code(&last), want, "reason: no_major_left");
    }

    // DSK8 (3.3.8) a small item with two tasks worked now: both cells are in the question, both
    // seats are told to stop and neither span runs on (the queue places: DSP42)
    #[test]
    fn both_seats_at_work_under_it_are_told_to_stop() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        h.working(&h.id(&p, "t1"), REVIEW, A);
        h.working(&h.id(&p, "t2"), CODE, B);
        let mut body = defer(&h.id(&p, "s1"), h.tree_rev(&p), "d1");
        let asked = h.page(&body).expect("answer").1;
        assert_eq!(asked["running"].as_array().map(Vec::len), Some(2));
        body["running_ok"] = json!(true);
        body["idem_key"] = json!("d2");
        ok(h.page(&body));
        let notes = h.notes();
        let told: BTreeSet<&str> = notes.iter().map(|n| n.seat.as_str()).collect();
        assert_eq!(told, BTreeSet::from([A, B]), "reason: one_not_told");
        let open = h.db.open_spans().expect("spans");
        assert!(open.is_empty(), "reason: one_runs_on");
    }

    impl Here {
        /// `seat` begins to work `cell` of `item` (the one it worked ends), no step moved.
        fn at_work(&self, item: &str, cell: &str, seat: &str) {
            let at = work_at(item, cell, seat);
            let opened = self.keeper.open(&at, SpanKind::Work).expect("span");
            assert_eq!(opened, SpanWrite::Done, "reason: span_not_opened");
        }

        /// What is worked now: the seat and the cell, in order.
        fn at(&self) -> BTreeSet<(String, String)> {
            let open = self.db.open_spans().expect("spans");
            open.into_iter().map(|s| (s.who, s.cell)).collect()
        }
    }

    fn work_at(item: &str, cell: &str, seat: &str) -> SpanAt {
        SpanAt {
            run: format!("{}{item}", crate::dev_flow_api::RUN_PREFIX),
            cell: cell.to_owned(),
            who: format!("seat:{seat}"),
        }
    }

    fn who_at(all: &[(&str, &str)]) -> BTreeSet<(String, String)> {
        all.iter()
            .map(|(seat, cell)| (format!("seat:{seat}"), (*cell).to_owned()))
            .collect()
    }

    /// `body` as the page sends it after its question: the three words of each row of `asked`.
    fn sure_of(body: &Value, asked: &Value, k: &str) -> Value {
        let mut sure = body.clone();
        let rows = asked["running"].as_array().expect("reason: not_asked");
        let mut seen: Vec<Value> = Vec::new();
        for r in rows {
            seen.push(json!({ "item": r["item"], "who": r["who"], "cell": r["cell"] }));
        }
        sure["running_ok"] = json!(true);
        sure["running_seen"] = json!(seen);
        sure["idem_key"] = json!(k);
        sure
    }

    /// The 409 `item_running` to `body`; the seats of its rows marked `new`.
    fn asked_again(h: &Here, body: &Value) -> (Value, Vec<String>) {
        let (status, v) = h.page(body).expect("answer");
        let code = v["code"].as_str().unwrap_or_default();
        let want = (StatusCode::CONFLICT, "item_running");
        assert_eq!((status, code), want, "reason: stopped_unasked");
        let rows = v["running"].as_array().expect("rows");
        let new = rows.iter().filter(|r| r["new"] == true);
        let mut who: Vec<String> = new.map(|r| text(&r["who"])).collect();
        who.sort();
        (v, who)
    }

    // DSK11 (3.3.9, afb95 on 3.3.8 N2) another seat began while the question was open: the yes
    // stops nobody, the question comes again with the one it did not name marked; the yes to
    // that one stops both
    #[test]
    fn a_seat_the_question_did_not_name_is_asked_about() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        h.working(&h.id(&p, "t1"), REVIEW, A);
        let body = defer(&h.id(&p, "s1"), h.tree_rev(&p), "d1");
        let (asked, new) = asked_again(&h, &body);
        assert!(new.is_empty(), "reason: first_question_marked");
        h.working(&h.id(&p, "t2"), CODE, B);
        let (asked, new) = asked_again(&h, &sure_of(&body, &asked, "d2"));
        assert_eq!(new, [format!("seat:{B}")], "reason: not_marked");
        assert_eq!(h.at(), who_at(&[(A, REVIEW), (B, CODE)]));
        assert_eq!(h.view(&p)["defers"], json!([]), "reason: written");
        assert!(h.notes().is_empty(), "reason: told_unasked");
        let v = ok(h.page(&sure_of(&body, &asked, "d3")));
        assert_eq!(v["stopped"].as_array().map(Vec::len), Some(2));
        assert!(h.at().is_empty(), "reason: one_runs_on");
        assert_eq!(h.notes().len(), 2, "reason: one_not_told");
    }

    // DSK12 (3.3.9) one the question named is done meanwhile: the yes holds for the other
    #[test]
    fn one_done_since_the_question_is_not_asked_about() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        h.working(&h.id(&p, "t1"), REVIEW, A);
        h.working(&h.id(&p, "t2"), CODE, B);
        let body = defer(&h.id(&p, "s1"), h.tree_rev(&p), "d1");
        let (asked, _) = asked_again(&h, &body);
        assert!(h.keeper.end(&format!("seat:{A}"), None).expect("end"));
        let v = ok(h.page(&sure_of(&body, &asked, "d2")));
        assert_eq!(v["stopped"].as_array().map(Vec::len), Some(1));
        let notes = h.notes();
        let told: Vec<&str> = notes.iter().map(|n| n.seat.as_str()).collect();
        assert_eq!(told, [B], "reason: told_though_done");
        assert!(h.at().is_empty(), "reason: one_runs_on");
    }

    // DSK13, DSK17 (3.3.9, aeb5c r1 L5) the same task in another cell, then by a second seat in
    // the same cell: asked again each time, twice in a row too
    #[test]
    fn another_cell_or_another_seat_is_asked_about_again() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let t1 = h.id(&p, "t1");
        h.working(&t1, CODE, A);
        let body = defer(&t1, h.tree_rev(&p), "d1");
        let (asked, _) = asked_again(&h, &body);
        h.at_work(&t1, REVIEW, A);
        let (asked, new) = asked_again(&h, &sure_of(&body, &asked, "d2"));
        assert_eq!(new, [format!("seat:{A}")], "reason: cell_not_held");
        h.at_work(&t1, REVIEW, B);
        let (asked, new) = asked_again(&h, &sure_of(&body, &asked, "d3"));
        assert_eq!(new, [format!("seat:{B}")], "reason: seat_not_held");
        assert_eq!(h.at(), who_at(&[(A, REVIEW), (B, REVIEW)]));
        ok(h.page(&sure_of(&body, &asked, "d4")));
        assert!(h.at().is_empty(), "reason: one_runs_on");
    }

    // DSK14 (3.3.9) naming nobody is said as such and asked about; the names go with the yes
    // only and are whole; a page opened before 3.3.9 sends the yes alone, taken as before
    #[test]
    fn an_empty_list_names_nobody_and_no_list_is_an_older_page() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let t1 = h.id(&p, "t1");
        h.working(&t1, CODE, A);
        let mut body = defer(&t1, h.tree_rev(&p), "d1");
        body["running_seen"] = json!([]);
        let wrong = (StatusCode::BAD_REQUEST, "invalid_request".to_owned());
        assert_eq!(code(&h.page(&body)), wrong, "reason: names_without_the_yes");
        body["running_ok"] = json!(true);
        let (_, new) = asked_again(&h, &body);
        assert_eq!(new, [format!("seat:{A}")], "reason: not_marked");
        body["running_seen"] = json!([{ "item": t1, "who": format!("seat:{A}") }]);
        assert_eq!(code(&h.page(&body)), wrong, "reason: half_a_name_taken");
        assert_eq!(h.at(), who_at(&[(A, CODE)]), "reason: stopped");
        let older = body.as_object_mut().expect("object");
        older.remove("running_seen");
        ok(h.page(&body));
        assert!(h.at().is_empty(), "reason: older_page_refused");
    }

    // DSK15 (3.3.9, afb95 做法 r1 M1) the task goes to another seat between the question's check
    // and the plan of what ends: 409 step_moved, the new one works on, nobody is told to stop
    #[test]
    fn a_seat_that_took_over_after_the_check_is_not_stopped() {
        let h = here();
        let p = h.ready(&[A, B]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let t1 = h.id(&p, "t1");
        h.working(&t1, CODE, A);
        let body = defer(&t1, h.tree_rev(&p), "d1");
        let (asked, _) = asked_again(&h, &body);
        let (keeper, at) = (h.keeper.clone(), work_at(&t1, CODE, B));
        BEFORE_PLAN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move || {
                assert!(keeper.end(&format!("seat:{A}"), None).expect("end"));
                let opened = keeper.open(&at, SpanKind::Work).expect("span");
                assert_eq!(opened, SpanWrite::Done, "reason: span_not_opened");
            }));
        });
        let got = h.page(&sure_of(&body, &asked, "d2"));
        let moved = (StatusCode::CONFLICT, "step_moved".to_owned());
        assert_eq!(code(&got), moved, "reason: stopped_unasked");
        assert_eq!(h.at(), who_at(&[(B, CODE)]), "reason: span_ended");
        assert_eq!(h.view(&p)["defers"], json!([]), "reason: written");
        assert!(h.notes().is_empty(), "reason: told_unasked");
    }

    // DSK19 (3.3.9, afb95 r3 N1) the seat is done by itself between the check and the plan: put
    // aside, and nobody is told to stop
    #[test]
    fn a_seat_done_after_the_check_is_not_told_to_stop() {
        let h = here();
        let p = h.ready(&[A]);
        ok(h.seat(A, &submit(&p, 1, tree(), "b1")));
        let t1 = h.id(&p, "t1");
        h.working(&t1, CODE, A);
        let body = defer(&t1, h.tree_rev(&p), "d1");
        let (asked, _) = asked_again(&h, &body);
        let keeper = h.keeper.clone();
        BEFORE_PLAN.with(|b| {
            *b.borrow_mut() = Some(Box::new(move || {
                assert!(keeper.end(&format!("seat:{A}"), None).expect("end"));
            }));
        });
        let v = ok(h.page(&sure_of(&body, &asked, "d2")));
        assert_eq!(v["stopped"], json!([]), "reason: said_stopped");
        assert!(h.notes().is_empty(), "reason: told_though_done");
        assert!(deferred(&h.view(&p), "t1").is_some(), "reason: not_aside");
    }

    // DSK18 (3.3.9, aeb5c r1 L4) the 請停 says the cell by its name, never by a number: the
    // person's own name first, the built-in word, the key of one this build does not know
    #[test]
    fn the_stop_says_the_cells_name() {
        let said = |v: Value| cell_said(&v);
        let own = json!({ "cell": "c9", "kind": "custom", "name": "查 SSL" });
        assert_eq!(said(own), "查 SSL", "reason: own_name_lost");
        let code_2 = json!({ "cell": "code_2", "kind": CODE });
        assert_eq!(said(code_2), "寫程式", "reason: kind_not_read");
        assert_eq!(said(json!({ "cell": CLAIM })), "領任務");
        assert_eq!(said(json!({ "cell": "later_on" })), "later_on");
        let w = stop_words("dfi_1", "查 SSL");
        assert!(
            w.contains("你正在做「查 SSL」"),
            "reason: cell_not_said {w}"
        );
        assert!(!w.contains("第 "), "reason: numbered {w}");
    }
}
