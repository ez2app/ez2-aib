//! AI Dev Flow's card of one item (FLOW 3.3.2 做法 r3 §3; 9A's card, top to bottom).
//!
//! `GET /api/v1/dev-flow/items/{id}/card`: the page's and the start-up token's (a seat's token
//! is refused by the guard, as the tree's). **Nothing is kept for it**: each part is worked out
//! from the tree, the draft, the steps, the spans and the tickets at that moment.
//!
//! - **A part with nothing to say is not in the answer** (9A 「不留一排 —」); never a 0 or an
//!   empty list in its place.
//! - 真人需求 (`ask`) is the rows of the draft the breakdown names for the item. One that names
//!   none has those of the nearest item above that does, with `from_parent` true and `from` that
//!   item: one added by hand under a small item too. No item above names any: no `ask`, nothing
//!   is guessed. A draft or a row of it that cannot be read is said in the log.
//! - 走到哪一站 (`stations`) of a task is each cell of the version its last step was taken under,
//!   with how often it was entered, how often sent back to, and how long was worked and waited
//!   there; `passed_by`: a later cell was entered and this one never was. Of an item with tasks
//!   under it: how many of them stand in each cell now.
//! - A span still running has no length yet: `since` says when it began, the page counts.
//! - The times of 基本資料 are of every cell worked, one that only an older version of the
//!   rulebook has too: the stations may add up to less. Of an item with tasks under it, those
//!   put aside count in neither the estimate nor the times; `est_missing` says how many of the
//!   others have no estimate.
//! - The parts are read one after another, not as one moment: an event of the item while the
//!   page reads means it reads once more, and an answer to an earlier read never takes the place
//!   of a later one's.
//! - What each seat took (3.3.4) is the last part ([`crate::dev_flow_usage`]): of an item with
//!   tasks under it, those put aside count there, unlike in 基本資料.
//! - There is nothing here to move an item with: a cell is left by its tickets alone (1.2).

use crate::api::AppState;
use crate::dev_flow::{gate, not_finished, opened, plugin_on, read_failed, Opened};
use crate::dev_flow_api::{item_of, no_item, Said, RUN_PREFIX};
use crate::dev_flow_board::{ai_json, is_under, rows_of, Row, STATE_CANCELLED, STATE_DONE};
use crate::dev_flow_rulebook as rb;
use crate::dev_flow_time::kind_of;
use crate::dev_flow_usage::{usage_of, TurnOf};
use aib_core::flowrec::SpanKind;
use aib_store::flow::custom::custom_id_of;
use aib_store::flow::layers::Layer;
use aib_store::flow::notes::NOTE_WAKES;
use aib_store::flow::{
    Cell, DraftRow, FlowDb, ItemRow, Role, Snapshot, SpanRow, SplitView, StepRow,
};
use aib_store::Store;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashMap};

/// The rulebook an item goes by: the version its last step was taken under, or the latest of
/// the one it follows when no step was.
struct Walk {
    rulebook: String,
    version: i64,
    cells: Vec<Cell>,
}

impl Walk {
    fn at(&self, key: &str) -> Option<usize> {
        self.cells.iter().position(|c| c.key == key)
    }
}

fn walk_of(
    db: &FlowDb,
    snap: &Snapshot,
    item: &str,
    last: Option<&StepRow>,
) -> aib_store::Result<Option<Walk>> {
    let Some(s) = last else {
        let found = rb::rulebook_of_item(snap, item).and_then(|(rulebook, _)| {
            let (version, cells) = rb::latest_cells(snap, &rulebook)?;
            Some(Walk {
                rulebook,
                version,
                cells,
            })
        });
        return Ok(found);
    };
    let v = db.rulebook_version(&s.ruleset, Some(s.ruleset_version))?;
    let cells = v.and_then(|v| aib_store::flow::cells_of_json(&v.cells_json));
    Ok(cells.map(|cells| Walk {
        rulebook: s.ruleset.clone(),
        version: s.ruleset_version,
        cells,
    }))
}

