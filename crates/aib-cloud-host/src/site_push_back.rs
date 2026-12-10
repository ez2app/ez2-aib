// SPDX-License-Identifier: Apache-2.0
//! Taking a stage push back, after a person asked (`undo`) or because the site broke (`restore`):
//! DESIGN-host-undo-keep-001c4-1211 r2, afb95's two reviews of it.
//!
//! Only the files the package brought are touched. What the plugin wrote into its own folder since
//! is not removed, not written over and not brought back; when it cannot be told apart, nothing is
//! done. What the push keeps for this, in root's own keep folder before the site is written:
//! - `pushed.sums`: every file of the package (no such file: kept by the program before this one);
//! - `old.tar`: the old files the package replaced, and no others;
//! - `old.sums` or `old.none`, `added`, and `dirs`: the folders the package made.
//!
//! The order: the files are judged, then `others` (what else stands there) and the mark `back` are
//! written and synced, then the old files go back, then the added ones go. Cut anywhere, the same
//! steps taken again end it.

use crate::site_operation_dispatch as d;
use crate::site_push_plan as plan;
use crate::site_push_run::{
    keep_new, keep_read, ledger_set, ledger_text, printed, prune, save_old, sums, Health, PushHost,
    PushJob, PUSHES,
};
use std::collections::BTreeMap;
use std::path::Path;

pub const OLD_TAR: &str = "old.tar";
/// Next to the ledger, one a site: the package's files as they stood when a push was put back by
/// itself and they were no longer the package's nor the old ones.
pub const AFTER_TAR: &str = "after.tar";
const PUSHED: &str = "pushed.sums";
/// What the program before this one reads for its undo.
const ADDED: &str = "added";
const OLD_SUMS: &str = "old.sums";
const OLD_NONE: &str = "old.none";
const DIRS: &str = "dirs";
/// `<kind> <slug>`, the first file of a keep folder: a push cut before its ledger line has no other
/// word on what it was.
const WHAT: &str = "what";
const OTHERS: &str = "others";
const MARK: &str = "back";
/// An undo begun and then refused, because the files were changed in between.
const REFUSED: &str = "back.refused";

pub fn say_what(keep: &Path, job: &PushJob) -> std::io::Result<()> {
    keep_new(
        keep,
        WHAT,
        format!("{} {}\n", job.kind, job.slug).as_bytes(),
    )
}

/// A push id: 32 lowercase hex.
pub fn id_ok(id: &str) -> bool {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    id.len() == 32 && id.bytes().all(hex)
}

/// NUL-ended records.
fn records(b: &[u8]) -> Option<Vec<&[u8]>> {
    if b.is_empty() {
        return Some(Vec::new());
    }
    Some(b.strip_suffix(b"\0")?.split(|&c| c == 0).collect())
}

fn under(path: &[u8], slug: &str) -> bool {
    path.strip_prefix(slug.as_bytes())
        .is_some_and(|r| r.is_empty() || (r.len() > 1 && r[0] == b'/'))
}

/// What stands in the slug's folder now. The container's words: names are bytes, and only the
/// package's own are ever written to.
pub struct Seen {
    /// each plain file and its sum; `None`: no folder
    files: Option<BTreeMap<Vec<u8>, String>>,
    /// what is no plain file: a folder `d`, a link `l`, …
    rest: BTreeMap<Vec<u8>, u8>,
}

/// What stands where a file of the package goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// a link, there or in a folder above it
    Link,
    /// a folder where the file goes, or a file where a folder goes
    Other,
}

pub fn look(host: &mut dyn PushHost, job: &PushJob) -> Option<Seen> {
    let mut rest = BTreeMap::new();
    for r in records(&host.shape(job).ok()?)? {
        let (&kind, path) = r.split_first()?;
        if !under(path, &job.slug) {
            return None;
        }
        rest.insert(path.to_vec(), kind);
    }
    // a link where the folder should be is never read through
    if rest.get(job.slug.as_bytes()).is_some_and(|&k| k != b'd') {
        return Some(Seen { files: None, rest });
    }
    let files = match host.files(job).ok()? {
        None => None,
        Some(out) => {
            let mut m = BTreeMap::new();
            for r in records(&out)? {
                let (sum, name) = r.split_at_checked(64)?;
                let name = name.strip_prefix(b"  ")?;
                let hex = |b: &u8| b.is_ascii_digit() || (b'a'..=b'f').contains(b);
                if !under(name, &job.slug) || !sum.iter().all(hex) {
                    return None;
                }
                m.insert(name.to_vec(), String::from_utf8(sum.to_vec()).ok()?);
            }
            Some(m)
        }
    };
    Some(Seen { files, rest })
}

impl Seen {
    pub fn sum(&self, name: &str) -> Option<&str> {
        let files = self.files.as_ref()?;
        files.get(name.as_bytes()).map(String::as_str)
    }

    /// The files as an old folder root can keep the list of: a name that is no text, or has a
    /// newline in it, is refused (afb95 N2).
    pub fn as_old(&self) -> Result<Option<BTreeMap<String, String>>, &'static str> {
        let Some(files) = &self.files else {
            return Ok(None);
        };
        let mut old = BTreeMap::new();
        for (n, s) in files {
            let n = std::str::from_utf8(n).map_err(|_| "push_bad_name")?;
            if n.contains('\n') {
                return Err("push_bad_name");
            }
            old.insert(n.to_owned(), s.clone());
        }
        Ok(Some(old))
    }

    pub fn has_folder(&self, path: &str) -> bool {
        self.rest.get(path.as_bytes()) == Some(&b'd')
    }

    pub fn in_the_way(&self, name: &str) -> Option<Way> {
        let mut p = name.as_bytes();
        match self.rest.get(p) {
            Some(b'd') => return Some(Way::Other),
            Some(_) => return Some(Way::Link),
            None => {}
        }
        while let Some(i) = p.iter().rposition(|&b| b == b'/') {
            p = &p[..i];
            if self.rest.get(p).is_some_and(|&k| k != b'd') {
                return Some(Way::Link);
            }
            if self.files.as_ref().is_some_and(|f| f.contains_key(p)) {
                return Some(Way::Other);
            }
        }
        None
    }
}

/// What a push kept for its way back.
pub struct Kept {
    /// every file of the package
    pub pushed: BTreeMap<String, String>,
    /// every file of the old folder; `None`: there was none
    pub old: Option<BTreeMap<String, String>>,
    /// the folders the package made, the deepest first
    pub dirs: Vec<String>,
}

impl Kept {
    fn old_sum(&self, name: &str) -> Option<&String> {
        self.old.as_ref()?.get(name)
    }

    /// the package's files that were there before
    pub fn replaced(&self) -> Vec<String> {
        let all = self.pushed.keys();
        all.filter(|n| self.old_sum(n).is_some()).cloned().collect()
    }

