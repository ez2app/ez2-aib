//! 待決收齊: everything that stands still until the person acts, in one list.
//!
//! `GET /api/v1/needs` answers `{needs: [{id, kind, seat_id?, seats?, since, deadline?, about?,
//! title?, why?, answer}], unread: [kind], not_here: [{kind, why}], look_again_at, now, rev,
//! total}`. Read only: nothing is answered, dismissed or opened here.
//!
//! | kind | what waits | from |
//! |---|---|---|
//! | `decide` | a seat's `decide` line | [`crate::seat_now`] |
//! | `ask` | a seat's question with two fixed answers | [`crate::asks`] |
//! | `merge` | a merge back that stopped for the person | `seat.merge_conflict`, `seat.merge_settings` |
//! | `next` | a seat's next step that is the person's, or held at the limit | [`crate::seat_next_send`] |
//! | `persona` | a persona card proposal | [`crate::persona_propose`] |
//! | `raise` | a seat asks for a higher permission for a time | [`crate::perm_raise`] |
//! | `site` | a site seat's push or undo | [`crate::site_seat`] |
//! | `council` | a council's conclusion, or one that stopped | the flow's `waits` |
//! | `consent` | a request queued for the owner's finger (macOS) | [`crate::consent_pending`] |
//! | `owner` | a page of this aibd waits for the owner's window | [`crate::owner_ok`] |
//! | `net` | a seat's connection held for a yes | [`crate::net_card_web`] |
//! | `quota` | an account is good again and nothing takes the seat on (the relay plugin off) | [`crate::account_relay`] |
//! | `broken` | a seat stopped on an error | sessions and [`crate::rooms`] |
//! | `login` | an account whose login or payment was refused, one an account | [`crate::account_relay`] |
//!
//! - **Who**: the owner's page only, by the rule of [`crate::consent_pending::owner_page`]
//!   (a confirmed pairing, not carried over an update, no user folder's page, no read-only
//!   preview). Anything else is 403 `needs_owner_page_only`.
//! - **Not read is said, never 0** (R25): a kind that could not be read is named in `unread` and
//!   the others are listed. A kind this machine does not have now (its plugin off, not macOS) is
//!   in `not_here`, apart from both.
//! - **An id stays**: the same card keeps its id, the one `GET /api/v1/slots` gives it where
//!   there is one, so 「晚點」 (`slot_dismiss {card_id: <id>}`) takes it off this list too.
//! - **One thing once**: a seat on an account in `login` or `quota` is in no `broken` row.
//! - **An `owner` row carries no ticket**: its id is a hash of it, and `answer` says which page
//!   waits. Nothing here can be sent back as a yes.
//! - `look_again_at`: when the list next changes with nothing happening (a deadline, a quota that
//!   frees): the page reads again then, and asks at no other time but on [`push::EVENT`].

pub mod ask_card;
pub mod push;
pub mod read;
pub mod wait_words;

use std::collections::BTreeSet;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use serde_json::{json, Value};

use crate::api::AppState;
use crate::guard::{request_id, Caller};

pub const DECIDE: &str = "decide";
pub const ASK: &str = "ask";
pub const MERGE: &str = "merge";
pub const NEXT: &str = "next";
pub const PERSONA: &str = "persona";
pub const RAISE: &str = "raise";
pub const SITE: &str = "site";
pub const COUNCIL: &str = "council";
pub const CONSENT: &str = "consent";
pub const OWNER: &str = "owner";
pub const NET: &str = "net";
pub const QUOTA: &str = "quota";
pub const BROKEN: &str = "broken";
pub const LOGIN: &str = "login";

/// Every kind this aibd reads, each of them once in what [`read::all`] gives.
pub const KINDS: [&str; 14] = [
    DECIDE, ASK, MERGE, NEXT, PERSONA, RAISE, SITE, COUNCIL, CONSENT, OWNER, NET, QUOTA, BROKEN,
    LOGIN,
];

/// One thing that waits for the person.
#[derive(Debug, Clone, PartialEq)]
pub struct Need {
    pub id: String,
    pub kind: &'static str,
    /// The seats that stand still by it, the one it is about first.
    pub seats: Vec<String>,
    /// Unix seconds; none: aibd keeps no time of it.
    pub since: Option<i64>,
    pub deadline: Option<i64>,
    /// What it is about: ids and codes, never a word a page could take for aibd's own.
    pub about: Value,
    /// Words an AI (or the person) wrote.
    pub title: Option<String>,
    /// A fixed code, or for `decide` the seat's own reason.
    pub why: Option<String>,
    /// How it is answered: `{how: "act", act, …}` with an act there already, `{how: "open",
    /// …}` on its own card, `{how: "seat"}` in the seat's conversation, `{how: "finger"}` at the
    /// system's window, `{how: "page", same, page}` on the page that asked.
    pub answer: Value,
}