/// What spans add up to, each kind its own; a running one has no length and adds nothing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Spent {
    worked: i64,
    waited: i64,
    stopped: i64,
}

impl Spent {
    fn add(&mut self, s: &SpanRow) {
        self.count(kind_of(&s.kind), s.ms.unwrap_or(0));
    }

    pub(crate) fn count(&mut self, kind: SpanKind, ms: i64) {
        match kind {
            SpanKind::Work => self.worked += ms,
            SpanKind::Wait | SpanKind::WaitResource => self.waited += ms,
            SpanKind::Interrupted => self.stopped += ms,
            SpanKind::Unknown => {}
        }
    }

    pub(crate) fn add_all(&mut self, x: Spent) {
        self.worked += x.worked;
        self.waited += x.waited;
        self.stopped += x.stopped;
    }

    pub(crate) fn put(self, v: &mut Map<String, Value>) {
        let all = [
            ("worked_ms", self.worked),
            ("waited_ms", self.waited),
            ("stopped_ms", self.stopped),
        ];
        for (k, ms) in all.into_iter().filter(|(_, ms)| *ms > 0) {
            v.insert(k.to_owned(), json!(ms));
        }
    }
}

/// Puts `x` in `v` unless it says nothing (null, or an empty list).
fn put(v: &mut Map<String, Value>, k: &str, x: Value) {
    let empty = x.is_null() || x.as_array().is_some_and(Vec::is_empty);
    if !empty {
        v.insert(k.to_owned(), x);
    }
}

/// The steps that went back: from a cell to one before it in `walk`.
fn went_back<'a>(walk: &Walk, steps: &'a [StepRow]) -> Vec<&'a StepRow> {
    let back = |s: &&StepRow| match (walk.at(&s.from_cell), walk.at(&s.to_cell)) {
        (Some(from), Some(to)) => to < from,
        _ => false,
    };
    steps.iter().filter(back).collect()
}

/// How the card names the cell `key` of a rulebook's version `cells`: its key, its kind, and for
/// a cell the person made the person's own name of it now. One not in `cells`: its key alone.
pub(crate) fn named(
    db: &FlowDb,
    cells: &[Cell],
    key: &str,
) -> aib_store::Result<Map<String, Value>> {
    let mut v = Map::new();
    v.insert("cell".to_owned(), json!(key));
    if let Some(c) = cells.iter().find(|c| c.key == key) {
        v.insert("kind".to_owned(), json!(c.kind));
    }
    if let Some(id) = custom_id_of(cells, key) {
        let body = db.custom_version(id, None)?.map(|r| r.body_json);
        let body: Value = serde_json::from_str(&body.unwrap_or_default()).unwrap_or_default();
        put(&mut v, "name", body["name"].clone());
    }
    Ok(v)
}

/// The cell the task `item` stands in, by the version its last step was taken under.
pub(crate) fn standing(db: &FlowDb, item: &str) -> aib_store::Result<Option<Map<String, Value>>> {
    let Some(s) = db.last_step(item)? else {
        return Ok(None);
    };
    let v = db.rulebook_version(&s.ruleset, Some(s.ruleset_version))?;
    let cells = v.and_then(|v| aib_store::flow::cells_of_json(&v.cells_json));
    named(db, &cells.unwrap_or_default(), &s.to_cell).map(Some)
}

