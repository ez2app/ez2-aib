//! What the person does next in one project, and who may be chosen for it:
//! `GET /api/v1/dev-flow/projects/{id}/next`. The page only shows it (r40/r40-flow-live.js) and
//! judges nothing itself; a read, nothing is written or kept for it. The page's and the start-up
//! token's (a seat's token is refused by the guard). With the plugin off it is 409 `plugin_off`,
//! as every read of the flow is.
//!
//! | key | what |
//! |---|---|
//! | `at` | the station the project is at, as `…/waiting` says it |
//! | `next` | `{"kind", "station", "item"?, "n"?, "version"?}`: the one next thing ([`Next`]) |
//! | `collect` | the seats that are not put away: `can` keep the notes of a talk, or `why` not |
//! | `collector` | the seat that keeps them now, the same way; null: no talk |
//! | `open` | the brands: `can` one be opened that works the flow, or `why` not |
//! | `review` | `need`, the `seats` that review here, the `tasks` with too few, and the brands |
//! | `queued`, `limit` | this project's seats that wait for a place to run, and how many places |
//!
//! Which seat may keep notes and which brand may review are [`no_collect`] and [`no_review`].
//! 甲線 makes the shared functions the acts refuse by: those take the place of these two.

use crate::api::AppState;
use crate::dev_flow::{gate, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::Said;
use crate::dev_flow_board::{said, waiting_answer};
use crate::dev_flow_brand::Has;
use crate::dev_flow_read::flow_mode_may;
use crate::dev_flow_split::view_json;
use crate::dev_flow_steps::REVIEWS_NEEDED;
use aib_store::flow::Role;
use aib_store::{Store, ARCHIVED};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{json, Value};
use std::collections::HashMap;

/// The seat is read-only (or its mode is not known): it has no tool to write a note with.
pub const CANNOT_NOTE: &str = "collector_cannot_note";
/// The seat was put away, or is not there any more.
pub const GONE: &str = "gone";
/// The brand's seats cannot hand in a review yet.
pub const NO_REVIEW_YET: &str = "no_review_ticket_yet";
/// The brands [`NO_REVIEW_YET`] is said of, until the shared receiver is built.
const REVIEW_NOT_YET: [&str; 3] = ["grok", "copilot", "agy"];

/// Why a seat of `mode` cannot keep the notes of a talk; none: it can.
pub fn no_collect(mode: Option<&str>) -> Option<&'static str> {
    (!flow_mode_may(mode)).then_some(CANNOT_NOTE)
}

/// Why `brand` cannot be chosen to review; none: it can.
pub fn no_review(brand: &str, has: Has) -> Option<&'static str> {
    if REVIEW_NOT_YET.contains(&brand) {
        return Some(NO_REVIEW_YET);
    }
    crate::dev_flow_brand::no_review(brand, has)
}

/// The one next thing, in the order they are asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// No talk and nothing made by hand: ask an AI in.
    Invite,
    /// A talk with nothing agreed yet.
    Talk,
    /// Something is agreed and no draft was made of it.
    MakeDraft,
    /// The last draft (`version`) waits for the person's own yes.
    ConfirmDraft,
    /// The draft is confirmed; the breaker is at it.
    Breaking,
    /// `n` small items whose 怎麼試 is not confirmed, the first of them `item`.
    ConfirmTests,
    /// No team was made for this breakdown.
    MakeTeam,
    /// There is a team, and nobody writes yet.
    AgreeTeam,
    /// `n` tasks with fewer reviewers than are needed.
    Reviewers,
    /// `n` things wait for the person (`…/waiting`).
    ForYou,
    /// The AIs are at it.
    Working,
    Done,
}

