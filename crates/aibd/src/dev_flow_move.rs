//! FLOW 2.4.5 B (做法 r12a §2 to §4, r12c, r12d; 18992, afb95, aeb5c): which seat's folder a project
//! is worked in, said the first time and moved to another seat's, by the person from the built-in
//! page only.
//!
//! - `GET /api/v1/dev-flow/projects/{id}/folder`: whose folder it is and the seats it could be;
//!   with `?to=<seat>` what moving it there would do ([`window`]). Nothing is written.
//! - `dev_flow_project_folder {project, to, list_sha256, idem_key}`: does what that window said.
//!   Both folders are held, all of it is asked again, the work done is brought
//!   ([`crate::dev_flow_carry`]), and only then is the flow's file written, when nothing of the
//!   project was written since its tasks were read (`FlowDb::folder_put`).
//! - What is done goes along or the project does not move. A task handed in and not merged is
//!   ended first; one being written is let go of and claimed again by a seat with a copy off the
//!   new folder ([`crate::dev_flow_folder::first_claim`]).
//!
//! A folder is read from the seats aibd opened, never from the page or from a file a seat writes.
//! No path is in an answer or a kept answer; git's own words, which may name one, are in the log
//! only.

use crate::api::AppState;
use crate::dev_flow::{not_finished, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::{
    bad, check_idem, id_ok, key_of, parse, said, seat_ok, with_request_id, Fresh, Said,
};
use crate::dev_flow_brings::{segments, Refusal};
use crate::dev_flow_carry::{self as carry, No, Seen, Two};
use crate::dev_flow_folder::{first_claim, same_folder, source, Left};
use crate::dev_flow_now::Project;
use crate::dev_flow_rollback::{keep, page_who, rolling_in, seen};
use crate::dev_flow_steps::{
    merge_state, spot_of, writer_of_done, CLAIM, CODE, HAND_IN, LOOKBACK, PLAN, REVIEW,
    REVIEW_PERSON, REVIEW_PLAN, REVIEW_SELF,
};
use crate::seat_worktree::{AIB_MAIL, AIB_NAME};
use aib_store::flow::folders::FolderRow;
use aib_store::flow::{sha256_hex, FlowDb, TicketKind, MARK_MERGED};
use aib_store::{SeatMeta, Store};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Says which seat's folder a project is worked in (the page only).
pub const PROJECT_FOLDER: &str = "dev_flow_project_folder";
/// A `project_folders` row's id.
pub const FOLDER_ID_PREFIX: &str = "dfw_";

const TAKES: &str = "type, project, to, list_sha256, idem_key";

/// What this file asks of the seats that run.
pub(crate) trait Seats {
    fn live(&self) -> Vec<String>;
    fn in_turn(&self, seat: &str) -> bool;
    /// The folder aibd keeps the seats' own folders in.
    fn kept_in(&self) -> PathBuf;
}

struct AibdSeats(Arc<crate::sessions::Sessions>);

impl Seats for AibdSeats {
    fn live(&self) -> Vec<String> {
        self.0.live_seats()
    }

    fn in_turn(&self, seat: &str) -> bool {
        self.0.in_turn(seat)
    }

    fn kept_in(&self) -> PathBuf {
        self.0.private_dir().to_path_buf()
    }
}

pub(crate) struct MvCx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    pub(crate) seats: &'a dyn Seats,
    pub(crate) hooks: PathBuf,
    /// A test's way in just before the flow's file is written.
    pub(crate) before_put: &'a dyn Fn(),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FolderBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    to: String,
    list_sha256: String,
    idem_key: String,
}

type Read<T> = aib_store::Result<T>;

fn no(code: &'static str, message: &'static str, more: Value) -> Refusal {
    Refusal {
        code,
        message,
        more,
    }
}

/// The list the person saw is not the one now; `brought`: the work is in the new folder already.
fn changed(brought: bool) -> Refusal {
    let message = if brought {
        "the work is in the new folder and the project is not moved; read the list again"
    } else {
        "the list changed since it was read; read it again"
    };
    no("list_changed", message, json!({ "brought": brought }))
}

