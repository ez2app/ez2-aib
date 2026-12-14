//! FLOW 2.4.5 B (做法 r12a §2 §5, r12b B; 18992, afb95, aeb5c): a project's work is merged into the
//! folder kept for it and into no other, and a seat brings into its copy only what is there.
//!
//! Which seat's folder a copy came off is what aibd wrote when it opened the seat (`seat.opened`
//! in the main database). The base file beside the copy, which git goes by, can be written by the
//! seat: it has to be that same folder, or nothing is done. A project with no folder kept is
//! worked as before.
//!
//! No path is in an answer or a log line of this file.

use crate::dev_flow_brings::{Brings, Refusal, Reviewed};
use aib_store::flow::folders::FolderRow;
use aib_store::flow::marks::{MarkOf, SeatMark};
use aib_store::flow::{FlowDb, TicketKind, TicketRow};
use aib_store::{Store, StoreError};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

/// Why a seat's work has nothing to do with the project's folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Not {
    /// It came off another folder.
    Another,
    /// Which folder was not read: never guessed.
    Unread,
}

impl Not {
    pub fn word(self) -> &'static str {
        match self {
            Not::Another => "another_folder",
            Not::Unread => "folder_not_read",
        }
    }

    fn says(self) -> &'static str {
        match self {
            Not::Another => "its copy came off another folder than the project's; nothing merged",
            Not::Unread => "the project's folder, or the one its copy came off, was not read",
        }
    }
}

/// Whether `a` and `b` are one folder, as the system names them; none: one of them is not there
/// or was not read, so nothing is done in either.
pub fn same_folder(a: &Path, b: &Path) -> Option<bool> {
    let real = |p: &Path| std::fs::canonicalize(p).ok();
    Some(real(a)? == real(b)?)
}

/// The seat whose folder the copy of a seat came off, by how it was opened (`opened_by` of its
/// `seat.opened`). Before `with_seat_id` was kept only the code was: it names one of `seats` or
/// it is not read. A seat that shares a folder (`with_seat` and no `repo`) has no copy, and one
/// of a registered repository came off no seat.
fn came_off(opened_by: &Value, seats: &[String]) -> Result<String, Not> {
    let repo = opened_by["repo"].as_str().ok_or(Not::Another)?;
    let code = repo.strip_prefix("with:").ok_or(Not::Another)?;
    let is = |s: &&String| crate::seats::seat_code(s) == code;
    if let Some(id) = opened_by["with_seat_id"].as_str() {
        let id = id.to_owned();
        return Some(id).filter(|s| is(&s)).ok_or(Not::Unread);
    }
    let mut named = seats.iter().filter(is);
    match (named.next(), named.next()) {
        (Some(one), None) => Ok(one.clone()),
        _ => Err(Not::Unread),
    }
}

/// [`came_off`] of `seat`, from the first `seat.opened` aibd wrote of it: its open's own (one seat
/// has one; were another written later, the copy is still the first's).
pub(crate) fn source(store: &Store, seat: &str) -> Result<String, Not> {
    source_read(store, seat).unwrap_or_else(|e| {
        tracing::warn!(error = %e, seat = %seat, "dev-flow: how a seat was opened not read");
        Err(Not::Unread)
    })
}

/// [`source`], a store that cannot be read apart from a seat of which aibd wrote too little.
pub(crate) fn source_read(store: &Store, seat: &str) -> aib_store::Result<Result<String, Not>> {
    let first = store.events_for_after(seat, 0, 50)?;
    let opened = first.iter().find(|e| e.event_type == "seat.opened");
    let Some(opened) = opened else {
        return Ok(Err(Not::Unread));
    };
    let seats = store.seat_metas()?;
    let seats: Vec<String> = seats.into_iter().map(|m| m.seat_id).collect();
    Ok(came_off(&opened.payload["opened_by"], &seats))
}

