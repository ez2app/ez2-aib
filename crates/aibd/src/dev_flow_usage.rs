//! AI Dev Flow: what each seat took (FLOW 3.3.4, 做法 r1 to r4): tokens and time, by turn.
//!
//! - **Where a number comes from**: the line a Claude seat's own program ends a turn with, which
//!   aibd reads already; never from what the AI says (R33). Its `model_usage_since_last_result`
//!   is what was taken since the line before, the agents the seat started in it too. Without it
//!   (an older Claude), or with one that says less than the line's own `usage` or more than
//!   [`OUTPUT_MAX`]: `usage`, and the card says those agents are not in it. Neither: no number.
//! - **A turn's two times** go with it when its line is read; which items it was for is told
//!   from them when it is written ([`aib_store::flow::rounds`]), never from what is open then.
//! - **The reading thread writes nothing**: one thread of its own does, one turn after another.
//! - A seat with no work of the flow in a turn leaves nothing here: a chat is none of it. A
//!   reviewer called to review is taken to be at it until it files; which letter began a turn is
//!   not known here, so a chat in between counts too (18992 r5 L2, N1).
//! - A program that ends in the middle of a turn ends it too, as `stopped` and with no number:
//!   when its output is read to the end, or [`LEFT`] after it is gone when something it left
//!   holds the output open; whichever is first, once. A turn aibd's own end cuts is not kept.
//! - codex seats: not heard yet; the card says there is no number for them.

use crate::dev_flow::read_failed;
use crate::dev_flow_api::{tell_page, RUN_PREFIX};
use crate::dev_flow_board::ai_json;
use crate::dev_flow_time::{kind_of, parse_utc_ms};
use aib_core::flowrec::event::ROUND_ENDED;
use aib_core::flowrec::SpanKind;
use aib_store::flow::rounds::{RoundOn, RoundRow, Tokens, ROUND_DONE, ROUND_ERROR, ROUND_STOPPED};
use aib_store::flow::{FlowDb, Role, SpanRow};
use aib_store::{NewEvent, Store};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

/// More written than this is no turn of any model: the number is not taken (the most measured
/// in 1,478 turns: 414,139). What was read new, and read again, have a bound each too.
const OUTPUT_MAX: i64 = 10_000_000;
const FRESH_MAX: i64 = 100_000_000;
const REREAD_MAX: i64 = 10_000_000_000;
/// How long after its program is gone a turn still waits for its last line.
pub(crate) const LEFT: Duration = Duration::from_secs(5);
/// How many turns the card lists; what is before them is added up.
const LISTED: usize = 300;
const EVENT_PREFIX: &str = "dev-flow:round-ended:";

/// What the line that ends a turn says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Told {
    why: &'static str,
    tokens: Option<Tokens>,
    helpers: bool,
}

/// The three counts of `m`, its keys as `[written, read, put in the cache, read from it]`. The
/// first two must be there: one that does not say them is not a count of 0.
fn counts(m: &Value, keys: [&str; 4]) -> Option<Tokens> {
    let n = |k: &str| m.get(k).and_then(Value::as_i64).filter(|n| *n >= 0);
    let [output, fresh, cached, reread] = keys;
    Some(Tokens {
        output: n(output)?,
        fresh: n(fresh)?.saturating_add(n(cached).unwrap_or(0)),
        reread: n(reread).unwrap_or(0),
    })
}

/// What the program says the turn took, every model of it; none: it does not say.
fn since_last(v: &Value) -> Option<Tokens> {
    let keys = [
        "outputTokens",
        "inputTokens",
        "cacheCreationInputTokens",
        "cacheReadInputTokens",
    ];
    let models = v.get("model_usage_since_last_result")?.as_object()?;
    if models.is_empty() {
        return None;
    }
    let mut all = Tokens::default();
    for m in models.values() {
        all = all.plus(counts(m, keys)?);
    }
    Some(all)
}

/// Whether a turn can have taken as much (kept for good, one wrong number would flatten the
/// card's curve for ever).
fn believed(seat: &str, t: &Tokens) -> bool {
    let ok = t.output <= OUTPUT_MAX && t.fresh <= FRESH_MAX && t.reread <= REREAD_MAX;
    if !ok {
        let what = format!("{} {} {}", t.output, t.fresh, t.reread);
        tracing::warn!(seat, what, "dev-flow: a turn's count not taken");
    }
    ok
}