/// A git answer as the page is told it: the files the repository has, no path and no git text.
fn said_of(n: No) -> Refusal {
    let mut files = json!({ "files": n.files() });
    if let Some(h) = n.half() {
        // which check said it, beside the code (r46: one red on old git said only the code)
        files["half"] = json!(h);
        tracing::info!(half = h, "dev-flow: a folder is in the middle of a merge");
    }
    let code = n.code();
    let message = match n {
        No::Refused(r) => return r,
        No::Same => "the project is worked in that folder already",
        No::OldUnread(_) => "the folder it is worked in is not read; what is done cannot go along",
        No::NewUnsafe(_) => "the folder names a program git would run; it is not used",
        No::OtherWork => "the folder has other work in it",
        No::HalfMerged(_) => "the folder is in the middle of a merge its seat has to end",
        No::Dirty(_) => "the folder has files changed and not committed",
        No::InWay(_) => "files git does not track are where the work would be written",
        No::Settings(_) => "the work changes files an AI loads as its settings; it is not brought",
        No::Moved => "one of the folders changed while it was read; read the list again",
        No::Git(ref why) => {
            tracing::warn!(error = %why, "dev-flow: git did not answer for a project's folder");
            "git did not answer; nothing moved"
        }
    };
    no(code, message, files)
}

/// A seat's own folder, its path never said.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    owner: String,
    folder: PathBuf,
}

/// The seats as they are now.
struct Now {
    metas: Vec<SeatMeta>,
    live: Vec<String>,
    kept_in: PathBuf,
}

impl Now {
    fn read(cx: &MvCx<'_>) -> Read<Now> {
        Ok(Now {
            metas: cx.store.seat_metas()?,
            live: cx.seats.live(),
            kept_in: cx.seats.kept_in(),
        })
    }

    /// The own folder of `seat`, a git repository; `stopped`: one that does not run will do.
    fn place(&self, seat: &str, stopped: bool) -> Option<Place> {
        let alone = [seat.to_owned()];
        let live: &[String] = if stopped { &alone } else { &self.live };
        let (folder, owner) = crate::seats::shared_in(&self.metas, live, &self.kept_in, seat)?;
        let folder = PathBuf::from(folder);
        let of = Place { owner, folder };
        (of.owner == seat && of.folder.join(".git").is_dir()).then_some(of)
    }

    /// The seats a copy can be opened off now.
    fn choices(&self) -> Vec<String> {
        let can = |s: &&String| self.place(s, false).is_some();
        self.live.iter().filter(can).cloned().collect()
    }

    /// A seat that works in one of `folders` and is in a turn (its owner, or one sharing it).
    fn busy(&self, seats: &dyn Seats, folders: &[&Path]) -> Option<String> {
        let here = |m: &&SeatMeta| folders.contains(&Path::new(&m.cwd));
        let mut ids = self.metas.iter().filter(here).map(|m| &m.seat_id);
        ids.find(|s| seats.in_turn(s)).cloned()
    }
}

/// A task being written, its last claim with it: let go of by the move.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Let {
    item: String,
    claim: String,
    /// It was sent back: what was written before is not brought.
    back: bool,
    aside: bool,
}

impl Let {
    /// Whether the head its work is counted from is under `top`, the head of the folder `new`: a
    /// claim off it counts on ([`first_claim`]).
    fn there(&self, db: &FlowDb, (new, hooks): (&Path, &Path), top: &str) -> Result<bool, No> {
        let file = |e: aib_store::StoreError| No::Git(e.to_string());
        let head = crate::dev_flow_four::first_claim_head(db, &self.item).map_err(file)?;
        match head {
            Some(h) => carry::holds(new, hooks, &h, top),
            None => Ok(false),
        }
    }
}

/// What the person does first with a task that cannot be let go of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Review,
    Merge,
    MergeOrBack,
    Cell,
}

impl Next {
    fn word(self) -> &'static str {
        match self {
            Next::Review => "wait_review",
            Next::Merge => "merge",
            Next::MergeOrBack => "merge_or_send_back",
            Next::Cell => "finish_cell",
        }
    }
}

