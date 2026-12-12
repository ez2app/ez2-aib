//! AI Dev Flow's left tree and its board of every project (FLOW 3.3.1, 3.3.6 做法 r3 §1, §2,
//! §7; 18992 r1 / r2, aeb5c r1 / r2 / r3). Two reads, the page's and the start-up token's (a
//! seat's token is refused by the guard):
//!
//! - `GET /api/v1/dev-flow/projects/{id}/tree`: every item of a project in the tree's order
//!   (each parent before what is under it, siblings by place), each with its state (`running`,
//!   `done`, `cancelled`), its dot (`done`, `working`, `waiting`, `idle`), what it is in the
//!   tree (`layer`, and `task`), its progress (an item with tasks under it: done of all) or cell
//!   (a task), and the AI that writes it; the project's own progress; its proposals (3.3.5), one
//!   under an item an older breakdown left `stale` (3.3.6).
//! - `GET /api/v1/dev-flow/board`: every project as `GET /api/v1/dev-flow/projects` gives it,
//!   with its tab (`waiting` first, then `running`, `done`, `cancelled`), its station, tasks
//!   done of tasks, the AIs working now, its last step's time and what waits for the person.
//!
//! **Nothing is kept for these** (3A 最後一條): each answer is worked out from the items, the
//! step moves, the tickets, the time spans, the roles and the proposals at that moment. A field
//! with nothing to say is left out (9A 「不留一排 —」): no `cell` before a first step, no `ai`
//! with nobody named, no `last_at` before a first step. 「等資源超過 30 分鐘」 and 「遇事不決」
//! have no key until 3.4.4 and 2.5 bring them (做法 r3 §7: no key, not 0).
//!
//! **An AI is its brand and seat id**: the brand is the seat's provider when it is one AIB 2.0
//! knows ([`aib_seatopen::AIB2_BRANDS`]); otherwise, or for a seat never opened, `brand` is null
//! and the page writes 未知品牌 alone, never the seat id (R23). Never a 「?」 (9A).
//!
//! The page reads these only when it is shown and an event of the project comes (R13, R15).

use crate::api::AppState;
use crate::dev_flow::{gate, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::{Said, RUN_PREFIX};
use crate::dev_flow_card::standing;
use crate::dev_flow_resume::{marks, progress_of, TaskState};
use crate::dev_flow_rulebook::names_cell;
use aib_core::flowrec::SpanKind;
use aib_store::flow::{
    layers::{Broken, Layer, Layers},
    FlowDb, ItemRow, ProjectRow, ProposalRow, SpanRow, TicketKind, TicketRow, SPLIT_LEVEL_MAX,
};
use aib_store::Store;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

/// The board's station of a project once a step moved, and once every small item is done.
pub const STATION_DEV: &str = "dev";
pub const STATION_DONE: &str = "done";
/// A row's state, the left tree's tabs (執行中、完成、取消).
pub const STATE_RUNNING: &str = "running";
pub const STATE_DONE: &str = "done";
pub const STATE_CANCELLED: &str = "cancelled";
/// The board's tab of a project with something waiting for the person (等你, shown first).
pub const TAB_WAITING: &str = "waiting";

/// The most items a row names as still empty.
const EMPTY_NAMED: usize = 5;

/// A dot of the folded tree (綠做完、藍進行中、金等待、空心還沒開始).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dot {
    Idle,
    Working,
    Waiting,
    Done,
}

impl Dot {
    pub fn as_str(self) -> &'static str {
        match self {
            Dot::Idle => "idle",
            Dot::Working => "working",
            Dot::Waiting => "waiting",
            Dot::Done => "done",
        }
    }
}

/// One row of the tree as worked out now.
pub(crate) struct Row<'a> {
    pub(crate) item: &'a ItemRow,
    pub(crate) state: &'static str,
    pub(crate) dot: Dot,
    /// The cell it stands in, as its card names it; none: no step yet.
    pub(crate) at: Option<Map<String, Value>>,
    /// What it is in the tree, and whether it is a task ([`Layers`], 3.3.6).
    pub(crate) layer: Option<Layer>,
    pub(crate) task: bool,
    done: usize,
    total: usize,
    /// The names of the items under it, not tasks and not put aside, with nothing left under them.
    empty: Vec<String>,
}

