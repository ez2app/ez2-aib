//! AI Dev Flow's time with no gaps (FLOW 1.1b part 2a; 做法 r2 第 4 節, 底層設計 r3 第 4 節).
//!
//! What holds: the spans of one `who` join end to start, and their lengths add up to the whole.
//!
//! - **aibd stopped and started again** ([`Keeper::start_join`]): a work span still running ends
//!   at its `last_alive` (its last tick, at most 30 s before the stop); an interrupted span runs
//!   from there to the start; a wait span runs from the start until the AI is really back (the
//!   next work span). With the plugin off at start the interrupted span stays running.
//! - **the plugin switched off** while aibd runs ([`Keeper::plugin_switched`]): the span in hand
//!   ends now and an interrupted span runs while it is off; switched on, that ends and a wait
//!   span begins. Off counts as interrupted: no one worked the flow in that time.
//! - **sleep**: two ticks of `dev_flow.alive` more than [`SLEEP_GAP_MS`] apart on the boot clock
//!   (which counts sleep, [`BootClock`]) are a sleep: the work span ends at its last tick, an
//!   interrupted span covers the gap, a new work span runs from now ([`Keeper::tick`]).
//! - **a moved wall clock**: a length inside one aibd run is the boot clock's difference, never
//!   the wall clock's; only across a restart (or with no boot clock) is it the wall-clock
//!   difference, marked `estimated`, and below 0 it is 0.
//! - wait spans are not ticked (one may run for days): one left running at start goes on, its
//!   length then reckoned from the wall clock and marked `estimated`.
//!
//! No ticket is taken before [`Keeper::joined`]. The `dev_flow.alive` timer
//! ([`crate::timers::DEV_FLOW_ALIVE`]) runs on its own thread only while a work span is open,
//! never while only wait spans are, and is begun again at 12 h without a gap.

use crate::timers::{Op, DEV_FLOW_ALIVE};
use aib_core::flowrec::{utc_ms, SpanKind};
use aib_core::ports::BootClock;
use aib_store::flow::{Ended, FlowDb, NewSpan, SpanClose, SpanRow, SpanWrite};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;

/// Two ticks further apart than this on the boot clock: the computer slept in between.
pub const SLEEP_GAP_MS: u64 = 90_000;
/// A span's id: this and 16 hex digits.
pub const SPAN_ID_PREFIX: &str = "dfs_";

/// Why spans were not written.
#[derive(Debug, thiserror::Error)]
pub enum TimeError {
    #[error("dev-flow spans: {0}")]
    Store(#[from] aib_store::StoreError),
    #[error("the wall clock is outside 1970-9999")]
    Clock,
    #[error("no random span id")]
    Id,
    #[error("a span kind this build does not write")]
    Kind,
}

/// aib-sys's boot clock (sleep counted).
pub struct SysBootClock;

impl BootClock for SysBootClock {
    fn boot_ms(&self) -> Option<u64> {
        aib_sys::bootclock::boot_ms()
    }
}

/// The wall clock in Unix milliseconds.
pub type Wall = Arc<dyn Fn() -> i64 + Send + Sync>;

fn wall_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The word a span kind is written as; `None` for one this build does not write.
fn word(k: SpanKind) -> Option<&'static str> {
    match k {
        SpanKind::Work => Some("work"),
        SpanKind::Wait => Some("wait"),
        SpanKind::Interrupted => Some("interrupted"),
        SpanKind::WaitResource => Some("wait_resource"),
        SpanKind::Unknown => None,
    }
}

/// A written word as a span kind (one a newer AIB wrote reads as `Unknown` and is left alone).
pub(crate) fn kind_of(w: &str) -> SpanKind {
    serde_json::from_value(serde_json::Value::from(w)).unwrap_or(SpanKind::Unknown)
}

/// Is `r` a span of kind `k`?
fn is(r: &SpanRow, k: SpanKind) -> bool {
    kind_of(&r.kind) == k
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's `days_from_civil`).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The number in `s[a..b]`, if there is one.
fn num(s: &str, a: usize, b: usize) -> Option<i64> {
    s.get(a..b)?.parse().ok()
}

/// The Unix milliseconds of a time [`utc_ms`] wrote; `None` for any other text.
pub(crate) fn parse_utc_ms(s: &str) -> Option<i64> {
    let days = days_from_civil(num(s, 0, 4)?, num(s, 5, 7)?, num(s, 8, 10)?);
    let secs = ((days * 24 + num(s, 11, 13)?) * 60 + num(s, 14, 16)?) * 60 + num(s, 17, 19)?;
    let v = secs * 1000 + num(s, 20, 23)?;
    // only a time utc_ms writes back the same way (separators, ranges, digits)
    (utc_ms(v).as_deref() == Some(s)).then_some(v)
}

/// The wall-clock length from a written time to `to_ms`: never below 0 (a clock moved back),
/// 0 when the time cannot be read.
fn wall_between(from: &str, to_ms: i64) -> i64 {
    parse_utc_ms(from)
        .map_or(0, |f| to_ms.saturating_sub(f))
        .max(0)
}

/// [`wall_between`] two written times.
fn wall_span(from: &str, to: &str) -> i64 {
    parse_utc_ms(to).map_or(0, |t| wall_between(from, t))
}

fn ms_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a span belongs: the run, the cell and who works it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpanAt {
    pub run: String,
    pub cell: String,
    pub who: String,
}

fn at_of(row: &SpanRow) -> SpanAt {
    SpanAt {
        run: row.run.clone(),
        cell: row.cell.clone(),
        who: row.who.clone(),
    }
}

/// Spans planned for a step move ([`Keeper::plan_open`]): `close` and `open` go into the move's
/// own transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub close: Vec<SpanClose>,
    pub open: Vec<NewSpan>,
    at: String,
    boot: Option<u64>,
    work: bool,
}