/// A task that is ended first: the cell it is in is said with it, its key and its kind.
#[derive(Debug)]
struct Stuck {
    item: String,
    next: Next,
    cell: Option<String>,
    kind: Option<String>,
}

#[derive(Debug, Default)]
struct Tasks {
    lets: Vec<Let>,
    stuck: Vec<Stuck>,
}

/// Whether a task not handed in is let go of in a cell of this kind, so that a seat claims it
/// again. No task is moved to another cell for the person (18992): each kind says which.
fn let_go_in(kind: Option<&str>) -> bool {
    match kind {
        // a claim filed before the task's steps were written is one being written
        None | Some(CLAIM | PLAN | CODE) => true,
        Some(REVIEW_PLAN | REVIEW_SELF | HAND_IN | REVIEW | REVIEW_PERSON | LOOKBACK) => false,
        // a cell of the person's own, and the 問你 that guards it
        Some(_) => false,
    }
}

/// The tasks of `project` the move meets. `first`: the project had no folder kept and is said to
/// be in this seat's; what was handed in off that folder stays as it is.
fn tasks_of(cx: &MvCx<'_>, db: &FlowDb, project: &str, first: Option<&str>) -> Read<Tasks> {
    let snap = db.snapshot()?;
    let mut out = Tasks::default();
    let Some(p) = Project::read(db, &snap, project)? else {
        return Ok(out);
    };
    for id in p.tasks() {
        if first_claim(db, id)?.is_none() {
            continue;
        }
        let spot = spot_of(db, &snap, id)?;
        let done = db.latest_done(id)?;
        let merged = done.as_ref().is_some_and(|d| p.merged_after(id, &d.at));
        if merged && spot.handed {
            continue;
        }
        let aside = p.aside(id);
        if aside || let_go_in(spot.kind.as_deref()) {
            let mut claims = db.tickets_of(id)?;
            claims.retain(|t| t.kind == TicketKind::Claim.as_str());
            let claim = claims.pop().map(|t| t.id).unwrap_or_default();
            out.lets.push(Let {
                item: id.clone(),
                claim,
                back: done.is_some() && !merged,
                aside,
            });
            continue;
        }
        if let (Some(d), Some(to), true) = (&done, first, spot.handed) {
            let check = db.check(&d.id)?;
            let writer = writer_of_done(d, check.as_ref().map(|c| c.checks.as_str()));
            if source(cx.store, &writer).is_ok_and(|s| s == to) {
                continue;
            }
        }
        let next = if !spot.handed {
            Next::Cell
        } else if merge_state(db, id, None)?.lit {
            Next::Merge
        } else if spot.kind.as_deref() == Some(REVIEW) {
            Next::Review
        } else {
            Next::MergeOrBack
        };
        out.stuck.push(Stuck {
            item: id.clone(),
            next,
            cell: spot.key,
            kind: spot.kind,
        });
    }
    Ok(out)
}

/// The project's tasks that were merged, and the seat whose folder they went into by how their
/// writers' copies were opened: none when they do not all say the same one.
fn merged_into(cx: &MvCx<'_>, db: &FlowDb, project: &str) -> Read<(usize, Option<String>)> {
    let mut items = BTreeSet::new();
    for m in db.after_marks()? {
        if m.kind != MARK_MERGED {
            continue;
        }
        if db.item(&m.item)?.is_some_and(|i| i.project == project) {
            items.insert(m.item);
        }
    }
    let mut into = BTreeSet::new();
    for item in &items {
        let Some(d) = db.latest_done(item)? else {
            return Ok((items.len(), None));
        };
        let check = db.check(&d.id)?;
        let writer = writer_of_done(&d, check.as_ref().map(|c| c.checks.as_str()));
        into.insert(source(cx.store, &writer).ok());
    }
    let one = into.pop_first().flatten().filter(|_| into.is_empty());
    Ok((items.len(), one))
}

/// What a move is, read from the flow's file and the seats; no git.
struct Plan {
    was: Option<FolderRow>,
    to: Place,
    tasks: Tasks,
    merged: usize,
    /// Where the file stood before any of it was read.
    moment: String,
}