pub(crate) fn told(seat: &str, line: &[u8], cut: bool) -> Told {
    let v: Value = if cut {
        Value::Null
    } else {
        serde_json::from_slice(line).unwrap_or_default()
    };
    let failed = v["is_error"] == true;
    let usage = counts(
        &v["usage"],
        [
            "output_tokens",
            "input_tokens",
            "cache_creation_input_tokens",
            "cache_read_input_tokens",
        ],
    );
    let no_less = |t: &Tokens| {
        let own = usage.unwrap_or_default();
        t.output >= own.output && t.fresh >= own.fresh && t.reread >= own.reread
    };
    let since = since_last(&v).filter(no_less);
    let since = since.filter(|t| believed(seat, t));
    Told {
        why: if failed { ROUND_ERROR } else { ROUND_DONE },
        tokens: since.or(usage.filter(|t| believed(seat, t))),
        helpers: since.is_some(),
    }
}

/// Whether the line is the one a Claude seat's program begins a turn with.
fn begins_turn(line: &[u8], cut: bool) -> bool {
    if cut || !line.windows(6).any(|w| w == b"\"init\"") {
        return false;
    }
    let v: Value = serde_json::from_slice(line).unwrap_or_default();
    v["type"] == "system" && v["subtype"] == "init"
}

/// Where a session is: between turns, in one since a time, or gone.
#[derive(Debug, Clone, PartialEq, Eq)]
enum At {
    Between,
    In(String),
    Gone,
}

/// A turn that ended, to be written.
pub(crate) struct Ended {
    pub(crate) store: Arc<Store>,
    pub(crate) session: String,
    pub(crate) seat: String,
    pub(crate) start_at: String,
    pub(crate) end_at: String,
    pub(crate) told: Told,
}

/// One session's turns, as its output tells them.
pub struct Heard {
    store: Arc<Store>,
    session: String,
    seat: String,
    at: Mutex<At>,
    to: mpsc::Sender<Ended>,
}

impl Heard {
    fn at(&self) -> MutexGuard<'_, At> {
        self.at.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One line the seat's program printed. `begun`: when the text of the turn under way was
    /// written to the seat (none: the program began this one itself). Called before the turn is
    /// taken as over. Never blocks.
    pub fn line(&self, line: &[u8], cut: bool, begun: impl Fn() -> Option<String>) {
        let now = crate::sessions::now_rfc3339;
        if begins_turn(line, cut) {
            let mut at = self.at();
            if *at == At::Between {
                *at = At::In(begun().unwrap_or_else(now));
            }
        } else if crate::turns::ends_turn(line, cut) {
            let start_at = {
                let mut at = self.at();
                match std::mem::replace(&mut *at, At::Between) {
                    At::In(start) => Some(start),
                    At::Between => begun(),
                    At::Gone => {
                        *at = At::Gone;
                        None
                    }
                }
            };
            if let Some(start_at) = start_at {
                self.ended(start_at, now(), told(&self.seat, line, cut));
            }
        }
    }

    /// The program is gone: a turn it was in ended with it, at `end_at`. Once.
    fn gone(&self, end_at: String) {
        let was = std::mem::replace(&mut *self.at(), At::Gone);
        if let At::In(start_at) = was {
            let cut_off = Told {
                why: ROUND_STOPPED,
                tokens: None,
                helpers: false,
            };
            self.ended(start_at, end_at, cut_off);
        }
    }

    fn ended(&self, start_at: String, end_at: String, told: Told) {
        let e = Ended {
            store: self.store.clone(),
            session: self.session.clone(),
            seat: self.seat.clone(),
            start_at,
            end_at,
            told,
        };
        if self.to.send(e).is_err() {
            tracing::warn!(seat = %self.seat, "dev-flow: a turn's count not kept");
        }
    }
}

/// Its output was read to the end.
impl Drop for Heard {
    fn drop(&mut self) {
        self.gone(crate::sessions::now_rfc3339());
    }
}

