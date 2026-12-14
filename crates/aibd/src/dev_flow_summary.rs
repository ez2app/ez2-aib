//! AI Dev Flow 5.2.1 and 5.2.2, the summary of a breakdown (FLOW 乙段 5.2 做法 r3b; 18992 r1
//! M2 L1 / r2 N1, aeb5c r3 L1 / r3b N1): AIs of several brands each read the whole breakdown
//! once, and aibd merges what they found with what it finds itself.
//!
//! - `dev_flow_summary_start {project, brands, tree_rev, chars, idem_key}` (the built-in page,
//!   after its confirm row named the brands and 「讀 N 字 × M 家」, R24): 1-5 brands, each one
//!   whose seats open read-only on this machine now ([`crate::dev_flow_team::can_read`]; 400
//!   `brand_cannot_read`) and whose answer aibd reads ([`no_reader`]; 400 `no_reader_wire`). `tree_rev` and `chars` are what the page showed (409
//!   `revision_mismatch` / `summary_changed` else). One round at a time (409
//!   `summary_running`, 18992 r1 L1). The round keeps the tree_rev now, the words each reading
//!   seat is given ([`input_words`]: the breakdown's own words only, R32; aeb5c r3 L1: an item's
//!   id, key, name, part, how_to_test, needs, minutes and from_rows as ids, never a row's words
//!   nor a quote) and AIB's own findings ([`aib_findings`]: 順序反了, 少了前面). It ends at
//!   [`SUMMARY_WAIT_SECS`] at the latest.
//! - The page opens one read-only seat a brand through the seat-open act it opens the team with
//!   (甲段 5.2.3), no work folder, and tells aibd: `dev_flow_summary_seat {round, brand, seat?,
//!   why?, idem_key}`. aibd checks the seat is open, of that brand and read-only, records the
//!   brand, the seat and the model the seat itself has (none: null; R33) and sends the round's
//!   words to it, once. No seat: the brand is 沒開 and the others go on.
//! - A read-only seat has no tool and no MCP (18992 r1 M2): it reads nothing and acts nothing.
//!   That holds as each brand's `safe` mode was measured, on the CLI it was measured on: a
//!   brand's CLI measured again is measured for this too (afb95 5.2 N2).
//!   aibd takes its turn's answer from the session's output ([`heard`], [`turn_ended`]), reads
//!   one fenced json block of at most [`REPLY_MAX`] bytes ([`reply_of`]; 18992 r2 N1: more, no
//!   block or not the shape is 讀不懂, never cut and never asked again), checks each finding
//!   ([`check_finding`]: items of this project's tree now, a fix that fits) and records it as
//!   aibd. Then the seat is closed through its own close path; why it ended is recorded
//!   (回了, 讀不懂, 逾時, 停了; L1).
//! - When every brand ended aibd merges ([`merge`]) and writes the summary once, with the
//!   tree_rev at its end (aeb5c r3b N1: not the start's ⇒ 順序改過了，要重新算).
//! - `dev_flow_summary_go {summary, idem_key}` (the page): 「還是照這樣開始」, a row with how
//!   many order rows the person saw.
//! - A fix goes through the acts there are (undefer: `dev_flow_item_undefer`; swap and front:
//!   `dev_flow_item_move` among the same parent, with the tree_rev); it moves the tree_rev, so
//!   the summary reads 要重新算.
//! - Read: `GET /api/v1/dev-flow/projects/{id}/summary`: the brands, N now, the round running
//!   (how many brands ended, never what they said; r2 L1) and every summary with its rows.

use crate::api::AppState;
use crate::dev_flow::{
    body_sha, gate, journal_new, not_finished, opened, plugin_on, read_failed, Opened, Refused,
};
use crate::dev_flow_api::{
    bad, check_idem, id_ok, kept, kept_text, key_of, parse, refusal_of, replayed, said, seat_ok,
    with_request_id, wrote, Fresh, Said,
};
use crate::dev_flow_resume::Note;
use aib_store::flow::{
    test_lines, FindingRow, FlowDb, FlowRefused, FlowTable, GoRow, NewSummary, ReqKey, SplitView,
    SummaryRound, SummaryRow, DEFER, ENDED_FAILED, ENDED_NOT_OPENED, ENDED_READING, ENDED_REPLIED,
    ENDED_TIMEOUT, ENDED_UNREADABLE, HEADLINE_CHANGE, HEADLINE_OK,
};
use aib_store::Store;
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

/// The page starts a round (the built-in page only).
pub const SUMMARY_START: &str = "dev_flow_summary_start";
/// The page names the seat it opened for a brand of the round, or says none opened.
pub const SUMMARY_SEAT: &str = "dev_flow_summary_seat";
/// 「還是照這樣開始」 on a summary.
pub const SUMMARY_GO: &str = "dev_flow_summary_go";

/// A round ends this long after it started at the latest (逾時; 18992 r1 L1).
pub const SUMMARY_WAIT_SECS: u64 = 1200;
/// The most brands one round reads with.
pub const BRANDS_MAX: usize = 5;
/// 18992 r2 N1: a reply is read whole up to this many bytes; more is 讀不懂, never cut.
pub const REPLY_MAX: usize = 64 * 1024;
/// The most findings one reply gives.
pub const FINDINGS_MAX: usize = 100;
/// The most items one finding (or its fix) names.
pub const FINDING_ITEMS_MAX: usize = 50;
/// The longest text of a finding, in characters.
pub const FINDING_TEXT_MAX: usize = 500;
/// The one block a reply is read from (18992 r2 N1: one way, fixed).
pub const JSON_FENCE: &str = "```json";

/// The kinds of a finding (做法 r3 §1).
pub const MISSING_PREREQ: &str = "missing_prereq";
pub const WRONG_ORDER: &str = "wrong_order";
pub const KINDS: [&str; 7] = [
    MISSING_PREREQ,
    WRONG_ORDER,
    "waits",
    "longest",
    "earliest",
    "reviews",
    "deferred",
];
/// The kinds whose rows with a fix make the headline 「先改 N 個地方再開始」.
pub const ORDER_KINDS: [&str; 2] = [MISSING_PREREQ, WRONG_ORDER];
/// A fix's actions: 加回來 one item put aside; two items of one parent change places; one
/// item goes first among its parent's, or right before the second.
pub const UNDEFER: &str = "undefer";
pub const SWAP: &str = "swap";
pub const FRONT: &str = "front";
pub const ACTIONS: [&str; 3] = [UNDEFER, SWAP, FRONT];

pub const ROUND_ID_PREFIX: &str = "dfu_";
pub const FINDING_ID_PREFIX: &str = "dfh_";
pub const SUMMARY_ID_PREFIX: &str = "dfz_";
pub const GO_ID_PREFIX: &str = "dfg_";
/// The send key of a round's words to a reading seat: this, the round and the brand.
pub const READ_KEY_PREFIX: &str = "flow-summary:";
/// Who closes a reading seat, as the seat's close path records it.
pub const CLOSE_BY: &str = "dev_flow_summary";

/// The fixed words every reading seat gets before the breakdown (zh-TW, aibd's own; R32: no
/// word of the talk, no other seat's).
pub const INPUT_HEAD: &str = "請讀下面這一份拆解(只有拆解自己的字),看順序對不對：\
     要先有的是不是排在前面、先不做的會不會擋到別的、哪裡要等、哪裡最久、什麼最早能試、\
     審查會多花多久。不要用工具，不要讀別的檔。只回一段 ```json 區塊，形狀如下(不要別的鍵):\n\
     {\"headline\":\"ok 或 change\",\"findings\":[{\"kind\":\"missing_prereq / wrong_order / \
     waits / longest / earliest / reviews / deferred\",\"items\":[\"項目 id\"],\
     \"text\":\"500 字內\",\"fix\":{\"action\":\"undefer / swap / front\",\
     \"items\":[\"項目 id\"]}}]}\n\
     fix 可不寫;swap 是同一個上層的兩項換位置,front 是一項排到同一層最前面(或排到第二項前面),\
     undefer 是把先不做的一項加回來。findings 最多 100 條，每條 items 最多 50 個。\n拆解:\n";

// ---- who may send what ----

/// The acts of the summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SummaryAct {
    Start,
    Seat,
    Go,
}

impl SummaryAct {
    pub const ALL: [SummaryAct; 3] = [SummaryAct::Start, SummaryAct::Seat, SummaryAct::Go];

    pub fn name(self) -> &'static str {
        match self {
            SummaryAct::Start => SUMMARY_START,
            SummaryAct::Seat => SUMMARY_SEAT,
            SummaryAct::Go => SUMMARY_GO,
        }
    }

    /// The act `body`'s `type` names, if it is one of these.
    pub fn of(body: &Value) -> Option<SummaryAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        SummaryAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// Whether `body` is one of these acts.
pub fn is_summary_act(body: &Value) -> bool {
    SummaryAct::of(body).is_some()
}

/// Every act of the summary is the person's (a reading seat has no tool to send one).
fn page_only() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "page_only",
        "this AI Dev Flow act is the built-in page's",
    )
}

// ---- what an answer is made with ----

/// What to do once an answer is made, off the file's thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum After {
    /// The round's words to its reading seat.
    Send(Note),
    /// A round's end, this many seconds from now.
    Arm(String, u64),
    /// Every brand of the round may have ended: merge it.
    Finish(String),
}

/// What an act's answer is made with: the plugin's switch, the file, the main database (the
/// events and the seats) and what to do after.
pub(crate) struct SumCx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    pub(crate) after: &'a RefCell<Vec<After>>,
}

impl SumCx<'_> {
    fn db(&self) -> Result<std::sync::Arc<FlowDb>, Refused> {
        gate(self.on, self.opened.clone())
    }

    fn then(&self, a: After) {
        self.after.borrow_mut().push(a);
    }
}

/// The same key answered before: its first answer, or 409 `idem_conflict`; none: not sent yet.
fn seen(db: &FlowDb, key: &ReqKey) -> Result<Option<Said>, Refused> {
    match db.request(&key.who, &key.req_key).map_err(read_failed)? {
        None => Ok(None),
        Some((sha, first)) if sha == key.body_sha => Ok(Some(replayed(&first))),
        Some(_) => Err(crate::dev_flow_api::idem_conflict()),
    }
}

fn answer(status: StatusCode, v: Value) -> Said {
    Ok(with_request_id(status, v))
}

fn refused_as(r: FlowRefused) -> Said {
    let (status, v) = refusal_of(&r);
    answer(status, v)
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The brands a round asked, as written.
fn brands_of(r: &SummaryRound) -> Vec<String> {
    serde_json::from_str(&r.brands_json).unwrap_or_default()
}

// ---- the tree as the summary reads it ----

/// The tree now as the summary reads it: each item's parent, the items put aside themselves
/// and those aside with one above them, and each item's place in the whole tree's order (1,
/// 1.1, 1.1.1, …: a parent before its children, siblings in their order).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TreeNow {
    pub(crate) parent: HashMap<String, Option<String>>,
    pub(crate) aside_own: HashSet<String>,
    pub(crate) out: HashSet<String>,
    pub(crate) order: Vec<String>,
    pub(crate) pos: HashMap<String, usize>,
}

impl TreeNow {
    pub(crate) fn of(v: &SplitView) -> TreeNow {
        let mut t = TreeNow::default();
        let mut kids: HashMap<Option<String>, Vec<String>> = HashMap::new();
        // the items are read by level, parent and place: each parent's list is in its order
        for it in &v.items {
            t.parent.insert(it.id.clone(), it.parent.clone());
            kids.entry(it.parent.clone())
                .or_default()
                .push(it.id.clone());
        }
        let mut last: HashMap<&str, &str> = HashMap::new();
        for d in &v.defers {
            last.insert(d.item.as_str(), d.action.as_str());
        }
        for (item, action) in last {
            if action == DEFER {
                t.aside_own.insert(item.to_owned());
            }
        }
        let mut stack: Vec<String> = kids.get(&None).cloned().unwrap_or_default();
        stack.reverse();
        while let Some(id) = stack.pop() {
            if t.pos.contains_key(&id) {
                continue;
            }
            t.pos.insert(id.clone(), t.order.len());
            t.order.push(id.clone());
            if let Some(list) = kids.get(&Some(id)) {
                stack.extend(list.iter().rev().cloned());
            }
        }
        let ids: Vec<String> = t.order.clone();
        for id in ids {
            if t.aside_root(&id).is_some() {
                t.out.insert(id);
            }
        }
        t
    }

