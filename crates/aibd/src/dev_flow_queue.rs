//! AI Dev Flow's 3.4.1-3.4.3, stuck on a resource: the heat of this machine, a build queue a
//! machine and a merge queue a project, and overheating stops new turns (FLOW 乙段 3.4 其餘 做法
//! r3 §1-§3; 18992 r1 0M3L2N, aeb5c r3 通過, afb95 r2 通過).
//!
//! - **Heat** (§1): the thermal guard's own last round ([`crate::thermal::Guard::heat_now`]):
//!   the line it says stop on (its `nogo`, never a line of our own) and T2's pressure 0-4 as a
//!   word ([`heat_word`]); never a temperature. No guard running is 沒辦法核, Windows and Linux
//!   too, and never 過熱. Only this machine is read: another machine is 沒辦法核 in this version
//!   (5b560 12-11); what an AI says of one (`said` of a join) is kept, shown as `ai_said` and
//!   never judged on (R33).
//! - **Queues** (§2): `dev_flow_queue_join` / `dev_flow_queue_leave` are a seat's own (its token
//!   names it, never the body); a seat stands in one place at a time (409 `already_queued` with
//!   where it stands). A queue is worked out again from its events each time ([`Queues::of`],
//!   18992 L2), so a restart reads the same queue and gives no turn twice. A turn is the event
//!   `dev_flow.queue.turn` and one note to the seat (lane, machine, task id). A merge's turn holds
//!   its machine's build queue too.
//! - **Order** (15A): overheated, nobody gets a turn, an urgent task neither (aeb5c L2); then
//!   urgent; then first come. Urgent is marked by the page or a seat on the person's coordinator
//!   list ([`FlowDb::coordinators`], set by the page only: afb95 L1); it only asks the seat
//!   holding the place to stop at its next stopping point (a note, never a kill) and that seat,
//!   once it leaves, stands first again. It deletes nothing and grants nothing: no guard.
//! - **A stopped seat** (aeb5c L1): a seat that stopped (its session ended and it has no token
//!   again) or is archived loses its place; aibd writes the release and the next one gets the
//!   turn. Back, it joins again.
//! - **Bypass** (§2): `work_audit` hears a seat of the flow run a build command
//!   ([`class_of`]) with no build place: one `queue_bypass` row and `dev_flow.queue.bypass`, the
//!   class id only, never a word of the command (aeb5c M1; commands may carry tokens). Never
//!   refused: it only records what it heard, and it hears Claude seats only (18992 L1).
//! - **Overheat and cooling** (§3): a queue waits while the guard says stop; it gives turns
//!   again once two reads of the 3.4.0 timer five minutes apart say it need not ([`COOL_READS`],
//!   at most about 10 minutes after it cooled); a join reads the guard at once (18992 N1). No
//!   timer of its own: it watches through `dev_flow.resource_wait` ([`Watcher`]).
//! - **30 minutes** (§4): a seat waiting 30 minutes in a queue (heat or turn) is asked once:
//!   `dev_flow.ask` with three answers, 繼續等 / 換機器 (kept, 第二版) / 清哪些; an answer starts
//!   another 30 minutes.
//! - **Held long** (3.4.5 做法 r2; 5b560 D1-A): a turn held [`held_after`] its queue's median
//!   (30 minutes at least) while someone waits on it is a `held_long` row, its id the turn's own
//!   ([`held_id`]), and one note to each seat on the coordinator list but the holder and those
//!   stopped; nobody on it, only the page marks it, and the person is never asked. The page or
//!   a coordinator seat may let it go (`dev_flow_queue_let_go`): its place goes, the next one
//!   gets the turn, the seat is told; its AI is not stopped and its folder not touched. The
//!   check and the write are one transaction of the file ([`FlowDb::let_go_in_one`]).
//!
//! Counted only what passes through AIB: another program on the machine, CI, or the person's own
//! use is not seen (the page says so). Ids and numbers only in events and notes (R32); the page
//! has the words (R22).

use crate::api::AppState;
use crate::dev_flow::{
    body_sha, gate, not_finished, opened, plugin_on, read_failed, Opened, Refused,
};
use crate::dev_flow_api::{
    bad, check_idem, id_ok, idem_conflict, kept_text, key_of, parse, replayed, said, seat_ok, Said,
    RUN_PREFIX,
};
use crate::dev_flow_clean::{
    folder_ok, root_id, Found, NotClean, Tally, BUSY, CLEANED, CLEANUP_ID_PREFIX, LIST_ID_PREFIX,
    LIST_TTL_MS, MISSING, NAMES, NOT_YET_WINDOWS, PARTLY,
};
use crate::dev_flow_resource::{IsOn, Watcher};
use crate::dev_flow_steps::Call;
use crate::dev_flow_time::{kind_of, Keeper, SpanAt, Wall};
use crate::guard::Caller;
use aib_core::flowrec::event::{ASK, QUEUE_LET_GO};
use aib_core::flowrec::{utc_ms, SpanKind};
use aib_store::flow::{
    BypassRow, CleanListRow, CleanupRow, FlowDb, LetGoSeen, QueueRow, ReqKey, Role, Wrote,
    Q_ANSWERED, Q_ASKED, Q_HELD_LONG, Q_JOIN, Q_LEAVE, Q_LET_GO, Q_RELEASE, Q_STOP_ASKED, Q_TURN,
    Q_URGENT,
};
use aib_store::{NewEvent, Store};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Extension;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

/// A seat takes a place in a queue (a seat's token only).
pub const QUEUE_JOIN: &str = "dev_flow_queue_join";
/// A seat leaves its place (a seat's token only).
pub const QUEUE_LEAVE: &str = "dev_flow_queue_leave";
/// A task is marked urgent (the page, or a seat on the coordinator list).
pub const QUEUE_URGENT: &str = "dev_flow_queue_urgent";
/// The person sets the coordinator list (page only).
pub const COORDINATORS_SET: &str = "dev_flow_coordinators_set";
/// The person answers a 30-minute wait (page only).
pub const WAIT_ANSWER: &str = "dev_flow_wait_answer";
/// The person asks what a seat's folder can clean (page only, 3.4.4).
pub const CLEAN_LIST: &str = "dev_flow_cleanup_list";
/// The person confirms a list: cleaned now (page only, 3.4.4).
pub const CLEAN_CONFIRM: &str = "dev_flow_cleanup_confirm";
/// A turn held long is let go (the page, or a seat on the coordinator list; 3.4.5).
pub const LET_GO: &str = "dev_flow_queue_let_go";
/// The person has an item's after-merge lists made again (page only, FLOW 6.3).
pub const AFTERCLEAN_LIST: &str = "dev_flow_afterclean_list";
/// The person puts a file or a branch of the after-merge trash back (page only, FLOW 6.3).
pub const AFTERCLEAN_RESTORE: &str = "dev_flow_afterclean_restore";
/// The acts of this module the built-in page sends (for `seat_input::PAGE_ACTS`).
pub const PAGE_ACTS: [&str; 6] = [
    QUEUE_URGENT,
    COORDINATORS_SET,
    WAIT_ANSWER,
    CLEAN_LIST,
    CLEAN_CONFIRM,
    LET_GO,
];

/// A machine's build queue.
pub const BUILD: &str = "build";
/// A project's merge queue (its turn holds its machine's build queue too).
pub const MERGE: &str = "merge";
/// The machine aibd runs on: the only one whose heat it reads.
pub const LOCAL_HOST: &str = "local";
/// The longest machine name a join takes.
pub const HOST_MAX: usize = 64;
/// The longest `said` (what the AI says of the machine), in characters.
pub const SAID_MAX: usize = 200;
/// The most seats on the coordinator list.
pub const COORDINATORS_MAX: usize = 20;
/// A seat waiting this long in a queue is asked about (wall clock).
pub const WAIT_ASK_MS: i64 = 30 * 60 * 1000;
/// Reads that must say the guard need not stop before the queues give turns again.
pub const COOL_READS: u32 = 2;
/// Two reads closer than this count as one (the timer's tick is 5 minutes; a task coming or
/// going wakes it in between).
pub const COOL_GAP_MS: i64 = 270_000;
/// Fewer finished turns than this on a queue: no 「大約多久」.
pub const MEDIAN_LEAST: usize = 3;
/// 「大約多久」 reads only each queue's last this many finished turns (18992 r1 ③).
pub const MEDIAN_LAST: usize = 50;
/// How many bypasses the read shows.
pub const BYPASS_SHOWN: u32 = 20;
/// 3.4.5: a turn is held long after this many minutes at least (with no median yet, this)…
pub const HELD_LEAST_MIN: i64 = 30;
/// …or this many times its queue's median, when that is longer.
pub const HELD_MEDIANS: i64 = 2;
/// The send keys: a held turn's note to a coordinator (`<held id>:<seat>`, 18992 r1 L1: one a
/// seat) and a let_go's to the seat let go (`<let_go id>`).
pub const HELD_KEY_PREFIX: &str = "flow-heldlong:";
pub const LETGO_KEY_PREFIX: &str = "flow-letgo:";
/// How many turns let go the read shows.
pub const LET_GO_SHOWN: usize = 20;
/// The let_go's refusals: not on the coordinator list (403), `held` names no held_long aibd
/// wrote (409), that turn is not held now (409).
pub const NOT_COORDINATOR: &str = "not_coordinator";
pub const NOT_HELD_LONG: &str = "not_held_long";
pub const NOT_HOLDING_NOW: &str = "not_holding_now";
/// The answers to a 30-minute wait.
pub const WAIT_MORE: &str = "wait_more";
pub const OTHER_HOST: &str = "other_host";
pub const CLEAN: &str = "clean";
pub const ANSWERS: [&str; 3] = [WAIT_MORE, OTHER_HOST, CLEAN];
/// The reasons `dev_flow.ask` gives for a 30-minute wait in a queue, and in a queue held by heat.
pub const ASK_QUEUE: &str = "queue_30m";
pub const ASK_HEAT: &str = "heat_30m";
/// Ids: a queue event, a bypass, a coordinator list.
pub const QUEUE_ID_PREFIX: &str = "dfq_";
pub const BYPASS_ID_PREFIX: &str = "dfb_";
pub const COORD_ID_PREFIX: &str = "dfc_";
/// The events: `dev_flow.queue.<kind>` a queue event, and the bypass.
pub const EVENT_PREFIX: &str = "dev_flow.queue.";
pub const BYPASS_EVENT: &str = "dev_flow.queue.bypass";
/// The aggregate the queue events are on (one for the machine: a build queue is a machine's).
pub const AGGREGATE: &str = "dev_flow_queue";
/// Who writes the rows aibd decides itself.
pub const AIBD: &str = "aibd";

/// The build commands a seat runs with a build place, by class: `cargo <sub>`.
pub const CARGO_CLASSES: [(&str, &str); 4] = [
    ("build", "cargo_build"),
    ("test", "cargo_test"),
    ("clippy", "cargo_clippy"),
    ("check", "cargo_check"),
];
/// `npm run build`.
pub const NPM_BUILD: &str = "npm_build";
/// `ssh … cargo …`: a build on another machine through this one.
pub const SSH_CARGO: &str = "ssh_cargo";

/// Why a queue was not worked out or written.
#[derive(Debug, thiserror::Error)]
pub enum QueueError {
    #[error("dev-flow queue: {0}")]
    Store(#[from] aib_store::StoreError),
    #[error("the wall clock is outside 1970-9999")]
    Clock,
    #[error("no random id")]
    Id,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The word of a command, its folder taken off (`/usr/bin/cargo` is `cargo`).
fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// The class of a build command (`cargo build|test|clippy|check`, `npm run build`, `ssh … cargo
/// …`), or none. Only the class leaves this function, never a word of the command.
pub fn class_of(command: &str) -> Option<&'static str> {
    let cut = |c: char| c.is_whitespace() || ";&|()'\"`".contains(c);
    let words = command.split(cut).filter(|w| !w.is_empty());
    let words: Vec<&str> = words.map(base).collect();
    let ssh = words.iter().position(|w| *w == "ssh");
    if ssh.is_some_and(|i| words[i..].contains(&"cargo")) {
        return Some(SSH_CARGO);
    }
    for (i, w) in words.iter().enumerate() {
        if *w == "cargo" {
            let rest = words[i + 1..].iter();
            let flag = |x: &&str| x.starts_with('+') || x.starts_with('-');
            let sub = rest.copied().find(|x| !flag(x));
            let class = CARGO_CLASSES.iter().find(|(s, _)| Some(*s) == sub);
            if let Some((_, c)) = class {
                return Some(*c);
            }
        }
        if *w == "npm" && words.get(i + 1..i + 3) == Some(&["run", "build"][..]) {
            return Some(NPM_BUILD);
        }
    }
    None
}

/// T2's pressure as the page's word: 正常 / 偏熱 / 過熱 / 很熱 / 危險 (codes; the page has the
/// four languages). Never a temperature.
pub fn heat_word(pressure: Option<i64>) -> Option<&'static str> {
    match pressure? {
        0 => Some("normal"),
        1 => Some("warm"),
        2 => Some("hot"),
        3 => Some("very_hot"),
        4 => Some("danger"),
        _ => None,
    }
}

/// What the thermal guard says now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeatRead {
    /// No sensors aibd reads on this system (Windows, Linux): 沒辦法核.
    Unsupported,
    /// macOS, but no guard runs or it has no round yet: 沒辦法核.
    NotRunning,
    /// The guard's last round: whether it says stop (its own line), and T2's pressure.
    Read { stop: bool, pressure: Option<i64> },
}

impl HeatRead {
    /// The heat as `GET /api/v1/dev-flow/resources` carries it: no temperature, ever.
    pub fn json(&self, hot: bool) -> Value {
        match self {
            HeatRead::Unsupported => json!({ "state": "unsupported", "checked": "cannot_check" }),
            HeatRead::NotRunning => json!({ "state": "not_running", "checked": "cannot_check" }),
            HeatRead::Read { stop, pressure } => json!({
                "state": "read",
                "checked": "aib_checked",
                "level": heat_word(*pressure),
                "stop": stop,
                "hot": hot,
            }),
        }
    }
}

/// One place in a queue, as its events leave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub seat: String,
    pub task: String,
    pub project: String,
    pub lane: String,
    pub host: String,
    pub urgent: bool,
    /// It gave its turn up when asked to stop: it stands first again.
    pub front: bool,
    pub turn: bool,
    pub stop_asked: bool,
    /// Asked about its 30-minute wait, not answered yet.
    pub asked: bool,
    /// The wall clock its wait (or its turn) began, or the last answer.
    pub since_ms: i64,
    /// The wall clock its turn began (the turn row's; 3.4.5 counts from it, never `since_ms`).
    pub turn_ms: i64,
    /// The id of the turn row it holds, read back from the file (none while it waits).
    pub turn_id: Option<String>,
    /// The held_long row of the turn it holds, once written (3.4.5).
    pub held: Option<String>,
    /// What the AI said of the machine when it joined (AI 說的).
    pub said: Option<String>,
    seq: usize,
}

/// A queue: a machine's build queue (`build`, the machine) or a project's merge queue (`merge`,
/// the project).
pub type QueueKey = (String, String);

impl Place {
    pub fn queue(&self) -> QueueKey {
        if self.lane == MERGE {
            (MERGE.to_owned(), self.project.clone())
        } else {
            (BUILD.to_owned(), self.host.clone())
        }
    }

    /// Urgent first, then the one that gave its turn up, then first come.
    fn order(&self) -> (bool, bool, usize) {
        (!self.urgent, !self.front, self.seq)
    }
}

fn queue_of_row(r: &QueueRow) -> QueueKey {
    if r.lane == MERGE {
        (MERGE.to_owned(), r.project.clone())
    } else {
        (BUILD.to_owned(), r.host.clone())
    }
}

/// The queues as their events leave them (18992 L2: worked out, never kept).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queues {
    pub places: Vec<Place>,
    /// The last event read: a write after it names it ([`FlowDb::add_queue_events`]).
    pub last: Option<String>,
}

impl Queues {
    /// The queues after `rows`, in the order written.
    pub fn of(rows: &[QueueRow]) -> Queues {
        let mut q = Queues::default();
        for (seq, r) in rows.iter().enumerate() {
            q.apply(r, seq);
        }
        q
    }

    fn apply(&mut self, r: &QueueRow, seq: usize) {
        self.last = Some(r.id.clone());
        let at = self.places.iter().position(|p| p.seat == r.seat);
        match (r.kind.as_str(), at) {
            (Q_JOIN, None) => self.places.push(Place {
                seat: r.seat.clone(),
                task: r.task.clone(),
                project: r.project.clone(),
                lane: r.lane.clone(),
                host: r.host.clone(),
                urgent: r.urgent,
                front: false,
                turn: false,
                stop_asked: false,
                asked: false,
                since_ms: r.at_ms,
                turn_ms: 0,
                turn_id: None,
                held: None,
                said: r.said.clone(),
                seq,
            }),
            (Q_LEAVE, Some(i)) if self.places[i].turn && self.places[i].stop_asked => {
                // asked to stop for an urgent task: it stands first again
                let p = &mut self.places[i];
                (p.turn, p.stop_asked, p.front, p.since_ms) = (false, false, true, r.at_ms);
                (p.turn_id, p.held) = (None, None);
            }
            (Q_LEAVE | Q_RELEASE, Some(i)) => {
                self.places.remove(i);
            }
            (Q_STOP_ASKED, Some(i)) => self.places[i].stop_asked = true,
            (Q_TURN, Some(i)) => {
                let p = &mut self.places[i];
                (p.turn_ms, p.turn_id, p.held) = (r.at_ms, Some(r.id.clone()), None);
                (p.turn, p.asked, p.since_ms) = (true, false, r.at_ms);
            }
            (Q_ASKED, Some(i)) => self.places[i].asked = true,
            (Q_ANSWERED, Some(i)) => {
                let p = &mut self.places[i];
                (p.asked, p.since_ms) = (false, r.at_ms);
            }
            // 3.4.5: the held_long of the turn it holds now (its id is that turn's)
            (Q_HELD_LONG, Some(i)) => {
                let p = &mut self.places[i];
                if p.turn_id.as_deref().is_some_and(|t| held_id(t) == r.id) {
                    p.held = Some(r.id.clone());
                }
            }
            // 3.4.5 (18992 r1 N3a): let go, its place goes as a release's does, asked to stop or
            // not (it does not stand first again)
            (Q_LET_GO, Some(i)) => {
                self.places.remove(i);
            }
            (Q_URGENT, _) => {
                let waiting = self.places.iter_mut().filter(|p| !p.turn);
                for p in waiting.filter(|p| p.task == r.task) {
                    p.urgent = true;
                }
            }
            // a row of a seat with no place, or a second join: nothing (never written so)
            _ => {}
        }
    }

    /// The place of `seat`.
    pub fn place(&self, seat: &str) -> Option<&Place> {
        self.places.iter().find(|p| p.seat == seat)
    }

    /// The place holding queue `q`: its turn, or for a machine's build queue a merge's turn on
    /// that machine.
    pub fn holder(&self, q: &QueueKey) -> Option<&Place> {
        let holds = |p: &&Place| {
            let merge_here = q.0 == BUILD && p.lane == MERGE && p.host == q.1;
            p.turn && (p.queue() == *q || merge_here)
        };
        self.places.iter().find(holds)
    }

    /// The places waiting in `q`, the next first.
    pub fn waiting(&self, q: &QueueKey) -> Vec<&Place> {
        let here = |p: &&Place| !p.turn && p.queue() == *q;
        let mut w: Vec<&Place> = self.places.iter().filter(here).collect();
        w.sort_by_key(|p| p.order());
        w
    }

    /// How many are before `seat`: the one holding its queue and those waiting before it (0:
    /// it holds the turn).
    pub fn ahead(&self, seat: &str) -> Option<usize> {
        let p = self.place(seat)?;
        if p.turn {
            return Some(0);
        }
        let q = p.queue();
        let waiting = self.waiting(&q);
        let before = waiting.iter().take_while(|w| w.seat != seat).count();
        Some(before + usize::from(self.holder(&q).is_some()))
    }

    /// Every queue someone stands in.
    pub fn queues(&self) -> Vec<QueueKey> {
        let keys: BTreeSet<QueueKey> = self.places.iter().map(Place::queue).collect();
        keys.into_iter().collect()
    }

    /// Whether `seat` holds a build place (a build turn, or a merge turn on its machine).
    pub fn builds(&self, seat: &str) -> bool {
        self.place(seat).is_some_and(|p| p.turn)
    }

    fn set(&mut self, seat: &str, f: impl FnOnce(&mut Place)) {
        if let Some(p) = self.places.iter_mut().find(|p| p.seat == seat) {
            f(p);
        }
    }
}

/// What the queues need now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Move {
    /// The seat stopped: its place goes (席停了，放掉位置).
    Release(String),
    /// The seat holding the place is asked to stop for an urgent task.
    StopAsk(String),
    /// The seat gets its turn.
    Turn(String),
    /// The seat waited 30 minutes: the person is asked.
    Ask(String),
    /// The seat's turn is held long with someone waiting: the coordinators are told (3.4.5).
    HeldLong(String),
}

/// A held_long row's id: its turn's id with `held_` after the prefix (`dfq_held_<hex>`, 25
/// characters), so a turn has one at most (the file's key); an id [`id_ok`] takes (18992 r2
/// N1: no `:`).
pub fn held_id(turn: &str) -> String {
    let rest = turn.strip_prefix(QUEUE_ID_PREFIX).unwrap_or(turn);
    format!("{QUEUE_ID_PREFIX}held_{rest}")
}

