//! AI Dev Flow's rulebook as a graph (FLOW 2.3 做法 r3 §2-§8; aeb5c r1-r3, 18992 r1): aibd
//! reads the version, asks `aib_core::graph` where every cell and line goes, what can be
//! connected and how a round is painted, and answers the page with all of it. The page draws
//! what it is given and takes gestures; it never works out a place or a rule (做法 §0).
//!
//! - `GET /api/v1/dev-flow/rulebooks/{id}/graph[?version=n][&narrow=1]`: a version's cells,
//!   their places and lines ([`aib_core::graph::layout`]), the kinds the rulebook takes. Its
//!   free places are the latest saved row of the nearest version at or before it, carried by
//!   key (18992 r1 L2: [`aib_core::graph::carry`]; nothing written on a read).
//! - `GET /api/v1/dev-flow/rulebooks/{id}/graph/can-connect?from=&exit=ok|fail[&version=n]`:
//!   asked once when a drag starts (aeb5c r1 L1, 18992 r1 L3): every cell and whether the exit
//!   may land on it, by the same check an edit meets. A GET: it writes nothing.
//! - `GET /api/v1/dev-flow/items/{id}/graph[?narrow=1]`: a task's round painted (2.3.4,
//!   [`aib_core::graph::paint`]): a round that ended on the version of its last step, one
//!   running on the version its next step follows ([`version_to_draw`]).
//! - `act dev_flow_graph_layout_set` (the page only; a seat is 403): the free places of the
//!   latest version, checked ([`aib_core::graph::layout_ok`]; at most [`LAYOUT_BODY_MAX`]
//!   bytes), or `snap` to go back to snapped places. A layout is never a version.
//! - `GET /api/v1/power`: on battery, low power mode (aib-sys PW1), read only when a page asks
//!   and kept [`POWER_CACHE_SECS`] seconds for every page (ADR 0005 §4, aeb5c r2 M3): no timer,
//!   no event, nothing read while nobody asks.
//! - A rulebook's new version tells open graph pages `dev_flow.graph.version_bumped`
//!   ([`version_bumped`]; its own aggregate, so the rulebook's own event stays one a version).

use crate::api::AppState;
use crate::dev_flow::{
    body_sha, gate, not_finished, opened, plugin_on, read_failed, Opened, Refused,
};
use crate::dev_flow_api::{
    bad, check_idem, kept, kept_text, key_of, parse, rulebook_id_ok, said, wrote, Fresh, Said,
    RUN_PREFIX,
};
use crate::dev_flow_rulebook as rb;
use aib_core::flowrec::event::GRAPH_VERSION_BUMPED;
use aib_core::graph::{
    can_connect, carry, check, fail_of, kinds_for, layout, layout_ok, paint, spec, Edge, EdgeKind,
    ExitName, Exits, Fail, GraphKind, Label, Layout, Node, Now, Spent, Walked,
};
use aib_store::flow::{
    cells_of_json, exits_value, positions_of, rulebook_graph_ref, settings_value, Cell, FlowDb,
    LayoutRow, NewLayout, RulebookVersion, StepRow, LAYOUT_FREE, LAYOUT_SNAP,
};
use aib_store::{NewEvent, Store};
use axum::extract::{Path as UrlPath, Query};
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The page's act: a layout saved.
pub const LAYOUT_SET: &str = "dev_flow_graph_layout_set";
/// The largest body of [`LAYOUT_SET`] (18992 r1 L1).
pub const LAYOUT_BODY_MAX: usize = 4 * 1024;
/// The aggregate of [`GRAPH_VERSION_BUMPED`]: a graph's, not a rulebook's.
pub const AGGREGATE_GRAPH: &str = "dev_flow_graph";
/// A graph's aggregate id is this and its graph_ref.
pub const GRAPH_PREFIX: &str = "dev-flow:graph:";
/// How long a power reading is kept for every page (ADR 0005 §4: sampled when asked).
pub const POWER_CACHE_SECS: u64 = 5;

// ---- reading what was sent ----

fn refused_as(status: StatusCode, code: &'static str, message: &str) -> Refused {
    Refused::new(status, code, message)
}

fn no_rulebook() -> Refused {
    refused_as(StatusCode::NOT_FOUND, "not_found", "no such rulebook")
}

fn no_version() -> Refused {
    refused_as(StatusCode::NOT_FOUND, "not_found", "no such version")
}

/// A kept version that does not read: refused, never guessed (R25).
fn unreadable() -> Refused {
    tracing::warn!("dev-flow graph: a kept rulebook version does not read");
    refused_as(
        StatusCode::SERVICE_UNAVAILABLE,
        "dev_flow_unavailable",
        "a kept rulebook version does not read; see the log",
    )
}

pub(crate) fn query_ok(q: &HashMap<String, String>, takes: &[&str]) -> Result<(), Refused> {
    match q.keys().find(|k| !takes.contains(&k.as_str())) {
        Some(_) => Err(bad(
            "unknown_field",
            &format!("only {} are taken", takes.join(", ")),
        )),
        None => Ok(()),
    }
}

fn version_of(q: &HashMap<String, String>) -> Result<Option<i64>, Refused> {
    match q.get("version") {
        None => Ok(None),
        Some(n) => match n.parse::<i64>() {
            Ok(n) if n >= 1 => Ok(Some(n)),
            _ => Err(bad("invalid_request", "version is a number from 1")),
        },
    }
}

fn narrow_of(q: &HashMap<String, String>) -> Result<bool, Refused> {
    match q.get("narrow").map(String::as_str) {
        None | Some("0") => Ok(false),
        Some("1") => Ok(true),
        Some(_) => Err(bad("invalid_request", "narrow is 0 or 1")),
    }
}

