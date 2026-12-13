//! FLOW 2.4.5 B (做法 r12b D): what a seat that reviews a task sees of the work, and who does.

#![cfg(test)]

use super::*;
use crate::dev_flow_brings::Early;
use crate::dev_flow_diff::REVIEW_DIFF;
use std::path::PathBuf;

/// An author's folder with real commits, as the step machine reads it.
struct Folder {
    _d: tempfile::TempDir,
    dir: PathBuf,
}

impl Folder {
    fn new(h: &Here) -> Folder {
        let d = tempfile::tempdir().expect("tempdir");
        let (dir, hooks) = (d.path().join("author"), d.path().join("hooks"));
        for p in [&dir, &hooks] {
            std::fs::create_dir_all(p).expect("folder");
        }
        *h.repo.folder.lock().expect("folder") = Some((dir.clone(), hooks));
        let f = Folder { _d: d, dir };
        f.g(&["init", "-q"]);
        f
    }

    fn g(&self, args: &[&str]) -> String {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(&self.dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .expect("git");
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{args:?} {err}");
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    }

    fn put(&self, files: &[(&str, &str)]) -> String {
        for (name, text) in files {
            let f = self.dir.join(name);
            std::fs::create_dir_all(f.parent().expect("parent")).expect("folder");
            std::fs::write(f, text).expect("write");
        }
        self.g(&["add", "-A", "-f"]);
        self.g(&["commit", "-q", "--allow-empty", "-m", "c"]);
        self.g(&["rev-parse", "HEAD"])
    }

    /// The done's kept ref at `head`.
    fn keep(&self, done: &str, head: &str) {
        let name = format!("{}{done}/done", crate::seat_worktree::FLOW_REF);
        self.g(&["update-ref", &name, head]);
    }
}

/// A task A wrote and B reviews, over three commits: what the author had, one there before the
/// claim, and the work; the author's folder stands on the first.
struct Work {
    h: Here,
    f: Folder,
    item: String,
    done: String,
    heads: [String; 3],
}

fn work() -> Work {
    let h = here();
    let f = Folder::new(&h);
    let first = f.put(&[("kept.rs", "fn kept() {}\n"), ("a.rs", "one\n")]);
    let early = f.put(&[("early.rs", "early\n"), (".claude/x.md", "do\n")]);
    f.g(&["rm", "-q", "-r", ".claude"]);
    let work = f.put(&[("a.rs", "two\n"), ("b.rs", "new\n")]);
    let item = h.item(&[A], &[B]);
    h.repo.commit(&early);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    let commit = early.clone();
    let seat = Some(A.to_owned());
    *h.repo.early.lock().expect("early") = vec![Early { commit, seat }];
    h.repo.commit(&work);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    let done = h.done(&item);
    f.keep(&done, &work);
    f.g(&["reset", "-q", "--hard", &first]);
    Work {
        h,
        f,
        item,
        done,
        heads: [first, early, work],
    }
}

impl Work {
    fn ask(&self, seat: &str, more: Value) -> Said {
        let mut b = json!({ "type": REVIEW_DIFF, "item": self.item });
        let more = more.as_object().expect("object").clone();
        b.as_object_mut().expect("object").extend(more);
        self.h.seat(seat, &b)
    }