/// 3.4.5 §1: how long a turn is held before it is held long, in milliseconds: [`HELD_MEDIANS`]
/// times its queue's median (whole minutes, [`medians`]), [`HELD_LEAST_MIN`] at least, and that
/// alone with no median yet (18992 r1 N4).
pub fn held_after(median: Option<i64>) -> i64 {
    let mins = median.map_or(HELD_LEAST_MIN, |m| m.saturating_mul(HELD_MEDIANS));
    mins.max(HELD_LEAST_MIN).saturating_mul(60_000)
}

/// The places waiting on `p`'s turn: its queue's, and for a merge its machine's build queue's
/// too (18992 r1 N2: a merge's turn holds both).
fn waiting_on(q: &Queues, p: &Place) -> usize {
    let also = (p.lane == MERGE).then(|| (BUILD.to_owned(), p.host.clone()));
    q.waiting(&p.queue()).len() + also.map_or(0, |b| q.waiting(&b).len())
}

/// 3.4.5 §1 (18992 r1 L3): the turns to tell the coordinators of, each `(seat, when)`: a turn
/// read back from the file (not one this plan gives) and not told of yet, its machine not
/// overheated, someone waiting on it ([`waiting_on`]), due [`held_after`] its own queue's median
/// after the turn began (`turn_ms`). [`plan`] tells those due now and [`Watcher::due`] wakes at
/// the first: one function, so the two never differ.
pub fn held_due(
    q: &Queues,
    mins: &BTreeMap<QueueKey, i64>,
    hot: &dyn Fn(&str) -> bool,
) -> Vec<(String, i64)> {
    let mut due = Vec::new();
    for p in q.places.iter().filter(|p| p.turn && p.turn_id.is_some()) {
        if p.held.is_some() {
            continue;
        }
        if hot(&p.host) {
            continue;
        }
        if waiting_on(q, p) == 0 {
            continue;
        }
        let after = held_after(mins.get(&p.queue()).copied());
        due.push((p.seat.clone(), p.turn_ms.saturating_add(after)));
    }
    due
}

/// The moves the queues need now (pure, 15A's order): the places of stopped seats go; then each
/// queue whose machine is not overheated gives its next one the turn when nobody holds it (a
/// merge only when its machine's build queue is free too; a build not while a merge waits on
/// its machine, 18992 M1), or asks the holder to stop once when
/// the next one is urgent and the holder is not; overheated, neither (aeb5c L2). Then each seat
/// waiting 30 minutes and not asked yet is asked, and each turn [`held_due`] now is told of
/// (3.4.5; `mins` the queues' [`medians`]).
pub fn plan(
    q: &Queues,
    mins: &BTreeMap<QueueKey, i64>,
    hot: &dyn Fn(&str) -> bool,
    gone: &dyn Fn(&str, &str) -> bool,
    now: i64,
) -> Vec<Move> {
    let mut q = q.clone();
    let mut moves = Vec::new();
    let ended = |p: &&Place| gone(p.seat.as_str(), p.task.as_str());
    let left = q.places.iter().filter(ended);
    let left: Vec<String> = left.map(|p| p.seat.clone()).collect();
    for s in left {
        q.places.retain(|p| p.seat != s);
        moves.push(Move::Release(s));
    }
    // 18992 r1 M1: a machine with a merge waiting (its merge queue free) gives no new build
    // turn, so a build queue never empty does not starve the merge.
    let merge_first: BTreeSet<String> = q
        .queues()
        .into_iter()
        .filter(|k| k.0 == MERGE && q.holder(k).is_none())
        .filter_map(|k| q.waiting(&k).first().map(|p| p.host.clone()))
        .collect();
    for key in q.queues() {
        let Some(next) = q.waiting(&key).first().copied().cloned() else {
            continue;
        };
        if hot(&next.host) {
            continue;
        }
        match q.holder(&key).cloned() {
            Some(h) if next.urgent && !h.urgent && !h.stop_asked => {
                q.set(&h.seat, |p| p.stop_asked = true);
                moves.push(Move::StopAsk(h.seat));
            }
            Some(_) => {}
            None => {
                let build = (BUILD.to_owned(), next.host.clone());
                if next.lane == MERGE && q.holder(&build).is_some() {
                    continue;
                }
                if next.lane == BUILD && merge_first.contains(&next.host) {
                    continue;
                }
                q.set(&next.seat, |p| p.turn = true);
                moves.push(Move::Turn(next.seat));
            }
        }
    }
    for p in q.places.iter().filter(|p| !p.turn && !p.asked) {
        if now >= p.since_ms.saturating_add(WAIT_ASK_MS) {
            moves.push(Move::Ask(p.seat.clone()));
        }
    }
    for (seat, at) in held_due(&q, mins, hot) {
        if now >= at {
            moves.push(Move::HeldLong(seat));
        }
    }
    moves
}