/// A version of a rulebook and its cells (`version`; none: the latest), and the latest number.
fn version_cells(
    db: &FlowDb,
    id: &str,
    version: Option<i64>,
) -> Result<(RulebookVersion, Vec<Cell>, i64), Refused> {
    let latest = db.rulebook_version(id, None).map_err(read_failed)?;
    let latest = latest.ok_or_else(no_rulebook)?;
    let v = match version {
        None => latest.clone(),
        Some(n) => db
            .rulebook_version(id, Some(n))
            .map_err(read_failed)?
            .ok_or_else(no_version)?,
    };
    let cells = cells_of_json(&v.cells_json).ok_or_else(unreadable)?;
    Ok((v, cells, latest.version))
}

fn nodes(cells: &[Cell]) -> Vec<Node<'_>> {
    cells.iter().map(Cell::node).collect()
}

// ---- the answer's parts ----

fn label_json(l: &Label) -> Value {
    match l {
        Label::Made => Value::Null,
        Label::Key(k) => json!({ "key": k }),
        Label::Text(t) => json!({ "text": t }),
    }
}

fn edge_kind(k: EdgeKind) -> &'static str {
    match k {
        EdgeKind::Ok => "ok",
        EdgeKind::Result => "result",
        EdgeKind::Fail => "fail",
    }
}

fn edge_json(e: &Edge) -> Value {
    json!({
        "from": e.from,
        "to": e.to,
        "kind": edge_kind(e.kind),
        "label": e.label.as_ref().map_or(Value::Null, label_json),
        "retry": e.retry,
        "points": e.points.iter().map(|(x, y)| json!([x, y])).collect::<Vec<_>>(),
        "dashed": e.dashed,
        "lit": e.lit,
    })
}

fn fail_json(f: &Fail) -> Value {
    let e = Exits {
        fail: Some(f.clone()),
        ..Exits::default()
    };
    exits_value(&e)["fail"].clone()
}

/// A cell as the graph page shows it: as kept, with what its kind says and the failure in
/// force (written or the default).
fn cell_json(c: &Cell) -> Value {
    let s = spec(&c.kind);
    json!({
        "key": c.key,
        "kind": c.kind,
        "fixed": s.is_some_and(|s| s.fixed),
        "review": s.is_some_and(|s| s.review),
        "can_stop": s.is_some_and(|s| s.can_stop),
        "name_key": s.map(|s| s.name_key),
        "settings": settings_value(&c.settings),
        "exits": exits_value(&c.exits),
        "fail": fail_json(&fail_of(&c.kind, &c.exits)),
        "exit_joined": rb::exit_joined(&c.kind),
    })
}

/// A version's cells, each with the cells its failure may go to (2.3.5 §3: the list the page
/// offers; empty where the steps do not follow a written failure), by the check an edit meets.
fn cells_json(cells: &[Cell]) -> Vec<Value> {
    let ns = nodes(cells);
    cells
        .iter()
        .map(|c| {
            let mut v = cell_json(c);
            let table = rb::exit_joined(&c.kind)
                .then(|| can_connect(&ns, GraphKind::Rulebook, &c.key, ExitName::Fail))
                .flatten()
                .unwrap_or_default();
            let to: Vec<&str> = table
                .iter()
                .filter(|(_, r)| r.is_ok())
                .map(|(k, _)| *k)
                .collect();
            v["fail_to"] = json!(to);
            v
        })
        .collect()
}

/// The kinds a rulebook takes, with their settings' keys and limits: the page's left list, or
/// (`fixed`) the fixed cells that have settings.
fn palette_json(fixed: bool) -> Value {
    let all: Vec<Value> = kinds_for(GraphKind::Rulebook)
        .into_iter()
        .filter(|k| k.fixed == fixed && !(fixed && k.settings.is_empty()))
        .map(|k| {
            let settings: Vec<Value> = k
                .settings
                .iter()
                .map(|s| json!({ "key": s.key, "type": setting_type(s.ty) }))
                .collect();
            json!({
                "kind": k.kind,
                "palette": k.palette,
                "review": k.review,
                "name_key": k.name_key,
                "settings": settings,
            })
        })
        .collect();
    Value::Array(all)
}

fn setting_type(t: aib_core::graph::SettingType) -> Value {
    match t {
        aib_core::graph::SettingType::Text(max) => json!({ "text": max }),
        aib_core::graph::SettingType::Int(lo, hi) => json!({ "int": [lo, hi] }),
        aib_core::graph::SettingType::Flag => json!({ "flag": true }),
        aib_core::graph::SettingType::Words(all) => json!({ "words": all }),
        aib_core::graph::SettingType::Rules => json!({ "rules": true }),
    }
}

/// The four words of every word key the graph names (cells' names, made labels), R22.
fn words_json(l: &Layout) -> Value {
    let mut keys: Vec<&str> = aib_core::graph::CATALOG
        .iter()
        .map(|k| k.name_key)
        .collect();
    for e in &l.edges {
        if let Some(Label::Key(k)) = &e.label {
            keys.push(k);
        }
    }
    let mut out = serde_json::Map::new();
    for k in keys {
        if let Some(w) = rb::words(k) {
            let by_lang: serde_json::Map<String, Value> = rb::LANGS
                .iter()
                .zip(w.iter())
                .map(|(l, x)| ((*l).to_owned(), json!(x)))
                .collect();
            out.insert(k.to_owned(), Value::Object(by_lang));
        }
    }
    Value::Object(out)
}

