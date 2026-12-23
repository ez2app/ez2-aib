//! Which second brain each seat is really bound to, for the person's own list of seats
//! (`GET /api/v1/seats`): the page showed the persona's usual brain after a reload, not the one the
//! seat was opened with. Read from the seat's record ([`aib_store::SeatMeta::brain_route`]) each
//! time, shown by uid and title as `GET /api/v1/brains` shows them, never the route key or a folder.
//!
//! A seat's own list (its cabin) has no such field: which brain another seat has is not told to it.
//!
//! PENDING SECURITY REVIEW: one more field, to callers that may already read `/api/v1/brains`.

use crate::registry::{Listing, Registry};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The field where the list has not looked (a seat's own row right after its open): bound, but
/// not said to what; null for a seat with none.
pub fn unread(route: Option<&str>) -> Value {
    route.map_or(Value::Null, |_| said(None, None, None, "not_read"))
}

fn said(uid: Option<String>, name: Option<String>, archived: Option<bool>, why: &str) -> Value {
    let why = (!why.is_empty()).then_some(why);
    json!({"uid": uid, "name": name, "archived": archived, "why": why})
}

/// What is known of the brains now, read once for a whole list.
pub struct Brains {
    /// The registry with the library's brains in it; `None`: it could not be read.
    all: Option<Registry>,
    /// The archived brains' uids; `None`: could not be read.
    archived: Option<BTreeSet<String>>,
}

impl Brains {
    pub fn of(r: Option<Registry>, l: &Listing, archived: Option<BTreeSet<String>>) -> Self {
        Self {
            all: r.map(|r| crate::registry::with_library(r, l)),
            archived,
        }
    }

    pub fn read(data: &std::path::Path, db: &aib_store::MessageDb) -> Self {
        Self::of(
            crate::registry::load(data).ok(),
            &crate::registry::listing_now(data),
            crate::persona_edit::archived_uids(db, "brain"),
        )
    }

    /// The brain bound by `route`: `{uid, name, archived, why}`. What is not known is null and
    /// `why` says so in a fixed word, never another brain in its place.
    pub fn bound(&self, route: &str) -> Value {
        let Some(all) = self.all.as_ref() else {
            return said(None, None, None, "brains_unreadable");
        };
        // a brain is archived under the uid it was listed by: any of its uids counts, as for
        // brain_note
        let mine = |e: &&crate::registry::Entry| e.route_key.as_deref() == Some(route);
        let lib = crate::registry::library_uid(route);
        let archived = self.archived.as_ref().map(|gone| {
            gone.contains(&lib)
                || all
                    .brains
                    .iter()
                    .filter(mine)
                    .any(|e| gone.contains(&e.uid))
        });
        match all.brains.iter().find(mine) {
            // a brain with no title is listed under its route key: that is not a name to show
            Some(e) => {
                let name = Some(e.name.clone()).filter(|n| n != route && !n.is_empty());
                let why = if archived.is_none() {
                    "archive_unreadable"
                } else {
                    ""
                };
                said(Some(e.uid.clone()), name, archived, why)
            }
            None => said(Some(lib), None, archived, "brain_not_listed"),
        }
    }
}

/// Fill `brain` in each row of the person's list.
pub fn fill(rows: &mut [Value], metas: &[aib_store::SeatMeta], read: impl FnOnce() -> Brains) {
    let route = |id: &str| {
        let m = metas.iter().find(|m| m.seat_id == id)?;
        m.brain_route.as_deref().filter(|r| !r.is_empty())
    };
    let any = rows
        .iter()
        .any(|v| v["seat_id"].as_str().and_then(route).is_some());
    let brains = any.then(read);
    for v in rows {
        let bound = v["seat_id"].as_str().and_then(route);
        v["brain"] = match (bound, brains.as_ref()) {
            (Some(r), Some(b)) => b.bound(r),
            _ => Value::Null,
        };
    }
}

/// A seat's own list: none of these fields is there at all (a null would say 「none」).
pub fn leave_out(rows: &mut [Value]) {
    for o in rows.iter_mut().filter_map(Value::as_object_mut) {
        o.remove("brain");
        o.remove("brain_told");
        o.remove("persona_used");
        o.remove("role");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::{Candidate, Entry};

    fn entry(uid: &str, name: &str, route: &str) -> Entry {
        Entry {
            uid: uid.into(),
            name: name.into(),
            what: String::new(),
            route_key: Some(route.into()),
            added_at: 0,
        }
    }

    fn library() -> Listing {
        let c = |r: &str, t: &str| Candidate {
            route_key: r.into(),
            title: t.into(),
            notes: None,
        };
        Listing::Library(vec![c("proj.web", "官網改版"), c("proj.bare", "")])
    }

    fn brains(archived: Option<&[&str]>) -> Brains {
        let r = Registry {
            roles: vec![],
            brains: vec![entry("brn_1", "付款", "proj.pay")],
        };
        let gone = archived.map(|a| a.iter().map(|u| (*u).to_owned()).collect());
        Brains::of(Some(r), &library(), gone)
    }

    #[test]
    fn a_bound_brain_is_shown_by_uid_and_title_never_its_route() {
        let b = brains(Some(&[]));
        assert_eq!(
            b.bound("proj.pay"),
            json!({"uid": "brn_1", "name": "付款", "archived": false, "why": null})
        );
        let web = crate::registry::library_uid("proj.web");
        assert_eq!(b.bound("proj.web")["uid"], web.as_str());
        assert_eq!(b.bound("proj.web")["name"], "官網改版");
        // no title, and no longer in the library: said so, the route key not shown
        assert_eq!(
            b.bound("proj.bare")["name"],
            Value::Null,
            "reason: route_shown"
        );
        let gone = b.bound("proj.gone");
        assert_eq!(gone["why"], "brain_not_listed", "reason: gone_not_said");
        assert!(!gone.to_string().contains("proj.gone"), "reason: route");
    }

    #[test]
    fn an_archived_or_unread_brain_is_said() {
        assert_eq!(brains(Some(&["brn_1"])).bound("proj.pay")["archived"], true);
        let web = crate::registry::library_uid("proj.web");
        let b = brains(Some(&[&web]));
        assert_eq!(b.bound("proj.web")["archived"], true, "reason: library_uid");
        assert_eq!(b.bound("proj.pay")["archived"], false);
        let b = brains(None).bound("proj.pay");
        assert_eq!(
            (&b["archived"], &b["why"]),
            (&Value::Null, &json!("archive_unreadable")),
            "reason: unread_archive_said_not_archived"
        );
        let b = Brains::of(None, &library(), None).bound("proj.pay");
        assert_eq!(b["why"], "brains_unreadable");
    }

    #[test]
    fn the_list_reads_the_brains_once_and_only_when_a_seat_has_one() {
        let meta = |id: &str, route: Option<&str>| aib_store::SeatMeta {
            seat_id: id.into(),
            provider: "claude".into(),
            role: None,
            cwd: "/".into(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: None,
            brain_route: route.map(str::to_owned),
            updated_at: String::new(),
            mode: None,
            axis_id: None,
            cabin: None,
        };
        let metas = [meta("a", Some("proj.pay")), meta("b", None)];
        let mut rows = vec![json!({"seat_id": "b"})];
        fill(&mut rows, &metas, || panic!("reason: read_for_nothing"));
        assert_eq!(rows[0]["brain"], Value::Null);
        rows.push(json!({"seat_id": "a"}));
        fill(&mut rows, &metas, || brains(Some(&[])));
        assert_eq!(rows[0]["brain"], Value::Null, "reason: another_seats_brain");
        assert_eq!(rows[1]["brain"]["uid"], "brn_1");
        leave_out(&mut rows);
        assert!(rows.iter().all(|r| r.get("brain").is_none()));
        assert_eq!(unread(None), Value::Null);
        assert_eq!(unread(Some("proj.pay"))["why"], "not_read");
    }
}
