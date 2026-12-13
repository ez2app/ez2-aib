//! FLOW 2.4.6 選測的 AI (做法 r9 §1, §5): who tests a task, or each task of a small item, for the
//! page that names one: `GET /api/v1/dev-flow/items/{id}/testers`. The page's and the start-up
//! token's (a seat's token is refused by the guard); nothing is written or kept for it.
//!
//! - **The tasks**: those a cell of whose rulebook a tester works; of a small item the ones put
//!   aside or accepted are left out. Each with its tester, the cells, what it waits for and how
//!   many wait behind it.
//! - **The buttons**: what the person's word on a cell would be taken as is asked of the word's own
//!   judgement ([`Look::goes`]), so no button is shown that is refused as things are.
//! - **The seats**: every open one but those that only read, which could report nothing: how many
//!   tasks are before it as a tester, one it is to write or review (its tools stop meanwhile, 做法
//!   r9 §1), and which of the tasks it may not test for it writes or reviews them.
//! - A cell whose tests AIB is to hear (2.1.5 §3) is not for a seat of a brand AIB hears no
//!   commands of: its row says so (`unheard`), and naming it is refused.
//! - **Of another project** only that it is another's: no name, no id.
//!
//! What cannot be read is the error, never a list with nothing in it (R25).

use crate::api::AppState;
use crate::dev_flow::{gate, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::Said;
use crate::dev_flow_board::{ai_json, said};
use crate::dev_flow_not_run::Look;
use crate::dev_flow_receipt::{any_heard, is_heard};
use aib_store::flow::layers::Layers;
use aib_store::flow::not_runs::CellCame;
use aib_store::flow::testers::{Room, Standing, TesterWait};
use aib_store::flow::{FlowDb, ItemRow, Snapshot};
use aib_store::{Store, ARCHIVED};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Value};

/// A seat opened so reads and does nothing else: it has no tool to report with.
const READS_ONLY: &str = "safe";

/// What the rows of one answer share.
struct Reads<'a> {
    db: &'a FlowDb,
    store: &'a Store,
    snap: &'a Snapshot,
    project: &'a str,
    /// The tasks that wait for their tester, of every project, with who tests each now.
    queue: Vec<(TesterWait, Option<String>)>,
}

impl Reads<'_> {
    fn row(&self, id: &str) -> Option<&ItemRow> {
        self.snap.items.iter().find(|i| i.id == id)
    }

    /// The task `id` as this project is told of it: its name here, else that it is another's.
    fn told(&self, id: &str) -> Value {
        match self.row(id).filter(|i| i.project == self.project) {
            Some(i) => json!({ "item": i.id, "name": i.name }),
            None => json!({ "elsewhere": true }),
        }
    }

    /// The seat is put away, or not there any more: nobody tests by it.
    fn gone(&self, seat: &str) -> aib_store::Result<bool> {
        Ok(self.store.seat(seat)?.is_none_or(|s| s.state == ARCHIVED))
    }

    /// The tasks that wait for `seat` to test them.
    fn behind(&self, seat: &str) -> usize {
        let its = |w: &&(TesterWait, Option<String>)| w.1.as_deref() == Some(seat);
        self.queue.iter().filter(its).count()
    }

    /// The task at the 問你 before its tester's cell, so the person is who it waits for.
    fn asks(&self, id: &str) -> aib_store::Result<bool> {
        Ok(matches!(self.db.standing(id)?, Standing::Own(s) if s.asked))
    }

    /// What the task of `wait` waits for, as of now.
    fn waits(
        &self,
        look: &Look,
        wait: &TesterWait,
        tester: Option<&str>,
        gone: bool,
    ) -> aib_store::Result<Value> {
        let mut v = json!({ "cell": wait.to });
        let room = self.db.tester_room(&wait.item, &look.book, &wait.to)?;
        let why = match room {
            Room::Failed => "failed",
            Room::TooMany => "too_many",
            Room::NoTester => "nobody",
            _ if gone => "gone",
            Room::Busy => "busy",
            Room::Free => "turn",
        };
        v["for"] = json!(why);
        if let (Room::Busy, Some(seat)) = (room, tester) {
            let before = self.db.tester_busy(seat)?;
            if let Some(id) = before.iter().find(|i| **i != wait.item) {
                v["before"] = self.told(id);
                v["before"]["asks"] = json!(self.asks(id)?);
            }
        }
        Ok(v)
    }

    /// One task, `over` when it is accepted or put aside; none: no cell of it is a tester's and it
    /// waits for none.
    fn task(&self, i: &ItemRow, over: bool) -> aib_store::Result<Option<Value>> {
        let look = Look::of(self.db, self.snap, &i.id)?;
        let tested = self.db.tested_cells(&look.book)?;
        if tested.is_empty() && look.wait.is_none() {
            return Ok(None);
        }
        let names = crate::dev_flow_rulebook::latest_cells(self.snap, &look.book);
        let names = names.map(|(_, cells)| cells).unwrap_or_default();
        let whys = self.db.last_whys(&i.id, &look.book)?;
        let mut cells = Vec::with_capacity(tested.len());
        for key in tested {
            let mut v = json!(crate::dev_flow_card::named(self.db, &names, &key)?);
            let left = look.words.iter().find(|w| w.cell == key);
            let mut came = look.results.iter();
            let failed = came.any(|r| r.cell == key && r.came == CellCame::Failed);
            let can = if over || look.goes(&key, left.is_some()).is_err() {
                None
            } else if left.is_some() {
                Some("run")
            } else if failed {
                Some("go_on")
            } else {
                Some("leave")
            };
            v["can"] = json!(can);
            v["left_out"] = json!(left.map(|w| w.why.as_str()));
            let last = whys.iter().find(|(cell, _)| *cell == key);
            v["last_why"] = json!(last.map(|(_, why)| why.as_str()));
            cells.push(v);
        }
        let tester = self.db.tester(&i.id)?;
        let gone = match &tester {
            Some(seat) => self.gone(seat)?,
            None => false,
        };
        let waits = match &look.wait {
            Some(w) if !over => self.waits(&look, w, tester.as_deref(), gone)?,
            _ => Value::Null,
        };
        // who has the place keeps the others waiting, whatever it waits for itself
        let behind = match &tester {
            Some(seat) if self.db.tester_busy(seat)?.contains(&i.id) => self.behind(seat),
            _ => 0,
        };
        Ok(Some(json!({
            "id": i.id,
            "name": i.name,
            "over": over,
            "heard": any_heard(self.db, &look.book)?,
            "step": self.db.last_step(&i.id)?.map(|s| s.id),
            "tester": tester.map(|seat| json!({ "seat": seat, "gone": gone })),
            "cells": cells,
            "waits": waits,
            "behind": behind,
        })))
    }

    /// The seat `seat` as one to name for `tasks`, AIB being to hear the tests of one of them
    /// where `heard`; none: it could test nothing.
    fn seat(&self, seat: &str, tasks: &[String], heard: bool) -> aib_store::Result<Option<Value>> {
        let meta = self.store.seat_meta(seat)?;
        if meta.and_then(|m| m.mode).as_deref() == Some(READS_ONLY) {
            return Ok(None);
        }
        let tested = self.db.tested_by(seat)?;
        let open = self.db.seat_tasks_open(seat)?;
        let own = open.iter().find(|i| !tested.contains(i));
        let mut v = ai_json(self.store, seat);
        // those it is named for are not before themselves
        let busy = self.db.tester_busy(seat)?;
        let busy = busy.iter().filter(|i| !tasks.contains(i)).count();
        let its = |w: &&(TesterWait, Option<String>)| {
            w.1.as_deref() == Some(seat) && !tasks.contains(&w.0.item)
        };
        v["before"] = json!(busy + self.queue.iter().filter(its).count());
        v["has"] = own.map(|i| self.told(i)).unwrap_or_default();
        let mut not = Vec::new();
        for id in tasks {
            if self.db.writes_or_reviews(id, seat)? {
                not.push(id);
            }
        }
        v["not"] = json!(not);
        v["unheard"] = json!(heard && !is_heard(self.store, seat)?);
        Ok(Some(v))
    }
}

