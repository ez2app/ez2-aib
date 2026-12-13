//! FLOW 2.4.5 B (做法 r12c, r12d): whose folder a project is worked in, said and moved, with real
//! folders and real git.

#![cfg(test)]

use super::*;
use crate::dev_flow_folder::first_claim;
use crate::dev_flow_move::{move_answer, read_answer, MvCx, Seats, PROJECT_FOLDER};
use std::path::{Path, PathBuf};
use std::process::Command;

const OWNER: &str = "seat_aaaaa1111";
const OTHER: &str = "seat_ddddd4444";
/// Shares [`OWNER`]'s folder.
const GUEST: &str = "seat_eeeee5555";

struct Run {
    root: PathBuf,
    live: Mutex<Vec<String>>,
    turn: Mutex<Option<String>>,
}

impl Seats for Run {
    fn live(&self) -> Vec<String> {
        self.live.lock().expect("live").clone()
    }

    fn in_turn(&self, seat: &str) -> bool {
        self.turn.lock().expect("turn").as_deref() == Some(seat)
    }

    fn kept_in(&self) -> PathBuf {
        self.root.clone()
    }
}

struct Moving {
    h: Here,
    run: Run,
    hooks: PathBuf,
    _d: tempfile::TempDir,
}

fn g(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .expect("git");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{args:?} {err}");
    String::from_utf8_lossy(&o.stdout).trim().to_owned()
}

fn commit(dir: &Path, file: &str, words: &str) -> String {
    std::fs::write(dir.join(file), words).expect("write");
    g(dir, &["add", "-A", "-f"]);
    g(dir, &["commit", "-q", "-m", "c"]);
    g(dir, &["rev-parse", "HEAD"])
}

/// [`OWNER`], [`OTHER`] with a folder each as aibd makes one, [`GUEST`] in the first one's; what
/// [`A`] writes came off [`OWNER`]'s.
fn moving() -> Moving {
    let h = here();
    let d = tempfile::tempdir().expect("tempdir");
    let m = Moving {
        run: Run {
            root: d.path().join("app").join("private"),
            live: Mutex::new([OWNER, OTHER, GUEST].map(str::to_owned).to_vec()),
            turn: Mutex::new(None),
        },
        hooks: d.path().join("hooks"),
        h,
        _d: d,
    };
    std::fs::create_dir_all(&m.run.root).expect("root");
    std::fs::create_dir_all(&m.hooks).expect("hooks");
    for s in [OWNER, OTHER] {
        let f = m.at(s);
        std::fs::create_dir_all(&f).expect("folder");
        g(&f, &["init", "-q"]);
        g(&f, &["commit", "-q", "--allow-empty", "-m", s]);
        m.seat(s, &f);
    }
    m.seat(GUEST, &m.at(OWNER));
    m.came_off(A, OWNER);
    m
}

impl Moving {
    fn at(&self, seat: &str) -> PathBuf {
        crate::seats::seat_home(&self.run.root, seat)
    }

    fn event(&self, seat: &str, kind: &str, payload: Value) -> NewEvent {
        NewEvent {
            event_id: format!("evt_{seat}_{kind}"),
            aggregate_type: "seat".to_owned(),
            aggregate_id: seat.to_owned(),
            sequence: 1,
            event_type: kind.to_owned(),
            correlation_id: None,
            occurred_at: AT.to_owned(),
            payload,
        }
    }