/// A seat as the page shows it: its id and its brand, null when AIB 2.0 does not know it.
pub(crate) fn ai_json(store: &Store, seat: &str) -> Value {
    let known = |p: &str| aib_seatopen::AIB2_BRANDS.contains(&p);
    let brand = match store.seat_meta(seat) {
        Ok(Some(m)) if known(&m.provider) => Some(m.provider),
        Ok(_) => None,
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow: a seat's brand not read");
            None
        }
    };
    json!({ "seat": seat, "brand": brand })
}

/// The dot of a task from its progress: waiting of any kind is gold, a span at work or a step
/// taken is blue, nothing yet is hollow.
fn task_dot(db: &FlowDb, item: &str, begun: bool) -> aib_store::Result<Dot> {
    let p = progress_of(db, item, marks())?;
    Ok(match p.state {
        TaskState::Working => Dot::Working,
        TaskState::Waiting
        | TaskState::WaitingBack
        | TaskState::WaitingCallback
        | TaskState::Interrupted
        | TaskState::WaitResource => Dot::Waiting,
        TaskState::Idle | TaskState::Unknown if begun => Dot::Working,
        TaskState::Idle | TaskState::Unknown => Dot::Idle,
    })
}

/// Every item of `items` in the tree's order: each parent before what is under it, siblings by
/// place (`items` as [`FlowDb::tree`] reads them).
fn in_tree_order(items: &[ItemRow]) -> Vec<&ItemRow> {
    let mut out = Vec::with_capacity(items.len());
    let kids = |p: Option<&str>| {
        let mut k: Vec<&ItemRow> = items.iter().filter(|i| i.parent.as_deref() == p).collect();
        k.sort_by_key(|i| i.ord);
        k
    };
    // depth first: the stack holds the rows still to write, the next one last
    let mut stack: Vec<&ItemRow> = kids(None).into_iter().rev().collect();
    while let Some(i) = stack.pop() {
        out.push(i);
        stack.extend(kids(Some(i.id.as_str())).into_iter().rev());
    }
    out
}

/// The rows of a project's items, worked out now.
pub(crate) fn rows_of<'a>(
    db: &FlowDb,
    items: &'a [ItemRow],
    broken: &Broken,
) -> aib_store::Result<Vec<Row<'a>>> {
    let layers = Layers::of(items, broken);
    let aside = db.aside_now()?;
    let by_id: HashMap<&str, &ItemRow> = items.iter().map(|i| (i.id.as_str(), i)).collect();
    let order = in_tree_order(items);
    let mut rows: Vec<Row<'a>> = Vec::with_capacity(order.len());
    for item in order {
        let state = if layers.out(item, &aside) {
            STATE_CANCELLED
        } else if db.done(&item.id)? {
            STATE_DONE
        } else {
            STATE_RUNNING
        };
        let at = standing(db, &item.id)?;
        let task = layers.is_task(item);
        let dot = if state == STATE_DONE {
            Dot::Done
        } else if task || at.is_some() {
            task_dot(db, &item.id, at.is_some())?
        } else {
            Dot::Idle
        };
        rows.push(Row {
            item,
            state,
            dot,
            at,
            layer: layers.layer(item),
            task,
            done: 0,
            total: 0,
            empty: Vec::new(),
        });
    }
    // what is no task and has nothing left to do under it, of any layer: it keeps what is above
    // it from being done (18992 on fda665d43 L1)
    let left = |r: &&Row<'_>| r.state != STATE_CANCELLED;
    let bare = |m: &&Row<'_>| {
        let mut under = rows.iter().filter(left);
        let open = !m.task && m.state == STATE_RUNNING;
        open && !under.any(|r| is_under(&by_id, r.item, &m.item.id))
    };
    let bare: Vec<&ItemRow> = rows.iter().filter(bare).map(|r| r.item).collect();
    // the dot and progress of what is no task from the tasks under it (not put aside)
    for at in 0..rows.len() {
        if rows[at].task {
            continue;
        }
        let under = |r: &Row<'_>| is_under(&by_id, r.item, &rows[at].item.id);
        let tasks: Vec<(&'static str, Dot)> = rows
            .iter()
            .filter(|r| r.task && r.state != STATE_CANCELLED && under(r))
            .map(|r| (r.state, r.dot))
            .collect();
        let done = tasks.iter().filter(|(s, _)| *s == STATE_DONE).count();
        let not_done = tasks.iter().filter(|(_, d)| *d != Dot::Done);
        let most = not_done.map(|(_, d)| *d).max();
        let top = &rows[at].item.id;
        let empty = bare.iter().filter(|i| is_under(&by_id, i, top));
        let empty = empty.map(|i| i.name.clone()).take(EMPTY_NAMED).collect();
        let row = &mut rows[at];
        row.empty = empty;
        row.done = done;
        row.total = tasks.len();
        if row.dot != Dot::Done && row.total > 0 {
            row.dot = most.unwrap_or(Dot::Idle);
        }
    }
    Ok(rows)
}