impl Plan {
    /// No task is in the way of it.
    fn free(&self) -> Result<(), Refusal> {
        if self.tasks.stuck.is_empty() {
            return Ok(());
        }
        let row = |s: &Stuck| {
            let next = s.next.word();
            json!({ "item": s.item, "next": next, "cell": s.cell, "kind": s.kind })
        };
        let tasks: Vec<Value> = self.tasks.stuck.iter().map(row).collect();
        Err(no(
            "work_not_merged",
            "these tasks are ended first: merged, or sent back",
            json!({ "tasks": tasks }),
        ))
    }

    /// What the person agreed to: from where, to whose folder, and the claims let go of.
    fn about(&self) -> Value {
        let claim = |l: &Let| json!([l.item, l.claim, l.back, l.aside]);
        let claims = self.tasks.lets.iter().map(claim);
        json!({
            "was": self.was.as_ref().map(|w| &w.id),
            "to": self.to.owner,
            "leave": claims.collect::<Vec<_>>(),
        })
    }
}

fn plan(cx: &MvCx<'_>, db: &FlowDb, project: &str, to: &str) -> Read<Result<Plan, Refusal>> {
    let moment = db.folder_moment(project)?;
    let was = db.project_folder(project)?;
    let (merged, into) = merged_into(cx, db, project)?;
    if was.as_ref().is_some_and(|w| w.owner == to) {
        return Ok(Err(said_of(No::Same)));
    }
    // r12c §5: work is somewhere already; the first folder said is that one and no other
    let first_after_work = was.is_none() && merged > 0;
    if first_after_work && into.as_deref() != Some(to) {
        return Ok(Err(match into {
            Some(seat) => no(
                "merged_elsewhere",
                "the project's work was merged into another seat's folder; say that one first",
                json!({ "seat": seat }),
            ),
            None => no(
                "folder_not_read",
                "which folder the project's work was merged into is not read; none is kept",
                json!({}),
            ),
        }));
    }
    let now = Now::read(cx)?;
    let Some(to) = now.place(to, first_after_work) else {
        return Ok(Err(no(
            "folder_not_usable",
            "only the folder AIB made for a work seat that runs, with a commit in it, is used",
            json!({}),
        )));
    };
    let old = was.as_ref().map(|w| Path::new(&w.folder));
    if old.is_some_and(|o| same_folder(o, &to.folder) == Some(true)) {
        return Ok(Err(said_of(No::Same)));
    }
    let folders: Vec<&Path> = old.into_iter().chain([to.folder.as_path()]).collect();
    for f in &folders {
        if rolling_in(db, cx.store, f)? {
            return Ok(Err(no(
                "rollback_running",
                "a rollback runs in one of the folders; move when it ends",
                json!({}),
            )));
        }
    }
    if let Some(seat) = now.busy(cx.seats, &folders) {
        return Ok(Err(no(
            "author_busy",
            "a seat that works in one of the folders is in a turn; move when it is done",
            json!({ "seat": seat }),
        )));
    }
    let first = was.is_none().then_some(to.owner.as_str());
    let tasks = tasks_of(cx, db, project, first)?;
    Ok(Ok(Plan {
        was,
        tasks,
        merged,
        moment,
        to,
    }))
}

/// How the project gets there.
#[derive(Debug)]
enum Way {
    /// It had no folder kept: this one is said.
    First,
    Bring(Seen),
    /// Nothing of it was ever merged and what is in the old folder cannot go along.
    Behind(No),
}

impl Way {
    fn word(&self) -> &'static str {
        match self {
            Way::First => "first",
            Way::Bring(_) => "bring",
            Way::Behind(_) => "behind",
        }
    }
}