    fn seat(&self, id: &str, cwd: &Path) {
        let seat = aib_store::Seat {
            seat_id: id.to_owned(),
            name: id.to_owned(),
            state: "CREATED".to_owned(),
            revision: 1,
            created_at: AT.to_owned(),
            updated_at: AT.to_owned(),
        };
        let meta = aib_store::SeatMeta {
            seat_id: id.to_owned(),
            provider: "claude".to_owned(),
            role: None,
            cwd: cwd.display().to_string(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: Some("aib000".to_owned()),
            brain_route: None,
            updated_at: AT.to_owned(),
            mode: Some("work".to_owned()),
            axis_id: None,
            cabin: None,
        };
        let made = self.event(id, "seat.created", json!({}));
        let store = &self.h.store;
        let got = store.create_seat_with_meta(seat, meta, made, None, 201, json!({}));
        assert!(got.is_ok(), "precondition: seat");
    }

    /// `seat` was opened in a copy off `owner`'s folder.
    fn came_off(&self, seat: &str, owner: &str) {
        let code = crate::seats::seat_code(owner);
        let by = json!({ "repo": format!("with:{code}"), "with_seat_id": owner });
        let opened = self.event(seat, "seat.opened", json!({ "opened_by": by }));
        self.h.store.append_next(opened).expect("opened");
    }

    fn cx<'a>(&'a self, before_put: &'a dyn Fn()) -> MvCx<'a> {
        MvCx {
            on: true,
            opened: Ok(self.h.db.clone()),
            store: &self.h.store,
            seats: &self.run,
            hooks: self.hooks.clone(),
            before_put,
        }
    }

    /// What moving the project to `to` would do, as the page is told.
    fn window(&self, to: &str) -> Value {
        let v = ok(read_answer(&self.cx(&|| {}), "dfp_1", Some(to)));
        self.no_path(&v);
        v
    }

    fn no_path(&self, v: &Value) {
        let root = self.run.root.parent().expect("parent");
        let root = root.display().to_string();
        assert!(!v.to_string().contains(&root), "reason: path_said {v}");
    }

    fn press(&self, to: &str, list: &Value, key: &str, before_put: &dyn Fn()) -> Said {
        let body = json!({
            "type": PROJECT_FOLDER,
            "project": "dfp_1",
            "to": to,
            "list_sha256": list,
            "idem_key": key,
        });
        let fresh = self.h.fresh_as("dfw_");
        let got = move_answer(&self.cx(before_put), (PAGE, BY), &body, fresh);
        if let Ok((_, v)) = &got {
            self.no_path(v);
        }
        got
    }

    /// The window read and agreed to.
    fn moves(&self, to: &str, key: &str) -> Value {
        let w = self.window(to);
        assert_eq!(w["can"], true, "reason: cannot {w}");
        ok(self.press(to, &w["list_sha256"], key, &|| {}))
    }

    fn owner(&self) -> Option<String> {
        let row = self.h.db.project_folder("dfp_1").expect("read");
        row.map(|r| r.owner)
    }

    fn files(&self, seat: &str, item: &str, (kind, words): (&str, &str)) {
        let key = format!("{kind}-{seat}-{item}");
        ok(self.h.seat(seat, &file(item, kind, words, &key)));
    }

    /// A task [`A`] claimed at the head of `from` now, and what it wrote there after.
    fn claimed(&self, name: &str, from: &Path) -> String {
        let item = self.h.another(name, &[A], &[B, C]);
        self.h.repo.commit(&g(from, &["rev-parse", "HEAD"]));
        self.files(A, &item, ("claim", "mine"));
        let wrote = commit(from, &format!("{name}.rs"), name);
        self.h.repo.commit(&wrote);
        item
    }

    fn handed_in(&self, name: &str, from: &Path) -> String {
        let item = self.claimed(name, from);
        self.files(A, &item, ("done", DONE_TEXT));
        item
    }

    fn passed(&self, name: &str, from: &Path) -> String {
        let item = self.handed_in(name, from);
        for s in [B, C] {
            self.files(s, &item, ("review", "fine"));
        }
        item
    }

    /// A task passed whose work is in `from`, with the mark 合回 leaves.
    fn merged(&self, name: &str, from: &Path) -> String {
        let item = self.passed(name, from);
        let head = g(from, &["rev-parse", "HEAD"]);
        let kept = crate::dev_flow_afterclean::keep_merged(&self.h.db, &item, &head, AT);
        assert_eq!(kept, Some(true), "precondition: merged");
        item
    }
}

// MOV1 what was merged goes along: said first where it is and nowhere else, moved to another
// seat's folder, and back again; the same press answered twice is one move
#[test]
fn what_is_done_goes_along_there_and_back() {
    let m = moving();
    m.merged("pear", &m.at(OWNER));
    let no = m.window(OTHER);
    assert_eq!(no["code"], "merged_elsewhere", "reason: said_elsewhere");
    assert_eq!(no["seat"], OWNER);
    m.run.live.lock().expect("live").retain(|s| s != OWNER);
    let first = m.moves(OWNER, "k1");
    assert_eq!(first["brought"], 0);
    assert_eq!(m.owner().as_deref(), Some(OWNER));
    let w = m.window(OTHER);
    assert_eq!((&w["way"], &w["merged"]), (&json!("bring"), &json!(1)));
    assert_eq!(w["commits"], 2, "reason: commits {w}");
    assert_eq!(w["of_no_task"], 1, "reason: begun_is_of_no_task {w}");
    assert_eq!(w["not_committed"], false);
    let body = &w["list_sha256"];
    let one = ok(m.press(OTHER, body, "k2", &|| {}));
    assert!(m.at(OTHER).join("pear.rs").is_file(), "reason: not_brought");
    assert_eq!(m.owner().as_deref(), Some(OTHER));
    let again = ok(m.press(OTHER, body, "k2", &|| {}));
    assert_eq!(one, again, "reason: moved_twice");
    let rows = m.h.db.folders_of("dfp_1").expect("read").len();
    assert_eq!(rows, 2, "reason: moved_twice");
    commit(&m.at(OTHER), "more.rs", "more");
    std::fs::write(m.at(OTHER).join("draft"), "x").expect("write");
    m.run.live.lock().expect("live").push(OWNER.to_owned());
    let w = m.window(OWNER);
    assert_eq!(w["not_committed"], true, "reason: not_told {w}");
    m.moves(OWNER, "k3");
    let here = |s| g(&m.at(s), &["rev-parse", "HEAD"]);
    assert_eq!(here(OWNER), here(OTHER), "reason: not_ahead");
}

// MOV2 a task handed in and not merged is ended first, each told its own way; one being written
// is let go of and claimed again from the new folder
#[test]
fn what_is_in_hand_is_ended_or_let_go_of() {
    let m = moving();
    let old = m.at(OWNER);
    m.merged("pear", &old);
    m.moves(OWNER, "k1");
    let in_review = m.handed_in("fig", &old);
    let w = m.window(OTHER);
    assert_eq!(w["code"], "work_not_merged", "reason: left_behind {w}");
    let row = |item: &str, at: &str, next: &str| {
        let one = json!({ "item": item, "next": next, "cell": at, "kind": at });
        json!([one])
    };
    assert_eq!(w["tasks"], row(&in_review, "review_other", "wait_review"));
    for s in [B, C] {
        m.files(s, &in_review, ("review", "fine"));
    }
    let passed = row(&in_review, "lookback", "merge");
    assert_eq!(m.window(OTHER)["tasks"], passed);
    let head = g(&old, &["rev-parse", "HEAD"]);
    crate::dev_flow_afterclean::keep_merged(&m.h.db, &in_review, &head, AT).expect("mark");
    // written in a copy, never in the project's folder
    let copy = m.run.root.join("copy");
    g(&old, &["clone", "-q", ".", &copy.display().to_string()]);
    commit(&copy, "early.rs", "early");
    let writing = m.claimed("plum", &copy);
    let w = m.window(OTHER);
    let want = json!([{ "item": writing, "back": false, "aside": false }]);
    assert_eq!(w["leave"], want, "reason: not_said {w}");
    ok(m.press(OTHER, &w["list_sha256"], "k2", &|| {}));
    let from = first_claim(&m.h.db, &writing).expect("read");
    assert_eq!(from, None, "reason: its_old_claim_counts");
    let done = m.h.seat(A, &file(&writing, "done", DONE_TEXT, "d9"));
    assert_eq!(code(&done).1, "no_claim", "reason: handed_in_on_it");
    // and as long as a seat with a copy off the old folder is to write it, that is said (aeb5c L4)
    let read = || ok(read_answer(&m.cx(&|| {}), "dfp_1", None));
    assert_eq!(read()["old_copies"], json!([writing]), "reason: unsaid");
    // 等你 says the same, from what aibd wrote when it opened the seat (3.3.5 r3b L4)
    let db = Ok(m.h.db.clone());
    let all = crate::dev_flow_board::waiting_answer(true, db, &m.h.store, "dfp_1");
    let all = ok(all)["waiting"].as_array().expect("list").clone();
    let off = all.iter().find(|w| w["kind"] == "copy_off_old_folder");
    let of = off.map(|w| w["item"].clone());
    assert_eq!(of, Some(json!(writing)), "reason: not_in_the_list");
}

// MOV3 a ticket filed while it moves: the work is there, the project is not moved and the person
// is told so; read again, it goes through
#[test]
fn a_list_that_changed_meanwhile_moves_nothing() {
    let m = moving();
    m.merged("pear", &m.at(OWNER));
    m.moves(OWNER, "k1");
    let late = m.h.another("late", &[A], &[B, C]);
    let w = m.window(OTHER);
    let claims = || m.files(A, &late, ("claim", "mine"));
    let got = m.press(OTHER, &w["list_sha256"], "k2", &claims);
    assert_eq!(code(&got).1, "list_changed", "reason: moved");
    let brought = got.expect("said").1["brought"].clone();
    assert_eq!(brought, true, "reason: not_told");
    assert_eq!(m.owner().as_deref(), Some(OWNER), "reason: moved");
    let stale = m.press(OTHER, &w["list_sha256"], "k3", &|| {});
    let stale = stale.expect("said").1;
    assert_eq!(stale["code"], "list_changed", "reason: an_old_list_taken");
    assert_eq!(stale["brought"], false);
    let now = m.window(OTHER);
    assert_eq!(now["commits"], 0, "reason: brought_again");
    assert_eq!(now["leave"][0]["item"], json!(late));
    m.moves(OTHER, "k4");
    assert_eq!(m.owner().as_deref(), Some(OTHER));
}

/// [`Run`], with `then` done once, at the `at`th question whether a seat is in a turn.
struct Late<'a> {
    run: &'a Run,
    then: &'a dyn Fn(),
    at: usize,
    asked: Mutex<usize>,
}