    /// the package's files that were not
    pub fn added(&self) -> Vec<String> {
        let all = self.pushed.keys();
        all.filter(|n| self.old_sum(n).is_none()).cloned().collect()
    }

    /// Into the keep folder, synced, before the site is written.
    pub fn write(&self, keep: &Path) -> std::io::Result<()> {
        let list = |m: &BTreeMap<String, String>| -> Vec<(String, String)> {
            m.iter().map(|(n, s)| (n.clone(), s.clone())).collect()
        };
        let mut added = list(&self.pushed);
        added.retain(|(n, _)| self.old_sum(n).is_none());
        keep_new(keep, ADDED, &printed(&added))?;
        match &self.old {
            Some(m) => keep_new(keep, OLD_SUMS, &printed(&list(m)))?,
            None => keep_new(keep, OLD_NONE, b"")?,
        }
        let dirs: String = self.dirs.iter().map(|d| format!("{d}\0")).collect();
        keep_new(keep, DIRS, dirs.as_bytes())?;
        keep_new(keep, PUSHED, &printed(&list(&self.pushed)))
    }

    /// `None` when any of it is missing or not as root wrote it.
    pub fn read(keep: &Path, slug: &str) -> Option<Self> {
        let map = |b: Vec<u8>| Some(sums(&b, slug).ok()?.into_iter().collect());
        let pushed = map(keep_read(keep, PUSHED)?)?;
        let old = match (keep_read(keep, OLD_SUMS), keep_read(keep, OLD_NONE)) {
            (Some(s), None) => Some(map(s)?),
            (None, Some(n)) if n.is_empty() => None,
            _ => return None,
        };
        let mut dirs = Vec::new();
        for d in records(&keep_read(keep, DIRS)?)? {
            let d = std::str::from_utf8(d).ok()?;
            if !under(d.as_bytes(), slug) {
                return None;
            }
            dirs.push(d.to_owned());
        }
        let kept = Self { pushed, old, dirs };
        let tar = std::fs::symlink_metadata(keep.join(OLD_TAR));
        if !kept.replaced().is_empty() && !tar.is_ok_and(|m| m.is_file()) {
            return None;
        }
        Some(kept)
    }

    /// The package's files that are there and neither the package's nor the old ones.
    fn changed(&self, seen: &Seen) -> Vec<String> {
        let differs = |n: &str, pushed: &str| {
            seen.sum(n)
                .is_some_and(|s| s != pushed && self.old_sum(n).is_none_or(|o| o != s))
        };
        let all = self.pushed.iter();
        all.filter(|(n, s)| differs(n, s))
            .map(|(n, _)| n.clone())
            .collect()
    }

    fn linked(&self, seen: &Seen) -> bool {
        let mut all = self.pushed.keys();
        all.any(|n| seen.in_the_way(n) == Some(Way::Link))
    }

    /// Whether an undo may begin, or go on: every file of the package is as pushed, as it was
    /// before, or gone.
    pub fn may_undo(&self, seen: &Seen) -> Result<(), &'static str> {
        if self.linked(seen) {
            return Err("push_undo_link");
        }
        if seen.files.is_none() && self.old.is_some() {
            return Err("push_undo_folder_gone");
        }
        let blocked = self.pushed.keys().any(|n| seen.in_the_way(n).is_some());
        if blocked || !self.changed(seen).is_empty() {
            return Err("push_undo_changed_files");
        }
        Ok(())
    }

    /// The old files back, then the added ones away: only those `seen` there and as pushed, or
    /// whatever they are with `all` (a site that broke). How many went.
    fn put(
        &self,
        host: &mut dyn PushHost,
        job: &PushJob,
        keep: &Path,
        seen: &Seen,
        all: bool,
    ) -> Option<usize> {
        if !self.replaced().is_empty() {
            host.put_back(job, &keep.join(OLD_TAR)).ok()?;
        }
        let mut go = self.added();
        go.retain(|n| {
            seen.sum(n)
                .is_some_and(|s| all || self.pushed.get(n).is_some_and(|p| p == s))
        });
        if seen.files.is_some() {
            host.remove(job, &go, &self.dirs).ok()?;
        }
        Some(go.len())
    }

    /// Read back: the replaced files are the old ones, the added ones are not there.
    pub fn is_back(&self, seen: &Seen) -> bool {
        !self.linked(seen)
            && self.pushed.keys().all(|n| match self.old_sum(n) {
                Some(o) => seen.sum(n) == Some(o),
                None => seen.sum(n).is_none() && !seen.rest.contains_key(n.as_bytes()),
            })
    }

    /// [`Kept::put`], then [`Kept::is_back`] on a new look.
    pub fn back(
        &self,
        host: &mut dyn PushHost,
        job: &PushJob,
        keep: &Path,
        seen: &Seen,
        all: bool,
    ) -> Option<(usize, Seen)> {
        let n = self.put(host, job, keep, seen, all)?;
        look(host, job)
            .filter(|now| self.is_back(now))
            .map(|now| (n, now))
    }

    /// The files that are neither the package's nor the old folder's: the plugin's own.
    pub fn files_left(&self, seen: &Seen) -> usize {
        let ours = |n: &[u8]| {
            std::str::from_utf8(n)
                .is_ok_and(|n| self.pushed.contains_key(n) || self.old_sum(n).is_some())
        };
        let files = seen.files.iter().flatten();
        files.filter(|(n, _)| !ours(n)).count()
    }
}

/// Root's `old.tar` is the files it was asked for, as they were listed (afb95 L2): the container's
/// tar reads it back against the site, and the list taken again is the same.
pub fn saved_whole(host: &mut dyn PushHost, job: &PushJob, keep: &Path, kept: &Kept) -> bool {
    let names = kept.replaced();
    let want: String = names.iter().map(|n| format!("{n}\n")).collect();
    host.same(job, &keep.join(OLD_TAR))
        .is_ok_and(|out| out == want.as_bytes())
        && look(host, job).is_some_and(|now| {
            names
                .iter()
                .all(|n| now.sum(n) == kept.old_sum(n).map(String::as_str))
        })
}

/// Why the files are on their way back, and how the site was before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// a person's undo; else the push put back by itself
    pub undo: bool,
    pub home_ok: bool,
    pub active: Option<bool>,
}

pub fn active_word(a: Option<bool>) -> &'static str {
    match a {
        Some(true) => "yes",
        Some(false) => "no",
        None => "unknown",
    }
}

impl Mark {
    fn line(self) -> String {
        format!(
            "{} {} {}\n",
            if self.undo { "undo" } else { "restore" },
            if self.home_ok { "ok" } else { "broken" },
            active_word(self.active)
        )
    }