/// Reads git in the two folders, after the flow's own questions; the order of r12d §2.
fn way_of(cx: &MvCx<'_>, p: &Plan) -> Result<Way, Refusal> {
    let (new, hooks) = (p.to.folder.as_path(), cx.hooks.as_path());
    let Some(was) = &p.was else {
        carry::ready(new, hooks).map_err(said_of)?;
        return p.free().map(|()| Way::First);
    };
    let two = Two {
        old: Path::new(&was.folder),
        new,
        hooks,
    };
    match carry::look(&two) {
        Ok(seen) => p.free().map(|()| Way::Bring(seen)),
        Err(why) if p.merged == 0 && stays(&why) => {
            carry::ready(new, hooks).map_err(said_of)?;
            p.free().map(|()| Way::Behind(why))
        }
        Err(why @ (No::OldUnread(_) | No::NewUnsafe(_))) => Err(said_of(why)),
        Err(why) => {
            p.free()?;
            Err(said_of(why))
        }
    }
}

/// Whether a project with nothing merged moves all the same, what is in its folder left there.
fn stays(why: &No) -> bool {
    matches!(
        why,
        No::OldUnread(_) | No::Settings(_) | No::OtherWork | No::Dirty(_) | No::InWay(_)
    )
}

fn known(db: &FlowDb, project: &str) -> Result<(), Refused> {
    let there = db.project(project).map_err(read_failed)?.is_some();
    let gone = || Refused::new(StatusCode::NOT_FOUND, "not_found", "no such project");
    there.then_some(()).ok_or_else(gone)
}

/// What the person is shown before the project moves, and its sha.
fn window(
    cx: &MvCx<'_>,
    db: &FlowDb,
    project: &str,
    to: &str,
) -> Result<Result<(Plan, Way, String), Refusal>, Refused> {
    known(db, project)?;
    let p = match plan(cx, db, project, to).map_err(read_failed)? {
        Ok(p) => p,
        Err(why) => return Ok(Err(why)),
    };
    let way = match way_of(cx, &p) {
        Ok(way) => way,
        Err(why) => {
            if why.code == "settings_touched" {
                let n = why.more["files"].as_array().map_or(0, Vec::len);
                tracing::info!(%project, files = n, "dev-flow: not moved: AI settings in the work");
            }
            return Ok(Err(why));
        }
    };
    let main = match &way {
        Way::Bring(seen) => Some(seen.main.as_str()),
        _ => None,
    };
    let list = json!({ "about": p.about(), "way": way.word(), "main": main });
    let sha = sha256_hex(&list.to_string());
    Ok(Ok((p, way, sha)))
}

/// The projects besides this one worked in one of the two folders.
fn also_in(db: &FlowDb, project: &str, p: &Plan) -> Read<Vec<String>> {
    let old = p.was.as_ref().map(|w| PathBuf::from(&w.folder));
    let both: Vec<PathBuf> = old.into_iter().chain([p.to.folder.clone()]).collect();
    let mut out = Vec::new();
    for other in db.projects()?.into_iter().filter(|o| o.id != project) {
        let Some(kept) = db.project_folder(&other.id)? else {
            continue;
        };
        let in_it = |f: &PathBuf| same_folder(f, Path::new(&kept.folder)) == Some(true);
        if both.iter().any(in_it) {
            out.push(other.name);
        }
    }
    Ok(out)
}

/// The commits of every task, as its claims and dones mark them.
fn ranges(db: &FlowDb) -> Read<Vec<(Option<String>, String)>> {
    let all = segments(&db.seat_marks()?);
    let of_a_task = all.into_iter().filter(|s| !s.items.is_empty());
    Ok(of_a_task.map(|s| (s.from, s.to)).collect())
}

fn cannot(why: Refusal) -> Value {
    let mut v = why.more;
    v["can"] = json!(false);
    v["code"] = json!(why.code);
    v["message"] = json!(why.message);
    v
}

/// The tasks in hand whose work is not counted from a head the new folder has.
fn not_there<'a>(cx: &MvCx<'_>, db: &FlowDb, p: &'a Plan) -> Result<Vec<&'a Let>, No> {
    let at = (p.to.folder.as_path(), cx.hooks.as_path());
    let top = carry::head_of(at.0, at.1)?;
    let mut out = Vec::new();
    for l in &p.tasks.lets {
        if !l.there(db, at, &top)? {
            out.push(l);
        }
    }
    Ok(out)
}