/// The minutes the finished turns of each queue took, middle value of its last [`MEDIAN_LAST`];
/// none under [`MEDIAN_LEAST`]. A turn let go is not counted (3.4.5).
pub fn medians(rows: &[QueueRow]) -> BTreeMap<QueueKey, i64> {
    let mut held: BTreeMap<String, (QueueKey, i64)> = BTreeMap::new();
    let mut took: BTreeMap<QueueKey, Vec<i64>> = BTreeMap::new();
    for r in rows {
        match r.kind.as_str() {
            Q_TURN => {
                held.insert(r.seat.clone(), (queue_of_row(r), r.at_ms));
            }
            // 3.4.5 (18992 r1 N3b): a turn let go ends too, but its length is not counted (long
            // turns let go would raise the line the next ones are held long at)
            Q_LEAVE | Q_RELEASE | Q_LET_GO => {
                let counted = r.kind != Q_LET_GO;
                if let Some((key, from)) = held.remove(&r.seat).filter(|_| counted) {
                    let mins = r.at_ms.saturating_sub(from) / 60_000;
                    let last = took.entry(key).or_default();
                    last.push(mins);
                    if last.len() > MEDIAN_LAST {
                        last.remove(0);
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    for (key, mut mins) in took {
        if mins.len() >= MEDIAN_LEAST {
            mins.sort_unstable();
            out.insert(key, mins[mins.len() / 2]);
        }
    }
    out
}

/// The heat of this machine, read now (aibd: the thermal guard; tests: a stand-in).
pub type Heat = Arc<dyn Fn() -> HeatRead + Send + Sync>;
/// Has this seat stopped (its place for this task goes)? `(seat, task)`.
pub type Gone = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;
/// The 3.4.0 space wait looks again ([`crate::dev_flow_resource::Resource::poke`]).
pub type LookAgain = Arc<dyn Fn() + Send + Sync>;

/// A seat's folder as the main database keeps it (`Ok(None)`: it has none).
pub type FolderOf = Arc<dyn Fn(&str) -> Result<Option<String>, String> + Send + Sync>;
/// The paths the running programs show; `None` when they could not be read.
pub type Procs = Arc<dyn Fn() -> Option<Vec<PathBuf>> + Send + Sync>;
/// Clean one name of a listed folder ([`crate::dev_flow_clean::clean`]; tests: a stand-in).
pub type Cleaner =
    Arc<dyn Fn(&Path, &(String, String), &str) -> Result<Tally, NotClean> + Send + Sync>;

/// What cleaning a seat's folder reads (3.4.4): its folder, `<data>/seat-work`, the home
/// folder, the running programs.
pub struct CleanHands {
    pub folder: FolderOf,
    pub work_root: PathBuf,
    pub home: Option<PathBuf>,
    pub procs: Procs,
    pub clean: Cleaner,
}

/// What a [`Queue`] is made of.
pub struct Parts {
    pub db: Arc<FlowDb>,
    pub store: Arc<Store>,
    pub keeper: Option<Arc<Keeper>>,
    pub heat: Heat,
    pub wall: Wall,
    pub on: IsOn,
    pub gone: Gone,
    pub look_again: LookAgain,
    pub call: Arc<dyn Call>,
    pub clean: CleanHands,
}

/// Overheated, and the reads since that said it need not stop.
#[derive(Debug, Default)]
struct Cooling {
    hot: bool,
    cool: u32,
    last_ms: i64,
}

/// The queues of this aibd.
pub struct Queue {
    db: Arc<FlowDb>,
    store: Arc<Store>,
    keeper: Option<Arc<Keeper>>,
    heat: Heat,
    wall: Wall,
    on: IsOn,
    gone: Gone,
    look_again: LookAgain,
    call: Arc<dyn Call>,
    clean: CleanHands,
    cooling: Mutex<Cooling>,
    /// One decision at a time in this aibd (the file's own check is the other half).
    one: Mutex<()>,
    /// One cleaning at a time (a list is confirmed once).
    cleaning: Mutex<()>,
    /// Tests only (afb95 r2 N1, aeb5c r2 N1): run inside a let_go's transaction, after its check
    /// and before its write.
    #[cfg(test)]
    between: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

static QUEUE: OnceLock<Arc<Queue>> = OnceLock::new();

/// aibd's, once the file is open.
pub fn queue() -> Option<Arc<Queue>> {
    QUEUE.get().cloned()
}

/// The seats whose session ended in this aibd run (a seat with a token again is back).
fn stopped() -> MutexGuard<'static, HashSet<String>> {
    static S: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    lock(S.get_or_init(|| Mutex::new(HashSet::new())))
}

/// aibd's [`Gone`]: [`gone_by`] with this aibd's tokens and the sessions that ended in this run.
fn seat_gone(store: &Store, db: &FlowDb, seat: &str, task: &str) -> bool {
    let live = |s: &str| crate::seat_token::tokens().live(s);
    gone_by(store, db, &live, stopped().contains(seat), seat, task)
}

/// Has `seat` stopped, so its place for `task` goes? It is archived or not there; or, with no
/// live token, its session ended in this run (`ended`) or its work on `task` ended interrupted
/// (aibd stopped meanwhile and it has not worked since: 做法 r3 L1, aeb5c r1 L2; read from the
/// file, so the same after a restart). A seat or a span not read is not gone (nothing is let
/// go on a read that failed).
pub fn gone_by(
    store: &Store,
    db: &FlowDb,
    live: &dyn Fn(&str) -> bool,
    ended: bool,
    seat: &str,
    task: &str,
) -> bool {
    if (ended || work_interrupted(db, seat, task)) && !live(seat) {
        return true;
    }
    match store.seat(seat) {
        Ok(Some(s)) => s.state == aib_store::ARCHIVED,
        Ok(None) => true,
        Err(_) => false,
    }
}

/// `seat`'s last span on `task` that is not a wait is an interruption: its work ended
/// interrupted (aibd stopped, the plugin off) and no work span has begun since.
pub fn work_interrupted(db: &FlowDb, seat: &str, task: &str) -> bool {
    let (run, who) = (format!("{RUN_PREFIX}{task}"), format!("seat:{seat}"));
    let Ok(spans) = db.spans_of(&run) else {
        return false;
    };
    let waits = |k: SpanKind| matches!(k, SpanKind::Wait | SpanKind::WaitResource);
    let mine = spans.iter().rev().filter(|r| r.who == who);
    let last = mine.map(|r| kind_of(&r.kind)).find(|k| !waits(*k));
    last == Some(SpanKind::Interrupted)
}

/// aibd's [`Heat`] from its thermal guard (none on this system or not started).
fn heat_of(guard: Option<Arc<crate::thermal::Guard>>) -> Heat {
    let os = std::env::consts::OS;
    Arc::new(move || match &guard {
        Some(g) => match g.heat_now() {
            Some((stop, pressure)) => HeatRead::Read { stop, pressure },
            None => HeatRead::NotRunning,
        },
        None if os != "macos" => HeatRead::Unsupported,
        None => HeatRead::NotRunning,
    })
}

/// At start, once the state is built (server, beside the step machine): the queues, watched
/// through `dev_flow.resource_wait`.
pub fn start(st: &AppState) {
    let Ok(db) = opened() else {
        return;
    };
    let store = st.store.clone();
    let (gone_store, gone_db) = (st.store.clone(), Arc::clone(&db));
    let call = crate::dev_flow_steps::AibdCall {
        st: st.clone(),
        rt: tokio::runtime::Handle::current(),
    };
    let wall: Wall = Arc::new(crate::dev_flow_resource::wall_now);
    let meta_store = st.store.clone();
    let clean = CleanHands {
        folder: Arc::new(move |s: &str| folder_of(&meta_store, s)),
        work_root: crate::seats::seat_work_root(st.sessions.private_dir()),
        home: std::env::home_dir(),
        procs: Arc::new(crate::dev_flow_clean::procs_now),
        clean: Arc::new(crate::dev_flow_clean::clean),
    };
    let parts = Parts {
        db,
        store,
        keeper: crate::dev_flow_time::keeper(),
        heat: heat_of(st.thermal.clone()),
        wall,
        on: Arc::new(plugin_on),
        gone: Arc::new(move |s: &str, t: &str| seat_gone(&gone_store, &gone_db, s, t)),
        look_again: Arc::new(|| {
            if let Some(r) = crate::dev_flow_resource::resource() {
                r.poke();
            }
        }),
        call: Arc::new(call),
        clean,
    };
    let q = Queue::new(parts);
    if let Some(r) = crate::dev_flow_resource::resource() {
        r.set_watcher(Arc::clone(&q) as Arc<dyn Watcher>);
    }
    let _ = QUEUE.set(q);
}

/// The seat's folder as the main database keeps it (its `cwd`).
fn folder_of(store: &Store, seat: &str) -> Result<Option<String>, String> {
    let meta = store.seat_meta(seat).map_err(|e| e.to_string())?;
    Ok(meta.map(|m| m.cwd))
}

/// A seat's session ended (sessions, with its token): its place goes, off the caller's lock.
pub fn seat_stopped(seat: &str) {
    stopped().insert(seat.to_owned());
    let Some(q) = queue() else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("aibd-dev-flow-queue".into())
        .spawn(move || {
            if let Err(e) = q.settle(false) {
                tracing::warn!(error = %e, "dev-flow: the queues not looked at");
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "dev-flow: the queues not looked at");
    }
}

/// 5.1.3 先不做 (18992 r1 L3): the places held for `tasks` (waiting, or with the turn) go as a
/// stopped seat's does: a release row each, written by aibd at `at_ms`. Worked out from `rows`,
/// the queue as the 先不做's own transaction reads it ([`FlowDb::defer_item`]). A row whose id
/// could not be made is not written: its place stays until it leaves.
pub fn released_for(rows: &[QueueRow], tasks: &BTreeSet<String>, at_ms: i64) -> Vec<QueueRow> {
    let Some(at) = utc_ms(at_ms) else {
        return Vec::new();
    };
    let q = Queues::of(rows);
    let mut out = Vec::new();
    for p in q.places.iter().filter(|p| tasks.contains(&p.task)) {
        let Ok(id) = crate::sessions::new_id(QUEUE_ID_PREFIX) else {
            continue;
        };
        out.push(QueueRow {
            id,
            kind: Q_RELEASE.to_owned(),
            lane: p.lane.clone(),
            host: p.host.clone(),
            project: p.project.clone(),
            task: p.task.clone(),
            seat: p.seat.clone(),
            urgent: p.urgent,
            said: None,
            word: None,
            wrote_by: AIBD.to_owned(),
            at_ms,
            at: at.clone(),
        });
    }
    out
}

/// The release rows a 先不做 wrote ([`released_for`]): their events, then the queues settle so
/// the next one gets the turn by [`plan`], off the caller's lock as [`seat_stopped`] does.
pub fn deferred_released(rows: Vec<QueueRow>) {
    if rows.is_empty() {
        return;
    }
    let Some(q) = queue() else {
        return;
    };
    let spawned = std::thread::Builder::new()
        .name("aibd-dev-flow-queue".into())
        .spawn(move || {
            for r in &rows {
                q.event(r);
            }
            if let Err(e) = q.settle(false) {
                tracing::warn!(error = %e, "dev-flow: the queues not looked at");
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "dev-flow: the queues not looked at");
    }
}

/// work_audit heard `kind` with `payload` (after its record is made, off its locks: 18992 L1): a
/// build command with no build place is a bypass. Blocking work on the blocking pool.
pub async fn heard(kind: &str, payload: &Value) {
    if kind != "seat.command_ran" {
        return;
    }
    let seat = payload["seat_id"].as_str();
    let command = payload["command"].as_str();
    let (Some(seat), Some(command)) = (seat, command) else {
        return;
    };
    let Some(class) = class_of(command) else {
        return;
    };
    let Some(q) = queue() else {
        return;
    };
    let seat = seat.to_owned();
    let _ = tokio::task::spawn_blocking(move || {
        if let Err(e) = q.bypass(&seat, class) {
            tracing::warn!(error = %e, "dev-flow: a bypass not kept");
        }
    })
    .await;
}

impl Queue {
    pub fn new(p: Parts) -> Arc<Queue> {
        Arc::new(Queue {
            db: p.db,
            store: p.store,
            keeper: p.keeper,
            heat: p.heat,
            wall: p.wall,
            on: p.on,
            gone: p.gone,
            look_again: p.look_again,
            call: p.call,
            clean: p.clean,
            cooling: Mutex::new(Cooling::default()),
            one: Mutex::new(()),
            cleaning: Mutex::new(()),
            #[cfg(test)]
            between: Mutex::new(None),
        })
    }

    /// Overheated now (this machine only): the guard says stop, or said so and has not yet
    /// said otherwise in [`COOL_READS`] reads of the timer ([`COOL_GAP_MS`] apart). A guard
    /// not running is never 過熱 (沒辦法核).
    fn hot(&self, timer: bool) -> bool {
        let read = (self.heat)();
        let now = (self.wall)();
        let mut c = lock(&self.cooling);
        match read {
            HeatRead::Read { stop: true, .. } => {
                c.hot = true;
                c.cool = 0;
                c.last_ms = now;
            }
            HeatRead::Read { stop: false, .. } => {
                if c.hot && timer && now.saturating_sub(c.last_ms) >= COOL_GAP_MS {
                    c.cool += 1;
                    c.last_ms = now;
                    if c.cool >= COOL_READS {
                        c.hot = false;
                        c.cool = 0;
                    }
                }
            }
            HeatRead::Unsupported | HeatRead::NotRunning => {
                c.hot = false;
                c.cool = 0;
            }
        }
        c.hot
    }

    fn now(&self) -> Result<(i64, String), QueueError> {
        let ms = (self.wall)();
        Ok((ms, utc_ms(ms).ok_or(QueueError::Clock)?))
    }

    fn row(&self, p: &Place, kind: &str, by: &str) -> Result<QueueRow, QueueError> {
        let (at_ms, at) = self.now()?;
        Ok(QueueRow {
            id: crate::sessions::new_id(QUEUE_ID_PREFIX).map_err(|_| QueueError::Id)?,
            kind: kind.to_owned(),
            lane: p.lane.clone(),
            host: p.host.clone(),
            project: p.project.clone(),
            task: p.task.clone(),
            seat: p.seat.clone(),
            urgent: p.urgent,
            said: None,
            word: None,
            wrote_by: by.to_owned(),
            at_ms,
            at,
        })
    }

    /// Work the queues out from the file and write the moves they need now ([`plan`]), then
    /// their events, notes and spans. `timer`: a wake of `dev_flow.resource_wait` (its read of
    /// the heat counts toward cooling). How many rows were written.
    pub fn settle(&self, timer: bool) -> Result<usize, QueueError> {
        if !(self.on)() {
            return Ok(0);
        }
        let _one = lock(&self.one);
        let hot = self.hot(timer);
        // another write between the read and this one: worked out again (three times at most)
        for _ in 0..3 {
            let read = self.db.queue_events()?;
            let q = Queues::of(&read);
            let mins = medians(&read);
            let now = (self.wall)();
            let is_hot = |h: &str| hot && h == LOCAL_HOST;
            let moves = plan(&q, &mins, &is_hot, &*self.gone, now);
            if moves.is_empty() {
                return Ok(0);
            }
            let mut rows = Vec::new();
            for m in &moves {
                let (seat, kind) = match m {
                    Move::Release(s) => (s, Q_RELEASE),
                    Move::StopAsk(s) => (s, Q_STOP_ASKED),
                    Move::Turn(s) => (s, Q_TURN),
                    Move::Ask(s) => (s, Q_ASKED),
                    Move::HeldLong(s) => (s, Q_HELD_LONG),
                };
                if let Some(p) = q.place(seat) {
                    let mut row = self.row(p, kind, AIBD)?;
                    // 3.4.5 (18992 r1 N1, r2 N1): the turn's own id, so one a turn
                    if let (Move::HeldLong(_), Some(turn)) = (m, &p.turn_id) {
                        row.id = held_id(turn);
                    }
                    rows.push(row);
                }
            }
            if self.db.add_queue_events(rows.clone(), q.last.clone())? {
                for r in &rows {
                    self.after(r, hot);
                    if r.kind == Q_HELD_LONG {
                        self.tell_held(r, &q);
                    }
                }
                self.poke();
                return Ok(rows.len());
            }
        }
        Ok(0)
    }

    /// What a row written means outside the file: its event; a turn's note and its seat's wait
    /// turned to work; a stop's note; a 30-minute ask and the wait turned to 等你.
    fn after(&self, r: &QueueRow, hot: bool) {
        self.event(r);
        let ids = seat_ok(&r.seat) && id_ok(&r.task) && host_ok(&r.host);
        match r.kind.as_str() {
            Q_TURN if ids => {
                let text = format!(
                    "輪到你了:{} 隊,機器 {},任務 {}。用完請送 dev_flow_queue_leave。",
                    r.lane, r.host, r.task
                );
                self.call
                    .note(&r.seat, &text, &format!("dev-flow:queue-turn:{}", r.id));
                let waits = [SpanKind::WaitResource, SpanKind::Wait];
                self.span_to(&r.seat, &r.task, &waits, SpanKind::Work);
            }
            Q_STOP_ASKED if ids => {
                let text = format!(
                    "有急件要用 {} 隊(機器 {}):請在下一個能停的地方送 dev_flow_queue_leave,\
                     放掉後你排回最前面。",
                    r.lane, r.host
                );
                self.call
                    .note(&r.seat, &text, &format!("dev-flow:queue-stop:{}", r.id));
            }
            Q_ASKED => {
                self.ask(r, hot);
                self.span_to(&r.seat, &r.task, &[SpanKind::WaitResource], SpanKind::Wait);
            }
            _ => {}
        }
    }

    /// 3.4.5 §2: a turn held long (`r`, its held_long row; `q` the queues it was decided on),
    /// told to each seat on the coordinator list in force (the page's) but the holder, each under
    /// its own key (18992 r1 L1). A seat on it that stopped or is archived is skipped, not
    /// retried, and nobody else told in its place (aeb5c r2 N2). Nobody left: nobody is told and
    /// the person is not asked (5b560 D1-A); the page marks the turn. Ids and numbers only (R32),
    /// and words that leave the choice to the coordinator (afb95 r1 N3).
    fn tell_held(&self, r: &QueueRow, q: &Queues) {
        let Some(p) = q.place(&r.seat).filter(|p| p.turn) else {
            return;
        };
        let list = match self.db.coordinators() {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: a held turn not told");
                return;
            }
        };
        let others = list.into_iter().filter(|s| *s != r.seat);
        let to: Vec<String> = others.filter(|s| !(self.gone)(s.as_str(), "")).collect();
        if to.is_empty() {
            return;
        }
        let ids = seat_ok(&r.seat) && id_ok(&r.task) && host_ok(&r.host) && id_ok(&r.id);
        if !ids {
            return;
        }
        let min = r.at_ms.saturating_sub(p.turn_ms).max(0) / 60_000;
        let task = &r.task;
        let text = format!(
            "{} 隊(機器 {})的輪由 {} 持了 {min} 分(任務 {task}),有 {} 席在等。\
             可以放掉(dev_flow_queue_let_go,held={}),或繼續等。",
            r.lane,
            r.host,
            r.seat,
            waiting_on(q, p),
            r.id
        );
        for s in to {
            let key = format!("{HELD_KEY_PREFIX}{}:{s}", r.id);
            self.call.note(&s, &text, &key);
        }
    }

    /// 3.4.5 (18992 r1 L2): at aibd's start and when the plugin is switched on (where 31t's
    /// made_again is), each held_long aibd wrote of a turn still held is told again: each key
    /// is sent once (`flow_send`), so a seat told before is not told twice and one whose note a
    /// stop lost (written, not sent) gets it now. How many turns were told of.
    pub fn held_again(&self) -> usize {
        if !(self.on)() {
            return 0;
        }
        let read = match self.db.queue_events() {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the held turns not told again");
                return 0;
            }
        };
        let q = Queues::of(&read);
        let mut n = 0;
        let aibd_held = |r: &&QueueRow| r.kind == Q_HELD_LONG && r.wrote_by == AIBD;
        for r in read.iter().filter(aibd_held) {
            let this_turn = |p: &Place| p.held.as_deref() == Some(r.id.as_str());
            if q.place(&r.seat).is_some_and(this_turn) {
                self.tell_held(r, &q);
                n += 1;
            }
        }
        n
    }

    /// A let_go written (`r`, held `held_min` minutes): `dev_flow.queue.let_go` with the queue,
    /// the seat let go, who (`page` or the seat), the task and the minutes, nothing else (afb95
    /// r1 L1); and one note to the seat let go. Its AI is not stopped, its folder not touched.
    fn let_go_said(&self, r: &QueueRow, held_min: i64) {
        let payload = json!({
            "lane": r.lane,
            "host": r.host,
            "held_seat": r.seat,
            "by": r.wrote_by,
            "task": r.task,
            "held_min": held_min,
        });
        let id = format!("dev-flow:queue:{}", r.id);
        self.append(id, QUEUE_LET_GO, &r.at, payload);
        let ids = seat_ok(&r.seat) && id_ok(&r.task) && host_ok(&r.host);
        if !ids {
            return;
        }
        let by = if r.wrote_by == "page" {
            "本人(頁面)"
        } else {
            r.wrote_by.as_str()
        };
        let text = format!(
            "你在 {} 隊(機器 {})的輪被 {by} 放掉了,要再用請重新排隊(dev_flow_queue_join)。",
            r.lane, r.host
        );
        let key = format!("{LETGO_KEY_PREFIX}{}", r.id);
        self.call.note(&r.seat, &text, &key);
    }

    /// The 3.4.0 timer looks again (a seat came or went, a wait was answered).
    fn poke(&self) {
        (self.look_again)();
    }

    /// `dev_flow.queue.<kind>`: ids and codes only (R32).
    fn event(&self, r: &QueueRow) {
        let payload = json!({
            "row_id": r.id,
            "kind": r.kind,
            "lane": r.lane,
            "host": r.host,
            "project_id": r.project,
            "item_id": r.task,
            "seat_id": r.seat,
            "urgent": r.urgent,
            "word": r.word,
            "by": r.wrote_by,
            "at": r.at,
        });
        let kind = format!("{EVENT_PREFIX}{}", r.kind);
        self.append(format!("dev-flow:queue:{}", r.id), &kind, &r.at, payload);
    }

    /// The 30-minute ask: three answers, the heat or the queue as its reason.
    fn ask(&self, r: &QueueRow, hot: bool) {
        let why = if hot && r.host == LOCAL_HOST {
            ASK_HEAT
        } else {
            ASK_QUEUE
        };
        let payload = json!({
            "project_id": r.project,
            "item_id": r.task,
            "seat_id": r.seat,
            "lane": r.lane,
            "host": r.host,
            "why": why,
            "answers": ANSWERS,
            "at": r.at,
        });
        self.append(format!("dev-flow:queue-ask:{}", r.id), ASK, &r.at, payload);
    }

    fn append(&self, event_id: String, kind: &str, at: &str, payload: Value) {
        let ev = NewEvent {
            event_id,
            aggregate_type: AGGREGATE.into(),
            aggregate_id: AGGREGATE.into(),
            sequence: 1,
            event_type: kind.to_owned(),
            correlation_id: None,
            occurred_at: at.to_owned(),
            payload,
        };
        match self.store.append_next(ev) {
            Ok(_) => {}
            Err(e) if e.is_event_id_taken() => {}
            Err(e) => tracing::warn!(error = %e, "dev-flow: a queue event not written"),
        }
    }

    /// The seat's running span on `task`, of one of `from`, becomes `to` (none running there:
    /// nothing; the seat's time is the step machine's then).
    fn span_to(&self, seat: &str, task: &str, from: &[SpanKind], to: SpanKind) {
        let Some(k) = &self.keeper else {
            return;
        };
        let (who, run) = (format!("seat:{seat}"), format!("{RUN_PREFIX}{task}"));
        let open = match self.db.open_spans() {
            Ok(o) => o,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the queue's span not moved");
                return;
            }
        };
        let Some(r) = open.iter().find(|r| r.who == who && r.run == run) else {
            return;
        };
        if !from.contains(&kind_of(&r.kind)) {
            return;
        }
        let at = SpanAt {
            run,
            cell: r.cell.clone(),
            who,
        };
        if let Err(e) = k.open(&at, to) {
            tracing::warn!(error = %e, "dev-flow: the queue's span not moved");
        }
    }

    /// A build command of `class` heard from `seat`: kept as a bypass when the seat is one of the
    /// flow's and holds no build place. Never refused, the command's text never kept.
    pub fn bypass(&self, seat: &str, class: &str) -> Result<bool, QueueError> {
        if !(self.on)() || !self.db.seat_named(seat)? {
            return Ok(false);
        }
        let q = Queues::of(&self.db.queue_events()?);
        if q.builds(seat) {
            return Ok(false);
        }
        let (at_ms, at) = self.now()?;
        let row = BypassRow {
            id: crate::sessions::new_id(BYPASS_ID_PREFIX).map_err(|_| QueueError::Id)?,
            seat: seat.to_owned(),
            class: class.to_owned(),
            task: q.place(seat).map(|p| p.task.clone()),
            at_ms,
            at: at.clone(),
        };
        self.db.add_bypass(row.clone())?;
        let payload = json!({
            "bypass_id": row.id,
            "seat_id": row.seat,
            "class": row.class,
            "item_id": row.task,
            "at": at,
        });
        let id = format!("dev-flow:bypass:{}", row.id);
        self.append(id, BYPASS_EVENT, &at, payload);
        Ok(true)
    }

    /// `GET /api/v1/dev-flow/resources`: the heat, each queue (who holds it and for how long,
    /// who waits and why, about how long a turn takes), the last bypasses and the coordinators,
    /// as the page reads it (every `said` in words).
    pub fn view(&self) -> Result<Value, QueueError> {
        self.view_as(None)
    }

    /// The read for `seat` (None: the page or the start-up token): a seat reads its own `said`
    /// in words and another seat's as `{len, sha256}` only (18992 r1 ⑥, 4.1's rule). The guard
    /// lets no seat token read the route now; this holds if it ever does.
    pub fn view_as(&self, seat: Option<&str>) -> Result<Value, QueueError> {
        let rows = self.db.queue_events()?;
        let q = Queues::of(&rows);
        let read = (self.heat)();
        let hot = lock(&self.cooling).hot;
        let now = (self.wall)();
        let mins = medians(&rows);
        let minutes = |since: i64| now.saturating_sub(since).max(0) / 60_000;
        let mut queues = Vec::new();
        for key in q.queues() {
            let holder = q.holder(&key).map(|h| {
                json!({
                    "seat_id": h.seat,
                    "item_id": h.task,
                    "held_min": minutes(h.turn_ms),
                    "stop_asked": h.stop_asked,
                    "held_long": h.held.is_some(),
                    "held_id": h.held,
                })
            });
            let mut waiting = Vec::new();
            for p in q.waiting(&key) {
                // the AI's words of the machine, shown as AI 說的 and never judged on
                let open = seat.is_none_or(|s| s == p.seat);
                let said = p.said.as_deref().map(|t| said_json(t, open));
                let why = if hot && p.host == LOCAL_HOST {
                    "heat"
                } else {
                    "queue"
                };
                waiting.push(json!({
                    "seat_id": p.seat,
                    "item_id": p.task,
                    "host": p.host,
                    "urgent": p.urgent,
                    "ahead": q.ahead(&p.seat),
                    "waited_min": minutes(p.since_ms),
                    "asked": p.asked,
                    "why": why,
                    "said": said,
                }));
            }
            queues.push(json!({
                "lane": key.0,
                "of": key.1,
                "holder": holder,
                "waiting": waiting,
                "median_min": mins.get(&key),
            }));
        }
        let shown = self.db.bypasses(BYPASS_SHOWN)?;
        let bypass: Vec<Value> = shown.iter().map(bypass_json).collect();
        // 3.4.5 (afb95 r1 L1): the last turns let go, and who let each go
        let lets = rows.iter().rev().filter(|r| r.kind == Q_LET_GO);
        let let_go: Vec<Value> = lets.take(LET_GO_SHOWN).map(let_go_json).collect();
        Ok(json!({
            "heat": read.json(hot),
            "others": "cannot_check",
            "counted": "aib_only",
            "seen": "claude_seats",
            "cool_after_max_min": 10,
            "queues": queues,
            "bypass": bypass,
            "let_go": let_go,
            "coordinators": self.db.coordinators()?,
        }))
    }
}

/// What the AI said, marked as such: in words to the page and the seat itself, else its length
/// and SHA-256 only.
fn said_json(text: &str, open: bool) -> Value {
    if open {
        json!({ "text": text, "source": "ai_said" })
    } else {
        let sha = crate::dev_flow_api::sha256_hex(text);
        json!({ "len": text.len(), "sha256": sha, "source": "ai_said" })
    }
}

/// A bypass as the read shows it: the class id, never the command.
fn bypass_json(b: &BypassRow) -> Value {
    json!({ "seat_id": b.seat, "class": b.class, "item_id": b.task, "at": b.at })
}

/// A turn let go as the read shows it: the seat, its task, the queue, who (`page` or the seat).
fn let_go_json(r: &QueueRow) -> Value {
    json!({
        "seat_id": r.seat,
        "item_id": r.task,
        "lane": r.lane,
        "host": r.host,
        "by": r.wrote_by,
        "at": r.at,
    })
}

/// The queues ride the 3.4.0 timer (no timer of their own, R13): it runs while a seat waits
/// in an overheated queue, a 30-minute ask is due or a turn will be held long (3.4.5).
impl Watcher for Queue {
    fn due(&self) -> Option<i64> {
        if !(self.on)() {
            return None;
        }
        let rows = self.db.queue_events().ok()?;
        let q = Queues::of(&rows);
        let waiting: Vec<&Place> = q.places.iter().filter(|p| !p.turn).collect();
        let ask = waiting
            .iter()
            .filter(|p| !p.asked)
            .map(|p| p.since_ms.saturating_add(WAIT_ASK_MS))
            .min();
        let hot = lock(&self.cooling).hot && waiting.iter().any(|p| p.host == LOCAL_HOST);
        // overheated: ticked every 5 minutes for the cooling reads, a day at most a round
        let day = (self.wall)().saturating_add(crate::dev_flow_resource::WAIT_MAX_MS);
        let cool = hot.then_some(day);
        // 3.4.5 (18992 r1 L3): the first turn to be held long, by plan's own held_due
        let hot_now = lock(&self.cooling).hot;
        let is_hot = |h: &str| hot_now && h == LOCAL_HOST;
        let mins = medians(&rows);
        let held = held_due(&q, &mins, &is_hot)
            .into_iter()
            .map(|(_, at)| at)
            .min();
        [ask, cool, held].into_iter().flatten().min()
    }

    fn wake(&self) -> bool {
        match self.settle(true) {
            Ok(n) => n > 0,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the queues not looked at");
                false
            }
        }
    }
}

// ---- the acts ----

/// This module's acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueAct {
    Join,
    Leave,
    Urgent,
    CoordinatorsSet,
    WaitAnswer,
    CleanList,
    CleanConfirm,
    LetGo,
    AfterList,
    AfterRestore,
}

impl QueueAct {
    pub const ALL: [QueueAct; 10] = [
        QueueAct::Join,
        QueueAct::Leave,
        QueueAct::Urgent,
        QueueAct::CoordinatorsSet,
        QueueAct::WaitAnswer,
        QueueAct::CleanList,
        QueueAct::CleanConfirm,
        QueueAct::LetGo,
        QueueAct::AfterList,
        QueueAct::AfterRestore,
    ];

    pub fn name(self) -> &'static str {
        match self {
            QueueAct::Join => QUEUE_JOIN,
            QueueAct::Leave => QUEUE_LEAVE,
            QueueAct::Urgent => QUEUE_URGENT,
            QueueAct::CoordinatorsSet => COORDINATORS_SET,
            QueueAct::WaitAnswer => WAIT_ANSWER,
            QueueAct::CleanList => CLEAN_LIST,
            QueueAct::CleanConfirm => CLEAN_CONFIRM,
            QueueAct::LetGo => LET_GO,
            QueueAct::AfterList => AFTERCLEAN_LIST,
            QueueAct::AfterRestore => AFTERCLEAN_RESTORE,
        }
    }

    /// The act `body`'s `type` names, if it is one of these.
    pub fn of(body: &Value) -> Option<QueueAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        QueueAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// Whether `body` is one of this module's acts.
pub fn is_act(body: &Value) -> bool {
    QueueAct::of(body).is_some()
}

/// Who sends an act: the built-in page (its key) or a seat (the token's seat, never the body's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum By {
    Page(String),
    Seat(String),
}

impl By {
    /// The caller's key in `requests`.
    fn key(&self) -> String {
        match self {
            By::Page(k) => k.clone(),
            By::Seat(s) => format!("seat:{s}"),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct JoinBody {
    #[serde(rename = "type")]
    _kind: String,
    lane: String,
    host: String,
    task: String,
    #[serde(default)]
    urgent: bool,
    /// What the AI says of the machine (AI 說的): kept, never judged on.
    #[serde(default)]
    said: Option<String>,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LeaveBody {
    #[serde(rename = "type")]
    _kind: String,
    lane: String,
    host: String,
    task: String,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UrgentBody {
    #[serde(rename = "type")]
    _kind: String,
    task: String,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CoordinatorsBody {
    #[serde(rename = "type")]
    _kind: String,
    seats: Vec<String>,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CleanListBody {
    #[serde(rename = "type")]
    _kind: String,
    seat_id: String,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CleanConfirmBody {
    #[serde(rename = "type")]
    _kind: String,
    list_id: String,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LetGoBody {
    #[serde(rename = "type")]
    _kind: String,
    /// The held_long row's id (`held_id` of the GET's holder).
    held: String,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct WaitAnswerBody {
    #[serde(rename = "type")]
    _kind: String,
    task: String,
    word: String,
    idem_key: String,
}

const JOIN_TAKES: &str = "type, lane, host, task, urgent, said, idem_key";
const LEAVE_TAKES: &str = "type, lane, host, task, idem_key";
const URGENT_TAKES: &str = "type, task, idem_key";
const COORDINATORS_TAKES: &str = "type, seats, idem_key";
const WAIT_ANSWER_TAKES: &str = "type, task, word, idem_key";
const CLEAN_LIST_TAKES: &str = "type, seat_id, idem_key";
const CLEAN_CONFIRM_TAKES: &str = "type, list_id, idem_key";
const LET_GO_TAKES: &str = "type, held, idem_key";

/// A machine's name: 1-[`HOST_MAX`] letters, digits, `.`, `_` or `-`.
pub fn host_ok(s: &str) -> bool {
    let ok = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-';
    (1..=HOST_MAX).contains(&s.len()) && s.bytes().all(ok)
}

fn said_ok(s: &str) -> bool {
    let odd = |c: char| c.is_control() || aib_plugin::info::is_direction_control(c);
    (1..=SAID_MAX).contains(&s.chars().count()) && !s.chars().any(odd)
}

fn lane_ok(s: &str) -> bool {
    s == BUILD || s == MERGE
}

fn forbidden(code: &'static str, message: &str) -> Refused {
    Refused::new(StatusCode::FORBIDDEN, code, message)
}

fn conflict(code: &'static str, message: &str) -> Refused {
    Refused::new(StatusCode::CONFLICT, code, message)
}

fn no_item() -> Refused {
    Refused::new(StatusCode::NOT_FOUND, "not_found", "no such item")
}

/// The queue changed between the read and the write: sent again, it is worked out again.
fn busy() -> Refused {
    conflict("queue_busy", "the queue changed meanwhile; send it again")
}

/// The answer kept under the request's key, or the first one again.
pub(crate) fn keep(db: &FlowDb, key: ReqKey, v: Value) -> Said {
    let w = db
        .keep_answer(key, kept_text(StatusCode::OK, &v))
        .map_err(read_failed)?;
    match w {
        Wrote::New(()) => Ok((StatusCode::OK, v)),
        Wrote::Replayed(first) => replayed(&first),
        Wrote::Conflict => Err(idem_conflict()),
        Wrote::Refused(_) => Err(not_finished()),
    }
}

/// The same key answered before: that answer (the same body) or 409 (another).
pub(crate) fn answered_before(db: &FlowDb, key: &ReqKey) -> Result<Option<Said>, Refused> {
    let Some((sha, first)) = db.request(&key.who, &key.req_key).map_err(read_failed)? else {
        return Ok(None);
    };
    if sha != key.body_sha {
        return Err(idem_conflict());
    }
    Ok(Some(replayed(&first)))
}

fn failed(e: QueueError) -> Refused {
    tracing::warn!(error = %e, "dev-flow: the queues not written");
    Refused::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "dev_flow_unavailable",
        "the AI Dev Flow queues could not be read or written; see the log",
    )
}

/// Where `seat` stands, as an answer says it.
fn where_json(q: &Queues, seat: &str) -> Value {
    match q.place(seat) {
        Some(p) => json!({
            "lane": p.lane,
            "host": p.host,
            "item_id": p.task,
            "turn": p.turn,
            "ahead": q.ahead(seat),
        }),
        None => Value::Null,
    }
}

/// One of this module's acts, blocking: `by` is the page or the token's seat; `now` the time
/// the request is kept with.
pub(crate) fn answer(
    q: &Queue,
    on: bool,
    opened: Opened,
    by: &By,
    body: &Value,
    now: &str,
) -> Said {
    gate(on, opened)?;
    let Some(act) = QueueAct::of(body) else {
        return Err(bad("invalid_request", "not an AI Dev Flow queue act"));
    };
    match (act, by) {
        (QueueAct::Join, By::Seat(s)) => join_answer(q, s, body, now),
        (QueueAct::Leave, By::Seat(s)) => leave_answer(q, s, body, now),
        (QueueAct::Join | QueueAct::Leave, By::Page(_)) => Err(forbidden(
            "seat_only",
            "a seat takes and leaves its own place in a queue",
        )),
        (QueueAct::Urgent, _) => urgent_answer(q, by, body, now),
        (QueueAct::LetGo, _) => let_go_answer(q, by, body, now),
        (QueueAct::CoordinatorsSet, By::Page(k)) => coordinators_answer(q, k, body, now),
        (QueueAct::WaitAnswer, By::Page(k)) => wait_answer(q, k, body, now),
        (QueueAct::CoordinatorsSet | QueueAct::WaitAnswer, By::Seat(_)) => Err(forbidden(
            "page_only",
            "the coordinator list and the answer to a wait are the built-in page's",
        )),
        (QueueAct::CleanList, By::Page(k)) => clean_list_answer(q, k, body, now),
        (QueueAct::CleanConfirm, By::Page(k)) => clean_confirm_answer(q, k, body, now),
        // 3.4.4 (knife seat_cleaned): cleaning a seat's folder is the person's, never a seat's
        (QueueAct::CleanList | QueueAct::CleanConfirm, By::Seat(_)) => Err(forbidden(
            "page_only",
            "what a folder can clean, and cleaning it, are the built-in page's",
        )),
        // FLOW 6.3 (做法 r2 §2): the after-merge lists and their trash are the person's
        (QueueAct::AfterList, By::Page(k)) => {
            let h = crate::dev_flow_afterclean::hands();
            crate::dev_flow_afterclean::list_answer(&q.db, h.as_deref(), k, body, now)
        }
        (QueueAct::AfterRestore, By::Page(k)) => {
            let h = crate::dev_flow_afterclean::hands();
            crate::dev_flow_afterclean::restore_answer(&q.db, h.as_deref(), k, body, now)
        }
        (QueueAct::AfterList | QueueAct::AfterRestore, By::Seat(_)) => Err(forbidden(
            "page_only",
            "the after-merge cleanup is the built-in page's",
        )),
    }
}

/// Is `seat` on the coordinator list in force (the person's, set from the page)?
fn coordinator(db: &FlowDb, seat: &str) -> Result<bool, Refused> {
    let list = db.coordinators().map_err(read_failed)?;
    Ok(list.iter().any(|s| s == seat))
}

fn join_answer(q: &Queue, seat: &str, body: &Value, now: &str) -> Said {
    let b: JoinBody = parse(body, JOIN_TAKES)?;
    check_idem(&b.idem_key)?;
    if !lane_ok(&b.lane) || !host_ok(&b.host) || !id_ok(&b.task) {
        return Err(bad(
            "invalid_request",
            "lane is build or merge, host a machine's name, task an id",
        ));
    }
    if b.said.as_deref().is_some_and(|s| !said_ok(s)) {
        return Err(bad("said", "said is 1-200 plain characters"));
    }
    let who = By::Seat(seat.to_owned()).key();
    let key = key_of(&who, b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    let Some(item) = q.db.item(&b.task).map_err(read_failed)? else {
        return Err(no_item());
    };
    let named = |role| q.db.seats(&b.task, role).map_err(read_failed);
    let seat_s = seat.to_owned();
    if !named(Role::Write)?.contains(&seat_s) && !named(Role::Review)?.contains(&seat_s) {
        return Err(forbidden("not_named", "a seat queues for its own task"));
    }
    if b.urgent && !coordinator(&q.db, seat)? {
        return Err(forbidden(
            "not_coordinator",
            "only the page or a coordinator seat marks a task urgent",
        ));
    }
    // the heat read at once (18992 N1): a first join on an overheated machine waits
    {
        let _one = lock(&q.one);
        q.hot(false);
        let mut wrote = false;
        for _ in 0..3 {
            let qs = Queues::of(&q.db.queue_events().map_err(read_failed)?);
            if qs.place(seat).is_some() {
                let v = json!({
                    "code": "already_queued",
                    "message": "a seat stands in one place at a time",
                    "place": where_json(&qs, seat),
                });
                return Ok((StatusCode::CONFLICT, v));
            }
            let (at_ms, at) = q.now().map_err(failed)?;
            let row = QueueRow {
                id: crate::sessions::new_id(QUEUE_ID_PREFIX).map_err(|_| not_finished())?,
                kind: Q_JOIN.to_owned(),
                lane: b.lane.clone(),
                host: b.host.clone(),
                project: item.project.clone(),
                task: b.task.clone(),
                seat: seat.to_owned(),
                urgent: b.urgent,
                said: b.said.clone(),
                word: None,
                wrote_by: seat.to_owned(),
                at_ms,
                at,
            };
            let added = q.db.add_queue_events(vec![row.clone()], qs.last.clone());
            if added.map_err(read_failed)? {
                q.event(&row);
                q.poke();
                wrote = true;
                break;
            }
        }
        if !wrote {
            return Err(busy());
        }
    }
    q.span_to(seat, &b.task, &[SpanKind::Work], SpanKind::WaitResource);
    q.settle(false).map_err(failed)?;
    let qs = Queues::of(&q.db.queue_events().map_err(read_failed)?);
    let v = json!({ "place": where_json(&qs, seat) });
    keep(&q.db, key, v)
}

fn leave_answer(q: &Queue, seat: &str, body: &Value, now: &str) -> Said {
    let b: LeaveBody = parse(body, LEAVE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !lane_ok(&b.lane) || !host_ok(&b.host) || !id_ok(&b.task) {
        return Err(bad(
            "invalid_request",
            "lane is build or merge, host a machine's name, task an id",
        ));
    }
    let who = By::Seat(seat.to_owned()).key();
    let key = key_of(&who, b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    {
        let _one = lock(&q.one);
        let qs = Queues::of(&q.db.queue_events().map_err(read_failed)?);
        let here = |p: &&Place| p.lane == b.lane && p.host == b.host && p.task == b.task;
        let Some(p) = qs.place(seat).filter(here) else {
            return Err(conflict("not_queued", "this seat stands in no such place"));
        };
        let row = q.row(p, Q_LEAVE, seat).map_err(failed)?;
        let waited = !p.turn;
        let added = q.db.add_queue_events(vec![row.clone()], qs.last.clone());
        if !added.map_err(read_failed)? {
            return Err(busy());
        }
        q.event(&row);
        q.poke();
        if waited {
            let waits = [SpanKind::WaitResource, SpanKind::Wait];
            q.span_to(seat, &b.task, &waits, SpanKind::Work);
        }
    }
    q.settle(false).map_err(failed)?;
    let qs = Queues::of(&q.db.queue_events().map_err(read_failed)?);
    keep(&q.db, key, json!({ "place": where_json(&qs, seat) }))
}

fn urgent_answer(q: &Queue, by: &By, body: &Value, now: &str) -> Said {
    let b: UrgentBody = parse(body, URGENT_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.task) {
        return Err(bad("invalid_request", "task is an id"));
    }
    // afb95 L1: the seat is the token's; a seat not on the person's list is refused
    if let By::Seat(s) = by {
        if !coordinator(&q.db, s)? {
            return Err(forbidden(
                "not_coordinator",
                "only the page or a coordinator seat marks a task urgent",
            ));
        }
    }
    let key = key_of(&by.key(), b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    let marker = match by {
        By::Page(_) => "page".to_owned(),
        By::Seat(s) => s.clone(),
    };
    {
        let _one = lock(&q.one);
        let qs = Queues::of(&q.db.queue_events().map_err(read_failed)?);
        let waits = |p: &&Place| p.task == b.task && !p.turn;
        let Some(p) = qs.places.iter().find(waits) else {
            return Err(conflict("not_queued", "this task waits in no queue"));
        };
        let mut row = q.row(p, Q_URGENT, &marker).map_err(failed)?;
        row.urgent = true;
        let added = q.db.add_queue_events(vec![row.clone()], qs.last.clone());
        if !added.map_err(read_failed)? {
            return Err(busy());
        }
        q.event(&row);
        q.poke();
    }
    q.settle(false).map_err(failed)?;
    let v = json!({ "item_id": b.task, "urgent": true, "by": marker });
    keep(&q.db, key, v)
}

/// 3.4.5 §3: the page or a seat on the coordinator list lets the turn `held` names go. The
/// list, the held_long (aibd's: afb95 r1 N1) and the turn still held are checked and the
/// let_go written in one transaction of the file (afb95 r1 N2); then the next one gets the
/// turn, the seat let go is told and `dev_flow.queue.let_go` says who. Nothing is stopped.
fn let_go_answer(q: &Queue, by: &By, body: &Value, now: &str) -> Said {
    let b: LetGoBody = parse(body, LET_GO_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.held) {
        return Err(bad("invalid_request", "held is an id"));
    }
    let key = key_of(&by.key(), b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    let (marker, seat) = match by {
        By::Page(_) => ("page".to_owned(), None),
        By::Seat(s) => (s.clone(), Some(s.clone())),
    };
    let (at_ms, at) = q.now().map_err(failed)?;
    let id = crate::sessions::new_id(QUEUE_ID_PREFIX).map_err(|_| not_finished())?;
    #[cfg(test)]
    let between = lock(&q.between).take();
    let wrote_by = marker.clone();
    let decide = move |seen: &LetGoSeen| -> Result<(QueueRow, i64), &'static str> {
        if let Some(s) = &seat {
            if !seen.coordinators.iter().any(|c| c == s) {
                return Err(NOT_COORDINATOR);
            }
        }
        let aibd_wrote = |h: &&QueueRow| h.kind == Q_HELD_LONG && h.wrote_by == AIBD;
        let Some(h) = seen.held.as_ref().filter(aibd_wrote) else {
            return Err(NOT_HELD_LONG);
        };
        let qs = Queues::of(&seen.rows);
        let same = |p: &&Place| p.turn && p.held.as_deref() == Some(h.id.as_str());
        let Some(p) = qs.places.iter().find(same) else {
            return Err(NOT_HOLDING_NOW);
        };
        let row = QueueRow {
            id,
            kind: Q_LET_GO.to_owned(),
            lane: p.lane.clone(),
            host: p.host.clone(),
            project: p.project.clone(),
            task: p.task.clone(),
            seat: p.seat.clone(),
            urgent: p.urgent,
            said: None,
            word: None,
            wrote_by,
            at_ms,
            at,
        };
        let held_min = at_ms.saturating_sub(p.turn_ms).max(0) / 60_000;
        #[cfg(test)]
        if let Some(f) = between {
            f();
        }
        Ok((row, held_min))
    };
    let held = b.held.clone();
    let got = q.db.let_go_in_one(held, decide);
    let (row, held_min) = got.map_err(read_failed)?.map_err(let_go_refused)?;
    q.let_go_said(&row, held_min);
    q.poke();
    q.settle(false).map_err(failed)?;
    let v = json!({ "let_go": row.id, "seat_id": row.seat, "item_id": row.task, "by": marker });
    // The answer is kept under the key after the let_go's own transaction (afb95 3.4.5 N1): cut
    // between the two, the same key sent again is 409 not_holding_now, not the kept answer. Still
    // one let_go: the turn is gone, so nothing is let go twice.
    keep(&q.db, key, v)
}

/// A let_go's refusal as the act answers it.
fn let_go_refused(code: &'static str) -> Refused {
    if code == NOT_COORDINATOR {
        let why = "only the page or a coordinator seat lets a turn go";
        return forbidden(NOT_COORDINATOR, why);
    }
    if code == NOT_HELD_LONG {
        return conflict(NOT_HELD_LONG, "held names no turn aibd marked held long");
    }
    conflict(NOT_HOLDING_NOW, "that turn is not held now")
}

fn coordinators_answer(q: &Queue, page: &str, body: &Value, now: &str) -> Said {
    let b: CoordinatorsBody = parse(body, COORDINATORS_TAKES)?;
    check_idem(&b.idem_key)?;
    let mut seats: Vec<String> = Vec::new();
    for s in b.seats {
        if !seat_ok(&s) {
            return Err(bad("seats", "seats are seats' ids"));
        }
        if !seats.contains(&s) {
            seats.push(s);
        }
    }
    if seats.len() > COORDINATORS_MAX {
        return Err(bad("seats", "at most 20 coordinator seats"));
    }
    let key = key_of(page, b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    let id = crate::sessions::new_id(COORD_ID_PREFIX).map_err(|_| not_finished())?;
    let (by, at) = (page.to_owned(), now.to_owned());
    let set = q.db.set_coordinators(id, seats.clone(), by, at);
    set.map_err(read_failed)?;
    keep(&q.db, key, json!({ "coordinators": seats }))
}

fn wait_answer(q: &Queue, page: &str, body: &Value, now: &str) -> Said {
    let b: WaitAnswerBody = parse(body, WAIT_ANSWER_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.task) || !ANSWERS.contains(&b.word.as_str()) {
        return Err(bad(
            "invalid_request",
            "task is an id, word wait_more, other_host or clean",
        ));
    }
    let key = key_of(page, b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    let seat = {
        let _one = lock(&q.one);
        let qs = Queues::of(&q.db.queue_events().map_err(read_failed)?);
        let asked = |p: &&Place| p.task == b.task && p.asked;
        let Some(p) = qs.places.iter().find(asked) else {
            return Err(conflict("not_asked", "this task waits for no answer"));
        };
        let mut row = q.row(p, Q_ANSWERED, "page").map_err(failed)?;
        row.word = Some(b.word.clone());
        let added = q.db.add_queue_events(vec![row.clone()], qs.last.clone());
        if !added.map_err(read_failed)? {
            return Err(busy());
        }
        q.event(&row);
        q.poke();
        p.seat.clone()
    };
    q.span_to(&seat, &b.task, &[SpanKind::Wait], SpanKind::WaitResource);
    // 換機器 is kept and shown: moving a task to another machine is the second version's
    let v = json!({
        "item_id": b.task,
        "word": b.word,
        "second_version": b.word == OTHER_HOST,
        "asks_again_min": WAIT_ASK_MS / 60_000,
    });
    keep(&q.db, key, v)
}

/// The Windows way has not run on a Windows machine (an answer says so there).
fn windows_word() -> Option<&'static str> {
    cfg!(windows).then_some(NOT_YET_WINDOWS)
}

/// This system's way of cleaning is not verified (afb95 r1 L1): nothing deleted, nothing kept.
fn not_yet_windows() -> Refused {
    Refused::new(
        StatusCode::NOT_IMPLEMENTED,
        NOT_YET_WINDOWS,
        "nothing is cleaned on Windows in this version",
    )
}

/// The folder is not the one listed.
fn changed() -> Refused {
    conflict("workdir_changed", "the folder is another one; list again")
}

impl Queue {
    /// The seat's folder as aibd keeps it, read as its real path and refused when it is not a
    /// work seat's own (`workdir_refused`, the word as the message).
    fn folder(&self, seat: &str) -> Result<PathBuf, Refused> {
        let cwd = match (self.clean.folder)(seat) {
            Ok(Some(c)) => c,
            Ok(None) => return Err(conflict("no_workdir", "the seat has no folder")),
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: a seat's folder not read");
                return Err(Refused::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "dev_flow_unavailable",
                    "the seat's folder could not be read; see the log",
                ));
            }
        };
        let home = self.clean.home.as_deref();
        let ok = folder_ok(&cwd, &self.clean.work_root, home);
        ok.map_err(|w| conflict("workdir_refused", w))
    }
}

/// 3.4.4: what the seat's own folder can clean, kept as a list the confirm names (afb95 N2).
/// Nothing is deleted here.
fn clean_list_answer(q: &Queue, page: &str, body: &Value, now: &str) -> Said {
    let b: CleanListBody = parse(body, CLEAN_LIST_TAKES)?;
    check_idem(&b.idem_key)?;
    if !seat_ok(&b.seat_id) {
        return Err(bad("invalid_request", "seat_id is a seat's id"));
    }
    let key = key_of(page, b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    if !q.db.seat_named(&b.seat_id).map_err(read_failed)? {
        return Err(forbidden("not_named", "the seat is named on no task"));
    }
    let real = q.folder(&b.seat_id)?;
    let Ok((dev, ino)) = root_id(&real) else {
        return Err(conflict("workdir_refused", "work_cwd_unreadable"));
    };
    let procs = (q.clean.procs)();
    let found = crate::dev_flow_clean::found(&real, procs.as_deref());
    let (at_ms, _) = q.now().map_err(failed)?;
    let id = crate::sessions::new_id(LIST_ID_PREFIX).map_err(|_| not_finished())?;
    let entries = serde_json::to_string(&found).map_err(|_| not_finished())?;
    let row = CleanListRow {
        id: id.clone(),
        seat: b.seat_id.clone(),
        root: real.to_string_lossy().into_owned(),
        root_dev: dev,
        root_ino: ino,
        entries,
        at_ms,
        at: now.to_owned(),
    };
    q.db.add_clean_list(row).map_err(read_failed)?;
    let v = json!({
        "list_id": id,
        "seat_id": b.seat_id,
        "entries": found,
        "expires_min": LIST_TTL_MS / 60_000,
        "windows": windows_word(),
    });
    keep(&q.db, key, v)
}

/// 3.4.4: the person confirmed list `list_id`: each entry not busy is cleaned now, from the
/// folder listed (the same device and inode, else 409 `workdir_changed`), no link followed;
/// each is kept in `cleanups`; then the space is measured again (the resource timer, kicked).
fn clean_confirm_answer(q: &Queue, page: &str, body: &Value, now: &str) -> Said {
    let b: CleanConfirmBody = parse(body, CLEAN_CONFIRM_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.list_id) {
        return Err(bad("invalid_request", "list_id is an id"));
    }
    let key = key_of(page, b.idem_key, body_sha(body), now);
    if let Some(first) = answered_before(&q.db, &key)? {
        return first;
    }
    let Some(list) = q.db.clean_list(&b.list_id).map_err(read_failed)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such list",
        ));
    };
    // FLOW 6.3 (做法 r2 §2): an after-merge list is confirmed here too, its own way
    if list.id.starts_with(crate::dev_flow_afterclean::LIST_PREFIX) {
        let h = crate::dev_flow_afterclean::hands();
        let h = h.ok_or_else(crate::dev_flow_afterclean::no_hands)?;
        let v = crate::dev_flow_afterclean::confirm(&q.db, &h, &list)?;
        return keep(&q.db, key, v);
    }
    let (at_ms, _) = q.now().map_err(failed)?;
    if at_ms.saturating_sub(list.at_ms) > LIST_TTL_MS {
        return Err(conflict("list_expired", "the list is too old; list again"));
    }
    // R25: a list not read as written is refused, never guessed
    let listed: Vec<Found> = serde_json::from_str(&list.entries).map_err(|_| not_finished())?;
    let _one = lock(&q.cleaning);
    if !q.db.cleanups_of(&list.id).map_err(read_failed)?.is_empty() {
        return Err(conflict("list_used", "this list was confirmed; list again"));
    }
    let real = q.folder(&list.seat)?;
    let id = (list.root_dev.clone(), list.root_ino.clone());
    let same_path = real.to_string_lossy() == list.root.as_str();
    if !same_path || !root_id(&real).is_ok_and(|r| r == id) {
        return Err(changed());
    }
    let busy = crate::dev_flow_clean::busy(&real, (q.clean.procs)().as_deref());
    let (mut rows, mut out, mut freed) = (Vec::new(), Vec::new(), 0u64);
    let mut stopped = None;
    for f in listed.iter().filter(|f| NAMES.contains(&f.name.as_str())) {
        let bytes = crate::disk_clean::size_of(&real.join(&f.name));
        let word = if busy {
            BUSY
        } else {
            match (q.clean.clean)(&real, &id, &f.name) {
                Err(why) => {
                    stopped = Some(why);
                    break;
                }
                Ok(t) if t.removed == 0 && t.left == 0 => MISSING,
                Ok(t) => t.word(),
            }
        };
        if word == CLEANED || word == PARTLY {
            freed = freed.saturating_add(bytes);
        }
        rows.push(CleanupRow {
            id: crate::sessions::new_id(CLEANUP_ID_PREFIX).map_err(|_| not_finished())?,
            list: list.id.clone(),
            seat: list.seat.clone(),
            name: f.name.clone(),
            bytes: i64::try_from(bytes).unwrap_or(i64::MAX),
            result: word.to_owned(),
            at: now.to_owned(),
        });
        out.push(json!({ "name": f.name, "bytes": bytes, "result": word }));
    }
    // afb95 r1 L1: on Windows the clean deletes nothing, so nothing is kept as done
    if stopped == Some(NotClean::NotYetWindows) {
        return Err(not_yet_windows());
    }
    if !rows.is_empty() {
        q.db.add_cleanups(rows).map_err(read_failed)?;
    }
    if freed > 0 {
        // measured again by 3.4.0's wait, which goes on when there is room now
        q.poke();
    }
    if stopped == Some(NotClean::Changed) {
        return Err(changed());
    }
    let v = json!({
        "list_id": list.id,
        "entries": out,
        "freed_bytes": freed,
        "windows": windows_word(),
    });
    keep(&q.db, key, v)
}

fn refused_now(r: Refused) -> Response {
    r.into_response()
}

/// A seat token's queue act (seat_input, the seat as the token names it).
pub async fn seat_act(seat: String, body: Value) -> Response {
    run(By::Seat(seat), body).await
}

/// A page's queue act (seat_input let only the built-in page in this pairing through).
pub async fn page_act(page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some(key) = crate::contacts_api::page_key(&Caller::Page(page)) else {
        return refused_now(forbidden(
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        ));
    };
    run(By::Page(key), body).await
}

async fn run(by: By, body: Value) -> Response {
    let Some(q) = queue() else {
        return refused_now(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the AI Dev Flow queues are not running; see the log",
        ));
    };
    let got = tokio::task::spawn_blocking(move || {
        let now = crate::sessions::now_rfc3339();
        answer(&q, plugin_on(), opened(), &by, &body, &now)
    })
    .await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

/// `GET /api/v1/dev-flow/resources`.
pub async fn resources(Extension(c): Extension<Caller>) -> Response {
    let seat = reader(&c);
    let work = move || resources_answer(plugin_on(), opened(), queue(), seat.as_deref());
    let got = tokio::task::spawn_blocking(work).await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

/// Who reads the resources: None the page or the start-up token (every word); a seat's token
/// (none passes the guard now) reads as that seat; anyone else as no seat at all, `said` as
/// `{len, sha256}` only (afb95 3.4 r2 N: unknown is refused the words, R25).
fn reader(c: &Caller) -> Option<String> {
    match c {
        Caller::StartupToken | Caller::Page(_) => None,
        Caller::Seat(k) => Some(crate::seat_token::tokens().seat(k).unwrap_or_default()),
        Caller::Anonymous => Some(String::new()),
    }
}

fn resources_answer(on: bool, opened: Opened, q: Option<Arc<Queue>>, seat: Option<&str>) -> Said {
    gate(on, opened)?;
    let Some(q) = q else {
        return Err(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the AI Dev Flow queues are not running; see the log",
        ));
    };
    Ok((StatusCode::OK, q.view_as(seat).map_err(failed)?))
}

#[cfg(test)]
mod tests {
    /// The other thread's write of a [`Here::meanwhile`], joined once the let_go is done.
    type OtherWrite = Arc<Mutex<Option<std::thread::JoinHandle<bool>>>>;

    use super::*;
    use aib_core::ports::BootClock;
    use aib_store::flow::{NewItem, NewRole};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};

    /// 2026-12-12T09:00:00.000Z
    const T0: i64 = 1_797_066_000_000;
    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const A: &str = "seat_a1";
    const B: &str = "seat_b1";
    const C: &str = "seat_c1";
    const D: &str = "seat_d1";
    const MIN: i64 = 60_000;
    /// A string no record may keep (aeb5c M1: a command may carry a token).
    const SECRET: &str = "TOKEN_q7zz_unique_9ad07";

    /// The flow's notes, kept instead of sent. A held turn's note goes once a key, as
    /// `flow_send` does by (its owner, the key) (18992 r1 L1: a stand-in that only records would
    /// pass a key with no seat); the other keys are recorded each time, so a second send shows.
    /// Muted, a note is lost as a stop loses it (written, never sent).
    #[derive(Default)]
    struct Notes(Mutex<Vec<(String, String, String)>>, AtomicBool);

    impl Call for Notes {
        fn note(&self, seat: &str, text: &str, key: &str) {
            if self.1.load(Ordering::SeqCst) {
                return;
            }
            let mut sent = lock(&self.0);
            let once = key.starts_with(HELD_KEY_PREFIX);
            if once && sent.iter().any(|n| n.2 == key) {
                return;
            }
            let n = (seat.to_owned(), text.to_owned(), key.to_owned());
            sent.push(n);
        }

        fn sent_to(&self, key: &str) -> Option<String> {
            let sent = lock(&self.0);
            sent.iter().find(|n| n.2 == key).map(|n| n.0.clone())
        }
    }

    /// The clocks, the heat, the seats that stopped and the switch, moved by hand (R27).
    struct Hands {
        wall: AtomicI64,
        boot: AtomicU64,
        heat: Mutex<HeatRead>,
        gone: Mutex<HashSet<String>>,
        on: AtomicBool,
        work_root: PathBuf,
        folders: Mutex<HashMap<String, String>>,
        procs: Mutex<Option<Vec<PathBuf>>>,
        windows: AtomicBool,
        /// The gone of aibd itself ([`gone_by`], no token live) instead of `gone`.
        real_gone: AtomicBool,
        looked_again: AtomicU64,
    }

    impl Hands {
        fn pass(&self, ms: i64) {
            self.wall.fetch_add(ms, Ordering::SeqCst);
            let up = u64::try_from(ms).unwrap_or(0);
            self.boot.fetch_add(up, Ordering::SeqCst);
        }

        fn heat(&self, h: HeatRead) {
            *lock(&self.heat) = h;
        }
    }

    struct FakeBoot(Arc<Hands>);

    impl BootClock for FakeBoot {
        fn boot_ms(&self) -> Option<u64> {
            Some(self.0.boot.load(Ordering::SeqCst))
        }
    }

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        hands: Arc<Hands>,
        notes: Arc<Notes>,
        keeper: Arc<Keeper>,
        q: Arc<Queue>,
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

    const COOL: HeatRead = HeatRead::Read {
        stop: false,
        pressure: Some(0),
    };
    const HOT: HeatRead = HeatRead::Read {
        stop: true,
        pressure: Some(3),
    };

    /// A project with tasks `dfi_a` … `dfi_d`, seat A writing a, B b, C c, D d; cool.
    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = crate::dev_flow::open_at(&dir.path().join(aib_store::flow::FLOW_FILE))
            .expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store"));
        let body = json!({ "type": crate::dev_flow::CREATE, "name": "Kiwi", "idem_key": "p" });
        let id = "dfp_1".to_owned();
        crate::dev_flow::create_answer(true, Ok(db.clone()), &store, PAGE, &body, id, AT.into())
            .expect("project");
        for (item, seat) in [("dfi_a", A), ("dfi_b", B), ("dfi_c", C), ("dfi_d", D)] {
            let it = NewItem {
                id: item.to_owned(),
                project: "dfp_1".to_owned(),
                parent: None,
                name: item.to_owned(),
                how_to_test: "open it".to_owned(),
                est_min: None,
            };
            let added = db.add_item(it, key(item), |_| None, |_| String::new());
            assert!(matches!(added.expect("item"), Wrote::New(_)));
            let r = NewRole {
                id: format!("dfr_{item}"),
                item: item.to_owned(),
                role: Role::Write,
                seat: seat.to_owned(),
                active: true,
                set_by: PAGE.to_owned(),
                at: AT.to_owned(),
            };
            let named = db.assign(r, key(&format!("r-{item}")), |_| None, |_| String::new());
            assert!(matches!(named.expect("role"), Wrote::New(_)));
        }
        let hands = Arc::new(Hands {
            wall: AtomicI64::new(T0),
            boot: AtomicU64::new(1_000_000),
            heat: Mutex::new(COOL),
            gone: Mutex::new(HashSet::new()),
            on: AtomicBool::new(true),
            work_root: dir.path().join("seat-work"),
            folders: Mutex::new(HashMap::new()),
            procs: Mutex::new(Some(Vec::new())),
            windows: AtomicBool::new(false),
            real_gone: AtomicBool::new(false),
            looked_again: AtomicU64::new(0),
        });
        let notes = Arc::new(Notes::default());
        let w = Arc::clone(&hands);
        let wall: Wall = Arc::new(move || w.wall.load(Ordering::SeqCst));
        let boot = Arc::new(FakeBoot(Arc::clone(&hands)));
        let keeper = Keeper::new(Arc::clone(&db), boot, Arc::clone(&wall), false);
        keeper.start_join(true).expect("join");
        let q = queue_of(&db, &store, &hands, &notes, &keeper);
        Here {
            db,
            store,
            hands,
            notes,
            keeper,
            q,
            _dir: dir,
        }
    }

    /// A queue on these hands (a second one is aibd started again).
    fn queue_of(
        db: &Arc<FlowDb>,
        store: &Arc<Store>,
        hands: &Arc<Hands>,
        notes: &Arc<Notes>,
        keeper: &Arc<Keeper>,
    ) -> Arc<Queue> {
        let (w, h, g, o) = (
            Arc::clone(hands),
            Arc::clone(hands),
            Arc::clone(hands),
            Arc::clone(hands),
        );
        let (f, p, c) = (Arc::clone(hands), Arc::clone(hands), Arc::clone(hands));
        let (l, gs, gd) = (Arc::clone(hands), Arc::clone(store), Arc::clone(db));
        let clean = CleanHands {
            folder: Arc::new(move |s: &str| Ok::<_, String>(lock(&f.folders).get(s).cloned())),
            work_root: hands.work_root.clone(),
            home: None,
            procs: Arc::new(move || lock(&p.procs).clone()),
            clean: Arc::new(move |root: &Path, id: &(String, String), name: &str| {
                if c.windows.load(Ordering::SeqCst) {
                    return Err(NotClean::NotYetWindows);
                }
                crate::dev_flow_clean::clean(root, id, name)
            }),
        };
        Queue::new(Parts {
            db: Arc::clone(db),
            store: Arc::clone(store),
            keeper: Some(Arc::clone(keeper)),
            heat: Arc::new(move || *lock(&h.heat)),
            wall: Arc::new(move || w.wall.load(Ordering::SeqCst)),
            on: Arc::new(move || o.on.load(Ordering::SeqCst)),
            gone: Arc::new(move |s: &str, t: &str| {
                if g.real_gone.load(Ordering::SeqCst) {
                    return gone_by(&gs, &gd, &|_: &str| false, false, s, t);
                }
                lock(&g.gone).contains(s)
            }),
            look_again: Arc::new(move || {
                l.looked_again.fetch_add(1, Ordering::SeqCst);
            }),
            call: Arc::clone(notes) as Arc<dyn Call>,
            clean,
        })
    }

    fn task(seat: &str) -> &'static str {
        match seat {
            A => "dfi_a",
            B => "dfi_b",
            C => "dfi_c",
            _ => "dfi_d",
        }
    }

    fn join(seat: &str, k: &str) -> Value {
        json!({
            "type": QUEUE_JOIN, "lane": BUILD, "host": LOCAL_HOST, "task": task(seat),
            "idem_key": k,
        })
    }

    fn leave(seat: &str, k: &str) -> Value {
        json!({
            "type": QUEUE_LEAVE, "lane": BUILD, "host": LOCAL_HOST, "task": task(seat),
            "idem_key": k,
        })
    }

    fn urgent(item: &str, k: &str) -> Value {
        json!({ "type": QUEUE_URGENT, "task": item, "idem_key": k })
    }

    /// The status and code of an answer (a success's code is empty).
    fn code(s: &Said) -> (StatusCode, String) {
        match s {
            Ok((st, v)) => (*st, v["code"].as_str().unwrap_or_default().to_owned()),
            Err(r) => (r.status, r.code.to_owned()),
        }
    }

    fn ok(s: Said) -> Value {
        match s {
            Ok((StatusCode::OK, v)) => v,
            other => panic!("not 200: {other:?}"),
        }
    }

    impl Here {
        fn by(&self, by: By, body: &Value) -> Said {
            let opened: Opened = Ok(Arc::clone(&self.db));
            answer(&self.q, true, opened, &by, body, AT)
        }

        fn seat(&self, seat: &str, body: &Value) -> Said {
            self.by(By::Seat(seat.to_owned()), body)
        }

        fn page(&self, body: &Value) -> Said {
            self.by(By::Page(PAGE.to_owned()), body)
        }

        fn queues(&self) -> Queues {
            Queues::of(&self.db.queue_events().expect("queue"))
        }

        fn turn(&self, seat: &str) -> bool {
            self.queues().place(seat).is_some_and(|p| p.turn)
        }

        fn ahead(&self, seat: &str) -> Option<usize> {
            self.queues().ahead(seat)
        }

        fn notes_to(&self, seat: &str, key_head: &str) -> usize {
            let n = lock(&self.notes.0);
            let mut count = 0;
            for (s, _, k) in n.iter() {
                if s == seat && k.starts_with(key_head) {
                    count += 1;
                }
            }
            count
        }

        fn events(&self, kind: &str) -> usize {
            let all = self.store.events_after(0, 1000).expect("events");
            all.iter().filter(|e| e.event_type == kind).count()
        }

        fn all_events(&self) -> String {
            let all = self.store.events_after(0, 1000).expect("events");
            let texts: Vec<String> = all.iter().map(|e| e.payload.to_string()).collect();
            texts.join("\n")
        }

        /// `seat` works its task (a work span in `code`).
        fn work(&self, seat: &str) {
            let at = SpanAt {
                run: format!("{RUN_PREFIX}{}", task(seat)),
                cell: "code".to_owned(),
                who: format!("seat:{seat}"),
            };
            self.keeper.open(&at, SpanKind::Work).expect("work");
        }

        fn kinds(&self, seat: &str) -> Vec<String> {
            let run = format!("{RUN_PREFIX}{}", task(seat));
            let spans = self.db.spans_of(&run).expect("spans");
            spans.into_iter().map(|s| s.kind).collect()
        }

        fn coordinators(&self, seats: &[&str], k: &str) {
            let body = json!({ "type": COORDINATORS_SET, "seats": seats, "idem_key": k });
            ok(self.page(&body));
        }

        /// The held_long rows, in the order written.
        fn held_rows(&self) -> Vec<QueueRow> {
            let rows = self.db.queue_events().expect("rows");
            rows.into_iter().filter(|r| r.kind == Q_HELD_LONG).collect()
        }

        /// The id of `seat`'s last turn row.
        fn turn_row(&self, seat: &str) -> String {
            let rows = self.db.queue_events().expect("rows");
            let mine = |r: &QueueRow| r.kind == Q_TURN && r.seat == seat;
            let mut turns = rows.into_iter().filter(mine);
            turns.next_back().expect("a turn").id
        }

        /// The texts of the notes to `seat` under keys beginning `key_head`.
        fn texts_to(&self, seat: &str, key_head: &str) -> Vec<String> {
            let n = lock(&self.notes.0);
            let to = |x: &&(String, String, String)| x.0 == seat && x.2.starts_with(key_head);
            n.iter().filter(to).map(|x| x.1.clone()).collect()
        }

        /// How many notes carry `key_head`, to anyone.
        fn notes_with(&self, key_head: &str) -> usize {
            let n = lock(&self.notes.0);
            n.iter().filter(|x| x.2.starts_with(key_head)).count()
        }

        /// The payloads of the events of `kind`.
        fn payloads(&self, kind: &str) -> Vec<Value> {
            let all = self.store.events_after(0, 1000).expect("events");
            let of = all.into_iter().filter(|e| e.event_type == kind);
            of.map(|e| e.payload).collect()
        }

        /// A wait answer asked of the person about `item`.
        fn asks_for(&self, item: &str) -> usize {
            let asks = self.payloads(ASK);
            asks.iter().filter(|p| p["item_id"] == item).count()
        }

        /// A holds the build turn from now, B waits behind it, 30 minutes pass and the queues
        /// are looked at: A's turn is held long. Its held_long's id.
        fn held_a(&self) -> String {
            ok(self.seat(A, &join(A, "held-a")));
            ok(self.seat(B, &join(B, "held-b")));
            self.hands.pass(30 * MIN);
            self.q.settle(true).expect("30");
            let held = self.queues().place(A).and_then(|p| p.held.clone());
            held.expect("reason: a_not_held_long")
        }

        /// From inside the next let_go, between its check and its write ([`Queue::between`]):
        /// `change` made by another thread, waited for [`OTHER_WRITE_WAIT`]. Whether it landed
        /// in that wait, and the thread to join once the let_go is done.
        fn meanwhile(
            &self,
            change: impl FnOnce(&FlowDb) -> bool + Send + 'static,
        ) -> (Arc<AtomicBool>, OtherWrite) {
            let landed = Arc::new(AtomicBool::new(false));
            let thread = Arc::new(Mutex::new(None));
            let (l, t, db) = (
                Arc::clone(&landed),
                Arc::clone(&thread),
                Arc::clone(&self.db),
            );
            let hook = move || {
                let (tx, rx) = std::sync::mpsc::channel();
                let other = std::thread::spawn(move || {
                    let wrote = change(&db);
                    let _ = tx.send(());
                    wrote
                });
                // one bounded wait for the other write, not a timer (ADR 0005 named exception)
                #[allow(clippy::disallowed_methods)]
                let got = rx.recv_timeout(OTHER_WRITE_WAIT);
                l.store(got.is_ok(), Ordering::SeqCst);
                *lock(&t) = Some(other);
            };
            *lock(&self.q.between) = Some(Box::new(hook));
            (landed, thread)
        }
    }

    /// How long a test waits for another write made between a let_go's check and its write.
    const OTHER_WRITE_WAIT: std::time::Duration = std::time::Duration::from_millis(1_000); // test

    fn let_go(held: &str, k: &str) -> Value {
        json!({ "type": LET_GO, "held": held, "idem_key": k })
    }

    /// §2: two seats join one after the other: the first has the turn (its note, its event),
    /// the second one before it and its time a wait for the resource; the same seat again is 409
    /// `already_queued` with where it stands; the first leaves → the second's turn.
    #[test]
    fn the_first_to_join_gets_the_turn_and_the_second_waits_one_behind() {
        let h = here();
        h.work(A);
        h.work(B);
        let a = ok(h.seat(A, &join(A, "a1")));
        assert_eq!(a["place"]["turn"], true, "reason: first_not_its_turn");
        let b = ok(h.seat(B, &join(B, "b1")));
        assert_eq!(b["place"]["turn"], false);
        assert_eq!(b["place"]["ahead"], 1, "reason: second_not_one_behind");
        assert_eq!(
            h.notes_to(A, "dev-flow:queue-turn:"),
            1,
            "reason: no_turn_note"
        );
        assert_eq!(h.events("dev_flow.queue.turn"), 1);
        assert_eq!(
            h.kinds(B),
            ["work", "wait_resource"],
            "reason: wait_not_kept"
        );
        assert_eq!(h.kinds(A), ["work", "wait_resource", "work"]);
        let again = h.seat(A, &join(A, "a2"));
        assert_eq!(
            code(&again),
            (StatusCode::CONFLICT, "already_queued".into())
        );
        let where_now = again.expect("409 body").1;
        assert_eq!(where_now["place"]["turn"], true);
        // a seat named on no task of the flow queues for nothing
        let stranger = h.seat("seat_zz9", &join(A, "z1"));
        assert_eq!(code(&stranger), (StatusCode::FORBIDDEN, "not_named".into()));
        // the same key and body: the first answer again, nothing written
        let rows = h.db.queue_events().expect("rows").len();
        assert_eq!(ok(h.seat(A, &join(A, "a1"))), a, "reason: not_replayed");
        assert_eq!(h.db.queue_events().expect("rows").len(), rows);
        ok(h.seat(A, &leave(A, "a3")));
        assert!(h.turn(B), "reason: next_not_given_the_turn");
        assert!(h.queues().place(A).is_none());
        assert_eq!(h.kinds(B), ["work", "wait_resource", "work"]);
    }

    /// 18992 L2: three join, the first has the turn; aibd starts again → the same queue, and
    /// no turn is given (or told) a second time.
    #[test]
    fn a_restart_works_the_same_queue_out_and_gives_no_turn_twice() {
        let h = here();
        for (s, k) in [(A, "a"), (B, "b"), (C, "c")] {
            ok(h.seat(s, &join(s, k)));
        }
        let before = h.queues();
        let turns = h.events("dev_flow.queue.turn");
        let again = queue_of(&h.db, &h.store, &h.hands, &h.notes, &h.keeper);
        assert_eq!(
            again.settle(false).expect("settle"),
            0,
            "reason: wrote_on_restart"
        );
        assert_eq!(h.queues(), before, "reason: not_the_same_queue");
        assert_eq!(h.events("dev_flow.queue.turn"), turns, "reason: turn_twice");
        assert_eq!(h.notes_to(A, "dev-flow:queue-turn:"), 1);
        assert_eq!((h.ahead(B), h.ahead(C)), (Some(1), Some(2)));
    }

    /// §2 急件: an urgent task (marked by the page) asks the holder to stop once (a note), it
    /// gets the turn when the holder leaves, and the one that gave it up stands first again,
    /// before the one that waited longer.
    #[test]
    fn urgent_asks_the_holder_to_stop_and_the_stopped_one_stands_first_again() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        ok(h.seat(C, &join(C, "c")));
        ok(h.page(&urgent("dfi_c", "u1")));
        assert_eq!(
            h.notes_to(A, "dev-flow:queue-stop:"),
            1,
            "reason: holder_not_asked"
        );
        assert!(h.turn(A), "reason: holder_cut_off");
        assert_eq!(h.ahead(C), Some(1), "reason: urgent_not_first");
        // asked again (another urgent mark): no second note
        ok(h.page(&urgent("dfi_c", "u2")));
        assert_eq!(
            h.notes_to(A, "dev-flow:queue-stop:"),
            1,
            "reason: asked_twice"
        );
        ok(h.seat(A, &leave(A, "a2")));
        assert!(h.turn(C), "reason: urgent_not_given_the_turn");
        assert_eq!(h.ahead(A), Some(1), "reason: stopped_one_not_first_again");
        assert_eq!(h.ahead(B), Some(2));
    }

    /// 18992 r1 M1 (刀 DRS41): the build queue never empty (a builds, b waits) and a merge
    /// waiting on the same machine: a leaves → the merge has the turn and b waits; the merge
    /// leaves → b's turn.
    #[test]
    fn a_merge_goes_before_new_builds() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        let mut merge = join(C, "c");
        merge["lane"] = json!(MERGE);
        ok(h.seat(C, &merge));
        assert!(!h.turn(C), "reason: merge_while_building");
        ok(h.seat(A, &leave(A, "a2")));
        assert!(h.turn(C), "reason: merge_starved");
        assert!(!h.turn(B), "reason: build_beside_merge");
        let mut done = leave(C, "c2");
        done["lane"] = json!(MERGE);
        ok(h.seat(C, &done));
        assert!(h.turn(B), "reason: build_not_given_after_merge");
    }

    /// afb95 r1 L1 (刀 DRS1): a seat not on the coordinator list marking a task urgent is 403,
    /// nothing written; joining as urgent too.
    #[test]
    fn urgent_by_other_seat() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        let rows = h.db.queue_events().expect("rows").len();
        let by_c = h.seat(C, &urgent("dfi_b", "u1"));
        assert_eq!(
            code(&by_c),
            (StatusCode::FORBIDDEN, "not_coordinator".into())
        );
        let mut own = join(C, "c");
        own["urgent"] = json!(true);
        let joined = h.seat(C, &own);
        assert_eq!(
            code(&joined),
            (StatusCode::FORBIDDEN, "not_coordinator".into())
        );
        assert_eq!(
            h.db.queue_events().expect("rows").len(),
            rows,
            "reason: wrote"
        );
        assert_eq!(h.notes_to(A, "dev-flow:queue-stop:"), 0);
    }

    /// afb95 r1 L1 (刀 DRS2): a seat the person put on the coordinator list marks a task
    /// urgent; the holder is asked to stop.
    #[test]
    fn urgent_by_coordinator() {
        let h = here();
        h.coordinators(&[D], "k1");
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        let by_d = ok(h.seat(D, &urgent("dfi_b", "u1")));
        assert_eq!(by_d["by"], D, "reason: marker_not_kept");
        assert_eq!(
            h.notes_to(A, "dev-flow:queue-stop:"),
            1,
            "reason: coordinator_refused"
        );
        let mut own = join(D, "d");
        own["urgent"] = json!(true);
        ok(h.seat(D, &own));
        assert!(h.queues().place(D).is_some_and(|p| p.urgent));
    }

    /// afb95 r1 L1 (刀 DRS3): a seat sending the coordinator list (itself on it) is 403
    /// `page_only`, the list unchanged; the 30-minute answer the same.
    #[test]
    fn seat_sets_coordinators() {
        let h = here();
        let body = json!({ "type": COORDINATORS_SET, "seats": [A], "idem_key": "k" });
        let by_a = h.seat(A, &body);
        assert_eq!(code(&by_a), (StatusCode::FORBIDDEN, "page_only".into()));
        assert!(
            h.db.coordinators().expect("read").is_empty(),
            "reason: list_set"
        );
        let answer = json!({
            "type": WAIT_ANSWER, "task": "dfi_a", "word": WAIT_MORE, "idem_key": "w",
        });
        assert_eq!(
            code(&h.seat(A, &answer)),
            (StatusCode::FORBIDDEN, "page_only".into())
        );
        // and the page's join is no page act
        assert_eq!(
            code(&h.page(&join(A, "j"))),
            (StatusCode::FORBIDDEN, "seat_only".into())
        );
        assert!(!crate::seat_input::PAGE_ACTS.contains(&QUEUE_JOIN));
        for a in PAGE_ACTS {
            assert!(crate::seat_input::PAGE_ACTS.contains(&a), "{a}");
        }
    }

    /// §3 (aeb5c L3): overheated, a holder leaving gives nobody the turn and the waiting one
    /// waits for the heat; one cool read of the timer is not enough, the second (5 minutes
    /// later) gives the turn; reads closer than that count once.
    #[test]
    fn overheated_nobody_gets_a_turn_until_two_cool_reads() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        h.hands.heat(HOT);
        ok(h.seat(A, &leave(A, "a2")));
        assert!(!h.turn(B), "reason: turn_while_hot");
        let v = h.q.view().expect("view");
        assert_eq!(
            v["queues"][0]["waiting"][0]["why"], "heat",
            "reason: not_waiting_for_heat"
        );
        h.hands.heat(COOL);
        h.hands.pass(5 * MIN);
        assert_eq!(
            h.q.settle(true).expect("one"),
            0,
            "reason: one_cool_read_enough"
        );
        h.hands.pass(MIN);
        assert_eq!(
            h.q.settle(true).expect("near"),
            0,
            "reason: close_reads_counted"
        );
        h.hands.pass(4 * MIN);
        assert!(
            h.q.settle(true).expect("two") > 0,
            "reason: two_cool_reads_not_enough"
        );
        assert!(h.turn(B), "reason: not_given_after_cooling");
        // a join reads the heat at once (18992 N1): a first join on a hot machine waits
        ok(h.seat(B, &leave(B, "b2")));
        h.hands.heat(HOT);
        let c = ok(h.seat(C, &join(C, "c")));
        assert_eq!(
            c["place"]["turn"], false,
            "reason: join_did_not_read_the_heat"
        );
    }

    /// §3 (aeb5c L2): overheated, an urgent task gets no turn and the holder is not asked to
    /// stop; cooled, the urgent one is first.
    #[test]
    fn overheated_urgent_waits_too_and_goes_first_once_cool() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        ok(h.seat(C, &join(C, "c")));
        h.hands.heat(HOT);
        h.q.settle(false).expect("hot");
        ok(h.page(&urgent("dfi_c", "u")));
        assert_eq!(
            h.notes_to(A, "dev-flow:queue-stop:"),
            0,
            "reason: asked_to_stop_while_hot"
        );
        ok(h.seat(A, &leave(A, "a2")));
        assert!(!h.turn(C) && !h.turn(B), "reason: turn_while_hot");
        h.hands.heat(COOL);
        for _ in 0..2 {
            h.hands.pass(5 * MIN);
            h.q.settle(true).expect("cool");
        }
        assert!(h.turn(C), "reason: urgent_not_first_after_cooling");
        assert!(!h.turn(B));
    }

    /// §1: the heat as a word (T2 3 is 很熱, `very_hot`) and never a temperature; no guard
    /// running and Windows / Linux are 沒辦法核 and never overheated.
    #[test]
    fn the_heat_is_a_level_and_no_guard_is_cannot_check() {
        let h = here();
        h.hands.heat(HOT);
        h.q.settle(false).expect("read");
        let v = h.q.view().expect("view");
        assert_eq!(v["heat"]["level"], "very_hot", "reason: level_not_a_word");
        assert_eq!(v["heat"]["checked"], "aib_checked");
        let text = v["heat"].to_string();
        for temp in ["max", "avg", "temp", "celsius", "°"] {
            assert!(!text.contains(temp), "reason: temperature_shown {temp}");
        }
        assert_eq!(v["others"], "cannot_check");
        for (read, state) in [
            (HeatRead::NotRunning, "not_running"),
            (HeatRead::Unsupported, "unsupported"),
        ] {
            h.hands.heat(read);
            h.q.settle(false).expect("read");
            let v = h.q.view().expect("view");
            assert_eq!(v["heat"]["state"], state);
            assert_eq!(v["heat"]["checked"], "cannot_check");
            ok(h.seat(A, &join(A, &format!("a-{state}"))));
            assert!(h.turn(A), "reason: no_guard_taken_as_hot {state}");
            ok(h.seat(A, &leave(A, &format!("l-{state}"))));
        }
        let words: Vec<Option<&str>> = (0..=5).map(|p| heat_word(Some(p))).collect();
        let want = [
            Some("normal"),
            Some("warm"),
            Some("hot"),
            Some("very_hot"),
            Some("danger"),
            None,
        ];
        assert_eq!(words, want);
    }

    /// §1 別台: what the AI says of another machine is kept and shown as AI 說的, and does not
    /// move it in the queue.
    #[test]
    fn what_the_ai_says_of_a_machine_is_kept_and_not_judged() {
        let h = here();
        let mut a = join(A, "a");
        a["host"] = json!("pro13");
        ok(h.seat(A, &a));
        let mut b = join(B, "b");
        b["host"] = json!("pro13");
        b["said"] = json!("pro13 剩 178G");
        ok(h.seat(B, &b));
        let v = h.q.view().expect("view");
        let w = &v["queues"][0]["waiting"][0];
        assert_eq!(w["said"]["source"], "ai_said", "reason: said_not_marked");
        assert_eq!(w["said"]["text"], "pro13 剩 178G");
        assert_eq!(w["ahead"], 1, "reason: said_moved_it");
        assert_eq!(v["queues"][0]["of"], "pro13");
    }

    /// afb95 3.4 r2 N (刀 DRS48): a caller with no token reads what an AI said as its length
    /// and SHA-256 only, never the words; the start-up token reads as the page.
    #[test]
    fn no_token_reads_what_an_ai_said_as_a_hash_only() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        let mut b = join(B, "b");
        b["said"] = json!("pro13 剩 178G");
        ok(h.seat(B, &b));
        let who = reader(&Caller::Anonymous);
        let v = h.q.view_as(who.as_deref()).expect("view");
        let said = &v["queues"][0]["waiting"][0]["said"];
        assert!(said.get("text").is_none(), "reason: words_to_no_token");
        assert_eq!(said["len"], "pro13 剩 178G".len());
        assert_eq!(reader(&Caller::StartupToken), None);
    }

    /// 18992 r1 ⑥ (刀 DRS46, DRS47): the seat itself reads its own `said` in words; another
    /// seat its length and SHA-256 only; the page every word.
    #[test]
    fn another_seat_reads_what_an_ai_said_as_a_hash_only() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        let mut b = join(B, "b");
        b["said"] = json!("pro13 剩 178G");
        ok(h.seat(B, &b));
        let other = h.q.view_as(Some(C)).expect("view");
        let w = &other["queues"][0]["waiting"][0];
        assert!(
            w["said"].get("text").is_none(),
            "reason: words_to_another_seat"
        );
        assert_eq!(w["said"]["len"], "pro13 剩 178G".len());
        let sha = crate::dev_flow_api::sha256_hex("pro13 剩 178G");
        assert_eq!(w["said"]["sha256"], sha);
        assert_eq!(w["said"]["source"], "ai_said");
        let own = h.q.view_as(Some(B)).expect("view");
        let own_said = &own["queues"][0]["waiting"][0]["said"];
        assert_eq!(
            own_said["text"], "pro13 剩 178G",
            "reason: own_words_not_shown"
        );
        let page = h.q.view().expect("view");
        let page_said = &page["queues"][0]["waiting"][0]["said"];
        assert_eq!(page_said["text"], "pro13 剩 178G");
    }

    /// aeb5c L1 (刀 DRS4): the seat holding the build place stops → its place goes (a release
    /// written by aibd), the next one gets the turn; back, it is in no queue until it joins.
    #[test]
    fn a_stopped_seat_loses_its_place_and_the_next_gets_the_turn() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        lock(&h.hands.gone).insert(A.to_owned());
        assert!(h.q.settle(false).expect("settle") >= 2);
        assert!(h.turn(B), "reason: next_not_given_the_turn");
        assert!(h.queues().place(A).is_none(), "reason: place_kept");
        assert_eq!(
            h.events("dev_flow.queue.release"),
            1,
            "reason: release_not_recorded"
        );
        lock(&h.hands.gone).clear();
        h.q.settle(false).expect("back");
        assert!(
            h.queues().place(A).is_none(),
            "reason: back_without_joining"
        );
    }

    /// A seat in the main database as an open writes it.
    fn seat_in(store: &Store, id: &str) {
        let seat = aib_store::Seat {
            seat_id: id.to_owned(),
            name: id.to_owned(),
            state: "CREATED".to_owned(),
            revision: 1,
            created_at: AT.to_owned(),
            updated_at: AT.to_owned(),
        };
        let event = NewEvent {
            event_id: format!("ev_{id}"),
            aggregate_type: "seat".to_owned(),
            aggregate_id: id.to_owned(),
            sequence: 1,
            event_type: "seat.created".to_owned(),
            correlation_id: None,
            occurred_at: AT.to_owned(),
            payload: json!({}),
        };
        let made = store.create_seat(seat, event, None, 201, json!({}));
        assert!(made.is_ok(), "reason: seat_not_made {id}");
    }

    /// aeb5c r1 L2 (做法 r3 L1, 刀 DRS38): the seat holding the build place, aibd stopped and
    /// started again, its work span ended interrupted and no token: its place goes and the
    /// next one gets the turn. The one waiting (its wait for the place goes on across the stop)
    /// keeps its place; back at work, a seat is not gone.
    #[test]
    fn after_a_restart_a_holder_whose_work_was_interrupted_lets_the_next_go() {
        let h = here();
        seat_in(&h.store, A);
        seat_in(&h.store, B);
        h.work(A);
        h.work(B);
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        assert!(h.turn(A));
        assert!(!work_interrupted(&h.db, A, task(A)));
        // aibd stops and starts again: the keeper joins the spans it left running
        h.hands.pass(MIN);
        let boot = Arc::new(FakeBoot(Arc::clone(&h.hands)));
        let w = Arc::clone(&h.hands);
        let wall: Wall = Arc::new(move || w.wall.load(Ordering::SeqCst));
        let keeper = Keeper::new(Arc::clone(&h.db), boot, wall, false);
        keeper.start_join(true).expect("join");
        let a_cut = work_interrupted(&h.db, A, task(A));
        let b_cut = work_interrupted(&h.db, B, task(B));
        assert!(a_cut, "reason: not_interrupted");
        assert!(!b_cut, "reason: waiting_one_taken");
        h.hands.real_gone.store(true, Ordering::SeqCst);
        let again = queue_of(&h.db, &h.store, &h.hands, &h.notes, &keeper);
        again.settle(false).expect("settle");
        let kept = h.queues().place(A).is_some();
        assert!(!kept, "reason: holder_kept_the_place");
        assert!(h.turn(B), "reason: next_not_given_the_turn");
        let b_cut = work_interrupted(&h.db, B, task(B));
        assert!(!b_cut, "reason: working_one_gone");
    }

    /// aeb5c r1 M1 (刀 DRS5): a build command heard from a seat with no build place is one
    /// bypass, never refused, keeping its class only: a unique string in the command is in no
    /// bypass row, no event, not in the read and not on the page.
    #[test]
    fn bypass_keeps_no_command_text() {
        let h = here();
        let command = format!("{SECRET}=1 cargo test -p aibd");
        let class = class_of(&command).expect("a build command");
        assert_eq!(class, "cargo_test");
        assert!(h.q.bypass(B, class).expect("bypass"), "reason: no_bypass");
        let rows = h.db.bypasses(10).expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].class, "cargo_test");
        assert!(
            !format!("{rows:?}").contains(SECRET),
            "reason: command_in_row"
        );
        assert_eq!(h.events(BYPASS_EVENT), 1);
        assert!(!h.all_events().contains(SECRET), "reason: command_in_event");
        let v = h.q.view().expect("view");
        assert!(!v.to_string().contains(SECRET), "reason: command_in_read");
        assert_eq!(v["bypass"][0]["class"], "cargo_test");
        let page = include_str!("../../../apps/web/dist/dev-flow.js");
        assert!(
            page.contains("W['bypass_' + b.class]"),
            "reason: page_shows_more"
        );
    }

    /// §2 (刀 DRS6): the seat holding the build place runs cargo: no bypass; a seat of no task
    /// of the flow neither; a command of no build class neither.
    #[test]
    fn a_build_place_holder_running_cargo_is_no_bypass() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        assert!(
            !h.q.bypass(A, "cargo_build").expect("holder"),
            "reason: holder_bypass"
        );
        assert!(
            !h.q.bypass("seat_zz9", "cargo_build").expect("other"),
            "reason: not_flow"
        );
        assert_eq!(class_of("cargo fmt --check"), None);
        assert!(h.db.bypasses(10).expect("rows").is_empty());
    }

    /// §2 the classes: one id a kind of build command, a toolchain and flags skipped.
    #[test]
    fn each_build_command_has_its_class() {
        let cases = [
            ("cargo build --release", Some("cargo_build")),
            ("cd x && cargo +nightly test -q", Some("cargo_test")),
            ("/usr/local/bin/cargo clippy --all", Some("cargo_clippy")),
            ("cargo -q check", Some("cargo_check")),
            ("npm run build", Some("npm_build")),
            ("ssh pro13 'cd w && cargo build'", Some("ssh_cargo")),
            ("npm run test", None),
            ("cargo fmt", None),
            ("echo cargo", None),
            ("ssh pro13 ls", None),
        ];
        for (command, class) in cases {
            assert_eq!(class_of(command), class, "{command}");
        }
    }

    /// §4: a seat waiting 30 minutes is asked once (`dev_flow.ask`, three answers, its time a
    /// wait for the person); 繼續等 → waiting again, asked again 30 minutes later; 換機器 is
    /// kept and says the second version.
    #[test]
    fn thirty_minutes_waiting_asks_once_and_an_answer_waits_thirty_more() {
        let h = here();
        h.work(B);
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        h.hands.pass(29 * MIN);
        h.q.settle(true).expect("29");
        assert_eq!(h.events(ASK), 0, "reason: asked_early");
        h.hands.pass(MIN);
        h.q.settle(true).expect("30");
        h.q.settle(true).expect("again");
        assert_eq!(h.events(ASK), 1, "reason: not_asked_once");
        assert!(h.all_events().contains(ASK_QUEUE));
        assert_eq!(
            h.kinds(B),
            ["work", "wait_resource", "wait"],
            "reason: not_waiting_you"
        );
        let more = json!({
            "type": WAIT_ANSWER, "task": "dfi_b", "word": WAIT_MORE, "idem_key": "w1",
        });
        ok(h.page(&more));
        assert_eq!(
            h.kinds(B),
            ["work", "wait_resource", "wait", "wait_resource"]
        );
        h.hands.pass(30 * MIN);
        h.q.settle(true).expect("60");
        assert_eq!(h.events(ASK), 2, "reason: not_asked_again");
        let other = json!({
            "type": WAIT_ANSWER, "task": "dfi_b", "word": OTHER_HOST, "idem_key": "w2",
        });
        let v = ok(h.page(&other));
        assert_eq!(v["second_version"], true);
        let none = json!({
            "type": WAIT_ANSWER, "task": "dfi_b", "word": CLEAN, "idem_key": "w3",
        });
        assert_eq!(
            code(&h.page(&none)),
            (StatusCode::CONFLICT, "not_asked".into())
        );
    }

    /// About how long a turn takes: the middle of the finished turns, none under three.
    #[test]
    fn a_queue_says_about_how_long_only_after_three_turns() {
        let row = |id: &str, kind: &str, seat: &str, min: i64| QueueRow {
            id: id.into(),
            kind: kind.into(),
            lane: BUILD.into(),
            host: LOCAL_HOST.into(),
            project: "dfp_1".into(),
            task: "dfi_a".into(),
            seat: seat.into(),
            urgent: false,
            said: None,
            word: None,
            wrote_by: AIBD.into(),
            at_ms: min * MIN,
            at: AT.into(),
        };
        let mut rows = vec![
            row("1", Q_TURN, A, 0),
            row("2", Q_LEAVE, A, 10),
            row("3", Q_TURN, B, 10),
            row("4", Q_LEAVE, B, 40),
        ];
        let key = (BUILD.to_owned(), LOCAL_HOST.to_owned());
        assert_eq!(medians(&rows).get(&key), None, "reason: said_under_three");
        rows.push(row("5", Q_TURN, C, 40));
        rows.push(row("6", Q_RELEASE, C, 60));
        assert_eq!(
            medians(&rows).get(&key),
            Some(&20),
            "reason: not_the_middle"
        );
    }

    /// 18992 r1 ③ (刀 DRS45): thousands of rows, a thousand old turns of 100 minutes and then
    /// [`MEDIAN_LAST`] of 5: about how long reads the last ones only.
    #[test]
    fn about_how_long_reads_only_the_last_turns_of_many() {
        let row = |n: usize, kind: &str, min: i64| QueueRow {
            id: format!("{n}"),
            kind: kind.into(),
            lane: BUILD.into(),
            host: LOCAL_HOST.into(),
            project: "dfp_1".into(),
            task: "dfi_a".into(),
            seat: A.into(),
            urgent: false,
            said: None,
            word: None,
            wrote_by: AIBD.into(),
            at_ms: min * MIN,
            at: AT.into(),
        };
        let mut rows = Vec::new();
        let mut at = 0;
        for took in [100; 1000].into_iter().chain([5; MEDIAN_LAST]) {
            rows.push(row(rows.len(), Q_TURN, at));
            at += took;
            rows.push(row(rows.len(), Q_LEAVE, at));
        }
        assert!(rows.len() > 2000);
        let key = (BUILD.to_owned(), LOCAL_HOST.to_owned());
        assert_eq!(
            medians(&rows).get(&key),
            Some(&5),
            "reason: old_turns_counted"
        );
    }

    /// `seat`'s folder under `<data>/seat-work`, with `target/a/b.bin` and
    /// `node_modules/.cache/c`, kept as its folder; its real path (a program shows that).
    fn folder(h: &Here, seat: &str) -> PathBuf {
        let f = h.hands.work_root.join(format!("wt-{seat}"));
        let (t, c) = (f.join("target/a"), f.join("node_modules/.cache"));
        std::fs::create_dir_all(&t).expect("target");
        std::fs::write(t.join("b.bin"), [7u8; 64]).expect("bin");
        std::fs::create_dir_all(&c).expect("cache");
        std::fs::write(c.join("c"), b"cc").expect("c");
        let cwd = f.to_string_lossy().into_owned();
        lock(&h.hands.folders).insert(seat.to_owned(), cwd);
        f.canonicalize().expect("real path")
    }

    fn clean_list(seat: &str, k: &str) -> Value {
        json!({ "type": CLEAN_LIST, "seat_id": seat, "idem_key": k })
    }

    fn clean_confirm(list: &Value, k: &str) -> Value {
        json!({ "type": CLEAN_CONFIRM, "list_id": list["list_id"], "idem_key": k })
    }

    fn there(p: &std::path::Path) -> bool {
        std::fs::symlink_metadata(p).is_ok()
    }

    /// 3.4.4 tests 4-5: the list deletes nothing; the confirm cleans the two names, keeps
    /// each in `cleanups` and leaves the rest of the folder; the same key again is the first
    /// answer, another key on the same list is 409 `list_used`.
    #[test]
    fn nothing_goes_before_the_confirm_and_the_confirm_cleans_once() {
        let h = here();
        let f = folder(&h, A);
        let list = ok(h.page(&clean_list(A, "l1")));
        let names: Vec<&str> = NAMES.to_vec();
        let listed = list["entries"].as_array().expect("entries");
        assert_eq!(listed.len(), names.len());
        assert!(there(&f.join("target/a/b.bin")));
        assert!(there(&f.join("node_modules/.cache")));
        let done = ok(h.page(&clean_confirm(&list, "c1")));
        assert!(!there(&f.join("target")));
        assert!(!there(&f.join("node_modules/.cache")));
        assert!(there(&f.join("node_modules")));
        assert!(done["freed_bytes"].as_u64().unwrap_or(0) >= 64);
        let id = list["list_id"].as_str().unwrap_or_default();
        let kept = h.db.cleanups_of(id).expect("cleanups");
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().all(|c| c.result == CLEANED && c.seat == A));
        assert_eq!(ok(h.page(&clean_confirm(&list, "c1"))), done);
        let again = h.page(&clean_confirm(&list, "c2"));
        assert_eq!(code(&again), (StatusCode::CONFLICT, "list_used".to_owned()));
    }

    /// aeb5c r1 N4 (§4 清完接上, 刀 DRS39): a confirm that freed space has the space wait look
    /// again at once (3.4.0 then moves the waiting task on when there is room:
    /// `dev_flow_resource`'s a_wake_with_room_again_moves_the_task_on); a list that freed
    /// nothing (everything busy) does not.
    #[test]
    fn a_confirm_that_frees_space_has_the_space_wait_look_again() {
        let h = here();
        folder(&h, A);
        let looked = || h.hands.looked_again.load(Ordering::SeqCst);
        let list = ok(h.page(&clean_list(A, "l1")));
        *lock(&h.hands.procs) = None;
        let before = looked();
        ok(h.page(&clean_confirm(&list, "c1")));
        assert_eq!(looked(), before, "reason: looked_again_for_nothing");
        *lock(&h.hands.procs) = Some(Vec::new());
        let list = ok(h.page(&clean_list(A, "l2")));
        let done = ok(h.page(&clean_confirm(&list, "c2")));
        assert!(done["freed_bytes"].as_u64().unwrap_or(0) > 0);
        assert_eq!(looked(), before + 1, "reason: space_wait_not_told");
    }

    /// Knife seat_cleaned: a seat's token asking the list or the confirm is 403, and nothing
    /// is deleted.
    #[test]
    fn seat_cleaned() {
        let h = here();
        let f = folder(&h, A);
        let list = ok(h.page(&clean_list(A, "l1")));
        let by_seat = h.seat(A, &clean_confirm(&list, "c1"));
        assert_eq!(
            code(&by_seat),
            (StatusCode::FORBIDDEN, "page_only".to_owned())
        );
        let listed = h.seat(A, &clean_list(A, "l2"));
        assert_eq!(
            code(&listed),
            (StatusCode::FORBIDDEN, "page_only".to_owned())
        );
        assert!(there(&f.join("target/a/b.bin")));
    }

    // DAC-13 (FLOW 6.3 §2): the after-merge list, its restore and its confirm are the page's;
    // a seat's token is 403 and nothing is listed or moved
    #[test]
    fn the_after_merge_acts_are_the_pages_only() {
        let h = here();
        let list = json!({ "type": AFTERCLEAN_LIST, "item": "i1", "idem_key": "a1" });
        let back = json!({ "type": AFTERCLEAN_RESTORE, "id": "dfaf_1", "idem_key": "a2" });
        let confirm = json!({ "type": CLEAN_CONFIRM, "list_id": "dfal_1", "idem_key": "a3" });
        for body in [&list, &back, &confirm] {
            let got = h.seat(A, body);
            assert_eq!(
                code(&got),
                (StatusCode::FORBIDDEN, "page_only".to_owned()),
                "reason: a_seat_cleans {body}"
            );
        }
        assert!(h.db.after_marks().expect("marks").is_empty());
    }

    /// Knife workdir_swapped (the act): the folder moved away after the list and another put
    /// in its place: 409 `workdir_changed`, nothing deleted in either.
    #[test]
    fn a_folder_swapped_after_the_list_is_refused() {
        let h = here();
        let f = folder(&h, A);
        let list = ok(h.page(&clean_list(A, "l1")));
        let moved = h.hands.work_root.join("moved");
        std::fs::rename(&f, &moved).expect("move");
        std::fs::create_dir_all(f.join("target")).expect("another");
        let got = h.page(&clean_confirm(&list, "c1"));
        assert_eq!(
            code(&got),
            (StatusCode::CONFLICT, "workdir_changed".to_owned())
        );
        assert!(there(&f.join("target")));
        assert!(there(&moved.join("target/a/b.bin")));
    }

    /// Knife cleaned_busy: a program showing a path under the folder at the confirm, or the
    /// programs not read: every entry `busy`, nothing deleted.
    #[test]
    fn cleaned_busy() {
        let h = here();
        let f = folder(&h, A);
        let list = ok(h.page(&clean_list(A, "l1")));
        *lock(&h.hands.procs) = Some(vec![f.join("target/debug/aibd")]);
        let done = ok(h.page(&clean_confirm(&list, "c1")));
        let results = done["entries"].as_array().expect("entries");
        assert!(results.iter().all(|e| e["result"] == BUSY));
        assert!(there(&f.join("target/a/b.bin")));
        let list = ok(h.page(&clean_list(A, "l2")));
        *lock(&h.hands.procs) = None;
        let done = ok(h.page(&clean_confirm(&list, "c2")));
        let results = done["entries"].as_array().expect("entries");
        assert!(results.iter().all(|e| e["result"] == BUSY));
        assert!(there(&f.join("node_modules/.cache/c")));
    }

    /// The act side of cleaned_outside: a seat's folder outside `<data>/seat-work` is never
    /// listed (409 `workdir_refused`); a seat named on no task is 403 `not_named`.
    #[test]
    fn a_folder_not_a_work_seat_own_is_not_listed() {
        let h = here();
        let outside = h.hands.work_root.with_file_name("elsewhere");
        let t = outside.join("target");
        std::fs::create_dir_all(&t).expect("outside");
        let cwd = outside.to_string_lossy().into_owned();
        lock(&h.hands.folders).insert(A.to_owned(), cwd);
        let got = h.page(&clean_list(A, "l1"));
        assert_eq!(
            code(&got),
            (StatusCode::CONFLICT, "workdir_refused".to_owned())
        );
        let got = h.page(&clean_list("seat_zz9", "l2"));
        assert_eq!(code(&got), (StatusCode::FORBIDDEN, "not_named".to_owned()));
        assert!(there(&outside.join("target")));
    }

    /// afb95 r1 L1: the clean saying `not_yet_windows_verified` (Windows) is 501 with that
    /// code, nothing is deleted and no cleanup is kept, so nothing reads as cleaned.
    #[test]
    fn a_clean_not_yet_verified_keeps_nothing() {
        let h = here();
        let f = folder(&h, A);
        let list = ok(h.page(&clean_list(A, "l1")));
        h.hands.windows.store(true, Ordering::SeqCst);
        let got = h.page(&clean_confirm(&list, "c1"));
        let want = (StatusCode::NOT_IMPLEMENTED, NOT_YET_WINDOWS.to_owned());
        assert_eq!(code(&got), want, "reason: not_refused");
        let id = list["list_id"].as_str().unwrap_or_default();
        let kept = h.db.cleanups_of(id).expect("cleanups");
        assert!(kept.is_empty(), "reason: kept_as_done");
        assert!(there(&f.join("target/a/b.bin")));
    }

    /// A list is confirmed within 10 minutes (afb95 r2 N2): later is 409 `list_expired`.
    #[test]
    fn a_list_older_than_ten_minutes_is_refused() {
        let h = here();
        let f = folder(&h, A);
        let list = ok(h.page(&clean_list(A, "l1")));
        h.hands.pass(11 * MIN);
        let got = h.page(&clean_confirm(&list, "c1"));
        assert_eq!(
            code(&got),
            (StatusCode::CONFLICT, "list_expired".to_owned())
        );
        assert!(there(&f.join("target/a/b.bin")));
    }

    /// The page (R2, R15, R16, R23): 卡在資源上 reads the route on the stream's queue events and
    /// `dev_flow.ask` only, never on a timer; it sends each page act by its name; the heat is
    /// a word; an AI is named by its task.
    #[test]
    fn the_page_reads_the_resources_on_events_and_sends_the_page_acts() {
        let js = include_str!("../../../apps/web/dist/dev-flow.js");
        let from = js.find("  // ── 卡在資源上(").expect("reason: block_moved");
        let to = js
            .find("  // ── 卡在資源上完 ──")
            .expect("reason: block_moved");
        let block = &js[from..to];
        assert!(block.contains("call('GET', '/api/v1/dev-flow/resources')"));
        let ev = format!("const EV_QUEUE = '{EVENT_PREFIX}';");
        assert!(block.contains(&ev), "reason: event_name_differs");
        let on_event = js.contains("if (resEvent(blk)) pokeRes();");
        assert!(on_event, "reason: not_on_events");
        for poll in ["setInterval", "Date.now()", "window.confirm"] {
            assert!(!js.contains(poll), "reason: page_polls_or_confirms {poll}");
        }
        for act in PAGE_ACTS {
            let sent = format!("type: '{act}'");
            assert!(block.contains(&sent), "reason: act_not_sent {act}");
        }
        for level in ["normal", "warm", "hot", "very_hot", "danger"] {
            let word = format!("{level}: 'h_{level}'");
            let drawn = block.contains(&word);
            assert!(drawn, "reason: heat_level_not_a_word {level}");
        }
        let named = block.contains("aiName(b.seat_id)") && block.contains("aiName(c.seat)");
        assert!(named, "reason: seat_id_shown");
    }

    /// `crates/aibd/docs/dev-flow-api.md` is the contract: each `queue act` and `queue field` it lists is
    /// one this module takes.
    #[test]
    fn every_queue_act_and_field_in_the_doc_exists() {
        let doc = include_str!("../docs/dev-flow-api.md");
        let (mut acts, mut fields) = (0, 0);
        for span in doc.split('`').skip(1).step_by(2) {
            if let Some(a) = span.strip_prefix("queue act ") {
                assert!(QueueAct::ALL.iter().any(|x| x.name() == a), "{a}");
                acts += 1;
            } else if let Some(f) = span.strip_prefix("queue field ") {
                let (a, name) = f.split_once('.').expect("act.name");
                let act = QueueAct::ALL.into_iter().find(|x| x.name() == a);
                let act = act.unwrap_or_else(|| panic!("reason: doc_field_of_no_act {f}"));
                let takes = match act {
                    QueueAct::Join => JOIN_TAKES,
                    QueueAct::Leave => LEAVE_TAKES,
                    QueueAct::Urgent => URGENT_TAKES,
                    QueueAct::CoordinatorsSet => COORDINATORS_TAKES,
                    QueueAct::WaitAnswer => WAIT_ANSWER_TAKES,
                    QueueAct::CleanList => CLEAN_LIST_TAKES,
                    QueueAct::CleanConfirm => CLEAN_CONFIRM_TAKES,
                    QueueAct::LetGo => LET_GO_TAKES,
                    QueueAct::AfterList => crate::dev_flow_afterclean::LIST_TAKES,
                    QueueAct::AfterRestore => crate::dev_flow_afterclean::RESTORE_TAKES,
                };
                assert!(
                    takes.split(", ").any(|t| t == name),
                    "reason: doc_field_missing {f}"
                );
                fields += 1;
            }
        }
        assert!(acts >= 8 && fields >= 23, "reason: doc_not_read");
        assert!(crate::guard::ROUTES.contains(&crate::guard::DEV_FLOW_RESOURCES));
    }

    // ---- 3.4.5 持輪過久 (做法 r2 §7; 刀 knives-dev-flow-held-9ad07.sh, DHL) ----

    /// §7-1 (aeb5c r1 L1, N1; 18992 r1 L1, N1, r2 N1): A waits 20 minutes behind C before its
    /// turn, B waits behind A. Held 29 minutes (49 since A joined): nothing; 30: one held_long,
    /// its id the turn's (one [`id_ok`] takes), written by aibd, and one note to each of the two
    /// coordinators (the stand-in sends a key once, as `flow_send`). Looked at again, and aibd
    /// started again: nothing more.
    #[test]
    fn a_turn_held_30_minutes_with_someone_waiting_tells_each_coordinator_once() {
        let h = here();
        h.coordinators(&[C, D], "k1");
        ok(h.seat(C, &join(C, "c")));
        ok(h.seat(A, &join(A, "a")));
        h.hands.pass(20 * MIN);
        ok(h.seat(C, &leave(C, "c2")));
        assert!(h.turn(A));
        ok(h.seat(B, &join(B, "b")));
        h.hands.pass(29 * MIN);
        h.q.settle(true).expect("29");
        assert!(h.held_rows().is_empty(), "reason: told_before_30");
        assert_eq!(h.notes_with(HELD_KEY_PREFIX), 0, "reason: told_before_30");
        h.hands.pass(MIN);
        h.q.settle(true).expect("30");
        let held = h.held_rows();
        assert_eq!(held.len(), 1, "reason: not_held_long_at_30");
        let turn = h.turn_row(A);
        assert_eq!(held[0].id, held_id(&turn), "reason: held_id_not_the_turn");
        assert!(id_ok(&held[0].id), "reason: held_id_not_an_id");
        assert_eq!(
            (held[0].seat.as_str(), held[0].wrote_by.as_str()),
            (A, AIBD)
        );
        let to_c = h.notes_to(C, HELD_KEY_PREFIX);
        let to_d = h.notes_to(D, HELD_KEY_PREFIX);
        assert_eq!(
            (to_c, to_d),
            (1, 1),
            "reason: each_coordinator_not_told_once"
        );
        assert_eq!(h.events("dev_flow.queue.held_long"), 1);
        h.hands.pass(MIN);
        h.q.settle(true).expect("again");
        let again = queue_of(&h.db, &h.store, &h.hands, &h.notes, &h.keeper);
        again.settle(true).expect("restart");
        assert_eq!(h.held_rows().len(), 1, "reason: held_long_twice");
        assert_eq!(h.notes_with(HELD_KEY_PREFIX), 2, "reason: told_twice");
    }

    /// §7-2: held two hours with nobody waiting, nothing; B joins, and the join's own look tells.
    #[test]
    fn nobody_waiting_tells_nobody_until_someone_joins() {
        let h = here();
        h.coordinators(&[D], "k1");
        ok(h.seat(A, &join(A, "a")));
        h.hands.pass(120 * MIN);
        h.q.settle(true).expect("2h");
        assert!(h.held_rows().is_empty(), "reason: told_with_nobody_waiting");
        assert_eq!(
            h.notes_with(HELD_KEY_PREFIX),
            0,
            "reason: told_with_nobody_waiting"
        );
        ok(h.seat(B, &join(B, "b")));
        assert_eq!(h.held_rows().len(), 1, "reason: join_did_not_tell");
        assert_eq!(h.notes_to(D, HELD_KEY_PREFIX), 1);
    }

    /// §7-3 (18992 r1 N4): three turns of 40 minutes: the line is 80 (twice the median), not 30:
    /// 79 nothing, 80 told.
    #[test]
    fn the_line_is_twice_the_median_when_that_is_longer() {
        let h = here();
        h.coordinators(&[D], "k1");
        for k in ["1", "2", "3"] {
            ok(h.seat(A, &join(A, &format!("a{k}"))));
            h.hands.pass(40 * MIN);
            ok(h.seat(A, &leave(A, &format!("l{k}"))));
        }
        let key = (BUILD.to_owned(), LOCAL_HOST.to_owned());
        let mins = medians(&h.db.queue_events().expect("rows"));
        assert_eq!(mins.get(&key), Some(&40));
        ok(h.seat(A, &join(A, "a4")));
        ok(h.seat(B, &join(B, "b")));
        h.hands.pass(79 * MIN);
        h.q.settle(true).expect("79");
        assert!(h.held_rows().is_empty(), "reason: median_not_read");
        h.hands.pass(MIN);
        h.q.settle(true).expect("80");
        assert_eq!(
            h.held_rows().len(),
            1,
            "reason: not_told_at_twice_the_median"
        );
        assert_eq!(held_after(None), 30 * MIN);
        assert_eq!(held_after(Some(10)), 30 * MIN, "reason: under_the_least");
    }

    /// §7-4 (5b560 D1-A): no coordinator: nobody is told and the person is not asked; the read
    /// marks the holder held long with its held_long's id.
    #[test]
    fn no_coordinator_tells_nobody_and_asks_nobody() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        h.hands.pass(5 * MIN);
        ok(h.seat(B, &join(B, "b")));
        h.hands.pass(25 * MIN);
        h.q.settle(true).expect("30");
        let held = h.held_rows();
        assert_eq!(held.len(), 1, "reason: not_marked");
        assert_eq!(
            h.notes_with(HELD_KEY_PREFIX),
            0,
            "reason: told_with_no_list"
        );
        assert_eq!(h.asks_for(task(A)), 0, "reason: person_asked");
        assert_eq!(h.events(ASK), 0, "reason: person_asked");
        let v = h.q.view().expect("view");
        let holder = &v["queues"][0]["holder"];
        assert_eq!(holder["held_long"], true, "reason: page_not_marked");
        assert_eq!(holder["held_id"], json!(held[0].id), "reason: no_held_id");
        assert_eq!(holder["held_min"], 30);
    }

    /// §7-5 (afb95 r1 L1, N1; aeb5c r1 L3): a seat not on the list is 403; the coordinator lets
    /// A's turn go: B gets it, A is told and not stopped (no stop, its spans as they were),
    /// `dev_flow.queue.let_go` carries the six fields and who, the read says who; sent again,
    /// 409 `not_holding_now`.
    #[test]
    fn a_coordinator_lets_a_held_turn_go() {
        let h = here();
        h.coordinators(&[D], "k1");
        h.work(A);
        let held = h.held_a();
        let kinds = h.kinds(A);
        let by_c = h.seat(C, &let_go(&held, "c1"));
        assert_eq!(
            code(&by_c),
            (StatusCode::FORBIDDEN, NOT_COORDINATOR.into()),
            "reason: other_seat_let_go"
        );
        assert!(h.turn(A), "reason: other_seat_let_go");
        let v = ok(h.seat(D, &let_go(&held, "d1")));
        assert_eq!(v["by"], D);
        assert!(h.turn(B), "reason: next_not_given_the_turn");
        assert!(h.queues().place(A).is_none(), "reason: place_kept");
        assert_eq!(h.notes_to(A, LETGO_KEY_PREFIX), 1, "reason: seat_not_told");
        assert!(!stopped().contains(A), "reason: let_go_stopped_the_seat");
        assert_eq!(h.kinds(A), kinds, "reason: work_touched");
        assert_eq!(h.notes_to(A, "dev-flow:queue-stop:"), 0);
        let ev = h.payloads(QUEUE_LET_GO);
        assert_eq!(ev.len(), 1, "reason: no_let_go_event");
        let keys: BTreeSet<&str> = ev[0]
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        let six = ["by", "held_min", "held_seat", "host", "lane", "task"];
        assert_eq!(keys, BTreeSet::from(six), "reason: let_go_event_fields");
        assert_eq!((&ev[0]["by"], &ev[0]["held_seat"]), (&json!(D), &json!(A)));
        assert_eq!(
            (&ev[0]["held_min"], &ev[0]["task"]),
            (&json!(30), &json!(task(A)))
        );
        let read = h.q.view().expect("view");
        assert_eq!(read["let_go"][0]["by"], D, "reason: read_without_by");
        assert_eq!(read["let_go"][0]["seat_id"], A);
        let again = h.seat(D, &let_go(&held, "d2"));
        assert_eq!(
            code(&again),
            (StatusCode::CONFLICT, NOT_HOLDING_NOW.into()),
            "reason: let_go_twice"
        );
    }

    /// §7-5 (afb95 r1 N1): `held` must name a held_long aibd wrote: a turn's own row is 409
    /// `not_held_long`, and so is a held_long another wrote (put in the file by hand here, as
    /// nothing else writes one); no such row either.
    #[test]
    fn let_go_takes_only_a_held_long_aibd_wrote() {
        let h = here();
        h.coordinators(&[D], "k1");
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        let turn = h.turn_row(A);
        let by_turn = h.seat(D, &let_go(&turn, "d1"));
        assert_eq!(
            code(&by_turn),
            (StatusCode::CONFLICT, NOT_HELD_LONG.into()),
            "reason: kind_not_checked"
        );
        let rows = h.db.queue_events().expect("rows");
        let last = rows.last().map(|r| r.id.clone());
        let p = h.queues().place(A).cloned().expect("a");
        let mut forged = h.q.row(&p, Q_HELD_LONG, D).expect("row");
        forged.id = held_id(&turn);
        let put = h.db.add_queue_events(vec![forged.clone()], last);
        assert!(put.expect("forged"));
        let marked = h.queues().place(A).and_then(|p| p.held.clone());
        assert_eq!(marked, Some(forged.id.clone()));
        let by_forged = h.seat(D, &let_go(&forged.id, "d2"));
        assert_eq!(
            code(&by_forged),
            (StatusCode::CONFLICT, NOT_HELD_LONG.into()),
            "reason: wrote_by_not_checked"
        );
        assert!(h.turn(A), "reason: wrote_by_not_checked");
        let none = h.page(&let_go("dfq_held_0011", "p1"));
        assert_eq!(code(&none), (StatusCode::CONFLICT, NOT_HELD_LONG.into()));
    }

    /// §7-5 (aeb5c r1 L3): the turn `held` names is over: A left and joined again (it waits, a
    /// new place), or the seat stopped and its place went: 409 `not_holding_now`, nothing let go.
    #[test]
    fn a_let_go_of_a_turn_no_longer_held_is_refused() {
        let h = here();
        h.coordinators(&[D], "k1");
        let held = h.held_a();
        ok(h.seat(A, &leave(A, "a2")));
        assert!(h.turn(B));
        ok(h.seat(A, &join(A, "a3")));
        let later = h.seat(D, &let_go(&held, "d1"));
        assert_eq!(
            code(&later),
            (StatusCode::CONFLICT, NOT_HOLDING_NOW.into()),
            "reason: same_turn_not_checked"
        );
        assert!(
            h.queues().place(A).is_some(),
            "reason: same_turn_not_checked"
        );
        assert!(h.turn(B));
        h.hands.pass(30 * MIN);
        h.q.settle(true).expect("b 30");
        let qs = h.queues();
        let held_b = qs.place(B).and_then(|p| p.held.clone()).expect("b held");
        lock(&h.hands.gone).insert(B.to_owned());
        h.q.settle(false).expect("b gone");
        assert!(h.queues().place(B).is_none());
        let gone = h.seat(D, &let_go(&held_b, "d2"));
        assert_eq!(code(&gone), (StatusCode::CONFLICT, NOT_HOLDING_NOW.into()));
        assert!(
            h.payloads(QUEUE_LET_GO).is_empty(),
            "reason: let_go_written"
        );
    }

    /// §7-6: the page lets a held turn go the same way; who is `page`, and the seat is told the
    /// person did.
    #[test]
    fn the_page_lets_a_held_turn_go() {
        let h = here();
        let held = h.held_a();
        let v = ok(h.page(&let_go(&held, "p1")));
        assert_eq!(v["by"], "page");
        assert!(h.turn(B), "reason: page_let_go_refused");
        let ev = h.payloads(QUEUE_LET_GO);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0]["by"], "page");
        let told = h.texts_to(A, LETGO_KEY_PREFIX);
        assert_eq!(told.len(), 1);
        assert!(told[0].contains("本人(頁面)"), "reason: seat_not_told_who");
    }

    /// §7-7 (R32; afb95 r1 N3): the note is ids and numbers only (a task named with a string no
    /// note may carry is told by its id) and leaves the choice: 或繼續等.
    #[test]
    fn the_held_note_is_ids_and_numbers_only() {
        let h = here();
        h.coordinators(&[D], "k1");
        let it = NewItem {
            id: "dfi_e".to_owned(),
            project: "dfp_1".to_owned(),
            parent: None,
            name: SECRET.to_owned(),
            how_to_test: "open it".to_owned(),
            est_min: None,
        };
        let added = h.db.add_item(it, key("dfi_e"), |_| None, |_| String::new());
        assert!(matches!(added.expect("item"), Wrote::New(_)));
        let r = NewRole {
            id: "dfr_dfi_e".to_owned(),
            item: "dfi_e".to_owned(),
            role: Role::Write,
            seat: A.to_owned(),
            active: true,
            set_by: PAGE.to_owned(),
            at: AT.to_owned(),
        };
        let named = h.db.assign(r, key("r-dfi_e"), |_| None, |_| String::new());
        assert!(matches!(named.expect("role"), Wrote::New(_)));
        let mut mine = join(A, "a");
        mine["task"] = json!("dfi_e");
        ok(h.seat(A, &mine));
        ok(h.seat(B, &join(B, "b")));
        h.hands.pass(30 * MIN);
        h.q.settle(true).expect("30");
        let held = h.held_rows();
        assert_eq!(held.len(), 1);
        let told = h.texts_to(D, HELD_KEY_PREFIX);
        assert_eq!(told.len(), 1);
        assert!(
            !told[0].contains(SECRET),
            "reason: note_carries_the_task_name"
        );
        let want = format!(
            "build 隊(機器 local)的輪由 seat_a1 持了 30 分(任務 dfi_e),有 1 席在等。\
             可以放掉(dev_flow_queue_let_go,held={}),或繼續等。",
            held[0].id
        );
        assert_eq!(told[0], want, "reason: note_not_ids_and_numbers");
        assert!(
            !h.all_events().contains(SECRET),
            "reason: event_carries_the_task_name"
        );
    }

    /// §7-8 (18992 r1 L3): overheated, a turn past its line with someone waiting is not told
    /// of, and the timer does not wake for it (B's 30-minute ask is the next).
    #[test]
    fn an_overheated_queue_tells_nobody_and_wakes_nobody() {
        let h = here();
        h.coordinators(&[D], "k1");
        ok(h.seat(A, &join(A, "a")));
        h.hands.pass(5 * MIN);
        ok(h.seat(B, &join(B, "b")));
        h.hands.heat(HOT);
        h.hands.pass(26 * MIN);
        h.q.settle(true).expect("hot");
        assert!(h.held_rows().is_empty(), "reason: told_while_hot");
        assert_eq!(h.notes_with(HELD_KEY_PREFIX), 0, "reason: told_while_hot");
        assert_eq!(h.q.due(), Some(T0 + 35 * MIN), "reason: due_held_while_hot");
    }

    /// §7-9: the holder asked to stop for an urgent task is told of all the same.
    #[test]
    fn a_holder_asked_to_stop_is_told_of_all_the_same() {
        let h = here();
        h.coordinators(&[D], "k1");
        ok(h.seat(A, &join(A, "a")));
        ok(h.seat(B, &join(B, "b")));
        ok(h.seat(C, &join(C, "c")));
        ok(h.page(&urgent("dfi_c", "u1")));
        assert!(h.queues().place(A).is_some_and(|p| p.stop_asked));
        h.hands.pass(30 * MIN);
        h.q.settle(true).expect("30");
        assert_eq!(h.held_rows().len(), 1, "reason: stop_asked_not_told");
        assert_eq!(h.notes_to(D, HELD_KEY_PREFIX), 1);
    }

    /// §7-10: the holder on the list is not told of itself, the others are; the holder alone
    /// on it, nobody is, and the page marks it.
    #[test]
    fn a_holder_on_the_list_is_not_told_of_itself() {
        let h = here();
        h.coordinators(&[A, D], "k1");
        let _ = h.held_a();
        assert_eq!(h.notes_to(A, HELD_KEY_PREFIX), 0, "reason: holder_told");
        assert_eq!(h.notes_to(D, HELD_KEY_PREFIX), 1);
        let h = here();
        h.coordinators(&[A], "k1");
        let held = h.held_a();
        assert_eq!(h.notes_with(HELD_KEY_PREFIX), 0, "reason: holder_told");
        let v = h.q.view().expect("view");
        assert_eq!(v["queues"][0]["holder"]["held_id"], json!(held));
    }

    /// §7-11 (aeb5c r1 L3): A leaves, B gets the turn and holds it 30 minutes with C waiting: told
    /// again, under another held_long (B's turn's).
    #[test]
    fn the_next_turn_held_long_is_told_again() {
        let h = here();
        h.coordinators(&[D], "k1");
        let first = h.held_a();
        ok(h.seat(C, &join(C, "c")));
        ok(h.seat(A, &leave(A, "a2")));
        assert!(h.turn(B));
        h.hands.pass(30 * MIN);
        h.q.settle(true).expect("b 30");
        let held = h.held_rows();
        assert_eq!(held.len(), 2, "reason: next_turn_not_told");
        assert_ne!(held[1].id, first);
        assert_eq!(held[1].id, held_id(&h.turn_row(B)));
        assert_eq!(
            h.notes_to(D, HELD_KEY_PREFIX),
            2,
            "reason: next_turn_not_told"
        );
    }

    /// §7-12 (18992 r1 N2): A's merge turn holds the machine's build queue, where B waits (its
    /// merge queue has nobody): told once, at twice the merge queue's own median (three merges of
    /// 40 minutes: 80), not at 30.
    #[test]
    fn a_merge_turn_counts_the_build_queue_and_its_own_median() {
        let h = here();
        h.coordinators(&[D], "k1");
        let merge = |body: Value| {
            let mut b = body;
            b["lane"] = json!(MERGE);
            b
        };
        for k in ["1", "2", "3"] {
            ok(h.seat(C, &merge(join(C, &format!("c{k}")))));
            h.hands.pass(40 * MIN);
            ok(h.seat(C, &merge(leave(C, &format!("l{k}")))));
        }
        ok(h.seat(A, &merge(join(A, "a"))));
        assert!(h.turn(A));
        ok(h.seat(B, &join(B, "b")));
        assert!(!h.turn(B));
        h.hands.pass(30 * MIN);
        h.q.settle(true).expect("30");
        assert!(h.held_rows().is_empty(), "reason: build_median_used");
        h.hands.pass(49 * MIN);
        h.q.settle(true).expect("79");
        assert!(h.held_rows().is_empty(), "reason: build_median_used");
        h.hands.pass(MIN);
        h.q.settle(true).expect("80");
        assert_eq!(
            h.held_rows().len(),
            1,
            "reason: merge_not_told_of_build_waiting"
        );
        assert_eq!(h.notes_to(D, HELD_KEY_PREFIX), 1);
    }

    /// §7-13 (18992 r1 L2): the held_long written and its notes lost (aibd stopped before they
    /// went): aibd started again does not tell it by looking, its start does (each key once),
    /// and the plugin switched on again tells nobody twice; the turn over, nothing. Both places
    /// call it.
    #[test]
    fn a_held_note_a_stop_lost_is_sent_at_start_and_on_switch_on_once() {
        let h = here();
        h.coordinators(&[C, D], "k1");
        h.notes.1.store(true, Ordering::SeqCst);
        let held = h.held_a();
        h.notes.1.store(false, Ordering::SeqCst);
        assert_eq!(h.notes_with(HELD_KEY_PREFIX), 0);
        let again = queue_of(&h.db, &h.store, &h.hands, &h.notes, &h.keeper);
        again.settle(true).expect("restart");
        assert_eq!(h.held_rows().len(), 1, "reason: held_long_twice");
        assert_eq!(again.held_again(), 1, "reason: lost_note_not_sent_again");
        let to_c = h.notes_to(C, HELD_KEY_PREFIX);
        let to_d = h.notes_to(D, HELD_KEY_PREFIX);
        assert_eq!((to_c, to_d), (1, 1), "reason: lost_note_not_sent_again");
        let key = format!("{HELD_KEY_PREFIX}{held}:{D}");
        assert_eq!(h.notes.sent_to(&key).as_deref(), Some(D));
        again.held_again();
        assert_eq!(h.notes_with(HELD_KEY_PREFIX), 2, "reason: told_twice");
        ok(h.seat(A, &leave(A, "a2")));
        assert_eq!(again.held_again(), 0, "reason: over_turn_told");
        let src = include_str!("dev_flow_resume.rs");
        let at = &src[src.find("pub async fn at_start(").expect("at_start")..];
        let at = &at[..at.find("\n}\n").expect("end")];
        assert!(
            at.contains("q.held_again()"),
            "reason: start_tells_nobody_again"
        );
        let src = include_str!("dev_flow_steps.rs");
        let on = &src[src.find("pub fn switched_on(").expect("switched_on")..];
        let on = &on[..on.find("\n}\n").expect("end")];
        assert!(
            on.contains("q.held_again();"),
            "reason: switch_on_tells_nobody_again"
        );
    }

    /// §7-14 (aeb5c r2 N2): a coordinator that stopped is skipped (the others told), and not
    /// told later when it is back.
    #[test]
    fn a_stopped_coordinator_is_skipped_and_not_retried() {
        let h = here();
        h.coordinators(&[C, D], "k1");
        lock(&h.hands.gone).insert(C.to_owned());
        let _ = h.held_a();
        assert_eq!(
            h.notes_to(C, HELD_KEY_PREFIX),
            0,
            "reason: stopped_seat_told"
        );
        assert_eq!(h.notes_to(D, HELD_KEY_PREFIX), 1, "reason: others_not_told");
        lock(&h.hands.gone).clear();
        h.hands.pass(MIN);
        h.q.settle(true).expect("back");
        assert_eq!(h.notes_to(C, HELD_KEY_PREFIX), 0, "reason: retried");
    }

    /// §7-15 (18992 r1 N3b): a turn let go is not one of the finished turns about how long
    /// counts: two left and one let go are fewer than three.
    #[test]
    fn a_turn_let_go_is_not_in_the_median() {
        let row = |id: &str, kind: &str, seat: &str, min: i64| QueueRow {
            id: id.into(),
            kind: kind.into(),
            lane: BUILD.into(),
            host: LOCAL_HOST.into(),
            project: "dfp_1".into(),
            task: "dfi_a".into(),
            seat: seat.into(),
            urgent: false,
            said: None,
            word: None,
            wrote_by: AIBD.into(),
            at_ms: min * MIN,
            at: AT.into(),
        };
        let mut rows = vec![
            row("1", Q_TURN, A, 0),
            row("2", Q_LET_GO, A, 200),
            row("3", Q_TURN, B, 200),
            row("4", Q_LEAVE, B, 210),
            row("5", Q_TURN, C, 210),
            row("6", Q_LEAVE, C, 220),
        ];
        let key = (BUILD.to_owned(), LOCAL_HOST.to_owned());
        assert_eq!(medians(&rows).get(&key), None, "reason: let_go_counted");
        // and A, joining again later, leaving while it waits, is no turn of 200 minutes
        rows.push(row("7", Q_JOIN, A, 230));
        rows.push(row("8", Q_LEAVE, A, 231));
        assert_eq!(medians(&rows).get(&key), None, "reason: let_go_counted");
    }

    /// §7-16 (aeb5c r1 L4; 18992 r1 L3): the timer's due: nobody waiting, no held line; someone
    /// waiting, the turn's start plus the line; told, no more (the 30-minute ask is next).
    #[test]
    fn due_wakes_at_the_held_line_only_while_someone_waits() {
        let h = here();
        ok(h.seat(A, &join(A, "a")));
        assert_eq!(h.q.due(), None, "reason: due_with_nobody_waiting");
        h.hands.pass(5 * MIN);
        ok(h.seat(B, &join(B, "b")));
        assert_eq!(
            h.q.due(),
            Some(T0 + 30 * MIN),
            "reason: due_not_the_held_line"
        );
        h.hands.pass(25 * MIN);
        h.q.settle(true).expect("30");
        assert_eq!(h.held_rows().len(), 1);
        assert_eq!(h.q.due(), Some(T0 + 35 * MIN), "reason: due_after_told");
    }

    /// afb95 r2 N1, aeb5c r2 N1 (刀 DHL17): a write another makes while a let_go is between its
    /// check and its write cannot land there. The seat taken off the list, then the turn given
    /// up, from another thread at that point: each waits for the let_go's transaction (the file
    /// has one writer) and lands after it, on what it wrote (the leave then reads a queue that
    /// changed, and is not written). Had either landed between, the let_go would have stood on a
    /// check no longer true.
    #[test]
    fn nothing_lands_between_the_let_go_check_and_its_write() {
        let h = here();
        h.coordinators(&[D], "k1");
        let held = h.held_a();
        let (landed, other) = h.meanwhile(|db| {
            let (id, by, at) = ("dfc_meanwhile".to_owned(), PAGE.to_owned(), AT.to_owned());
            db.set_coordinators(id, Vec::new(), by, at).is_ok()
        });
        let v = h.seat(D, &let_go(&held, "d1"));
        let landed = landed.load(Ordering::SeqCst);
        let other = lock(&other).take().expect("reason: hook_not_run");
        assert!(other.join().expect("joined"), "reason: other_write_failed");
        assert!(!landed, "reason: let_go_check_and_write_apart");
        assert_eq!(code(&v).0, StatusCode::OK);
        assert!(h.db.coordinators().expect("read").is_empty());
        // B holds, C waits; B held long; the page lets it go while B's leave is made meanwhile
        ok(h.seat(C, &join(C, "c")));
        h.hands.pass(30 * MIN);
        h.q.settle(true).expect("b 30");
        let qs = h.queues();
        let held_b = qs.place(B).and_then(|p| p.held.clone()).expect("b held");
        let rows = h.db.queue_events().expect("rows");
        let last = rows.last().map(|r| r.id.clone());
        let p = h.queues().place(B).cloned().expect("b");
        let gave_up = h.q.row(&p, Q_LEAVE, B).expect("row");
        let (landed, other) = h.meanwhile(move |db| {
            let wrote = db.add_queue_events(vec![gave_up], last);
            wrote.unwrap_or(false)
        });
        let v = h.page(&let_go(&held_b, "p1"));
        let landed = landed.load(Ordering::SeqCst);
        let other = lock(&other).take().expect("reason: hook_not_run");
        let left = other.join().expect("joined");
        assert!(!landed, "reason: let_go_check_and_write_apart");
        assert_eq!(code(&v).0, StatusCode::OK);
        assert!(!left, "reason: leave_on_a_changed_queue_kept");
        assert!(h.turn(C));
    }

    /// afb95 r2 N1, aeb5c r2 N1 (as 3.4's one_open_at_a_time): read from the code, the let_go's
    /// check and write are one transaction: the act calls [`FlowDb::let_go_in_one`] and reads
    /// nothing of its own, and that one write opens one transaction, reads the list and the
    /// queue in it, decides, writes and commits, in that order.
    #[test]
    fn the_let_go_check_and_write_are_one_transaction() {
        let src = include_str!("dev_flow_queue.rs");
        let act = &src[src.find("fn let_go_answer(").expect("let_go_answer")..];
        let act = &act[..act.find("\n}\n").expect("end")];
        assert!(
            act.contains("q.db.let_go_in_one(held, decide)"),
            "reason: let_go_not_in_one"
        );
        for apart in [
            "let_go_seen(",
            "add_queue_events(",
            "coordinators()",
            "coordinator(",
        ] {
            assert!(!act.contains(apart), "reason: let_go_reads_apart {apart}");
        }
        let flow = include_str!("../../aib-store/src/flow.rs");
        let one = &flow[flow.find("pub fn let_go_in_one<").expect("let_go_in_one")..];
        let one = &one[..one.find("\n    }\n").expect("end")];
        let order = [
            "self.write(move |c| {",
            "c.transaction_with_behavior(TransactionBehavior::Immediate)",
            "let_go_seen_in(&tx, &held)",
            "decide(&seen)",
            "insert_queue_row(&tx, &out.0)",
            "tx.commit()",
        ];
        let mut from = 0;
        for step in order {
            let at = one[from..].find(step);
            let at = at.unwrap_or_else(|| panic!("reason: not_in_one_transaction {step}"));
            from += at + step.len();
        }
        assert_eq!(one.matches("self.write(").count(), 1, "reason: two_writes");
        assert!(!one.contains("self.read("), "reason: read_outside");
        let seen = &flow[flow.find("fn let_go_seen_in(").expect("seen_in")..];
        let seen = &seen[..seen.find("\n}\n").expect("end")];
        let on_c = seen.contains("queue_rows_in(c)") && seen.contains("coordinators_in(c)");
        assert!(on_c, "reason: seen_not_on_the_transaction");
    }

    /// §6 (aeb5c r1 L5): the page block marks held_long, draws 放掉它 only when the version
    /// lists the act, and sends the act with the held id read (ws-static runs the clicks).
    #[test]
    fn the_page_marks_held_long_and_lets_go_by_the_act_listed() {
        let js = include_str!("../../../apps/web/dist/dev-flow.js");
        let from = js.find("  // ── 卡在資源上(").expect("reason: block_moved");
        let to = js
            .find("  // ── 卡在資源上完 ──")
            .expect("reason: block_moved");
        let block = &js[from..to];
        let sent = format!("resAct({{ type: '{LET_GO}', held }})");
        assert!(block.contains(&sent), "reason: let_go_not_sent");
        let listed = format!("RES.acts.includes('{LET_GO}')");
        assert!(block.contains(&listed), "reason: let_go_not_by_acts");
        assert!(
            block.contains("if (h && h.held_long) {"),
            "reason: held_long_not_read"
        );
        assert!(crate::seat_input::PAGE_ACTS.contains(&LET_GO));
    }
}
