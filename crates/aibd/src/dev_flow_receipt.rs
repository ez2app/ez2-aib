//! FLOW 2.4.6 收據 (做法 r9 §2, §3): a cell the tester works may ask for a receipt AIB read itself
//! ([`crate::receipt_run`]) of the very head its done was handed in at. The writer asks for it
//! (the head is its own, the fingerprint the person's as ever); the tester names it in its report.
//!
//! - What became of each run is kept in the flow's file ([`aib_store::flow::receipts`]): told
//!   here by [`seen`] and [`not_taken`] as it happens, and again at a start ([`caught_up`]).
//! - [`of_read`] says what one receipt is worth to a cell, [`stand`] what the cell waits for now:
//!   the writer to ask, the run, the person's finger, the person's word, or nothing any more.
//! - What an AI could do with the list of runs on this account is as before: a green here is what
//!   AIB read, not a proof; review, the person's own try and the merge gate stay.

use crate::receipt_run as rr;
use aib_store::flow::custom::heard_of;
use aib_store::flow::receipts::{ReceiptRow, ReportRun, AGAIN, REFUSED, UNREAD};
use aib_store::flow::testers::{Standing, Works};
use aib_store::flow::{FlowDb, Role};
use aib_store::Store;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A row's id is this and 16 hex digits.
pub(crate) const ROW_PREFIX: &str = "rcr_";

/// What a cell asks for besides the AI's word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proof {
    /// The whole suite, green.
    Suite,
    /// That, and every knife sent was caught, one at least.
    Knives,
}

impl Proof {
    pub fn parse(s: &str) -> Option<Proof> {
        match s {
            "suite" => Some(Proof::Suite),
            "knives" => Some(Proof::Knives),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Proof::Suite => "suite",
            Proof::Knives => "knives",
        }
    }
}

/// What a version of a cell asks for, as its kept words say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    Nothing,
    Proof(Proof),
    /// No receipt: AIB is to hear its tests green, and a knife script too where `knives`
    /// (FLOW 2.1.5 §3, [`crate::dev_flow_steps`]).
    Heard {
        knives: bool,
    },
    /// Its words are of a later AIB, or do not read (R25): nobody is let past it.
    Unread,
}

pub(crate) fn wanted(db: &FlowDb, cell: &str, version: i64) -> aib_store::Result<Wanted> {
    let body = db.custom_version(cell, Some(version))?;
    let body: Option<crate::dev_flow_custom::Body> =
        body.and_then(|v| serde_json::from_str(&v.body_json).ok());
    Ok(match body.map(|b| b.proof) {
        None => Wanted::Unread,
        Some(None) => Wanted::Nothing,
        Some(Some(w)) => match (heard_of(&w), Proof::parse(&w)) {
            (Some(knives), _) => Wanted::Heard { knives },
            (None, Some(p)) => Wanted::Proof(p),
            (None, None) => Wanted::Unread,
        },
    })
}

