//! AI Dev Flow's 紀錄 of an item (FLOW 3.3.3 做法 r3 §4): what was said, agreed, handed in and
//! reviewed of it and of all under it, one line each, the latest first.
//!
//! `GET /api/v1/dev-flow/items/{id}/timeline?kind=&before=`: the page's and the start-up token's
//! (a seat's token is refused by the guard, as the tree's). **Nothing is kept for it**: each
//! line is worked out from the draft, the notes, the tickets, the send-backs, the councils and
//! (2.1.5 §6) the events of the hand-ins not taken at that moment.
//!
//! - A line says what happened, to which item, who did it, when, and the id of the row it is
//!   of; what a ticket says is read with the ticket. The person's own words of a 不對 are there
//!   in full: the page shows them as plain text.
//! - Each thing is of one kind, so the counts of the kinds add up to the whole.
//! - What the person said in the talk is here for an item the breakdown names it for, itself, and
//!   once however many name it; an item that names none has it on its card, from the item above.
//! - A council's end is a line too: with no conclusion it would look as if still asked.
//! - Two lines of the same millisecond stand by their ids: none is left out or shown twice, but
//!   which was first is not known.
//! - An item that is not in its project's tree now is 404, as its card.
//! - [`PAGE`] lines a page. `next` is the last one's time and id: asked again with it as
//!   `before`, the lines go on after it, whatever was written meanwhile.