/// Whether `item` sits somewhere under `top`.
pub(crate) fn is_under(by_id: &HashMap<&str, &ItemRow>, item: &ItemRow, top: &str) -> bool {
    let mut at = item.parent.as_deref();
    let mut steps: i64 = 0;
    while let Some(p) = at {
        if p == top {
            return true;
        }
        steps += 1;
        if steps > SPLIT_LEVEL_MAX {
            return false;
        }
        at = by_id.get(p).and_then(|i| i.parent.as_deref());
    }
    false
}

/// A project's tasks not put aside: (done, all).
fn tasks_done(rows: &[Row<'_>]) -> (usize, usize) {
    let open = |r: &&Row<'_>| r.task && r.state != STATE_CANCELLED;
    let all: Vec<&Row<'_>> = rows.iter().filter(open).collect();
    let done = all.iter().filter(|r| r.state == STATE_DONE).count();
    (done, all.len())
}

fn row_json(db: &FlowDb, store: &Store, r: &Row<'_>) -> aib_store::Result<Value> {
    let i = r.item;
    let mut v = json!({
        "id": i.id,
        "parent": i.parent,
        "level": i.level,
        "ord": i.ord,
        "name": i.name,
        "rev": i.rev,
        "state": r.state,
        "dot": r.dot.as_str(),
        "task": r.task,
    });
    if let Some(l) = r.layer {
        v["layer"] = json!(l.as_str());
    }
    if r.total > 0 {
        v["progress"] = json!({ "done": r.done, "total": r.total });
    }
    // every task done and still not done: what it waits for (18992 on 690b3721f L2)
    if r.state == STATE_RUNNING && r.done == r.total && !r.empty.is_empty() {
        v["empty"] = json!(r.empty);
    }
    if let Some(at) = &r.at {
        v["at"] = json!(at);
    }
    if let Some(seat) = db.writer(&i.id)? {
        v["ai"] = ai_json(store, &seat);
    }
    Ok(v)
}

/// A proposal not taken yet whose item is not in the tree now (broken down again since): it can
/// be neither changed nor accepted, and waits for nobody (3.3.6).
fn stale(items: &[ItemRow], q: &ProposalRow) -> bool {
    q.accepted.is_none() && !items.iter().any(|i| i.id == q.parent)
}

/// `GET /api/v1/dev-flow/projects/{id}/tree`'s answer, or 404.
pub(crate) fn tree_answer(on: bool, opened: Opened, store: &Store, id: &str) -> Said {
    let db = gate(on, opened)?;
    let Some(t) = db.tree(id).map_err(read_failed)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    };
    let rows = rows_of(&db, &t.items, &t.broken).map_err(read_failed)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(row_json(&db, store, r).map_err(read_failed)?);
    }
    let (done, total) = tasks_done(&rows);
    let proposals = db.proposals_of(id).map_err(read_failed)?;
    let shown = |q: &ProposalRow| {
        let mut v = crate::dev_flow_api::proposal_json(q);
        if stale(&t.items, q) {
            v["stale"] = json!(true);
        }
        v
    };
    // proposed again since under the same name: the old one is not listed
    let again = |n: usize, q: &ProposalRow| {
        stale(&t.items, q) && proposals[n + 1..].iter().any(|x| x.name == q.name)
    };
    let left = proposals.iter().enumerate().filter(|(n, q)| !again(*n, q));
    let proposals: Vec<Value> = left.map(|(_, q)| shown(q)).collect();
    Ok((
        StatusCode::OK,
        json!({
            "project": t.project.id,
            "tree_rev": t.project.tree_rev,
            "progress": { "done": done, "total": total },
            "rows": out,
            "proposals": proposals,
        }),
    ))
}