/// `GET /api/v1/dev-flow/items/{id}/testers`'s answer, or 404.
pub(crate) fn testers_answer(on: bool, opened: Opened, store: &Store, id: &str) -> Said {
    let db = gate(on, opened)?;
    let snap = db.snapshot().map_err(read_failed)?;
    let Some(item) = snap.items.iter().find(|i| i.id == id) else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such item",
        ));
    };
    let mut queue = Vec::new();
    for w in db.tester_waits_open().map_err(read_failed)? {
        // one put aside, or that went on since, waits for nobody
        let now = db.tester_wait(&w.item).map_err(read_failed)?;
        if snap.aside.contains(&w.item) || now.is_none_or(|n| n.id != w.id) {
            continue;
        }
        let seat = db.tester(&w.item).map_err(read_failed)?;
        queue.push((w, seat));
    }
    let r = Reads {
        db: &db,
        store,
        snap: &snap,
        project: &item.project,
        queue,
    };
    let layers = Layers::of(&snap.items, &snap.broken);
    let alone = layers.is_task(item);
    let mut tasks = Vec::new();
    for i in layers.tasks() {
        let ours = if alone {
            i.id == id
        } else {
            i.parent.as_deref() == Some(id)
        };
        if !ours {
            continue;
        }
        let over = layers.out(i, &snap.aside) || db.done(&i.id).map_err(read_failed)?;
        if !alone && over {
            continue;
        }
        tasks.extend(r.task(i, over).map_err(read_failed)?);
    }
    let ids: Vec<String> = tasks
        .iter()
        .filter_map(|t| t["id"].as_str().map(str::to_owned))
        .collect();
    let heard = tasks.iter().any(|t| t["heard"] == true);
    let mut seats = Vec::new();
    if !ids.is_empty() {
        let mut all = store.seats().map_err(read_failed)?;
        all.retain(|s| s.state != ARCHIVED);
        for s in all {
            seats.extend(r.seat(&s.seat_id, &ids, heard).map_err(read_failed)?);
        }
    }
    Ok((
        StatusCode::OK,
        json!({ "item": id, "tasks": tasks, "seats": seats }),
    ))
}

/// `GET /api/v1/dev-flow/items/{id}/testers`.
pub async fn testers(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let store = st.store.clone();
    let read = move || testers_answer(plugin_on(), opened(), &store, &id);
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}