impl Seats for Late<'_> {
    fn live(&self) -> Vec<String> {
        self.run.live()
    }

    fn in_turn(&self, seat: &str) -> bool {
        let n = {
            let mut asked = self.asked.lock().expect("asked");
            *asked += 1;
            *asked
        };
        if n == self.at {
            (self.then)();
        }
        self.run.in_turn(seat)
    }

    fn kept_in(&self) -> PathBuf {
        self.run.kept_in()
    }
}

// MOV9 (afb95 N4 on 647360b20) a task claimed after the list was agreed to and before the folders
// are held: nothing is brought and nothing moves
#[test]
fn what_changes_before_the_folders_are_held_brings_nothing() {
    let m = moving();
    m.merged("pear", &m.at(OWNER));
    m.moves(OWNER, "k1");
    let late = m.h.another("late", &[A], &[B, C]);
    let claims = || m.files(A, &late, ("claim", "mine"));
    let seats = |at: usize| Late {
        run: &m.run,
        then: &claims,
        at,
        asked: Mutex::new(0),
    };
    let nothing = || {};
    // the questions one reading of the list asks
    let one = seats(0);
    let mut cx = m.cx(&nothing);
    cx.seats = &one;
    let w = ok(read_answer(&cx, "dfp_1", Some(OTHER)));
    let asked = *one.asked.lock().expect("asked");
    assert!(asked > 0, "precondition: asked");
    let two = seats(asked + 1);
    let mut cx = m.cx(&nothing);
    cx.seats = &two;
    let body = json!({
        "type": PROJECT_FOLDER,
        "project": "dfp_1",
        "to": OTHER,
        "list_sha256": w["list_sha256"],
        "idem_key": "k2",
    });
    let got = move_answer(&cx, (PAGE, BY), &body, m.h.fresh_as("dfw_"));
    assert_eq!(code(&got).1, "list_changed", "reason: not_asked_again");
    assert_eq!(got.expect("said").1["brought"], false, "reason: brought");
    assert!(!m.at(OTHER).join("pear.rs").exists(), "reason: in_it");
    assert_eq!(m.owner().as_deref(), Some(OWNER), "reason: moved");
}