impl Need {
    pub fn new(kind: &'static str, id: String, answer: Value) -> Need {
        Need {
            id,
            kind,
            seats: Vec::new(),
            since: None,
            deadline: None,
            about: Value::Null,
            title: None,
            why: None,
            answer,
        }
    }

    fn json(&self) -> Value {
        let at = |t: Option<i64>| t.map(crate::sessions::rfc3339_of_unix);
        let mut v = json!({
            "id": self.id,
            "kind": self.kind,
            "since": at(self.since),
            "answer": self.answer,
        });
        if let Some(s) = self.seats.first() {
            v["seat_id"] = json!(s);
        }
        if self.seats.len() > 1 {
            v["seats"] = json!(self.seats);
        }
        if self.deadline.is_some() {
            v["deadline"] = json!(at(self.deadline));
        }
        if !self.about.is_null() {
            v["about"] = self.about.clone();
        }
        if let Some(t) = &self.title {
            v["title"] = json!(t);
        }
        if let Some(w) = &self.why {
            v["why"] = json!(w);
        }
        v
    }
}

/// What reading one kind gave.
#[derive(Debug, Clone, PartialEq)]
pub enum Got {
    Some(Vec<Need>),
    /// It, or a part of it, could not be read: never the same as none. What was read is kept.
    Unread(Vec<Need>),
    /// This machine has none of the kind now, and why (a fixed code).
    NotHere(&'static str),
}

/// Every kind as it was read, and the times the list changes at by itself besides the
/// deadlines.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Read {
    pub kinds: Vec<(&'static str, Got)>,
    pub later: Vec<i64>,
}

/// The one list: what was taken off or ran out left out, one thing once, ordered.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub needs: Vec<Need>,
    pub unread: Vec<&'static str>,
    pub not_here: Vec<(&'static str, &'static str)>,
    pub look_again: Option<i64>,
}

/// `read` as one list at `now` (Unix seconds); `taken`: the card ids answered or put off.
///
/// The order: one with a deadline first, the nearest first; then the longest waiting; one with no
/// time known last. The id settles a tie, so a redraw moves nothing.
pub fn merge(read: &Read, taken: &BTreeSet<String>, now: i64) -> Listed {
    let mut unread = Vec::new();
    let mut not_here = Vec::new();
    let mut needs: Vec<Need> = Vec::new();
    // a kind nobody read is not read: a source left out is no empty one
    for kind in KINDS {
        match read.kinds.iter().find(|(k, _)| *k == kind).map(|(_, g)| g) {
            Some(Got::Some(all)) => needs.extend(all.iter().cloned()),
            Some(Got::NotHere(why)) => not_here.push((kind, *why)),
            Some(Got::Unread(part)) => {
                needs.extend(part.iter().cloned());
                unread.push(kind);
            }
            None => unread.push(kind),
        }
    }
    needs.retain(|n| !taken.contains(&n.id) && n.deadline.is_none_or(|d| d > now));
    let by_account: BTreeSet<String> = needs
        .iter()
        .filter(|n| [LOGIN, QUOTA].contains(&n.kind))
        .flat_map(|n| n.seats.iter().cloned())
        .collect();
    needs.retain(|n| n.kind != BROKEN || !n.seats.iter().any(|s| by_account.contains(s)));
    let mut seen = BTreeSet::new();
    needs.retain(|n| seen.insert(n.id.clone()));
    needs.sort_by(|a, b| {
        let key = |n: &Need| {
            (
                n.deadline.unwrap_or(i64::MAX),
                n.since.unwrap_or(i64::MAX),
                n.id.clone(),
            )
        };
        key(a).cmp(&key(b))
    });
    let ends = needs.iter().filter_map(|n| n.deadline);
    let look_again = ends
        .chain(read.later.iter().copied())
        .filter(|t| *t > now)
        .min();
    Listed {
        needs,
        unread,
        not_here,
        look_again,
    }
}