/// Whether the copy of `seat`, whose base is `base` (none: read beside its copy now), came off
/// the folder kept for the project of `item`: the seat whose folder that is. With none kept it is
/// as before, and none is said.
pub fn held(
    db: &FlowDb,
    store: &Store,
    item: &str,
    seat: &str,
    base: Option<&Path>,
) -> Result<Option<String>, Not> {
    let unread = |e: aib_store::StoreError| {
        tracing::warn!(error = %e, item = %item, "dev-flow: a project's folder not read");
        Not::Unread
    };
    let of = db.item(item).map_err(unread)?.ok_or(Not::Unread)?;
    let Some(kept) = db.project_folder(&of.project).map_err(unread)? else {
        return Ok(None);
    };
    came_to(store, seat, base, &kept)?;
    Ok(Some(kept.owner))
}

/// Whether the copy of `seat` came off the folder `kept`, as [`held`] says it.
fn came_to(store: &Store, seat: &str, base: Option<&Path>, kept: &FolderRow) -> Result<(), Not> {
    if source(store, seat)? != kept.owner {
        return Err(Not::Another);
    }
    let read = || {
        let meta = store.seat_meta(seat).ok()??;
        Some(crate::seat_worktree::base_of(Path::new(&meta.cwd))?.0)
    };
    let base = base.map(Path::to_path_buf).or_else(read);
    match same_folder(&base.ok_or(Not::Unread)?, Path::new(&kept.folder)) {
        Some(true) => Ok(()),
        Some(false) => Err(Not::Another),
        None => Err(Not::Unread),
    }
}

/// The copy of `seat` came off another folder than `kept`: it writes nothing more of that project.
/// Not read is not said (R25): it is called as any, and refused when it files.
pub fn off_another(store: &Store, seat: &str, kept: &FolderRow) -> bool {
    came_to(store, seat, None, kept) == Err(Not::Another)
}

/// A task let go of when its project moved to another folder, as `project_folders.left_claims`
/// has it (r12d §1): its last claim then, and whether the head its work was counted from went
/// along. Only aibd writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    pub item: String,
    pub claim: String,
    pub there: bool,
}

fn left_by(moved: &FolderRow) -> aib_store::Result<Vec<Left>> {
    serde_json::from_str(&moved.left)
        .map_err(|_| StoreError::Invalid("what a project's move let go of is not read"))
}

/// The claims of `item` in order, and how many of them a move let go of with their head left
/// behind: the work is counted from the one after them (r12d §1).
fn claims_of(db: &FlowDb, item: &str) -> aib_store::Result<(Vec<TicketRow>, usize)> {
    let mut claims = db.tickets_of(item)?;
    claims.retain(|t| t.kind == TicketKind::Claim.as_str());
    let Some(of) = db.item(item)? else {
        return Ok((claims, 0));
    };
    let mut from = 0usize;
    for moved in db.folders_of(&of.project)? {
        let left = left_by(&moved)?;
        for l in left.iter().filter(|l| l.item == item && !l.there) {
            let at = claims.iter().position(|t| t.id == l.claim);
            let at = at.ok_or(StoreError::Invalid("a claim let go of is not the task's"))?;
            from = from.max(at + 1);
        }
    }
    Ok((claims, from))
}

/// The claim the work of `item` is counted from, for everything that counts it: its first, or the
/// first after the last move that let go of it and left that head behind. None: it is to be
/// claimed (again).
pub fn first_claim(db: &FlowDb, item: &str) -> aib_store::Result<Option<TicketRow>> {
    let (claims, from) = claims_of(db, item)?;
    Ok(claims.into_iter().nth(from))
}

/// `marks` with each claim a move let go of, as [`first_claim`] counts, said to be.
pub fn mark_let_go(db: &FlowDb, marks: &mut [SeatMark]) -> aib_store::Result<()> {
    let mut items = BTreeSet::new();
    for moved in db.folders_left()? {
        items.extend(left_by(&moved)?.into_iter().map(|l| l.item));
    }
    for item in items {
        let (_, n) = claims_of(db, &item)?;
        let of = |m: &&mut SeatMark| m.of == MarkOf::Claim && m.item == item;
        for m in marks.iter_mut().filter(of).take(n) {
            m.let_go = true;
        }
    }
    Ok(())
}