    /// The item at or above `id` put aside itself, nearest first: what 加回來 takes.
    pub(crate) fn aside_root(&self, id: &str) -> Option<String> {
        let mut at = Some(id.to_owned());
        let mut steps = 0;
        while let Some(x) = at {
            if self.aside_own.contains(&x) {
                return Some(x);
            }
            steps += 1;
            if steps > crate::dev_flow_split::LEVELS.len() {
                return None;
            }
            at = self.parent.get(&x).cloned().flatten();
        }
        None
    }

    fn here(&self, id: &str) -> bool {
        self.parent.contains_key(id)
    }

    fn same_parent(&self, a: &str, b: &str) -> bool {
        self.here(a) && self.here(b) && self.parent.get(a) == self.parent.get(b)
    }
}

/// The words every reading seat of a round is given ([`INPUT_HEAD`], then the breakdown as one
/// JSON array in the tree's order) and N, the characters of the breakdown in them. Each item:
/// its id, place, layer, key, name, part, 怎麼試 lines, 要先有 (ids), minutes, from_rows (the
/// draft rows' ids only, never their words; aeb5c r3 L1) and whether it is put aside.
pub(crate) fn input_words(v: &SplitView, now: &TreeNow) -> (String, i64) {
    let kept = crate::dev_flow_split::kept_of(v.breakdown.as_ref());
    let mut needs: HashMap<&str, Vec<&str>> = HashMap::new();
    for p in v.prereqs.iter().filter(|p| p.active) {
        needs
            .entry(p.item.as_str())
            .or_default()
            .push(p.needs.as_str());
    }
    let level_word = |l: i64| {
        crate::dev_flow_split::LEVELS
            .iter()
            .find(|(_, n)| *n == l)
            .map_or("", |(w, _)| *w)
    };
    let mut rows: Vec<Value> = Vec::with_capacity(now.order.len());
    for (i, id) in now.order.iter().enumerate() {
        let Some(it) = v.items.iter().find(|x| &x.id == id) else {
            continue;
        };
        let own = kept.get(id).cloned().unwrap_or(Value::Null);
        rows.push(json!({
            "id": it.id,
            "place": i + 1,
            "parent": it.parent,
            "level": level_word(it.level),
            "key": own["key"].clone(),
            "name": it.name,
            "part": own["part"].clone(),
            "how_to_test": test_lines(&it.how_to_test),
            "needs": needs.get(id.as_str()).cloned().unwrap_or_default(),
            "minutes": it.est_min,
            "from_rows": own["from_rows"].clone(),
            "deferred": now.out.contains(id),
        }));
    }
    let block = Value::Array(rows).to_string();
    let chars = i64::try_from(block.chars().count()).unwrap_or(i64::MAX);
    (format!("{INPUT_HEAD}{block}"), chars)
}

// ---- 5.2.1: the findings ----

/// A fix of a finding: its action and the items it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fix {
    pub action: String,
    pub items: Vec<String>,
}

/// One finding: what a reading seat said, checked, or what AIB found itself (no `text`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub kind: String,
    pub items: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

/// The shape a reading seat answers in (做法 r3 §1); any other key is not the shape (R29).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Reply {
    pub(crate) headline: String,
    pub(crate) findings: Vec<Finding>,
}

/// AIB's own findings (r2 M1), counted from the 要先有 in force and the order now, every round
/// whatever the AIs read: A needs B and B is put aside while A is not ⇒ 少了前面, fix 加回來
/// the item put aside; B comes after A in the whole order ⇒ 順序反了, fix swap when they share
/// a parent (across parents: no fix, the words only).
pub(crate) fn aib_findings(v: &SplitView, now: &TreeNow) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in v.prereqs.iter().filter(|p| p.active) {
        let (a, b) = (&p.item, &p.needs);
        if now.out.contains(a) {
            continue;
        }
        if now.out.contains(b) {
            let fix = now.aside_root(b).map(|x| Fix {
                action: UNDEFER.to_owned(),
                items: vec![x],
            });
            out.push(Finding {
                kind: MISSING_PREREQ.to_owned(),
                items: vec![a.clone(), b.clone()],
                text: None,
                fix,
            });
            continue;
        }
        let (Some(pa), Some(pb)) = (now.pos.get(a), now.pos.get(b)) else {
            continue;
        };
        if pb > pa {
            let fix = now.same_parent(a, b).then(|| Fix {
                action: SWAP.to_owned(),
                items: vec![a.clone(), b.clone()],
            });
            out.push(Finding {
                kind: WRONG_ORDER.to_owned(),
                items: vec![a.clone(), b.clone()],
                text: None,
                fix,
            });
        }
    }
    out
}

/// The one fenced json block of `text` (its first), trimmed; none when there is none.
fn json_block(text: &str) -> Option<&str> {
    let start = text.find(JSON_FENCE)? + JSON_FENCE.len();
    let rest = text.get(start..)?;
    let end = rest.find("```")?;
    rest.get(..end).map(str::trim)
}

/// A reading seat's answer as aibd reads it (18992 r1 M2, r2 N1): at most [`REPLY_MAX`] bytes,
/// the first fenced json block, the shape, at most [`FINDINGS_MAX`] findings and
/// [`FINDING_ITEMS_MAX`] items each. Anything else is 讀不懂 with why; nothing is cut.
pub(crate) fn reply_of(text: &str) -> Result<Reply, &'static str> {
    if text.len() > REPLY_MAX {
        return Err("too_long");
    }
    let Some(block) = json_block(text) else {
        return Err("no_json_block");
    };
    let r: Reply = serde_json::from_str(block).map_err(|_| "not_the_shape")?;
    if r.headline != HEADLINE_OK && r.headline != HEADLINE_CHANGE {
        return Err("not_the_shape");
    }
    if r.findings.len() > FINDINGS_MAX {
        return Err("too_many_findings");
    }
    let many = |f: &Finding| {
        f.items.len() > FINDING_ITEMS_MAX
            || f.fix
                .as_ref()
                .is_some_and(|x| x.items.len() > FINDING_ITEMS_MAX)
    };
    if r.findings.iter().any(many) {
        return Err("too_many_items");
    }
    Ok(r)
}

/// One finding of a reply, checked (做法 r3 §1; R29): a kind of [`KINDS`], 1 or more items of
/// this project's tree now, a text of at most [`FINDING_TEXT_MAX`] characters, and a fix whose
/// action fits (undefer: one item put aside itself; swap: two items of one parent; front: one
/// item, or two of one parent). aibd does not judge whether the AI is right (人看).
pub(crate) fn check_finding(f: &Finding, now: &TreeNow) -> Result<Finding, &'static str> {
    if !KINDS.contains(&f.kind.as_str()) {
        return Err("kind_unknown");
    }
    if f.items.is_empty() {
        return Err("no_items");
    }
    if f.items.iter().any(|i| !now.here(i)) {
        return Err("item_not_in_project");
    }
    let odd = |c: char| (c.is_control() && c != '\n') || aib_plugin::info::is_direction_control(c);
    if let Some(t) = &f.text {
        if t.chars().count() > FINDING_TEXT_MAX || t.chars().any(odd) {
            return Err("text");
        }
    }
    if let Some(x) = &f.fix {
        if !ACTIONS.contains(&x.action.as_str()) {
            return Err("action_unknown");
        }
        if x.items.iter().any(|i| !now.here(i)) {
            return Err("item_not_in_project");
        }
        let fits = match (x.action.as_str(), x.items.as_slice()) {
            (UNDEFER, [one]) => now.aside_own.contains(one),
            (SWAP, [a, b]) => a != b && now.same_parent(a, b),
            (FRONT, [_]) => true,
            (FRONT, [a, b]) => a != b && now.same_parent(a, b),
            _ => false,
        };
        if !fits {
            return Err("fix_does_not_fit");
        }
    }
    let mut out = f.clone();
    out.text = f
        .text
        .as_ref()
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty());
    Ok(out)
}

/// What a reply comes to: how the brand ended and what is kept of it (`finding_json`): the
/// headline, the findings taken and each refused one's place and why; or why 讀不懂.
pub(crate) fn judge(text: &str, now: &TreeNow) -> (&'static str, Value) {
    let r = match reply_of(text) {
        Ok(r) => r,
        Err(why) => return (ENDED_UNREADABLE, json!({ "reason": why })),
    };
    let mut taken: Vec<Finding> = Vec::new();
    let mut refused: Vec<Value> = Vec::new();
    for (i, f) in r.findings.iter().enumerate() {
        match check_finding(f, now) {
            Ok(f) => taken.push(f),
            Err(why) => refused.push(json!({ "index": i, "reason": why })),
        }
    }
    let v = json!({ "headline": r.headline, "findings": taken, "refused": refused });
    (ENDED_REPLIED, v)
}

// ---- 5.2.2: merged, never by a model ----

/// One brand's findings taken in a round, and who it was (aibd's record, R33).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub(crate) brand: String,
    pub(crate) model: Option<String>,
    pub(crate) findings: Vec<Finding>,
}

/// The key two findings merge on (做法 r3 §2): the kind, the items in order, the fix (a swap's
/// two items in order).
fn merge_key(f: &Finding) -> (String, Vec<String>, Option<Fix>) {
    let mut items = f.items.clone();
    items.sort();
    items.dedup();
    let fix = f.fix.clone().map(|mut x| {
        if x.action == SWAP {
            x.items.sort();
        }
        x
    });
    (f.kind.clone(), items, fix)
}

type Merged = Vec<((String, Vec<String>, Option<Fix>), Value)>;

fn put(rows: &mut Merged, f: &Finding, who: Option<&Source>) {
    let k = merge_key(f);
    let at = match rows.iter().position(|(x, _)| *x == k) {
        Some(i) => i,
        None => {
            let row = json!({
                "kind": k.0,
                "items": k.1,
                "fix": k.2,
                "aib": false,
                "by": [],
                "texts": [],
            });
            rows.push((k, row));
            rows.len() - 1
        }
    };
    let row = &mut rows[at].1;
    let Some(s) = who else {
        row["aib"] = json!(true);
        return;
    };
    if let Some(by) = row["by"].as_array_mut() {
        if !by.iter().any(|b| b["brand"] == s.brand.as_str()) {
            by.push(json!({ "brand": s.brand, "model": s.model }));
        }
    }
    if let (Some(t), Some(texts)) = (&f.text, row["texts"].as_array_mut()) {
        texts.push(json!({ "brand": s.brand, "text": t }));
    }
}

/// The rows of a summary (做法 r3 §2): AIB's own first, then each brand's; a finding with the
/// same kind, items and fix as a row is that row (its brand added to `by`, its words to
/// `texts`); the same items with another kind or fix are another row, never forced together.
pub(crate) fn merge(aib: &[Finding], heard: &[Source]) -> Vec<Value> {
    let mut rows: Merged = Vec::new();
    for f in aib {
        put(&mut rows, f, None);
    }
    for s in heard {
        for f in &s.findings {
            put(&mut rows, f, Some(s));
        }
    }
    rows.into_iter().map(|(_, v)| v).collect()
}

/// How many rows say to change the order first: a fix on 少了前面 or 順序反了, from AIB or any
/// one brand (aeb5c: not a majority).
pub(crate) fn changes(rows: &[Value]) -> usize {
    rows.iter()
        .filter(|r| {
            !r["fix"].is_null() && r["kind"].as_str().is_some_and(|k| ORDER_KINDS.contains(&k))
        })
        .count()
}

/// How many rows are about the order (少了前面, 順序反了), with a fix or not: what 「還是照這樣
/// 開始」 says the person saw.
fn order_rows(rows: &[Value]) -> usize {
    rows.iter()
        .filter(|r| r["kind"].as_str().is_some_and(|k| ORDER_KINDS.contains(&k)))
        .count()
}

/// The brands of a round that have not ended, with the seat each reads in (none: not named).
pub(crate) fn left_of(round: &SummaryRound, rows: &[FindingRow]) -> Vec<(String, Option<String>)> {
    brands_of(round)
        .into_iter()
        .filter(|b| {
            !rows
                .iter()
                .any(|f| &f.brand == b && f.ended != ENDED_READING)
        })
        .map(|b| {
            let seat = rows
                .iter()
                .find(|f| f.brand == b && f.ended == ENDED_READING)
                .and_then(|f| f.seat.clone());
            (b, seat)
        })
        .collect()
}