/// A task's cells in the order of its rulebook.
fn stations_of(
    db: &FlowDb,
    walk: &Walk,
    steps: &[StepRow],
    spans: &[SpanRow],
    own: &[Value],
) -> aib_store::Result<Vec<Value>> {
    let begun = steps.first().map(|s| s.from_cell.as_str());
    let entered = |key: &str| {
        let into = steps.iter().filter(|s| s.to_cell == key).count();
        into + usize::from(begun == Some(key))
    };
    let now = steps.last().map(|s| s.to_cell.as_str());
    let furthest = walk.cells.iter().rposition(|c| entered(&c.key) > 0);
    let back = went_back(walk, steps);
    let mut out = Vec::with_capacity(walk.cells.len());
    for (i, c) in walk.cells.iter().enumerate() {
        let mut v = named(db, &walk.cells, &c.key)?;
        let times = entered(&c.key);
        if times > 0 {
            v.insert("times".to_owned(), json!(times));
        } else if furthest.is_some_and(|f| i < f) {
            v.insert("passed_by".to_owned(), json!(true));
        }
        if now == Some(c.key.as_str()) {
            v.insert("now".to_owned(), json!(true));
        }
        let sent = back.iter().filter(|s| s.to_cell == c.key).count();
        if sent > 0 {
            v.insert("sent_back".to_owned(), json!(sent));
        }
        let mut spent = Spent::default();
        for s in spans.iter().filter(|s| s.cell == c.key) {
            spent.add(s);
            if s.end_at.is_none() {
                v.insert(
                    "since".to_owned(),
                    json!({ "at": s.start_at, "kind": s.kind }),
                );
            }
        }
        spent.put(&mut v);
        // 2.4.6 §6: an own cell is shown by what came of it, not by having been in it
        if let Some(came) = own.iter().find(|o| o["cell"] == c.key) {
            v.insert("came".to_owned(), came.clone());
        }
        out.push(Value::Object(v));
    }
    Ok(out)
}

/// How many of `tasks` stand in each cell now: the cells of `walk` first, in its order, then
/// those of another rulebook by key. One key in two rulebooks may be two cells: each its own
/// line. Done ones and those with no step yet have their own count.
fn places_of(walk: Option<&Walk>, tasks: &[&Row<'_>]) -> Value {
    let done = tasks.iter().filter(|r| r.state == STATE_DONE).count();
    let mut not_begun = 0;
    let mut at: Vec<(Map<String, Value>, usize)> = Vec::new();
    for r in tasks.iter().filter(|r| r.state != STATE_DONE) {
        let Some(c) = &r.at else {
            not_begun += 1;
            continue;
        };
        match at.iter_mut().find(|(x, _)| x == c) {
            Some((_, n)) => *n += 1,
            None => at.push((c.clone(), 1)),
        }
    }
    let place = |c: &Map<String, Value>| {
        let key = c["cell"].as_str().unwrap_or_default();
        let i = walk.and_then(|w| w.at(key)).unwrap_or(usize::MAX);
        (i, key.to_owned())
    };
    at.sort_by_key(|(c, _)| place(c));
    let cells: Vec<Value> = at
        .into_iter()
        .map(|(mut c, n)| {
            c.insert("tasks".to_owned(), json!(n));
            Value::Object(c)
        })
        .collect();
    json!({ "done": done, "not_begun": not_begun, "total": tasks.len(), "cells": cells })
}

/// The items above `item`, the top one first.
fn above<'a>(by_id: &HashMap<&str, &'a ItemRow>, item: &ItemRow) -> Vec<&'a ItemRow> {
    let mut out: Vec<&ItemRow> = Vec::new();
    let mut at = item.parent.as_deref();
    while let Some(i) = at.and_then(|p| by_id.get(p).copied()) {
        if out.iter().any(|x| x.id == i.id) {
            break;
        }
        out.push(i);
        at = i.parent.as_deref();
    }
    out.reverse();
    out
}

/// The item's number in the tree (2.4.1): the place of each level among its siblings.
fn number_of(items: &[ItemRow], up: &[&ItemRow], item: &ItemRow) -> String {
    let place = |i: &ItemRow| {
        let before = |x: &&ItemRow| x.parent == i.parent && x.ord < i.ord;
        (items.iter().filter(before).count() + 1).to_string()
    };
    let mut all: Vec<String> = up.iter().map(|i| place(i)).collect();
    all.push(place(item));
    all.join(".")
}

/// The points the breakdown names for `item` itself (`kept` as `kept_of` gives it).
pub(crate) fn points_of(kept: &HashMap<String, Value>, item: &str) -> Vec<String> {
    let rows = kept.get(item).and_then(|k| k["from_rows"].as_array());
    let ids = rows.into_iter().flatten().filter_map(Value::as_str);
    ids.map(str::to_owned).collect()
}

