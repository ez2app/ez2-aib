//! AI Dev Flow 2.4.5 B (做法 r12b D): `dev_flow_review_diff`, what a seat named to review a task
//! sees of the work handed in. It only reads, so a seat that writes nothing can review.
//!
//! - **Who**: a seat named to review that task and not to write it, while the task is in 審成果 or
//!   after it; asked each time it reads ([`shown_to`]), never from what it was called to before.
//! - **What**: the done's head, which its kept ref has to name still, in the author's repository;
//!   a seat sends ids and numbers only, never a path, a commit or a word for git.
//! - **The same list**: a file is asked for by its number in a list and that list's `list`; one
//!   that changed since is 409 `list_changed`, so the file read is the file chosen.
//! - What is read is another's words (`data`): neither it nor a path goes to a log or an event.

use crate::dev_flow::{gate, read_failed, Refused};
use crate::dev_flow_api::{bad, id_ok, parse, sha256_hex, writer_seen, Cx, Said};
use crate::dev_flow_now::{shown_to, Shown};
use crate::dev_flow_tickets::early_of;
use crate::seat_diff::{part, seen, File, Files, NoDiff, Reads, Text, PART};
use crate::seat_worktree::{loads_as_settings, read_plain, FLOW_REF};
use crate::send_back::sha_ok;
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

/// What a seat reads of the work it reviews (a seat's token only).
pub const REVIEW_DIFF: &str = "dev_flow_review_diff";
pub(crate) const TAKES: &str = "type, item, of?, n?, list?, file?, whole?, part?";

/// git's tree with no file in it: what a first commit is compared with.
const NO_FILES: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

const LIST_SAYS: &str = "one file: the same of (and n) with this list and its file number; whole: \
     true gives it as it is at the head; a longer one comes in parts (part). of=all is what 合回 \
     brings, of=commit with n one of the done's before_commits, of=tree every file at the head";

/// Said wherever `cut` is true (afb95 69d83763a L4): what is past the bound is never given.
const CUT_SAYS: &str = "there is more that cannot be given to you: say in your review that it was \
     not all read; it does not count as read";

/// The most of a page of the list, and of the files touched on the way, in bytes of JSON.
const ROWS: usize = 22 << 10;
const TOUCHED: usize = 4 << 10;
/// How many of those are named, and how much of one name is shown, in bytes.
const TOUCHED_NAMED: usize = 50;
const NAME: usize = 1 << 10;
/// How many of the commits that could be the base are named.
const SEVERAL: usize = 20;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DiffIn {
    #[serde(rename = "type")]
    _kind: String,
    item: String,
    #[serde(default)]
    of: Option<String>,
    #[serde(default)]
    n: Option<usize>,
    #[serde(default)]
    list: Option<String>,
    #[serde(default)]
    file: Option<usize>,
    #[serde(default)]
    whole: bool,
    #[serde(default)]
    part: Option<usize>,
}

/// The body read (a test's way to ask which keys it takes).
#[cfg(test)]
pub(crate) fn parsed(body: &Value) -> Result<(), Refused> {
    parse::<DiffIn>(body, TAKES).map(drop)
}

/// What of the work is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    /// From the task's first claim to the done.
    Task,
    /// What 合回 would bring into the author's folder now.
    All,
    /// One of the commits there before the claim that are of no task, from 1.
    Commit(usize),
    /// Every file at the done's head.
    Tree,
}

impl Of {
    fn read(b: &DiffIn) -> Option<Of> {
        match (b.of.as_deref().unwrap_or("task"), b.n) {
            ("task", None) => Some(Of::Task),
            ("all", None) => Some(Of::All),
            ("tree", None) => Some(Of::Tree),
            ("commit", Some(n)) if n > 0 => Some(Of::Commit(n)),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Of::Task => "task",
            Of::All => "all",
            Of::Commit(_) => "commit",
            Of::Tree => "tree",
        }
    }
}

fn no(code: &'static str, message: &str) -> Refused {
    Refused::new(StatusCode::CONFLICT, code, message)
}