/// The brand's model as its reading row has it.
fn model_of(rows: &[FindingRow], brand: &str) -> Option<String> {
    rows.iter()
        .find(|f| f.brand == brand && f.ended == ENDED_READING)
        .and_then(|f| f.model.clone())
}

/// A brand's ending row, once (`false`: it ended already, or the round has its summary), and
/// its event.
pub(crate) fn end_now(
    db: &FlowDb,
    store: &Store,
    round: &str,
    brand: &str,
    ended: &str,
    body: &Value,
    id: String,
) -> Result<bool, Refused> {
    let rows = db.summary_findings(round).map_err(read_failed)?;
    let reading = rows
        .iter()
        .find(|f| f.brand == brand && f.ended == ENDED_READING);
    let f = FindingRow {
        id: id.clone(),
        summary: round.to_owned(),
        brand: brand.to_owned(),
        seat: reading.and_then(|f| f.seat.clone()),
        model: model_of(&rows, brand),
        ended: ended.to_owned(),
        finding_json: body.to_string(),
        at: crate::sessions::now_rfc3339(),
    };
    let wrote = db.hear_summary(f).map_err(read_failed)?;
    if wrote {
        journal_new(db, store, FlowTable::SummaryFindings, &id);
    }
    Ok(wrote)
}

/// The round's summary, when every brand ended (none: not yet, or written already): merged by
/// aibd and written once with its event.
pub(crate) fn finish_with(
    db: &FlowDb,
    store: &Store,
    round: &str,
    id: String,
) -> Result<Option<SummaryRow>, Refused> {
    let Some(r) = db.summary_round(round).map_err(read_failed)? else {
        return Ok(None);
    };
    let rows = db.summary_findings(round).map_err(read_failed)?;
    if !left_of(&r, &rows).is_empty() {
        return Ok(None);
    }
    let aib: Vec<Finding> = serde_json::from_str(&r.aib_json).unwrap_or_default();
    let heard: Vec<Source> = rows
        .iter()
        .filter(|f| f.ended == ENDED_REPLIED)
        .map(|f| {
            let v: Value = serde_json::from_str(&f.finding_json).unwrap_or(Value::Null);
            let findings: Vec<Finding> =
                serde_json::from_value(v["findings"].clone()).unwrap_or_default();
            Source {
                brand: f.brand.clone(),
                model: f.model.clone(),
                findings,
            }
        })
        .collect();
    let merged = merge(&aib, &heard);
    let headline = if changes(&merged) > 0 {
        HEADLINE_CHANGE
    } else {
        HEADLINE_OK
    };
    let s = NewSummary {
        id,
        round: round.to_owned(),
        rows_json: Value::Array(merged).to_string(),
        headline: headline.to_owned(),
        at: crate::sessions::now_rfc3339(),
    };
    let made = db.finish_summary(s).map_err(read_failed)?;
    if let Some(z) = &made {
        journal_new(db, store, FlowTable::Summaries, &z.id);
    }
    Ok(made)
}

// ---- the bodies ----

/// `dev_flow_summary_start`'s body: the brands, and the tree_rev and N the page's confirm row
/// showed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StartBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    brands: Vec<String>,
    tree_rev: i64,
    chars: i64,
    idem_key: String,
}

/// `dev_flow_summary_seat`'s body: the seat the page opened for the brand, or none and why.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeatBody {
    #[serde(rename = "type")]
    _kind: String,
    round: String,
    brand: String,
    #[serde(default)]
    seat: Option<String>,
    #[serde(default)]
    why: Option<String>,
    idem_key: String,
}

/// `dev_flow_summary_go`'s body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GoBody {
    #[serde(rename = "type")]
    _kind: String,
    summary: String,
    idem_key: String,
}

const START_TAKES: &str = "type, project, brands, tree_rev, chars, idem_key";
const SEAT_TAKES: &str = "type, round, brand, seat, why, idem_key";
const GO_TAKES: &str = "type, summary, idem_key";

/// The longest why of a seat not opened (the page's code word).
const WHY_MAX: usize = 40;

fn round_json(r: &SummaryRound) -> Value {
    json!({
        "id": r.id,
        "project": r.project,
        "breakdown_version": r.breakdown_version,
        "tree_rev": r.tree_rev,
        "brands": brands_of(r),
        "chars": r.chars,
        "due_unix": r.due_unix,
        "at": r.at,
    })
}

fn round_done(r: &SummaryRound) -> String {
    kept_text(StatusCode::OK, &json!({ "round": round_json(r) }))
}

/// `dev_flow_summary_start` (the page): the brands checked, then the round written with the
/// tree_rev now, its words, N and AIB's own findings; one round at a time.
fn start_answer(cx: &SumCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: StartBody = parse(body, START_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) || b.brands.is_empty() || b.brands.len() > BRANDS_MAX {
        return Err(bad(
            "invalid_request",
            "project is an id, brands 1-5 brands",
        ));
    }
    let mut once: HashSet<&str> = HashSet::new();
    for brand in &b.brands {
        if !aib_seatopen::AIB2_BRANDS.contains(&brand.as_str()) || !once.insert(brand) {
            return Err(bad("brand_unknown", "brands are known brands, each once"));
        }
    }
    // 18992 r1 M1: a read-only seat of the brand opens on this machine now
    if let Some(no) = b.brands.iter().find(|x| !crate::dev_flow_team::can_read(x)) {
        return answer(
            StatusCode::BAD_REQUEST,
            json!({
                "code": "brand_cannot_read",
                "message": "this brand cannot open a read-only seat on this machine",
                "brand": no,
            }),
        );
    }
    if let Some(no) = b.brands.iter().find(|x| no_reader(x)) {
        return answer(
            StatusCode::BAD_REQUEST,
            json!({
                "code": NO_READER_WIRE,
                "message": "AIB does not read this brand's answer in this version",
                "brand": no,
            }),
        );
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(view) = db.split_view(&b.project).map_err(read_failed)? else {
        return refused_as(FlowRefused::ProjectMissing);
    };
    let Some(bd) = view.breakdown.as_ref() else {
        return answer(
            StatusCode::CONFLICT,
            json!({ "code": "no_breakdown", "message": "the project is not broken down yet" }),
        );
    };
    if b.tree_rev != view.project.tree_rev {
        return refused_as(FlowRefused::TreeStale(view.project.tree_rev));
    }
    let now = TreeNow::of(&view);
    let (input, chars) = input_words(&view, &now);
    if chars != b.chars {
        return answer(
            StatusCode::CONFLICT,
            json!({
                "code": "summary_changed",
                "message": "the breakdown to read changed since it was shown; look again",
                "chars": chars,
            }),
        );
    }
    if input.len() > crate::seat_input::MAX_TEXT {
        return answer(
            StatusCode::BAD_REQUEST,
            json!({
                "code": "too_long_to_read",
                "message": "the breakdown is longer than one message to a seat",
                "chars": chars,
            }),
        );
    }
    let aib = aib_findings(&view, &now);
    let wait = i64::try_from(SUMMARY_WAIT_SECS).unwrap_or(i64::MAX);
    let r = SummaryRound {
        id: fresh.id,
        project: b.project,
        breakdown_version: bd.version,
        tree_rev: view.project.tree_rev,
        brands_json: json!(b.brands).to_string(),
        chars,
        input_text: input,
        aib_json: json!(aib).to_string(),
        due_unix: now_unix().saturating_add(wait),
        who: who.to_owned(),
        at: fresh.now,
    };
    let w = db
        .start_summary(r, key, kept, round_done)
        .map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(r) = &w {
        journal_new(&db, cx.store, FlowTable::SummaryRounds, &r.id);
        cx.then(After::Arm(r.id.clone(), SUMMARY_WAIT_SECS));
    }
    wrote(w, |r| json!({ "round": round_json(&r) }))
}

fn heard_json(f: &FindingRow) -> Value {
    json!({ "brand": f.brand, "seat": f.seat, "model": f.model, "ended": f.ended, "at": f.at })
}

/// `dev_flow_summary_seat` (the page): the brand's seat as aibd reads it from the main database
/// (open, of that brand, read-only; R33), recorded once, and the round's words sent to it; no
/// seat: 沒開.
fn seat_answer(cx: &SumCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: SeatBody = parse(body, SEAT_TAKES)?;
    check_idem(&b.idem_key)?;
    let why = b.why.as_deref().unwrap_or("");
    let why_ok = why.len() <= WHY_MAX && why.bytes().all(|c| c.is_ascii_lowercase() || c == b'_');
    if !id_ok(&b.round) || b.seat.as_deref().is_some_and(|s| !seat_ok(s)) || !why_ok {
        return Err(bad(
            "invalid_request",
            "round is an id, seat a seat's id, why a code word",
        ));
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(r) = db.summary_round(&b.round).map_err(read_failed)? else {
        return answer(
            StatusCode::NOT_FOUND,
            json!({ "code": "round_not_found", "message": "no such round" }),
        );
    };
    if db.summary_of_round(&r.id).map_err(read_failed)?.is_some() {
        return answer(
            StatusCode::CONFLICT,
            json!({ "code": "round_ended", "message": "this round has its summary already" }),
        );
    }
    if !brands_of(&r).contains(&b.brand) {
        return Err(bad(
            "brand_not_in_round",
            "the brand is one the round asked",
        ));
    }
    let rows = db.summary_findings(&r.id).map_err(read_failed)?;
    if rows.iter().any(|f| f.brand == b.brand) {
        return answer(
            StatusCode::CONFLICT,
            json!({ "code": "brand_named", "message": "this brand of the round has its seat" }),
        );
    }
    let mut row = FindingRow {
        id: fresh.id,
        summary: r.id.clone(),
        brand: b.brand.clone(),
        seat: None,
        model: None,
        ended: ENDED_NOT_OPENED.to_owned(),
        finding_json: json!({ "reason": why }).to_string(),
        at: fresh.now,
    };
    if let Some(seat) = &b.seat {
        match cx.store.seat(seat) {
            // aeb5c 5.2 N1 N2: opened for this round, never a seat the person was using (the
            // words would go in its talk) nor another round's; both times are aibd's own,
            // in one form (RFC 3339 UTC, milliseconds)
            Ok(Some(s)) if s.state != aib_store::ARCHIVED && s.created_at < r.at => {
                return answer(
                    StatusCode::CONFLICT,
                    json!({
                        "code": "seat_before_round",
                        "message": "a reading seat is opened after its round started",
                    }),
                );
            }
            Ok(Some(s)) if s.state != aib_store::ARCHIVED => {}
            Ok(_) => {
                return answer(
                    StatusCode::CONFLICT,
                    json!({ "code": "seat_not_open", "message": "no such seat, or it is closed" }),
                );
            }
            Err(_) => return Err(not_finished()),
        }
        let Ok(Some(meta)) = cx.store.seat_meta(seat) else {
            return Err(not_finished());
        };
        if meta.provider != b.brand {
            return Err(bad("seat_not_brand", "the seat is not of this brand"));
        }
        // 18992 r1 M2: a read-only seat, no tool, no MCP, no work folder
        if meta.mode.as_deref() != Some("safe") {
            return Err(bad(
                "seat_not_read_only",
                "a reading seat is a read-only seat",
            ));
        }
        row.seat = Some(seat.clone());
        row.model = meta.model.filter(|m| !m.is_empty());
        row.ended = ENDED_READING.to_owned();
        row.finding_json = "{}".to_owned();
    }
    let shown = heard_json(&row);
    let id = row.id.clone();
    if !db.hear_summary(row).map_err(read_failed)? {
        return answer(
            StatusCode::CONFLICT,
            json!({ "code": "brand_named", "message": "this brand of the round has its seat" }),
        );
    }
    journal_new(&db, cx.store, FlowTable::SummaryFindings, &id);
    let v = json!({ "heard": shown });
    db.keep_answer(key, kept_text(StatusCode::OK, &v))
        .map_err(read_failed)?;
    match &b.seat {
        Some(seat) => {
            wait_for(seat, &r.id, &b.brand);
            cx.then(After::Send(Note {
                seat: seat.clone(),
                text: r.input_text.clone(),
                key: format!("{READ_KEY_PREFIX}{}:{}", r.id, b.brand),
            }));
        }
        None => cx.then(After::Finish(r.id.clone())),
    }
    answer(StatusCode::OK, v)
}

fn go_json(g: &GoRow) -> Value {
    json!({ "id": g.id, "summary": g.summary, "seen": g.seen, "who": g.who, "at": g.at })
}

fn go_done(g: &GoRow) -> String {
    kept_text(StatusCode::OK, &json!({ "go": go_json(g) }))
}

/// `dev_flow_summary_go` (the page): 「還是照這樣開始」 with the order rows it saw (第 7.1 節:
/// rows about the order there or not).
fn go_answer(cx: &SumCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: GoBody = parse(body, GO_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.summary) {
        return Err(bad("invalid_request", "summary is an id"));
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let seen_n = match db.summary_by_id(&b.summary).map_err(read_failed)? {
        Some(z) => {
            let rows: Vec<Value> = serde_json::from_str(&z.rows_json).unwrap_or_default();
            i64::try_from(order_rows(&rows)).unwrap_or(i64::MAX)
        }
        None => 0,
    };
    let g = GoRow {
        id: fresh.id,
        summary: b.summary,
        seen: seen_n,
        who: who.to_owned(),
        at: fresh.now,
    };
    let w = db.summary_go(g, key, kept, go_done).map_err(read_failed)?;
    wrote(w, |g| json!({ "go": go_json(&g) }))
}

// ---- the read ----

/// One summary as the page shows it: its rows, how many say to change first, the previous
/// summary's count of rows (r2 L2: 上一版 N 條、這一版剩 M 條), whether the order changed since
/// it started (at its end or now: 要重新算), each brand's end and the 照這樣開始 on it.
fn summary_json(
    z: &SummaryRow,
    prev: Option<&SummaryRow>,
    tree_rev_now: i64,
    findings: &[FindingRow],
    goes: &[GoRow],
) -> Value {
    let rows: Vec<Value> = serde_json::from_str(&z.rows_json).unwrap_or_default();
    let prev_n = prev.map(|p| {
        serde_json::from_str::<Vec<Value>>(&p.rows_json)
            .map(|r| r.len())
            .unwrap_or(0)
    });
    let ended: Vec<Value> = findings
        .iter()
        .filter(|f| f.summary == z.round && f.ended != ENDED_READING)
        .map(|f| {
            let v: Value = serde_json::from_str(&f.finding_json).unwrap_or(Value::Null);
            json!({
                "brand": f.brand,
                "model": f.model,
                "ended": f.ended,
                "reason": v["reason"].clone(),
                "refused": v["refused"].clone(),
            })
        })
        .collect();
    let gone: Vec<Value> = goes
        .iter()
        .filter(|g| g.summary == z.id)
        .map(go_json)
        .collect();
    json!({
        "id": z.id,
        "round": z.round,
        "at": z.at,
        "breakdown_version": z.breakdown_version,
        "headline": z.headline,
        "changes": changes(&rows),
        "rows_n": rows.len(),
        "prev_rows_n": prev_n,
        "rows": rows,
        "tree_rev": z.tree_rev,
        "tree_rev_end": z.tree_rev_end,
        "stale_at_end": z.tree_rev_end != z.tree_rev,
        "stale": z.tree_rev_end != z.tree_rev || tree_rev_now != z.tree_rev,
        "brands": ended,
        "goes": gone,
    })
}

/// The read of the route: the brands (read-only here or not, and why), N now, the round
/// running (only how many brands ended: r2 L1) and every summary, the latest first.
fn read_answer(cx: &SumCx<'_>, id: &str) -> Said {
    let db = cx.db()?;
    let Some(sv) = db.summary_view(id).map_err(read_failed)? else {
        return refused_as(FlowRefused::ProjectMissing);
    };
    let split = db.split_view(id).map_err(read_failed)?;
    let chars = split.as_ref().filter(|v| v.breakdown.is_some()).map(|v| {
        let now = TreeNow::of(v);
        input_words(v, &now).1
    });
    let brands: Vec<Value> = aib_seatopen::AIB2_BRANDS
        .iter()
        .map(|b| {
            let why = if !crate::dev_flow_team::can_read(b) {
                Some(crate::dev_flow_team::NO_READ_ONLY_HERE)
            } else {
                no_reader(b).then_some(NO_READER_WIRE)
            };
            json!({ "brand": b, "read": why.is_none(), "why": why })
        })
        .collect();
    let done: HashSet<&str> = sv.summaries.iter().map(|z| z.round.as_str()).collect();
    let running = sv
        .rounds
        .iter()
        .rev()
        .find(|r| !done.contains(r.id.as_str()))
        .map(|r| {
            let rows: Vec<&FindingRow> = sv.findings.iter().filter(|f| f.summary == r.id).collect();
            let ended: HashSet<&str> = rows
                .iter()
                .filter(|f| f.ended != ENDED_READING)
                .map(|f| f.brand.as_str())
                .collect();
            let named: HashSet<&str> = rows.iter().map(|f| f.brand.as_str()).collect();
            json!({
                "id": r.id,
                "brands": brands_of(r),
                "named": named.len(),
                "ended": ended.len(),
                "tree_rev": r.tree_rev,
                "due_unix": r.due_unix,
                "at": r.at,
            })
        });
    let mut summaries: Vec<Value> = Vec::with_capacity(sv.summaries.len());
    for (i, z) in sv.summaries.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| sv.summaries.get(p));
        let tree_rev_now = sv.project.tree_rev;
        summaries.push(summary_json(z, prev, tree_rev_now, &sv.findings, &sv.goes));
    }
    summaries.reverse();
    let v = json!({
        "project": sv.project.id,
        "tree_rev": sv.project.tree_rev,
        "chars": chars,
        "wait_secs": SUMMARY_WAIT_SECS,
        "brands": brands,
        "running": running,
        "summaries": summaries,
    });
    Ok((StatusCode::OK, v))
}

// ---- the answers by who sends ----

/// A page act of the summary (`key` the page's in `requests`).
pub(crate) fn page_answer(
    act: SummaryAct,
    cx: &SumCx<'_>,
    key: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    match act {
        SummaryAct::Start => start_answer(cx, key, body, fresh),
        SummaryAct::Seat => seat_answer(cx, key, body, fresh),
        SummaryAct::Go => go_answer(cx, key, body, fresh),
    }
}

/// The prefix of the row an act makes.
fn id_prefix(act: SummaryAct) -> &'static str {
    match act {
        SummaryAct::Start => ROUND_ID_PREFIX,
        SummaryAct::Seat => FINDING_ID_PREFIX,
        SummaryAct::Go => GO_ID_PREFIX,
    }
}