// MOV4 nobody who works in either folder is in a turn, one who shares it too
#[test]
fn a_seat_in_a_turn_in_either_folder_holds_it() {
    let m = moving();
    m.h.project();
    m.moves(OWNER, "k1");
    let sha = m.window(OTHER)["list_sha256"].clone();
    for s in [OWNER, GUEST, OTHER] {
        *m.run.turn.lock().expect("turn") = Some(s.to_owned());
        let w = m.window(OTHER);
        assert_eq!(w["code"], "author_busy", "reason: not_asked {s}");
        assert_eq!(w["seat"], s);
        let got = m.press(OTHER, &sha, &format!("t-{s}"), &|| {});
        assert_eq!(code(&got).1, "author_busy");
    }
    assert_eq!(m.owner().as_deref(), Some(OWNER));
}

// MOV5 with nothing merged it moves though its folder is gone, and says so; with work merged
// there it does not, and settings in that work stop it
#[test]
fn only_a_project_with_nothing_done_leaves_its_folder_behind() {
    let m = moving();
    m.h.project();
    m.moves(OWNER, "k1");
    commit(&m.at(OWNER), "CLAUDE.md", "do this");
    let w = m.window(OTHER);
    let got = (w["way"].clone(), w["why"].clone());
    let want = (json!("behind"), json!("settings_touched"));
    assert_eq!(got, want, "reason: held {w}");
    m.merged("pear", &m.at(OWNER));
    let w = m.window(OTHER);
    assert_eq!(w["code"], "settings_touched", "reason: brought {w}");
    assert_eq!(w["files"], json!(["CLAUDE.md"]));
    std::fs::remove_dir_all(m.at(OWNER)).expect("gone");
    let w = m.window(OTHER);
    assert_eq!(w["code"], "old_folder_unread", "reason: left_behind {w}");

    let m = moving();
    m.h.project();
    m.moves(OWNER, "k1");
    std::fs::remove_dir_all(m.at(OWNER)).expect("gone");
    let w = m.window(OTHER);
    assert_eq!(w["why"], "old_folder_unread", "reason: held {w}");
    ok(m.press(OTHER, &w["list_sha256"], "k2", &|| {}));
    assert_eq!(m.owner().as_deref(), Some(OTHER));
}