/// Whether AIB is to hear the tests of a cell a tester works in the rulebook `book`, as its
/// cells are now.
pub(crate) fn any_heard(db: &FlowDb, book: &str) -> aib_store::Result<bool> {
    for key in db.tested_cells(book)? {
        if let Some((cell, version)) = db.testers_cell(book, &key)? {
            if matches!(wanted(db, &cell, version)?, Wanted::Heard { .. }) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// Whether AIB hears what `seat` runs, by its brand; one whose brand is not kept is not said to
/// be unheard (its `ok` is judged by what is heard all the same).
pub(crate) fn is_heard(store: &Store, seat: &str) -> aib_store::Result<bool> {
    let meta = store.seat_meta(seat)?;
    Ok(meta.is_none_or(|m| crate::work_audit::hears(&m.provider)))
}

#[cfg(test)]
thread_local! {
    /// The tests of this thread have a runner whose receipts pass.
    pub(crate) static PASSES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether aibd's runner can give a receipt that passes for `proof`, by its own word.
pub(crate) fn can_be_had(proof: Proof) -> bool {
    #[cfg(test)]
    if PASSES.with(std::cell::Cell::get) {
        return true;
    }
    rr::gives(proof == Proof::Knives)
}

/// How often a receipt that cannot be used, or was lost, is asked for again by itself: once.
const TRIES: usize = 2;

/// What aibd read in a finished receipt, as the flow keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct Read {
    /// It says something of the code: the steps passed, or one failed on it ([`of_the_code`]).
    pub(crate) result: bool,
    pub(crate) green: bool,
    pub(crate) sandbox: bool,
    pub(crate) narrow: bool,
    pub(crate) passed: u64,
    pub(crate) failed: u64,
    pub(crate) skipped: u64,
    pub(crate) knives: u64,
    pub(crate) bit: u64,
    pub(crate) host: String,
    pub(crate) os: String,
    pub(crate) out_sha: String,
}

/// Whether a reason of [`crate::receipt_check`] is the code's: a step or a test red, a knife not
/// caught. All others are the machine's or the receipt's own (18992 on f50593369 L1), and the
/// writer can do nothing about them.
fn of_the_code(why: &str) -> bool {
    match why.strip_prefix("rc_nonzero:") {
        Some(step) => step != "restored",
        None => ["tests_failed", "knives_not_all_bit", "knives_missed"].contains(&why),
    }
}

impl Read {
    /// Of a run that ended with a `.out`; none: there is nothing read.
    pub(crate) fn of(run: &rr::Run) -> Option<Read> {
        let v = run.verdict.as_ref()?;
        let odd = |r: &String| r.starts_with("seal_") || r.starts_with("head_");
        let passed = v.green || v.sandbox || v.narrow;
        let says = passed || v.reasons.iter().any(|r| of_the_code(r));
        let (t, k) = (v.tests, v.knives);
        Some(Read {
            result: says && !v.reasons.iter().any(odd),
            green: v.green,
            sandbox: v.sandbox,
            narrow: v.narrow || run.scope == "narrow",
            passed: t.map_or(0, |t| t.passed),
            failed: t.map_or(0, |t| t.failed),
            skipped: t.map_or(0, |t| t.ignored),
            knives: k.map_or(0, |k| k.expected),
            bit: k.map_or(0, |k| k.bites),
            host: run.host.clone().unwrap_or_default(),
            os: crate::receipt_runner::OS.to_owned(),
            out_sha: run.out_sha.clone().unwrap_or_default(),
        })
    }

    fn of_row(r: &ReceiptRow) -> Option<Read> {
        serde_json::from_str(r.read.as_deref()?).ok()
    }
}

/// What a receipt read is worth to a cell that asks for `proof`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Got {
    Passes,
    /// Tests red, or a knife not caught.
    Fails,
    /// Green as far as it goes, and not enough: the code says of what.
    Short(&'static str),
    /// It says nothing of the work.
    Nothing,
}

pub(crate) fn of_read(r: &Read, proof: Proof) -> Got {
    if !r.result {
        return Got::Nothing;
    }
    if r.failed > 0 {
        return Got::Fails;
    }
    if r.sandbox {
        return Got::Short(SANDBOX);
    }
    if r.narrow {
        return Got::Short("narrow");
    }
    if !r.green {
        return Got::Fails;
    }
    match proof {
        Proof::Knives if r.knives == 0 => Got::Short("no_knives"),
        Proof::Knives if r.bit < r.knives => Got::Fails,
        Proof::Suite | Proof::Knives => Got::Passes,
    }
}

const SANDBOX: &str = "sandbox";

/// What a cell that asks for a receipt waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Stand {
    /// The writer is to ask for one (again).
    Ask,
    /// The writer's seat has as many runs under way as it may have.
    Full,
    /// It waits for the person's fingerprint.
    Owner,
    Running,
    /// There is one the tester can name, or the cell asks for none.
    Ready,
    /// The writer's head is not the done's any more, or another seat writes it now: handed in
    /// again.
    Moved,
    /// The person says whether it is asked for again; the code why.
    Person(String),
    /// What the cell asks for is a later AIB's.
    Later,
}

impl Stand {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Stand::Ask => "ask",
            Stand::Full => "full",
            Stand::Owner => "owner",
            Stand::Running => "running",
            Stand::Ready => "ready",
            Stand::Moved => "moved",
            Stand::Person(_) => "person",
            Stand::Later => "later",
        }
    }

    /// Why the person is asked ([`rr::REFUSALS`], `sandbox`, `narrow`, `no_knives`, ...).
    pub(crate) fn why(&self) -> Option<&str> {
        match self {
            Stand::Person(why) => Some(why),
            _ => None,
        }
    }
}