fn fresh_for(act: SummaryAct) -> Option<Fresh> {
    let id = crate::sessions::new_id(id_prefix(act)).ok()?;
    Some(Fresh {
        id,
        now: crate::sessions::now_rfc3339(),
    })
}

/// Run `f` with this aibd's context off the async threads; then do what it left.
async fn with_cx(st: &AppState, f: impl FnOnce(&SumCx<'_>) -> Said + Send + 'static) -> Said {
    let store = st.store.clone();
    let got = tokio::task::spawn_blocking(move || {
        let after = RefCell::new(Vec::new());
        let said = {
            let cx = SumCx {
                on: plugin_on(),
                opened: opened(),
                store: &store,
                after: &after,
            };
            f(&cx)
        };
        (said, after.into_inner())
    })
    .await;
    let (said, after) = got.unwrap_or_else(|_| (Err(not_finished()), Vec::new()));
    for a in after {
        then(st, a).await;
    }
    said
}

/// A page's act of the summary (seat_input let only the built-in page in this pairing through).
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some(key) = crate::contacts_api::page_key(&crate::guard::Caller::Page(page)) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Some(act) = SummaryAct::of(&body) else {
        return bad("invalid_request", "not an act of the summary").into_response();
    };
    let Some(fresh) = fresh_for(act) else {
        return not_finished().into_response();
    };
    said(with_cx(&st, move |cx| page_answer(act, cx, &key, &body, fresh)).await)
}

/// A seat token's act of the summary: none is a seat's.
pub async fn seat_act(_st: AppState, _seat: String, _body: Value) -> Response {
    page_only().into_response()
}

/// `GET /api/v1/dev-flow/projects/{id}/summary`.
pub async fn summary(
    axum::extract::State(st): axum::extract::State<AppState>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if !id_ok(&id) {
        return bad("invalid_request", "project is an id").into_response();
    }
    said(with_cx(&st, move |cx| read_answer(cx, &id)).await)
}

// ---- the seats' answers, the time and the end (async) ----

/// A reading seat aibd waits on: its round and brand, what its model said this turn so far
/// and whether it went past [`REPLY_MAX`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Wait {
    round: String,
    brand: String,
    said: String,
    over: bool,
}

/// How many seats are waited on (a line of any other seat costs one load).
static WAITERS: AtomicUsize = AtomicUsize::new(0);

fn waiting() -> std::sync::MutexGuard<'static, HashMap<String, Wait>> {
    static W: OnceLock<Mutex<HashMap<String, Wait>>> = OnceLock::new();
    W.get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// `seat` reads for `brand` of `round` now: its turn's end is taken.
pub(crate) fn wait_for(seat: &str, round: &str, brand: &str) {
    let mut g = waiting();
    let w = Wait {
        round: round.to_owned(),
        brand: brand.to_owned(),
        ..Wait::default()
    };
    g.insert(seat.to_owned(), w);
    WAITERS.store(g.len(), Ordering::Relaxed);
}

fn stop_waiting(seat: &str) -> Option<Wait> {
    let mut g = waiting();
    let w = g.remove(seat);
    WAITERS.store(g.len(), Ordering::Relaxed);
    w
}

/// What a reading seat's turn came to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Heard {
    seat: String,
    round: String,
    brand: String,
    text: String,
    over: bool,
    failed: Option<&'static str>,
}

fn channel() -> &'static OnceLock<tokio::sync::mpsc::UnboundedSender<Heard>> {
    static TX: OnceLock<tokio::sync::mpsc::UnboundedSender<Heard>> = OnceLock::new();
    &TX
}

fn send(h: Heard) {
    if let Some(tx) = channel().get() {
        let _ = tx.send(h);
    }
}

/// Why a brand is not asked though its seats open read-only (afb95 5.2 N1, aeb5c N3).
pub const NO_READER_WIRE: &str = "no_reader_wire";

/// The brands whose output [`texts_of`] does not read: asked, they would only time out.
fn no_reader(brand: &str) -> bool {
    brand == "codex"
}