    fn read(keep: &Path) -> Option<Self> {
        let t = keep_read(keep, MARK)?;
        [Some(true), Some(false), None]
            .into_iter()
            .flat_map(|active| {
                [(true, true), (true, false), (false, true), (false, false)].map(
                    |(undo, home_ok)| Self {
                        undo,
                        home_ok,
                        active,
                    },
                )
            })
            .find(|m| m.line().as_bytes() == t)
    }
}

/// Whole or not at all: through a new file, renamed, the folder synced.
fn put_file(keep: &Path, name: &str, body: &[u8]) -> std::io::Result<()> {
    let new = format!(".{name}.new");
    let _ = std::fs::remove_file(keep.join(&new));
    keep_new(keep, &new, body)?;
    std::fs::rename(keep.join(&new), keep.join(name))?;
    std::fs::File::open(keep)?.sync_all()
}

fn there(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// What else stands there and the mark, on the disk before the site is written. Begun before: the
/// mark of that time, which knows how the site was. `None`: not written, or not root's.
pub fn begin(keep: &Path, kept: &Kept, seen: &Seen, mark: Mark) -> Option<Mark> {
    if there(&keep.join(REFUSED)) {
        std::fs::remove_file(keep.join(REFUSED)).ok()?;
    }
    if there(&keep.join(MARK)) {
        return Mark::read(keep);
    }
    let mut others = Vec::new();
    for (n, _) in seen.files.iter().flatten() {
        if !std::str::from_utf8(n).is_ok_and(|n| kept.pushed.contains_key(n)) {
            others.extend_from_slice(n);
            others.push(0);
        }
    }
    put_file(keep, OTHERS, &others).ok()?;
    put_file(keep, MARK, mark.line().as_bytes()).ok()?;
    Some(mark)
}

/// How many of the other files there at [`begin`] are not there now: said, never a failure (a
/// plugin renews its cache files).
pub fn others_gone(keep: &Path, seen: &Seen) -> Option<usize> {
    let b = keep_read(keep, OTHERS)?;
    let now = |n: &&[u8]| seen.files.as_ref().is_some_and(|f| f.contains_key(*n));
    Some(records(&b)?.iter().filter(|n| !now(n)).count())
}

/// An undo that had begun is refused now: the next push may go on ([`half_undone`]).
pub fn refuse(keep: &Path) {
    if there(&keep.join(MARK)) {
        let _ = put_file(keep, REFUSED, b"");
    }
}

/// The standing push's undo was begun and not ended (afb95 L1): the folder is part new, part old,
/// and a push now would keep that as its old files. `Some(true)`: going on with the undo was
/// refused since, so a push is the only way on.
pub fn half_undone(dir: &Path, rows: &[plan::Row]) -> Option<bool> {
    let row = plan::standing(rows).filter(|r| r.state == "applied")?;
    let keep = dir.join(&row.push_id);
    there(&keep.join(MARK)).then(|| there(&keep.join(REFUSED)))
}

/// A push put back by itself. `Some(None)`: back; `Some(Some(saved))`: back, and files of the
/// package changed since were (or were not) kept in [`AFTER_TAR`]. `None`: a person looks.
pub fn restore(
    host: &mut dyn PushHost,
    job: &PushJob,
    dir: &Path,
    keep: &Path,
    kept: &Kept,
    active: bool,
) -> Option<Option<bool>> {
    let seen = look(host, job)?;
    if kept.linked(&seen) {
        eprintln!("site push: a link in the package's folder: not put back");
        return None;
    }
    let mark = Mark {
        undo: false,
        home_ok: true,
        active: Some(active),
    };
    // without the mark push-recheck cannot end it; the site is broken, so it goes back all the same
    if begin(keep, kept, &seen, mark).is_none() {
        eprintln!("site push: the mark of the way back could not be written");
    }
    let changed = kept.changed(&seen);
    let after = (!changed.is_empty()).then(|| {
        let new = dir.join(".after.new");
        let _ = std::fs::remove_file(&new);
        save_old(host, job, &changed, &new).is_ok()
            && std::fs::rename(&new, dir.join(AFTER_TAR)).is_ok()
    });
    kept.back(host, job, keep, &seen, true)?;
    Some(after)
}

/// The gate takes nothing more for a site while an operation of it is not over, and one that
/// needs a person, or whose worker was killed, never is. Those of this site's pushes are closed
/// (`failed`, [`RECHECKED`]). Called with the site's lock held, so none of them is changing the
/// site; a worker just before or after its own turn writes its own result over this one.
/// How many; `None`: the operations could not be listed, or a result could not be written.
fn close(at: d::OpPlace, code: &str) -> Option<usize> {
    let ops = at.store.join("ops");
    let mut n = 0;
    for e in std::fs::read_dir(&ops).ok()? {
        let name = e.ok()?.file_name();
        let Some(op) = name.to_str().filter(|o| d::op_id_ok(o)) else {
            continue;
        };
        // one without a result never started: the gate's own rule for it stays
        let said = d::read_small(&at.results.join(op), at.root_uid, 1024);
        let open = |t: &String| matches!(t.lines().next(), Some("running" | "needs_recovery"));
        if !said.as_ref().is_some_and(open) {
            continue;
        }
        // one whose record or plan cannot be read is not known to be this site's: it stays, and the
        // gate goes on taking it for busy
        let record = d::read_small(&ops.join(op), at.store_uid, 512);
        let plan = record.as_deref().and_then(|r| r.lines().nth(3));
        let Some((action, target)) = plan.and_then(|id| d::plan_target(at, id)) else {
            continue;
        };
        if target == code && matches!(action.as_str(), "push" | "push-undo") {
            let t = format!("failed\ncode {RECHECKED}\n");
            crate::site_operation_worker::replace(at.results, op, &t, 0o644).ok()?;
            n += 1;
        }
    }
    Some(n)
}

/// The code of an operation `push-recheck` closed: the ledger says what became of the push.
const RECHECKED: &str = "push_rechecked";

/// The files of a push are as they were before it, and so is the home page.
fn is_over(
    host: &mut dyn PushHost,
    job: &PushJob,
    keep: &Path,
    home_ok: bool,
) -> Result<(), &'static str> {
    let kept = Kept::read(keep, &job.slug).ok_or("what the push kept is not there")?;
    let seen = look(host, job).ok_or("the site's files could not be read")?;
    if !kept.is_back(&seen) {
        return Err("the files are not as they were before the push");
    }
    if home_ok && !matches!(host.health(job), Ok(Health::Ok)) {
        return Err("the home page does not answer as it should");
    }
    Ok(())
}

