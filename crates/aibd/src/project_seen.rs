//! 9ad07 12-16 (Andy 「還有什麼沒修的全修」, the projects page): each top item of the tree says
//! which seats worked on it (`seats_ever`, `[{seat, at}]`, newest first) and when one last did
//! (`last_open_at`), so picking a project brings its seats back (39ac5's shape).
//!
//! Read from what aibd already keeps, no migration (an older aibd still opens the store):
//! - a seat **worked on** a top item when its code is the `owner`, in `with` or the `reviewer`
//!   of the item or of any item under it (the tree's own record: on Andy's Mac 12-16 744 of 769
//!   items name an owner; seat codes are the first five of a seat id, [`crate::seats::seat_code`]),
//!   or when it has an assignment there now (the workspace table). A code no seat of this aibd
//!   has (a 1.x seat, a person) is left out: it cannot be brought back;
//! - its `at` is when one of its sessions last began (a process, `pid` > 0, as
//!   `persona_last_open` counts them), else when the seat was made; an assignment newer than
//!   that is its `at`.
//!
//! A seat on two projects reads the same `at` on both: a session does not say which item it
//! worked on. Times are aibd's UTC RFC 3339, so the newest is the greatest.

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The keys of an item that name its seats.
const SEAT_KEYS: [&str; 3] = ["owner", "with", "reviewer"];

/// The top item of each item: its farthest parent that is in the tree, or itself (a parent that
/// is empty, not in the tree, itself or a loop ends it).
struct Tops<'a>(HashMap<&'a str, &'a str>);