/// Something not read: which is in the log, its words are not (they may name a folder).
fn not_read(done: &str, e: &NoDiff) -> Refused {
    let (code, message) = match e {
        NoDiff::Busy => ("diff_busy", "others are being read; try again in a minute"),
        NoDiff::Slow => ("diff_too_slow", "it was not read in 15 s; nothing is given"),
        NoDiff::Git(_) => ("diff_not_read", "it could not be read; nothing is given"),
    };
    tracing::warn!(done, code, "dev-flow: work not shown to its reviewer");
    Refused::new(StatusCode::SERVICE_UNAVAILABLE, code, message)
}

/// The two ends a list is between, and what is to be said of them.
#[derive(Debug, Default)]
struct Ends {
    base: String,
    head: String,
    /// The writer rewrote its work: the claim's head is not under the done's.
    rewritten: bool,
    /// More than one commit could be the base; the first is.
    several: Vec<String>,
    /// The commit is a merge, compared with its first parent.
    merge: bool,
    /// What the files touched on the way are counted from.
    touched_from: Option<String>,
}

/// The done asked about: its head, its task's first claim's, and the commits before that claim.
struct Work {
    done: String,
    head: String,
    claim: Option<String>,
    before: Vec<String>,
}

impl Work {
    fn ends(&self, r: &Reads<'_>, of: Of) -> Result<Ends, Refused> {
        let cannot = |e: NoDiff| not_read(&self.done, &e);
        let mut out = Ends {
            head: self.head.clone(),
            ..Ends::default()
        };
        match of {
            Of::Tree => out.base = self.head.clone(),
            Of::Task => {
                let gone = || {
                    let msg = "the head at the task's claim is not there: read of=all";
                    no("no_claim_head", msg)
                };
                let claim = self.claim.clone().ok_or_else(gone)?;
                if !r.has(&claim).map_err(cannot)? {
                    return Err(gone());
                }
                let shared = r.shared(&claim, &self.head).map_err(cannot)?;
                out.rewritten = shared != [claim.clone()];
                out.touched_from = Some(claim.clone());
                out.base = claim;
            }
            Of::All => {
                let there = r.commit("HEAD").map_err(cannot)?;
                let shared = r.shared(&there, &self.head).map_err(cannot)?;
                let first = shared.first().cloned();
                out.base = first.unwrap_or_else(|| NO_FILES.to_owned());
                if shared.len() > 1 {
                    out.several = shared;
                }
                out.touched_from = Some(there);
            }
            Of::Commit(n) => {
                let one = self.before.get(n - 1).filter(|c| sha_ok(c));
                out.head = one.cloned().ok_or_else(|| {
                    bad(
                        "no_such_commit",
                        "n is the place of a commit in the done's before_commits, from 1",
                    )
                })?;
                let parents = r.parents(&out.head).map_err(cannot)?;
                out.merge = parents.len() > 1;
                let first = parents.into_iter().next();
                out.base = first.unwrap_or_else(|| NO_FILES.to_owned());
            }
        }
        Ok(out)
    }

    /// The short code of a list: the same while the done and both ends are.
    fn list(&self, of: Of, e: &Ends) -> String {
        let all = format!("{} {} {} {of:?}", self.done, e.base, e.head);
        sha256_hex(&all)[..12].to_owned()
    }
}