fn passes(r: &ReceiptRow, proof: Proof) -> bool {
    Read::of_row(r).map(|r| of_read(&r, proof)) == Some(Got::Passes)
}

/// `rows`: every row of the done's head and seat, oldest first; `running`: the seat's runs under
/// way, whatever the head. One whose state is not known is the person's (R25).
pub(crate) fn stand(rows: &[ReceiptRow], proof: Proof, running: usize) -> Stand {
    if rows.iter().any(|r| passes(r, proof)) {
        return Stand::Ready;
    }
    let from = rows.iter().rposition(|r| r.state == AGAIN);
    let since = &rows[from.map_or(0, |i| i + 1)..];
    let ask = if running >= rr::MAX_IN_FLIGHT {
        Stand::Full
    } else {
        Stand::Ask
    };
    let Some(last) = since.last() else {
        return ask;
    };
    let mut ended: BTreeMap<&str, &ReceiptRow> = BTreeMap::new();
    for r in since {
        ended.insert(&r.run, r);
    }
    let tried = |same: &dyn Fn(&ReceiptRow) -> bool| ended.values().filter(|r| same(r)).count();
    let again = |n: usize, why: &str| {
        if n < TRIES {
            ask.clone()
        } else {
            Stand::Person(why.to_owned())
        }
    };
    let lost = |r: &ReceiptRow| r.state == rr::LOST;
    match last.state.as_str() {
        rr::WAITING_OWNER => Stand::Owner,
        rr::ASKING | rr::RUNNING => Stand::Running,
        rr::WITHDRAWN => Stand::Person(rr::WITHDRAWN.to_owned()),
        rr::LOST => again(tried(&lost), rr::LOST),
        REFUSED | rr::DONE | rr::RED | rr::PASSED_IN_SANDBOX => match Read::of_row(last) {
            Some(read) => match of_read(&read, proof) {
                Got::Passes | Got::Fails => Stand::Ready,
                // asked for again it is run in the same sandbox
                Got::Short(SANDBOX) => Stand::Person(SANDBOX.to_owned()),
                Got::Short(why) => {
                    let short = |r: &ReceiptRow| {
                        let got = Read::of_row(r).map(|r| of_read(&r, proof));
                        matches!(got, Some(Got::Short(_)))
                    };
                    again(tried(&short), why)
                }
                Got::Nothing => Stand::Person("unread".to_owned()),
            },
            None => match last.why.as_deref() {
                Some("head_not_seat_head") => Stand::Moved,
                Some(why) => Stand::Person(why.to_owned()),
                None => Stand::Person("unread".to_owned()),
            },
        },
        _ => Stand::Person("unread".to_owned()),
    }
}

/// The head a task's latest done was handed in at, the seat that wrote it, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DoneHead {
    pub(crate) seat: String,
    pub(crate) head: String,
    at: String,
}

pub(crate) fn done_head(db: &FlowDb, item: &str) -> aib_store::Result<Option<DoneHead>> {
    let Some(done) = db.latest_done(item)? else {
        return Ok(None);
    };
    let Some(check) = db.check(&done.id)? else {
        return Ok(None);
    };
    let seat = crate::dev_flow_steps::writer_of_done(&done, Some(&check.checks));
    let at = done.at;
    Ok(check.head.map(|head| DoneHead { seat, head, at }))
}

