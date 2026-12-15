//! AI Dev Flow's 3.4.0 等資源, a task waiting for disk space (FLOW 甲段其餘 做法 r2 §C; 18992 r1
//! 核過 with L1 a/b/c and N1; aeb5c r1 with L1, N1, N2).
//!
//! - **What a task needs**: its claim ticket says it (`need_gb` of `dev_flow_ticket_file`, kept
//!   in `item_needs` with the claim, [`FlowDb::need_of`]). A task whose claim named none is never
//!   held.
//! - **Before a step** ([`Resource::check_before_step`], called by the step move, 3.1's): the
//!   space is read with [`crate::workspace::disk_of`] on the data folder, nothing of its own
//!   (unreadable counts as not enough, R25). Enough: the step goes on. Not: the task is held
//!   (等資源), a `waiting` mark written with the wall clock it began, its work span ended and a
//!   `wait_resource` span begun (1.3's `SpanKind::WaitResource`), and the timer woken. A seat at
//!   work on another task is not taken off it by a step that is not its own: its wait begins once
//!   it has nothing in hand ([`Resource::spans_moved`]).
//! - **When it is looked at again** (R2, R13: no polling): before a step, when a seat files a
//!   ticket on it ([`ticket_filed`]), when the person presses 「再看一次」 (`dev_flow_item_recheck`,
//!   [`Resource::recheck`]), and on the timer. Each look is [`Resource::look_at`]: room again →
//!   a `resumed` mark, the wait span ends and the held step goes on through the step move
//!   ([`Mover`]); still short → nothing written; waited 24 hours on the wall clock → an `asked`
//!   mark, the wait span becomes a wait for the person (等你按) and `dev_flow.ask` is written.
//!   After that only the person's 「再看一次」 looks again.
//! - **The timer** `dev_flow.resource_wait` ([`crate::timers::DEV_FLOW_RESOURCE_WAIT`]), written
//!   as `alive.rs`'s `timer_loop` (18992 L1): its own thread (`aibd-dev-flow-resource`), there
//!   only while a task waits. Each round reads the waiting list from the file, begins one
//!   operation to the nearest 24 h end and waits with `tick_or_wake`; a task coming or going
//!   wakes it early ([`Resource::kick`]); the operation is dropped every round and the thread
//!   ends when the list is empty, so `active()` is 0 with nobody waiting. Every wake reads the
//!   wall clock again: the monotonic clock stands still while the Mac sleeps (a9136 L1). The
//!   wall clock and the space are given to it ([`Parts`]), so tests move past 24 h without
//!   waiting (R27).
//! - **A wake does one thing** ([`Resource::wake`]): the space, and the resume path. No seat is
//!   opened, nothing is sent, no model called, no network: those are the step machine's own
//!   rules once the step goes on.
//! - **aibd starts** ([`Resource::at_start`]): the waiting tasks are read from the file, not from
//!   a timer before the stop; one past its 24 h turns to 等你按 at once, the rest begin the timer.
//! - **The plugin off** ([`Resource::plugin_switched`]): the thread ends, the tasks stay waiting
//!   (their spans are interrupted, as every span then); on again, each gets its wait span back
//!   and the timer begins as at a start.
//!
//! Marks and the ask carry ids, cells and numbers only (R32); the page has the words (R22).
//! 差 N GB is rounded up to a tenth of a GB and never 0 ([`short_tenths`], aeb5c N2).

use crate::dev_flow_api::RUN_PREFIX;
use crate::dev_flow_time::{kind_of, Keeper, SpanAt, Wall};
use crate::timers::{Op, DEV_FLOW_RESOURCE_WAIT};
use crate::workspace::Disk;
use aib_core::flowrec::event::ASK;
use aib_core::flowrec::{utc_ms, SpanKind};
use aib_store::flow::{FlowDb, ResourceMark, SpanRow, MARK_ASKED, MARK_RESUMED, MARK_WAITING};
use aib_store::{NewEvent, Store};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long a task waits for space before the person is asked (5b560 12-11), wall clock.
pub const WAIT_MAX_MS: i64 = 24 * 3600 * 1000;
/// A GB as the page says it (the disk's own unit, 10^9 bytes).
pub const GB: u64 = 1_000_000_000;
/// A tenth of a GB: 差 N GB is rounded up to this.
pub const TENTH_GB: u64 = 100_000_000;
/// The most GB a claim may say its task needs.
pub const NEED_GB_MAX: f64 = 100_000.0;
/// A resource mark's id: this and 16 hex digits.
pub const MARK_ID_PREFIX: &str = "dfw_";
/// The reason `dev_flow.ask` gives for a task that waited 24 hours for space.
pub const ASK_RESOURCE: &str = "resource_24h";
/// The `event_id` of that ask is this and the `asked` mark's id (one ask a wait).
pub const ASK_EVENT_PREFIX: &str = "dev-flow:resource-ask:";
/// The progress state of a task that waited 24 hours (等你按).
pub const STATE_WAITING_YOU: &str = "waiting_you";
/// A round at the operation's end that moved nothing waits at least this long before the next
/// look: never a spin.
const FLOOR_MS: u64 = 60_000;

/// Why a look or a hold was not written.
#[derive(Debug, thiserror::Error)]
pub enum ResourceError {
    #[error("dev-flow resource: {0}")]
    Store(#[from] aib_store::StoreError),
    #[error("dev-flow resource: {0}")]
    Time(#[from] crate::dev_flow_time::TimeError),
    #[error("the wall clock is outside 1970-9999")]
    Clock,
    #[error("no random mark id")]
    Id,
}

/// The space a task needs and the space free now (none: not readable), in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub need: u64,
    pub free: Option<u64>,
}

impl Room {
    /// Enough to go on: readable and at least the need (R25: unreadable is not enough).
    pub fn enough(&self) -> bool {
        self.free.is_some_and(|f| f >= self.need)
    }