/// `dev_flow_review_diff` (a seat's). It writes nothing.
pub(crate) fn diff_answer(cx: &Cx<'_>, seat: &str, body: &Value) -> Said {
    let db = gate(cx.on, cx.opened.clone())?;
    let b: DiffIn = parse(body, TAKES)?;
    let of = Of::read(&b).filter(|_| id_ok(&b.item) && b.part != Some(0) && b.file != Some(0));
    let Some(of) = of else {
        let msg = "of is task, all, tree, or commit with n; n, file and part are from 1";
        return Err(bad("invalid_request", msg));
    };
    let Some(steps) = &cx.steps else {
        return Err(Refused::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "dev_flow_unavailable",
            "the step machine is not running; nothing is read (see the log)",
        ));
    };
    let not_yours = || {
        let msg = "this seat is not named to review such a task";
        Refused::new(StatusCode::FORBIDDEN, "not_assigned", msg)
    };
    if !writer_seen(cx.store, seat).1 {
        return Err(not_yours());
    }
    let item = db.item(&b.item).map_err(read_failed)?;
    let item = item.ok_or_else(not_yours)?;
    let snap = db.snapshot().map_err(read_failed)?;
    let shown = shown_to(&db, &snap, seat, &item).map_err(read_failed)?;
    let (done, writer) = match shown {
        Shown::Done(done, writer) => (done, writer),
        Shown::NotYours => return Err(not_yours()),
        Shown::Plan => {
            let msg = "what is reviewed now is the claim's plan: there is no work yet";
            return Err(no("nothing_to_show", msg));
        }
        Shown::NotNow => {
            let msg = "nothing of this task is in review now; read task_read";
            return Err(no("not_in_review", msg));
        }
    };
    let check = db.check(&done).map_err(read_failed)?;
    let (head, checks) = check.map_or((None, String::new()), |c| (c.head, c.checks));
    let Some(head) = head.filter(|h| sha_ok(h)) else {
        let msg = "the head of this done was not kept: the writer hands in again";
        return Err(no("no_done_head", msg));
    };
    let fields: Value = serde_json::from_str(&checks).unwrap_or_default();
    let claim = fields["claim_head"]["value"].as_str();
    let work = Work {
        done,
        head,
        claim: claim.filter(|c| sha_ok(c)).map(str::to_owned),
        before: early_of(&checks).unwrap_or_default(),
    };
    // the project's folder, where one is kept: not what the base file beside a copy says
    let kept = db.project_folder(&item.project).map_err(read_failed)?;
    let kept = kept.map(|k| k.folder.into());
    let folder = steps.inspect().author_folder(&writer, kept);
    let (dir, hooks) = folder.map_err(|_| {
        let msg = "the folder the writer's copy came off was not read";
        no("no_author_folder", msg)
    })?;
    let got = read(&work, (&dir, &hooks), of, &b, &item.id);
    // the writer's copy came off another folder: handing in again would not bring it here
    let moved = matches!(&got, Err(r) if r.code == "ref_moved");
    let off = || crate::dev_flow_folder::held(&db, cx.store, &item.id, &writer, None);
    if moved && off() == Err(crate::dev_flow_folder::Not::Another) {
        let msg = "the writer's copy came off another folder than the project's: another seat \
                   takes the task again";
        return Err(no("another_folder", msg));
    }
    got
}

fn read(w: &Work, (dir, hooks): (&Path, &Path), of: Of, b: &DiffIn, item: &str) -> Said {
    let cannot = |e: NoDiff| not_read(&w.done, &e);
    if let Err(e) = read_plain(dir) {
        // which of its settings, in AIB's own words: no path, no value
        tracing::warn!(done = %w.done, why = %e, "dev-flow: work not shown to its reviewer");
        let msg = "git is not run in the author's repository: its settings are not plain ones";
        return Err(no("repo_unsafe", msg));
    }
    let r = Reads::begin(dir, hooks).map_err(cannot)?;
    let kept = match r.commit(&format!("{FLOW_REF}{}/done", w.done)) {
        Err(NoDiff::Git(_)) => None,
        got => Some(got.map_err(cannot)?),
    };
    if kept.as_deref() != Some(w.head.as_str()) {
        let msg = "the head kept for the done is not there as it was: the writer hands in again";
        return Err(no("ref_moved", msg));
    }
    let ends = w.ends(&r, of)?;
    let list = w.list(of, &ends);
    if b.list.as_ref().is_some_and(|l| *l != list) || (b.file.is_some() && b.list.is_none()) {
        let msg = "another list than the one now: read the list again (no file), then ask";
        return Err(no("list_changed", msg));
    }
    let files = match of {
        Of::Tree => r.whole_tree(&ends.head),
        _ => r.changed(&ends.base, &ends.head),
    };
    let files = files.map_err(cannot)?;
    let mut v = json!({
        "item": item,
        "done": w.done,
        "of": of.word(),
        "base": ends.base,
        "head": ends.head,
        "list": list,
        "data": true,
    });
    match of {
        Of::Commit(n) => v["n"] = json!(n),
        // there before the claim and brought by 合回 too: of=all has them (afb95 N4)
        Of::Task => v["before_commits"] = json!(w.before.len()),
        _ => {}
    }
    let at = b.part.unwrap_or(1);
    let no_part = || bad("no_such_part", "there is no such part; parts says how many");
    if let Some(n) = b.file {
        let f = files.all.get(n - 1).ok_or_else(|| {
            let msg = "there is no file of that number in the list";
            bad("no_such_file", msg)
        })?;
        let whole = b.whole || of == Of::Tree;
        let text = if whole { r.whole(f) } else { r.change(f) };
        let text = text.map_err(cannot)?;
        one_file(&mut v, (n, f), whole, (&text, at)).ok_or_else(no_part)?;
        return Ok((StatusCode::OK, v));
    }
    listed(&mut v, &files, at).ok_or_else(no_part)?;
    if ends.rewritten {
        v["rewritten"] = json!(true);
    }
    if ends.merge {
        v["merge"] = json!(true);
    }
    if !ends.several.is_empty() {
        let some = ends.several.iter().take(SEVERAL);
        v["several_bases"] = json!(some.collect::<Vec<_>>());
    }
    if let Some(since) = ends.touched_from.as_ref().filter(|_| at == 1) {
        match r.touched(since, &ends.head) {
            Ok(names) => touched(&mut v, touched_and_back(&names, &files)),
            // the list is there all the same; never as if there were none (18992 L1)
            Err(e) => {
                let _ = not_read(&w.done, &e);
                v["touched_unread"] = json!(true);
            }
        }
    }
    Ok((StatusCode::OK, v))
}