impl Next {
    pub fn as_str(self) -> &'static str {
        match self {
            Next::Invite => "invite",
            Next::Talk => "talk",
            Next::MakeDraft => "make_draft",
            Next::ConfirmDraft => "confirm_draft",
            Next::Breaking => "breaking",
            Next::ConfirmTests => "confirm_tests",
            Next::MakeTeam => "make_team",
            Next::AgreeTeam => "agree_team",
            Next::Reviewers => "reviewers",
            Next::ForYou => "for_you",
            Next::Working => "working",
            Next::Done => "done",
        }
    }

    /// The page's station it is done at.
    pub fn station(self) -> &'static str {
        match self {
            Next::Invite | Next::Talk => "talk",
            Next::MakeDraft | Next::ConfirmDraft => "draft",
            Next::Breaking | Next::ConfirmTests => "split",
            Next::MakeTeam | Next::AgreeTeam | Next::Reviewers => "team",
            Next::ForYou | Next::Working => "dev",
            Next::Done => "done",
        }
    }
}

/// What [`next_of`] judges by: read once, no words of anyone in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub talk: bool,
    pub points: bool,
    /// The last draft: its version, and whether it is confirmed.
    pub draft: Option<(i64, bool)>,
    pub items: bool,
    /// The small items to do whose 怎麼試 is not confirmed, in the tree's order.
    pub tests_open: Vec<String>,
    pub tasks: usize,
    pub plan: bool,
    pub written: bool,
    /// The tasks with fewer reviewers than [`REVIEWS_NEEDED`].
    pub short: usize,
    pub waiting: usize,
    /// A step moved (`station_now` is `dev`), or all is done.
    pub begun: bool,
    pub done: bool,
}

/// The next thing and how many of it there are.
pub fn next_of(f: &Facts) -> (Next, Option<usize>) {
    if f.done {
        return (Next::Done, None);
    }
    if !f.begun {
        // one made by hand has items and no draft: it is at its items
        match f.draft {
            None if !f.items && !f.talk => return (Next::Invite, None),
            None if !f.items && !f.points => return (Next::Talk, None),
            None if !f.items => return (Next::MakeDraft, None),
            Some((_, false)) => return (Next::ConfirmDraft, None),
            Some((_, true)) if !f.items => return (Next::Breaking, None),
            _ => {}
        }
    }
    if !f.tests_open.is_empty() {
        return (Next::ConfirmTests, Some(f.tests_open.len()));
    }
    if !f.begun && !f.written {
        let made = if f.plan {
            Next::AgreeTeam
        } else {
            Next::MakeTeam
        };
        return (made, None);
    }
    if f.short > 0 {
        return (Next::Reviewers, Some(f.short));
    }
    if f.waiting > 0 {
        return (Next::ForYou, Some(f.waiting));
    }
    (Next::Working, None)
}

/// What aibd knows of the machine and its seats, read by the route.
#[derive(Debug, Clone, Default)]
pub(crate) struct Around {
    /// (brand, why it cannot be opened to work the flow, why it cannot review).
    pub(crate) brands: Vec<(String, Option<String>, Option<&'static str>)>,
    pub(crate) queued: Vec<(String, usize)>,
    pub(crate) limit: usize,
}

/// `{"seat", "can", "why"}` of a seat for the notes.
fn collect_json(seat: &str, there: bool, mode: Option<&str>) -> Value {
    let why = if there { no_collect(mode) } else { Some(GONE) };
    json!({ "seat": seat, "can": why.is_none(), "why": why })
}

/// The route's answer, or 404 and the refusals of every read of the flow.
pub(crate) fn next_answer(
    on: bool,
    opened: impl Fn() -> Opened,
    store: &Store,
    around: &Around,
    id: &str,
) -> Said {
    // the gate first, and the project: the same answers `…/waiting` gives
    let (_, wait) = waiting_answer(on, opened(), store, id)?;
    let db = gate(on, opened())?;
    let Some(view) = db.split_view(id).map_err(read_failed)? else {
        return Err(Refused::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "no such project",
        ));
    };
    let mut split = view_json(&view, None);
    let rows: Vec<Value> = match split["items"].take() {
        Value::Array(rows) => rows,
        _ => Vec::new(),
    };
    let by_id: HashMap<&str, &Value> = rows
        .iter()
        .filter_map(|r| r["id"].as_str().map(|i| (i, r)))
        .collect();
    // put aside itself, or under one that is
    let out = |r: &Value| {
        let mut at = Some(r);
        for _ in 0..=rows.len() {
            let Some(x) = at else { return false };
            if !x["deferred"].is_null() {
                return true;
            }
            at = x["parent"].as_str().and_then(|p| by_id.get(p).copied());
        }
        true
    };
    let to_do = |layer: &str| -> Vec<&str> {
        rows.iter()
            .filter(|r| r["layer"] == layer && !out(r))
            .filter_map(|r| r["id"].as_str())
            .collect()
    };
    let locked = |i: &&str| by_id.get(i).is_some_and(|r| r["tests_locked"] == true);
    // nothing to try is nothing to confirm
    let tried = |i: &&str| {
        by_id
            .get(i)
            .is_some_and(|r| r["how_to_test"].as_str().is_some_and(|t| !t.is_empty()))
    };
    let tests_open: Vec<String> = to_do("minor")
        .into_iter()
        .filter(|i| tried(i) && !locked(i))
        .map(str::to_owned)
        .collect();
    let tasks = to_do("task");