/// The rows of the done's head that count: one that ended before this done was handed in (the
/// same head handed in again) does only when it passes.
pub(crate) fn rows_for(
    db: &FlowDb,
    of: &DoneHead,
    proof: Proof,
) -> aib_store::Result<Vec<ReceiptRow>> {
    let mut rows = db.receipts_of(&of.seat, &of.head)?;
    let last = rows.iter().map(|r| (r.run.clone(), r.clone()));
    let last: HashMap<String, ReceiptRow> = last.collect();
    let counts = |r: &ReceiptRow| r.under_way() || r.at >= of.at || passes(r, proof);
    rows.retain(|r| last.get(&r.run).is_some_and(counts));
    Ok(rows)
}

/// What `item` waits for in the cell `cell` at `version`, which its tester works, from the file
/// alone. With no head kept of its done, it is handed in again.
pub(crate) fn stand_of(
    db: &FlowDb,
    item: &str,
    cell: &str,
    version: i64,
) -> aib_store::Result<Stand> {
    let proof = match wanted(db, cell, version)? {
        Wanted::Nothing | Wanted::Heard { .. } => return Ok(Stand::Ready),
        Wanted::Unread => return Ok(Stand::Later),
        Wanted::Proof(p) => p,
    };
    let Some(of) = done_head(db, item)? else {
        return Ok(Stand::Moved);
    };
    let rows = rows_for(db, &of, proof)?;
    let last = db.receipts_last(&of.seat)?;
    let running = last.iter().filter(|r| r.under_way()).count();
    let got = stand(&rows, proof, running);
    // only its own seat asks for a receipt of a head, so nobody can ask for this one now
    let another = db.writer(item)?.is_some_and(|w| w != of.seat);
    Ok(match got {
        Stand::Ready => got,
        _ if another => Stand::Moved,
        // chosen while there was a runner for it: nobody is asked for what cannot come
        Stand::Ask | Stand::Full if !can_be_had(proof) => Stand::Person(NOT_HAD.to_owned()),
        got => got,
    })
}

/// Why the person is waited for when the runner there is now gives none that would pass.
pub(crate) const NOT_HAD: &str = "receipt_not_joined";

/// The cell and version `item` stands in with its tester, past any 問你; none: it does not.
fn in_test(db: &FlowDb, item: &str) -> aib_store::Result<Option<(String, i64)>> {
    Ok(match db.standing(item)? {
        Standing::Own(at) if at.works == Works::Tester && !at.asked => Some((at.cell, at.version)),
        Standing::Own(_) | Standing::Elsewhere | Standing::Unread => None,
    })
}

/// Whether `item` is to be handed in again for its receipt ([`Stand::Moved`]).
pub(crate) fn moved(db: &FlowDb, item: &str) -> aib_store::Result<bool> {
    Ok(match in_test(db, item)? {
        Some((cell, version)) => stand_of(db, item, &cell, version)? == Stand::Moved,
        None => false,
    })
}

/// What the writer is told to ask for, in AIB's own words; none: nothing is asked now.
pub(crate) fn ask_words(db: &FlowDb, item: &str) -> aib_store::Result<Option<String>> {
    let Some((cell, version)) = in_test(db, item)? else {
        return Ok(None);
    };
    let Wanted::Proof(_) = wanted(db, &cell, version)? else {
        return Ok(None);
    };
    let of = done_head(db, item)?.filter(|of| crate::send_back::sha_ok(&of.head));
    Ok(of.map(|of| {
        format!(
            "用 seat_receipt 工具要一張收據:do=ask、scope=full、head={};真人會按一次指紋,\
             沒有結果以前不要改碼;回 receipt_cooling 就過五分鐘再要",
            of.head
        )
    }))
}

/// What the page and the tester are told of the receipt a cell asks for; null: it asks for none.
pub(crate) fn view(
    db: &FlowDb,
    item: &str,
    cell: &str,
    version: i64,
) -> aib_store::Result<serde_json::Value> {
    let proof = match wanted(db, cell, version)? {
        Wanted::Nothing | Wanted::Heard { .. } => return Ok(serde_json::Value::Null),
        Wanted::Unread => None,
        Wanted::Proof(p) => Some(p),
    };
    let stand = stand_of(db, item, cell, version)?;
    let runs = match (proof, done_head(db, item)?) {
        (Some(p), Some(of)) => listed(&rows_for(db, &of, p)?, p),
        _ => Vec::new(),
    };
    Ok(serde_json::json!({
        "proof": proof.map(Proof::as_str),
        "stand": stand.as_str(),
        "why": stand.why(),
        "runs": runs,
    }))
}