fn sessions() -> &'static Mutex<HashMap<String, Weak<Heard>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Weak<Heard>>>> = OnceLock::new();
    SESSIONS.get_or_init(Mutex::default)
}

/// The one thread that writes what ended, in the order it ended.
fn writer() -> mpsc::Sender<Ended> {
    static WRITER: OnceLock<mpsc::Sender<Ended>> = OnceLock::new();
    let made = WRITER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Ended>();
        let spawned = std::thread::Builder::new()
            .name("dev-flow-usage".into())
            .spawn(move || rx.into_iter().for_each(|e| write(&e)));
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "dev-flow: what seats take is not kept");
        }
        tx
    });
    made.clone()
}

fn write(e: &Ended) {
    if !crate::dev_flow::plugin_on() {
        return;
    }
    let Ok(db) = crate::dev_flow::opened() else {
        return;
    };
    keep(&db, e);
}

/// Keep a turn for the items it was for, and tell each project's page to read again.
pub(crate) fn keep(db: &FlowDb, e: &Ended) {
    let id = format!("{}:{}", e.session, e.start_at);
    let brand = ai_json(&e.store, &e.seat)["brand"].clone();
    let row = RoundRow {
        id: id.clone(),
        seat: e.seat.clone(),
        brand: brand.as_str().unwrap_or_default().to_owned(),
        start_at: e.start_at.clone(),
        end_at: e.end_at.clone(),
        why: e.told.why.to_owned(),
        tokens: e.told.tokens,
        helpers: e.told.helpers,
    };
    let projects = match db.round_ended(row) {
        Ok(p) => p,
        Err(err) => {
            let code = read_failed(err).code;
            tracing::warn!(seat = %e.seat, code, "dev-flow: a turn's count not kept");
            return;
        }
    };
    for project in projects {
        crate::dev_flow_four::remind_80(db, &e.store, &project, &e.end_at);
        let ev = NewEvent {
            event_id: format!("{EVENT_PREFIX}{id}:{project}"),
            aggregate_type: crate::dev_flow::AGGREGATE_PROJECT.into(),
            aggregate_id: crate::dev_flow::aggregate_of(&project),
            sequence: 1,
            event_type: ROUND_ENDED.into(),
            correlation_id: None,
            occurred_at: e.end_at.clone(),
            payload: json!({ "project_id": project }),
        };
        tell_page(&e.store, ev);
    }
}

/// Listen to the turns of `seat`'s new session.
pub fn listen(store: Arc<Store>, session: &str, seat: &str) -> Arc<Heard> {
    let h = Arc::new(Heard {
        store,
        session: session.to_owned(),
        seat: seat.to_owned(),
        at: Mutex::new(At::Between),
        to: writer(),
    });
    let mut all = sessions().lock().unwrap_or_else(PoisonError::into_inner);
    // one whose end was never made sure of is not taken out by `session_gone`
    all.retain(|_, w| w.strong_count() > 0);
    all.insert(session.to_owned(), Arc::downgrade(&h));
    h
}

/// `session`'s program is gone, at `at`. Its last line may still be on the way; something it
/// left may hold its output open for good, so the turn does not wait for the output's end.
pub fn session_gone(session: &str, at: &str) {
    let left = {
        let mut all = sessions().lock().unwrap_or_else(PoisonError::into_inner);
        all.remove(session).and_then(|w| w.upgrade())
    };
    let Some(h) = left.filter(|h| matches!(*h.at(), At::In(_))) else {
        return;
    };
    let at = at.to_owned();
    let spawned = std::thread::Builder::new()
        .name("dev-flow-usage-end".into())
        .spawn(move || {
            let wait = crate::timers::DEV_FLOW_TURN_LEFT.begin(None);
            while wait.tick() {}
            h.gone(at);
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "dev-flow: a turn's end not watched");
    }
}

/// When the turn a seat is in began; none: it is in none.
pub(crate) type TurnOf<'a> = &'a dyn Fn(&str) -> Option<String>;

/// One line of the card: a seat as a writer, or as a reviewer, of the items.
struct Line {
    seat: String,
    role: Role,
    brand: Option<String>,
    start_at: String,
    end_at: String,
    running: bool,
    worked: i64,
    tokens: Tokens,
    rounds: usize,
    unknown: usize,
    no_helpers: usize,
    before: i64,
}