/// [`window`] as the page reads it.
fn window_json(cx: &MvCx<'_>, db: &FlowDb, project: &str, to: &str) -> Said {
    let (p, way, sha) = match window(cx, db, project, to)? {
        Ok(w) => w,
        Err(why) => return Ok((StatusCode::OK, cannot(why))),
    };
    // the first folder said: a claim off it counts on, and only the others are let go of
    let mut lets: Vec<&Let> = p.tasks.lets.iter().collect();
    if matches!(way, Way::First) {
        lets = match not_there(cx, db, &p) {
            Ok(l) => l,
            Err(why) => return Ok((StatusCode::OK, cannot(said_of(why)))),
        };
    }
    let row = |l: &&Let| json!({ "item": l.item, "back": l.back, "aside": l.aside });
    let leave: Vec<Value> = lets.iter().map(row).collect();
    let mut v = json!({
        "can": true,
        "project": project,
        "from": p.was.as_ref().map(|w| &w.owner),
        "to": p.to.owner,
        "way": way.word(),
        "merged": p.merged,
        "leave": leave,
        "also": also_in(db, project, &p).map_err(read_failed)?,
        "list_sha256": sha,
    });
    if let Some(was) = &p.was {
        let two = Two {
            old: Path::new(&was.folder),
            new: &p.to.folder,
            hooks: &cx.hooks,
        };
        match &way {
            Way::Bring(seen) => {
                let of = ranges(db).map_err(read_failed)?;
                v["commits"] = json!(seen.commits);
                v["on_push"] = json!(seen.on_push);
                // not read: null, and the page says it is not (R25)
                v["of_no_task"] = json!(carry::loose(&two, seen, &of).ok());
                v["not_committed"] = json!(carry::uncommitted(&two).ok());
            }
            Way::Behind(why) => v["why"] = json!(why.code()),
            Way::First => {}
        }
    }
    Ok((StatusCode::OK, v))
}

fn refused(why: Refusal) -> Said {
    let mut v = why.more;
    v["code"] = json!(why.code);
    v["message"] = json!(why.message);
    Ok(with_request_id(StatusCode::CONFLICT, v))
}

/// The row of the move, written while the folders are held: each task let go of says whether the
/// head its work is counted from is in the new folder. How many have to be claimed again.
fn put(
    cx: &MvCx<'_>,
    db: &FlowDb,
    p: Plan,
    (project, by, fresh): (&str, &str, Fresh),
    came: bool,
) -> Result<usize, No> {
    let file = |e: aib_store::StoreError| No::Git(e.to_string());
    let (new, hooks) = (p.to.folder.as_path(), cx.hooks.as_path());
    let top = carry::head_of(new, hooks)?;
    let mut left = Vec::new();
    for l in &p.tasks.lets {
        left.push(Left {
            item: l.item.clone(),
            claim: l.claim.clone(),
            there: l.there(db, (new, hooks), &top)?,
        });
    }
    // moved, every one is: the copies came off the old folder
    let again = left.iter().filter(|l| p.was.is_some() || !l.there).count();
    let left = serde_json::to_string(&left).map_err(|e| No::Git(e.to_string()))?;
    let folder = new
        .to_str()
        .ok_or_else(|| No::Git("not utf-8".to_owned()))?;
    let row = FolderRow {
        id: fresh.id,
        project: project.to_owned(),
        folder: folder.to_owned(),
        owner: p.to.owner,
        by: by.to_owned(),
        at: fresh.now,
        left,
    };
    (cx.before_put)();
    let was = p.was.map(|w| w.id);
    let written = db.folder_put(row, was, &p.moment).map_err(file)?;
    let late = || No::Refused(changed(came));
    written.then_some(again).ok_or_else(late)
}

/// Why the project is not moved, once the folders were held; `brought`: the work is in the new
/// folder all the same, and it is said (18992 L3 on 647360b20).
fn after_carry(why: No, brought: bool) -> Refusal {
    match why {
        No::Git(why) if brought => {
            tracing::warn!(error = %why, "dev-flow: a project's work is brought, it is not moved");
            changed(true)
        }
        why => said_of(why),
    }
}

