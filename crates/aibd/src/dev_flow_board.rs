//! AI Dev Flow's left tree and its board of every project (FLOW 3.3.1, 3.3.6 做法 r3 §1, §2,
//! §7; 18992 r1 / r2, aeb5c r1 / r2 / r3). Three reads, the page's and the start-up token's (a
//! seat's token is refused by the guard):
//!
//! - `GET /api/v1/dev-flow/projects/{id}/tree`: every item of a project in the tree's order
//!   (each parent before what is under it, siblings by place), each with its state (`running`,
//!   `done`, `cancelled`), its dot (`done`, `working`, `waiting`, `idle`), what it is in the
//!   tree (`layer`, and `task`), its progress (an item with tasks under it: done of all) or cell
//!   (a task), and the AI that writes it; the project's own progress; its proposals (3.3.5), one
//!   under an item an older breakdown left `stale` (3.3.6).
//! - `GET /api/v1/dev-flow/board`: every project as `GET /api/v1/dev-flow/projects` gives it,
//!   with its tab (`waiting` first, then `running`, `done`, `cancelled`), its station, the
//!   stations it has been through, tasks done of tasks, the AIs working now, its last step's
//!   time and what waits for the person, and every AI that ever filed a ticket on it
//!   (`ai_ever`: seat, persona's name, last time; the latest first; 39ac5 r40).
//! - `GET /api/v1/dev-flow/projects/{id}/waiting`: what the board counts of one project, each
//!   thing listed ([`crate::dev_flow_waiting`], 3.3.5 r3 M2).
//!
//! **Nothing is kept for these** (3A 最後一條): each answer is worked out from the items, the
//! step moves, the tickets, the time spans, the roles and the proposals at that moment. A field
//! with nothing to say is left out (9A 「不留一排 —」): no `cell` before a first step, no `ai`
//! with nobody named, no `last_at` before a first step.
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
use crate::dev_flow_seats::Places;
use crate::dev_flow_waiting::{counts, list_json, Reads, Unread, Waiting};
use aib_core::flowrec::SpanKind;
use aib_store::flow::{
    layers::{Broken, Layer, Layers},
    FlowDb, ItemRow, ProjectRow, ProposalRow, SpanRow, SPLIT_LEVEL_MAX,
};
use aib_store::Store;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// The board's station of a project once a step moved, and once every small item is done.
pub const STATION_DEV: &str = "dev";
pub const STATION_DONE: &str = "done";
/// A row's state, the left tree's tabs (執行中、完成、取消).
pub const STATE_RUNNING: &str = "running";
pub const STATE_DONE: &str = "done";
pub const STATE_CANCELLED: &str = "cancelled";
/// The board's tab of a project with something waiting for the person (等你, shown first).
pub const TAB_WAITING: &str = "waiting";
/// What `unreadable` names when a project's own tree or steps are not read.
const TREE: &str = "tree";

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

/// Persona uid → its name now (the cards as the page shows them); empty: each seat's own name.
pub(crate) type Names = HashMap<String, String>;

/// One AI that worked on a project: its seat, its persona's name now (else the seat's name, the
/// persona's when it opened; null when neither is known: never the seat id, R23) and its last
/// ticket's time.
fn ai_ever_json(store: &Store, names: &Names, seat: &str, at: &str) -> Value {
    let uid = match store.seat_meta(seat) {
        Ok(m) => m.and_then(|m| m.persona_uid),
        Err(e) => {
            tracing::warn!(error = %e, "dev-flow: a seat's persona not read");
            None
        }
    };
    let name = uid
        .and_then(|u| names.get(&u).cloned())
        .or_else(|| store.seat(seat).ok().flatten().map(|s| s.name));
    json!({ "seat": seat, "persona_name": name, "at": at })
}