    let named = db.named_in(id).map_err(read_failed)?;
    let of = |role: Role, item: &str| {
        named
            .iter()
            .filter(|n| n.role == role && n.item == item)
            .map(|n| n.seat.as_str())
            .collect::<Vec<_>>()
    };
    let seats = store.seats().map_err(read_failed)?;
    let metas = store.seat_metas().map_err(read_failed)?;
    let there = |s: &str| seats.iter().any(|x| x.seat_id == s && x.state != ARCHIVED);
    let mode = |s: &str| {
        let m = metas.iter().find(|m| m.seat_id == s);
        m.and_then(|m| m.mode.clone())
    };
    let mut reviewers: Vec<&str> = Vec::new();
    for n in named.iter().filter(|n| n.role == Role::Review) {
        if there(&n.seat) && !reviewers.contains(&n.seat.as_str()) {
            reviewers.push(&n.seat);
        }
    }
    let short: Vec<&str> = tasks
        .iter()
        .copied()
        .filter(|t| {
            let writes = of(Role::Write, t);
            let reads = of(Role::Review, t)
                .into_iter()
                .filter(|s| there(s) && !writes.contains(s))
                .count();
            reads < REVIEWS_NEEDED
        })
        .collect();

    let talk = db.talk(id).map_err(read_failed)?;
    let drafts = db.drafts(id).map_err(read_failed)?;
    let last = drafts.last();
    let station = wait["station_now"].as_str().unwrap_or_default();
    let of_plan = view.breakdown.as_ref().map(|b| b.version);
    let plans = db.team_plans(id).map_err(read_failed)?;
    let facts = Facts {
        talk: talk.is_some(),
        points: !db.points(id).map_err(read_failed)?.is_empty(),
        draft: last.map(|d| (d.version, d.lock.is_some())),
        items: !rows.is_empty(),
        tests_open,
        tasks: tasks.len(),
        plan: plans.iter().any(|p| Some(p.breakdown_version) == of_plan),
        written: tasks.iter().any(|t| !of(Role::Write, t).is_empty()),
        short: short.len(),
        waiting: wait["total"].as_u64().unwrap_or(0) as usize,
        begun: station == crate::dev_flow_board::STATION_DEV,
        done: station == crate::dev_flow_board::STATION_DONE,
    };
    let (kind, n) = next_of(&facts);
    let mut next = json!({ "kind": kind.as_str(), "station": kind.station() });
    if let Some(n) = n {
        next["n"] = json!(n);
    }
    if kind == Next::ConfirmTests {
        next["item"] = json!(facts.tests_open.first());
    }
    if kind == Next::ConfirmDraft {
        next["version"] = json!(facts.draft.map(|d| d.0));
    }