impl Listed {
    fn body(&self) -> Value {
        let not_here: Vec<Value> = self
            .not_here
            .iter()
            .map(|(k, why)| json!({"kind": k, "why": why}))
            .collect();
        json!({
            "needs": self.needs.iter().map(Need::json).collect::<Vec<_>>(),
            "unread": self.unread,
            "not_here": not_here,
        })
    }

    /// The same list, the same `rev`: what the page compares before it reads or draws again.
    /// Which page asks is no part of it (`same` differs from page to page).
    pub fn rev(&self) -> String {
        let mut b = self.body();
        for n in b["needs"].as_array_mut().into_iter().flatten() {
            if let Some(a) = n["answer"].as_object_mut() {
                a.remove("same");
            }
        }
        crate::seat_now::sha(&b.to_string())[..16].to_owned()
    }

    pub fn json(&self, now: i64) -> Value {
        let mut v = self.body();
        v["total"] = json!(self.needs.len());
        v["rev"] = json!(self.rev());
        v["now"] = json!(crate::sessions::rfc3339_of_unix(now));
        v["look_again_at"] = json!(self.look_again.map(crate::sessions::rfc3339_of_unix));
        v
    }
}

/// [`merge`] of everything as it is now, for the page `by` (`page:<pair>`). Blocking.
pub fn now_for(st: &AppState, by: Option<&str>) -> (Listed, i64) {
    let now = crate::rooms::now_unix();
    let read = read::all(st, by, now);
    (merge(&read, &crate::slots::taken().all(), now), now)
}

/// Something that no stored event says began or ended: the list may be another now.
pub fn touch() {
    push::touch();
}

fn refuse() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({"code": "needs_owner_page_only",
            "message": "only the owner's confirmed page reads what waits for the person",
            "request_id": request_id()})),
    )
        .into_response()
}