impl<'a> Tops<'a> {
    fn of(tree: &'a Value) -> Tops<'a> {
        let nodes = nodes_of(tree);
        let ids: HashSet<&str> = nodes.iter().filter_map(|n| n["id"].as_str()).collect();
        let mut parent = HashMap::new();
        for n in nodes {
            if let (Some(i), Some(p)) = (n["id"].as_str(), n["parent"].as_str()) {
                if p != i && ids.contains(p) {
                    parent.entry(i).or_insert(p);
                }
            }
        }
        Tops(parent)
    }

    fn top(&self, id: &str) -> String {
        let mut cur = id;
        let mut steps = 0usize;
        while let Some(p) = self.0.get(cur).copied() {
            steps += 1;
            if p == id || steps > crate::assign::ANCESTORS_MAX {
                break;
            }
            cur = p;
        }
        cur.to_owned()
    }
}

fn nodes_of(tree: &Value) -> &[Value] {
    tree["nodes"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// The seat codes an item names (`owner`, `with`, `reviewer`; a string or a list), five
/// lower-case hex characters each; anything else (a person's name) is not one.
fn codes_of(n: &Value) -> Vec<&str> {
    let mut out = Vec::new();
    for k in SEAT_KEYS {
        let v = &n[k];
        let one = v.as_str().into_iter();
        let many = v.as_array().into_iter().flatten().filter_map(Value::as_str);
        for c in one.chain(many) {
            let c = c.trim().trim_start_matches('@');
            if c.len() == 5 && c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
                out.push(c);
            }
        }
    }
    out
}

/// A seat of this aibd: its id, when it was made, when one of its sessions last began.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatSeen {
    pub seat_id: String,
    pub created_at: String,
    pub last_start: Option<String>,
}

/// An assignment there is now: `(node, seat, created)`.
pub type Assigned = (String, String, String);

/// For each top item: `(seat, at)`, newest first (then by seat id).
/// `assigned`: `(node, seat, created)` of the assignments there are now.
pub fn seen(
    tree: &Value,
    seats: &[SeatSeen],
    assigned: &[Assigned],
) -> BTreeMap<String, Vec<(String, String)>> {
    let tops = Tops::of(tree);
    let mut by_code: HashMap<String, Vec<&SeatSeen>> = HashMap::new();
    let mut by_id: HashMap<&str, &SeatSeen> = HashMap::new();
    for s in seats {
        by_code
            .entry(crate::seats::seat_code(&s.seat_id))
            .or_default()
            .push(s);
        by_id.insert(s.seat_id.as_str(), s);
    }
    // (top, seat) -> the newest assignment there (or none: named by the tree only)
    let mut on: BTreeMap<(String, &str), Option<&str>> = BTreeMap::new();
    for n in nodes_of(tree) {
        let Some(id) = n["id"].as_str() else {
            continue;
        };
        for c in codes_of(n) {
            for s in by_code.get(c).into_iter().flatten() {
                on.entry((tops.top(id), s.seat_id.as_str())).or_insert(None);
            }
        }
    }
    for (node, seat, created) in assigned {
        let Some(s) = by_id.get(seat.as_str()) else {
            continue;
        };
        let at = on
            .entry((tops.top(node), s.seat_id.as_str()))
            .or_insert(None);
        if at.is_none_or(|a| created.as_str() > a) {
            *at = Some(created.as_str());
        }
    }
    let mut out: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for ((top, seat), assigned_at) in on {
        let Some(s) = by_id.get(seat) else {
            continue;
        };
        let worked = s.last_start.as_deref().unwrap_or(s.created_at.as_str());
        let at = assigned_at.map_or(worked, |a| a.max(worked));
        out.entry(top)
            .or_default()
            .push((seat.to_owned(), at.to_owned()));
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }
    out
}

/// What [`seen`] needs besides the tree, read once: the seats with their last start, and the
/// assignments now (none when the workspace library is not open). Blocking (SQLite).
pub fn read(store: &aib_store::Store) -> aib_store::Result<(Vec<SeatSeen>, Vec<Assigned>)> {
    let last = store.seat_last_starts()?;
    let seats = store
        .seats()?
        .into_iter()
        .map(|s| SeatSeen {
            last_start: last.get(&s.seat_id).cloned(),
            seat_id: s.seat_id,
            created_at: s.created_at,
        })
        .collect();
    let assigned = crate::assign::db()
        .and_then(|db| db.list(None, None).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|r| (r.node_id, r.seat_id, r.created))
        .collect();
    Ok((seats, assigned))
}

/// Puts `last_open_at` and `seats_ever` on each top item of `picked`.
pub fn add_to(picked: &mut [Value], tree: &Value, seen: &BTreeMap<String, Vec<(String, String)>>) {
    let tops = Tops::of(tree);
    for n in picked {
        let Some(id) = n["id"].as_str() else {
            continue;
        };
        if tops.top(id) != id {
            continue;
        }
        let list = seen.get(id).map(Vec::as_slice).unwrap_or_default();
        n["last_open_at"] = json!(list.first().map(|(_, at)| at));
        n["seats_ever"] = Value::Array(
            list.iter()
                .map(|(seat, at)| json!({"seat": seat, "at": at}))
                .collect(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "seat_aaaa1000000000ab";
    const B: &str = "seat_bbbb2000000000cd";
    const C: &str = "seat_cccc3000000000ef";

    fn tree() -> Value {
        json!({"nodes": [
            {"id": "P", "parent": null, "owner": "Andy"},
            {"id": "P.1", "parent": "P", "owner": "aaaa1"},
            {"id": "P.1.a", "parent": "P.1", "with": ["bbbb2", "@cccc3"]},
            {"id": "Q", "parent": "", "reviewer": "cccc3"},
            {"id": "R", "parent": "gone", "owner": "dddd4"}]})
    }

    fn seat(id: &str, made: &str, start: Option<&str>) -> SeatSeen {
        SeatSeen {
            seat_id: id.into(),
            created_at: made.into(),
            last_start: start.map(Into::into),
        }
    }

    fn s(seat: &str, at: &str) -> (String, String) {
        (seat.into(), at.into())
    }

    fn seats() -> Vec<SeatSeen> {
        vec![
            seat(A, "2026-12-01T00:00:00Z", Some("2026-12-05T00:00:00Z")),
            seat(B, "2026-12-02T00:00:00Z", None),
            seat(C, "2026-12-03T00:00:00Z", Some("2026-12-09T00:00:00Z")),
        ]
    }

    /// A seat the tree names on an item deep under a top item is that top item's, newest first;
    /// one never started reads when it was made; a person or a code no seat has is left out.
    #[test]
    fn the_seats_an_items_tree_names_are_its_top_items() {
        let got = seen(&tree(), &seats(), &[]);
        assert_eq!(
            got.get("P"),
            Some(&vec![
                s(C, "2026-12-09T00:00:00Z"),
                s(A, "2026-12-05T00:00:00Z"),
                s(B, "2026-12-02T00:00:00Z"),
            ]),
            "reason: deep_seats_not_on_top"
        );
        assert_eq!(got.get("Q"), Some(&vec![s(C, "2026-12-09T00:00:00Z")]));
        assert_eq!(got.get("P.1"), None, "reason: inner_item_listed");
        assert_eq!(got.get("R"), None, "reason: unknown_code_listed");
    }

    /// An assignment counts the seat for its top item, and is its `at` when newer.
    #[test]
    fn an_assignment_puts_its_seat_on_the_top_item() {
        let got = seen(
            &tree(),
            &seats(),
            &[
                ("R".into(), B.into(), "2026-12-10T00:00:00Z".into()),
                (
                    "R".into(),
                    "seat_gone".into(),
                    "2026-12-11T00:00:00Z".into(),
                ),
            ],
        );
        assert_eq!(
            got.get("R"),
            Some(&vec![s(B, "2026-12-10T00:00:00Z")]),
            "reason: assignment_not_counted"
        );
    }

    /// Only the top items get the keys; one no seat ever worked on reads null and [].
    #[test]
    fn only_top_items_get_the_keys() {
        let seen = seen(&tree(), &seats(), &[]);
        let mut picked = vec![json!({"id": "P"}), json!({"id": "P.1"}), json!({"id": "R"})];
        add_to(&mut picked, &tree(), &seen);
        assert_eq!(picked[0]["last_open_at"], "2026-12-09T00:00:00Z");
        assert_eq!(
            picked[0]["seats_ever"][0],
            json!({"seat": C, "at": "2026-12-09T00:00:00Z"})
        );
        assert!(
            picked[1].get("seats_ever").is_none(),
            "reason: inner_item_has_keys"
        );
        assert_eq!(picked[2]["last_open_at"], Value::Null);
        assert_eq!(picked[2]["seats_ever"], json!([]), "reason: orphan_not_top");
    }

    /// Only five lower-case hex characters are a code.
    #[test]
    fn only_seat_codes_are_read_from_an_item() {
        let n = json!({"owner": "Andy", "with": ["ab12f", "AB12F", "ab12", "@cd34e", 7],
                       "reviewer": "ef56a"});
        assert_eq!(codes_of(&n), vec!["ab12f", "cd34e", "ef56a"]);
    }
}