/// The dot of a task from its progress: waiting of any kind is gold, a span at work or a step
/// taken is blue, nothing yet is hollow. Held for room on the disk is waiting whoever's span runs
/// (afb95 on fe76c4627 L1), where it still stands there and is `going`, not put aside (18992 on
/// b3f151afa6 L1).
fn task_dot(db: &FlowDb, item: &str, begun: bool, going: bool) -> aib_store::Result<Dot> {
    if going && crate::dev_flow_resource::held_here(db, item)? {
        return Ok(Dot::Waiting);
    }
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
            task_dot(db, &item.id, at.is_some(), state == STATE_RUNNING)?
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
    // 9ad07 Q1 (DESIGN-r40-council-autoitem r4): a 「對話討論」 item is not in the tree read
    let (chat, _) = db.chat_hidden().map_err(read_failed)?;
    let items: Vec<ItemRow> = t
        .items
        .iter()
        .filter(|i| !chat.contains(&i.id))
        .cloned()
        .collect();
    let rows = rows_of(&db, &items, &t.broken).map_err(read_failed)?;
    let snap = db.snapshot().map_err(read_failed)?;
    let mut came = crate::dev_flow_not_run::Came::new(&db, &snap);
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let mut v = row_json(&db, store, r).map_err(read_failed)?;
        // 2.4.6 §6: what came of its own cells; the page shows every one that is no pass
        if r.task && r.at.is_some() {
            let own = came.of(&r.item.id).map_err(read_failed)?;
            let none = came.untold(&r.item.id, &own);
            if !none.is_empty() {
                v["own_none"] = json!(none);
            }
            if !own.is_empty() {
                v["own"] = json!(own);
            }
        }
        out.push(v);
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

/// One project on the board, and what of it waits for the person; the kind not read: the rest of
/// the row is said all the same.
fn board_row(
    r: &Reads<'_>,
    p: &ProjectRow,
    open: &[SpanRow],
    names: &Names,
) -> aib_store::Result<(Value, Result<Vec<Waiting>, Unread>)> {
    let (db, store) = (r.db, r.store);
    let tree = db.tree(&p.id)?.map(|t| (t.items, t.broken));
    let (items, broken) = tree.unwrap_or_default();
    let rows = rows_of(db, &items, &broken)?;
    let (done, total) = tasks_done(&rows);
    let top: Vec<&Row<'_>> = rows.iter().filter(|r| r.item.level == 1).collect();
    let cancelled = !top.is_empty() && top.iter().all(|r| r.state == STATE_CANCELLED);
    let open_top: Vec<&&Row<'_>> = top.iter().filter(|r| r.state != STATE_CANCELLED).collect();
    let all_done = !open_top.is_empty() && open_top.iter().all(|r| r.state == STATE_DONE);
    let list = crate::dev_flow_waiting::of_project(r, p, &rows);
    let waiting = list.as_ref().map_or(0, Vec::len);
    let tab = if cancelled {
        STATE_CANCELLED
    } else if waiting > 0 {
        // before 完成: a rollback that stopped is of work all accepted (afb95 on 91bba8274 L2)
        TAB_WAITING
    } else if all_done {
        STATE_DONE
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
    v["walked"] = json!(crate::dev_flow_waiting::walked(db, &p.id)?);
    v["done"] = json!(done);
    v["total"] = json!(total);
    v["ai"] = json!(ai);
    // 39ac5 r40: every AI that ever filed a ticket here, the latest first
    let ever: Vec<Value> = db
        .seats_ever(&p.id)?
        .iter()
        .map(|(seat, at)| ai_ever_json(store, names, seat, at))
        .collect();
    v["ai_ever"] = json!(ever);
    match &list {
        Ok(all) => {
            v["waiting"] = counts(all);
            v["waiting_total"] = json!(waiting);
        }
        Err(e) => {
            e.log();
            v["unreadable"] = json!(e.kind);
        }
    }
    if let Some(at) = last_at {
        v["last_at"] = json!(at);
    }
    Ok((v, list))
}

/// [`waiting_answer_at`] on a machine whose places are not known.
#[cfg(test)]
pub(crate) fn waiting_answer(on: bool, opened: Opened, store: &Store, id: &str) -> Said {
    waiting_answer_at(on, opened, store, &Places::default(), id)
}

/// `GET /api/v1/dev-flow/projects/{id}/waiting`'s answer, or 404: what the board counts, listed.
pub(crate) fn waiting_answer_at(
    on: bool,
    opened: Opened,
    store: &Store,
    places: &Places,
    id: &str,
) -> Said {
    let db = gate(on, opened)?;
    let projects = db.projects().map_err(read_failed)?;
    let Some(p) = projects.iter().find(|p| p.id == id) else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    };
    let reads = Reads::new(&db, store, places).map_err(read_failed)?;
    let open = db.open_spans().map_err(read_failed)?;
    let (row, list) = board_row(&reads, p, &open, &Names::new()).map_err(read_failed)?;
    let mut v = match list {
        Ok(all) => list_json(&all),
        Err(e) => json!({ "unreadable": e.kind }),
    };
    v["project"] = json!(p.id);
    v["station_now"] = row["station_now"].clone();
    v["walked"] = row["walked"].clone();
    let now = row["station_now"].as_str().unwrap_or_default();
    let at = if [STATION_DEV, STATION_DONE].contains(&now) {
        now
    } else {
        let tree = db.tree(id).map_err(read_failed)?;
        let items = tree.is_some_and(|t| !t.items.is_empty());
        crate::dev_flow_waiting::before_dev(&db, p, items).map_err(read_failed)?
    };
    v["at"] = json!(at);
    v["working"] = json!(row["ai"].as_array().map_or(0, Vec::len));
    let back = crate::dev_flow_seats::called_back(&db, id, &open).map_err(read_failed)?;
    v["call_back"] = json!(back);
    Ok((StatusCode::OK, v))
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

/// A project whose tree or steps were not read: no number and no station, never 0 (R25).
fn unread_row(p: &ProjectRow) -> Value {
    let mut v = crate::dev_flow::project_json(p);
    v["tab"] = json!(STATE_RUNNING);
    v["unreadable"] = json!(TREE);
    v
}

/// The board's order: by tab; in one, what was not read first, then the most waiting, then the
/// last step (none: when it was made), the latest first.
fn board_order(a: &Value, b: &Value) -> std::cmp::Ordering {
    let text = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let rank = |v: &Value| tab_rank(&text(v, "tab"));
    let read = |v: &Value| v.get("unreadable").is_none();
    let n = |v: &Value| v["waiting_total"].as_u64();
    let when = |v: &Value| {
        let last = text(v, "last_at");
        if last.is_empty() {
            text(v, "created_at")
        } else {
            last
        }
    };
    let tab = rank(a).cmp(&rank(b)).then(read(a).cmp(&read(b)));
    tab.then(n(b).cmp(&n(a)))
        .then_with(|| when(b).cmp(&when(a)))
}

/// `GET /api/v1/dev-flow/board`'s answer, in [`board_order`]. A project that cannot be read is a
/// row that says so, and the others are listed as ever (3.3.5 r3a).
#[cfg(test)]
pub(crate) fn board_answer(on: bool, opened: Opened, store: &Store) -> Said {
    board_answer_named(on, opened, store, &Places::default(), &Names::new())
}

/// [`board_answer`] with the personas' names now (`ai_ever`'s `persona_name`).
pub(crate) fn board_answer_named(
    on: bool,
    opened: Opened,
    store: &Store,
    places: &Places,
    names: &Names,
) -> Said {
    let db = gate(on, opened)?;
    // 9ad07 Q1 (DESIGN-r40-council-autoitem r4): the default 「共同對話」 is not on the board
    let (_, hidden) = db.chat_hidden().map_err(read_failed)?;
    let mut projects = db.projects().map_err(read_failed)?;
    projects.retain(|p| !hidden.contains(&p.id));
    let open = db.open_spans().map_err(read_failed)?;
    let reads = Reads::new(&db, store, places).map_err(read_failed)?;
    let mut all = Vec::with_capacity(projects.len());
    for p in &projects {
        all.push(match board_row(&reads, p, &open, names) {
            Ok((row, _)) => row,
            Err(e) => {
                tracing::warn!(error = %e, "dev-flow: a project of the board not read");
                unread_row(p)
            }
        });
    }
    all.sort_by(board_order);
    Ok((StatusCode::OK, json!({ "projects": all })))
}

pub(crate) fn said(s: Said) -> Response {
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

/// `GET /api/v1/dev-flow/projects/{id}/waiting`.
pub async fn waiting(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let (store, places) = (st.store.clone(), Places::now(&st.sessions));
    let read = move || waiting_answer_at(plugin_on(), opened(), &store, &places, &id);
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}

/// `GET /api/v1/dev-flow/board`.
pub async fn board(State(st): State<AppState>) -> Response {
    let (store, personas) = (st.store.clone(), st.personas.clone());
    let places = Places::now(&st.sessions);
    let read = move || {
        let names: Names = crate::personas::shown_cards(personas.as_ref())
            .into_iter()
            .map(|c| (c.uid, c.name))
            .collect();
        board_answer_named(plugin_on(), opened(), &store, &places, &names)
    };
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}

#[cfg(test)]
mod tests {
    use super::*;

    // BRD1 what was not read is found at the top of its tab, after 等你
    #[test]
    fn a_project_not_read_comes_right_after_what_waits() {
        let row = |id: &str, tab: &str, at: &str| json!({ "id": id, "tab": tab, "last_at": at });
        let mut unread = row("c", STATE_RUNNING, "");
        unread["unreadable"] = json!(TREE);
        let mut most = row("a", TAB_WAITING, "1");
        most["waiting_total"] = json!(2);
        let mut all = [
            row("d", STATE_RUNNING, "9"),
            unread,
            row("e", STATE_DONE, "9"),
            row("b", TAB_WAITING, "9"),
            most,
        ];
        all.sort_by(board_order);
        let ids: Vec<&str> = all.iter().filter_map(|v| v["id"].as_str()).collect();
        assert_eq!(ids, ["a", "b", "c", "d", "e"], "reason: unread_lost");
    }
}