/// The text blocks of an assistant line (the Claude-shaped stream every wire but codex's gives).
fn texts_of(v: &Value) -> Vec<&str> {
    v["message"]["content"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|b| b["type"] == "text")
                .filter_map(|b| b["text"].as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// One line of a seat's output (sessions, the Claude-shaped lines): a reading seat's model's
/// words are kept for its turn's end, up to [`REPLY_MAX`]; past it, or a line cut, the reply
/// is 讀不懂 (18992 r2 N1: never cut). Nothing when no seat is waited on.
pub fn heard(seat: &str, line: &[u8], cut: bool) {
    if WAITERS.load(Ordering::Relaxed) == 0 {
        return;
    }
    let mut g = waiting();
    let Some(w) = g.get_mut(seat) else {
        return;
    };
    if cut {
        w.over = true;
        return;
    }
    let Ok(v) = serde_json::from_slice::<Value>(line) else {
        return;
    };
    if v.get("type").and_then(Value::as_str) != Some("assistant") {
        return;
    }
    for t in texts_of(&v) {
        if w.said.len() + t.len() > REPLY_MAX {
            w.over = true;
        } else {
            w.said.push_str(t);
        }
    }
}

/// A reading seat's turn ended (the line that ends it): its answer is the turn's result, or the
/// words it said on the way when the result has none; an error is 停了. Never blocks.
pub fn turn_ended(seat: &str, line: &[u8], cut: bool) {
    if WAITERS.load(Ordering::Relaxed) == 0 {
        return;
    }
    let Some(w) = stop_waiting(seat) else {
        return;
    };
    let v: Value = if cut {
        Value::Null
    } else {
        serde_json::from_slice(line).unwrap_or(Value::Null)
    };
    let failed = (v["is_error"] == json!(true)).then_some("turn_error");
    let result = v["result"].as_str().unwrap_or("");
    let text = if result.trim().is_empty() {
        w.said
    } else {
        result.to_owned()
    };
    send(Heard {
        seat: seat.to_owned(),
        round: w.round,
        brand: w.brand,
        over: w.over || cut || text.len() > REPLY_MAX,
        text,
        failed,
    });
}

/// A reading seat stopped or could not start before its turn ended (sessions): 停了 with the
/// code. Never blocks.
pub fn failed(seat: &str, code: &'static str) {
    if WAITERS.load(Ordering::Relaxed) == 0 {
        return;
    }
    let Some(w) = stop_waiting(seat) else {
        return;
    };
    send(Heard {
        seat: seat.to_owned(),
        round: w.round,
        brand: w.brand,
        text: String::new(),
        over: false,
        failed: Some(code),
    });
}

/// The rounds that ended, so their waits stop early.
fn woke() -> &'static (Mutex<u64>, Condvar) {
    static WOKE: OnceLock<(Mutex<u64>, Condvar)> = OnceLock::new();
    WOKE.get_or_init(|| (Mutex::new(0), Condvar::new()))
}

fn ended_rounds() -> std::sync::MutexGuard<'static, HashSet<String>> {
    static E: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    E.get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn round_over(round: &str) {
    ended_rounds().insert(round.to_owned());
    let (m, cv) = woke();
    *m.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    cv.notify_all();
}

/// A round's end: its own thread on the registered timer ([`crate::timers::DEV_FLOW_SUMMARY_WAIT`],
/// R2) until `secs` from now or the round ends sooner; at the end, the brands left time out.
fn arm(st: &AppState, round: String, secs: u64) {
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let st = st.clone();
    let spawned = std::thread::Builder::new()
        .name("dev-flow-summary-wait".into())
        .spawn(move || {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
            let op = crate::timers::DEV_FLOW_SUMMARY_WAIT.begin(Some(deadline));
            let (m, cv) = woke();
            let mut seen = *m.lock().unwrap_or_else(|e| e.into_inner());
            while !ended_rounds().contains(&round) {
                if !op.tick_or_wake(m, cv, &mut seen) {
                    drop(op);
                    rt.spawn(async move { time_out(&st, &round).await });
                    return;
                }
            }
            ended_rounds().remove(&round);
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "dev-flow: the summary's wait did not start");
    }
}

/// What an act left, done after its answer.
async fn then(st: &AppState, a: After) {
    match a {
        After::Send(n) => {
            if let Err(code) = crate::seat_send::flow_send(st, &n.seat, &n.text, &n.key).await {
                tracing::warn!(seat = %n.seat, code, "dev-flow: the summary's words not sent");
                if let Some(w) = stop_waiting(&n.seat) {
                    let body = json!({ "reason": code });
                    end_brand(st, &w.round, &w.brand, Some(&n.seat), ENDED_FAILED, body).await;
                }
            }
        }
        After::Arm(round, secs) => arm(st, round, secs),
        After::Finish(round) => finish(st, &round).await,
    }
}

/// A brand's end: its row once, its seat closed through the seat's own close path (L1), then
/// the round merged if every brand ended.
async fn end_brand(
    st: &AppState,
    round: &str,
    brand: &str,
    seat: Option<&str>,
    ended: &'static str,
    body: Value,
) {
    let (r, b, store) = (round.to_owned(), brand.to_owned(), st.store.clone());
    let wrote = tokio::task::spawn_blocking(move || {
        let db = gate(plugin_on(), opened()).ok()?;
        let id = crate::sessions::new_id(FINDING_ID_PREFIX).ok()?;
        end_now(&db, &store, &r, &b, ended, &body, id).ok()
    })
    .await
    .ok()
    .flatten()
    .unwrap_or(false);
    if let Some(seat) = seat {
        stop_waiting(seat);
        let _ = crate::seats::archive_as(st.clone(), seat.to_owned(), CLOSE_BY).await;
    }
    if wrote {
        finish(st, round).await;
    }
}

/// The round merged, if every brand ended; its wait stops.
async fn finish(st: &AppState, round: &str) {
    let (r, store) = (round.to_owned(), st.store.clone());
    let made = tokio::task::spawn_blocking(move || {
        let db = gate(plugin_on(), opened()).ok()?;
        let id = crate::sessions::new_id(SUMMARY_ID_PREFIX).ok()?;
        finish_with(&db, &store, &r, id).ok().flatten()
    })
    .await
    .ok()
    .flatten();
    if made.is_some() {
        round_over(round);
    }
}

/// The round's time is up: each brand left is 逾時 and its seat closed; the summary is made of
/// what came (L1).
async fn time_out(st: &AppState, round: &str) {
    let r = round.to_owned();
    let left = tokio::task::spawn_blocking(move || {
        let db = gate(plugin_on(), opened()).ok()?;
        let round = db.summary_round(&r).ok()??;
        let rows = db.summary_findings(&r).ok()?;
        Some(left_of(&round, &rows))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_default();
    for (brand, seat) in left {
        let body = json!({ "reason": "timeout" });
        end_brand(st, round, &brand, seat.as_deref(), ENDED_TIMEOUT, body).await;
    }
    finish(st, round).await;
}

/// What a reading seat's turn came to, recorded: 停了, 讀不懂 (past the size) or its reply
/// checked against the tree now.
async fn took(st: &AppState, h: Heard) {
    if let Some(code) = h.failed {
        let body = json!({ "reason": code });
        return end_brand(st, &h.round, &h.brand, Some(&h.seat), ENDED_FAILED, body).await;
    }
    if h.over {
        let body = json!({ "reason": "too_long" });
        return end_brand(
            st,
            &h.round,
            &h.brand,
            Some(&h.seat),
            ENDED_UNREADABLE,
            body,
        )
        .await;
    }
    let (r, text) = (h.round.clone(), h.text);
    let judged = tokio::task::spawn_blocking(move || {
        let db = gate(plugin_on(), opened()).ok()?;
        let round = db.summary_round(&r).ok()??;
        let view = db.split_view(&round.project).ok()??;
        Some(judge(&text, &TreeNow::of(&view)))
    })
    .await
    .ok()
    .flatten();
    let (ended, body) = judged.unwrap_or((ENDED_UNREADABLE, json!({ "reason": "not_read" })));
    end_brand(st, &h.round, &h.brand, Some(&h.seat), ended, body).await;
}

/// At aibd's start: the seats' answers are taken from here on, and each round still running
/// waits again for what is left of its time (its seats' answers are waited on again).
pub fn start(st: AppState) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Heard>();
    if channel().set(tx).is_err() {
        return;
    }
    let taker = st.clone();
    tokio::spawn(async move {
        while let Some(h) = rx.recv().await {
            took(&taker, h).await;
        }
    });
    tokio::spawn(async move {
        let running = tokio::task::spawn_blocking(|| {
            let db = gate(plugin_on(), opened()).ok()?;
            let rounds = db.running_rounds().ok()?;
            let mut out = Vec::new();
            for r in rounds {
                let rows = db.summary_findings(&r.id).ok()?;
                out.push((r.id.clone(), r.due_unix, left_of(&r, &rows)));
            }
            Some(out)
        })
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        for (round, due, left) in running {
            for (brand, seat) in &left {
                if let Some(seat) = seat {
                    wait_for(seat, &round, brand);
                }
            }
            let secs = u64::try_from(due.saturating_sub(now_unix())).unwrap_or(0);
            arm(&st, round, secs);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_flow_split::LEVELS;
    use aib_core::flowrec::event::{SUMMARY_HEARD, SUMMARY_MADE, SUMMARY_STARTED};
    use aib_store::flow::{
        DeferAct, DraftLock, DraftRow, ItemMove, NewBreakdown, NewPoint, NewProject, PointRow, Put,
        Request, SplitItem, TalkRow, Wrote, LEVEL_MAJOR, LEVEL_MINOR, LEVEL_OUTLINE, LEVEL_TASK,
        PERSON, POINT_DECIDED, SOURCE_HUMAN_POST,
    };
    use aib_store::{Seat, SeatMeta};
    use std::sync::Arc;

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const P: &str = "dfp_kiwi";
    /// The provider samples the reply tests read (see the file's own note: synthetic until
    /// each brand's real read-only seat is measured).
    const FIXTURES: &str = include_str!("dev_flow_summary.fixtures.json");

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        after: RefCell<Vec<After>>,
        n: AtomicUsize,
        _dir: tempfile::TempDir,
    }

    fn key(k: &str) -> ReqKey {
        ReqKey {
            who: PAGE.to_owned(),
            req_key: k.to_owned(),
            body_sha: k.to_owned(),
            at: AT.to_owned(),
        }
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store open"));
        let p = NewProject {
            id: P.to_owned(),
            name: "Kiwi Orchard".to_owned(),
            station: "draft".to_owned(),
            budget_milli: None,
            ruleset: "builtin:general".to_owned(),
            created_at: AT.to_owned(),
        };
        let req = Request {
            who: PAGE.to_owned(),
            req_key: "p".to_owned(),
            body_sha: "p".to_owned(),
            answer: "{}".to_owned(),
            at: AT.to_owned(),
        };
        db.create_project(p, req).expect("project");
        Here {
            db,
            store,
            after: RefCell::new(Vec::new()),
            n: AtomicUsize::new(0),
            _dir: dir,
        }
    }

    fn split(id: &str, parent: Option<&str>, level: i64) -> SplitItem {
        SplitItem {
            id: id.to_owned(),
            key: id.to_owned(),
            parent: parent.map(str::to_owned),
            level,
            name: format!("做 {id}"),
            how_to_test: format!("{id} 打開還在"),
            est_min: Some(30),
            too_big: false,
        }
    }

    /// The tree of the tests: one outline, majors m1 and m2, minors s1 (under m1) and s2
    /// (under m2), tasks t1 and t2 under s1 and t3 under s2; `needs` as (item, needs).
    fn broken(h: &Here, needs: &[(&str, &str)]) {
        let items = vec![
            split("o", None, LEVEL_OUTLINE),
            split("m1", Some("o"), LEVEL_MAJOR),
            split("m2", Some("o"), LEVEL_MAJOR),
            split("s1", Some("m1"), LEVEL_MINOR),
            split("s2", Some("m2"), LEVEL_MINOR),
            split("t1", Some("s1"), LEVEL_TASK),
            split("t2", Some("s1"), LEVEL_TASK),
            split("t3", Some("s2"), LEVEL_TASK),
        ];
        let kept_items: Vec<Value> = items
            .iter()
            .map(|i| {
                let rows: Vec<&str> = if i.level == LEVEL_MINOR {
                    vec!["dfq_1"]
                } else {
                    Vec::new()
                };
                json!({ "key": i.key, "id": i.id, "from_rows": rows,
                        "part": format!("{} 那一部分", i.id), "shared_base": false, "needs": [] })
            })
            .collect();
        let skipped = json!([{ "row": "dfq_9", "why": "ROWWHY-unique-7f3a" }]);
        let b = NewBreakdown {
            id: "dfb_1".to_owned(),
            project: P.to_owned(),
            draft_version: 1,
            breaker_row: None,
            tree_json: json!({ "items": kept_items, "order_hint": [] }).to_string(),
            rows_skipped_json: skipped.to_string(),
            who: "seat:seat_a1".to_owned(),
            at: AT.to_owned(),
            items,
            needs: needs
                .iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect(),
        };
        draft_ready(&h.db);
        let hash = crate::dev_flow_api::sha256_hex;
        let w =
            h.db.submit_breakdown(b, key("bd"), kept, hash, |b| b.id.clone())
                .expect("breakdown");
        assert!(matches!(w, Wrote::New(_)), "reason: not_broken_down");
    }

    impl Here {
        fn cx(&self) -> SumCx<'_> {
            SumCx {
                on: true,
                opened: Ok(self.db.clone()),
                store: &self.store,
                after: &self.after,
            }
        }

        fn fresh(&self, act: SummaryAct) -> Fresh {
            let n = self.n.fetch_add(1, Ordering::SeqCst);
            Fresh {
                id: format!("{}{n}", id_prefix(act)),
                now: AT.to_owned(),
            }
        }

        fn page(&self, body: &Value) -> Said {
            let act = SummaryAct::of(body).expect("reason: not_a_summary_act");
            page_answer(act, &self.cx(), PAGE, body, self.fresh(act))
        }

        fn tree_rev(&self) -> i64 {
            self.db.project(P).expect("read").expect("project").tree_rev
        }

        fn view(&self) -> Value {
            ok(read_answer(&self.cx(), P))
        }

        fn chars(&self) -> i64 {
            self.view()["chars"].as_i64().expect("reason: no_chars")
        }

        /// A round of `brands` started as the page does after its confirm row.
        fn start(&self, brands: &[&str], k: &str) -> Said {
            let body = json!({
                "type": SUMMARY_START,
                "project": P,
                "brands": brands,
                "tree_rev": self.tree_rev(),
                "chars": self.chars(),
                "idem_key": k,
            });
            self.page(&body)
        }

        fn seat(&self, round: &str, brand: &str, seat: Option<&str>, k: &str) -> Said {
            let mut body = json!({ "type": SUMMARY_SEAT, "round": round, "brand": brand,
                                   "idem_key": k });
            match seat {
                Some(s) => body["seat"] = json!(s),
                None => body["why"] = json!("brand"),
            }
            self.page(&body)
        }

        /// A seat of `brand` open in the main database, in `mode`, its model `model`.
        fn opened_seat(&self, id: &str, brand: &str, mode: &str, model: Option<&str>) {
            self.opened_seat_at(id, brand, mode, model, AT);
        }

        fn opened_seat_at(&self, id: &str, brand: &str, mode: &str, model: Option<&str>, at: &str) {
            let seat = Seat {
                seat_id: id.to_owned(),
                name: id.to_owned(),
                state: "CREATED".to_owned(),
                revision: 1,
                created_at: at.to_owned(),
                updated_at: at.to_owned(),
            };
            let meta = SeatMeta {
                seat_id: id.to_owned(),
                provider: brand.to_owned(),
                role: None,
                cwd: "/w".to_owned(),
                model: model.map(str::to_owned),
                model_pinned: false,
                resume_id: None,
                project_uid: None,
                persona_uid: Some("aib000".to_owned()),
                brain_route: None,
                updated_at: AT.to_owned(),
                mode: Some(mode.to_owned()),
                axis_id: None,
                cabin: None,
            };
            let event = aib_store::NewEvent {
                event_id: format!("ev_{id}"),
                aggregate_type: "seat".to_owned(),
                aggregate_id: id.to_owned(),
                sequence: 1,
                event_type: "seat.created".to_owned(),
                correlation_id: None,
                occurred_at: AT.to_owned(),
                payload: json!({}),
            };
            let made = self
                .store
                .create_seat_with_meta(seat, meta, event, None, 201, json!({}));
            assert!(made.is_ok(), "reason: seat_not_made {id}");
        }

        /// A reading seat's reply, as aibd takes it at its turn's end (no seat closed here).
        fn replied(&self, round: &str, brand: &str, text: &str) -> bool {
            let r = self.db.summary_round(round).expect("read").expect("round");
            let view = self.db.split_view(&r.project).expect("view").expect("p");
            let (ended, body) = judge(text, &TreeNow::of(&view));
            let id = format!("dfh_r{}", self.n.fetch_add(1, Ordering::SeqCst));
            end_now(&self.db, &self.store, round, brand, ended, &body, id).expect("end")
        }

        fn finish(&self, round: &str) -> Option<SummaryRow> {
            let id = format!("dfz_{}", self.n.fetch_add(1, Ordering::SeqCst));
            finish_with(&self.db, &self.store, round, id).expect("finish")
        }

        /// The time is up for `round`, as aibd's wait ends it (no seat closed here).
        fn time_up(&self, round: &str) -> Option<SummaryRow> {
            let r = self.db.summary_round(round).expect("read").expect("round");
            let rows = self.db.summary_findings(round).expect("rows");
            for (brand, _) in left_of(&r, &rows) {
                let id = format!("dfh_t{}", self.n.fetch_add(1, Ordering::SeqCst));
                let body = json!({ "reason": "timeout" });
                end_now(
                    &self.db,
                    &self.store,
                    round,
                    &brand,
                    ENDED_TIMEOUT,
                    &body,
                    id,
                )
                .expect("end");
            }
            self.finish(round)
        }

        /// 5.1.2's move among the same parent, at the tree_rev now (the store's own write).
        fn move_to(&self, item: &str, parent: &str, position: i64) {
            let m = ItemMove {
                id: item.to_owned(),
                parent: Some(parent.to_owned()),
                position,
                tree_rev: self.tree_rev(),
            };
            let k = format!("mv{}", self.n.fetch_add(1, Ordering::SeqCst));
            let w = self
                .db
                .move_item(m, key(&k), kept, |i| i.id.clone())
                .expect("move");
            assert!(matches!(w, Wrote::New(_)), "reason: not_moved");
        }

        fn defer(&self, item: &str) {
            let d = DeferAct {
                id: format!("dfx_{item}"),
                item: item.to_owned(),
                reason: None,
                at: aib_store::flow::DeferAt::Tree(self.tree_rev()),
                who: PERSON.to_owned(),
                close: Vec::new(),
                runs: Vec::new(),
            };
            let k = format!("df{item}");
            let w = self
                .db
                .defer_item(d, key(&k), kept, |_| String::new(), |_| Vec::new())
                .expect("defer");
            assert!(matches!(w, Wrote::New(_)), "reason: not_deferred");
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

    /// The talk (collector `seat:seat_a1`) and its draft version 1 confirmed, those a test
    /// made kept: what a breakdown is read against in its own write (afb95 REVIEW ef01b0ff7
    /// L1, in INT before 5.2 came).
    fn draft_ready(db: &FlowDb) {
        if db.talk(P).expect("talk").is_none() {
            let t = TalkRow {
                id: "dfc_ready".to_owned(),
                project: P.to_owned(),
                thread_id: "t_00112233aabbccdd".to_owned(),
                collector: "seat:seat_a1".to_owned(),
                set_by: PAGE.to_owned(),
                at: AT.to_owned(),
            };
            let talk = db.open_talk(t, key("t-ready"), talk_kept).expect("talk");
            assert!(matches!(talk, Put::New(_)), "reason: talk_not_opened");
        }
        if db.draft(P, 1).expect("draft").is_none() {
            let d = DraftRow {
                id: "dfd_ready".to_owned(),
                project: P.to_owned(),
                version: 0,
                rows_json: String::new(),
                sha256: String::new(),
                made_at: AT.to_owned(),
                lock: None,
            };
            let rows = crate::dev_flow_talk::draft_rows;
            let made = db
                .make_draft(d, key("d-ready"), rows, draft_kept)
                .expect("draft");
            assert!(matches!(made, Put::New(_)), "reason: draft_not_made");
        }
        let d = db.draft(P, 1).expect("draft").expect("reason: no_draft");
        if d.lock.is_none() {
            let lock = DraftLock {
                who: PERSON.to_owned(),
                at: AT.to_owned(),
            };
            let (p, k) = (P.to_owned(), key("l-ready"));
            let locked = db
                .lock_draft(p, 1, d.sha256, lock, k, draft_kept)
                .expect("lock");
            assert!(matches!(locked, Put::New(_)), "reason: draft_not_locked");
        }
    }

    fn ok(s: Said) -> Value {
        match s {
            Ok((StatusCode::OK, v)) => v,
            Ok((status, v)) => panic!("answered {status} {v}"),
            Err(r) => panic!("refused {} {}", r.code, r.message),
        }
    }

    fn code(s: &Said) -> (StatusCode, String) {
        match s {
            Ok((status, v)) => (*status, v["code"].as_str().unwrap_or_default().to_owned()),
            Err(r) => (r.status, r.code.to_owned()),
        }
    }

    fn text(v: &Value) -> String {
        v.as_str().expect("reason: not_text").to_owned()
    }

    fn rows_of(z: &SummaryRow) -> Vec<Value> {
        serde_json::from_str(&z.rows_json).expect("rows")
    }

    /// A fixture's reply text by its name (every one is marked synthetic in the file).
    fn fixture(name: &str) -> String {
        let v: Value = serde_json::from_str(FIXTURES).expect("fixtures");
        let f = v["replies"]
            .as_array()
            .expect("replies")
            .iter()
            .find(|r| r["name"] == name)
            .expect("reason: no_such_fixture");
        assert_eq!(f["synthetic"], true, "reason: fixture_not_marked");
        text(&f["text"])
    }

    /// A reply in the fenced shape, with these findings.
    fn reply(findings: Value) -> String {
        let r = json!({ "headline": "change", "findings": findings });
        format!("看過了。\n```json\n{r}\n```\n")
    }

    // DSM1 (r2 M1) AIB's own: t1 needs t2 with t2 after it under the same minor ⇒ one 順序反了,
    // from AIB, fix swap; t2 moved before t1 ⇒ no such row next round; t1 needs t3 (another
    // minor) ⇒ the row with no fix; t3 put aside ⇒ 少了前面, fix 加回來 t3's root
    #[test]
    fn aib_finds_the_order_backwards_itself_and_a_fix_of_one_parent() {
        let h = here();
        broken(&h, &[("t1", "t2")]);
        let view = h.db.split_view(P).expect("view").expect("p");
        let now = TreeNow::of(&view);
        let found = aib_findings(&view, &now);
        assert_eq!(found.len(), 1, "reason: aib_did_not_count");
        assert_eq!(found[0].kind, WRONG_ORDER);
        let fix = found[0].fix.as_ref().expect("reason: no_swap");
        assert_eq!((fix.action.as_str(), fix.items.len()), (SWAP, 2));
        h.move_to("t2", "s1", 1);
        let view = h.db.split_view(P).expect("view").expect("p");
        assert!(
            aib_findings(&view, &TreeNow::of(&view)).is_empty(),
            "reason: still_backwards"
        );
        let h = here();
        broken(&h, &[("t1", "t3")]);
        let view = h.db.split_view(P).expect("view").expect("p");
        let found = aib_findings(&view, &TreeNow::of(&view));
        assert_eq!(found.len(), 1);
        assert!(found[0].fix.is_none(), "reason: fix_across_parents");
        h.defer("t3");
        let view = h.db.split_view(P).expect("view").expect("p");
        let found = aib_findings(&view, &TreeNow::of(&view));
        assert_eq!(found[0].kind, MISSING_PREREQ, "reason: missing_not_found");
        let fix = found[0].fix.as_ref().expect("reason: no_undefer");
        assert_eq!(
            (fix.action.as_str(), fix.items.clone()),
            (UNDEFER, vec!["t3".to_owned()])
        );
    }

    // DSM2 (5.2.1; 18992 r1 L1, R24) a round: the brands checked, N as shown, one at a time
    // (409 summary_running), the round's event; a stale tree_rev or N is 409
    #[test]
    fn a_round_starts_once_with_what_the_page_showed() {
        let h = here();
        broken(&h, &[]);
        let mut body = json!({
            "type": SUMMARY_START, "project": P, "brands": ["claude"],
            "tree_rev": h.tree_rev(), "chars": h.chars() + 1, "idem_key": "s0",
        });
        assert_eq!(
            code(&h.page(&body)),
            (StatusCode::CONFLICT, "summary_changed".to_owned())
        );
        body["chars"] = json!(h.chars());
        body["tree_rev"] = json!(h.tree_rev() - 1);
        body["idem_key"] = json!("s0b");
        let stale = h.page(&body);
        assert_eq!(
            code(&stale),
            (StatusCode::CONFLICT, "revision_mismatch".to_owned())
        );
        let v = ok(h.start(&["claude"], "s1"));
        assert_eq!(v["round"]["brands"], json!(["claude"]));
        assert_eq!(v["round"]["chars"], h.chars());
        let again = h.start(&["claude"], "s2");
        assert_eq!(
            code(&again),
            (StatusCode::CONFLICT, "summary_running".to_owned())
        );
        let twice = h.start(&["claude", "claude"], "s3");
        assert_eq!(
            code(&twice),
            (StatusCode::BAD_REQUEST, "brand_unknown".to_owned())
        );
        assert!(h
            .after
            .borrow()
            .iter()
            .any(|a| matches!(a, After::Arm(_, s) if *s == SUMMARY_WAIT_SECS)));
        let agg = crate::dev_flow::aggregate_of(P);
        let events = h.store.events_of(&agg, 0, 50).expect("events");
        assert!(
            events.iter().any(|e| e.event_type == SUMMARY_STARTED),
            "reason: no_event"
        );
    }

    // DSM3 (18992 r1 M1, live) a brand whose seats open read-only here only is taken; one with
    // no read-only seat here is 400 brand_cannot_read (pipe_modes, counted now)
    #[test]
    fn a_round_reads_with_brands_that_open_read_only_here() {
        for b in aib_seatopen::AIB2_BRANDS {
            assert_eq!(
                crate::dev_flow_team::can_read(b),
                aib_seatopen::pipe_modes(b).contains(&"safe"),
                "reason: read_not_live {b}"
            );
        }
        let h = here();
        broken(&h, &[]);
        let v = ok(h.start(&["claude", "grok"], "s1"));
        assert_eq!(v["round"]["brands"], json!(["claude", "grok"]));
    }

    // DSM52 (afb95 5.2 N1, aeb5c N3) a brand whose answer aibd does not read is not asked, and
    // the page is told why
    #[test]
    fn a_brand_aibd_does_not_hear_is_not_asked() {
        let h = here();
        broken(&h, &[]);
        let no = h.start(&["claude", "codex"], "s1");
        let (status, code) = code(&no);
        assert_eq!(status, StatusCode::BAD_REQUEST, "reason: codex_asked");
        // where codex opens no read-only seat at all, that is said first
        let heard = crate::dev_flow_team::can_read("codex");
        let want = if heard {
            NO_READER_WIRE
        } else {
            "brand_cannot_read"
        };
        assert_eq!(code, want);
        assert!(!no_reader("claude") && !no_reader("grok"));
    }

    // DSM53 (aeb5c 5.2 N1 N2) a seat the person opened before the round is not given its words
    #[test]
    fn a_seat_opened_before_the_round_is_not_its_reader() {
        let h = here();
        broken(&h, &[]);
        let v = ok(h.start(&["claude"], "s1"));
        let round = text(&v["round"]["id"]);
        h.opened_seat_at(
            "seat_old",
            "claude",
            "safe",
            None,
            "2026-12-12T08:59:59.999Z",
        );
        let no = h.seat(&round, "claude", Some("seat_old"), "k1");
        assert_eq!(
            code(&no),
            (StatusCode::CONFLICT, "seat_before_round".to_owned()),
            "reason: an_old_seat_read"
        );
        assert!(stop_waiting("seat_old").is_none());
    }

    // DSM4 (18992 r1 M2, R33) the seat: open, of the brand, read-only; recorded with the model
    // the seat has (none: null, r3 L2); its words go once under the round's key; 沒開 too
    #[test]
    fn a_reading_seat_is_open_of_its_brand_and_read_only() {
        let h = here();
        broken(&h, &[]);
        let v = ok(h.start(&["claude", "grok", "agy"], "s1"));
        let round = text(&v["round"]["id"]);
        h.opened_seat("seat_c1", "claude", "safe", None);
        h.opened_seat("seat_w1", "claude", "work", Some("opus"));
        h.opened_seat("seat_g1", "grok", "safe", Some("grok-4"));
        let work = h.seat(&round, "claude", Some("seat_w1"), "k1");
        assert_eq!(
            code(&work),
            (StatusCode::BAD_REQUEST, "seat_not_read_only".to_owned())
        );
        let other = h.seat(&round, "claude", Some("seat_g1"), "k2");
        assert_eq!(
            code(&other),
            (StatusCode::BAD_REQUEST, "seat_not_brand".to_owned())
        );
        let never = h.seat(&round, "claude", Some("seat_n1"), "k3");
        assert_eq!(
            code(&never),
            (StatusCode::CONFLICT, "seat_not_open".to_owned())
        );
        let c = ok(h.seat(&round, "claude", Some("seat_c1"), "k4"));
        assert_eq!(c["heard"]["model"], Value::Null, "reason: model_made_up");
        let g = ok(h.seat(&round, "grok", Some("seat_g1"), "k5"));
        assert_eq!(g["heard"]["model"], "grok-4");
        let none = ok(h.seat(&round, "agy", None, "k6"));
        assert_eq!(none["heard"]["ended"], ENDED_NOT_OPENED);
        let twice = h.seat(&round, "grok", Some("seat_g1"), "k7");
        assert_eq!(
            code(&twice),
            (StatusCode::CONFLICT, "brand_named".to_owned())
        );
        let sends: Vec<Note> = h
            .after
            .borrow()
            .iter()
            .filter_map(|a| match a {
                After::Send(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(sends.len(), 2, "reason: words_not_sent_once_a_seat");
        assert_eq!(sends[0].key, format!("{READ_KEY_PREFIX}{round}:claude"));
        assert!(sends[0].text.starts_with(INPUT_HEAD));
        assert!(stop_waiting("seat_c1").is_some(), "reason: not_waited_on");
        assert!(stop_waiting("seat_g1").is_some());
    }

    // DSM5 (aeb5c r3 L1, R32) a reading seat is no member of the talk: its words are the
    // breakdown's own (id, key, name, part, how_to_test, needs, minutes, from_rows as ids),
    // never a point's words, a quote, a row's why
    #[test]
    fn a_reading_seat_is_given_the_breakdowns_words_only() {
        let h = here();
        let t = TalkRow {
            id: "dfc_1".to_owned(),
            project: P.to_owned(),
            thread_id: "t_00112233aabbccdd".to_owned(),
            collector: "seat:seat_a1".to_owned(),
            set_by: PAGE.to_owned(),
            at: AT.to_owned(),
        };
        let talk = h.db.open_talk(t, key("t1"), talk_kept).expect("talk");
        assert!(matches!(talk, Put::New(_)), "reason: talk_not_opened");
        let row = PointRow {
            id: "dfq_1".to_owned(),
            rev: 1,
            project: P.to_owned(),
            text: "POINTWORDS-unique-91c2".to_owned(),
            state: POINT_DECIDED.to_owned(),
            source: SOURCE_HUMAN_POST.to_owned(),
            post_id: Some("post_1".to_owned()),
            quote: Some("QUOTE-unique-5d0e".to_owned()),
            who: PERSON.to_owned(),
            at: AT.to_owned(),
        };
        let put =
            h.db.put_point(NewPoint { row, after: None }, None, key("q1"), point_kept)
                .expect("point");
        assert!(matches!(put, Put::New(_)), "reason: point_not_put");
        let d = DraftRow {
            id: "dfd_1".to_owned(),
            project: P.to_owned(),
            version: 0,
            rows_json: String::new(),
            sha256: String::new(),
            made_at: AT.to_owned(),
            lock: None,
        };
        let made =
            h.db.make_draft(d, key("d1"), crate::dev_flow_talk::draft_rows, draft_kept)
                .expect("draft");
        assert!(matches!(made, Put::New(_)), "reason: draft_not_made");
        broken(&h, &[("t2", "t1")]);
        let v = ok(h.start(&["claude"], "s1"));
        let round = text(&v["round"]["id"]);
        let r = h.db.summary_round(&round).expect("read").expect("round");
        for unique in [
            "POINTWORDS-unique-91c2",
            "QUOTE-unique-5d0e",
            "ROWWHY-unique-7f3a",
        ] {
            assert!(
                !r.input_text.contains(unique),
                "reason: words_not_the_breakdowns {unique}"
            );
        }
        let block = r
            .input_text
            .strip_prefix(INPUT_HEAD)
            .expect("reason: no_head");
        let items: Vec<Value> = serde_json::from_str(block).expect("reason: not_one_array");
        assert_eq!(items.len(), 8);
        let s1 = items.iter().find(|i| i["id"] == "s1").expect("s1");
        assert_eq!(s1["from_rows"], json!(["dfq_1"]), "reason: rows_not_ids");
        assert_eq!(s1["part"], "s1 那一部分");
        let t2 = items.iter().find(|i| i["id"] == "t2").expect("t2");
        assert_eq!(t2["needs"], json!(["t1"]));
        let mut keys: Vec<&str> = t2
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        let allowed = [
            "deferred",
            "from_rows",
            "how_to_test",
            "id",
            "key",
            "level",
            "minutes",
            "name",
            "needs",
            "parent",
            "part",
            "place",
        ];
        assert_eq!(keys, allowed, "reason: more_than_the_breakdowns_fields");
        assert_eq!(r.chars, i64::try_from(block.chars().count()).expect("n"));
        assert!(LEVELS.iter().any(|(w, _)| t2["level"] == *w));
    }

    // DSM6 (18992 r1 M2, r2 N1; fixtures) the replies: the shape is taken; prose is 讀不懂 and
    // the other brand is still taken; an item of another project refuses that finding with
    // why; a swap across parents does not fit; 65 KiB is 讀不懂, never cut
    #[test]
    fn a_reply_is_read_in_its_one_shape_and_checked() {
        let h = here();
        broken(&h, &[]);
        let v = ok(h.start(&["claude", "grok", "copilot", "agy"], "s1"));
        let round = text(&v["round"]["id"]);
        assert!(h.replied(&round, "claude", &fixture("claude-shape")));
        assert!(h.replied(&round, "grok", &fixture("grok-prose")));
        let rows = h.db.summary_findings(&round).expect("rows");
        let claude = rows.iter().find(|f| f.brand == "claude").expect("claude");
        assert_eq!(claude.ended, ENDED_REPLIED, "reason: shape_not_taken");
        let grok = rows.iter().find(|f| f.brand == "grok").expect("grok");
        assert_eq!(grok.ended, ENDED_UNREADABLE, "reason: prose_taken");
        let odd = reply(json!([
            { "kind": "wrong_order", "items": ["t1", "dfi_other_project"], "text": "x" },
            { "kind": "wrong_order", "items": ["t1", "t3"],
              "fix": { "action": "swap", "items": ["t1", "t3"] } },
            { "kind": "made_up", "items": ["t1"] },
            { "kind": "waits", "items": ["t3"], "text": "t3 等 t1" },
        ]));
        assert!(h.replied(&round, "copilot", &odd));
        let rows = h.db.summary_findings(&round).expect("rows");
        let c = rows.iter().find(|f| f.brand == "copilot").expect("copilot");
        let kept: Value = serde_json::from_str(&c.finding_json).expect("json");
        assert_eq!(
            kept["findings"].as_array().map(Vec::len),
            Some(1),
            "reason: bad_taken"
        );
        let why: Vec<String> = kept["refused"]
            .as_array()
            .expect("refused")
            .iter()
            .map(|r| text(&r["reason"]))
            .collect();
        assert_eq!(
            why,
            ["item_not_in_project", "fix_does_not_fit", "kind_unknown"]
        );
        let long = format!("{}{}", reply(json!([])), "長".repeat(REPLY_MAX / 3 + 1));
        assert!(long.len() > REPLY_MAX);
        assert_eq!(
            reply_of(&long).err(),
            Some("too_long"),
            "reason: long_reply_read"
        );
        assert!(h.replied(&round, "agy", &long));
        let rows = h.db.summary_findings(&round).expect("rows");
        let a = rows.iter().find(|f| f.brand == "agy").expect("agy");
        assert_eq!(a.ended, ENDED_UNREADABLE, "reason: long_reply_taken");
        assert!(rows
            .iter()
            .any(|f| f.brand == "claude" && f.ended == ENDED_REPLIED));
        let many: Vec<Value> = (0..=FINDINGS_MAX)
            .map(|_| json!({ "kind": "waits", "items": ["t1"] }))
            .collect();
        assert_eq!(
            reply_of(&reply(json!(many))).err(),
            Some("too_many_findings")
        );
        let wide = vec!["t1"; FINDING_ITEMS_MAX + 1];
        let w = reply(json!([{ "kind": "waits", "items": wide }]));
        assert_eq!(reply_of(&w).err(), Some("too_many_items"));
        let extra = "```json\n{\"headline\":\"ok\",\"findings\":[],\"more\":1}\n```";
        assert_eq!(reply_of(extra).err(), Some("not_the_shape"));
        // every synthetic sample of the file reads as the file says
        let f: Value = serde_json::from_str(FIXTURES).expect("fixtures");
        for r in f["replies"].as_array().expect("replies") {
            let got = reply_of(&text(&r["text"])).is_ok();
            assert_eq!(got, r["reads"] == true, "reason: fixture {}", r["name"]);
        }
    }

    // DSM7 (5.2.2, 第 7 節) merged by aibd: two brands that both say 1.2 before 1.1 are one row
    // with both; the same items with another fix are another row; AIB's own row says so; no
    // fix on the order: 順序可以
    #[test]
    fn findings_merge_by_kind_items_and_fix_never_forced() {
        let swap = |a: &str, b: &str| Fix {
            action: SWAP.to_owned(),
            items: vec![a.to_owned(), b.to_owned()],
        };
        let f = |kind: &str, fix: Option<Fix>, t: &str| Finding {
            kind: kind.to_owned(),
            items: vec!["t2".to_owned(), "t1".to_owned()],
            text: Some(t.to_owned()),
            fix,
        };
        let one = Source {
            brand: "claude".to_owned(),
            model: Some("opus".to_owned()),
            findings: vec![f(WRONG_ORDER, Some(swap("t1", "t2")), "1.2 要在 1.1 前")],
        };
        let two = Source {
            brand: "grok".to_owned(),
            model: None,
            findings: vec![
                f(WRONG_ORDER, Some(swap("t2", "t1")), "先做 1.2"),
                f(MISSING_PREREQ, None, "加回來"),
            ],
        };
        let rows = merge(&[], &[one.clone(), two]);
        assert_eq!(rows.len(), 2, "reason: not_merged_or_forced");
        assert_eq!(
            rows[0]["by"].as_array().map(Vec::len),
            Some(2),
            "reason: not_two_brands"
        );
        assert_eq!(rows[0]["by"][1]["model"], Value::Null);
        assert_eq!(rows[0]["texts"].as_array().map(Vec::len), Some(2));
        assert_eq!(changes(&rows), 1);
        let aib = Finding {
            kind: WRONG_ORDER.to_owned(),
            items: vec!["t1".to_owned(), "t2".to_owned()],
            text: None,
            fix: Some(swap("t1", "t2")),
        };
        let rows = merge(&[aib], &[one]);
        assert_eq!(rows.len(), 1, "reason: aib_not_merged");
        assert_eq!(rows[0]["aib"], true);
        assert_eq!(rows[0]["by"][0]["brand"], "claude");
        let calm = Source {
            brand: "agy".to_owned(),
            model: None,
            findings: vec![f("longest", None, "t3 最久")],
        };
        assert_eq!(changes(&merge(&[], &[calm])), 0, "reason: ok_headline");
    }

    // DSM8 (r2 L1) while a round runs the read says how many brands ended, never what they said;
    // a brand ends once
    #[test]
    fn a_round_running_reads_only_how_many_answered() {
        let h = here();
        broken(&h, &[]);
        let v = ok(h.start(&["claude", "grok"], "s1"));
        let round = text(&v["round"]["id"]);
        let said = reply(json!([{ "kind": "waits", "items": ["t3"], "text": "SAID-unique-2b7c" }]));
        assert!(h.replied(&round, "claude", &said));
        assert!(
            !h.replied(&round, "claude", &said),
            "reason: a_brand_ended_twice"
        );
        assert!(h.finish(&round).is_none(), "reason: finished_early");
        let read = h.view();
        assert_eq!(read["running"]["ended"], 1, "reason: count");
        assert!(read["summaries"].as_array().is_some_and(Vec::is_empty));
        assert!(
            !read.to_string().contains("SAID-unique-2b7c"),
            "reason: words_before_the_end"
        );
    }

    // DSM9 (L1; 做法 r3b) three brands, one not opened: two read, one 沒開; the time's end is
    // 逾時 for the one left, the summary is made of what came, once, with its event
    #[test]
    fn the_time_ends_a_round_with_what_came() {
        let h = here();
        broken(&h, &[("t1", "t2")]);
        let v = ok(h.start(&["claude", "grok", "agy"], "s1"));
        let round = text(&v["round"]["id"]);
        h.opened_seat("seat_c9", "claude", "safe", None);
        h.opened_seat("seat_g9", "grok", "safe", None);
        ok(h.seat(&round, "claude", Some("seat_c9"), "k1"));
        ok(h.seat(&round, "grok", Some("seat_g9"), "k2"));
        ok(h.seat(&round, "agy", None, "k3"));
        assert!(h.replied(&round, "claude", &fixture("claude-shape")));
        let z = h.time_up(&round).expect("reason: no_summary_at_the_end");
        let rows = h.db.summary_findings(&round).expect("rows");
        let end = |b: &str| {
            rows.iter()
                .filter(|f| f.brand == b)
                .map(|f| f.ended.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            end("grok"),
            [ENDED_READING, ENDED_TIMEOUT],
            "reason: not_timed_out"
        );
        assert_eq!(end("agy"), [ENDED_NOT_OPENED]);
        assert_eq!(end("claude"), [ENDED_READING, ENDED_REPLIED]);
        assert_eq!(z.headline, HEADLINE_CHANGE, "reason: aib_row_lost");
        assert!(rows_of(&z).iter().any(|r| r["aib"] == true));
        assert!(h.time_up(&round).is_none(), "reason: two_summaries");
        let agg = crate::dev_flow::aggregate_of(P);
        let events = h.store.events_of(&agg, 0, 50).expect("events");
        assert!(events.iter().any(|e| e.event_type == SUMMARY_MADE));
        assert!(events.iter().any(|e| e.event_type == SUMMARY_HEARD));
        // DSM26 (R18): each row of the round, a seat's and each brand's end, has its own event
        for f in &rows {
            let heard = events
                .iter()
                .any(|e| e.event_type == SUMMARY_HEARD && e.payload["finding_id"] == f.id.as_str());
            assert!(heard, "reason: an_end_unheard");
        }
        let later = ok(h.start(&["claude"], "s2"));
        assert!(
            later["round"]["id"].is_string(),
            "reason: next_round_refused"
        );
    }

    // DSM10 (aeb5c r3b N1; r2 L2) a move while the round runs: its summary is 要重新算 at its
    // end; the next round's summary says the last one's count; a fix moves the tree_rev and
    // marks the newest 要重新算 too
    #[test]
    fn a_move_while_reading_marks_the_summary_to_count_again() {
        let h = here();
        broken(&h, &[("t1", "t2")]);
        let v = ok(h.start(&["claude"], "s1"));
        let round = text(&v["round"]["id"]);
        h.move_to("m2", "o", 1);
        h.opened_seat("seat_c10", "claude", "safe", None);
        ok(h.seat(&round, "claude", Some("seat_c10"), "k1"));
        assert!(h.replied(&round, "claude", &reply(json!([]))));
        let z = h.finish(&round).expect("summary");
        assert!(z.tree_rev_end != z.tree_rev, "reason: end_rev_not_read");
        let read = h.view();
        assert_eq!(
            read["summaries"][0]["stale_at_end"], true,
            "reason: not_marked"
        );
        // 換過來: the fix, then a new round counts again
        h.move_to("t2", "s1", 1);
        let v = ok(h.start(&["claude"], "s2"));
        let round = text(&v["round"]["id"]);
        ok(h.seat(&round, "claude", None, "k2"));
        let z2 = h.finish(&round).expect("summary");
        assert!(rows_of(&z2).is_empty(), "reason: fixed_row_still_there");
        let read = h.view();
        assert_eq!(
            read["summaries"][0]["prev_rows_n"], 1,
            "reason: no_last_count"
        );
        assert_eq!(read["summaries"][0]["rows_n"], 0);
        assert_eq!(read["summaries"][1]["stale"], true);
        assert_eq!(
            read["summaries"].as_array().map(Vec::len),
            Some(2),
            "reason: old_lost"
        );
    }

    // DSM11 (5.2.2, 第 7.1 節) 「還是照這樣開始」 with rows about the order is taken and says
    // how many the person saw
    #[test]
    fn going_on_as_it_is_records_the_rows_seen() {
        let h = here();
        broken(&h, &[("t1", "t2")]);
        let v = ok(h.start(&["claude"], "s1"));
        let round = text(&v["round"]["id"]);
        ok(h.seat(&round, "claude", None, "k1"));
        let z = h.finish(&round).expect("summary");
        let body = json!({ "type": SUMMARY_GO, "summary": z.id, "idem_key": "g1" });
        let g = ok(h.page(&body));
        assert_eq!(g["go"]["seen"], 1, "reason: seen_not_counted");
        assert_eq!(h.view()["summaries"][0]["goes"][0]["seen"], 1);
        let none = json!({ "type": SUMMARY_GO, "summary": "dfz_none", "idem_key": "g2" });
        assert_eq!(
            code(&h.page(&none)),
            (StatusCode::NOT_FOUND, "summary_not_found".to_owned())
        );
    }

    // DSM12 the acts are the page's: on the page's list and the capabilities, a seat's token
    // refused; the route is listed
    #[test]
    fn every_summary_act_is_the_pages() {
        for act in SummaryAct::ALL {
            assert_eq!(SummaryAct::of(&json!({ "type": act.name() })), Some(act));
            assert!(crate::dev_flow_api::ACTS.contains(&act.name()));
            assert!(crate::seat_input::PAGE_ACTS.contains(&act.name()));
        }
        assert!(crate::dev_flow_api::READS.contains(&crate::guard::DEV_FLOW_PROJECT_SUMMARY));
        assert!(crate::guard::ROUTES.contains(&crate::guard::DEV_FLOW_PROJECT_SUMMARY));
        assert_eq!(page_only().status, StatusCode::FORBIDDEN);
    }

    // DSM13 the doc names every act and field of the summary (`summary_field`)
    #[test]
    fn every_summary_act_and_field_in_the_doc_exists() {
        let doc = include_str!("../docs/dev-flow-api.md");
        let takes = [
            (SUMMARY_START, START_TAKES),
            (SUMMARY_SEAT, SEAT_TAKES),
            (SUMMARY_GO, GO_TAKES),
        ];
        let mut fields = 0;
        for span in doc.split('`').skip(1).step_by(2) {
            let Some(f) = span.strip_prefix("summary_field ") else {
                continue;
            };
            let (act, field) = f.split_once('.').expect("reason: field_without_act");
            let t = takes.iter().find(|(a, _)| *a == act);
            let named = t.is_some_and(|(_, w)| w.split(',').any(|x| x.trim() == field));
            assert!(named, "reason: doc_field_missing {act}.{field}");
            fields += 1;
        }
        assert!(fields >= 12, "reason: doc_not_read");
        for (act, _) in takes {
            assert!(
                doc.contains(&format!("`act {act}`")),
                "reason: doc_act_missing {act}"
            );
        }
        assert!(doc.contains("`GET /api/v1/dev-flow/projects/{id}/summary`"));
    }

    // DSM14 (5.2.1, R16, R22) the page: the routes and every act, read again on the events,
    // never on a timer, text only, each word the glossary's in four languages
    #[test]
    fn the_page_shows_the_summary_and_team_from_the_routes_and_events() {
        let js = include_str!("../../../apps/web/dist/dev-flow-summary.js");
        let html = include_str!("../../../apps/web/dist/dev-flow.html");
        assert!(
            html.contains("dev-flow-summary.js"),
            "reason: page_not_loaded"
        );
        assert!(
            js.contains("/summary") && js.contains("/team"),
            "reason: route_not_read"
        );
        for act in SummaryAct::ALL {
            assert!(
                js.contains(&format!("'{}'", act.name())),
                "reason: act {}",
                act.name()
            );
        }
        for act in crate::dev_flow_team::TeamAct::ALL {
            let page = crate::dev_flow_team::who_may(act) == crate::dev_flow_team::TeamWho::Page;
            assert_eq!(
                js.contains(&format!("'{}'", act.name())),
                page,
                "reason: {}",
                act.name()
            );
        }
        let events = [
            "'dev_flow.summary.heard'",
            "'dev_flow.summary.made'",
            "'dev_flow.team.planned'",
        ];
        for ev in events {
            assert!(js.contains(ev), "reason: event_not_read {ev}");
        }
        assert!(!js.contains("setInterval"), "reason: polls");
        assert!(!js.contains("innerHTML"), "reason: html_from_words");
        let glossary = include_str!("../../../docs/i18n/GLOSSARY-aib2.json");
        let g: Value = serde_json::from_str(glossary).expect("json");
        let terms = g["terms"].as_array().expect("terms");
        let mut n = 0;
        let ours =
            |k: &str| k.starts_with("ui.devflow.summary.") || k.starts_with("ui.devflow.team.");
        for t in terms.iter().filter(|t| t["key"].as_str().is_some_and(ours)) {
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
        assert!(n >= 80, "reason: glossary_not_read");
    }
}