/// The receipts of the done's head for the tester to choose from: numbers and codes, newest last.
pub(crate) fn listed(rows: &[ReceiptRow], proof: Proof) -> Vec<serde_json::Value> {
    let mut last: Vec<&ReceiptRow> = Vec::new();
    for r in rows.iter().filter(|r| r.state != AGAIN) {
        last.retain(|l| l.run != r.run);
        last.push(r);
    }
    let one = |r: &&ReceiptRow| {
        let read = Read::of_row(r);
        let got = read.as_ref().map(|r| of_read(r, proof));
        serde_json::json!({
            "run": r.run,
            "state": r.state,
            "why": r.why,
            "passes": got == Some(Got::Passes),
            "read": read,
        })
    };
    last.iter().map(one).collect()
}

/// The receipt `run` as a report of `result` (`ok` or not) may name it, or the code why not.
pub(crate) fn named(
    rows: &[ReceiptRow],
    run: &str,
    proof: Proof,
    ok: bool,
) -> Result<ReportRun, &'static str> {
    let last = rows.iter().rev().find(|r| r.run == run && r.state != AGAIN);
    let last = last.ok_or("receipt_not_of_this_work")?;
    let read = Read::of_row(last).filter(|r| r.result);
    let read = read.ok_or("receipt_no_verdict")?;
    match of_read(&read, proof) {
        Got::Passes => {}
        Got::Fails | Got::Short(_) | Got::Nothing if !ok => {}
        Got::Fails => return Err("receipt_red"),
        Got::Short(_) | Got::Nothing => return Err("receipt_not_enough"),
    }
    let n = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
    Ok(ReportRun {
        run: run.to_owned(),
        head: last.head.clone(),
        host: read.host,
        os: read.os,
        passed: n(read.passed),
        failed: n(read.failed),
        skipped: n(read.skipped),
        knives: n(read.knives),
        bit: n(read.bit),
        out_sha: read.out_sha,
    })
}

/// What [`named`] says no with, in words.
pub(crate) fn why_not(code: &str) -> &'static str {
    match code {
        "receipt_red" => "that receipt is red: report not_ok",
        "receipt_not_enough" => "that receipt is green, and not all that the cell asks for",
        "receipt_no_verdict" => "that receipt has no result of the tests; the cell waits for one",
        _ => "no such receipt of the head this done was handed in at",
    }
}

fn row_of(run: &rr::Run) -> ReceiptRow {
    let read = Read::of(run).and_then(|r| serde_json::to_string(&r).ok());
    ReceiptRow {
        id: String::new(),
        seat: run.seat_id.clone(),
        head: run.head.clone(),
        run: run.run_id.clone(),
        state: run.state.clone(),
        why: run.why.clone(),
        read,
        at: run.ended_at.clone().unwrap_or_else(|| run.asked_at.clone()),
    }
}

/// Keeps `r` when its seat writes a task of the flow; whether it was new.
pub(crate) fn keep(db: &FlowDb, mut r: ReceiptRow) -> aib_store::Result<bool> {
    if db.items_of_seat(&r.seat, Role::Write)?.is_empty() {
        return Ok(false);
    }
    r.id = crate::dev_flow_custom::new_id(ROW_PREFIX);
    db.receipt_put(r)
}

/// aibd's file, while the plugin is on: off, a start or its switch catches up.
fn file() -> Option<std::sync::Arc<FlowDb>> {
    if !crate::dev_flow::plugin_on() {
        return None;
    }
    crate::dev_flow::opened().ok()
}