/// `dev_flow_project_folder` (the page; see the module text).
pub(crate) fn move_answer(
    cx: &MvCx<'_>,
    (who, by): (&str, &str),
    body: &Value,
    fresh: Fresh,
) -> Said {
    let db = crate::dev_flow::gate(cx.on, cx.opened.clone())?;
    let b: FolderBody = parse(body, TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) || !seat_ok(&b.to) {
        return Err(bad("invalid_request", "project is an id and to is a seat"));
    }
    let key = key_of(who, b.idem_key, crate::dev_flow::body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let (project, to) = (b.project.as_str(), b.to.as_str());
    let (first, way, sha) = match window(cx, &db, project, to)? {
        Ok(w) => w,
        Err(why) => return refused(why),
    };
    if sha != b.list_sha256 {
        return refused(changed(false));
    }
    let agreed = first.about();
    let held: RefCell<Option<Plan>> = RefCell::new(None);
    // asked while the folders are held, and again just before git merges
    let ask = || -> Result<Option<Refusal>, String> {
        let now = plan(cx, &db, project, to).map_err(|e| e.to_string())?;
        let now = match now.and_then(|p| p.free().map(|()| p)) {
            Ok(p) => p,
            Err(why) => return Ok(Some(why)),
        };
        if now.about() != agreed {
            return Ok(Some(changed(false)));
        }
        *held.borrow_mut() = Some(now);
        Ok(None)
    };
    let write = |came: usize| -> Result<usize, No> {
        let p = held.borrow_mut().take().ok_or(No::Moved)?;
        put(cx, &db, p, (project, by, fresh), came > 0)
    };
    let old = first.was.as_ref().map(|w| Path::new(&w.folder));
    let (new, hooks) = (first.to.folder.as_path(), cx.hooks.as_path());
    let (came, got) = match (&way, old) {
        (Way::Bring(seen), Some(old)) => {
            let two = Two { old, new, hooks };
            let by = (AIB_NAME, AIB_MAIL);
            let then = |now: &Seen| write(now.commits);
            (
                seen.commits,
                carry::carry(&two, by, (&ask, Some(seen)), &|| {}, then),
            )
        }
        _ => (0, carry::hold(old, new, hooks, &ask, || write(0))),
    };
    let n = match got {
        Ok(Ok(n)) => n,
        Ok(Err(why)) => return refused(after_carry(why, came > 0)),
        Err(why) => return refused(said_of(why)),
    };
    let v = json!({ "project": project, "to": to, "brought": came, "let_go": n });
    keep(&db, key, StatusCode::OK, v)
}

/// The read's answer: whose folder it is, or with `to` what moving it there would do.
pub(crate) fn read_answer(cx: &MvCx<'_>, project: &str, to: Option<&str>) -> Said {
    let db = crate::dev_flow::gate(cx.on, cx.opened.clone())?;
    if let Some(to) = to {
        return window_json(cx, &db, project, to);
    }
    known(&db, project)?;
    let now = Now::read(cx).map_err(read_failed)?;
    let kept = db.project_folder(project).map_err(read_failed)?;
    let (merged, into) = merged_into(cx, &db, project).map_err(read_failed)?;
    let owner = kept.as_ref().map(|k| {
        let place = |stopped| now.place(&k.owner, stopped).is_some();
        let (name, archived) = match cx.store.seat(&k.owner) {
            Ok(Some(s)) => (Some(s.name), s.state == aib_store::ARCHIVED),
            _ => (None, false),
        };
        json!({
            "seat": k.owner,
            "name": name,
            "runs": place(false),
            "there": place(true),
            "archived": archived,
        })
    });
    let old_copies = match &kept {
        Some(k) => old_copies(cx, &db, project, &k.owner).map_err(read_failed)?,
        None => Vec::new(),
    };
    // work with no folder kept is in one already: that one is said, whether its seat runs or not
    let choices = match into {
        _ if kept.is_some() || merged == 0 => now.choices(),
        into => into.into_iter().collect(),
    };
    let v = json!({
        "project": project,
        "owner": owner,
        "choices": choices,
        "merged": merged,
        "old_copies": old_copies,
    });
    Ok((StatusCode::OK, v))
}

/// The tasks to write whose writer's copy came off another folder than `owner`'s: what it hands
/// in is refused, so another seat is to write each (aeb5c L4 on 647360b20). One whose copy is not
/// read is not named.
fn old_copies(cx: &MvCx<'_>, db: &FlowDb, project: &str, owner: &str) -> Read<Vec<String>> {
    let snap = db.snapshot()?;
    let Some(p) = Project::read(db, &snap, project)? else {
        return Ok(Vec::new());
    };
    let mut off: BTreeMap<String, bool> = BTreeMap::new();
    let mut out = Vec::new();
    for id in p.tasks().into_iter().filter(|id| !p.aside(id)) {
        let spot = spot_of(db, &snap, id)?;
        if spot.handed || !let_go_in(spot.kind.as_deref()) {
            continue;
        }
        let Some(writer) = db.writer(id)? else {
            continue;
        };
        let other = || source(cx.store, &writer).is_ok_and(|s| s != owner);
        if *off.entry(writer.clone()).or_insert_with(other) {
            out.push(id.clone());
        }
    }
    Ok(out)
}

// ---- routing ----

async fn with_cx(st: &AppState, f: impl FnOnce(&MvCx<'_>) -> Said + Send + 'static) -> Said {
    let store = st.store.clone();
    let hooks = crate::seats::seat_git_hooks(st.sessions.private_dir());
    let seats = AibdSeats(st.sessions.clone());
    let got = tokio::task::spawn_blocking(move || {
        f(&MvCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            seats: &seats,
            hooks,
            before_put: &|| {},
        })
    })
    .await;
    got.unwrap_or_else(|_| Err(not_finished()))
}

/// The page's act; a seat's token is refused before it comes here (R24).
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some((key, by)) = page_who(&page) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Ok(id) = crate::sessions::new_id(FOLDER_ID_PREFIX) else {
        return not_finished().into_response();
    };
    let fresh = Fresh {
        id,
        now: crate::sessions::now_rfc3339(),
    };
    said(with_cx(&st, move |cx| move_answer(cx, (&key, &by), &body, fresh)).await)
}