/// Whether the person is waited for to accept `item` (等驗收): in `lookback` with its reviews
/// in (合回 lit; a task that only waits there for its siblings to hand in is not yet), its
/// latest done ticket with no verdict after it. A 你審 cell's verdict names its `cell` and is
/// not the 驗收 (afb95 2.2 L1, the rule `dev_flow_rulebook::accepted` reads).
fn awaits_acceptance(db: &FlowDb, item: &ItemRow) -> aib_store::Result<bool> {
    let Some(step) = db.last_step(&item.id)? else {
        return Ok(false);
    };
    if step.to_cell != crate::dev_flow_steps::LOOKBACK {
        return Ok(false);
    }
    let review = crate::dev_flow_steps::review_view(db, &item.id)?;
    if review["lit"] != json!(true) {
        return Ok(false);
    }
    let tickets = db.tickets_of(&item.id)?;
    let done = TicketKind::Done.as_str();
    let Some(last_done) = tickets.iter().rposition(|t| t.kind == done) else {
        return Ok(false);
    };
    let verdict = TicketKind::Verdict.as_str();
    let accepting = |t: &TicketRow| t.kind == verdict && !names_cell(&t.body);
    Ok(!tickets[last_done..].iter().any(accepting))
}

/// Whether `item` waits at the 問你 before the person's own cell (2.4.4 §2A): its last step
/// entered one, in the version that step was taken under.
fn awaits_yes(db: &FlowDb, item: &ItemRow) -> aib_store::Result<bool> {
    let Some(step) = db.last_step(&item.id)? else {
        return Ok(false);
    };
    let cells = db
        .rulebook_version(&step.ruleset, Some(step.ruleset_version))?
        .and_then(|v| aib_store::flow::cells_of_json(&v.cells_json))
        .unwrap_or_default();
    let at = cells.iter().position(|c| c.key == step.to_cell);
    Ok(at.is_some_and(|i| aib_store::flow::custom::guarded_at(&cells, i).is_some()))
}