/// The draft the breakdown now is of, with its rows; one that is not there or cannot be read is
/// said in the log: it is not the same as nothing said.
pub(crate) fn draft_now(
    db: &FlowDb,
    view: &SplitView,
) -> aib_store::Result<Option<(DraftRow, Vec<Value>)>> {
    let Some(b) = &view.breakdown else {
        return Ok(None);
    };
    let (project, version) = (&view.project.id, b.draft_version);
    let Some(draft) = db.draft(project, version)? else {
        tracing::warn!(project = %project, version, "dev-flow: a breakdown's draft is not there");
        return Ok(None);
    };
    let rows = serde_json::from_str(&draft.rows_json).unwrap_or_else(|e| {
        tracing::warn!(error = %e, project = %project, version, "dev-flow: draft rows not read");
        Vec::new()
    });
    Ok(Some((draft, rows)))
}

/// 真人需求: the draft's rows the breakdown names for `item`, or for the nearest above.
fn ask_of(
    db: &FlowDb,
    view: &SplitView,
    up: &[&ItemRow],
    item: &ItemRow,
) -> aib_store::Result<Option<Value>> {
    let Some(b) = &view.breakdown else {
        return Ok(None);
    };
    let kept = crate::dev_flow_split::kept_of(Some(b));
    let named = |i: &ItemRow| points_of(&kept, &i.id);
    let mut near = std::iter::once(item).chain(up.iter().rev().copied());
    let Some((from, ids)) = near.find_map(|i| Some((i, named(i))).filter(|(_, n)| !n.is_empty()))
    else {
        return Ok(None);
    };
    let Some((draft, all)) = draft_now(db, view)? else {
        return Ok(None);
    };
    let mut rows = Vec::new();
    for id in &ids {
        let Some(r) = all.iter().find(|r| r["point"] == id.as_str()) else {
            tracing::warn!(item = %from.id, point = %id, "dev-flow: a named row not in the draft");
            continue;
        };
        let mut v = Map::new();
        for k in ["point", "text", "quote", "said_by", "at"] {
            put(&mut v, k, r[k].clone());
        }
        rows.push(Value::Object(v));
    }
    if rows.is_empty() {
        return Ok(None);
    }
    let mut v = Map::new();
    v.insert("from".to_owned(), json!(from.id));
    v.insert("from_parent".to_owned(), json!(from.id != item.id));
    v.insert("draft_version".to_owned(), json!(b.draft_version));
    v.insert("rows".to_owned(), json!(rows));
    put(
        &mut v,
        "part",
        kept.get(&from.id)
            .map_or(Value::Null, |k| k["part"].clone()),
    );
    if let Some(l) = &draft.lock {
        v.insert("agreed".to_owned(), json!({ "by": l.who, "at": l.at }));
    }
    Ok(Some(Value::Object(v)))
}