/// A push the worker left on the way, its files part new (afb95 L1 on f081e51685): put back as the
/// push itself would have ([`restore`]: every file, the changed ones kept in `after.tar`), the old
/// files read again by PHP. What it kept must read whole, and no link stands in the way.
fn put_back(
    host: &mut dyn PushHost,
    job: &PushJob,
    dir: &Path,
    keep: &Path,
) -> Result<(), &'static str> {
    const NOT_BACK: &str = "the files could not be put back";
    let kept = Kept::read(keep, &job.slug).ok_or("what the push kept is not there")?;
    let active = host.active(job).unwrap_or(true);
    restore(host, job, dir, keep, &kept, active).ok_or(NOT_BACK)?;
    if host.reload(job).is_err() {
        host.settle();
    }
    Ok(())
}

/// `push-recheck`: a push that needs a person, or that was cut, is looked at again, and the site
/// takes pushes and undos again if it may. `Ok`: what the push is now.
/// - a push cut on its way, before its ledger line or after `needs_recovery` without a mark or with
///   the mark of its own way back: its files are put back ([`put_back`]) unless they are already;
///   then `gone` or `restored`. This writes on the site;
/// - `needs_recovery` of a person's undo: only read; once the files are back and the home page
///   answers, `undone`;
/// - any other: it stays as it is, and the operations left open are closed. An undo cut half way is
///   asked for again after this; until then the site takes no push ([`half_undone`]).
///
/// Nothing is said in the ledger, and nothing let go, until the files are as before the push.
pub fn recheck(
    host: &mut dyn PushHost,
    state: &Path,
    ops: d::OpPlace,
    mut job: PushJob,
    push_id: &str,
) -> Result<&'static str, &'static str> {
    const NOT_CLOSED: &str = "an operation of the site could not be closed: ask again";
    let dir = state.join(PUSHES).join(&job.code);
    if !id_ok(push_id) || !dir.is_dir() {
        return Err("no such push on this site");
    }
    let _lock = crate::site_operation_worker::take_lock(&dir.join(".lock"))
        .ok_or("the site's lock could not be taken")?;
    let rows = ledger_text(&dir).ok().and_then(|t| plan::ledger_rows(&t));
    let rows = rows.ok_or("the ledger could not be read")?;
    // a push cut before its line: it is looked at before anything is let go
    for e in std::fs::read_dir(&dir).map_err(|_| "the site's push folder could not be read")? {
        let name = e
            .map_err(|_| "the site's push folder could not be read")?
            .file_name();
        let other = name.to_str().filter(|n| id_ok(n) && *n != push_id);
        if other.is_some_and(|n| !rows.iter().any(|r| r.push_id == n)) {
            return Err("another push of the site was cut: look at that one first");
        }
    }
    let keep = dir.join(push_id);
    let Some(row) = rows.iter().find(|r| r.push_id == push_id) else {
        // its list is the last thing written before the site: without it nothing was
        if there(&keep.join(PUSHED)) {
            let what = keep_read(&keep, WHAT).and_then(|b| String::from_utf8(b).ok());
            let what = what.ok_or("what the push kept is not there")?;
            let (kind, slug) = what
                .trim_end()
                .split_once(' ')
                .ok_or("what the push kept is not there")?;
            (job.kind, job.slug) = (kind.to_owned(), slug.to_owned());
            if is_over(host, &job, &keep, true).is_err() {
                put_back(host, &job, &dir, &keep)?;
                is_over(host, &job, &keep, true)?;
            }
        } else if !there(&keep) {
            return Err("no such push on this site");
        }
        close(ops, &job.code).ok_or(NOT_CLOSED)?;
        std::fs::remove_dir_all(&keep).map_err(|_| "its keep folder could not be removed")?;
        return Ok("gone");
    };
    if row.state != "needs_recovery" {
        return match close(ops, &job.code).ok_or(NOT_CLOSED)? {
            0 => Err("nothing of that push is waiting for a person"),
            _ => Ok(match row.state.as_str() {
                "applied" => "applied",
                "undone" => "undone",
                _ => "restored",
            }),
        };
    }
    (job.kind, job.slug) = (row.kind.clone(), row.slug.clone());
    // the push's own way back writes its mark after the ledger line: none yet is the push's too; one
    // there that does not read is nobody's to say
    let mark = match there(&keep.join(MARK)) {
        true => Some(Mark::read(&keep).ok_or("no mark of an undo or a restore")?),
        false => None,
    };
    match mark {
        Some(m) if m.undo => is_over(host, &job, &keep, m.home_ok)?,
        _ => {
            if is_over(host, &job, &keep, true).is_err() {
                put_back(host, &job, &dir, &keep)?;
                is_over(host, &job, &keep, true)?;
            }
        }
    }
    let to = if mark.is_some_and(|m| m.undo) {
        "undone"
    } else {
        "restored"
    };
    ledger_set(&dir, push_id, to).map_err(|_| "the ledger could not be written")?;
    prune(&dir);
    close(ops, &job.code).ok_or(NOT_CLOSED)?;
    Ok(to)
}