    let collect: Vec<Value> = seats
        .iter()
        .filter(|s| s.state != ARCHIVED)
        .map(|s| collect_json(&s.seat_id, true, mode(&s.seat_id).as_deref()))
        .collect();
    let collector = talk.map(|t| {
        let s = t.collector.strip_prefix("seat:").unwrap_or(&t.collector);
        collect_json(s, there(s), mode(s).as_deref())
    });
    let open: Vec<Value> = around
        .brands
        .iter()
        .map(|(b, no, _)| json!({ "brand": b, "can": no.is_none(), "why": no }))
        .collect();
    let brands: Vec<Value> = around
        .brands
        .iter()
        .map(|(b, _, no)| json!({ "brand": b, "can": no.is_none(), "why": no }))
        .collect();
    let queued: Vec<Value> = around
        .queued
        .iter()
        .filter(|(s, _)| named.iter().any(|n| &n.seat == s) || collector_is(&collector, s))
        .map(|(s, at)| json!({ "seat": s, "position": at }))
        .collect();
    Ok((
        StatusCode::OK,
        json!({
            "project": id,
            "at": wait["at"],
            "next": next,
            "collect": collect,
            "collector": collector,
            "open": open,
            "review": {
                "need": REVIEWS_NEEDED,
                "seats": reviewers,
                // the second one is opened once the first is there: 同意,開始做 opens the first
                "can_add": !reviewers.is_empty() && !short.is_empty(),
                "tasks": short,
                "brands": brands,
            },
            "queued": queued,
            "limit": around.limit,
        }),
    ))
}

fn collector_is(c: &Option<Value>, seat: &str) -> bool {
    c.as_ref().is_some_and(|c| c["seat"] == seat)
}

/// Why a seat of `brand` that works the flow cannot be opened here now; none: it can.
fn no_open(brand: &str, policy: &crate::config::SessionPolicy) -> Option<String> {
    if !aib_seatopen::pipe_modes(brand).contains(&"work") {
        return Some(crate::dev_flow_brand::READ_ONLY_HERE.to_owned());
    }
    if let Err(why) = crate::workspace::brand_ready(brand, policy) {
        return Some(why.to_owned());
    }
    (!crate::workspace::login_now(brand)).then(|| "not_logged_in".to_owned())
}