/// What the start's joining did: spans joined, and those a write refused (left for later).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Joined {
    pub joined: usize,
    pub refused: usize,
}

/// How far the start's joining got (7.1.2 6.5; 18992 31t r1 L4).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Join {
    /// Not tried yet (the start has not come to it): no ticket, and only the start tries it.
    NotTried,
    /// Tried, and the running spans were not read: all of them are still to join.
    Unread,
    /// Tried; these spans a stop left are still to join (a write refused them, or the clock or
    /// the file failed before they were reached).
    Left(Vec<String>),
    /// None left.
    Done,
}

/// Whether the start joins a span of `kind` a stop left running: a work span always, an
/// interruption only with the plugin on (off, it goes on); a wait goes on.
fn joins(kind: SpanKind, plugin_on: bool) -> bool {
    match kind {
        SpanKind::Work => true,
        SpanKind::Interrupted => plugin_on,
        SpanKind::Wait | SpanKind::WaitResource | SpanKind::Unknown => false,
    }
}

/// What one tick did: work spans alive now, and those that slept.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Ticked {
    pub alive: usize,
    pub slept: usize,
}

/// A span this aibd opened, on the boot clock: when it began and its last tick.
#[derive(Debug, Clone, Copy)]
struct Mark {
    start: u64,
    last: u64,
}

/// One reading of both clocks.
struct Now {
    ms: i64,
    at: String,
    boot: Option<u64>,
}

/// What a running span becomes when the plugin is switched on (`true`) or off; `None`: as it is.
fn after_switch(on: bool, kind: SpanKind) -> Option<SpanKind> {
    match kind {
        SpanKind::Work | SpanKind::Wait | SpanKind::WaitResource => {
            (!on).then_some(SpanKind::Interrupted)
        }
        SpanKind::Interrupted => on.then_some(SpanKind::Wait),
        SpanKind::Unknown => None,
    }
}

/// AI Dev Flow's spans in this aibd: the file, the two clocks, the boot-clock marks of the
/// spans it opened, and the `dev_flow.alive` thread.
pub struct Keeper {
    db: Arc<FlowDb>,
    clock: Arc<dyn BootClock>,
    wall: Wall,
    /// Spans this aibd opened (any other is reckoned from the wall clock when it ends).
    marks: Mutex<HashMap<String, Mark>>,
    /// The start's joining is done.
    started: AtomicBool,
    /// How far the start's joining got; held while it runs, so two tickets do not join twice.
    join: Mutex<Join>,
    /// Bumped after every span write: wakes the timer thread to look again.
    moved: Mutex<u64>,
    moved_cv: Condvar,
    running: Mutex<bool>,
    timer_thread: Mutex<Option<JoinHandle<()>>>,
    /// `false` in tests of the spans alone: no thread, [`Keeper::tick`] called by hand.
    threads: bool,
}

static KEEPER: OnceLock<Arc<Keeper>> = OnceLock::new();

/// aibd's keeper once the file is open.
pub fn keeper() -> Option<Arc<Keeper>> {
    KEEPER.get().cloned()
}

/// At start, once the file opened (dev_flow::start): the keeper on the OS's boot clock, and
/// the spans a stop left joined.
pub fn install(db: Arc<FlowDb>, plugin_on: bool) {
    let k = Keeper::new(db, Arc::new(SysBootClock), Arc::new(wall_now), true);
    match k.start_join(plugin_on) {
        Ok(j) if j == Joined::default() => {}
        Ok(j) => tracing::info!(
            joined = j.joined,
            refused = j.refused,
            "dev-flow spans joined at start"
        ),
        Err(e) => tracing::warn!(error = %e, "dev-flow spans not joined; no ticket until they are"),
    }
    let _ = KEEPER.set(k);
}

/// The plugin's switch moved (plugins_page::set).
pub fn switched(on: bool) {
    if let Some(k) = keeper() {
        if let Err(e) = k.plugin_switched(on) {
            tracing::warn!(error = %e, on, "dev-flow spans not moved for the plugin switch");
        }
    }
}