fn layout_json(l: &Layout) -> Value {
    json!({
        "positions": l
            .positions
            .iter()
            .map(|p| json!({ "key": p.key, "x": p.x, "y": p.y }))
            .collect::<Vec<_>>(),
        "edges": l.edges.iter().map(edge_json).collect::<Vec<_>>(),
        "fail_dots": l.fail_dots,
        "stops": l.stops,
        "box": { "min": [l.min.0, l.min.1], "max": [l.max.0, l.max.1] },
        "cell": {
            "w": aib_core::graph::CELL_W,
            "h": aib_core::graph::CELL_H,
            "grid": aib_core::graph::GRID,
        },
    })
}

/// Saved places: each cell's key, x and y.
type Places = Vec<(String, i64, i64)>;

/// The free places in force for a version (18992 r1 L2): the nearest saved row at or before
/// it; `snap` or none: none (snapped places are worked out every time).
fn saved_for(db: &FlowDb, graph_ref: &str, version: i64) -> Result<Option<Places>, Refused> {
    let Some(row) = db.layout_for(graph_ref, version).map_err(read_failed)? else {
        return Ok(None);
    };
    if row.mode != LAYOUT_FREE {
        return Ok(None);
    }
    positions_of(&row.positions_json)
        .map(Some)
        .ok_or_else(unreadable)
}

/// `GET /api/v1/dev-flow/rulebooks/{id}/graph`.
fn graph_answer(on: bool, opened: Opened, id: &str, q: &HashMap<String, String>) -> Said {
    let db = gate(on, opened)?;
    query_ok(q, &["version", "narrow"])?;
    if !rulebook_id_ok(id) {
        return Err(bad("invalid_request", "rulebook is a rulebook's id"));
    }
    let version = version_of(q)?;
    let narrow = narrow_of(q)?;
    let (v, cells, latest) = version_cells(&db, id, version)?;
    let graph_ref = rulebook_graph_ref(id);
    let saved = saved_for(&db, &graph_ref, v.version)?;
    let ns = nodes(&cells);
    let l = layout(&ns, saved.as_deref(), narrow, &[]);
    let mode = if saved.is_some() {
        LAYOUT_FREE
    } else {
        LAYOUT_SNAP
    };
    Ok((
        StatusCode::OK,
        json!({
            "graph_ref": graph_ref,
            "rulebook": id,
            "version": v.version,
            "latest_version": latest,
            "mode": mode,
            "narrow": narrow,
            "cells": cells_json(&cells),
            "layout": layout_json(&l),
            "palette": palette_json(false),
            "fixed": palette_json(true),
            "words": words_json(&l),
        }),
    ))
}

/// `GET …/graph/can-connect` (aeb5c r1 L1, 18992 r1 L3): `from` a cell of the version, `exit`
/// `ok` or `fail` only; the table [`aib_core::graph::can_connect`] gives. Nothing written.
fn connect_answer(on: bool, opened: Opened, id: &str, q: &HashMap<String, String>) -> Said {
    let db = gate(on, opened)?;
    query_ok(q, &["from", "exit", "version"])?;
    if !rulebook_id_ok(id) {
        return Err(bad("invalid_request", "rulebook is a rulebook's id"));
    }
    let (exit, exit_word) = match q.get("exit").map(String::as_str) {
        Some("ok") => (ExitName::Ok, "ok"),
        Some("fail") => (ExitName::Fail, "fail"),
        _ => return Err(bad("exit_unknown", "exit is ok or fail")),
    };
    let from = q.get("from").map(String::as_str).unwrap_or_default();
    if !rb::key_reads(from) {
        return Err(bad("invalid_request", "from is a cell's key"));
    }
    let (v, cells, _) = version_cells(&db, id, version_of(q)?)?;
    let ns = nodes(&cells);
    let Some(table) = can_connect(&ns, GraphKind::Rulebook, from, exit) else {
        return Err(refused_as(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such cell in this version",
        ));
    };
    // a failure the steps do not follow lands nowhere (2.3.5 §3)
    let kind = cells
        .iter()
        .find(|c| c.key == from)
        .map(|c| c.kind.as_str());
    let closed = matches!(exit, ExitName::Fail) && !kind.is_some_and(rb::exit_joined);
    let no = rb::EXIT_NOT_JOINED;
    let rows: Vec<Value> = table
        .iter()
        .map(|(k, r)| match r {
            _ if closed => {
                json!({ "key": k, "ok": false, "code": no.code, "message": no.message })
            }
            Ok(()) => json!({ "key": k, "ok": true }),
            Err(w) => json!({ "key": k, "ok": false, "code": w.code, "message": w.message }),
        })
        .collect();
    Ok((
        StatusCode::OK,
        json!({
            "rulebook": id,
            "version": v.version,
            "from": from,
            "exit": exit_word,
            "cells": rows,
        }),
    ))
}

// ---- 2.3.4: a task's round ----

/// The rulebook and version to draw a round on (做法 §4, aeb5c r1 M1): a round that ended, its
/// last step's; a round running, the latest version of the rulebook its next step follows
/// (`following`: the rulebook and its latest number). No step yet: `following`.
pub fn version_to_draw(
    steps: &[StepRow],
    ended: bool,
    following: Option<(String, i64)>,
) -> Option<(String, i64)> {
    match (steps.last(), ended) {
        (Some(last), true) => Some((last.ruleset.clone(), last.ruleset_version)),
        (Some(last), false) => following.or(Some((last.ruleset.clone(), last.ruleset_version))),
        (None, _) => following,
    }
}

/// Where a running round is: waiting at a cell the person answers (你審), else working.
fn now_of<'a>(cells: &[Cell], steps: &'a [StepRow], ended: bool) -> Now<'a> {
    if ended {
        return Now::Ended;
    }
    let Some(last) = steps.last() else {
        return Now::Ended;
    };
    let kind = cells
        .iter()
        .find(|c| c.key == last.to_cell)
        .map(|c| c.kind.as_str());
    // the person's turn: a 你審, or the 問你 before their own cell (2.4.4 §2)
    if matches!(
        kind,
        Some("review_person" | aib_store::flow::custom::KIND_ASK)
    ) {
        Now::Waiting(&last.to_cell)
    } else {
        Now::Working(&last.to_cell)
    }
}