/// [`keep`] in aibd's file, and who it concerns told ([`crate::dev_flow_steps::Steps::receipt`]).
fn kept(r: ReceiptRow) {
    let Some(db) = file() else {
        return;
    };
    let new = match crate::dev_flow_steps::steps() {
        Some(s) => s.receipt(r),
        None => keep(&db, r),
    };
    if let Err(e) = new {
        tracing::warn!(error = %e, "dev-flow: what became of a receipt not kept");
    }
}

/// The tasks `seat` writes that stand with their tester, and their projects: what a receipt of
/// it may be waited for by.
pub(crate) fn waited_by(db: &FlowDb, seat: &str) -> aib_store::Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for item in db.items_of_seat(seat, Role::Write)? {
        if in_test(db, &item)?.is_some() {
            let row = db.item(&item)?;
            out.extend(row.map(|i| (i.id, i.project)));
        }
    }
    Ok(out)
}

/// A run changed ([`crate::receipt_run`]).
pub(crate) fn seen(run: &rr::Run) {
    kept(row_of(run));
}

/// The runner did not take what a seat asked for, and why (one of [`rr::REFUSALS`]).
pub(crate) fn not_taken(ask: &rr::Ask, why: &str) {
    let mut r = row_of(&rr::reserved(ask, &crate::sessions::now_rfc3339()));
    r.state = REFUSED.to_owned();
    r.why = Some(why.to_owned());
    kept(r);
}

/// At a start, before the calls are looked at: what became of the runs while the flow did not
/// hear it.
pub(crate) fn caught_up() {
    let Some(db) = file() else {
        return;
    };
    // these before the list: a run is in the list before the flow is told of it
    let on = db.receipts_under_way().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "dev-flow: the receipts under way not read");
        Vec::new()
    });
    let list = rr::kept();
    for run in list.iter().flatten() {
        seen(run);
    }
    for r in gone(on, list.as_deref()) {
        kept(r);
    }
}