/// The files an AI loads as settings touched on the way that do not differ at the end: 合回 says
/// no to them, and the list alone would not tell.
fn touched_and_back(names: &[String], files: &Files) -> Vec<String> {
    let settings = names.iter().filter(|n| loads_as_settings(n));
    let names = settings.map(|n| seen(n.as_bytes()).0);
    names
        .filter(|n| !files.all.iter().any(|f| f.name == *n))
        .collect()
}

/// As many of `back` as an answer has room for, and how many more there are.
fn touched(v: &mut Value, back: Vec<String>) {
    let count = back.len();
    let (mut named, mut used) = (Vec::new(), 0usize);
    for name in back.iter().take(TOUCHED_NAMED) {
        let name = json!(shown(name));
        used += name.to_string().len();
        if used > TOUCHED {
            break;
        }
        named.push(name);
    }
    if count > named.len() {
        v["touched_more"] = json!(count - named.len());
    }
    if count > 0 {
        v["touched_between"] = json!(named);
    }
}

/// `name`, its end left out when it is longer than [`NAME`].
fn shown(name: &str) -> String {
    match name.char_indices().find(|(i, c)| i + c.len_utf8() > NAME) {
        Some((at, _)) => format!("{}…", &name[..at]),
        None => name.to_owned(),
    }
}

/// Where each page of `rows` begins: [`ROWS`] bytes a page, one row at least.
fn pages(rows: &[Value]) -> Vec<usize> {
    let (mut begins, mut used) = (vec![0usize], 0usize);
    for (i, row) in rows.iter().enumerate() {
        let more = row.to_string().len() + 1;
        if used > 0 && used + more > ROWS {
            begins.push(i);
            used = 0;
        }
        used += more;
    }
    begins
}

/// The page `at` of the list put into `v`; none: it has no such page.
fn listed(v: &mut Value, files: &Files, at: usize) -> Option<()> {
    let one = |(i, f): (usize, &File)| {
        let mut row = json!({ "n": i + 1, "name": shown(&f.name), "status": f.status() });
        if v["of"] == Of::Tree.word() {
            row["status"] = Value::Null;
        }
        if let Some(k) = f.kind() {
            row["kind"] = json!(k);
        }
        for (key, is) in [("settings", f.settings), ("hides", f.hides)] {
            if is {
                row[key] = json!(true);
            }
        }
        row
    };
    let rows: Vec<Value> = files.all.iter().enumerate().map(one).collect();
    let begins = pages(&rows);
    let from = *begins.get(at.checked_sub(1)?)?;
    let to = begins.get(at).copied().unwrap_or(rows.len());
    v["files"] = json!(rows[from..to]);
    v["count"] = json!(rows.len());
    v["part"] = json!(at);
    v["parts"] = json!(begins.len());
    v["says"] = json!(LIST_SAYS);
    cut(v, files.cut);
    Some(())
}