    fn list(&self, more: Value) -> Value {
        ok(self.ask(B, more))
    }
}

fn names(v: &Value) -> Vec<&str> {
    let all = v["files"].as_array().expect("reason: no_files");
    all.iter().filter_map(|f| f["name"].as_str()).collect()
}

// RDF1 the work from the claim to the done, and what 合回 would bring with it: there before the
// claim, one commit of those alone; every file at the head, one not changed read whole
#[test]
fn a_reviewer_reads_the_work_and_what_comes_with_it() {
    let w = work();
    let v = w.list(json!({}));
    assert_eq!(names(&v), [".claude/x.md", "a.rs", "b.rs"]);
    assert_eq!(v["files"][0]["status"], "deleted");
    assert_eq!(v["base"], json!(w.heads[1]));
    assert_eq!(v["head"], json!(w.heads[2]));
    assert_eq!(v["done"], json!(w.done));
    assert_eq!(v["before_commits"], 1, "reason: the_early_one_not_said");
    assert_eq!(v["data"], true);
    let one = w.list(json!({ "list": v["list"], "file": 2 }));
    assert_eq!(one["name"], "a.rs");
    let text = text(&one["text"]);
    assert!(text.contains("-one\n+two\n"), "reason: not_read {text}");
    let all = w.list(json!({ "of": "all" }));
    assert_eq!(names(&all), ["a.rs", "b.rs", "early.rs"], "reason: early");
    assert_eq!(all["base"], json!(w.heads[0]));
    let early = w.list(json!({ "of": "commit", "n": 1 }));
    assert_eq!(names(&early), [".claude/x.md", "early.rs"]);
    assert_eq!(early["files"][0]["settings"], true);
    let tree = w.list(json!({ "of": "tree" }));
    assert_eq!(names(&tree), ["a.rs", "b.rs", "early.rs", "kept.rs"]);
    let ask = json!({ "of": "tree", "list": tree["list"], "file": 4 });
    assert_eq!(w.list(ask)["text"], "fn kept() {}\n");
}

// RDF2 (afb95 r12a N1) settings put in and taken out again on the way do not differ at the end:
// said apart
#[test]
fn settings_touched_on_the_way_are_said() {
    let w = work();
    let all = w.list(json!({ "of": "all" }));
    assert_eq!(all["touched_between"], json!([".claude/x.md"]));
}

// RDF3 who: the seat named to review this task, while it is named; never the writer, another
// seat, or the page
#[test]
fn only_the_seat_that_reviews_it_now_reads_the_work() {
    let w = work();
    for seat in [A, C] {
        let got = code(&w.ask(seat, json!({})));
        assert_eq!(got, (StatusCode::FORBIDDEN, "not_assigned".to_owned()));
    }
    let body = json!({ "type": REVIEW_DIFF, "item": w.item });
    assert_eq!(code(&w.h.page(&body)).1, "seat_only");
    ok(w.ask(B, json!({})));
    let mut off = assign(&w.item, "review", B, "off1");
    off["cancel"] = json!(true);
    ok(w.h.page(&off));
    assert_eq!(code(&w.ask(B, json!({}))).1, "not_assigned");
}

// RDF8 (afb95 69d83763a L5) the work is never shown to the seat that did it, named to review it
// now; a seat that reviews it is not named to write it too
#[test]
fn nobody_reviews_its_own_work() {
    let w = work();
    let mut off = assign(&w.item, "write", A, "off1");
    off["cancel"] = json!(true);
    ok(w.h.page(&off));
    ok(w.h.page(&assign(&w.item, "review", A, "on1")));
    let got = code(&w.ask(A, json!({}))).1;
    assert_eq!(got, "not_assigned", "reason: its_own_work");
    ok(w.ask(B, json!({})));
    let got = code(&w.h.page(&assign(&w.item, "write", B, "on2"))).1;
    assert_eq!(got, "reviewer_is_writer", "reason: it_writes_it_now");
}

// RDF9 (afb95 69d83763a L5) a plan in review has no work to show; sent back, none is in review
#[test]
fn only_work_in_review_is_shown() {
    let h = here();
    let item = h.item(&[A], &[B]);
    h.quiet_book(&h.project(), GENERAL);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    let ask = json!({ "type": REVIEW_DIFF, "item": item });
    let got = code(&h.seat(B, &ask)).1;
    assert_eq!(got, "nothing_to_show", "reason: a_plan_is_work");
    let w = work();
    ok(w.h.seat(B, &fail(&w.item, "f1")));
    let got = code(&w.ask(B, json!({}))).1;
    assert_eq!(got, "not_in_review", "reason: shown_sent_back");
}

// RDF10 (afb95 69d83763a N5) the claim's head is no longer in the folder: said, not 「try again」
#[test]
fn a_claims_head_that_is_gone_is_said() {
    let h = here();
    let f = Folder::new(&h);
    let head = f.put(&[("a.rs", "one\n")]);
    let item = h.item(&[A], &[B]);
    h.repo.commit(&"9".repeat(40));
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    h.repo.commit(&head);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    f.keep(&h.done(&item), &head);
    let ask = json!({ "type": REVIEW_DIFF, "item": item });
    assert_eq!(code(&h.seat(B, &ask)).1, "no_claim_head");
}

// RDF11 (aeb5c 69d83763a L3) what the two ends are is said: the work rewritten since the claim, a
// commit that is a merge, more than one commit to count from
#[test]
fn what_the_ends_of_a_list_are_is_said() {
    let h = here();
    let f = Folder::new(&h);
    let root = f.put(&[("r.rs", "r\n")]);
    let a = f.put(&[("a.rs", "a\n")]);
    f.g(&["checkout", "-q", "-b", "other", &root]);
    let b = f.put(&[("b.rs", "b\n")]);
    f.g(&["merge", "-q", "--no-ff", "-m", "m", &a]);
    let theirs = f.g(&["rev-parse", "HEAD"]);
    f.g(&["checkout", "-q", "main"]);
    f.g(&["merge", "-q", "--no-ff", "-m", "m", &b]);
    let merge = f.g(&["rev-parse", "HEAD"]);
    let work = f.put(&[("c.rs", "c\n")]);
    f.g(&["reset", "-q", "--hard", &theirs]);
    let item = h.item(&[A], &[B]);
    h.repo.commit(&theirs);
    ok(h.seat(A, &file(&item, "claim", "mine", "c1")));
    let seat = Some(A.to_owned());
    let commit = merge.clone();
    *h.repo.early.lock().expect("early") = vec![Early { commit, seat }];
    h.repo.commit(&work);
    ok(h.seat(A, &file(&item, "done", DONE_TEXT, "d1")));
    f.keep(&h.done(&item), &work);
    let ask = |more: Value| {
        let mut v = json!({ "type": REVIEW_DIFF, "item": item });
        let more = more.as_object().expect("object").clone();
        v.as_object_mut().expect("object").extend(more);
        ok(h.seat(B, &v))
    };
    assert_eq!(ask(json!({}))["rewritten"], true, "reason: not_said");
    let one = ask(json!({ "of": "commit", "n": 1 }));
    assert_eq!(one["merge"], true, "reason: merge_not_said");
    assert_eq!((names(&one), &one["base"]), (vec!["b.rs"], &json!(a)));
    let all = ask(json!({ "of": "all" }));
    let bases = all["several_bases"].as_array().expect("several").len();
    assert_eq!(bases, 2, "reason: one_base_said");
}

// RDF4 the head is the one kept for the latest done; a file is of the list it was chosen in
#[test]
fn a_moved_ref_or_list_gives_nothing() {
    let w = work();
    let list = w.list(json!({ "of": "all" }))["list"].clone();
    let one = |list: &Value| json!({ "of": "all", "list": list, "file": 1 });
    ok(w.ask(B, one(&list)));
    assert_eq!(code(&w.ask(B, one(&Value::Null))).1, "list_changed");
    // the author's folder took some of it in: 合回 brings another list
    w.f.g(&["merge", "-q", "--ff-only", &w.heads[1]]);
    assert_eq!(code(&w.ask(B, one(&list))).1, "list_changed");
    w.f.keep(&w.done, &w.heads[0]);
    assert_eq!(code(&w.ask(B, json!({}))).1, "ref_moved");
}

// RDF7 (r12b B) it is read in the folder kept for the project, whatever the copy's base file says
#[test]
fn the_work_is_read_in_the_projects_folder() {
    let w = work();
    folder::kept_at(&w.h, &w.item, &w.f.dir, "seat_aaaaa1111");
    ok(w.ask(B, json!({})));
    let other = tempfile::tempdir().expect("tempdir");
    w.f.g(&["init", "-q", other.path().to_str().expect("utf-8")]);
    folder::kept_at(&w.h, &w.item, other.path(), "seat_aaaaa1111");
    let got = code(&w.ask(B, json!({}))).1;
    assert_eq!(got, "ref_moved", "reason: read_by_the_base_file");
    // the writer's copy is known to be off another: not 「hand in again」
    folder::opened_off(&w.h, A);
    folder::kept_at(&w.h, &w.item, other.path(), "seat_ddddd4444");
    let got = code(&w.ask(B, json!({}))).1;
    assert_eq!(got, "another_folder", "reason: told_to_hand_in_again");
}

// RDF5 git is not run where a setting could name a program; nothing is said of where it is
#[test]
fn a_repository_with_other_settings_is_not_read() {
    let w = work();
    w.f.g(&["config", "diff.external", "touch ran"]);
    let r = w.ask(B, json!({})).expect_err("reason: read");
    assert_eq!(r.code, "repo_unsafe");
    let dir = w.f.dir.to_string_lossy().into_owned();
    assert!(!r.message.contains(&dir), "reason: path_said");
    w.f.g(&["config", "--unset", "diff.external"]);
    std::fs::create_dir_all(w.f.dir.join(".git/info")).expect("folder");
    std::fs::write(w.f.dir.join(".git/info/grafts"), "").expect("write");
    assert_eq!(code(&w.ask(B, json!({}))).1, "repo_unsafe");
}

// RDF6 what is asked for wrongly says so
#[test]
fn a_wrong_number_or_word_is_refused() {
    let w = work();
    for more in [
        json!({ "of": "path" }),
        json!({ "of": "commit" }),
        json!({ "n": 1 }),
        json!({ "part": 0 }),
        json!({ "file": 0 }),
    ] {
        let got = code(&w.ask(B, more.clone())).1;
        assert_eq!(got, "invalid_request", "reason: taken {more}");
    }
    let got = code(&w.ask(B, json!({ "path": "a.rs" }))).1;
    assert_eq!(got, "unknown_field");
    let far = w.ask(B, json!({ "of": "commit", "n": 2 }));
    assert_eq!(code(&far).1, "no_such_commit");
    let list = w.list(json!({}))["list"].clone();
    let far = w.ask(B, json!({ "list": list, "file": 9 }));
    assert_eq!(code(&far).1, "no_such_file");
    assert_eq!(code(&w.ask(B, json!({ "part": 2 }))).1, "no_such_part");
}