/// `GET /api/v1/needs`.
pub async fn list(State(st): State<AppState>, Extension(c): Extension<Caller>) -> Response {
    let Caller::Page(page) = &c else {
        return refuse();
    };
    let user_page = crate::seat_input::held_as_user_page(page).await;
    if !crate::consent_pending::owner_page(page, user_page) {
        return refuse();
    }
    let by = read::page_name(&page.digest);
    match tokio::task::spawn_blocking(move || now_for(&st, Some(&by))).await {
        Ok((l, now)) => Json(l.json(now)).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"code": "internal", "message": "internal error",
                "request_id": request_id()})),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn need(kind: &'static str, id: &str, seat: &str) -> Need {
        Need {
            seats: vec![seat.to_owned()],
            ..Need::new(kind, id.to_owned(), json!({"how": "seat"}))
        }
    }

    /// Every kind read, `with` in place of its own.
    fn read(with: Vec<(&'static str, Got)>) -> Read {
        let kinds = KINDS
            .iter()
            .map(|k| {
                let own = with.iter().find(|(w, _)| w == k);
                own.cloned().unwrap_or((*k, Got::Some(Vec::new())))
            })
            .collect();
        Read {
            kinds,
            later: Vec::new(),
        }
    }

    fn ids(l: &Listed) -> Vec<&str> {
        l.needs.iter().map(|n| n.id.as_str()).collect()
    }

    // ND1 one of each kind is one row each, with its kind, and nothing is unread
    #[test]
    fn each_kind_is_listed_once() {
        let all = KINDS
            .iter()
            .map(|k| (*k, Got::Some(vec![need(k, &format!("{k}:1"), k)])))
            .collect();
        let l = merge(&read(all), &BTreeSet::new(), 100);
        let mut got: Vec<&str> = l.needs.iter().map(|n| n.kind).collect();
        got.sort_unstable();
        let mut want = KINDS.to_vec();
        want.sort_unstable();
        assert_eq!(got, want, "reason: a_kind_not_listed");
        assert!(l.unread.is_empty() && l.not_here.is_empty());
        assert_eq!(l.json(100)["total"], KINDS.len());
    }

    // ND2 a kind not read is named, the others are listed; one left out altogether is not read
    // either; one this machine does not have is neither
    #[test]
    fn what_is_not_read_is_said_and_never_none() {
        let mut r = read(vec![
            (COUNCIL, Got::Unread(vec![need(COUNCIL, "wait:1", "c")])),
            (CONSENT, Got::NotHere("not_macos")),
            (DECIDE, Got::Some(vec![need(DECIDE, "now:a", "a")])),
        ]);
        r.kinds.retain(|(k, _)| *k != NET);
        let v = merge(&r, &BTreeSet::new(), 100).json(100);
        assert_eq!(
            v["unread"],
            json!([COUNCIL, NET]),
            "reason: unread_as_none {v}"
        );
        assert_eq!(
            v["not_here"],
            json!([{"kind": CONSENT, "why": "not_macos"}]),
            "reason: not_here_not_said"
        );
        assert_eq!(v["needs"][0]["id"], "now:a", "reason: others_lost");
        assert_eq!(v["needs"][1]["id"], "wait:1", "reason: part_read_lost");
    }

    // ND3 the nearest deadline first, then the longest waiting, no time known last
    #[test]
    fn the_order_is_deadline_then_the_longest_waiting() {
        let with = |id: &str, since: Option<i64>, deadline: Option<i64>| Need {
            since,
            deadline,
            ..need(ASK, id, id)
        };
        let all = vec![
            with("no_time", None, None),
            with("young", Some(90), None),
            with("old", Some(10), None),
            with("ends_late", Some(1), Some(900)),
            with("ends_soon", Some(99), Some(200)),
        ];
        let l = merge(&read(vec![(ASK, Got::Some(all))]), &BTreeSet::new(), 100);
        assert_eq!(
            ids(&l),
            ["ends_soon", "ends_late", "old", "young", "no_time"],
            "reason: order"
        );
        assert_eq!(l.look_again, Some(200), "reason: look_again");
    }

    // ND4 what ran out or was put off is no longer listed; at its very end it is over
    #[test]
    fn what_ran_out_or_was_put_off_goes() {
        let at = |id: &str, deadline| Need {
            deadline: Some(deadline),
            ..need(NET, id, id)
        };
        let r = read(vec![
            (NET, Got::Some(vec![at("over", 100), at("on", 101)])),
            (ASK, Got::Some(vec![need(ASK, "ask:later", "s")])),
        ]);
        let taken = BTreeSet::from(["ask:later".to_owned()]);
        assert_eq!(ids(&merge(&r, &taken, 100)), ["on"], "reason: gone_kept");
    }

    // ND5 a seat on a refused account is in that account's row alone; another broken seat stays
    #[test]
    fn a_refused_account_is_one_row_and_not_a_broken_seat_too() {
        let mut login = need(LOGIN, "login:claude:a", "s1");
        login.seats.push("s2".into());
        let r = read(vec![
            (LOGIN, Got::Some(vec![login])),
            (QUOTA, Got::Some(vec![need(QUOTA, "quota:s4:1", "s4")])),
            (
                BROKEN,
                Got::Some(
                    ["s1", "s2", "s3", "s4"]
                        .map(|s| need(BROKEN, &format!("broken:{s}"), s))
                        .to_vec(),
                ),
            ),
        ]);
        let l = merge(&r, &BTreeSet::new(), 100);
        assert_eq!(
            ids(&l),
            ["broken:s3", "login:claude:a", "quota:s4:1"],
            "reason: one_thing_twice"
        );
        let v = l.json(100);
        assert_eq!(v["needs"][1]["seat_id"], "s1");
        assert_eq!(
            v["needs"][1]["seats"],
            json!(["s1", "s2"]),
            "reason: seats_not_said"
        );
    }

    // ND6 the rev is the list's alone: the clock and the page asking change nothing, a change does
    #[test]
    fn the_rev_changes_with_the_list_and_nothing_else() {
        let owner = |same: bool| {
            let n = Need::new(
                OWNER,
                "owner:1".into(),
                json!({"how": "page", "same": same, "page": "ab12"}),
            );
            merge(
                &read(vec![(OWNER, Got::Some(vec![n]))]),
                &BTreeSet::new(),
                1,
            )
        };
        assert_eq!(
            owner(true).rev(),
            owner(false).rev(),
            "reason: rev_of_the_page"
        );
        assert_eq!(owner(true).json(1)["rev"], owner(true).json(9)["rev"]);
        let none = merge(&read(Vec::new()), &BTreeSet::new(), 1);
        assert_ne!(owner(true).rev(), none.rev(), "reason: rev_stays");
        let unread = merge(
            &read(vec![(ASK, Got::Unread(Vec::new()))]),
            &BTreeSet::new(),
            1,
        );
        assert_ne!(unread.rev(), none.rev(), "reason: unread_has_no_rev");
    }
}