fn cut(v: &mut Value, is: bool) {
    v["cut"] = json!(is);
    if is {
        v["cut_says"] = json!(CUT_SAYS);
    }
}

/// The file's part `at` put into `v`; none: it has no such part.
fn one_file(
    v: &mut Value,
    (n, f): (usize, &File),
    whole: bool,
    (text, at): (&Text, usize),
) -> Option<()> {
    let p = part(&text.text, at, PART)?;
    v["file"] = json!(n);
    v["name"] = json!(shown(&f.name));
    v["whole"] = json!(whole);
    v["text"] = json!(p.text);
    v["part"] = json!(at);
    v["parts"] = json!(p.of);
    cut(v, text.cut);
    if let Some(k) = f.kind() {
        v["kind"] = json!(k);
    }
    if f.new.is_none() {
        v["deleted"] = json!(true);
    }
    if p.mid_line {
        v["mid_line"] = json!(true);
    }
    if text.binary {
        v["binary"] = json!(true);
    }
    if text.written_out > 0 {
        v["written_out"] = json!(text.written_out);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_flow_read::READ_MAX;

    fn files(names: impl Iterator<Item = String>) -> Files {
        let one = |name| File {
            name,
            old: None,
            new: None,
            settings: true,
            hides: true,
        };
        Files {
            all: names.map(one).collect(),
            cut: true,
        }
    }

    fn head() -> Value {
        let sha = "a".repeat(40);
        let id = "dft_0123456789abcdef";
        json!({ "item": id, "done": id, "of": "all", "base": sha, "head": sha, "list": "a",
            "data": true, "several_bases": vec![sha.clone(); SEVERAL] })
    }

    // SDP1 (afb95 69d83763a L3) a page of any names is within what a seat is given at a time, with
    // the settings touched on the way; the pages have every file once, in its place
    #[test]
    fn every_page_of_a_list_fits_and_none_is_left_out() {
        let name = |n: usize| format!("{n}/{}", "\"梨".repeat(n % 400));
        let all = files((0..900).map(name));
        let mut next = 1;
        for at in 1.. {
            let mut v = head();
            touched(&mut v, (0..900).map(name).collect());
            let Some(()) = listed(&mut v, &all, at) else {
                break;
            };
            let long = v.to_string().len();
            assert!(long <= READ_MAX, "reason: over_the_size {at} {long}");
            assert_eq!(v["cut_says"], CUT_SAYS, "reason: cut_not_said");
            for row in v["files"].as_array().expect("files") {
                assert_eq!(row["n"], json!(next), "reason: left_out");
                let name = row["name"].as_str().expect("name");
                assert!(name.len() <= NAME + 3, "reason: name_whole");
                next += 1;
            }
            let named = v["touched_between"].as_array().expect("named").len();
            assert_eq!(v["touched_more"], json!(900 - named), "reason: more_unsaid");
        }
        assert_eq!(next, 901, "reason: not_all_listed");
        let none = files(std::iter::empty());
        assert_eq!(listed(&mut head(), &none, 1), Some(()));
        assert_eq!(listed(&mut head(), &none, 2), None);
    }

    // SDP2 so is every part of a file, whatever JSON writes twice as long
    #[test]
    fn every_part_of_a_file_fits() {
        let all = files(std::iter::once("\"".repeat(5000)));
        let text = Text {
            text: "\"\\\t\r\n".repeat(20_000),
            cut: true,
            ..Text::default()
        };
        let mut whole = String::new();
        for at in 1.. {
            let mut v = head();
            let got = one_file(&mut v, (1, &all.all[0]), true, (&text, at));
            if got.is_none() {
                break;
            }
            let long = v.to_string().len();
            assert!(long <= READ_MAX, "reason: over_the_size {at} {long}");
            whole.push_str(v["text"].as_str().expect("text"));
        }
        assert_eq!(whole, text.text, "reason: not_the_text");
    }
}