// MOV6 the first folder said leaves what came off it as it is, and what came off another's is
// ended first
#[test]
fn the_first_folder_said_keeps_what_came_off_it() {
    let m = moving();
    let item = m.handed_in("pear", &m.at(OWNER));
    let w = m.window(OTHER);
    assert_eq!(w["code"], "work_not_merged", "reason: off_another {w}");
    assert_eq!(w["tasks"][0]["item"], json!(item));
    let w = m.window(OWNER);
    assert_eq!(w["can"], true, "reason: off_this_one {w}");
    assert_eq!(w["leave"], json!([]));
    let writing = m.claimed("fig", &m.at(OWNER));
    let before = first_claim(&m.h.db, &writing).expect("read");
    m.moves(OWNER, "k1");
    let after = first_claim(&m.h.db, &writing).expect("read");
    assert!(after.is_some() && after == before, "reason: claimed_again");

    // one being written off another folder is let go of, and it is said before (aeb5c M2)
    let m = moving();
    let here = m.handed_in("plum", &m.at(OWNER));
    let off = m.claimed("lime", &m.at(OTHER));
    let w = m.window(OWNER);
    let want = json!([{ "item": off, "back": false, "aside": false }]);
    assert_eq!(w["leave"], want, "reason: let_go_unsaid {w}");
    assert_eq!(m.moves(OWNER, "k1")["let_go"], 1, "reason: count");
    let counts = |i: &str| first_claim(&m.h.db, i).expect("read").is_some();
    assert!(counts(&here) && !counts(&off), "reason: which");
}

// MOV7 a seat is taken by what aibd wrote of it: one that stopped, one that shares another's
// folder, one with no such folder is no choice
#[test]
fn only_a_running_seats_own_folder_is_a_choice() {
    let m = moving();
    m.h.project();
    let read = || ok(read_answer(&m.cx(&|| {}), "dfp_1", None));
    assert_eq!(read()["choices"], json!([OWNER, OTHER]), "reason: choices");
    assert_eq!(read()["owner"], Value::Null);
    for s in [GUEST, "seat_fffff6666"] {
        let w = m.window(s);
        assert_eq!(w["code"], "folder_not_usable", "reason: taken {s}");
    }
    m.moves(OWNER, "k1");
    m.run.live.lock().expect("live").retain(|s| s != OWNER);
    let v = read();
    m.no_path(&v);
    let mut want = json!({ "seat": OWNER, "name": OWNER, "runs": false, "there": true });
    want["archived"] = json!(false);
    assert_eq!(v["owner"], want, "reason: not_told_it_stopped");
    assert_eq!(v["choices"], json!([OTHER]));
    let gone = read_answer(&m.cx(&|| {}), "dfp_none", None);
    assert_eq!(code(&gone), (StatusCode::NOT_FOUND, "not_found".to_owned()));
}

// MOV8 the act is the built-in page's, listed where every act and read is
#[test]
fn moving_a_project_is_the_persons() {
    assert!(ACTS.contains(&PROJECT_FOLDER));
    assert!(READS.contains(&crate::guard::DEV_FLOW_PROJECT_FOLDER));
    assert!(crate::seat_input::PAGE_ACTS.contains(&PROJECT_FOLDER));
    assert!(crate::dev_flow_read::THE_PERSONS.contains(&PROJECT_FOLDER));
}