/// `GET /api/v1/dev-flow/projects/{id}/next`.
pub async fn next(State(st): State<AppState>, UrlPath(id): UrlPath<String>) -> Response {
    let (store, policy) = (st.store.clone(), st.policy());
    let (queued, limit) = (st.sessions.queued_seats(), st.sessions.max_running());
    let read = move || {
        let on = plugin_on();
        // the plugin off: no program is looked at
        let brands = aib_seatopen::AIB2_BRANDS.iter().filter(|_| on);
        let around = Around {
            brands: brands
                .map(|b| {
                    let has = crate::dev_flow_brand::has_now(b, &policy);
                    ((*b).to_owned(), no_open(b, &policy), no_review(b, has))
                })
                .collect(),
            queued,
            limit,
        };
        next_answer(on, opened, &store, &around, &id)
    };
    let got = tokio::task::spawn_blocking(read).await;
    said(got.unwrap_or_else(|_| Err(crate::dev_flow::not_finished())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(f: &Facts) -> (&'static str, Option<usize>) {
        let (k, n) = next_of(f);
        (k.as_str(), n)
    }

    /// The way through, from nothing to done: each thing is asked for once the one before is there.
    #[test]
    fn the_next_thing_goes_from_nothing_to_done() {
        let mut f = Facts::default();
        assert_eq!(kind(&f), ("invite", None), "reason: nothing_yet");
        f.talk = true;
        assert_eq!(kind(&f), ("talk", None), "reason: nothing_agreed");
        f.points = true;
        assert_eq!(kind(&f), ("make_draft", None), "reason: no_draft");
        f.draft = Some((1, false));
        assert_eq!(kind(&f), ("confirm_draft", None), "reason: draft_open");
        f.draft = Some((1, true));
        assert_eq!(kind(&f), ("breaking", None), "reason: no_items");
        f.items = true;
        f.tasks = 2;
        f.tests_open = vec!["a".to_owned(), "b".to_owned()];
        f.short = 2;
        assert_eq!(
            kind(&f),
            ("confirm_tests", Some(2)),
            "reason: how_to_test_easily_missed"
        );
        f.tests_open.clear();
        assert_eq!(kind(&f), ("make_team", None), "reason: no_team");
        f.plan = true;
        assert_eq!(kind(&f), ("agree_team", None), "reason: nobody_writes");
        f.written = true;
        assert_eq!(
            kind(&f),
            ("reviewers", Some(2)),
            "reason: one_reviewer_is_not_two"
        );
        f.short = 0;
        f.begun = true;
        assert_eq!(kind(&f), ("working", None), "reason: nothing_for_you");
        f.waiting = 3;
        assert_eq!(kind(&f), ("for_you", Some(3)), "reason: things_wait");
        f.done = true;
        assert_eq!(kind(&f), ("done", None), "reason: done");
    }

    /// A project made by hand has items and no talk: it is not sent back to the talk.
    #[test]
    fn a_project_made_by_hand_is_at_its_items() {
        let f = Facts {
            items: true,
            tasks: 1,
            tests_open: vec!["a".to_owned()],
            ..Facts::default()
        };
        assert_eq!(
            kind(&f),
            ("confirm_tests", Some(1)),
            "reason: sent_to_the_talk"
        );
    }

    /// A draft made while the work goes on does not take the person off the work.
    #[test]
    fn a_later_draft_does_not_stop_the_work() {
        let f = Facts {
            talk: true,
            draft: Some((2, false)),
            items: true,
            begun: true,
            written: true,
            waiting: 1,
            ..Facts::default()
        };
        assert_eq!(
            kind(&f),
            ("for_you", Some(1)),
            "reason: work_left_for_a_draft"
        );
    }

    #[test]
    fn a_read_only_seat_keeps_no_notes() {
        for m in [Some("safe"), Some("host"), Some(""), None] {
            assert_eq!(no_collect(m), Some(CANNOT_NOTE), "reason: {m:?}");
        }
        for m in ["work", "dgrs"] {
            assert_eq!(no_collect(Some(m)), None, "reason: {m}");
        }
        let gone = collect_json("seat_a", false, Some("work"));
        assert_eq!(gone["why"], GONE, "reason: gone_not_said");
    }

    #[test]
    fn three_brands_hand_in_no_review_yet() {
        for b in ["grok", "copilot", "agy"] {
            assert_eq!(no_review(b, None), Some(NO_REVIEW_YET), "reason: {b}");
        }
        assert_eq!(no_review("claude", None), None, "reason: claude");
        // what the machine says of the others still counts
        let not_here = Some(crate::dev_flow_brand::NOT_HERE);
        assert_eq!(no_review("claude", not_here), not_here, "reason: not_here");
    }

    /// The plugin off: nothing of the project is said, not even that there is one.
    #[test]
    fn nothing_is_said_with_the_plugin_off() {
        let dir = tempfile::tempdir().expect("dir");
        let store = Store::open(&dir.path().join("aibd.db")).expect("store");
        let unread = || Err("not opened".to_owned());
        let off = next_answer(false, unread, &store, &Around::default(), "dfp_x");
        let off = off.expect_err("reason: read_with_the_plugin_off");
        assert_eq!(off.code, crate::account_relay::PLUGIN_OFF);
        let on = next_answer(true, unread, &store, &Around::default(), "dfp_x");
        let on = on.expect_err("reason: not_opened_said_as_read");
        assert_ne!(on.code, crate::account_relay::PLUGIN_OFF);
    }
}