/// One project on the board.
fn board_row(
    db: &FlowDb,
    store: &Store,
    p: &ProjectRow,
    open: &[SpanRow],
) -> aib_store::Result<Value> {
    let tree = db.tree(&p.id)?.map(|t| (t.items, t.broken));
    let (items, broken) = tree.unwrap_or_default();
    let rows = rows_of(db, &items, &broken)?;
    let (done, total) = tasks_done(&rows);
    let top: Vec<&Row<'_>> = rows.iter().filter(|r| r.item.level == 1).collect();
    let cancelled = !top.is_empty() && top.iter().all(|r| r.state == STATE_CANCELLED);
    let open_top: Vec<&&Row<'_>> = top.iter().filter(|r| r.state != STATE_CANCELLED).collect();
    let all_done = !open_top.is_empty() && open_top.iter().all(|r| r.state == STATE_DONE);
    // 等你: each kind its own count, from the tables now
    let mut accept = 0;
    let mut guard = 0;
    for r in rows.iter().filter(|r| r.state == STATE_RUNNING) {
        if awaits_yes(db, r.item)? {
            guard += 1;
        }
        if awaits_acceptance(db, r.item)? {
            accept += 1;
        }
    }
    let proposals = db.proposals_of(&p.id)?;
    // one under an item put aside, or of an older breakdown, can be accepted by nobody now
    let running = rows.iter().filter(|r| r.state == STATE_RUNNING);
    let running: HashSet<&str> = running.map(|r| r.item.id.as_str()).collect();
    let mine = proposals
        .iter()
        .filter(|q| running.contains(q.parent.as_str()));
    let agree = mine
        .filter(|q| q.accepted.is_none() && q.estimated())
        .count();
    let waiting = accept + agree + guard;
    let tab = if cancelled {
        STATE_CANCELLED
    } else if all_done {
        STATE_DONE
    } else if waiting > 0 {
        TAB_WAITING
    } else {
        STATE_RUNNING
    };
    let last_at = db.last_step_at(&p.id)?;
    let station = if all_done {
        STATION_DONE
    } else if last_at.is_some() {
        STATION_DEV
    } else {
        p.station.as_str()
    };
    // the AIs working now: a work span running on a task of this project
    let ours: Vec<String> = items
        .iter()
        .map(|i| format!("{RUN_PREFIX}{}", i.id))
        .collect();
    let mut seats: Vec<&str> = open
        .iter()
        .filter(|s| ours.contains(&s.run))
        .filter(|s| crate::dev_flow_time::kind_of(&s.kind) == SpanKind::Work)
        .filter_map(|s| s.who.strip_prefix("seat:"))
        .collect();
    seats.sort_unstable();
    seats.dedup();
    let ai: Vec<Value> = seats.iter().map(|s| ai_json(store, s)).collect();
    let mut v = crate::dev_flow::project_json(p);
    v["tab"] = json!(tab);
    v["station_now"] = json!(station);
    v["done"] = json!(done);
    v["total"] = json!(total);
    v["ai"] = json!(ai);
    v["waiting"] = json!({ "accept": accept, "agree": agree, "guard": guard });
    v["waiting_total"] = json!(waiting);
    if let Some(at) = last_at {
        v["last_at"] = json!(at);
    }
    Ok(v)
}

/// The order of the board's tabs: 等你 first.
fn tab_rank(tab: &str) -> usize {
    match tab {
        TAB_WAITING => 0,
        STATE_RUNNING => 1,
        STATE_DONE => 2,
        _ => 3,
    }
}

/// `GET /api/v1/dev-flow/board`'s answer: 等你 first (the most waiting first), then the others,
/// each tab by its last step, the latest first (a project with no step by when it was made).
pub(crate) fn board_answer(on: bool, opened: Opened, store: &Store) -> Said {
    let db = gate(on, opened)?;
    let projects = db.projects().map_err(read_failed)?;
    let open = db.open_spans().map_err(read_failed)?;
    let mut all = Vec::with_capacity(projects.len());
    for p in &projects {
        all.push(board_row(&db, store, p, &open).map_err(read_failed)?);
    }
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    all.sort_by(|a, b| {
        let rank = tab_rank(&text(a, "tab")).cmp(&tab_rank(&text(b, "tab")));
        let n = |v: &Value| v["waiting_total"].as_u64();
        let more = n(b).cmp(&n(a));
        let when = |v: &Value| {
            let last = text(v, "last_at");
            if last.is_empty() {
                text(v, "created_at")
            } else {
                last
            }
        };
        rank.then(more).then_with(|| when(b).cmp(&when(a)))
    });
    Ok((StatusCode::OK, json!({ "projects": all })))
}

fn said(s: Said) -> Response {
    match s {
        Ok((status, v)) => (status, Json(v)).into_response(),
        Err(r) => r.into_response(),
    }
}

/// `GET /api/v1/dev-flow/projects/{id}/tree`.
pub async fn tree(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let store = st.store.clone();
    let read = move || tree_answer(plugin_on(), opened(), &store, &id);
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}

/// `GET /api/v1/dev-flow/board`.
pub async fn board(State(st): State<AppState>) -> Response {
    let store = st.store.clone();
    let read = move || board_answer(plugin_on(), opened(), &store);
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}