#[derive(Debug, Deserialize)]
pub struct FolderQuery {
    #[serde(default)]
    to: Option<String>,
}

/// `GET /api/v1/dev-flow/projects/{id}/folder`.
pub async fn folder(
    axum::extract::State(st): axum::extract::State<AppState>,
    UrlPath(id): UrlPath<String>,
    axum::extract::Query(q): axum::extract::Query<FolderQuery>,
) -> Response {
    if !id_ok(&id) || q.to.as_deref().is_some_and(|s| !seat_ok(s)) {
        return bad("invalid_request", "project is an id and to is a seat").into_response();
    }
    said(with_cx(&st, move |cx| read_answer(cx, &id, q.to.as_deref())).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    // MOV10 (18992 on 22b11e414) only one being written is let go of; in every other cell, the
    // person's own too, it is ended there first
    #[test]
    fn only_a_task_being_written_is_let_go_of() {
        for kind in [None, Some("claim"), Some("plan"), Some("code")] {
            assert!(let_go_in(kind), "reason: held {kind:?}");
        }
        let ended = ["review_plan", "review_self", "hand_in", "review_other"];
        let more = ["review_person", "lookback", "custom", "ask"];
        for kind in ended.iter().chain(&more) {
            assert!(!let_go_in(Some(kind)), "reason: let_go_of {kind}");
        }
    }

    // MOV12 (18992 L3 on 647360b20) what fails once the work is in the new folder says so
    #[test]
    fn a_failure_after_the_work_came_says_it_came() {
        let why = || No::Git("the file was not read".to_owned());
        let late = after_carry(why(), true);
        assert_eq!(late.code, "list_changed");
        assert_eq!(late.more["brought"], true, "reason: said_nothing_moved");
        assert_eq!(after_carry(why(), false).code, "git_failed");
        assert_eq!(after_carry(No::Same, true).code, "same_folder");
    }
}