/// What is said of the runs `on`, under way as far as the flow knows, that aibd's list has no
/// more: lost; of all of them when it does not read (none): nothing is known, the person's (R25).
fn gone(on: Vec<ReceiptRow>, list: Option<&[rr::Run]>) -> Vec<ReceiptRow> {
    let there = |r: &ReceiptRow| list.is_some_and(|l| l.iter().any(|o| o.run_id == r.run));
    let state = list.map_or(UNREAD, |_| rr::LOST);
    let on = on.into_iter().filter(|r| !there(r));
    on.map(|r| ReceiptRow {
        state: state.to_owned(),
        ..r
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "h1";

    fn read() -> Read {
        Read {
            result: true,
            green: true,
            passed: 9,
            ..Read::default()
        }
    }

    fn row(run: &str, state: &str, why: Option<&str>, read: Option<&Read>) -> ReceiptRow {
        ReceiptRow {
            id: format!("rcr_{run}_{state}"),
            seat: "seat_a".to_owned(),
            head: H.to_owned(),
            run: run.to_owned(),
            state: state.to_owned(),
            why: why.map(str::to_owned),
            read: read.map(|r| serde_json::to_string(r).expect("json")),
            at: "t".to_owned(),
        }
    }

    fn person(why: &str) -> Stand {
        Stand::Person(why.to_owned())
    }

    // DRC1 (做法 r9 §2) what one receipt is worth: only a full, green one outside the sandbox
    // passes; with knives asked for, one at least and each caught
    #[test]
    fn what_a_receipt_is_worth() {
        let suite = |r: Read| of_read(&r, Proof::Suite);
        assert_eq!(suite(read()), Got::Passes);
        let sandbox = Read {
            sandbox: true,
            green: false,
            ..read()
        };
        assert_eq!(suite(sandbox), Got::Short("sandbox"), "reason: sandbox");
        let narrow = Read {
            narrow: true,
            green: false,
            ..read()
        };
        assert_eq!(suite(narrow.clone()), Got::Short("narrow"));
        // red beside it, it is red
        let red = Read {
            failed: 1,
            ..narrow
        };
        assert_eq!(suite(red), Got::Fails);
        let fmt = Read {
            green: false,
            ..read()
        };
        assert_eq!(suite(fmt), Got::Fails, "reason: red_before_the_tests");
        let sealed = Read {
            result: false,
            ..read()
        };
        assert_eq!(suite(sealed), Got::Nothing);
        let knives = |knives, bit| {
            let r = Read {
                knives,
                bit,
                ..read()
            };
            of_read(&r, Proof::Knives)
        };
        assert_eq!(knives(0, 0), Got::Short("no_knives"));
        assert_eq!(knives(3, 2), Got::Fails);
        assert_eq!(knives(3, 3), Got::Passes);
    }

    // DRC2 (§3) every reason a runner gives has its answer: the person's, but for a head that
    // moved; a state this build does not know is the person's too, never a pass or a fail (R25)
    #[test]
    fn every_reason_of_the_runner_has_its_answer() {
        for why in rr::REFUSALS.into_iter().chain(["refused"]) {
            let got = stand(&[row("a", REFUSED, Some(why), None)], Proof::Suite, 0);
            let want = match why {
                "head_not_seat_head" => Stand::Moved,
                w => person(w),
            };
            assert_eq!(got, want, "reason: {why}");
        }
        // a no at the fingerprint ends the run itself
        let no = [row("a", rr::RED, Some("owner_refused"), None)];
        assert_eq!(stand(&no, Proof::Suite, 0), person("owner_refused"));
        let odd = [row("a", "of_a_later_aib", None, None)];
        assert_eq!(stand(&odd, Proof::Suite, 0), person("unread"));
        let bare = [row("a", rr::DONE, None, None)];
        assert_eq!(stand(&bare, Proof::Suite, 0), person("unread"));
    }

    // DRC6 (18992 on f50593369 L1) what is red and says nothing of the code is no fail of it: a
    // reason a row
    #[test]
    fn only_what_is_red_of_the_code_is_its_fail() {
        let ask = rr::Ask {
            run_id: "r".to_owned(),
            seat_id: "seat_a".to_owned(),
            head: H.to_owned(),
            narrow: false,
            tests: Vec::new(),
            by_seat: true,
        };
        let says = |why: &str| {
            let mut run = rr::reserved(&ask, "t");
            run.verdict = Some(crate::receipt_check::Verdict {
                green: false,
                reasons: vec![why.to_owned()],
                narrow: false,
                tests: Some(crate::receipt_check::Tests {
                    suites: 3,
                    passed: 9,
                    failed: 0,
                    ignored: 0,
                }),
                knives: None,
                sandbox: false,
            });
            Read::of(&run).map(|r| of_read(&r, Proof::Suite))
        };
        for why in ["rc_nonzero:fmt", "rc_nonzero:test", "tests_failed"] {
            assert_eq!(says(why), Some(Got::Fails), "reason: {why}");
        }
        for why in ["knives_missed", "knives_not_all_bit"] {
            assert_eq!(says(why), Some(Got::Fails), "reason: {why}");
        }
        for why in [
            "rc_nonzero:restored",
            "rc_missing:test",
            "sandbox_count_differs",
            "sandbox_names_differ",
            "tests_total_twice",
            "red_line:RECEIPT-INVALID",
            "seal_mismatch",
            "head_moved",
            "of_a_later_aib",
        ] {
            assert_eq!(says(why), Some(Got::Nothing), "reason: {why}");
        }
    }

    // DRC7 (18992 on f50593369 L3) a run under way that the list has no more is lost; when the
    // list does not read, nothing is known of any. The states under way are the runner's
    #[test]
    fn a_run_the_list_has_no_more_is_not_under_way() {
        let on = || {
            vec![
                row("a", rr::RUNNING, None, None),
                row("b", rr::ASKING, None, None),
            ]
        };
        let ask = rr::Ask {
            run_id: "a".to_owned(),
            seat_id: "seat_a".to_owned(),
            head: H.to_owned(),
            narrow: false,
            tests: Vec::new(),
            by_seat: true,
        };
        let list = [rr::reserved(&ask, "t")];
        let said = |list: Option<&[rr::Run]>| -> Vec<(String, String)> {
            let rows = gone(on(), list);
            rows.into_iter().map(|r| (r.run, r.state)).collect()
        };
        let of = |run: &str, state: &str| (run.to_owned(), state.to_owned());
        assert_eq!(said(Some(&list)), [of("b", rr::LOST)]);
        assert_eq!(said(None), [of("a", UNREAD), of("b", UNREAD)]);
        let unread = [row("a", UNREAD, None, None)];
        assert_eq!(stand(&unread, Proof::Suite, 0), person("unread"));
        for state in [rr::ASKING, rr::WAITING_OWNER, rr::RUNNING] {
            assert!(row("a", state, None, None).under_way(), "reason: {state}");
        }
        let ended = [
            rr::LOST,
            rr::DONE,
            rr::RED,
            rr::PASSED_IN_SANDBOX,
            rr::WITHDRAWN,
        ];
        for state in ended.into_iter().chain([REFUSED, UNREAD]) {
            assert!(!row("a", state, None, None).under_way(), "reason: {state}");
        }
    }

    // DRC3 (§3) asked for once more by itself after one lost; withdrawn, never; after the person's
    // word all over again; with as many under way as may be, when one ended
    #[test]
    fn it_is_asked_for_again_once() {
        let lost = |run: &str| row(run, rr::LOST, Some("lost"), None);
        let suite = |rows: &[ReceiptRow], running| stand(rows, Proof::Suite, running);
        assert_eq!(suite(&[], 0), Stand::Ask);
        assert_eq!(suite(&[], rr::MAX_IN_FLIGHT), Stand::Full);
        assert_eq!(suite(&[lost("a")], 0), Stand::Ask);
        assert_eq!(suite(&[lost("a"), lost("b")], 0), person("lost"));
        let told = [lost("a"), lost("b"), row("x", AGAIN, None, None)];
        assert_eq!(suite(&told, 0), Stand::Ask, "reason: not_heard");
        let off = [row("a", rr::WITHDRAWN, None, None)];
        assert_eq!(suite(&off, 0), person("withdrawn"));
        let box_ = Read {
            sandbox: true,
            green: false,
            ..read()
        };
        let box_ = [row("a", rr::PASSED_IN_SANDBOX, None, Some(&box_))];
        assert_eq!(suite(&box_, 0), person("sandbox"), "reason: run_again");
        let on = [row("a", rr::WAITING_OWNER, None, None)];
        assert_eq!(suite(&on, 1), Stand::Owner);
        let some = Read {
            narrow: true,
            green: false,
            ..read()
        };
        let some = |run: &str| row(run, rr::RED, None, Some(&some));
        assert_eq!(suite(&[some("a")], 0), Stand::Ask);
        assert_eq!(suite(&[some("a"), some("b")], 0), person("narrow"));
        // one that passed is there whatever came after it
        let passed = [row("a", rr::DONE, None, Some(&read())), lost("b")];
        assert_eq!(suite(&passed, 0), Stand::Ready);
    }

    // DRC4 (§3) a not ok names a receipt that has a result, a green one too; an ok one that passes
    #[test]
    fn a_report_names_a_receipt_that_shows_it() {
        let red = Read {
            failed: 1,
            green: false,
            ..read()
        };
        let rows = [
            row("g", rr::DONE, None, Some(&read())),
            row("r", rr::RED, None, Some(&red)),
            row("n", rr::RUNNING, None, None),
        ];
        let say = |run: &str, ok| named(&rows, run, Proof::Suite, ok).map(|r| r.run);
        assert_eq!(say("g", true), Ok("g".to_owned()));
        assert_eq!(say("g", false), Ok("g".to_owned()));
        assert_eq!(say("r", true), Err("receipt_red"));
        assert_eq!(say("r", false), Ok("r".to_owned()));
        assert_eq!(say("n", false), Err("receipt_no_verdict"));
        assert_eq!(say("z", true), Err("receipt_not_of_this_work"));
        assert_eq!(listed(&rows, Proof::Suite).len(), 3);
    }
}
