//! AI Dev Flow's 紀錄 of an item (FLOW 3.3.3 做法 r3 §4): what was said, agreed, handed in and
//! reviewed of it and of all under it, one line each, the latest first.
//!
//! `GET /api/v1/dev-flow/items/{id}/timeline?kind=&before=`: the page's and the start-up token's
//! (a seat's token is refused by the guard, as the tree's). **Nothing is kept for it**: each
//! line is worked out from the tickets, the send-backs and the councils at that moment.
//!
//! - A line says what happened, to which item, who did it, when, and the id of the row it is
//!   of; what a ticket says is read with the ticket. The person's own words of a 不對 are there
//!   in full: the page shows them as plain text.
//! - Each thing is of one kind, so the counts of the kinds add up to the whole.
//! - [`PAGE`] lines a page. `next` is the last one's time and id: asked again with it as
//!   `before`, the lines go on after it, whatever was written meanwhile.

use crate::dev_flow::{gate, not_finished, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::{bad, item_of, Said};
use aib_store::flow::{FlowDb, ItemRow, TicketKind, TicketRow};
use axum::extract::{Path as UrlPath, Query};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How many lines a page has.
pub const PAGE: usize = 50;
/// What the person said of it (不對, with what the person saw).
pub const WORDS: &str = "words";
/// What the person agreed to (對).
pub const AGREE: &str = "agree";
/// A claim or a done.
pub const TICKET: &str = "ticket";
pub const REVIEW: &str = "review";
/// 遇事不決, begun and concluded.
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

/// Every line of `ids`, the latest first.
fn lines_of(
    db: &FlowDb,
    project: &str,
    ids: &BTreeSet<String>,
) -> aib_store::Result<Vec<Line>> {
    let mut out = Vec::new();
    for id in ids {
        for t in db.tickets_of(id)? {
            out.extend(of_ticket(db, t)?);
        }
    }
    for c in db.councils_of(project)? {
        if !ids.contains(&c.council.item) {
            continue;
        }
        if let Some(end) = c.conclusion {
            out.push(Line {
                at: end.at,
                id: end.id,
                kind: COUNCIL,
                what: "concluded",
                item: c.council.item.clone(),
                by: end.by,
                more: vec![
                    ("council", json!(c.council.id)),
                    ("verdict", json!(end.verdict)),
                ],
            });
        }
        out.push(Line {
            at: c.council.opened_at,
            id: c.council.id.clone(),
            kind: COUNCIL,
            what: "opened",
            item: c.council.item,
            by: c.council.by,
            more: vec![("council", json!(c.council.id))],
        });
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
                let at = v.split_once(CUT).filter(|(a, i)| !a.is_empty() && !i.is_empty());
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
    id: &str,
    q: &HashMap<String, String>,
) -> Said {
    let db = gate(on, opened)?;
    let ask = asked(q)?;
    let item = item_of(&db, id)?;
    let items = db.tree(&item.project).map_err(read_failed)?;
    let items = items.map(|t| t.items).unwrap_or_default();
    let ids = with_under(&items, &item.id);
    let all = lines_of(&db, &item.project, &ids).map_err(read_failed)?;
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
    UrlPath(id): UrlPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let read = move || timeline_answer(plugin_on(), opened(), &id, &q);
    let got = tokio::task::spawn_blocking(read).await;
    match got.unwrap_or_else(|_| Err(not_finished())) {
        Ok((status, v)) => (status, Json(v)).into_response(),
        Err(r) => r.into_response(),
    }
}