impl Line {
    fn new(store: &Store, (seat, role): (&str, Role), start: &str, end: &str) -> Line {
        Line {
            seat: seat.to_owned(),
            role,
            brand: ai_json(store, seat)["brand"].as_str().map(str::to_owned),
            start_at: start.to_owned(),
            end_at: end.to_owned(),
            running: false,
            worked: 0,
            tokens: Tokens::default(),
            rounds: 0,
            unknown: 0,
            no_helpers: 0,
            before: 0,
        }
    }

    /// It was at it from `start` to `end` too.
    fn reach(&mut self, start: &str, end: &str) {
        if start < self.start_at.as_str() {
            self.start_at = start.to_owned();
        }
        if end > self.end_at.as_str() {
            self.end_at = end.to_owned();
        }
    }

    fn add(&mut self, r: &RoundOn, listed: bool) {
        self.rounds += 1;
        self.reach(&r.round.start_at, &r.round.end_at);
        if self.brand.is_none() && !r.round.brand.is_empty() {
            // a seat taken away since: its brand as kept with the turn
            self.brand = Some(r.round.brand.clone());
        }
        if r.role == Role::Review {
            self.worked += between(&r.round.start_at, &r.round.end_at);
        }
        let Some(t) = r.tokens else {
            self.unknown += 1;
            return;
        };
        self.tokens = self.tokens.plus(t);
        self.no_helpers += usize::from(!r.round.helpers);
        if !listed {
            let both = t.output.saturating_add(t.fresh);
            self.before = self.before.saturating_add(both);
        }
    }

    fn json(&self, n: Option<usize>) -> Value {
        let mut v = Map::new();
        v.insert("seat".to_owned(), json!(self.seat));
        v.insert("brand".to_owned(), json!(self.brand));
        v.insert("role".to_owned(), json!(self.role.as_str()));
        if let Some(n) = n {
            v.insert("n".to_owned(), json!(n));
        }
        if self.rounds > self.unknown {
            put_tokens(&mut v, self.tokens);
        }
        v.insert("start_at".to_owned(), json!(self.start_at));
        if self.running {
            v.insert("running".to_owned(), json!(true));
        } else if self.end_at > self.start_at {
            v.insert("end_at".to_owned(), json!(self.end_at));
        }
        v.insert("rounds".to_owned(), json!(self.rounds));
        for (k, n) in [("unknown", self.unknown), ("no_helpers", self.no_helpers)] {
            if n > 0 {
                v.insert(k.to_owned(), json!(n));
            }
        }
        for (k, n) in [("worked_ms", self.worked), ("before", self.before)] {
            if n > 0 {
                v.insert(k.to_owned(), json!(n));
            }
        }
        Value::Object(v)
    }
}

/// The milliseconds between two written times, never below 0.
fn between(from: &str, to: &str) -> i64 {
    let ends = parse_utc_ms(from).zip(parse_utc_ms(to));
    ends.map_or(0, |(a, b)| b.saturating_sub(a).max(0))
}

fn put_tokens(v: &mut Map<String, Value>, t: Tokens) {
    for (k, n) in [
        ("output", t.output),
        ("fresh", t.fresh),
        ("reread", t.reread),
    ] {
        v.insert(k.to_owned(), json!(n));
    }
}

fn round_json(r: &RoundOn) -> Value {
    let mut v = Map::new();
    v.insert("seat".to_owned(), json!(r.round.seat));
    v.insert("role".to_owned(), json!(r.role.as_str()));
    v.insert("state".to_owned(), json!("ended"));
    v.insert("cells".to_owned(), json!(r.cells));
    v.insert("start_at".to_owned(), json!(r.round.start_at));
    v.insert("end_at".to_owned(), json!(r.round.end_at));
    v.insert("why".to_owned(), json!(r.round.why));
    if let Some(t) = r.tokens {
        put_tokens(&mut v, t);
        v.insert("helpers".to_owned(), json!(r.round.helpers));
    }
    if r.split {
        v.insert("split".to_owned(), json!(true));
    }
    Value::Object(v)
}