/// `GET /api/v1/dev-flow/items/{id}/graph`.
fn item_answer(on: bool, opened: Opened, id: &str, q: &HashMap<String, String>) -> Said {
    let db = gate(on, opened)?;
    query_ok(q, &["narrow"])?;
    let narrow = narrow_of(q)?;
    if db.item(id).map_err(read_failed)?.is_none() {
        return Err(refused_as(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such item",
        ));
    }
    let steps = db.steps_of(id).map_err(read_failed)?;
    let ended = !db.lookbacks_of(id).map_err(read_failed)?.is_empty();
    let snap_now = db.snapshot().map_err(read_failed)?;
    let following = match rb::rulebook_of_item(&snap_now, id) {
        Some((book, _)) => db
            .rulebook_version(&book, None)
            .map_err(read_failed)?
            .map(|v| (book, v.version)),
        None => None,
    };
    let Some((book, version)) = version_to_draw(&steps, ended, following) else {
        return Err(no_rulebook());
    };
    let (v, cells, _) = version_cells(&db, &book, Some(version))?;
    let spans = db
        .spans_of(&format!("{RUN_PREFIX}{id}"))
        .map_err(read_failed)?;
    let walked: Vec<Walked<'_>> = steps
        .iter()
        .filter(|s| !s.from_cell.is_empty())
        .map(|s| Walked {
            from: &s.from_cell,
            to: &s.to_cell,
        })
        .collect();
    let spent: Vec<Spent<'_>> = spans
        .iter()
        .map(|s| Spent {
            cell: &s.cell,
            ms: s.ms.and_then(|m| u64::try_from(m).ok()),
        })
        .collect();
    let ns = nodes(&cells);
    let p = paint(&ns, &walked, &spent, now_of(&cells, &steps, ended));
    let graph_ref = rulebook_graph_ref(&book);
    let saved = saved_for(&db, &graph_ref, v.version)?;
    let l = layout(&ns, saved.as_deref(), narrow, &p.lit);
    let first = steps
        .iter()
        .find(|s| s.ruleset == book)
        .map(|s| s.ruleset_version);
    let painted: Vec<Value> = p
        .cells
        .iter()
        .map(|c| json!({ "key": c.key, "state": c.state.map(|s| s.as_str()), "ms": c.ms }))
        .collect();
    Ok((
        StatusCode::OK,
        json!({
            "item": id,
            "graph_ref": graph_ref,
            "rulebook": book,
            "version": v.version,
            "from_version": first,
            "ended": ended,
            "cells": cells.iter().map(cell_json).collect::<Vec<_>>(),
            "paint": painted,
            "missing": p.missing,
            "layout": layout_json(&l),
            "words": words_json(&l),
        }),
    ))
}

async fn read_off(f: impl FnOnce(bool, Opened) -> Said + Send + 'static) -> Response {
    let got = tokio::task::spawn_blocking(move || f(plugin_on(), opened())).await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

/// `GET /api/v1/dev-flow/rulebooks/{id}/graph`.
pub async fn graph(
    UrlPath(id): UrlPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    read_off(move |on, o| graph_answer(on, o, &id, &q)).await
}

/// `GET /api/v1/dev-flow/rulebooks/{id}/graph/can-connect`.
pub async fn connect(
    UrlPath(id): UrlPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    read_off(move |on, o| connect_answer(on, o, &id, &q)).await
}

/// `GET /api/v1/dev-flow/items/{id}/graph`.
pub async fn item_graph(
    UrlPath(id): UrlPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    read_off(move |on, o| item_answer(on, o, &id, &q)).await
}

// ---- the page's act: a layout saved (2.3.1 §8, 18992 r1 L1 L2) ----

/// Whether `body` is [`LAYOUT_SET`]: the person's, from the built-in page (a seat is 403).
pub fn is_graph_act(body: &Value) -> bool {
    body.get("type").and_then(Value::as_str) == Some(LAYOUT_SET)
}

const LAYOUT_TAKES: &str = "type, graph_ref, version, mode, positions, idem_key";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PosIn {
    key: String,
    x: i64,
    y: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LayoutBody {
    #[serde(rename = "type")]
    _kind: String,
    graph_ref: String,
    version: i64,
    mode: String,
    #[serde(default)]
    positions: Vec<PosIn>,
    idem_key: String,
}

fn pos_of(p: PosIn) -> (String, i64, i64) {
    (p.key, p.x, p.y)
}

fn layout_done(r: &LayoutRow) -> String {
    kept_text(StatusCode::OK, &layout_row_json(r))
}

fn layout_row_json(r: &LayoutRow) -> Value {
    json!({
        "layout": {
            "id": r.id,
            "graph_ref": r.graph_ref,
            "version": r.version,
            "mode": r.mode,
            "at": r.at,
        }
    })
}

/// `dev_flow_graph_layout_set`: at most [`LAYOUT_BODY_MAX`] bytes; `free` names every cell of
/// the version once, whole numbers 0-100000 ([`layout_ok`]); `snap` names none. The version is
/// the latest (else the file's 409 `layout_version_stale`).
pub(crate) fn layout_answer(
    on: bool,
    opened: Opened,
    who: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    let db = gate(on, opened)?;
    if body.to_string().len() > LAYOUT_BODY_MAX {
        return Err(bad("layout_too_big", "a layout is at most 4 KiB"));
    }
    let b: LayoutBody = parse(body, LAYOUT_TAKES)?;
    check_idem(&b.idem_key)?;
    let Some(book) = b.graph_ref.strip_prefix("rulebook:") else {
        return Err(bad("invalid_request", "graph_ref is rulebook:<id>"));
    };
    if !rulebook_id_ok(book) || b.version < 1 {
        return Err(bad(
            "invalid_request",
            "graph_ref is rulebook:<id>, version from 1",
        ));
    }
    let positions: Vec<(String, i64, i64)> = b.positions.into_iter().map(pos_of).collect();
    match b.mode.as_str() {
        LAYOUT_FREE => {
            let (_, cells, _) = version_cells(&db, book, Some(b.version))?;
            let keys: Vec<&str> = cells.iter().map(|c| c.key.as_str()).collect();
            layout_ok(&keys, &positions).map_err(|w| bad(w.code, w.message))?;
        }
        LAYOUT_SNAP if positions.is_empty() => {}
        LAYOUT_SNAP => return Err(bad("invalid_request", "snap names no positions")),
        _ => return Err(bad("invalid_request", "mode is free or snap")),
    }
    let l = NewLayout {
        graph_ref: b.graph_ref.clone(),
        version: b.version,
        mode: b.mode.clone(),
        positions,
        by: who.to_owned(),
    };
    let key = key_of(who, b.idem_key, body_sha(body), &fresh.now);
    let w = db
        .put_layout(l, key, kept, layout_done)
        .map_err(read_failed)?;
    wrote(w, |r| layout_row_json(&r))
}

/// A page's [`LAYOUT_SET`] (seat_input let only the built-in page in this pairing through).
pub async fn page_act(_st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some(key) = crate::contacts_api::page_key(&crate::guard::Caller::Page(page)) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let fresh = Fresh {
        id: String::new(),
        now: crate::sessions::now_rfc3339(),
    };
    let read = move || layout_answer(plugin_on(), opened(), &key, &body, fresh);
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(not_finished())))
}