    /// The bytes missing; none when the free space could not be read.
    pub fn short(&self) -> Option<u64> {
        self.free.map(|f| self.need.saturating_sub(f))
    }
}

/// 差 N GB as tenths of a GB: rounded up, at least one, so a task still waiting never reads
/// 「差 0 GB」 (aeb5c N2).
pub fn short_tenths(short: u64) -> u64 {
    short.div_ceil(TENTH_GB).max(1)
}

/// Tenths of a GB as the number the page shows.
pub fn gb_of_tenths(tenths: u64) -> f64 {
    tenths as f64 / 10.0
}

/// Bytes as GB, a tenth down (what is free, what is needed).
fn gb_down(bytes: u64) -> f64 {
    gb_of_tenths(bytes / TENTH_GB)
}

/// `need_gb` as a claim sends it, in bytes: at least [`TENTH_GB`] once in bytes, at most
/// [`NEED_GB_MAX`] (afb95 REVIEW-dev-flow-CD-a2697fd4d L1: a need rounding to 0 bytes was enough
/// for ever).
pub fn need_bytes(gb: f64) -> Option<i64> {
    let ok = gb.is_finite() && gb <= NEED_GB_MAX;
    let bytes = ok.then(|| (gb * GB as f64).round() as i64)?;
    (bytes >= as_i64(TENTH_GB)).then_some(bytes)
}

fn as_u64(v: i64) -> u64 {
    u64::try_from(v).unwrap_or(0)
}

fn as_i64(v: u64) -> i64 {
    i64::try_from(v).unwrap_or(i64::MAX)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The step a task was about to take: `who` works it, from the cell `from` to `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub item: String,
    pub who: String,
    pub from: String,
    pub to: String,
}

fn run_of(item: &str) -> String {
    format!("{RUN_PREFIX}{item}")
}

/// Where the task's time is while it waits: its run, the cell it has not left, its `who`.
fn span_at(step: &Step) -> SpanAt {
    SpanAt {
        run: run_of(&step.item),
        cell: step.from.clone(),
        who: step.who.clone(),
    }
}

fn step_of(m: &ResourceMark) -> Step {
    Step {
        item: m.item.clone(),
        who: m.who.clone(),
        from: m.from_cell.clone(),
        to: m.to_cell.clone(),
    }
}

/// The step move: where a held step goes on once there is room again. It is 3.1's step
/// machine; the same way a step with room goes (one way on, not a second one here).
pub trait Mover: Send + Sync {
    fn move_on(&self, step: &Step);
}

/// This build has no step machine yet (3.1 is not in it): the task is let go (its mark
/// `resumed`, its wait span ended) and the step is the step machine's when it comes.
pub struct NoStepMachine;

impl Mover for NoStepMachine {
    fn move_on(&self, step: &Step) {
        tracing::info!(
            item = %step.item,
            from = %step.from,
            to = %step.to,
            "dev-flow: room again; the held step is the step machine's"
        );
    }
}

/// What [`Resource::check_before_step`] says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Before {
    /// Room enough, or the task names no need: the step goes on.
    Go,
    /// Not enough (or not readable): the task waits for space (等資源).
    Held(Room),
}

/// What one look at a held task did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looked {
    /// Not held (never, or let go meanwhile): nothing to look at.
    NotHeld,
    /// Room again: the held step went on.
    Resumed,
    /// Still short, or a rollback of its project runs (6.2.2 §2.1): nothing written.
    Short(Room),
    /// It waited 24 hours: turned to 等你按, the person asked.
    Asked(Room),
}

impl Looked {
    /// The act's answer: codes and numbers only (the page has the words).
    pub fn json(&self, item: &str) -> Value {
        let (looked, room) = match self {
            Looked::NotHeld => ("not_held", None),
            Looked::Resumed => ("resumed", None),
            Looked::Short(r) => ("short", Some(*r)),
            Looked::Asked(r) => ("asked", Some(*r)),
        };
        json!({
            "item": item,
            "looked": looked,
            "readable": room.map(|r| r.free.is_some()),
            "short_gb": room.and_then(|r| r.short()).map(|s| gb_of_tenths(short_tenths(s))),
        })
    }
}

/// The free space now (`disk_of`, or a stand-in in tests).
pub type Space = Arc<dyn Fn() -> Option<Disk> + Send + Sync>;
/// Is the plugin on now?
pub type IsOn = Arc<dyn Fn() -> bool + Send + Sync>;

/// Something else that waits on `dev_flow.resource_wait` (乙段 3.4 其餘: the queues), so it has
/// no timer of its own (R13): the nearest wall-clock end it waits for, and one look a wake.
pub trait Watcher: Send + Sync {
    /// The nearest wall-clock end it waits for (none: nothing of it waits).
    fn due(&self) -> Option<i64>;
    /// One look, on each wake of the timer; whether anything was written.
    fn wake(&self) -> bool;
}

/// What a [`Resource`] is made of.
pub struct Parts {
    pub db: Arc<FlowDb>,
    pub store: Arc<Store>,
    pub keeper: Arc<Keeper>,
    pub space: Space,
    pub wall: Wall,
    pub on: IsOn,
    pub mover: Arc<dyn Mover>,
}

/// The tasks waiting for space in this aibd, and the `dev_flow.resource_wait` thread.
pub struct Resource {
    db: Arc<FlowDb>,
    store: Arc<Store>,
    keeper: Arc<Keeper>,
    space: Space,
    wall: Wall,
    on: IsOn,
    mover: Mutex<Arc<dyn Mover>>,
    /// Bumped by every task coming or going and by the plugin's switch: a waiting thread looks
    /// again at once.
    rounds: Mutex<u64>,
    moved: Condvar,
    /// A timer thread is running (one at a time). Its last look is under this lock: a task
    /// that comes after it finds no thread and starts one.
    running: Mutex<bool>,
    /// The thread waits in its tick, having looked at the count in `looked` (tests).
    waiting: AtomicBool,
    looked: AtomicU64,
    timer_thread: Mutex<Option<JoinHandle<()>>>,
    /// The queues (乙段 3.4 其餘), looked at on the same wakes.
    watcher: Mutex<Option<Arc<dyn Watcher>>>,
    /// `false` in tests of the looks alone: no thread, [`Resource::wake`] called by hand.
    threads: bool,
}

static RESOURCE: OnceLock<Arc<Resource>> = OnceLock::new();

/// aibd's, once the file is open.
pub fn resource() -> Option<Arc<Resource>> {
    RESOURCE.get().cloned()
}

/// The wall clock in Unix milliseconds.
pub(crate) fn wall_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// At start, once the file opened and the spans were joined (server, after
/// `dev_flow::set_opened`): the disk of the data folder, the wall clock, the plugin's switch;
/// then the waiting tasks read from the file ([`Resource::at_start`]). Blocking.
pub fn install(db: Arc<FlowDb>, store: Arc<Store>) {
    let Some(keeper) = crate::dev_flow_time::keeper() else {
        tracing::warn!("dev-flow: no span keeper; the wait for space is not watched");
        return;
    };
    let dir = db.path().parent().map(Path::to_path_buf);
    let space: Space = Arc::new(move || dir.as_deref().and_then(crate::workspace::disk_of));
    let on: IsOn = Arc::new(crate::dev_flow::plugin_on);
    let parts = Parts {
        db,
        store,
        keeper,
        space,
        wall: Arc::new(wall_now),
        on,
        mover: Arc::new(NoStepMachine),
    };
    let r = Resource::new(parts, true);
    r.at_start();
    let _ = RESOURCE.set(r);
}

/// A seat filed a ticket on `item` (dev_flow_api): a task held for space is looked at again.
/// Blocking.
pub fn ticket_filed(item: &str) {
    if let Some(r) = resource() {
        if let Err(e) = r.recheck(item) {
            tracing::warn!(error = %e, "dev-flow: the wait for space not looked at");
        }
    }
}

/// The plugin's switch moved (plugins_page::set, before the spans' own switch).
pub fn switched(on: bool) {
    if let Some(r) = resource() {
        r.plugin_switched(on);
    }
}

/// The task's wait for space as `GET items/{id}`'s `progress.resource` carries it; none when
/// it is not held now.
pub fn view_of(db: &FlowDb, item: &str) -> aib_store::Result<Option<Value>> {
    let Some(m) = db.last_mark(item)? else {
        return Ok(None);
    };
    if m.state != MARK_WAITING && m.state != MARK_ASKED {
        return Ok(None);
    }
    let room = Room {
        need: as_u64(m.need),
        free: m.free.map(as_u64),
    };
    Ok(Some(json!({
        "state": m.state,
        "from": m.from_cell,
        "to": m.to_cell,
        "since": utc_ms(m.since_ms),
        "at": m.at,
        "need_gb": gb_down(room.need),
        "free_gb": room.free.map(gb_down),
        "short_gb": room.short().map(|s| gb_of_tenths(short_tenths(s))),
    })))
}

/// Whether the wait of `m` is still its task's: the task stands in the cell the mark was made in,
/// or has made no step. Sent back by the person meanwhile it left that cell, its mark as it was
/// (18992 on b3f151afa6 L1; the seats are called by the same rule, `dev_flow_now::held_in`).
fn stands(db: &FlowDb, m: &ResourceMark) -> aib_store::Result<bool> {
    let step = db.last_step(&m.item)?;
    Ok(step.is_none_or(|s| s.to_cell == m.from_cell))
}

/// Whether `item` is held for room on the disk where it stands now.
pub(crate) fn held_here(db: &FlowDb, item: &str) -> aib_store::Result<bool> {
    match db.last_mark(item)? {
        Some(m) if m.state == MARK_WAITING || m.state == MARK_ASKED => stands(db, &m),
        _ => Ok(false),
    }
}

/// `progress` with the wait for space: `resource` (null when not held), and the state
/// `wait_resource` while it waits, [`STATE_WAITING_YOU`] once it waited 24 hours.
pub fn add_view(progress: &mut Value, view: Option<Value>) {
    if let Some(v) = &view {
        let state = if v["state"] == MARK_ASKED {
            STATE_WAITING_YOU
        } else {
            "wait_resource"
        };
        progress["state"] = json!(state);
    }
    progress["resource"] = view.unwrap_or(Value::Null);
}

/// The ask of a task that waited 24 hours for space, on its project's aggregate; ids and
/// numbers only (R32).
pub fn ask_event(project: &str, step: &Step, mark: &str, room: Room, at: &str) -> NewEvent {
    NewEvent {
        event_id: format!("{ASK_EVENT_PREFIX}{mark}"),
        aggregate_type: crate::dev_flow::AGGREGATE_PROJECT.into(),
        aggregate_id: crate::dev_flow::aggregate_of(project),
        sequence: 1,
        event_type: ASK.into(),
        correlation_id: None,
        occurred_at: at.to_owned(),
        payload: json!({
            "project_id": project,
            "item_id": step.item,
            "mark_id": mark,
            "cell": step.from,
            "why": ASK_RESOURCE,
            "need_bytes": room.need,
            "free_bytes": room.free,
            "short_gb": room.short().map(|s| gb_of_tenths(short_tenths(s))),
            "at": at,
        }),
    }
}

impl Resource {
    pub fn new(p: Parts, threads: bool) -> Arc<Self> {
        Arc::new(Resource {
            db: p.db,
            store: p.store,
            keeper: p.keeper,
            space: p.space,
            wall: p.wall,
            on: p.on,
            mover: Mutex::new(p.mover),
            rounds: Mutex::new(0),
            moved: Condvar::new(),
            running: Mutex::new(false),
            waiting: AtomicBool::new(false),
            looked: AtomicU64::new(0),
            timer_thread: Mutex::new(None),
            watcher: Mutex::new(None),
            threads,
        })
    }

    /// The step machine (3.1) puts its own step move here.
    pub fn set_mover(&self, m: Arc<dyn Mover>) {
        *lock(&self.mover) = m;
    }

    fn mover(&self) -> Arc<dyn Mover> {
        Arc::clone(&lock(&self.mover))
    }

    /// The queues (乙段 3.4 其餘) wait on this timer too; the timer looks at once.
    pub fn set_watcher(self: &Arc<Self>, w: Arc<dyn Watcher>) {
        *lock(&self.watcher) = Some(w);
        self.kick();
    }

    fn watcher(&self) -> Option<Arc<dyn Watcher>> {
        lock(&self.watcher).clone()
    }

    /// The watcher's nearest end, read off the lock.
    fn watched(&self) -> Option<i64> {
        self.watcher().and_then(|w| w.due())
    }

    /// The watcher's waits changed (a seat joined a queue, the heat moved): the timer looks
    /// again, or starts.
    pub fn poke(self: &Arc<Self>) {
        self.kick();
    }

    /// The room a need has now: the one place the space is read.
    fn room(&self, need: u64) -> Room {
        Room {
            need,
            free: (self.space)().map(|d| d.available),
        }
    }

    fn new_mark(
        &self,
        step: &Step,
        state: &str,
        room: Room,
        since_ms: i64,
        now: i64,
    ) -> Result<ResourceMark, ResourceError> {
        Ok(ResourceMark {
            id: crate::sessions::new_id(MARK_ID_PREFIX).map_err(|_| ResourceError::Id)?,
            item: step.item.clone(),
            state: state.to_owned(),
            from_cell: step.from.clone(),
            to_cell: step.to.clone(),
            who: step.who.clone(),
            need: as_i64(room.need),
            free: room.free.map(as_i64),
            since_ms,
            at: utc_ms(now).ok_or(ResourceError::Clock)?,
        })
    }

    /// `step.who`'s running span is this task's and of one of `kinds`.
    fn running_here(&self, step: &Step, kinds: &[SpanKind]) -> Result<bool, ResourceError> {
        let run = run_of(&step.item);
        let open = self.db.open_spans()?;
        let mine = open.iter().find(|r| r.who == step.who && r.run == run);
        Ok(mine.is_some_and(|r| kinds.contains(&kind_of(&r.kind))))
    }

    /// Before the step machine moves a task on (3.1 calls this; see the module text): enough
    /// space, it goes on; not, the task is held and waits for space. `own`: the step is
    /// `step.who`'s own, so the wait begins even while it works on another task. `left`: the seat
    /// the step takes the task from, when that is another one; its time on the task ends.
    pub fn check_before_step(
        self: &Arc<Self>,
        step: &Step,
        own: bool,
        left: Option<&str>,
    ) -> Result<Before, ResourceError> {
        let Some(need) = self.db.need_of(&step.item)? else {
            return Ok(Before::Go);
        };
        let room = self.room(as_u64(need));
        if room.enough() {
            return Ok(Before::Go);
        }
        self.hold(step, room, own, left)?;
        Ok(Before::Held(room))
    }

    /// The task waits for space: a `waiting` mark (once a wait in the cell it stands in), its work
    /// span ends and a `wait_resource` span runs, the timer looks again. `step.who` at work
    /// elsewhere stays there when the step is not its `own` (DFT61), as [`Resource::reopen_spans`]
    /// leaves it.
    fn hold(
        self: &Arc<Self>,
        step: &Step,
        room: Room,
        own: bool,
        left: Option<&str>,
    ) -> Result<(), ResourceError> {
        let last = self.db.last_mark(&step.item)?;
        // one of a cell the task left is of another step: let go, it would move nothing, and this
        // one would never be made (afb95 on e97817e56b L1)
        let held = match &last {
            Some(l) if l.state == MARK_WAITING => stands(&self.db, l)?,
            _ => false,
        };
        if held {
            return Ok(());
        }
        let now = (self.wall)();
        let m = self.new_mark(step, MARK_WAITING, room, now, now)?;
        if !self.db.add_mark(m, last.map(|l| l.id))? {
            return Ok(());
        }
        if let Some(left) = left {
            // what it does on another task by now goes on
            let run = run_of(&step.item);
            let open = self.db.open_spans()?;
            if open.iter().any(|r| r.who == left && r.run == run) {
                self.keeper.end(left, None)?;
            }
        }
        if own || !self.elsewhere(step)? {
            self.keeper.open(&span_at(step), SpanKind::WaitResource)?;
        }
        self.kick();
        Ok(())
    }

    /// `step.who`'s running span is another task's.
    fn elsewhere(&self, step: &Step) -> Result<bool, ResourceError> {
        let run = run_of(&step.item);
        let open = self.db.open_spans()?;
        Ok(open.iter().any(|r| r.who == step.who && r.run != run))
    }

    /// One look at a held task, the same for the timer, a ticket filed and the person's
    /// 「再看一次」: room again → it goes on; still short, its 24 h past on the wall clock (only
    /// while it waits) → 等你按; else nothing is written.
    fn look_at(self: &Arc<Self>, m: &ResourceMark, now: i64) -> Result<Looked, ResourceError> {
        let need = self.db.need_of(&m.item)?.unwrap_or(m.need);
        let room = self.room(as_u64(need));
        // 6.2.2 §2.1 (aeb5c 6.2 M1): no step moves under a rollback; the next look sees its end
        if self.rolling_back(&m.item)? {
            return Ok(Looked::Short(room));
        }
        if room.enough() {
            return self.resume(m, room, now);
        }
        if m.state == MARK_WAITING && now >= m.since_ms.saturating_add(WAIT_MAX_MS) {
            return self.expire(m, room, now);
        }
        Ok(Looked::Short(room))
    }

    /// A rollback of the item's project runs.
    fn rolling_back(&self, item: &str) -> Result<bool, ResourceError> {
        let Some(it) = self.db.item(item)? else {
            return Ok(false);
        };
        Ok(self.db.rollback_running(&it.project)?.is_some())
    }

    /// Room again: a `resumed` mark, the wait span ends and the held step goes on through the
    /// step move (the same way as a step with room).
    fn resume(
        self: &Arc<Self>,
        m: &ResourceMark,
        room: Room,
        now: i64,
    ) -> Result<Looked, ResourceError> {
        let step = step_of(m);
        let next = self.new_mark(&step, MARK_RESUMED, room, m.since_ms, now)?;
        if !self.db.add_mark(next, Some(m.id.clone()))? {
            return Ok(Looked::NotHeld);
        }
        let waits = [SpanKind::WaitResource, SpanKind::Wait];
        if self.running_here(&step, &waits)? {
            self.keeper.end(&step.who, None)?;
        }
        self.kick();
        self.mover().move_on(&step);
        Ok(Looked::Resumed)
    }

    /// 24 hours waited, still short: an `asked` mark, the wait for space ends and a wait for the
    /// person runs (等你按), `dev_flow.ask` is written; the task leaves the timer's list.
    fn expire(
        self: &Arc<Self>,
        m: &ResourceMark,
        room: Room,
        now: i64,
    ) -> Result<Looked, ResourceError> {
        let step = step_of(m);
        let asked = self.new_mark(&step, MARK_ASKED, room, m.since_ms, now)?;
        let id = asked.id.clone();
        if !self.db.add_mark(asked, Some(m.id.clone()))? {
            return Ok(Looked::NotHeld);
        }
        if self.running_here(&step, &[SpanKind::WaitResource])? {
            self.keeper.open(&span_at(&step), SpanKind::Wait)?;
        }
        self.ask(&step, &id, room, now);
        self.kick();
        Ok(Looked::Asked(room))
    }

    fn ask(&self, step: &Step, mark: &str, room: Room, now: i64) {
        // its item not read: marked all the same, only the page's event is not written
        let project = match self.db.item(&step.item) {
            Ok(Some(i)) => i.project,
            Ok(None) => return,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the wait-for-space ask not written");
                return;
            }
        };
        let Some(at) = utc_ms(now) else {
            return;
        };
        let ev = ask_event(&project, step, mark, room, &at);
        match self.store.append_next(ev) {
            Ok(_) => {}
            Err(e) if e.is_event_id_taken() => {}
            Err(e) => tracing::warn!(error = %e, "dev-flow: the wait-for-space ask not written"),
        }
    }

    /// The person's 「再看一次」, or a ticket filed on the task: one look, waiting or 等你按.
    pub fn recheck(self: &Arc<Self>, item: &str) -> Result<Looked, ResourceError> {
        let Some(m) = self.db.last_mark(item)? else {
            return Ok(Looked::NotHeld);
        };
        if m.state != MARK_WAITING && m.state != MARK_ASKED {
            return Ok(Looked::NotHeld);
        }
        self.look_at(&m, (self.wall)())
    }

    /// One wake of `dev_flow.resource_wait` (and the start's look): each task waiting for
    /// space is looked at once ([`Resource::look_at`]). It reads the space and takes the resume
    /// path, nothing else: no seat, no send, no model, no network. Then the watcher's own wake
    /// (3.4 其餘: the queues, `dev_flow_queue`, whose turns are notes to seats). The plugin off or
    /// the file not read: nothing (R25). Whether anything was written.
    pub fn wake(self: &Arc<Self>) -> bool {
        if !(self.on)() {
            return false;
        }
        let waits = match self.db.waiting_marks() {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the tasks waiting for space not read");
                return false;
            }
        };
        let now = (self.wall)();
        let mut moved = false;
        for m in &waits {
            match self.look_at(m, now) {
                Ok(Looked::Short(_)) => {}
                Ok(Looked::NotHeld | Looked::Resumed | Looked::Asked(_)) => moved = true,
                Err(e) => {
                    tracing::warn!(error = %e, item = %m.item, "dev-flow: wait not looked at");
                }
            }
        }
        // 乙段 3.4 其餘: the queues' heat and 30-minute asks, on the same wake
        if let Some(w) = self.watcher() {
            moved |= w.wake();
        }
        moved
    }

    /// At aibd's start (and the plugin switched on): the waiting tasks read from the file;
    /// each gets its wait span back, is looked at once (24 h past: 等你按 now) and the rest
    /// begin the timer. The plugin off: nothing now, its switch begins it.
    pub fn at_start(self: &Arc<Self>) {
        let read_again = (self.on)();
        if read_again {
            self.reopen_spans();
            self.wake();
            self.kick();
        }
    }

    /// The plugin's switch moved. Off: the thread looks, finds it off and ends (`active()` 0);
    /// the tasks stay waiting. On: as at a start, before the spans' own switch, so a waiting
    /// task's interruption becomes its wait for space again, not a plain wait.
    pub fn plugin_switched(self: &Arc<Self>, on: bool) {
        if on {
            self.at_start();
        } else {
            self.kick();
        }
    }

    /// A step moved the spans: a seat that has nothing in hand now waits for the task held for it.
    pub fn spans_moved(&self) {
        self.reopen_spans();
    }

    /// The marks of the tasks that wait for space where they stand, none put aside, and the spans
    /// that run.
    fn waits_here(&self) -> aib_store::Result<(Vec<ResourceMark>, Vec<SpanRow>)> {
        let mut waits = Vec::new();
        let aside = self.db.aside_now()?;
        for m in self.db.waiting_marks()? {
            if !aside.contains(&m.item) && stands(&self.db, &m)? {
                waits.push(m);
            }
        }
        Ok((waits, self.db.open_spans()?))
    }

    /// Each waiting task whose `who` runs no wait for space on it (an interruption the plugin's
    /// switch or a start left) gets one again; a `who` at work elsewhere is left as it is. One put
    /// aside, or gone from the cell it was held in, waits for no space ([`stands`]).
    fn reopen_spans(&self) {
        let (waits, open) = match self.waits_here() {
            Ok(read) => read,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the tasks waiting for space not read");
                return;
            }
        };
        for m in &waits {
            let step = step_of(m);
            let run = run_of(&step.item);
            let mine = open.iter().find(|r| r.who == step.who);
            let again = match mine {
                None => true,
                Some(r) if r.run != run => false,
                Some(r) => kind_of(&r.kind) != SpanKind::WaitResource,
            };
            if again {
                if let Err(e) = self.keeper.open(&span_at(&step), SpanKind::WaitResource) {
                    tracing::warn!(error = %e, "dev-flow: the wait-for-space span not begun");
                }
            }
        }
    }

    /// The count and the nearest 24 h end of the waiting tasks (none: nobody waits, the plugin
    /// is off, or the file was not read). The count first: a change after it ends the wait.
    fn look(&self) -> Option<(i64, u64)> {
        let seen = *lock(&self.rounds);
        if !(self.on)() {
            return None;
        }
        let waits = match self.db.waiting_marks() {
            Ok(w) => w,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: the tasks waiting for space not read");
                return None;
            }
        };
        let marks = waits
            .iter()
            .map(|m| m.since_ms.saturating_add(WAIT_MAX_MS))
            .min();
        // 乙段 3.4 其餘: the queues wait on this timer too
        let due = [marks, self.watched()].into_iter().flatten().min()?;
        Some((due, seen))
    }

    /// When an operation to the wall-clock end `due` ends on the monotonic clock: what is left,
    /// at least `floor_ms` (none past the clock's range: the timer's own 24 h caps it).
    fn deadline(&self, due: i64, floor_ms: u64) -> Option<Instant> {
        let left = u64::try_from(due.saturating_sub((self.wall)())).unwrap_or(0);
        let wait = Duration::from_millis(left.max(floor_ms));
        Instant::now().checked_add(wait)
    }

    /// A task came or went, or the switch moved: a waiting thread looks again at once; none
    /// running and a task waits, one starts, its first operation begun here (so the timer is
    /// active as soon as the task waits).
    fn kick(self: &Arc<Self>) {
        {
            let mut n = lock(&self.rounds);
            *n = n.wrapping_add(1);
        }
        self.moved.notify_all();
        if !self.threads {
            return;
        }
        let mut running = lock(&self.running);
        if *running {
            return;
        }
        let Some((due, seen)) = self.look() else {
            return;
        };
        let op = DEV_FLOW_RESOURCE_WAIT.begin(self.deadline(due, 0));
        *running = true;
        drop(running);
        let me = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("aibd-dev-flow-resource".into())
            .spawn(move || me.timer_loop(op, due, seen));
        match spawned {
            Ok(h) => *lock(&self.timer_thread) = Some(h),
            Err(e) => {
                *lock(&self.running) = false;
                tracing::error!(
                    error = %e,
                    "dev-flow: the dev_flow.resource_wait thread did not start"
                );
            }
        }
    }

    /// The `dev_flow.resource_wait` thread (as `alive.rs`'s timer_loop): each round one
    /// operation to the nearest end, dropped when the round is over; the thread ends when no
    /// task waits.
    fn timer_loop(self: &Arc<Self>, first: Op, first_due: i64, first_seen: u64) {
        let mut op = first;
        let (mut due, mut seen) = (first_due, first_seen);
        loop {
            let ended = self.wait_out(&op, due, &mut seen);
            drop(op);
            // the operation's end: the 24 h of the first in the list, looked at once more
            let floor = if ended && !self.wake() { FLOOR_MS } else { 0 };
            let mut running = lock(&self.running);
            // the list after this round: its nearest end begins the next operation
            let Some((d, s)) = self.look() else {
                // looked under `running`: a task that comes after finds no thread, starts one
                *running = false;
                return;
            };
            drop(running);
            (due, seen) = (d, s);
            op = DEV_FLOW_RESOURCE_WAIT.begin(self.deadline(d, floor));
        }
    }

    /// Tick until the operation ends (`true`) or the list changed (`false`). Each tick, or a
    /// task coming or going, wakes it once ([`Resource::wake`]), which reads the wall clock
    /// again: a Mac asleep stopped the monotonic clock, not the 24 h (18992 L1 b).
    fn wait_out(self: &Arc<Self>, op: &Op, due: i64, seen: &mut u64) -> bool {
        loop {
            self.looked.store(*seen, Ordering::SeqCst);
            self.waiting.store(true, Ordering::SeqCst);
            let more = op.tick_or_wake(&self.rounds, &self.moved, seen);
            self.waiting.store(false, Ordering::SeqCst);
            if !more {
                return true;
            }
            self.wake();
            match self.look() {
                Some((d, s)) if d == due => *seen = s,
                _ => return false,
            }
        }
    }

    /// A timer thread is running now.
    pub fn timer_running(&self) -> bool {
        *lock(&self.running)
    }

    /// Tests: the thread has ended, or waits in its tick having seen every change so far.
    #[cfg(test)]
    fn settled(&self) -> bool {
        if !self.timer_running() {
            return true;
        }
        let rounds = *lock(&self.rounds);
        self.waiting.load(Ordering::SeqCst) && self.looked.load(Ordering::SeqCst) == rounds
    }

    /// Tests: wake a waiting thread as its 5-minute tick would, without a task coming or going.
    #[cfg(test)]
    fn nudge(&self) {
        {
            let mut n = lock(&self.rounds);
            *n = n.wrapping_add(1);
        }
        self.moved.notify_all();
    }

    /// Tests: wait for the thread to end.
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
    use crate::dev_flow_api::Said;
    use aib_core::flowrec::event::STEP_MOVED;
    use aib_core::ports::BootClock;
    use aib_store::flow::{
        Filer, FlowTable, NewItem, NewTicket, ReqKey, SpanRow, TicketKind, Wrote,
    };
    use std::sync::atomic::{AtomicI64, AtomicUsize};

    /// 2026-12-11T09:00:00.000Z
    const T0: i64 = 1_796_979_600_000;
    const AT: &str = "2026-12-11T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const HOUR: i64 = 3600 * 1000;

    /// The tests that run the timer thread share its counters: one at a time.
    fn serial() -> MutexGuard<'static, ()> {
        static ONE: Mutex<()> = Mutex::new(());
        lock(&ONE)
    }

    fn active() -> u64 {
        DEV_FLOW_RESOURCE_WAIT.active()
    }

    /// Wait (a test's short poll, no timer to register) until `f` holds, 10 s at most.
    fn until(what: &str, f: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !f() {
            assert!(Instant::now() < end, "reason: {what}");
            #[allow(clippy::disallowed_methods)] // a test's short poll, no timer to register
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The clocks and the disk, moved by hand (R27): no disk is filled.
    struct Hands {
        wall: AtomicI64,
        boot: AtomicU64,
        free: Mutex<Option<u64>>,
        reads: AtomicUsize,
        on: AtomicBool,
    }

    impl Hands {
        fn pass(&self, ms: i64) {
            self.wall.fetch_add(ms, Ordering::SeqCst);
            self.boot.fetch_add(as_u64(ms), Ordering::SeqCst);
        }

        fn free(&self, gb: Option<u64>) {
            *lock(&self.free) = gb.map(|g| g * GB);
        }

        fn reads(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }
    }

    struct FakeBoot(Arc<Hands>);

    impl BootClock for FakeBoot {
        fn boot_ms(&self) -> Option<u64> {
            Some(self.0.boot.load(Ordering::SeqCst))
        }
    }

    /// The step machine's stand-in (3.1 is not in this build): it counts and writes the step
    /// move with its event, as 3.1 will. It is the only way on a wake may take.
    struct Moves {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        n: AtomicUsize,
    }

    impl Mover for Moves {
        fn move_on(&self, step: &Step) {
            let n = self.n.fetch_add(1, Ordering::SeqCst);
            let id = format!("dfs_move{n}");
            let c = rusqlite::Connection::open(self.db.path()).expect("raw");
            c.busy_timeout(Duration::from_secs(5)).expect("busy");
            c.execute(
                "INSERT INTO steps (id, item, from_cell, to_cell, ruleset, ruleset_version,
                                    ticket, prompt, at, journaled)
                 VALUES (?1, ?2, ?3, ?4, 'builtin:general', 1, NULL, '', ?5, 0)",
                rusqlite::params![id, step.item, step.from, step.to, AT],
            )
            .expect("step");
            crate::dev_flow::journal_new(&self.db, &self.store, FlowTable::Steps, &id);
        }
    }

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        hands: Arc<Hands>,
        moves: Arc<Moves>,
        keeper: Arc<Keeper>,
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

    /// A project with tasks `dfi_a` and `dfi_b`, each claimed with a need of 10 GB; 5 GB free.
    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = crate::dev_flow::open_at(&dir.path().join(aib_store::flow::FLOW_FILE))
            .expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store"));
        let body = json!({ "type": crate::dev_flow::CREATE, "name": "Kiwi", "idem_key": "p" });
        crate::dev_flow::create_answer(
            true,
            Ok(db.clone()),
            &store,
            PAGE,
            &body,
            "dfp_1".to_owned(),
            AT.to_owned(),
        )
        .expect("project");
        for item in ["dfi_a", "dfi_b"] {
            let it = NewItem {
                id: item.to_owned(),
                project: "dfp_1".to_owned(),
                parent: None,
                name: item.to_owned(),
                how_to_test: "open it".to_owned(),
                est_min: None,
            };
            let added = db
                .add_item(it, key(item), |_| None, |_| String::new())
                .expect("item");
            assert!(matches!(added, Wrote::New(_)), "reason: item_not_added");
            let t = NewTicket {
                id: format!("dft_{item}"),
                item: item.to_owned(),
                kind: TicketKind::Claim,
                body: "claim".to_owned(),
                at: AT.to_owned(),
            };
            let (need, k) = (need_bytes(10.0), key(&format!("t-{item}")));
            let filed = db
                .file_ticket_need(t, Filer::Person, need, k, |_| None, |_| String::new())
                .expect("claim");
            assert!(matches!(filed, Wrote::New(_)), "reason: claim_not_filed");
        }
        let hands = Arc::new(Hands {
            wall: AtomicI64::new(T0),
            boot: AtomicU64::new(1_000_000),
            free: Mutex::new(Some(5 * GB)),
            reads: AtomicUsize::new(0),
            on: AtomicBool::new(true),
        });
        let moves = Arc::new(Moves {
            db: Arc::clone(&db),
            store: Arc::clone(&store),
            n: AtomicUsize::new(0),
        });
        let keeper = keeper_of(&db, &hands);
        Here {
            db,
            store,
            hands,
            moves,
            keeper,
            _dir: dir,
        }
    }

    /// A span keeper on the hand clocks, no thread of its own (an aibd run).
    fn keeper_of(db: &Arc<FlowDb>, hands: &Arc<Hands>) -> Arc<Keeper> {
        let h = Arc::clone(hands);
        let wall: Wall = Arc::new(move || h.wall.load(Ordering::SeqCst));
        let k = Keeper::new(
            Arc::clone(db),
            Arc::new(FakeBoot(Arc::clone(hands))),
            wall,
            false,
        );
        k.start_join(true).expect("join");
        k
    }

    impl Here {
        /// The resource on the hand clocks, the stand-in disk and the stand-in step machine.
        fn resource(&self, threads: bool) -> Arc<Resource> {
            self.resource_with(Arc::clone(&self.keeper), threads)
        }

        fn resource_with(&self, keeper: Arc<Keeper>, threads: bool) -> Arc<Resource> {
            let (w, s, o) = (
                Arc::clone(&self.hands),
                Arc::clone(&self.hands),
                Arc::clone(&self.hands),
            );
            let space: Space = Arc::new(move || {
                s.reads.fetch_add(1, Ordering::SeqCst);
                lock(&s.free).map(|available| Disk {
                    total: 100 * GB,
                    available,
                })
            });
            let parts = Parts {
                db: Arc::clone(&self.db),
                store: Arc::clone(&self.store),
                keeper,
                space,
                wall: Arc::new(move || w.wall.load(Ordering::SeqCst)),
                on: Arc::new(move || o.on.load(Ordering::SeqCst)),
                mover: Arc::clone(&self.moves) as Arc<dyn Mover>,
            };
            Resource::new(parts, threads)
        }

        fn step(&self, item: &str) -> Step {
            let seat = if item == "dfi_a" {
                "seat_a1"
            } else {
                "seat_b1"
            };
            Step {
                item: item.to_owned(),
                who: format!("seat:{seat}"),
                from: "build".to_owned(),
                to: "review".to_owned(),
            }
        }

        /// `item`'s seat works in `build`, then the step to `review` meets too little space.
        fn held(&self, r: &Arc<Resource>, item: &str) -> Before {
            let step = self.step(item);
            self.keeper
                .open(&span_at(&step), SpanKind::Work)
                .expect("work");
            self.hands.pass(60_000);
            r.check_before_step(&step, true, None).expect("check")
        }

        fn state(&self, item: &str) -> Option<String> {
            let m = self.db.last_mark(item).expect("mark");
            m.map(|m| m.state)
        }

        fn spans(&self, item: &str) -> Vec<SpanRow> {
            self.db.spans_of(&run_of(item)).expect("spans")
        }

        fn kinds(&self, item: &str) -> Vec<String> {
            self.spans(item).into_iter().map(|s| s.kind).collect()
        }

        fn events(&self, kind: &str) -> usize {
            let all = self.store.events_after(0, 1000).expect("events");
            all.iter().filter(|e| e.event_type == kind).count()
        }

        fn all_events(&self) -> usize {
            self.store.events_after(0, 1000).expect("events").len()
        }

        fn marks(&self) -> i64 {
            let c = rusqlite::Connection::open(self.db.path()).expect("raw");
            c.query_row("SELECT COUNT(*) FROM resource_marks", [], |r| r.get(0))
                .expect("count")
        }
    }

    fn room_of(need_gb: u64, free_gb: Option<u64>) -> Room {
        Room {
            need: need_gb * GB,
            free: free_gb.map(|f| f * GB),
        }
    }

    // DFF-R23 (6.2.2 §2.1, aeb5c 6.2 M1) room again while a rollback of its project runs: the
    // task waits on, no mark written and no step moved; the look after its end lets it go
    #[test]
    fn room_again_under_a_rollback_moves_nothing() {
        let h = here();
        let r = h.resource(false);
        h.held(&r, "dfi_a");
        let before = h.marks();
        *lock(&h.hands.free) = Some(20 * GB);
        let roll = aib_store::flow::NewRollback {
            id: "dfj_1".to_owned(),
            project: "dfp_1".to_owned(),
            item: "dfi_b".to_owned(),
            undo_of: None,
            b: "b".repeat(40),
            h: "c".repeat(40),
            c: "d".repeat(40),
            list_sha256: "e".repeat(64),
            who: PAGE.to_owned(),
            at: AT.to_owned(),
            nth: None,
        };
        assert!(h.db.begin_rollback(roll).expect("begin").is_ok());
        let looked = r.recheck("dfi_a").expect("look");
        assert!(
            matches!(looked, Looked::Short(_)),
            "reason: resumed_under_a_rollback"
        );
        assert_eq!(h.marks(), before);
        assert_eq!(h.moves.n.load(Ordering::SeqCst), 0);
        let end = aib_store::flow::RollbackEndRow {
            id: "dfj_1:end".to_owned(),
            rollback: "dfj_1".to_owned(),
            result: aib_store::flow::ROLLBACK_STOPPED.to_owned(),
            snapshot: None,
            made: None,
            reason: None,
            at: AT.to_owned(),
        };
        assert!(h.db.end_rollback(end).expect("end"));
        let looked = r.recheck("dfi_a").expect("look");
        assert!(matches!(looked, Looked::Resumed), "reason: left_waiting");
        assert_eq!(h.moves.n.load(Ordering::SeqCst), 1);
    }

    /// (18992 on b3f151afa6 L2) two tasks of one seat held for space: its time is the last one's,
    /// and however often the steps of others move the spans, no new one is written.
    #[test]
    fn one_seat_held_twice_waits_for_one_of_them() {
        let h = here();
        let r = h.resource(false);
        h.held(&r, "dfi_a");
        let second = Step {
            item: "dfi_b".to_owned(),
            ..h.step("dfi_a")
        };
        let held = r.check_before_step(&second, true, None).expect("check");
        assert!(matches!(held, Before::Held(_)), "precondition");
        let spans = || [h.kinds("dfi_a"), h.kinds("dfi_b")];
        let stood = spans();
        assert_eq!(stood[1], ["wait_resource"], "precondition");
        for _ in 0..3 {
            r.spans_moved();
        }
        assert_eq!(spans(), stood, "reason: back_and_forth");
    }

    /// End the thread: the plugin off for it, a kick, joined.
    fn stop(h: &Here, r: &Arc<Resource>) {
        h.hands.on.store(false, Ordering::SeqCst);
        r.kick();
        r.join_timer();
        h.hands.on.store(true, Ordering::SeqCst);
    }

    /// 等資源 (做法 r2 §C 怎麼試): needs 10 GB, 5 GB free → held, 差 5 GB; 20 GB free and
    /// 「再看一次」 → it goes on and the time has a wait-for-space span; the space not readable →
    /// held, 讀不到空間.
    #[test]
    fn too_little_space_holds_the_task_and_room_again_lets_it_go_on() {
        let h = here();
        let r = h.resource(false);
        let held = h.held(&r, "dfi_a");
        let room = room_of(10, Some(5));
        assert_eq!(held, Before::Held(room), "reason: not_held");
        assert_eq!(
            room.short().map(short_tenths),
            Some(50),
            "reason: not_5_gb_short"
        );
        assert_eq!(h.state("dfi_a").as_deref(), Some(MARK_WAITING));
        assert_eq!(h.kinds("dfi_a"), ["work", "wait_resource"]);
        let view = view_of(&h.db, "dfi_a").expect("view").expect("held");
        assert_eq!(view["short_gb"], json!(5.0), "reason: short_not_shown");
        assert_eq!(view["need_gb"], json!(10.0));
        let mut p = json!({ "state": "wait_resource" });
        add_view(&mut p, Some(view));
        assert_eq!(p["state"], "wait_resource");
        assert_eq!(p["resource"]["state"], MARK_WAITING);
        // 再看一次 with 20 GB free: it goes on, the wait for space ended, the step moved
        h.hands.pass(120_000);
        h.hands.free(Some(20));
        assert_eq!(r.recheck("dfi_a").expect("recheck"), Looked::Resumed);
        assert_eq!(h.state("dfi_a").as_deref(), Some(MARK_RESUMED));
        let spans = h.spans("dfi_a");
        assert_eq!(h.kinds("dfi_a"), ["work", "wait_resource"]);
        assert_eq!(
            spans[1].ms,
            Some(120_000),
            "reason: wait_resource_not_timed"
        );
        assert_eq!(h.events(STEP_MOVED), 1, "reason: no_step_moved");
        assert!(view_of(&h.db, "dfi_a").expect("view").is_none());
        // a step with room goes on, nothing written
        let marks = h.marks();
        assert_eq!(
            r.check_before_step(&h.step("dfi_a"), true, None)
                .expect("go"),
            Before::Go
        );
        assert_eq!(h.marks(), marks);
        // the space not readable: held (R25), 讀不到空間
        h.hands.free(None);
        let unread = h.held(&r, "dfi_b");
        assert_eq!(unread, Before::Held(room_of(10, None)));
        let view = view_of(&h.db, "dfi_b").expect("view").expect("held");
        assert!(view["free_gb"].is_null() && view["short_gb"].is_null());
        assert_eq!(Looked::Short(room_of(1, None)).json("x")["readable"], false);
    }

    /// 差 N GB (aeb5c N2): rounded up to a tenth, never 0; a claim's GB in bytes.
    #[test]
    fn short_is_rounded_up_to_a_tenth_and_never_zero() {
        assert_eq!(short_tenths(0), 1);
        assert_eq!(short_tenths(1), 1);
        assert_eq!(short_tenths(TENTH_GB), 1);
        assert_eq!(short_tenths(TENTH_GB + 1), 2);
        assert_eq!(short_tenths(5 * GB), 50);
        assert_eq!(gb_of_tenths(short_tenths(1)), 0.1);
        assert_eq!(need_bytes(10.0), Some(10_000_000_000));
        assert_eq!(need_bytes(0.5), Some(500_000_000));
        assert_eq!(need_bytes(0.1), Some(100_000_000));
        for bad in [
            0.0,
            -1.0,
            f64::NAN,
            f64::INFINITY,
            NEED_GB_MAX + 1.0,
            1e-10,
            0.09,
        ] {
            assert_eq!(need_bytes(bad), None, "{bad}");
        }
    }

    /// 1: nobody waits → `active()` 0; a task waits → 1; it goes on → 0.
    #[test]
    fn the_timer_is_there_only_while_a_task_waits() {
        let _one = serial();
        let h = here();
        let r = h.resource(true);
        assert_eq!(active(), 0, "reason: timer_with_nobody_waiting");
        h.held(&r, "dfi_a");
        assert_eq!(active(), 1, "reason: no_timer_while_waiting");
        h.hands.free(Some(20));
        assert_eq!(r.recheck("dfi_a").expect("recheck"), Looked::Resumed);
        r.join_timer();
        assert_eq!(active(), 0, "reason: timer_after_the_last_left");
        assert!(!r.timer_running());
    }

    /// 2: the space is back and the timer wakes once → the task goes on, a wait-for-space span
    /// in its time, `dev_flow.step.moved`.
    #[test]
    fn a_wake_with_room_again_moves_the_task_on() {
        let _one = serial();
        let h = here();
        let r = h.resource(true);
        h.held(&r, "dfi_a");
        until("timer_not_waiting", || r.settled());
        h.hands.pass(300_000);
        h.hands.free(Some(20));
        r.nudge();
        until("timer_not_done", || r.settled());
        assert_eq!(
            h.state("dfi_a").as_deref(),
            Some(MARK_RESUMED),
            "reason: not_resumed"
        );
        assert_eq!(h.kinds("dfi_a"), ["work", "wait_resource"]);
        assert_eq!(h.spans("dfi_a")[1].ms, Some(300_000));
        assert_eq!(h.events(STEP_MOVED), 1, "reason: no_step_moved");
        r.join_timer();
        assert_eq!(active(), 0);
    }

    /// 3: a wake while the space is still short writes nothing (no event, no span, no mark) and
    /// is one wakeup.
    #[test]
    fn a_wake_still_short_writes_nothing() {
        let _one = serial();
        let h = here();
        let r = h.resource(true);
        h.held(&r, "dfi_a");
        until("timer_not_waiting", || r.settled());
        let (events, spans, marks) = (h.all_events(), h.spans("dfi_a").len(), h.marks());
        let woke = DEV_FLOW_RESOURCE_WAIT.wakeups();
        h.hands.pass(300_000);
        r.nudge();
        until("timer_not_back", || r.settled());
        assert_eq!(
            DEV_FLOW_RESOURCE_WAIT.wakeups(),
            woke + 1,
            "reason: not_one_wake"
        );
        assert_eq!(h.all_events(), events, "reason: event_while_short");
        assert_eq!(h.spans("dfi_a").len(), spans, "reason: span_while_short");
        assert_eq!(h.marks(), marks, "reason: mark_while_short");
        assert_eq!(h.state("dfi_a").as_deref(), Some(MARK_WAITING));
        assert_eq!(active(), 1);
        stop(&h, &r);
        assert_eq!(active(), 0);
    }

    /// 4: the wall clock past 24 h → 等你按 with the 24 h and what is short, one `dev_flow.ask`;
    /// nobody else waits, `active()` back to 0.
    #[test]
    fn twenty_four_hours_on_the_wall_clock_turn_the_task_to_waiting_for_you() {
        let _one = serial();
        let h = here();
        let r = h.resource(true);
        h.held(&r, "dfi_a");
        until("timer_not_waiting", || r.settled());
        // the Mac slept: only the wall clock moved
        h.hands.wall.fetch_add(24 * HOUR, Ordering::SeqCst);
        r.nudge();
        until("timer_not_done", || r.settled());
        assert_eq!(
            h.state("dfi_a").as_deref(),
            Some(MARK_ASKED),
            "reason: not_asked_at_24h"
        );
        assert_eq!(h.events(ASK), 1, "reason: no_ask");
        let ev = h.store.events_of_types(&[ASK], 10).expect("events");
        assert_eq!(ev[0].payload["why"], ASK_RESOURCE);
        assert_eq!(ev[0].payload["short_gb"], json!(5.0));
        assert!(ev[0].payload.get("name").is_none());
        assert_eq!(h.kinds("dfi_a"), ["work", "wait_resource", "wait"]);
        let mut p = json!({ "state": "waiting" });
        add_view(&mut p, view_of(&h.db, "dfi_a").expect("view"));
        assert_eq!(p["state"], STATE_WAITING_YOU, "reason: not_waiting_for_you");
        assert_eq!(p["resource"]["short_gb"], json!(5.0));
        r.join_timer();
        assert_eq!(active(), 0, "reason: timer_after_the_ask");
        // after that, only 再看一次 looks again
        h.hands.free(Some(20));
        assert_eq!(r.recheck("dfi_a").expect("recheck"), Looked::Resumed);
    }

    /// 5: a wake reads the space and takes the resume path, nothing else: the step machine's
    /// stand-in is the only way on, and nothing but its step move is written to the events.
    #[test]
    fn a_wake_reads_the_space_and_takes_the_resume_path_only() {
        let h = here();
        let r = h.resource(false);
        h.held(&r, "dfi_a");
        h.held(&r, "dfi_b");
        let events = h.all_events();
        let reads = h.hands.reads();
        assert!(!r.wake(), "reason: wrote_while_short");
        assert_eq!(h.hands.reads(), reads + 2, "reason: not_one_read_a_task");
        assert_eq!(h.moves.n.load(Ordering::SeqCst), 0);
        h.hands.free(Some(20));
        assert!(r.wake());
        assert_eq!(h.hands.reads(), reads + 4);
        assert_eq!(
            h.moves.n.load(Ordering::SeqCst),
            2,
            "reason: not_the_resume_path"
        );
        assert_eq!(
            h.all_events(),
            events + 2,
            "reason: more_than_the_step_moves"
        );
        assert_eq!(h.events(STEP_MOVED), 2);
        // the plugin off: a wake reads nothing at all
        h.hands.on.store(false, Ordering::SeqCst);
        let reads = h.hands.reads();
        assert!(!r.wake());
        assert_eq!(h.hands.reads(), reads);
    }

    /// 6: two tasks wait and aibd stops; one is past its 24 h when it starts again → that one
    /// turns to 等你按 at once, the other begins the timer, read from the file.
    #[test]
    fn a_restart_reads_the_waiting_tasks_from_the_file() {
        let _one = serial();
        let h = here();
        let before = h.resource(false);
        h.held(&before, "dfi_a");
        h.hands.pass(20 * HOUR);
        h.held(&before, "dfi_b");
        drop(before);
        // stopped five hours: A waited 25 h, B 5 h
        h.hands.pass(5 * HOUR);
        let k2 = keeper_of(&h.db, &h.hands);
        let r = h.resource_with(k2, true);
        assert_eq!(active(), 0);
        r.at_start();
        assert_eq!(
            h.state("dfi_a").as_deref(),
            Some(MARK_ASKED),
            "reason: restart_not_read"
        );
        assert_eq!(h.state("dfi_b").as_deref(), Some(MARK_WAITING));
        assert_eq!(h.events(ASK), 1);
        assert_eq!(active(), 1, "reason: restart_did_not_begin");
        assert!(r.timer_running());
        stop(&h, &r);
        assert_eq!(active(), 0);
    }

    /// 7 (aeb5c L1): A waits from t0, B from t0 + 10 h; past A's 24 h → A asked and B still
    /// watched (`active()` 1); B's space back and a wake → B goes on, `active()` 0.
    #[test]
    fn after_one_task_turns_to_you_the_other_is_still_watched() {
        let _one = serial();
        let h = here();
        let r = h.resource(true);
        h.held(&r, "dfi_a");
        h.hands.pass(10 * HOUR);
        h.held(&r, "dfi_b");
        until("timer_not_waiting", || r.settled());
        h.hands.pass(14 * HOUR);
        r.nudge();
        until("timer_not_back", || r.settled());
        assert_eq!(h.state("dfi_a").as_deref(), Some(MARK_ASKED));
        assert_eq!(h.state("dfi_b").as_deref(), Some(MARK_WAITING));
        assert!(r.timer_running(), "reason: b_not_watched");
        assert_eq!(active(), 1, "reason: b_not_watched");
        h.hands.free(Some(20));
        r.nudge();
        until("timer_not_done", || r.settled());
        assert_eq!(
            h.state("dfi_b").as_deref(),
            Some(MARK_RESUMED),
            "reason: b_not_resumed"
        );
        assert_eq!(
            h.state("dfi_a").as_deref(),
            Some(MARK_ASKED),
            "reason: a_looked_at"
        );
        r.join_timer();
        assert_eq!(active(), 0);
    }

    /// N1 (aeb5c): the plugin off → the timer gone, the task still waiting; on again → it
    /// begins again and the task's time has its wait for space back.
    #[test]
    fn the_plugin_off_ends_the_timer_and_on_begins_it_again() {
        let _one = serial();
        let h = here();
        let r = h.resource(true);
        h.held(&r, "dfi_a");
        assert_eq!(active(), 1);
        h.hands.on.store(false, Ordering::SeqCst);
        r.plugin_switched(false);
        h.keeper.plugin_switched(false).expect("spans off");
        r.join_timer();
        assert_eq!(active(), 0, "reason: timer_while_off");
        assert_eq!(
            h.state("dfi_a").as_deref(),
            Some(MARK_WAITING),
            "reason: task_let_go"
        );
        h.hands.pass(60_000);
        h.hands.on.store(true, Ordering::SeqCst);
        r.plugin_switched(true);
        h.keeper.plugin_switched(true).expect("spans on");
        assert_eq!(active(), 1, "reason: not_begun_again");
        assert_eq!(
            h.kinds("dfi_a"),
            ["work", "wait_resource", "interrupted", "wait_resource"],
            "reason: wait_not_back"
        );
        stop(&h, &r);
        assert_eq!(active(), 0);
    }

    /// 「再看一次」 is the page's act: plugin off is 409, a key it does not take 400, the answer
    /// what the look saw.
    #[test]
    fn the_recheck_act_looks_once_and_says_what_it_saw() {
        let h = here();
        let r = h.resource(false);
        h.held(&r, "dfi_a");
        let page = |on: bool, body: &Value, n: usize| -> Said {
            let tell = std::cell::RefCell::new(None);
            let cx = crate::dev_flow_api::Cx {
                on,
                opened: Ok(Arc::clone(&h.db)),
                store: &h.store,
                window: &crate::dev_flow_api::AibdWindow,
                tell: &tell,
                steps: None,
            };
            let fresh = crate::dev_flow_api::Fresh {
                id: format!("dfx_{n}"),
                now: AT.to_owned(),
            };
            crate::dev_flow_api::recheck_answer_with(&cx, PAGE, body, fresh, Some(&r))
        };
        let body = |key: &str| json!({ "type": crate::dev_flow_api::ITEM_RECHECK, "item": "dfi_a", "idem_key": key });
        let off = page(false, &body("k0"), 0).expect_err("off");
        assert_eq!(off.code, "plugin_off");
        let mut extra = body("k1");
        extra["need_gb"] = json!(1);
        assert_eq!(
            page(true, &extra, 1).expect_err("extra").code,
            "unknown_field"
        );
        let (_, short) = page(true, &body("k2"), 2).expect("short");
        assert_eq!(short["looked"], "short");
        assert_eq!(short["short_gb"], json!(5.0));
        h.hands.free(Some(20));
        let (_, again) = page(true, &body("k2"), 3).expect("again");
        assert_eq!(again, short, "reason: not_the_first_answer");
        let (_, went) = page(true, &body("k3"), 4).expect("went");
        assert_eq!(went["looked"], "resumed");
    }
}