/// 基本資料. `tasks` are those under it (none: it is a task itself).
fn basics_of(
    db: &FlowDb,
    store: &Store,
    view: &SplitView,
    item: &ItemRow,
    tasks: &[&Row<'_>],
) -> aib_store::Result<Map<String, Value>> {
    let mut v = Map::new();
    for (k, role) in [("write", Role::Write), ("review", Role::Review)] {
        let seats = db.seats(&item.id, role)?;
        let seats: Vec<Value> = seats.iter().map(|s| ai_json(store, s)).collect();
        put(&mut v, k, json!(seats));
    }
    let of: Vec<&str> = if tasks.is_empty() {
        vec![item.id.as_str()]
    } else {
        tasks.iter().map(|r| r.item.id.as_str()).collect()
    };
    let est = if tasks.is_empty() {
        item.est_min
    } else {
        let known = tasks.iter().filter_map(|r| r.item.est_min);
        Some(known.sum::<i64>()).filter(|m| *m > 0)
    };
    put(&mut v, "est_min", json!(est));
    let missing = tasks.iter().filter(|r| r.item.est_min.is_none()).count();
    if est.is_some() && missing > 0 {
        v.insert("est_missing".to_owned(), json!(missing));
    }
    let mut spent = Spent::default();
    let mut last: Option<String> = None;
    for id in of {
        for s in db.spans_of(&format!("{RUN_PREFIX}{id}"))? {
            spent.add(&s);
        }
        last = last.max(db.last_step(id)?.map(|s| s.at));
    }
    spent.put(&mut v);
    put(&mut v, "last_at", json!(last));
    let mut needs = Vec::new();
    for p in view
        .prereqs
        .iter()
        .filter(|p| p.active && p.item == item.id)
    {
        if let Some(n) = view.items.iter().find(|i| i.id == p.needs) {
            needs.push(json!({ "id": n.id, "name": n.name, "done": db.done(&n.id)? }));
        }
    }
    put(&mut v, "needs", json!(needs));
    let back = crate::dev_flow_steps::sent_back(db, &item.id)?;
    let tests: Vec<Value> = item
        .tests
        .iter()
        .map(|t| {
            let mut line = json!({ "n": t.n, "text": t.text });
            if let Some((_, times)) = back.iter().find(|(n, _)| *n == t.n) {
                line["sent_back"] = json!(times);
            }
            line
        })
        .collect();
    put(&mut v, "tests", json!(tests));
    Ok(v)
}

/// The card of `id`, worked out now; none: it is not in its project's tree now.
fn card_of(
    db: &FlowDb,
    store: &Store,
    item: &ItemRow,
    turn_of: TurnOf<'_>,
) -> aib_store::Result<Option<Value>> {
    let Some(view) = db.split_view(&item.project)? else {
        return Ok(None);
    };
    let rows = rows_of(db, &view.items, &view.broken)?;
    let Some(row) = rows.iter().find(|r| r.item.id == item.id) else {
        return Ok(None);
    };
    let item = row.item;
    let by_id: HashMap<&str, &ItemRow> = view.items.iter().map(|i| (i.id.as_str(), i)).collect();
    let up = above(&by_id, item);
    let has_under = |id: &str| view.items.iter().any(|i| i.parent.as_deref() == Some(id));
    // the tasks under it, not put aside
    let tasks: Vec<&Row<'_>> = rows
        .iter()
        .filter(|r| r.state != STATE_CANCELLED && r.task)
        .filter(|r| is_under(&by_id, r.item, &item.id))
        .collect();
    let snap = db.snapshot()?;
    let steps = db.steps_of(&item.id)?;
    let walk = walk_of(db, &snap, &item.id, steps.last())?;
    let mut v = Map::new();
    v.insert("id".to_owned(), json!(item.id));
    v.insert("project".to_owned(), json!(item.project));
    v.insert("name".to_owned(), json!(item.name));
    v.insert("level".to_owned(), json!(item.level));
    put(&mut v, "layer", json!(row.layer.map(Layer::as_str)));
    v.insert("task".to_owned(), json!(row.task));
    v.insert("rev".to_owned(), json!(item.rev));
    v.insert(
        "number".to_owned(),
        json!(number_of(&view.items, &up, item)),
    );
    v.insert("state".to_owned(), json!(row.state));
    v.insert("dot".to_owned(), json!(row.dot.as_str()));
    let layer_of = |id: &str| {
        let row = rows.iter().find(|r| r.item.id == id);
        row.and_then(|r| r.layer).map(Layer::as_str)
    };
    let trail = up.iter().map(|i| {
        let mut u = json!({ "id": i.id, "name": i.name, "level": i.level });
        if let Some(l) = layer_of(&i.id) {
            u["layer"] = json!(l);
        }
        u
    });
    put(&mut v, "up", trail.collect());
    let aside = crate::dev_flow_split::aside_of(item, &view.defers);
    put(&mut v, "aside", json!(aside));
    put(&mut v, "ask", json!(ask_of(db, &view, &up, item)?));
    let mut basics = basics_of(db, store, &view, item, &tasks)?;
    if let Some(w) = &walk {
        let book = snap.rulebooks.iter().find(|r| r.id == w.rulebook);
        let name = rb::name_now(&snap, &w.rulebook);
        let builtin = book.is_some_and(|r| r.builtin);
        basics.insert(
            "rulebook".to_owned(),
            json!({ "id": w.rulebook, "name": name, "builtin": builtin, "version": w.version }),
        );
    }
    if has_under(&item.id) {
        if !tasks.is_empty() {
            v.insert("places".to_owned(), places_of(walk.as_ref(), &tasks));
        }
    } else if let Some(w) = &walk {
        if let Some(i) = steps.last().and_then(|s| w.at(&s.to_cell)) {
            let mut at = named(db, &w.cells, &w.cells[i].key)?;
            at.insert("n".to_owned(), json!(i + 1));
            at.insert("of".to_owned(), json!(w.cells.len()));
            v.insert("at".to_owned(), Value::Object(at));
        }
        let spans = db.spans_of(&format!("{RUN_PREFIX}{}", item.id))?;
        let own = crate::dev_flow_not_run::Came::new(db, &snap).of(&item.id)?;
        let stations = stations_of(db, w, &steps, &spans, &own)?;
        put(&mut v, "stations", json!(stations));
        let back = went_back(w, &steps).len();
        if back > 0 {
            basics.insert("sent_back".to_owned(), json!(back));
        }
    }
    v.insert("basics".to_owned(), Value::Object(basics));
    let mut below = Vec::new();
    for r in &rows {
        if r.item.parent.as_deref() != Some(item.id.as_str()) {
            continue;
        }
        let mut b = json!({
            "id": r.item.id,
            "name": r.item.name,
            "level": r.item.level,
            "state": r.state,
            "dot": r.dot.as_str(),
        });
        if let Some(l) = r.layer {
            b["layer"] = json!(l.as_str());
        }
        if let Some(at) = &r.at {
            b["at"] = json!(at);
        }
        below.push(b);
    }
    put(&mut v, "below", json!(below));
    let notes = db.notes_on(&item.id)?;
    let vain = if notes.iter().any(|(_, with)| with.is_empty()) {
        crate::dev_flow_notes::told_in_vain(db, store, &db.writers_under(&item.id)?)?
    } else {
        BTreeSet::new()
    };
    let notes = notes.iter().map(|(n, with)| {
        let mut v = crate::dev_flow_notes::with_json(n, with);
        if with.is_empty() && vain.contains(&n.id) {
            v["woken"] = json!(NOTE_WAKES);
        }
        v
    });
    put(&mut v, "notes", notes.collect());
    // itself and every task under it, those put aside too: what they took is spent
    let mut of = vec![item.id.as_str()];
    let under = rows
        .iter()
        .filter(|r| r.task && is_under(&by_id, r.item, &item.id));
    of.extend(under.map(|r| r.item.id.as_str()));
    put(&mut v, "usage", json!(usage_of(db, store, &of, turn_of)?));
    Ok(Some(Value::Object(v)))
}

/// The card's answer, or 404 `not_found` (one the latest breakdown left out too).
pub(crate) fn card_answer(
    on: bool,
    opened: Opened,
    store: &Store,
    id: &str,
    turn_of: TurnOf<'_>,
) -> Said {
    let db = gate(on, opened)?;
    let item = item_of(&db, id)?;
    let card = card_of(&db, store, &item, turn_of).map_err(read_failed)?;
    Ok((StatusCode::OK, card.ok_or_else(no_item)?))
}

/// `GET /api/v1/dev-flow/items/{id}/card`.
pub async fn card(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let store = st.store.clone();
    let sessions = st.sessions.clone();
    let read = move || {
        let turn_of = |seat: &str| sessions.turn_of(seat).map(|t| t.started_at);
        card_answer(plugin_on(), opened(), &store, &id, &turn_of)
    };
    let got = tokio::task::spawn_blocking(read).await;
    match got.unwrap_or_else(|_| Err(not_finished())) {
        Ok((status, v)) => (status, Json(v)).into_response(),
        Err(r) => r.into_response(),
    }
}