/// [`held`] as 合回 says it: none, go on.
pub fn refusal(
    db: &FlowDb,
    store: &Store,
    (item, writer): (&str, &str),
    base: Option<&Path>,
) -> Option<Refusal> {
    held(db, store, item, writer, base).err().map(said)
}

fn said(not: Not) -> Refusal {
    Refusal {
        code: not.word(),
        message: not.says(),
        more: json!({}),
    }
}

/// What 合回 asks of the flow while it holds the folder `base`, before git reads the commits and
/// again before it merges: `base` is the project's folder, the seat whose folder aibd says that is
/// is not in a turn (`author`, the base file's word for it, has to be that seat: afb95 449ff0a17
/// L1), and [`crate::dev_flow_brings::check`].
pub fn asks(
    (db, store): (&FlowDb, &Store),
    want: &Reviewed,
    (base, author): (&Path, &str),
    hooks: &Path,
    in_turn: &dyn Fn(&str) -> bool,
) -> Result<Result<Brings, Refusal>, String> {
    let owner = match held(db, store, &want.item, &want.writer, Some(base)) {
        Ok(owner) => owner,
        Err(not) => return Ok(Err(said(not))),
    };
    if let Some(owner) = owner {
        if owner != author {
            return Ok(Err(said(Not::Another)));
        }
        if in_turn(&owner) {
            return Ok(Err(busy(&owner)));
        }
    }
    crate::dev_flow_brings::check(db, want, base, hooks)
}

/// The seat whose folder 合回 merges into is in a turn.
pub fn busy(owner: &str) -> Refusal {
    Refusal {
        code: "author_busy",
        message: "the seat whose folder it merges into is in a turn; merge back when it is done",
        more: json!({ "author": crate::seats::seat_code(owner) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: &str = "seat_bbbbb2222";
    const OWNER: &str = "seat_aaaaa1111";

    // FOL1 a link to a folder is that folder; one that is not there is not another, it is unread
    #[test]
    fn one_folder_by_two_names_is_one_and_a_gone_one_is_not_read() {
        let d = tempfile::tempdir().expect("tempdir");
        let (a, b) = (d.path().join("a"), d.path().join("b"));
        for p in [&a, &b] {
            std::fs::create_dir_all(p).expect("folder");
        }
        let round = b.join("..").join("a");
        assert_eq!(same_folder(&a, &round), Some(true), "reason: by_its_text");
        assert_eq!(same_folder(&a, &b), Some(false));
        let gone = d.path().join("gone");
        assert_eq!(same_folder(&gone, &gone), None, "reason: gone_is_the_same");
    }

    // FOL2 whose folder a copy came off: the whole id; a code alone when it names one seat
    #[test]
    fn a_copys_seat_is_read_as_aibd_wrote_it_or_not_at_all() {
        let seats = [OWNER.to_owned(), W.to_owned()];
        let old = json!({"with_seat": "aaaaa", "repo": "with:aaaaa"});
        assert_eq!(came_off(&old, &seats), Ok(OWNER.to_owned()));
        let twins = [OWNER.to_owned(), "seat_aaaaa3333".to_owned()];
        assert_eq!(
            came_off(&old, &twins),
            Err(Not::Unread),
            "reason: one_of_two_guessed"
        );
        assert_eq!(came_off(&old, &[]), Err(Not::Unread));
        let mut whole = old.clone();
        whole["with_seat_id"] = json!(OWNER);
        assert_eq!(
            came_off(&whole, &twins),
            Ok(OWNER.to_owned()),
            "reason: the_id_not_used"
        );
        whole["with_seat_id"] = json!(W);
        assert_eq!(came_off(&whole, &seats), Err(Not::Unread));
        let shared = json!({"with_seat": "aaaaa", "with_seat_id": OWNER});
        assert_eq!(
            came_off(&shared, &seats),
            Err(Not::Another),
            "reason: a_shared_folder_is_a_copy"
        );
        let repo = json!({"repo": "aaaaa"});
        assert_eq!(came_off(&repo, &seats), Err(Not::Another));
    }
}