use crate::api::AppState;
use crate::dev_flow::{gate, not_finished, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::{bad, item_of, no_item, Said};
use crate::dev_flow_card::{draft_now, points_of};
use aib_store::flow::{
    CouncilRows, FlowDb, ItemRow, SplitView, TicketKind, TicketRow, CN_SUMMARIZER_FAILED,
    CN_TOO_FEW, CN_YOU_BACK, CN_YOU_OK,
};
use aib_store::Store;
use axum::extract::{Path as UrlPath, Query, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How many lines a page has.
pub const PAGE: usize = 50;
/// The most hand-ins not taken read of one item.
const NOT_TAKEN_MAX: u32 = 500;
/// What the person said of it: in the talk, in a note (記一筆), in a 不對 with what they saw.
pub const WORDS: &str = "words";
/// What the person agreed to: the draft, a 對.
pub const AGREE: &str = "agree";
/// A claim, a done, or one AIB did not take.
pub const TICKET: &str = "ticket";
pub const REVIEW: &str = "review";
/// 遇事不決, begun, concluded and ended.
pub const COUNCIL: &str = "council";
/// Every kind, in the order the page shows them.
pub const KINDS: [&str; 5] = [WORDS, AGREE, TICKET, REVIEW, COUNCIL];
/// Between the time and the id in `next` and `before`.
const CUT: char = '~';

/// One line. `more` is what only its kind has.
struct Line {
    at: String,
    id: String,
    kind: &'static str,
    what: &'static str,
    item: String,
    by: String,
    more: Vec<(&'static str, Value)>,
}

impl Line {
    fn place(&self) -> (&str, &str) {
        (&self.at, &self.id)
    }

    fn json(&self) -> Value {
        let mut v = Map::new();
        v.insert("id".to_owned(), json!(self.id));
        v.insert("at".to_owned(), json!(self.at));
        v.insert("kind".to_owned(), json!(self.kind));
        v.insert("what".to_owned(), json!(self.what));
        v.insert("item".to_owned(), json!(self.item));
        v.insert("by".to_owned(), json!(self.by));
        for (k, x) in &self.more {
            v.insert((*k).to_owned(), x.clone());
        }
        Value::Object(v)
    }
}

/// `item` and all under it (`items` in the tree's order by level: a parent comes first).
fn with_under(items: &[ItemRow], item: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::from([item.to_owned()]);
    for i in items {
        if i.parent.as_deref().is_some_and(|p| out.contains(p)) {
            out.insert(i.id.clone());
        }
    }
    out
}

/// The line of a ticket; none: a kind this build does not know.
fn of_ticket(db: &FlowDb, t: TicketRow) -> aib_store::Result<Option<Line>> {
    let is = |k: TicketKind| t.kind == k.as_str();
    let mut more = Vec::new();
    let (kind, what) = if is(TicketKind::Claim) {
        (TICKET, "claim")
    } else if is(TicketKind::Done) {
        (TICKET, "done")
    } else if is(TicketKind::Review) {
        let verdict = db.check(&t.id)?.and_then(|c| c.verdict);
        more.push(("verdict", json!(verdict)));
        (REVIEW, "review")
    } else if is(TicketKind::Verdict) {
        match db.sendback(&t.id)? {
            Some(b) => {
                more.push(("text", json!(b.saw)));
                more.push(("lines", json!(b.lines)));
                (WORDS, "not_ok")
            }
            None => (AGREE, "ok"),
        }
    } else {
        tracing::warn!(kind = %t.kind, "dev-flow: a ticket of another kind is not in the timeline");
        return Ok(None);
    };
    Ok(Some(Line {
        at: t.at,
        id: t.id,
        kind,
        what,
        item: t.item,
        by: t.who,
        more,
    }))
}

/// The person's own words the breakdown names for the items `ids`, each once, and the draft
/// they agreed to when any of `ids` names a row of it.
fn of_draft(db: &FlowDb, view: &SplitView, ids: &BTreeSet<String>) -> aib_store::Result<Vec<Line>> {
    let Some((draft, rows)) = draft_now(db, view)? else {
        return Ok(Vec::new());
    };
    let kept = crate::dev_flow_split::kept_of(view.breakdown.as_ref());
    let mut names: Vec<(String, &ItemRow)> = Vec::new();
    for i in view.items.iter().filter(|i| ids.contains(&i.id)) {
        for p in points_of(&kept, &i.id) {
            if !names.iter().any(|(had, _)| *had == p) {
                names.push((p, i));
            }
        }
    }
    let Some((_, first)) = names.first() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    if let Some(l) = &draft.lock {
        out.push(Line {
            at: l.at.clone(),
            id: draft.id.clone(),
            kind: AGREE,
            what: "draft_ok",
            item: first.id.clone(),
            by: l.who.clone(),
            more: vec![("version", json!(draft.version))],
        });
    }
    for (point, i) in names {
        let Some(r) = rows.iter().find(|r| r["point"] == point.as_str()) else {
            tracing::warn!(item = %i.id, point = %point, "dev-flow: a named row not in the draft");
            continue;
        };
        // a row of the AI's own, with no word of the person's, is nothing the person said
        let (Some(quote), "you") = (r["quote"].as_str(), r["said_by"].as_str().unwrap_or(""))
        else {
            continue;
        };
        out.push(Line {
            at: r["at"].as_str().unwrap_or(&draft.made_at).to_owned(),
            id: point,
            kind: WORDS,
            what: "said",
            item: i.id.clone(),
            by: r["who"].as_str().unwrap_or("").to_owned(),
            more: vec![("text", json!(quote))],
        });
    }
    Ok(out)
}

/// How a council ended, by its mark's kind. One that went on with no review has its conclusion's
/// line; one the person has not looked at yet has no end.
const ENDS: [&str; 4] = [CN_TOO_FEW, CN_SUMMARIZER_FAILED, CN_YOU_OK, CN_YOU_BACK];

fn of_council(c: CouncilRows) -> Vec<Line> {
    let line = |at: &str, id: &str, what: &'static str, by: &str| Line {
        at: at.to_owned(),
        id: id.to_owned(),
        kind: COUNCIL,
        what,
        item: c.council.item.clone(),
        by: by.to_owned(),
        more: vec![("council", json!(c.council.id))],
    };
    let o = &c.council;
    let mut out = vec![line(&o.opened_at, &o.id, "opened", &o.by)];
    if let Some(end) = &c.conclusion {
        let mut l = line(&end.at, &end.id, "concluded", &end.by);
        l.more.push(("verdict", json!(end.verdict)));
        out.push(l);
    }
    for kind in ENDS {
        if let Some(m) = c.mark("", kind) {
            out.push(line(&m.at, &m.id, kind, &m.by));
        }
    }
    out
}

/// The hand-ins of `item` AIB did not take, with why and how many files.
fn not_taken(store: &Store, item: &str) -> aib_store::Result<Vec<Line>> {
    let of = crate::dev_flow_steps::not_taken_of(item);
    let all = store.events_of(&of, 0, NOT_TAKEN_MAX)?;
    let line = |e: aib_store::StoredEvent| Line {
        at: e.occurred_at,
        id: e.event_id,
        kind: TICKET,
        what: "not_taken",
        item: item.to_owned(),
        by: e.payload["seat"].as_str().unwrap_or_default().to_owned(),
        more: ["why", "files"].map(|k| (k, e.payload[k].clone())).into(),
    };
    Ok(all.into_iter().map(line).collect())
}

/// Every line of `ids`, the latest first.
fn lines_of(
    db: &FlowDb,
    store: &Store,
    view: &SplitView,
    ids: &BTreeSet<String>,
) -> aib_store::Result<Vec<Line>> {
    let mut out = of_draft(db, view, ids)?;
    for id in ids {
        out.extend(not_taken(store, id)?);
        for t in db.tickets_of(id)? {
            out.extend(of_ticket(db, t)?);
        }
        for (n, _) in db.notes_on(id)? {
            out.push(Line {
                at: n.at,
                id: n.id,
                kind: WORDS,
                what: "note",
                item: n.item,
                by: n.by,
                more: vec![("text", json!(n.text))],
            });
        }
    }
    for c in db.councils_of(&view.project.id)? {
        if !ids.contains(&c.council.item) {
            continue;
        }
        out.extend(of_council(c));
    }
    out.sort_by(|a, b| b.place().cmp(&a.place()));
    Ok(out)
}

/// What is asked: one kind or all, and the place the page before ended at.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    kind: Option<&'static str>,
    before: Option<(String, String)>,
}

fn asked(q: &HashMap<String, String>) -> Result<Asked, Refused> {
    let mut out = Asked::default();
    for (k, v) in q {
        match k.as_str() {
            "kind" => {
                let known = KINDS.into_iter().find(|x| x == v);
                let msg = "kind is words, agree, ticket, review or council";
                out.kind = Some(known.ok_or_else(|| bad("kind", msg))?);
            }
            "before" => {
                let at = v
                    .split_once(CUT)
                    .filter(|(a, i)| !a.is_empty() && !i.is_empty());
                let (at, id) = at.ok_or_else(|| bad("before", "before is the next of a page"))?;
                out.before = Some((at.to_owned(), id.to_owned()));
            }
            _ => return Err(bad("unknown_field", "it takes kind and before")),
        }
    }
    Ok(out)
}

/// The timeline's answer, or 404 `not_found`.
pub(crate) fn timeline_answer(
    on: bool,
    opened: Opened,
    store: &Store,
    id: &str,
    q: &HashMap<String, String>,
) -> Said {
    let db = gate(on, opened)?;
    let ask = asked(q)?;
    let item = item_of(&db, id)?;
    let view = db.split_view(&item.project).map_err(read_failed)?;
    let view = view.ok_or_else(no_item)?;
    if !view.items.iter().any(|i| i.id == item.id) {
        return Err(no_item());
    }
    let ids = with_under(&view.items, &item.id);
    let all = lines_of(&db, store, &view, &ids).map_err(read_failed)?;
    let mut counts: BTreeMap<&str, usize> = KINDS.into_iter().map(|k| (k, 0)).collect();
    for l in &all {
        *counts.entry(l.kind).or_default() += 1;
    }
    let after = |l: &&Line| match &ask.before {
        Some((at, id)) => l.place() < (at.as_str(), id.as_str()),
        None => true,
    };
    let mut left = all
        .iter()
        .filter(|l| ask.kind.is_none_or(|k| k == l.kind))
        .filter(after);
    let page: Vec<&Line> = left.by_ref().take(PAGE).collect();
    let next = match (page.last(), left.next()) {
        (Some(l), Some(_)) => Some(format!("{}{CUT}{}", l.at, l.id)),
        _ => None,
    };
    let lines: Vec<Value> = page.iter().map(|l| l.json()).collect();
    Ok((
        axum::http::StatusCode::OK,
        json!({ "item": item.id, "counts": counts, "lines": lines, "next": next }),
    ))
}

/// `GET /api/v1/dev-flow/items/{id}/timeline`.
pub async fn timeline(
    State(st): State<AppState>,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let store = st.store.clone();
    let read = move || timeline_answer(plugin_on(), opened(), &store, &id, &q);
    let got = tokio::task::spawn_blocking(read).await;
    match got.unwrap_or_else(|_| Err(not_finished())) {
        Ok((status, v)) => (status, Json(v)).into_response(),
        Err(r) => r.into_response(),
    }
}