// ---- 2.3.8: a new version tells open graph pages ----

/// The event of a rulebook's new version for its graph (做法 §7): its graph_ref and number only,
/// on the graph's own aggregate; its id is fixed by the version, so it is there once.
pub fn bump_event(v: &RulebookVersion) -> NewEvent {
    let graph_ref = rulebook_graph_ref(&v.rulebook);
    NewEvent {
        event_id: format!("{GRAPH_PREFIX}{}", v.id),
        aggregate_type: AGGREGATE_GRAPH.into(),
        aggregate_id: format!("{GRAPH_PREFIX}{graph_ref}"),
        sequence: 1,
        event_type: GRAPH_VERSION_BUMPED.into(),
        correlation_id: None,
        occurred_at: v.at.clone(),
        payload: json!({ "graph_ref": graph_ref, "version": v.version }),
    }
}

/// Write [`bump_event`] (after the version's own event). A failure is logged: the page reads
/// the version again on the rulebook's own event anyway.
pub(crate) fn version_bumped(store: &Store, v: &RulebookVersion) {
    match store.append_next(bump_event(v)) {
        Ok(_) => {}
        Err(e) if e.is_event_id_taken() => {}
        Err(e) => tracing::warn!(error = %e, version = %v.id, "graph event not written"),
    }
}

/// The checks of a rulebook's cells as a graph (2.3.2, 2.3.5): `dev_flow_rulebook::check`
/// calls this last, so an edit and [`can_connect`] meet one check (aeb5c r1 L1).
pub fn rulebook_ok(cells: &[Cell]) -> Result<(), aib_core::graph::Wrong> {
    check(&nodes(cells), GraphKind::Rulebook)
}

// ---- power (2.3.7, ADR 0005 §4) ----

/// Where a power reading comes from: the system (aib-sys PW1), or a test's counter.
pub trait PowerSource: Send + Sync {
    fn read(&self) -> aib_sys::power::PowerState;
}

struct SysPower;

impl PowerSource for SysPower {
    fn read(&self) -> aib_sys::power::PowerState {
        aib_sys::power::read()
    }
}

/// A reading kept for [`POWER_CACHE_SECS`] for every page; read only inside [`PowerCache::get`]
/// (nothing reads at start, nothing reads on a clock).
pub struct PowerCache {
    src: Box<dyn PowerSource>,
    last: Mutex<Option<(Instant, aib_sys::power::PowerState)>>,
}

impl PowerCache {
    pub fn new(src: Box<dyn PowerSource>) -> PowerCache {
        PowerCache {
            src,
            last: Mutex::new(None),
        }
    }

    /// The reading at `now`: the kept one when younger than [`POWER_CACHE_SECS`], else a new
    /// read, kept.
    pub fn get(&self, now: Instant) -> aib_sys::power::PowerState {
        let keep = Duration::from_secs(POWER_CACHE_SECS);
        let mut last = self.last.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((at, s)) = *last {
            if now.saturating_duration_since(at) < keep {
                return s;
            }
        }
        let s = self.src.read();
        *last = Some((now, s));
        s
    }
}

fn power_cache() -> &'static PowerCache {
    static POWER: OnceLock<PowerCache> = OnceLock::new();
    POWER.get_or_init(|| PowerCache::new(Box::new(SysPower)))
}

/// The answer of `GET /api/v1/power`.
pub fn power_json(s: aib_sys::power::PowerState) -> Value {
    json!({
        "on_battery": s.on_battery,
        "low_power": s.low_power,
        "saving": s.saving(),
        "os": std::env::consts::OS,
        "not_yet_windows_verified": aib_sys::power::NOT_YET_WINDOWS_VERIFIED,
    })
}