/// The card's lines, a seat as a writer and as a reviewer each its own.
#[derive(Default)]
struct Lines(BTreeMap<(String, &'static str), Line>);

impl Lines {
    /// The line of `who`, made if it is not there, reaching from `start` to `end`.
    fn of(&mut self, store: &Store, who: (&str, Role), start: &str, end: &str) -> &mut Line {
        let key = (who.0.to_owned(), who.1.as_str());
        let l = self
            .0
            .entry(key)
            .or_insert_with(|| Line::new(store, who, start, end));
        l.reach(start, end);
        l
    }

    /// Every line, whoever began first before the others; those of one brand and role are told
    /// apart by a number.
    fn json(self) -> Vec<Value> {
        let mut all: Vec<Line> = self.0.into_values().collect();
        all.sort_by(|a, b| (&a.start_at, &a.seat).cmp(&(&b.start_at, &b.seat)));
        let alike = |a: &Line, b: &Line| a.brand == b.brand && a.role == b.role;
        let mut out = Vec::with_capacity(all.len());
        for (i, l) in all.iter().enumerate() {
            let several = all.iter().filter(|o| alike(o, l)).count() > 1;
            let nth = all[..i].iter().filter(|o| alike(o, l)).count() + 1;
            out.push(l.json(several.then_some(nth)));
        }
        out
    }
}

/// What each seat took for `items` (a task; or what is above and every task under it, those put
/// aside too: it is spent). One that worked them with no turn told (a codex seat, or before
/// 3.3.4) is there with no number: left out, it would look as if it never did. None: no seat
/// wrote or reviewed any of them.
pub(crate) fn usage_of(
    db: &FlowDb,
    store: &Store,
    items: &[&str],
    turn_of: TurnOf<'_>,
) -> aib_store::Result<Option<Value>> {
    let rounds = db.rounds_on(items)?;
    let cut = rounds.len().saturating_sub(LISTED);
    let mut lines = Lines::default();
    for (i, r) in rounds.iter().enumerate() {
        let who = (r.round.seat.as_str(), r.role);
        let l = lines.of(store, who, &r.round.start_at, &r.round.end_at);
        l.add(r, i >= cut);
    }
    // who is in a turn of them now: at work on one, or called to review one and writing none
    let mut now: Vec<(String, Role, String)> = Vec::new();
    for item in items {
        for s in db.spans_of(&format!("{RUN_PREFIX}{item}"))? {
            let Some(seat) = s.who.strip_prefix("seat:") else {
                continue;
            };
            if kind_of(&s.kind) != SpanKind::Work {
                continue;
            }
            let end = s.end_at.as_deref().unwrap_or(&s.last_alive);
            let l = lines.of(store, (seat, Role::Write), &s.start_at, end);
            l.worked += s.ms.unwrap_or(0);
            if let Some(at) = turn_of(seat).filter(|_| s.end_at.is_none()) {
                now.push((seat.to_owned(), Role::Write, at));
            }
        }
    }
    for (seat, (first, last)) in db.reviews_by(items)? {
        lines.of(store, (&seat, Role::Review), &first, &last);
    }
    let called = db.called_to_review(items)?;
    if !called.is_empty() {
        let open = db.open_spans()?;
        for (seat, since) in called {
            let who = format!("seat:{seat}");
            let writes = |s: &SpanRow| s.who == who && kind_of(&s.kind) == SpanKind::Work;
            let Some(at) = turn_of(&seat).filter(|at| since <= *at) else {
                continue;
            };
            if !open.iter().any(writes) {
                now.push((seat, Role::Review, at));
            }
        }
    }
    let mut listed: Vec<Value> = rounds.iter().skip(cut).map(round_json).collect();
    for (seat, role, at) in now {
        lines.of(store, (&seat, role), &at, &at).running = true;
        let role = role.as_str();
        listed.push(json!({ "seat": seat, "role": role, "state": "running", "start_at": at }));
    }
    let seats = lines.json();
    if seats.is_empty() {
        return Ok(None);
    }
    let mut v = json!({ "seats": seats });
    if !listed.is_empty() {
        v["rounds"] = json!(listed);
    }
    if cut > 0 {
        v["cut"] = json!(cut);
    }
    Ok(Some(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real turn of Claude 2.1 (`claude -p`), its words taken out.
    const REAL: &str = include_str!("../tests/fixtures/claude-p-haiku-reply-ok.jsonl");
    const INIT: &[u8] = br#"{"type":"system","subtype":"init","session_id":"c1"}"#;
    const DONE: &[u8] = br#"{"type":"result","is_error":false,"session_id":"c1",
        "usage":{"input_tokens":1,"output_tokens":10}}"#;

    /// A result line with these counts: what was taken since the last one by each model, the
    /// whole conversation's, and the line's own.
    fn result(since: Option<Value>, all: i64, own: Option<i64>) -> Vec<u8> {
        let mut v = json!({
            "type": "result",
            "is_error": false,
            "session_id": "c1",
            "modelUsage": { "m": { "outputTokens": all, "inputTokens": 1 } },
        });
        if let Some(s) = since {
            v["model_usage_since_last_result"] = s;
        }
        if let Some(n) = own {
            v["usage"] = json!({ "output_tokens": n, "input_tokens": 1 });
        }
        v.to_string().into_bytes()
    }

    fn model(output: i64) -> Value {
        json!({ "outputTokens": output, "inputTokens": 1 })
    }

    fn output(t: &Told) -> Option<i64> {
        t.tokens.map(|t| t.output)
    }

    // DUS-1 (做法 r4) what the program says the turn took, its agents in it: never the whole
    // conversation's, and every model of it
    #[test]
    fn a_turn_takes_what_was_used_since_the_one_before() {
        let since = json!({ "m": model(60) });
        let t = told("seat_a", &result(Some(since), 160, Some(10)), false);
        assert_eq!(output(&t), Some(60), "reason: not_the_turns_own");
        assert!(t.helpers);
        assert_eq!(t.why, ROUND_DONE);
        let two = json!({ "m": model(60), "n": model(5) });
        let t = told("seat_a", &result(Some(two), 160, Some(10)), false);
        assert_eq!(output(&t), Some(65), "reason: a_model_left_out");
    }

    // DUS-2 one that is not there, says less than the line's own, or is no turn's: the line's
    // own, said to be without the agents
    #[test]
    fn a_count_that_cannot_be_is_not_taken() {
        for since in [
            None,
            Some(json!({ "m": model(9) })),
            Some(json!({ "m": model(OUTPUT_MAX + 1) })),
            Some(json!({ "m": { "costUSD": 1 } })),
        ] {
            let t = told("seat_a", &result(since.clone(), 160, Some(10)), false);
            assert_eq!(output(&t), Some(10), "reason: taken {since:?}");
            assert!(!t.helpers, "reason: helpers_said_to_be_in {since:?}");
        }
    }

    // DUS-2b (afb95 L3) the line's own count is held to the same bounds, each of the three
    #[test]
    fn a_count_over_its_bound_is_no_number() {
        for (output, fresh, reread) in [
            (OUTPUT_MAX + 1, 1, 1),
            (1, FRESH_MAX + 1, 1),
            (1, 1, REREAD_MAX + 1),
        ] {
            let own = json!({ "output_tokens": output, "input_tokens": fresh,
                "cache_read_input_tokens": reread });
            let of = json!({ "outputTokens": output, "inputTokens": fresh,
                "cacheReadInputTokens": reread });
            let mut v = json!({ "type": "result", "is_error": false, "usage": own });
            let t = told("seat_a", v.to_string().as_bytes(), false);
            assert_eq!(t.tokens, None, "reason: own {output} {fresh} {reread}");
            v["model_usage_since_last_result"] = json!({ "m": of });
            let t = told("seat_a", v.to_string().as_bytes(), false);
            assert_eq!(t.tokens, None, "reason: taken {output} {fresh} {reread}");
        }
    }

    // DUS-3 no number is said to be none, never 0: a line with no count, one cut on the way; one
    // that failed says so
    #[test]
    fn a_turn_with_no_count_has_none() {
        let t = told("seat_a", &result(None, 160, None), false);
        assert_eq!(t.tokens, None, "reason: a_zero");
        // it names no model: no count, not one of 0 (aeb5c L2)
        let empty = told("seat_a", &result(Some(json!({})), 160, None), false);
        assert_eq!(empty.tokens, None, "reason: a_zero_of_no_model");
        let cut = told("seat_a", DONE, true);
        assert_eq!(cut.tokens, None, "reason: a_zero_for_a_cut_line");
        let failed = told("seat_a", br#"{"type":"result","is_error":true}"#, false);
        assert_eq!((failed.why, failed.tokens), (ROUND_ERROR, None));
    }

    // DUS-4 (aeb5c r4 L1) a real line, whole: the fields are named and placed as Claude does
    #[test]
    fn a_real_turns_line_is_read() {
        let mut lines = REAL.lines().map(str::as_bytes);
        assert!(
            lines.clone().any(|l| begins_turn(l, false)),
            "reason: no_begin"
        );
        let last = lines.find(|l| crate::turns::ends_turn(l, false));
        // Windows ends a line with \r\n; a \r left on it reads the same
        for end in ["", "\r"] {
            let line = [last.expect("reason: no_result"), end.as_bytes()].concat();
            let t = told("seat_a", &line, false);
            let want = Tokens {
                output: 11,
                fresh: 2 + 6697,
                reread: 11382,
            };
            assert_eq!(t.tokens, Some(want), "reason: not_as_the_line_says");
            assert!(t.helpers);
        }
    }

    fn heard() -> (Heard, mpsc::Receiver<Ended>, tempfile::TempDir) {
        let d = tempfile::tempdir().expect("tempdir");
        let store = Store::open(&d.path().join("db.sqlite")).expect("store");
        let (to, rx) = mpsc::channel();
        let h = Heard {
            store: Arc::new(store),
            session: "s_1".to_owned(),
            seat: "seat_a".to_owned(),
            at: Mutex::new(At::Between),
            to,
        };
        (h, rx, d)
    }

    fn ends(rx: &mpsc::Receiver<Ended>) -> Vec<(String, &'static str)> {
        rx.try_iter().map(|e| (e.start_at, e.told.why)).collect()
    }

    fn one(start: &str, why: &'static str) -> (String, &'static str) {
        (start.to_owned(), why)
    }

    // DUS-5 a turn began when its text was written; one the program began itself, when it said
    // so; the same last line twice is one turn
    #[test]
    fn a_turn_runs_from_its_text_to_its_last_line() {
        let (h, rx, _d) = heard();
        h.line(INIT, false, || Some("T1".to_owned()));
        h.line(br#"{"type":"assistant"}"#, false, || None);
        assert!(ends(&rx).is_empty(), "reason: over_too_soon");
        h.line(DONE, false, || Some("T9".to_owned()));
        h.line(DONE, false, || None);
        assert_eq!(ends(&rx), [one("T1", ROUND_DONE)], "reason: not_one_turn");
        h.line(INIT, false, || None);
        h.line(DONE, false, || None);
        let own = ends(&rx);
        assert_eq!(own.len(), 1, "reason: its_own_turn_lost");
        assert!(parse_utc_ms(&own[0].0).is_some(), "reason: no_time");
    }

    // DUS-6 (18992 r4 L2) the program gone in a turn ends it, once: its output read to the end,
    // or held open by something it left; a last line that comes before that counts, none after
    #[test]
    fn a_program_gone_in_a_turn_ends_it_once() {
        let (h, rx, _d) = heard();
        h.line(INIT, false, || Some("T1".to_owned()));
        h.gone("T5".to_owned());
        h.line(DONE, false, || Some("T6".to_owned()));
        drop(h);
        let all: Vec<Ended> = rx.try_iter().collect();
        assert_eq!(all.len(), 1, "reason: not_once");
        assert_eq!(all[0].told.why, ROUND_STOPPED);
        assert_eq!(all[0].end_at, "T5");
        assert_eq!(all[0].told.tokens, None, "reason: a_zero");
        let (h, rx, _d) = heard();
        h.line(INIT, false, || Some("T1".to_owned()));
        drop(h);
        assert_eq!(ends(&rx), [one("T1", ROUND_STOPPED)], "reason: lost");
        let (h, rx, _d) = heard();
        h.line(INIT, false, || Some("T1".to_owned()));
        h.line(DONE, false, || None);
        drop(h);
        assert_eq!(ends(&rx), [one("T1", ROUND_DONE)], "reason: stopped_too");
    }
}