impl Keeper {
    pub fn new(db: Arc<FlowDb>, clock: Arc<dyn BootClock>, wall: Wall, threads: bool) -> Arc<Self> {
        Arc::new(Keeper {
            db,
            clock,
            wall,
            marks: Mutex::new(HashMap::new()),
            started: AtomicBool::new(false),
            join: Mutex::new(Join::NotTried),
            moved: Mutex::new(0),
            moved_cv: Condvar::new(),
            running: Mutex::new(false),
            timer_thread: Mutex::new(None),
            threads,
        })
    }

    fn now(&self) -> Result<Now, TimeError> {
        let ms = (self.wall)();
        let at = utc_ms(ms).ok_or(TimeError::Clock)?;
        Ok(Now {
            ms,
            at,
            boot: self.clock.boot_ms(),
        })
    }

    fn marks(&self) -> MutexGuard<'_, HashMap<String, Mark>> {
        lock(&self.marks)
    }

    /// How long `row` ran until `now`: on the boot clock when this aibd opened it, else the
    /// wall-clock difference, estimated.
    fn length(&self, row: &SpanRow, now: &Now) -> (i64, bool) {
        let mark = self.marks().get(&row.id).copied();
        if let (Some(m), Some(b)) = (mark, now.boot) {
            if let Some(d) = b.checked_sub(m.start) {
                return (ms_i64(d), false);
            }
        }
        (wall_between(&row.start_at, now.ms), true)
    }

    fn close_now(&self, row: &SpanRow, now: &Now, result: Option<String>) -> SpanClose {
        let (ms, estimated) = self.length(row, now);
        SpanClose {
            id: row.id.clone(),
            ended: Ended {
                end_at: now.at.clone(),
                ms,
                estimated,
                result,
            },
        }
    }

    fn new_span(
        &self,
        at: &SpanAt,
        kind: SpanKind,
        start_at: &str,
        ended: Option<Ended>,
    ) -> Result<NewSpan, TimeError> {
        Ok(NewSpan {
            id: crate::sessions::new_id(SPAN_ID_PREFIX).map_err(|_| TimeError::Id)?,
            run: at.run.clone(),
            cell: at.cell.clone(),
            who: at.who.clone(),
            kind: word(kind).ok_or(TimeError::Kind)?.to_owned(),
            start_at: start_at.to_owned(),
            ended,
        })
    }

    /// Write one chain. Done: the ended spans' marks go, the running spans that begin now get
    /// one on the boot clock (one that began before, at a stop's last tick, gets none), and the
    /// timer thread looks again.
    fn write(
        &self,
        close: Vec<SpanClose>,
        open: Vec<NewSpan>,
        now: &Now,
    ) -> Result<SpanWrite, TimeError> {
        let ended: Vec<String> = close.iter().map(|c| c.id.clone()).collect();
        let fresh: Vec<String> = open
            .iter()
            .filter(|s| s.ended.is_none() && s.start_at == now.at)
            .map(|s| s.id.clone())
            .collect();
        let w = self.db.chain(close, open)?;
        if w == SpanWrite::Done {
            self.after_write(&ended, fresh, now.boot);
        }
        Ok(w)
    }

    /// A chain was written: the ended spans' marks go, those beginning now get one on the boot
    /// clock, the timer thread looks again.
    fn after_write(&self, ended: &[String], fresh: Vec<String>, boot: Option<u64>) {
        let mut marks = self.marks();
        for id in ended {
            marks.remove(id);
        }
        if let Some(b) = boot {
            for id in fresh {
                marks.insert(id, Mark { start: b, last: b });
            }
        }
        drop(marks);
        let mut n = lock(&self.moved);
        *n = n.wrapping_add(1);
        drop(n);
        self.moved_cv.notify_all();
    }

    /// [`Keeper::open`] planned only (FLOW 3.1, 1.1): `at.who`'s running spans end now and a span
    /// of `kind` begins, written by the step move's own transaction with its ticket
    /// ([`aib_store::flow::StepWrite`]); [`Keeper::planned_written`] once that committed.
    pub fn plan_open(&self, at: &SpanAt, kind: SpanKind) -> Result<Planned, TimeError> {
        let now = self.now()?;
        let open = self.db.open_spans()?;
        let close: Vec<SpanClose> = open
            .iter()
            .filter(|r| r.who == at.who)
            .map(|r| self.close_now(r, &now, None))
            .collect();
        let new = self.new_span(at, kind, &now.at, None)?;
        Ok(Planned {
            close,
            open: vec![new],
            at: now.at,
            boot: now.boot,
            work: kind == SpanKind::Work,
        })
    }

    /// FLOW 5.1.3 (18992 5.1 r1 L3): the running ones of `spans` end now with `result`, planned
    /// only: the 先不做's own transaction writes them ([`aib_store::flow::DeferAct`]), so the
    /// span ends whether or not the AI stops; [`Keeper::planned_written`] once that committed.
    /// By their ids, never by the run: one opened since the caller read them is not its to end
    /// (afb95 3.3.9 做法 r1 M1; the write then says `step_moved`).
    pub fn plan_end(&self, spans: &[String], result: Option<String>) -> Result<Planned, TimeError> {
        let now = self.now()?;
        let running = self.db.open_spans()?;
        let close: Vec<SpanClose> = running
            .iter()
            .filter(|r| spans.contains(&r.id))
            .map(|r| self.close_now(r, &now, result.clone()))
            .collect();
        Ok(Planned {
            close,
            open: Vec::new(),
            at: now.at,
            boot: now.boot,
            work: false,
        })
    }

    /// The planned spans were written: their marks as [`Keeper::open`] keeps them, and a work
    /// span starts the `dev_flow.alive` timer.
    pub fn planned_written(self: &Arc<Self>, p: &Planned) {
        let ended: Vec<String> = p.close.iter().map(|c| c.id.clone()).collect();
        let fresh: Vec<String> = p
            .open
            .iter()
            .filter(|s| s.ended.is_none() && s.start_at == p.at)
            .map(|s| s.id.clone())
            .collect();
        self.after_write(&ended, fresh, p.boot);
        if p.work {
            self.kick();
        }
    }

    /// At aibd's start, before any ticket: every span a stopped aibd left running is joined
    /// (see the module text). Lengths across the stop are wall-clock differences, estimated.
    /// 7.1.2 6.5 (18992 31t r1 L4): what a refused write, or the clock or the file failing midway,
    /// left is tried again by [`Keeper::joined_for_ticket`], those spans only (one this aibd
    /// opened since is not a stop's); once none is left, the time is joined. Done already:
    /// nothing.
    pub fn start_join(&self, plugin_on: bool) -> Result<Joined, TimeError> {
        let mut join = lock(&self.join);
        let only = match &*join {
            Join::Done => return Ok(Joined::default()),
            Join::NotTried | Join::Unread => None,
            Join::Left(ids) => Some(ids.clone()),
        };
        if *join == Join::NotTried {
            *join = Join::Unread;
        }
        let rows: Vec<SpanRow> = self
            .db
            .open_spans()?
            .into_iter()
            .filter(|r| only.as_ref().is_none_or(|ids| ids.contains(&r.id)))
            .filter(|r| joins(kind_of(&r.kind), plugin_on))
            .collect();
        let mut left: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        let got = self.join_rows(rows, plugin_on, &mut left);
        if got.is_ok() && left.is_empty() {
            *join = Join::Done;
            self.started.store(true, Ordering::SeqCst);
        } else {
            *join = Join::Left(left);
        }
        got
    }

    /// [`Keeper::start_join`]'s spans, each taken off `left` once its chain is written.
    fn join_rows(
        &self,
        rows: Vec<SpanRow>,
        plugin_on: bool,
        left: &mut Vec<String>,
    ) -> Result<Joined, TimeError> {
        let now = self.now()?;
        let mut out = Joined::default();
        for row in rows {
            let at = at_of(&row);
            let (close, open) = match kind_of(&row.kind) {
                SpanKind::Work => {
                    let work = SpanClose {
                        id: row.id.clone(),
                        ended: Ended {
                            end_at: row.last_alive.clone(),
                            ms: wall_span(&row.start_at, &row.last_alive),
                            estimated: true,
                            result: None,
                        },
                    };
                    // the plugin off: the interruption goes on until it is switched on
                    let gap = plugin_on.then(|| Ended {
                        end_at: now.at.clone(),
                        ms: wall_between(&row.last_alive, now.ms),
                        estimated: true,
                        result: None,
                    });
                    let from = row.last_alive.as_str();
                    let gone = self.new_span(&at, SpanKind::Interrupted, from, gap)?;
                    let mut open = vec![gone];
                    if plugin_on {
                        open.push(self.new_span(&at, SpanKind::Wait, &now.at, None)?);
                    }
                    (vec![work], open)
                }
                SpanKind::Interrupted if plugin_on => {
                    let wait = self.new_span(&at, SpanKind::Wait, &now.at, None)?;
                    (vec![self.close_now(&row, &now, None)], vec![wait])
                }
                // the plugin still off: the interruption goes on
                SpanKind::Interrupted => continue,
                // waiting goes on while aibd is stopped; a newer AIB's kind is left as it is
                SpanKind::Wait | SpanKind::WaitResource | SpanKind::Unknown => continue,
            };
            match self.write(close, open, &now)? {
                SpanWrite::Done => {
                    out.joined += 1;
                    left.retain(|id| *id != row.id);
                }
                SpanWrite::WhoBusy | SpanWrite::NotOpen => out.refused += 1,
            }
        }
        Ok(out)
    }

    /// [`Keeper::joined`] for a ticket (7.1.2 6.5; 18992 31t r1 L4): a joining the start tried
    /// and did not finish is tried again first, for what it left only, so one refused write
    /// does not keep every ticket out until aibd starts again. A ticket is only asked with the
    /// plugin on. Never tried (the start has not come to it): not joined, nothing tried.
    pub fn joined_for_ticket(&self) -> Result<bool, TimeError> {
        let left = matches!(*lock(&self.join), Join::Left(_) | Join::Unread);
        if left {
            match self.start_join(true) {
                Ok(j) => tracing::info!(
                    joined = j.joined,
                    refused = j.refused,
                    "dev-flow spans: the start's joining tried again"
                ),
                Err(e) => tracing::warn!(error = %e, "dev-flow spans: tried again, not joined"),
            }
        }
        self.joined()
    }

    /// May a new ticket be taken (做法 r2 第 4 節)? Only once the start's joining is done and
    /// no interruption is still running (the plugin switched off).
    pub fn joined(&self) -> Result<bool, TimeError> {
        if !self.started.load(Ordering::SeqCst) {
            return Ok(false);
        }
        let open = self.db.open_spans()?;
        Ok(!open.iter().any(|r| is(r, SpanKind::Interrupted)))
    }

    /// `at.who` begins a span of `kind` now; the span it had running ends now, so the two join.
    /// A work span starts the `dev_flow.alive` timer.
    pub fn open(self: &Arc<Self>, at: &SpanAt, kind: SpanKind) -> Result<SpanWrite, TimeError> {
        let now = self.now()?;
        let open = self.db.open_spans()?;
        let close: Vec<SpanClose> = open
            .iter()
            .filter(|r| r.who == at.who)
            .map(|r| self.close_now(r, &now, None))
            .collect();
        let new = self.new_span(at, kind, &now.at, None)?;
        let w = self.write(close, vec![new], &now)?;
        if w == SpanWrite::Done && kind == SpanKind::Work {
            self.kick();
        }
        Ok(w)
    }

    /// 7.1.2 6.4 (乙): the wait span `wait`, still running, ends now and a work span of the same
    /// run, cell and `who` begins (the AI's first action after it was called back). `false`: no
    /// such wait runs (it ended meanwhile, or it is no wait).
    pub fn wait_to_work(self: &Arc<Self>, wait: &str) -> Result<bool, TimeError> {
        let now = self.now()?;
        let open = self.db.open_spans()?;
        let Some(row) = open.iter().find(|r| r.id == wait && is(r, SpanKind::Wait)) else {
            return Ok(false);
        };
        let close = vec![self.close_now(row, &now, None)];
        let work = self.new_span(&at_of(row), SpanKind::Work, &now.at, None)?;
        let done = self.write(close, vec![work], &now)? == SpanWrite::Done;
        if done {
            self.kick();
        }
        Ok(done)
    }

    /// `who`'s running span ends now with `result` (the cell's outcome as written). `false`:
    /// none was running, or it ended meanwhile.
    pub fn end(&self, who: &str, result: Option<String>) -> Result<bool, TimeError> {
        let now = self.now()?;
        let open = self.db.open_spans()?;
        let close: Vec<SpanClose> = open
            .iter()
            .filter(|r| r.who == who)
            .map(|r| self.close_now(r, &now, result.clone()))
            .collect();
        if close.is_empty() {
            return Ok(false);
        }
        Ok(self.write(close, Vec::new(), &now)? == SpanWrite::Done)
    }

    /// The plugin was switched off: each span in hand ends now and an interrupted span runs; on:
    /// each interrupted span ends now and a wait span runs. How many moved.
    pub fn plugin_switched(&self, on: bool) -> Result<usize, TimeError> {
        let now = self.now()?;
        let mut moved = 0;
        for row in self.db.open_spans()? {
            let Some(next) = after_switch(on, kind_of(&row.kind)) else {
                continue;
            };
            let close = self.close_now(&row, &now, None);
            let new = self.new_span(&at_of(&row), next, &now.at, None)?;
            if self.write(vec![close], vec![new], &now)? == SpanWrite::Done {
                moved += 1;
            }
        }
        Ok(moved)
    }

    /// One tick of `dev_flow.alive` (the timer thread's body; tests call it with their own
    /// clocks): each running work span is alive now, unless it slept (see the module text).
    /// Wait spans are not touched.
    pub fn tick(&self) -> Result<Ticked, TimeError> {
        let now = self.now()?;
        let mut out = Ticked::default();
        for row in self.db.open_spans()? {
            if !is(&row, SpanKind::Work) {
                continue;
            }
            let mark = self.marks().get(&row.id).copied();
            match (mark, now.boot) {
                (Some(m), Some(b)) if b.saturating_sub(m.last) > SLEEP_GAP_MS => {
                    if self.slept(&row, m, b, &now)? == SpanWrite::Done {
                        out.slept += 1;
                    }
                }
                _ => {
                    if self.db.alive(row.id.clone(), now.at.clone())? {
                        let mut marks = self.marks();
                        if let (Some(m), Some(b)) = (marks.get_mut(&row.id), now.boot) {
                            m.last = b;
                        }
                        drop(marks);
                        out.alive += 1;
                    }
                }
            }
        }
        Ok(out)
    }

    /// The computer slept between the last tick (`m.last`) and now (`b`): work until the last
    /// tick, interrupted for the sleep, work again from now; lengths on the boot clock.
    fn slept(&self, row: &SpanRow, m: Mark, b: u64, now: &Now) -> Result<SpanWrite, TimeError> {
        let work = SpanClose {
            id: row.id.clone(),
            ended: Ended {
                end_at: row.last_alive.clone(),
                ms: ms_i64(m.last.saturating_sub(m.start)),
                estimated: false,
                result: None,
            },
        };
        let gap = Ended {
            end_at: now.at.clone(),
            ms: ms_i64(b.saturating_sub(m.last)),
            estimated: false,
            result: None,
        };
        let at = at_of(row);
        let from = row.last_alive.as_str();
        let open = vec![
            self.new_span(&at, SpanKind::Interrupted, from, Some(gap))?,
            self.new_span(&at, SpanKind::Work, &now.at, None)?,
        ];
        self.write(vec![work], open, now)
    }

    fn work_open(&self) -> bool {
        let open = self.db.open_spans();
        open.is_ok_and(|v| v.iter().any(|r| is(r, SpanKind::Work)))
    }

    /// Start the `dev_flow.alive` thread unless one runs. The operation is begun here, before
    /// the thread: the timer is active as soon as the work span is open.
    fn kick(self: &Arc<Self>) {
        if !self.threads {
            return;
        }
        {
            let mut r = lock(&self.running);
            if *r {
                return;
            }
            *r = true;
        }
        let op = DEV_FLOW_ALIVE.begin(None);
        let me = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("aibd-dev-flow-alive".into())
            .spawn(move || me.alive_loop(op));
        match spawned {
            Ok(h) => *lock(&self.timer_thread) = Some(h),
            Err(e) => {
                *lock(&self.running) = false;
                tracing::error!(error = %e, "dev-flow: the dev_flow.alive thread did not start");
            }
        }
    }

    /// The `dev_flow.alive` thread: while a work span runs, one tick a period (a span write
    /// wakes it to look again). At the timer's 12 h it is begun again at once, no tick lost
    /// (ADR 0005 §1 exception, as thermal_sample).
    fn alive_loop(self: &Arc<Self>, first: Op) {
        let mut op = first;
        loop {
            let mut seen = *lock(&self.moved);
            if !self.work_open() {
                break;
            }
            if !op.tick_or_wake(&self.moved, &self.moved_cv, &mut seen) {
                drop(op);
                op = DEV_FLOW_ALIVE.begin(None);
                continue;
            }
            if let Err(e) = self.tick() {
                tracing::warn!(error = %e, "dev-flow: last_alive not written");
            }
        }
        drop(op);
        *lock(&self.running) = false;
        // a work span opened after the last look found this thread still running: look again
        if self.work_open() {
            self.kick();
        }
    }

    /// Tests: wait for the `dev_flow.alive` thread to end.
    #[cfg(test)]
    fn join_timer(&self) {
        let h = lock(&self.timer_thread).take();
        if let Some(h) = h {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_core::flowrec::UTC_MS_MAX;
    use std::sync::atomic::{AtomicI64, AtomicU64};

    /// 2026-12-11T09:00:00.000Z
    const T0: i64 = 1_796_979_600_000;

    /// The two clocks, moved by hand.
    struct Hands {
        wall: AtomicI64,
        boot: AtomicU64,
        /// The real time that passed (what the spans' lengths must add up to).
        passed: AtomicU64,
    }

    impl Hands {
        /// Real time passes: both clocks move (the boot clock in sleep too).
        fn pass(&self, ms: u64) {
            self.wall.fetch_add(ms_i64(ms), Ordering::SeqCst);
            self.boot.fetch_add(ms, Ordering::SeqCst);
            self.passed.fetch_add(ms, Ordering::SeqCst);
        }

        /// Someone moves the wall clock; no time passes.
        fn move_wall(&self, by: i64) {
            self.wall.fetch_add(by, Ordering::SeqCst);
        }

        /// The computer started again: a new boot clock.
        fn reboot(&self, at: u64) {
            self.boot.store(at, Ordering::SeqCst);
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
        hands: Arc<Hands>,
        _dir: tempfile::TempDir,
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let p = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&p).expect("flow open");
        let hands = Arc::new(Hands {
            wall: AtomicI64::new(T0),
            boot: AtomicU64::new(1_000_000),
            passed: AtomicU64::new(0),
        });
        Here {
            db,
            hands,
            _dir: dir,
        }
    }

    fn keeper(h: &Here, threads: bool) -> Arc<Keeper> {
        let hands = Arc::clone(&h.hands);
        let wall: Wall = Arc::new(move || hands.wall.load(Ordering::SeqCst));
        let boot = Arc::new(FakeBoot(Arc::clone(&h.hands)));
        Keeper::new(Arc::clone(&h.db), boot, wall, threads)
    }

    fn at(who: &str) -> SpanAt {
        SpanAt {
            run: "task:t1".into(),
            cell: "build".into(),
            who: who.into(),
        }
    }

    fn spans(h: &Here) -> Vec<SpanRow> {
        h.db.spans_of("task:t1").expect("spans")
    }

    fn kinds(rows: &[SpanRow]) -> Vec<&str> {
        rows.iter().map(|r| r.kind.as_str()).collect()
    }

    fn alive_active() -> u64 {
        crate::timers::snapshot()
            .iter()
            .find(|s| s.name == "dev_flow.alive")
            .map_or(u64::MAX, |s| s.active)
    }

    /// 7 (做法 r2 第 7 節): stopped mid-work, the plugin off, asleep, the clock moved back: the
    /// spans join end to start and their lengths add up to the time that passed.
    #[test]
    fn a_stop_the_plugin_off_sleep_and_a_moved_clock_leave_no_gap() {
        let h = here();
        let a = at("seat:a");
        let k1 = keeper(&h, false);
        k1.start_join(true).expect("join");
        k1.open(&a, SpanKind::Wait).expect("wait");
        h.hands.pass(10_000);
        k1.open(&a, SpanKind::Work).expect("work");
        h.hands.pass(30_000);
        assert_eq!(k1.tick().expect("tick").alive, 1);
        // ten minutes asleep: the boot clock counts them
        h.hands.pass(600_000);
        let t = k1.tick().expect("tick");
        assert_eq!(t.slept, 1, "reason: sleep_not_seen");
        // the wall clock is set back an hour; the boot clock goes on
        h.hands.move_wall(-3_600_000);
        h.hands.pass(20_000);
        assert_eq!(k1.tick().expect("tick").alive, 1);
        h.hands.pass(10_000);
        // the plugin switched off, then on again
        assert_eq!(k1.plugin_switched(false).expect("off"), 1);
        assert!(!k1.joined().expect("joined"), "reason: joined_while_off");
        h.hands.pass(60_000);
        assert_eq!(k1.plugin_switched(true).expect("on"), 1);
        assert!(k1.joined().expect("joined"), "reason: not_joined_when_on");
        h.hands.pass(5_000);
        k1.open(&a, SpanKind::Work).expect("work again");
        h.hands.pass(30_000);
        k1.tick().expect("tick");
        // aibd stops mid-work; the computer starts again too; two minutes pass
        drop(k1);
        h.hands.pass(120_000);
        h.hands.reboot(5_000);
        let k2 = keeper(&h, false);
        assert!(!k2.joined().expect("joined"), "reason: joined_before_start");
        let j = k2.start_join(true).expect("join");
        let want = Joined {
            joined: 1,
            refused: 0,
        };
        assert_eq!(j, want);
        assert!(k2.joined().expect("joined"));
        h.hands.pass(15_000);
        assert!(k2.end("seat:a", None).expect("end"));

        let all = spans(&h);
        assert_eq!(
            kinds(&all),
            [
                "wait",
                "work",
                "interrupted",
                "work",
                "interrupted",
                "wait",
                "work",
                "interrupted",
                "wait",
            ]
        );
        for w in all.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            let end = a.end_at.as_deref();
            let gap = format!("{} {}", a.id, b.id);
            assert_eq!(end, Some(b.start_at.as_str()), "reason: gap {gap}");
        }
        let ms: Vec<i64> = all.iter().map(|s| s.ms.expect("ended")).collect();
        assert_eq!(
            ms,
            [10_000, 30_000, 600_000, 30_000, 60_000, 5_000, 30_000, 120_000, 15_000]
        );
        let passed = ms_i64(h.hands.passed.load(Ordering::SeqCst));
        let sum: i64 = ms.iter().sum();
        assert_eq!(sum, passed, "reason: lengths_do_not_add_up");
        // only what was reckoned across the restart is estimated
        let est: Vec<bool> = all.iter().map(|s| s.estimated).collect();
        assert_eq!(
            est,
            [false, false, false, false, false, false, true, true, false]
        );
        assert!(h.db.open_spans().expect("open").is_empty());
    }

    /// 7 (the clock moved back across a restart): the length is 0, estimated, never below 0.
    #[test]
    fn a_clock_moved_back_across_a_restart_is_zero_and_estimated() {
        let h = here();
        let k1 = keeper(&h, false);
        k1.start_join(true).expect("join");
        k1.open(&at("seat:a"), SpanKind::Work).expect("work");
        h.hands.pass(30_000);
        k1.tick().expect("tick");
        drop(k1);
        // stopped, and the wall clock set back two hours
        h.hands.move_wall(-7_200_000);
        let k2 = keeper(&h, false);
        k2.start_join(true).expect("join");
        let all = spans(&h);
        assert_eq!(kinds(&all), ["work", "interrupted", "wait"]);
        let gap = &all[1];
        assert_eq!((gap.ms, gap.estimated), (Some(0), true));
        let back = wall_between("2026-12-11T10:00:00.000Z", T0);
        assert_eq!(back, 0, "reason: below_zero");
        assert_eq!(wall_between("2026-12-11T08:59:59.000Z", T0), 1000);
    }

    /// No ticket while an interruption runs: before the start's joining, and while the plugin is
    /// off (an aibd started with it off keeps the interruption running).
    #[test]
    fn no_ticket_until_the_interruption_is_joined() {
        let h = here();
        let k1 = keeper(&h, false);
        assert!(!k1.joined().expect("joined"), "reason: joined_before_start");
        k1.start_join(true).expect("join");
        k1.open(&at("seat:a"), SpanKind::Work).expect("work");
        drop(k1);
        h.hands.pass(60_000);
        let k2 = keeper(&h, false);
        k2.start_join(false).expect("join while off");
        let open = h.db.open_spans().expect("open");
        assert_eq!(kinds(&open), ["interrupted"]);
        let joined = k2.joined().expect("joined");
        assert!(!joined, "reason: joined_while_interrupted");
        h.hands.pass(30_000);
        assert_eq!(k2.plugin_switched(true).expect("on"), 1);
        assert!(k2.joined().expect("joined"));
        let all = spans(&h);
        assert_eq!(kinds(&all), ["work", "interrupted", "wait"]);
        // the interruption began before this aibd: reckoned from the wall clock
        assert_eq!((all[1].ms, all[1].estimated), (Some(90_000), true));
    }

    /// A tick writes last_alive of work spans only; wait spans are not ticked.
    #[test]
    fn a_tick_writes_last_alive_of_work_spans_only() {
        let h = here();
        let k = keeper(&h, false);
        k.start_join(true).expect("join");
        k.open(&at("seat:a"), SpanKind::Work).expect("work");
        k.open(&at("seat:b"), SpanKind::Wait).expect("wait");
        h.hands.pass(30_000);
        let t = k.tick().expect("tick");
        let want = Ticked { alive: 1, slept: 0 };
        assert_eq!(t, want);
        let open = h.db.open_spans().expect("open");
        let (work, wait) = (&open[0], &open[1]);
        assert_ne!(work.last_alive, work.start_at, "reason: work_not_alive");
        assert_eq!(wait.last_alive, wait.start_at, "reason: wait_ticked");
    }

    /// 10 (做法 r2 第 7 節): only a wait span open, `dev_flow.alive` is not active; a work span
    /// open, it is; the work span ended, it stops.
    #[test]
    fn the_alive_timer_runs_only_while_a_work_span_is_open() {
        let h = here();
        let a = at("seat:a");
        let k = keeper(&h, true);
        k.start_join(true).expect("join");
        k.open(&a, SpanKind::Wait).expect("wait");
        assert_eq!(alive_active(), 0, "reason: timer_while_waiting");
        k.open(&a, SpanKind::Work).expect("work");
        assert_eq!(alive_active(), 1, "reason: no_timer_while_working");
        k.open(&a, SpanKind::Wait).expect("wait again");
        k.join_timer();
        assert_eq!(alive_active(), 0, "reason: timer_after_work");
    }

    #[test]
    fn span_words_and_written_times_read_back() {
        for k in [
            SpanKind::Work,
            SpanKind::Wait,
            SpanKind::Interrupted,
            SpanKind::WaitResource,
        ] {
            let w = word(k).expect("written");
            let json = serde_json::to_value(k).expect("json");
            assert_eq!(json, serde_json::Value::from(w));
            assert_eq!(kind_of(w), k);
        }
        assert_eq!(word(SpanKind::Unknown), None);
        assert_eq!(kind_of("waiting_for_person"), SpanKind::Unknown);
        assert_eq!(parse_utc_ms("2026-12-11T09:00:00.000Z"), Some(T0));
        for ms in [0, T0, 951_782_400_000, UTC_MS_MAX] {
            let text = utc_ms(ms).expect("text");
            assert_eq!(parse_utc_ms(&text), Some(ms), "{text}");
        }
        for bad in [
            "2026-13-11T09:00:00.000Z",
            "2026-12-11 09:00:00.000Z",
            "t0",
            "",
        ] {
            assert_eq!(parse_utc_ms(bad), None, "{bad}");
        }
    }
}