/// `GET /api/v1/power`: read only now, when a page asks (cached for every page).
pub async fn power() -> Response {
    let read = || power_cache().get(Instant::now());
    let got = tokio::task::spawn_blocking(read).await;
    match got {
        Ok(s) => said(Ok((StatusCode::OK, power_json(s)))),
        Err(_) => not_finished().into_response(),
    }
}

/// The graph of a version as `dev_flow_rulebook` keeps it, for its tests and the layout's.
pub fn snapped(cells: &[Cell], narrow: bool) -> Vec<(i64, i64)> {
    let l = layout(&nodes(cells), None, narrow, &[]);
    l.positions.iter().map(|p| (p.x, p.y)).collect()
}

/// The places of `cells` with `saved` carried (18992 r1 L2), the pure step of a read.
pub fn carried(cells: &[Cell], saved: &[(String, i64, i64)], narrow: bool) -> Vec<(i64, i64)> {
    let keys: Vec<&str> = cells.iter().map(|c| c.key.as_str()).collect();
    let at = snapped(cells, narrow);
    carry(saved, &keys, &at)
        .into_iter()
        .map(|p| (p.x, p.y))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_core::graph::{Fail as CoreFail, Setting};
    use aib_store::flow::{
        builtin_json, CellsFrom, NewVersion, ReqKey, Wrote, BUILTIN_GENERAL, RULEBOOK_GENERAL,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";

    struct Here {
        db: Arc<FlowDb>,
        _dir: tempfile::TempDir,
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        Here { db, _dir: dir }
    }

    fn q(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn got(s: Said) -> (StatusCode, Value) {
        match s {
            Ok(v) => v,
            Err(r) => (r.status, json!({ "code": r.code })),
        }
    }

    impl Here {
        fn read(
            &self,
            f: fn(bool, Opened, &str, &HashMap<String, String>) -> Said,
            id: &str,
            pairs: &[(&str, &str)],
        ) -> (StatusCode, Value) {
            got(f(true, Ok(self.db.clone()), id, &q(pairs)))
        }

        fn cells(&self) -> Vec<Cell> {
            let v = self
                .db
                .rulebook_version(RULEBOOK_GENERAL, None)
                .expect("read");
            cells_of_json(&v.expect("version").cells_json).expect("cells")
        }

        /// A new version of 一般開發 with `cells`, on `base`.
        fn edit(&self, base: i64, cells: &[Cell]) {
            let v = NewVersion {
                rulebook: RULEBOOK_GENERAL.into(),
                base_version: base,
                cells: CellsFrom::Given(aib_store::flow::cells_json(cells)),
                by: "page:1".into(),
            };
            let k = ReqKey {
                who: PAGE.into(),
                req_key: format!("e{base}"),
                body_sha: format!("e{base}"),
                at: AT.into(),
            };
            let w = self.db.add_version(v, k, kept, |r| r.id.clone());
            assert!(
                matches!(w.expect("edit"), Wrote::New(_)),
                "precondition: version"
            );
        }

        fn set(&self, body: &Value) -> (StatusCode, Value) {
            let fresh = Fresh {
                id: String::new(),
                now: AT.into(),
            };
            got(layout_answer(true, Ok(self.db.clone()), PAGE, body, fresh))
        }
    }

    fn free(version: i64, positions: Value, k: &str) -> Value {
        json!({
            "type": LAYOUT_SET, "graph_ref": "rulebook:builtin:general", "version": version,
            "mode": "free", "positions": positions, "idem_key": k,
        })
    }

    fn all_at(cells: &[Cell], x: i64) -> Value {
        let ps: Vec<Value> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| json!({ "key": c.key, "x": x + 8 * i as i64, "y": 40 }))
            .collect();
        Value::Array(ps)
    }

    // DGR-A1 (§7, aeb5c r1 L1) every row of can-connect is what an edit with that exit gets
    #[test]
    fn can_connect_answers_each_cell_as_the_edit_does() {
        let h = here();
        let cells = h.cells();
        let pairs = [("from", "review_other"), ("exit", "fail")];
        let (status, v) = h.read(connect_answer, RULEBOOK_GENERAL, &pairs);
        assert_eq!(status, StatusCode::OK);
        let rows = v["cells"].as_array().expect("rows");
        assert_eq!(rows.len(), cells.len());
        let at = cells.iter().position(|c| c.key == "review_other");
        let at = at.expect("review_other");
        for row in rows {
            let key = row["key"].as_str().expect("key");
            let mut sent = cells.clone();
            sent[at].exits.fail = Some(CoreFail::Goto(key.to_owned()));
            let edit = rb::check(&sent, &cells);
            assert_eq!(row["ok"], json!(edit.is_ok()), "reason: differs {key}");
            if let Err(w) = edit {
                assert_eq!(row["code"], json!(w.code), "reason: code_differs {key}");
            }
        }
        let lookback = rows.iter().find(|r| r["key"] == "lookback").expect("row");
        assert_eq!(lookback["code"], "exit_out_of_range");
    }

    // DGR-A8 (2.3.5 §3, 18992 N1 N3) a fixed cell's failure is not followed yet: it lands nowhere,
    // and the graph says so and offers none; a review's may go where can-connect says
    #[test]
    fn only_a_reviews_failure_is_offered() {
        let h = here();
        let pairs = [("from", "code"), ("exit", "fail")];
        let (status, v) = h.read(connect_answer, RULEBOOK_GENERAL, &pairs);
        assert_eq!(status, StatusCode::OK);
        let rows = v["cells"].as_array().expect("rows");
        assert_eq!(rows.len(), h.cells().len());
        for row in rows {
            assert_eq!(
                (row["ok"].clone(), row["code"].clone()),
                (json!(false), json!("exit_not_joined")),
                "reason: a_fixed_failure_lands {row}"
            );
        }
        let (_, v) = h.read(graph_answer, RULEBOOK_GENERAL, &[]);
        let cell = |key: &str| {
            let all = v["cells"].as_array().expect("cells");
            all.iter().find(|c| c["key"] == key).cloned().expect("cell")
        };
        for (key, joined, to) in [
            ("code", false, json!([])),
            ("lookback", false, json!([])),
            ("review_plan", true, json!(["plan"])),
            ("review_other", true, json!(["plan", "code"])),
        ] {
            let c = cell(key);
            assert_eq!(c["exit_joined"], json!(joined), "reason: joined {key}");
            assert_eq!(c["fail_to"], to, "reason: offered {key}");
        }
    }

    // DGR-A2 (18992 r1 L3) exit is ok or fail only; from a cell; the GET writes nothing
    #[test]
    fn can_connect_takes_ok_or_fail_and_writes_nothing() {
        let h = here();
        let odd = [("from", "code"), ("exit", "results")];
        let (status, v) = h.read(connect_answer, RULEBOOK_GENERAL, &odd);
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(v["code"], "exit_unknown");
        let bad_from = [("from", "Code!"), ("exit", "ok")];
        let (status, _) = h.read(connect_answer, RULEBOOK_GENERAL, &bad_from);
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let none = [("from", "nope"), ("exit", "ok")];
        let (status, _) = h.read(connect_answer, RULEBOOK_GENERAL, &none);
        assert_eq!(status, StatusCode::NOT_FOUND);
        let before = h.db.rulebook_version(RULEBOOK_GENERAL, None).expect("read");
        let fine = [("from", "code"), ("exit", "ok")];
        let (status, _) = h.read(connect_answer, RULEBOOK_GENERAL, &fine);
        assert_eq!(status, StatusCode::OK);
        let after = h.db.rulebook_version(RULEBOOK_GENERAL, None).expect("read");
        assert_eq!(before, after, "reason: get_wrote_a_version");
        let g = rulebook_graph_ref(RULEBOOK_GENERAL);
        assert!(
            h.db.layouts_of(&g).expect("rows").is_empty(),
            "reason: get_wrote"
        );
        assert!(h.db.request(PAGE, "k").expect("read").is_none());
    }

    // DGR-A3 (§1, 18992 r1 L2) a layout saved on 1 is in force on 3; one for 2 once 3 is out
    // is 409 layout_version_stale
    #[test]
    fn a_layout_of_version_1_draws_version_3_and_one_for_2_is_stale() {
        let h = here();
        let cells = h.cells();
        let (status, _) = h.set(&free(1, all_at(&cells, 400), "l1"));
        assert_eq!(status, StatusCode::OK, "reason: v1_layout_refused");
        h.edit(1, &cells);
        h.edit(2, &cells);
        let (_, v) = h.read(graph_answer, RULEBOOK_GENERAL, &[]);
        assert_eq!(v["version"], 3);
        assert_eq!(v["mode"], "free", "reason: v1_not_carried");
        let claim = &v["layout"]["positions"][0];
        assert_eq!(
            (claim["x"].clone(), claim["y"].clone()),
            (json!(400), json!(40))
        );
        let (status, v) = h.set(&free(2, all_at(&cells, 48), "l2"));
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(v["code"], "layout_version_stale");
        let (status, _) = h.set(&free(3, all_at(&cells, 48), "l3"));
        assert_eq!(status, StatusCode::OK);
    }

    // DGR-A4 (18992 r1 L1) what a page sends is checked: keys of the version once, whole numbers
    // in 0..=100000, at most 4 KiB
    #[test]
    fn a_layout_sent_is_checked() {
        let h = here();
        let cells = h.cells();
        let mut ghost = all_at(&cells, 0);
        ghost[0]["key"] = json!("ghost");
        let (status, v) = h.set(&free(1, ghost, "a"));
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(v["code"], "layout_key_unknown");
        let mut far = all_at(&cells, 0);
        far[1]["x"] = json!(100_001);
        let (_, v) = h.set(&free(1, far, "b"));
        assert_eq!(v["code"], "layout_out_of_range");
        let mut half = all_at(&cells, 0);
        half[1]["x"] = json!(1.5);
        let (status, _) = h.set(&free(1, half, "c"));
        assert_eq!(status, StatusCode::BAD_REQUEST, "reason: fraction_taken");
        let mut big = all_at(&cells, 0);
        big[0]["key"] = json!("k".repeat(LAYOUT_BODY_MAX));
        let (_, v) = h.set(&free(1, big, "d"));
        assert_eq!(v["code"], "layout_too_big");
        let snap_with = json!({
            "type": LAYOUT_SET, "graph_ref": "rulebook:builtin:general", "version": 1,
            "mode": "snap", "positions": all_at(&cells, 0), "idem_key": "e",
        });
        let (status, _) = h.set(&snap_with);
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let g = rulebook_graph_ref(RULEBOOK_GENERAL);
        assert!(
            h.db.layouts_of(&g).expect("rows").is_empty(),
            "reason: refused_but_kept"
        );
    }

    // DGR-A5 (§8, 18992 r1 L2) free places carried to a version with 問你 inserted: the old
    // cells keep theirs, the new one is where snapping puts it; back to snap is as never saved
    #[test]
    fn an_inserted_cell_takes_its_snapped_place_and_snap_is_as_never_saved() {
        let h = here();
        let cells = h.cells();
        let saved: Vec<(String, i64, i64)> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| (c.key.clone(), 1000 + 8 * i as i64, 800))
            .collect();
        let mut more = cells.clone();
        let mut ask = more[1].clone();
        ask.key = "ask_1".into();
        ask.kind = "ask".into();
        ask.todo = Vec::new();
        ask.rules = Vec::new();
        ask.settings = vec![("question".into(), Setting::Text("go on?".into()))];
        more.insert(2, ask);
        let at = carried(&more, &saved, false);
        for (i, c) in more.iter().enumerate().filter(|(_, c)| c.key != "ask_1") {
            let s = saved.iter().find(|s| s.0 == c.key).expect("saved");
            assert_eq!(at[i], (s.1, s.2), "reason: moved {}", c.key);
        }
        assert_eq!(
            at[2],
            snapped(&more, false)[2],
            "reason: new_cell_not_snapped"
        );
        let (_, never) = h.read(graph_answer, RULEBOOK_GENERAL, &[]);
        h.set(&free(1, all_at(&cells, 400), "f"));
        let back = json!({
            "type": LAYOUT_SET, "graph_ref": "rulebook:builtin:general", "version": 1,
            "mode": "snap", "idem_key": "s",
        });
        assert_eq!(h.set(&back).0, StatusCode::OK);
        let (_, again) = h.read(graph_answer, RULEBOOK_GENERAL, &[]);
        assert_eq!(again["mode"], "snap");
        assert_eq!(
            again["layout"], never["layout"],
            "reason: snap_not_as_never_saved"
        );
    }

    fn step(to: &str, book: &str, v: i64) -> StepRow {
        StepRow {
            id: format!("s-{to}-{v}"),
            item: "dfi_1".into(),
            from_cell: "claim".into(),
            to_cell: to.into(),
            ruleset: book.into(),
            ruleset_version: v,
            ticket: None,
            prompt: String::new(),
            at: AT.into(),
        }
    }

    // DGR-A6 (§4, aeb5c r1 M1) a round that ended is drawn on its last step's version, one
    // running on the version its next step follows
    #[test]
    fn an_ended_round_draws_its_last_version_and_a_running_one_the_next() {
        let steps = [
            step("plan", "builtin:general", 1),
            step("code", "builtin:general", 2),
        ];
        let following = Some(("builtin:general".to_owned(), 3));
        let ended = version_to_draw(&steps, true, following.clone());
        assert_eq!(
            ended,
            Some(("builtin:general".to_owned(), 2)),
            "reason: ended_on_latest"
        );
        let running = version_to_draw(&steps, false, following.clone());
        assert_eq!(running, following, "reason: running_on_last_step");
        assert_eq!(version_to_draw(&[], false, None), None);
    }

    struct Count(AtomicUsize);

    impl PowerSource for Arc<Count> {
        fn read(&self) -> aib_sys::power::PowerState {
            self.0.fetch_add(1, Ordering::SeqCst);
            aib_sys::power::PowerState {
                on_battery: Some(true),
                low_power: None,
            }
        }
    }

    // DGR-A7 (§6, aeb5c r2 M3, ADR 0005 §4) nothing is read until a page asks; two asks within
    // five seconds read once; a later ask reads again
    #[test]
    fn power_is_read_only_when_asked_and_kept_five_seconds() {
        let n = Arc::new(Count(AtomicUsize::new(0)));
        let cache = PowerCache::new(Box::new(n.clone()));
        assert_eq!(n.0.load(Ordering::SeqCst), 0, "reason: read_without_a_page");
        let t0 = Instant::now();
        let s = cache.get(t0);
        assert!(s.saving());
        cache.get(t0 + Duration::from_secs(POWER_CACHE_SECS - 1));
        assert_eq!(n.0.load(Ordering::SeqCst), 1, "reason: not_cached");
        cache.get(t0 + Duration::from_secs(POWER_CACHE_SECS + 1));
        assert_eq!(n.0.load(Ordering::SeqCst), 2, "reason: kept_too_long");
        let v = power_json(s);
        assert_eq!(v["saving"], true);
        assert_eq!(v["low_power"], Value::Null, "reason: unknown_not_null");
    }

    // DGR-A8 (§7) a new version's graph event: graph_ref and version only, its id fixed by the
    // version
    #[test]
    fn the_bump_event_is_the_graph_ref_and_version_only() {
        let text = builtin_json(BUILTIN_GENERAL);
        let v = aib_store::flow::new_version_row(RULEBOOK_GENERAL, 4, text, "page:1", AT, "edit");
        let a = bump_event(&v);
        let b = bump_event(&v);
        assert_eq!(a.event_id, b.event_id, "reason: id_not_fixed");
        assert_eq!(a.event_type, GRAPH_VERSION_BUMPED);
        assert_eq!(
            a.payload,
            json!({ "graph_ref": "rulebook:builtin:general", "version": 4 })
        );
        assert_ne!(a.aggregate_type, crate::dev_flow::AGGREGATE_RULEBOOK);
    }

    // DGR-A9 (§8) a seat's token sending the layout act is 403 page_only; the page's arm checks
    // the built-in page in this pairing
    #[test]
    fn the_layout_act_is_the_pages_only() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let seat = src
            .find("crate::dev_flow_graph::is_graph_act(&body)")
            .expect("reason: seat_path_lets_it_through");
        let refuse = &src[seat..seat + 400];
        assert!(refuse.contains("page_only()"), "reason: seat_not_refused");
        let arm = src
            .find("Some(crate::dev_flow_graph::LAYOUT_SET) => {")
            .expect("reason: no_page_arm");
        let body = &src[arm..arm + 600];
        assert!(body.contains("held_as_user_page(&page).await || page.carried"));
        assert!(is_graph_act(&json!({ "type": LAYOUT_SET })));
        assert!(!is_graph_act(&json!({ "type": "dev_flow_rulebook_edit" })));
    }
}