/// `push-recheck <container code> <push id>` on this host: root, from a signed sheet. Neither the
/// gate nor its sudo rule knows the word.
pub fn cmd(args: &[String]) -> Result<u8, String> {
    let [code, push_id] = args else {
        return Err("push-recheck <container code> <push id>".into());
    };
    if !crate::gate::code_ok(code) {
        return Err("push-recheck: not a container code".into());
    }
    let job = crate::site_operation_worker::push_site(code)
        .ok_or("push-recheck: not one site of the tables")?;
    let state = Path::new(crate::site_operation_worker::STATE);
    let ops = d::OpPlace {
        store: Path::new(d::STORE),
        results: Path::new(d::RESULTS),
        etc: Path::new("/etc/ez2"),
        enabled: Path::new(d::ENABLED_FILE),
        root_uid: 0,
        store_uid: crate::site_operation_worker::store_uid()?,
        read_policy: aib_cloud_host::site_operation_proof::read_host_policy,
    };
    let mut host = crate::site_push_host::HostPush::default();
    match recheck(&mut host, state, ops, job, push_id) {
        Ok(to) => {
            println!("push {push_id} {to}");
            Ok(0)
        }
        Err(why) => {
            println!("push {push_id} left as it is: {why}");
            Ok(1)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::site_operation_worker::Done;
    use crate::site_push_run::tests::{
        applied, dirs, job, ledger, line, old_site, package, pkg, pushed, t0, undo_applied,
        undo_job, work, Dirs, Doer, Fake, Files, When, AT0, CODE, OP, PID, PID2,
    };
    use crate::site_push_run::{push, undo, LEDGER};
    use std::path::PathBuf;

    const PHP: &str = "shop-tools/shop-tools.php";
    const NEW: &str = "shop-tools/inc/new.php";
    const KEPT: &str = "shop-tools/data/kept.json";
    const LOG: &str = "shop-tools/logs/a.log";

    fn site_of(dd: &Dirs) -> PathBuf {
        dd.0.join("state/site-pushes/abcdefgh")
    }

    fn push_as(h: &mut Fake, dd: &Dirs, id: &str) -> Done {
        let state = dd.0.join("state");
        push(h, &state, &job(false), &package(), id, t0())
    }

    fn undo_of(h: &mut Fake, dd: &Dirs, id: &str) -> Done {
        undo(h, &dd.0.join("state"), &undo_job(id, AT0))
    }

    fn recheck_of(h: &mut Fake, dd: &Dirs, id: &str) -> Result<&'static str, &'static str> {
        let mut j = job(false);
        (j.kind, j.slug) = (String::new(), String::new());
        recheck(h, &dd.0.join("state"), ops(dd), j, id)
    }

    fn ops(dd: &Dirs) -> d::OpPlace<'_> {
        let w = work(&dd.0);
        d::OpPlace {
            store: w.store,
            results: w.results,
            etc: w.etc,
            enabled: w.etc,
            root_uid: w.root_uid,
            store_uid: w.store_uid,
            read_policy: w.read_policy,
        }
    }

    /// The gate's next plan for the site would be refused as busy.
    fn busy(dd: &Dirs) -> bool {
        d::busy(ops(dd), "push", CODE)
    }

    /// The whole worker for `op`, as the gate starts it.
    fn work_on(doer: &mut Doer, dd: &Dirs, op: &str) -> Done {
        crate::site_operation_worker::run(&work(&dd.0), op, doer).unwrap()
    }

    /// A host whose next push breaks the site (its first look is before the write).
    fn breaks(site: Option<Files>) -> Fake {
        Fake {
            site,
            free: 1 << 20,
            after: vec![Health::Broken],
            ..Fake::default()
        }
    }

    fn put(h: &mut Fake, name: &str, body: &str) {
        let m = h.site.get_or_insert_with(Default::default);
        m.insert(name.into(), body.as_bytes().to_vec());
    }

    fn wrote(h: &Fake) -> bool {
        h.steps
            .iter()
            .any(|s| s == "put_back" || s == "unpack" || s.starts_with("remove"))
    }

    fn ids(n: usize) -> String {
        format!("{n:032x}")
    }

    /// Hole 1: a broken push put back by itself does not stand between a person and the good one.
    #[test]
    fn a_push_put_back_by_itself_does_not_block_the_undo_of_the_one_before() {
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        for n in [1, 2] {
            h.after = vec![Health::Ok, Health::Broken];
            assert_eq!(line(&push_as(&mut h, &dd, &ids(n)), "check"), "restored");
            assert!(!site_of(&dd).join(ids(n)).exists(), "reason: bad_pruned");
        }
        assert!(site_of(&dd).join(PID).is_dir(), "reason: good_kept");
        let refused = undo_of(&mut h, &dd, &ids(2));
        assert_eq!(refused, Done::Failed("push_not_latest"), "reason: bad_one");
        assert_eq!(line(&undo_of(&mut h, &dd, PID), "check"), "undone");
        assert_eq!(h.site, old_site());
        let states: Vec<String> = ledger(&dd.0)
            .lines()
            .map(|l| l.rsplit(' ').next().unwrap().to_owned())
            .collect();
        assert_eq!(states, ["undone", "restored", "restored"], "reason: rows");
    }

    /// One undone is not passed over: the one before it is not taken back through it.
    #[test]
    fn an_undone_push_still_stands_before_the_earlier_one() {
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        assert_eq!(line(&push_as(&mut h, &dd, PID2), "check"), "ok");
        assert_eq!(line(&undo_of(&mut h, &dd, PID2), "check"), "undone");
        assert_eq!(
            undo_of(&mut h, &dd, PID),
            Done::Failed("push_not_latest"),
            "reason: undone_not_passed"
        );
    }

    /// Hole 2: what the plugin wrote is as it was, what it removed is not brought back, and the
    /// site takes the next push.
    #[test]
    fn an_undo_leaves_the_plugin_s_own_files_as_they_are() {
        for existed in [true, false] {
            let dd = dirs();
            let mut old = existed.then(|| old_site().unwrap());
            if let Some(m) = &mut old {
                m.insert("shop-tools/data/gone.json".into(), b"g".to_vec());
            }
            let mut h = pushed(&dd.0, old);
            put(&mut h, LOG, "log");
            let mut want = Files::from([(LOG.to_owned(), b"log".to_vec())]);
            if existed {
                put(&mut h, KEPT, "{1}");
                let m = h.site.as_mut().unwrap();
                m.remove("shop-tools/data/gone.json").unwrap();
                want.insert(KEPT.into(), b"{1}".to_vec());
                want.insert(PHP.into(), b"<?php // v1\n".to_vec());
            }
            let done = undo_of(&mut h, &dd, PID);
            assert_eq!(line(&done, "check"), "undone", "reason: undone {existed}");
            assert_eq!(h.site, Some(want), "reason: own_files {existed}");
            assert!(
                !h.all_folders().contains("shop-tools/inc"),
                "reason: empty_folder_gone"
            );
            assert_eq!(line(&done, "files_left"), "1", "reason: files_left");
            assert_eq!(line(&done, "others_gone"), "0");
            assert_eq!(line(&push_as(&mut h, &dd, PID2), "check"), "ok");
        }
    }

    /// A folder that was there and empty stays, when the push put a file in it.
    #[test]
    fn an_undo_removes_only_the_folders_the_push_made() {
        let dd = dirs();
        let mut h = Fake {
            site: old_site(),
            free: 1 << 20,
            ..Fake::default()
        };
        h.folders.insert("shop-tools/inc".into());
        h.folders.insert("shop-tools/empty".into());
        assert_eq!(line(&push_as(&mut h, &dd, PID), "check"), "ok");
        assert_eq!(line(&undo_of(&mut h, &dd, PID), "check"), "undone");
        assert!(
            h.folders.contains("shop-tools/inc") && h.folders.contains("shop-tools/empty"),
            "reason: old_folders {:?}",
            h.folders
        );
    }

    #[test]
    fn an_undo_that_cannot_tell_the_files_apart_changes_nothing() {
        type Do = fn(&mut Fake);
        let cases: [(&str, &str, Do); 7] = [
            ("replaced", "push_undo_changed_files", |h| put(h, PHP, "x")),
            ("added", "push_undo_changed_files", |h| put(h, NEW, "x")),
            ("folder_there", "push_undo_changed_files", |h| {
                h.site.as_mut().unwrap().remove(NEW);
                h.folders.insert(NEW.into());
            }),
            ("file_above", "push_undo_changed_files", |h| {
                h.site.as_mut().unwrap().remove(NEW);
                h.folders.remove("shop-tools/inc");
                put(h, "shop-tools/inc", "x");
            }),
            ("folder_gone", "push_undo_folder_gone", |h| {
                h.site = None;
                h.folders.clear();
            }),
            ("link_above", "push_undo_link", |h| {
                h.site.as_mut().unwrap().remove(NEW);
                h.folders.remove("shop-tools/inc");
                h.links.insert("shop-tools/inc".into());
            }),
            ("link_itself", "push_undo_link", |h| {
                h.site.as_mut().unwrap().remove(PHP);
                h.links.insert(PHP.into());
            }),
        ];
        for (why, code, change) in cases {
            let dd = dirs();
            let mut h = pushed(&dd.0, old_site());
            change(&mut h);
            let before = (h.site.clone(), h.folders.clone(), h.links.clone());
            let got = undo_of(&mut h, &dd, PID);
            assert_eq!(got, Done::Failed(code), "reason: refused {why}");
            assert!(!wrote(&h), "reason: untouched {why}");
            assert_eq!((h.site.clone(), h.folders.clone(), h.links.clone()), before);
            assert!(ledger(&dd.0).ends_with(" applied\n"), "reason: state {why}");
            assert!(!site_of(&dd).join(PID).join(MARK).exists());
            // a new version goes over changed files; it is not written through a link
            let next = push_as(&mut h, &dd, PID2);
            match why {
                "replaced" | "added" | "folder_gone" => assert_eq!(line(&next, "check"), "ok"),
                _ => assert_eq!(next, Done::Failed("push_path_taken"), "reason: taken {why}"),
            }
        }
        // a link that is none of the package's business
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.links.insert("shop-tools/data/latest".into());
        assert_eq!(line(&undo_of(&mut h, &dd, PID), "check"), "undone");
        assert_eq!(h.links.len(), 1);
        // a new plugin's folder gone: nothing left to take back
        let dd = dirs();
        let mut h = pushed(&dd.0, None);
        h.site = None;
        h.folders.clear();
        assert_eq!(line(&undo_of(&mut h, &dd, PID), "check"), "undone");
        assert!(!wrote(&h));
    }

    fn cut_at(n: usize, when: When, f: impl FnOnce() -> Done) -> Option<Done> {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        r.map_err(|e| {
            let what = e.downcast_ref::<&str>();
            assert_eq!(what, Some(&"cut"), "at {n} {when:?}: {e:?}");
        })
        .ok()
    }

    /// The worker killed at every step of an undo: asked again, it ends the same; until then no
    /// push keeps the half as its old files (afb95 L1).
    #[test]
    fn an_undo_cut_anywhere_is_ended_by_asking_again() {
        for existed in [true, false] {
            for when in [When::Before, When::Half, When::After] {
                let mut cuts = 0;
                for n in 1.. {
                    let dd = dirs();
                    let mut h = pushed(&dd.0, if existed { old_site() } else { None });
                    put(&mut h, LOG, "log");
                    let mut want = if existed {
                        old_site().unwrap()
                    } else {
                        Files::new()
                    };
                    want.insert(LOG.into(), b"log".to_vec());
                    h.cut = Some((n, when));
                    if cut_at(n, when, || undo_of(&mut h, &dd, PID)).is_some() {
                        break;
                    }
                    (h.cut, cuts) = (None, cuts + 1);
                    assert!(ledger(&dd.0).ends_with(" applied\n"), "{n} {when:?}");
                    if site_of(&dd).join(PID).join(MARK).exists() {
                        let half = h.site.clone();
                        assert_eq!(
                            push_as(&mut h, &dd, PID2),
                            Done::Failed("push_undo_unfinished"),
                            "reason: half_not_pushed_on {n} {when:?}"
                        );
                        assert_eq!(h.site, half);
                    } else {
                        assert!(!wrote(&h), "reason: mark_first {n} {when:?}");
                    }
                    let done = undo_of(&mut h, &dd, PID);
                    assert_eq!(line(&done, "check"), "undone", "reason: ended {n} {when:?}");
                    assert_eq!(h.site, Some(want), "reason: same_end {n} {when:?}");
                }
                assert!(cuts >= 8, "reason: cuts {cuts}");
            }
        }
    }

    /// afb95 L1, the other way: the undo cannot go on, so a push may, and root's result says what
    /// its old files are.
    #[test]
    fn a_half_undone_folder_takes_a_push_only_once_the_undo_is_refused() {
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.cut = Some((4, When::After));
        assert!(cut_at(4, When::After, || undo_of(&mut h, &dd, PID)).is_none());
        h.cut = None;
        assert!(h.steps.ends_with(&["put_back".into()]), "{:?}", h.steps);
        put(&mut h, NEW, "changed since");
        assert_eq!(
            undo_of(&mut h, &dd, PID),
            Done::Failed("push_undo_changed_files")
        );
        let done = push_as(&mut h, &dd, PID2);
        assert_eq!(line(&done, "check"), "ok", "reason: refused_then_pushed");
        assert_eq!(line(&done, "old_mixed"), "yes", "reason: mixed_said");
        // refused for a moment only: begun again, it must be ended again
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.cut = Some((4, When::After));
        assert!(cut_at(4, When::After, || undo_of(&mut h, &dd, PID)).is_none());
        h.cut = None;
        let new = h.site.as_ref().unwrap()[NEW].clone();
        put(&mut h, NEW, "changed since");
        undo_of(&mut h, &dd, PID);
        h.site.as_mut().unwrap().insert(NEW.into(), new);
        h.cut = Some((4, When::Before));
        assert!(cut_at(4, When::Before, || undo_of(&mut h, &dd, PID)).is_none());
        h.cut = None;
        assert_eq!(
            push_as(&mut h, &dd, PID2),
            Done::Failed("push_undo_unfinished"),
            "reason: begun_again"
        );
    }

    #[test]
    fn a_home_page_the_undo_broke_needs_a_person_and_one_broken_before_does_not() {
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.after = vec![Health::Ok, Health::Broken];
        let got = undo_of(&mut h, &dd, PID);
        assert_eq!(got, Done::NeedsRecovery("push_undo_site_broken"));
        assert!(ledger(&dd.0).ends_with(" needs_recovery\n"));
        assert_eq!(h.site, old_site());
        // still broken, then mended
        h.after = vec![Health::Broken];
        assert!(
            recheck_of(&mut h, &dd, PID).is_err(),
            "reason: still_broken"
        );
        assert!(ledger(&dd.0).ends_with(" needs_recovery\n"));
        assert_eq!(recheck_of(&mut h, &dd, PID), Ok("undone"));
        assert!(ledger(&dd.0).ends_with(" undone\n"));
        assert!(!site_of(&dd).join(PID).exists(), "reason: pruned");
        // broken before: the files are back, and that is said
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.after = vec![Health::Broken, Health::Broken];
        let got = undo_of(&mut h, &dd, PID);
        assert_eq!(line(&got, "check"), "undone", "reason: broken_before");
        assert_eq!(line(&got, "home"), "broken");
        // cut half way: how the site was is what the first time saw, not the half
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        h.cut = Some((4, When::After));
        assert!(cut_at(4, When::After, || undo_of(&mut h, &dd, PID)).is_none());
        h.cut = None;
        h.after = vec![Health::Broken, Health::Broken];
        let got = undo_of(&mut h, &dd, PID);
        assert_eq!(
            got,
            Done::NeedsRecovery("push_undo_site_broken"),
            "reason: first_look"
        );
    }

    /// afb95 L2: the site is not written until root's copy of the old files is known to be them.
    #[test]
    fn old_files_not_saved_as_listed_stop_the_push() {
        let host = |while_saved: Option<&str>, short_tar| Fake {
            site: old_site(),
            free: 1 << 20,
            while_saved: while_saved.map(str::to_owned),
            short_tar,
            ..Fake::default()
        };
        for (why, mut h) in [
            ("changed", host(Some(PHP), false)),
            ("short", host(None, true)),
        ] {
            let dd = dirs();
            let got = push_as(&mut h, &dd, PID);
            assert_eq!(got, Done::Failed("push_old_changed"), "reason: {why}");
            assert!(h.writes == 0 && !site_of(&dd).join(PID).exists(), "{why}");
        }
        // a file the package does not have may change
        let dd = dirs();
        let mut h = host(Some(KEPT), false);
        assert_eq!(line(&push_as(&mut h, &dd, PID), "check"), "ok");
        assert!(
            h.steps.contains(&"save_old 1".into()),
            "reason: only_replaced"
        );
        // none replaced: no tar, and an undo all the same
        let dd = dirs();
        let mut h = host(None, false);
        h.site.as_mut().unwrap().remove(PHP);
        let before = h.site.clone();
        assert_eq!(line(&push_as(&mut h, &dd, PID), "check"), "ok");
        assert!(!site_of(&dd).join(PID).join(OLD_TAR).exists());
        assert_eq!(line(&undo_of(&mut h, &dd, PID), "check"), "undone");
        assert_eq!(h.site, before, "reason: none_replaced");
    }

    #[test]
    fn a_push_put_back_by_itself_leaves_the_plugin_s_files_and_keeps_changed_ones() {
        let after = |h: &Fake, dd: &Dirs| h.tar(&site_of(dd).join(AFTER_TAR));
        // a log the new code wrote: no matter
        let dd = dirs();
        let mut h = breaks(old_site());
        h.plugin = vec![(LOG.into(), Some(b"log".to_vec()))];
        assert_eq!(line(&push_as(&mut h, &dd, PID), "check"), "restored");
        let mut want = old_site().unwrap();
        want.insert(LOG.into(), b"log".to_vec());
        assert_eq!(h.site, Some(want), "reason: log_left");
        assert!(after(&h, &dd).is_err() && ledger(&dd.0).ends_with(" restored\n"));
        // files of the package written over: kept, one tar a site, the last one's
        for (n, body) in [(1, "first"), (2, "second")] {
            h.after = vec![Health::Ok, Health::Broken];
            h.plugin = [PHP, NEW].map(|f| (f.into(), Some(body.into()))).into();
            let done = push_as(&mut h, &dd, &ids(n));
            assert_eq!(line(&done, "after_kept"), "yes", "reason: after_said");
            let kept = after(&h, &dd).unwrap();
            assert_eq!(kept.len(), 2);
            assert!(kept.values().all(|b| b == body.as_bytes()), "reason: after");
            assert!(
                h.site.as_ref().unwrap().get(NEW).is_none(),
                "reason: all_go"
            );
            assert_eq!(h.site.as_ref().unwrap()[PHP], b"<?php // v1\n");
        }
        // they cannot be kept: the site is broken, so it goes back all the same
        let dd = dirs();
        let mut h = breaks(old_site());
        h.plugin = vec![(PHP.into(), Some(b"x".to_vec()))];
        h.no_after = true;
        let done = push_as(&mut h, &dd, PID);
        assert_eq!(line(&done, "after_kept"), "no", "reason: not_kept_said");
        assert_eq!(h.site, old_site());
        // a link: not followed
        let dd = dirs();
        let mut h = breaks(old_site());
        h.plugin = vec![(NEW.into(), None)];
        h.plugin_link = Some("shop-tools/inc".into());
        let got = push_as(&mut h, &dd, PID);
        assert_eq!(got, Done::NeedsRecovery("push_restore_failed"));
        assert!(!h.steps.contains(&"put_back".into()), "reason: link_stops");
        assert!(ledger(&dd.0).ends_with(" needs_recovery\n"));
    }

    /// afb95 N: a ledger that cannot be written does not leave the site broken, and is no success.
    #[test]
    fn a_ledger_that_cannot_be_written_does_not_stop_the_way_back() {
        let dd = dirs();
        let mut h = breaks(old_site());
        h.ledger_block = Some(site_of(&dd).join(".ledger.new/x"));
        let got = push_as(&mut h, &dd, PID);
        assert_eq!(
            got,
            Done::NeedsRecovery("unavailable"),
            "reason: no_success"
        );
        assert_eq!(h.site, old_site(), "reason: back_all_the_same");
    }

    /// The worker killed at every step of a push that broke the site: from the moment files go
    /// back, push-recheck finds the push, and lets go only of a site that is back.
    #[test]
    fn a_restore_cut_anywhere_is_found_by_recheck() {
        for when in [When::Before, When::Half, When::After] {
            let (mut put, mut read) = (0, 0);
            for n in 1.. {
                let dd = dirs();
                let mut h = breaks(old_site());
                h.plugin = vec![(LOG.into(), Some(b"log".to_vec()))];
                h.cut = Some((n, when));
                if cut_at(n, when, || push_as(&mut h, &dd, PID)).is_some() {
                    break;
                }
                (h.cut, h.after) = (None, Vec::new());
                let begun = h.steps.iter().any(|s| s == "put_back");
                let row = std::fs::read_to_string(site_of(&dd).join(LEDGER)).is_ok();
                assert!(row || !begun, "reason: ledger_first {n} {when:?}");
                if !site_of(&dd).join(PID).exists() {
                    continue;
                }
                h.steps.clear();
                let got = recheck_of(&mut h, &dd, PID);
                let want = if row { "restored" } else { "gone" };
                assert_eq!(got, Ok(want), "reason: cut_ends {n} {when:?}");
                let mut with_log = old_site().unwrap();
                with_log.insert(LOG.into(), b"log".to_vec());
                let back = h.site == old_site() || h.site == Some(with_log);
                assert!(back, "reason: back {n} {when:?}");
                if wrote(&h) {
                    put += 1;
                } else {
                    read += 1;
                }
            }
            assert!(
                put > 0 && read > 0,
                "reason: both_ways {when:?} {put} {read}"
            );
        }
    }

    /// The push's way back needs all it kept: without its old files nothing is written.
    #[test]
    fn a_cut_push_without_its_old_files_is_left_to_a_person() {
        let dd = dirs();
        let mut h = breaks(old_site());
        let mut cut = 0;
        for n in 1.. {
            let dd = dirs();
            let mut h = breaks(old_site());
            h.cut = Some((n, When::After));
            assert!(cut_at(n, When::After, || push_as(&mut h, &dd, PID)).is_none());
            if h.steps.iter().any(|s| s == "unpack") {
                cut = n;
                break;
            }
        }
        h.cut = Some((cut, When::After));
        assert!(cut_at(cut, When::After, || push_as(&mut h, &dd, PID)).is_none());
        (h.cut, h.after) = (None, Vec::new());
        assert_ne!(h.site, old_site(), "reason: half_new");
        std::fs::remove_file(site_of(&dd).join(PID).join(OLD_TAR)).unwrap();
        h.steps.clear();
        assert!(recheck_of(&mut h, &dd, PID).is_err(), "reason: no_old_tar");
        assert!(!wrote(&h), "reason: nothing_written");
        assert!(site_of(&dd).join(PID).exists(), "reason: keep_left");
    }

    #[test]
    fn recheck_only_reads_the_site_and_needs_the_mark_the_files_and_the_row() {
        let dd = dirs();
        let mut h = pushed(&dd.0, old_site());
        let not_waiting = Err("nothing of that push is waiting for a person");
        assert_eq!(recheck_of(&mut h, &dd, PID), not_waiting);
        h.bad_put_back = true;
        let got = undo_of(&mut h, &dd, PID);
        assert_eq!(got, Done::NeedsRecovery("push_restore_failed"));
        assert!(recheck_of(&mut h, &dd, PID2).is_err(), "reason: other_id");
        h.steps.clear();
        assert_eq!(
            recheck_of(&mut h, &dd, PID),
            Err("the files are not as they were before the push")
        );
        assert!(!wrote(&h), "reason: reads_only");
        // a person put the file right; without the mark it is not root's to say
        h.site = old_site();
        let mark = site_of(&dd).join(PID).join(MARK);
        let text = std::fs::read(&mark).unwrap();
        for bad in [&b""[..], b"undo ok\n"] {
            std::fs::write(&mark, bad).unwrap();
            assert!(recheck_of(&mut h, &dd, PID).is_err(), "reason: bad_mark");
        }
        std::fs::write(&mark, text).unwrap();
        assert_eq!(recheck_of(&mut h, &dd, PID), Ok("undone"));
        assert!(!wrote(&h), "reason: reads_only");
        assert_eq!(recheck_of(&mut h, &dd, PID), not_waiting, "reason: once");
        assert_eq!(line(&push_as(&mut h, &dd, PID2), "check"), "ok");
    }

    /// What the gate asks, start to end: an undo that needed a person held the site for good, the
    /// ledger put right or not.
    #[test]
    fn recheck_lets_the_gate_take_the_site_again() {
        let dd = dirs();
        std::fs::create_dir_all(dd.0.join("results")).unwrap();
        let mut h = pushed(&dd.0, old_site());
        h.after = vec![Health::Ok, Health::Broken];
        let op = undo_applied(&dd.0, PID, AT0);
        let mut doer = Doer(h, Vec::new());
        let got = work_on(&mut doer, &dd, &op);
        assert_eq!(got, Done::NeedsRecovery("push_undo_site_broken"));
        assert!(busy(&dd));
        doer.0.after = vec![Health::Broken];
        assert!(recheck_of(&mut doer.0, &dd, PID).is_err());
        assert!(busy(&dd), "reason: still_broken");
        assert_eq!(recheck_of(&mut doer.0, &dd, PID), Ok("undone"));
        assert!(!busy(&dd), "reason: gate_free");
        let r = std::fs::read_to_string(dd.0.join("results").join(&op)).unwrap();
        assert_eq!(r, "failed\ncode push_rechecked\n");
    }

    /// The worker killed in an undo: its operation is `running` for good, so it could not be asked
    /// for again either. Another action's operation is not touched.
    #[test]
    fn recheck_closes_the_operation_of_a_killed_worker_and_no_other() {
        let dd = dirs();
        std::fs::create_dir_all(dd.0.join("results")).unwrap();
        let mut h = pushed(&dd.0, old_site());
        h.cut = Some((4, When::After));
        let op = undo_applied(&dd.0, PID, AT0);
        let mut doer = Doer(h, Vec::new());
        assert!(cut_at(4, When::After, || work_on(&mut doer, &dd, &op)).is_none());
        doer.0.cut = None;
        let h = &mut doer.0;
        assert!(busy(&dd), "reason: held");
        assert_eq!(recheck_of(h, &dd, PID), Ok("applied"), "reason: closed");
        assert!(!busy(&dd), "reason: gate_free");
        assert!(ledger(&dd.0).ends_with(" applied\n"), "reason: row_left");
        assert_eq!(
            push_as(h, &dd, PID2),
            Done::Failed("push_undo_unfinished"),
            "reason: undo_first"
        );
        assert_eq!(line(&undo_of(h, &dd, PID), "check"), "undone");
        // an archive that needs a person is none of this
        let dd = dirs();
        std::fs::create_dir_all(dd.0.join("results")).unwrap();
        let mut h = pushed(&dd.0, old_site());
        applied(&dd.0, &pkg(), |_| {});
        use sha2::Digest as _;
        use std::os::unix::fs::PermissionsExt as _;
        let plan = format!("ez2-site-plan-v1\nacmetrade\nx\narchive\n{CODE}\nx\nx\nx\n");
        let id = crate::site_operation_dispatch::hex(&sha2::Sha256::digest(plan.as_bytes()));
        let store = dd.0.join("store");
        std::fs::write(store.join("plans").join(&id), &plan).unwrap();
        std::fs::write(
            store.join("ops").join(OP),
            format!("{OP}\nacmetrade\nx\n{id}\n"),
        )
        .unwrap();
        for f in [store.join("plans").join(&id), store.join("ops").join(OP)] {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(
            d::plan_target(ops(&dd), &id),
            Some(("archive".into(), CODE.into()))
        );
        let result = dd.0.join("results").join(OP);
        std::fs::write(&result, "needs_recovery\ncode x\n").unwrap();
        let nothing = Err("nothing of that push is waiting for a person");
        assert_eq!(
            recheck_of(&mut h, &dd, PID),
            nothing,
            "reason: nothing_open"
        );
        assert!(busy(&dd), "reason: archive_left");
        // another push was cut before its line: that one first
        std::fs::create_dir(site_of(&dd).join(PID2)).unwrap();
        let first = Err("another push of the site was cut: look at that one first");
        assert_eq!(recheck_of(&mut h, &dd, PID), first);
        assert_eq!(recheck_of(&mut h, &dd, PID2), Ok("gone"));
    }
}
