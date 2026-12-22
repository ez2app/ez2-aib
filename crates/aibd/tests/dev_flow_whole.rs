//! AI Dev Flow walked whole: from the first word of a talk to 完成, three times, with stand-ins
//! for the AIs (`src/bin/aibd-fake-flow-ai.rs`) that move only when a letter of aibd's reaches them.
//!
//! What is real here: aibd with its routes, its judgement, its letters and its git; each AI is a
//! program of its own that aibd started, with a token of its own, and works through aibd's tool
//! server. Nothing is put into a database by this file. The person here does what
//! `GET …/next` says and nothing else, each by the act the page's own button sends.
//!
//! 1. the second reviewer does not open at the first press, and is opened after;
//! 2. another collects than the talk was opened with, both reviewers open at once, and one of
//!    two tasks needs the other's work;
//! 3. the first reviewer does not open at the first press; the writer is stopped at work, then
//!    the plugin is switched off and on.
//!
//! Then a fourth as far as its team, to switch the plugin off while the team is opened.
//!
//! What is not: the AIs' wits (what they write is fixed), the person's finger (this process
//! answers yes by [`aibd::owner_ok::set_presence`], which only a test calls), the page itself
//! (`apps/web/test/r40-flow-live.test.cjs`) and a sandbox (a stand-in starts without one).
#![cfg(unix)]
#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep / timeout

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::Daemon;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Nothing pressed and nothing new said for this long: nobody is coming.
const STILL: Duration = Duration::from_secs(30);

/// Says yes to every window: the person's finger, in this test process only.
struct Yes;

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        Ok(())
    }
}

struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

/// The person at the built-in page: reads what the page reads, sends what its buttons send.
struct Person {
    d: Daemon,
    cred: String,
    logs: PathBuf,
    keys: std::cell::Cell<u32>,
    /// Why an AI had to be asked again by hand, each time: letters that did not come.
    by_hand: std::cell::RefCell<Vec<String>>,
}

/// One project as it is walked.
struct Walk {
    /// The first words said in its talk.
    says: &'static str,
    /// Who of the plan does not open at the first 「同意,開始做」 (`who` of `…/team`'s
    /// `opened`): `next` has to say that one is missing, and the button to open that one.
    misses: Option<&'static str>,
    /// The one that collects stops before a word is said, and another is let in to collect.
    hands_over: bool,
    /// Its writer is stopped while it works, and then the plugin is switched off and on.
    broken_off: bool,
}

impl Person {
    async fn get(&self, path: &str) -> Value {
        let r = self.d.call("GET", path, Some(&self.cred), None).await;
        assert_eq!(r.code, 200, "GET {path}: {}", r.body);
        r.json
    }

    async fn sent(&self, body: &Value) -> harness::Reply {
        let b = body.to_string();
        self.d
            .call("POST", "/api/v1/act", Some(&self.cred), Some(&b))
            .await
    }

    /// One press: with a key of its own, and where aibd asks for the finger, the same again with
    /// the ticket it was given.
    async fn act(&self, mut body: Value) -> Value {
        self.keys.set(self.keys.get() + 1);
        // the plugin's switch takes no key; a place of the team is opened with aibd's own
        if body["type"] != "plugin_set" && body["idem_key"].is_null() {
            body["idem_key"] = json!(format!("person-{}", self.keys.get()));
        }
        let mut r = self.sent(&body).await;
        if r.code == 202 {
            body["ticket"] = r.json["ticket"].clone();
            let until = Instant::now() + Duration::from_secs(10);
            while Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(100)).await;
                r = self.sent(&body).await;
                if r.code != 202 && r.code != 409 {
                    break;
                }
            }
        }
        assert!(
            (200..300).contains(&r.code),
            "{body}: {} {}",
            r.code,
            r.body
        );
        r.json
    }

    /// What `next` asks for, done as the page's own button does it. `false`: nothing to press
    /// now, somebody is at work.
    async fn follow(&self, project: &str, next: &Value, w: &Walk) -> bool {
        let flow = |rest: &str| format!("/api/v1/dev-flow/projects/{project}{rest}");
        match next["kind"].as_str().unwrap() {
            "invite" => {
                let lead = self.open_seat("w0rker", json!({})).await;
                self.act(json!({"type": "dev_flow_talk_open", "project": project,
                                "members": [&lead], "lang": "zh-TW"}))
                    .await;
                let talk = self.get(&flow("/talk")).await;
                if w.hands_over {
                    self.stop(&json!(lead)).await;
                }
                self.act(
                    json!({"type": "thread_send", "thread_id": talk["talk"]["thread_id"],
                                "body": w.says, "to": "all"}),
                )
                .await;
                if w.hands_over {
                    let other = self.open_seat("w0rker", json!({})).await;
                    let set = json!({"type": "dev_flow_collector_set", "project": project,
                                     "seat": other, "join": true, "lang": "zh-TW"});
                    self.act(set).await;
                }
            }
            "make_draft" => {
                self.act(json!({"type": "dev_flow_draft_make", "project": project}))
                    .await;
            }
            "confirm_draft" => {
                let talk = self.get(&flow("/talk")).await;
                let d = talk["drafts"].as_array().unwrap().iter();
                let d = d.max_by_key(|d| d["version"].as_i64()).unwrap();
                self.act(json!({"type": "dev_flow_draft_confirm", "project": project,
                                "version": d["version"], "sha256": d["sha256"]}))
                    .await;
            }
            "confirm_tests" => {
                let items = self.get(&flow("/breakdown")).await;
                let mut it = items["items"].as_array().unwrap().iter();
                let it = it.find(|i| i["id"] == next["item"]).unwrap();
                self.act(
                    json!({"type": "dev_flow_how_to_test_confirm", "item": it["id"],
                                "sha256": it["tests_sha256"]}),
                )
                .await;
            }
            "make_team" => {
                let t = self.get(&flow("/team")).await;
                let minors: Vec<&Value> = (t["minors"].as_array().unwrap().iter())
                    .filter(|m| m["deferred"] != true)
                    .map(|m| &m["id"])
                    .collect();
                let review = |name: &str, persona: &str| json!({"name": name, "brand": "claude", "role": "reviewer", "persona": persona});
                self.act(json!({"type": "dev_flow_team_edit", "project": project,
                    "breakdown_version": t["breakdown_version"],
                    "seats": [{"name": "寫", "brand": "claude", "role": "author",
                               "persona": "w0rker", "minors": minors}],
                    "reviewer": review("審一", "r1even"),
                    "reviewer2": review("審二", "strict"),
                    "adds": {"roles": [], "personas": [], "brains": []}}))
                    .await;
            }
            "agree_team" => return self.agree(project, w.misses).await,
            // the card of the second reviewer: one more is opened and given what lacks one
            // the same button again: it opens the ones that are not
            "reviewers" => return self.agree(project, None).await,
            "merge_left" => {
                self.act(json!({"type": "dev_flow_merge_back", "item": next["item"]}))
                    .await;
            }
            "seat_off" => {
                self.act(json!({"type": "seat_restart", "seat_id": next["seat"]}))
                    .await;
            }
            "ask_breaker" => {
                self.by_hand.borrow_mut().push("ask_breaker".to_owned());
                self.act(json!({"type": "dev_flow_breakdown_ask", "project": project}))
                    .await;
            }
            "for_you" => return self.waiting(project).await,
            _ => return false,
        }
        true
    }

    /// The seat whose folder `project` is worked in; not chosen yet, that of the one it was
    /// talked over with is.
    async fn whose_folder(&self, project: &str) -> String {
        let flow = |rest: &str| format!("/api/v1/dev-flow/projects/{project}{rest}");
        let folder = self.get(&flow("/folder")).await;
        if let Some(owner) = folder["owner"]["seat"].as_str() {
            return owner.to_owned();
        }
        let talk = self.get(&flow("/talk")).await;
        let lead = talk["talk"]["collector"].as_str().unwrap().to_owned();
        let to = lead.strip_prefix("seat:").unwrap();
        let choices = folder["choices"].as_array().unwrap();
        assert!(choices.contains(&json!(to)), "{folder}");
        let v = self.get(&flow(&format!("/folder?to={to}"))).await;
        self.act(
            json!({"type": "dev_flow_project_folder", "project": project, "to": to,
                        "list_sha256": v["list_sha256"]}),
        )
        .await;
        to.to_owned()
    }

    /// 「同意,開始做」, and again 「補開還沒開的」: AIB opens everyone of the plan that is not and
    /// gives each what it lacks. `misses`: a press that opened all but that one.
    /// `false`: nobody was missing, the button does nothing.
    async fn agree(&self, project: &str, misses: Option<&str>) -> bool {
        let flow = |rest: &str| format!("/api/v1/dev-flow/projects/{project}{rest}");
        let owner = self.whose_folder(project).await;
        let team = self.get(&flow("/team")).await;
        let Some(misses) = misses else {
            // the page's one press: AIB opens each that is missing and gives it its tasks
            let press = json!({"type": "dev_flow_team_open", "project": project,
                               "version": team["team"]["version"]});
            let r = self.sent(&press).await.json;
            let rows = r["done"].as_array().unwrap_or_else(|| panic!("{r}"));
            let all = |r: &Value| r["left"] == 0 && r["code"].is_null();
            assert!(rows.iter().all(all), "not all of them: {r}");
            let again = self.sent(&press).await.json;
            assert_eq!(again["done"], json!([]), "opened twice: {again}");
            return !rows.is_empty();
        };
        // that press broken off half way: all but one are there
        let plan = &team["team"]["plan"];
        let mut pressed = false;
        for o in team["opened"].as_array().unwrap() {
            let who = o["who"].as_str().unwrap();
            let writer = who.parse::<usize>().ok();
            let (one, role, mut body) = match writer {
                Some(n) => {
                    let body = json!({"with_seat": owner, "own_tree": true});
                    (&plan["seats"][n], "write", body)
                }
                None => (&plan[who], "review", json!({})),
            };
            let left = o["left"].as_array().unwrap();
            if misses == who || !o["seat"].is_null() && left.is_empty() {
                continue;
            }
            pressed = true;
            body["idem_key"] = o["key"].clone();
            let seat = match o["seat"].as_str() {
                Some(s) => s.to_owned(),
                None => self.open_seat(one["persona"].as_str().unwrap(), body).await,
            };
            for t in left {
                self.act(
                    json!({"type": "dev_flow_item_assign", "item": t, "role": role, "seat": seat}),
                )
                .await;
            }
        }
        pressed
    }

    /// The program of `seat` ended, as 關閉本席 ends it.
    async fn stop(&self, seat: &Value) {
        let all = self.get("/api/v1/sessions").await;
        let mut on = all["sessions"].as_array().unwrap().iter();
        let on = on.find(|s| s["seat_id"] == *seat).unwrap();
        let stop = format!("/api/v1/sessions/{}", on["id"].as_str().unwrap());
        let r = self.d.call("DELETE", &stop, None, None).await;
        assert!((200..300).contains(&r.code), "{} {}", r.code, r.body);
    }

    /// A Claude of `persona`'s that works, opened as the page opens it.
    async fn open_seat(&self, persona: &str, mut body: Value) -> String {
        body["type"] = json!("seat_open");
        body["provider"] = json!("claude");
        body["mode"] = json!("work");
        body["persona_uid"] = json!(persona);
        let o = self.act(body).await;
        o["seat"]["seat_id"].as_str().unwrap().to_owned()
    }

    /// What waits for the person once work began: the first thing on the list that has a button.
    async fn waiting(&self, project: &str) -> bool {
        let v = self
            .get(&format!("/api/v1/dev-flow/projects/{project}/waiting"))
            .await;
        for w in v["waiting"].as_array().unwrap() {
            match w["kind"].as_str().unwrap() {
                "merge" => {
                    self.act(json!({"type": "dev_flow_merge_back", "item": w["item"]}))
                        .await;
                }
                "accept" => {
                    self.act(json!({"type": "dev_flow_accept", "item": w["item"],
                                    "verdict": "ok", "cell": "minor_accept"}))
                        .await;
                }
                "not_told" => {
                    let why = w["why"].as_str().unwrap_or("not_told");
                    self.by_hand.borrow_mut().push(why.to_owned());
                    self.act(json!({"type": "dev_flow_call_again", "seat": w["seat"]}))
                        .await;
                }
                _ => continue,
            }
            return true; // one thing, then what waits is read again
        }
        false
    }

    /// The file the stand-ins stay at work by.
    fn hold(&self) -> PathBuf {
        self.logs.parent().unwrap().join("hold")
    }

    /// How often a writer said it is at work and waits.
    fn holds(&self) -> usize {
        self.said()
            .lines()
            .filter(|l| l.starts_with("HOLDS"))
            .count()
    }

    fn letters(&self) -> usize {
        self.said().lines().filter(|l| l.starts_with("GOT")).count()
    }

    /// While the writer is at work: it is stopped, and `next` has it started again; then the
    /// plugin is switched off, its work is handed in to nobody, and it is switched on.
    async fn break_off(&self, project: &str, w: &Walk) -> Vec<String> {
        let at = format!("/api/v1/dev-flow/projects/{project}");
        let tree = self.get(&format!("{at}/breakdown")).await;
        let mut task = tree["items"].as_array().unwrap().iter();
        let task = task.find(|i| i["layer"] == "task").unwrap();
        let task = task["id"].as_str().unwrap();
        let item = self.get(&format!("/api/v1/dev-flow/items/{task}")).await;
        let writer = item["roles"]["write"][0].clone();
        self.stop(&writer).await;

        let end = Instant::now() + STILL;
        let next = loop {
            let next = self.get(&format!("{at}/next")).await["next"].clone();
            if next["kind"] == "seat_off" {
                break next;
            }
            assert!(Instant::now() < end, "it stopped, and {next}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        };
        assert_eq!(next["seat"], writer, "{next}");
        self.follow(project, &next, w).await;
        let end = Instant::now() + STILL;
        while self.holds() < 2 {
            assert!(Instant::now() < end, "it did not go on\n{}", self.said());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        let switch = |on: bool| json!({"type": "plugin_set", "name": "ai-dev-flow", "on": on});
        self.act(switch(false)).await;
        let before = self.letters();
        std::fs::remove_file(self.hold()).unwrap();
        tokio::time::sleep(Duration::from_secs(2)).await;
        let next = format!("{at}/next");
        let r = self.d.call("GET", &next, Some(&self.cred), None).await;
        let code = r.json["code"].as_str();
        assert_eq!((r.code, code), (409, Some("plugin_off")), "{}", r.body);
        let log = self.said();
        assert_eq!(self.letters(), before, "a letter went with it off\n{log}");
        self.act(switch(true)).await;
        vec!["seat_off".to_owned(), "off and on".to_owned()]
    }

    /// A project up to 「同意,開始做」, and the plugin switched off once the first of its team is
    /// open: nobody more is opened, and it is said of each; switched on and pressed again, the
    /// ones missing are opened and the one there is not opened twice.
    async fn off_while_a_team_is_opened(&self, data: &Path, w: &Walk) {
        let made = json!({"type": "dev_flow_project_create", "name": "開到一半關掉外掛"});
        let made = self.act(made).await;
        let id = made["project"]["id"].as_str().unwrap().to_owned();
        let at = format!("/api/v1/dev-flow/projects/{id}");
        let end = Instant::now() + STILL;
        loop {
            let next = self.get(&format!("{at}/next")).await["next"].clone();
            if next["kind"] == "agree_team" {
                break;
            }
            assert!(Instant::now() < end, "stands still at {next}");
            if !self.follow(&id, &next, w).await {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        self.whose_folder(&id).await;
        let version = self.get(&format!("{at}/team")).await["team"]["version"].clone();
        let press = json!({"type": "dev_flow_team_open", "project": id, "version": version});
        let switch = |on: bool| json!({"type": "plugin_set", "name": "ai-dev-flow", "on": on});
        let open = |v: &Value| v["seats"].as_array().unwrap().len();
        let before = open(&self.get("/api/v1/seats").await);
        let logs = || std::fs::read_dir(&self.logs).unwrap().count();
        let began = logs();
        let own = std::env::var("EZ2_AIB_HOME").ok();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let home = aib_plugin::home(own.as_deref(), home.as_deref()).unwrap();

        // The file of the flow is held, so that the first one, open, is not given its task yet:
        // the switch is off before a second one could be opened, however slow this machine is.
        // `plugin_set` writes there too, after the switch: the switch alone is moved first, the
        // file let go, and then the act is sent.
        let held = rusqlite::Connection::open(data.join(aib_store::flow::FLOW_FILE)).unwrap();
        held.execute_batch("BEGIN IMMEDIATE").unwrap();
        let off = async {
            let end = Instant::now() + Duration::from_secs(4);
            while logs() == began {
                assert!(Instant::now() < end, "nobody was opened");
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let file = aib_plugin::switches_file(&home);
            aib_plugin::set_switch(&file, "ai-dev-flow", false).unwrap();
            held.execute_batch("ROLLBACK").unwrap();
            self.act(switch(false)).await;
        };
        let (r, ()) = tokio::join!(self.sent(&press), off);
        assert_eq!(r.code, 200, "{}", r.body);
        let who = |v: &Value| v["who"].as_str().unwrap().to_owned();
        let rows = r.json["done"].as_array().unwrap().clone();
        let all: Vec<String> = rows.iter().map(who).collect();
        assert_eq!(all, ["0", "reviewer", "reviewer2"], "{}", r.body);
        assert_eq!(rows[0]["opened"], true, "{}", r.body);
        for x in &rows[1..] {
            let of = (&x["opened"], &x["code"]);
            assert_eq!(of, (&json!(false), &json!("plugin_off")), "{}", r.body);
        }
        let now = open(&self.get("/api/v1/seats").await);
        assert_eq!(now, before + 1, "somebody was opened with it off");

        self.act(switch(true)).await;
        let r = self.sent(&press).await;
        let rows = r.json["done"]
            .as_array()
            .unwrap_or_else(|| panic!("{}", r.body));
        for x in rows {
            assert_eq!(x["opened"], who(x) != "0", "{}", r.body);
            assert_eq!(x["left"], 0, "{}", r.body);
        }
        let now = open(&self.get("/api/v1/seats").await);
        assert_eq!(now, before + 3, "not the two missing: {}", r.body);
    }

    /// `w` from nothing to 完成; the kinds `next` said on the way.
    async fn walk(&self, name: &str, w: &Walk) -> (String, Vec<String>) {
        let made = json!({"type": "dev_flow_project_create", "name": name});
        let made = self.act(made).await;
        let id = made["project"]["id"].as_str().unwrap().to_owned();
        let at = format!("/api/v1/dev-flow/projects/{id}");
        let mut kinds: Vec<String> = Vec::new();
        let mut since = Instant::now();
        if w.broken_off {
            std::fs::write(self.hold(), "").unwrap();
        }
        let mut broken = !w.broken_off;
        loop {
            if !broken && self.holds() > 0 {
                broken = true;
                kinds.extend(self.break_off(&id, w).await);
                since = Instant::now();
            }
            let next = self.get(&format!("{at}/next")).await["next"].clone();
            let kind = next["kind"].as_str().unwrap().to_owned();
            if kinds.last() != Some(&kind) {
                kinds.push(kind.clone());
                since = Instant::now();
            }
            if kind == "done" {
                return (id, kinds);
            }
            // pressing the same again and again is standing still too, and so is going round: asked,
            // answered with nothing, asked again (a project that gets there says under 20)
            if !self.follow(&id, &next, w).await {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            assert!(
                since.elapsed() < STILL && kinds.len() < 60,
                "stands still at {next} after {kinds:?}\n{}\n{}",
                self.get(&format!("{at}/waiting")).await,
                self.said()
            );
        }
    }

    /// What 完成 has to mean: each task passed by two who are not its writer, and each file of
    /// `files` in the project's own folder.
    async fn whole(&self, project: &str, root: &Path, files: &[&str]) {
        let at = format!("/api/v1/dev-flow/projects/{project}");
        let tree = self.get(&format!("{at}/breakdown")).await;
        let tasks = tree["items"].as_array().unwrap().iter();
        let tasks: Vec<&Value> = tasks.filter(|i| i["layer"] == "task").collect();
        assert_eq!(tasks.len(), files.len(), "{tree}");
        for t in &tasks {
            let id = t["id"].as_str().unwrap();
            let item = self.get(&format!("/api/v1/dev-flow/items/{id}")).await;
            let r = &item["review"];
            assert_eq!(r["lit"], true, "not passed by two: {r}");
            // the two of the plan, not the same one twice
            let mut by = Vec::new();
            for s in r["passed"].as_array().unwrap() {
                let seats = self.get("/api/v1/seats").await;
                let mut one = seats["seats"].as_array().unwrap().iter();
                let one = one.find(|x| x["seat_id"] == *s).unwrap();
                by.push(one["persona"]["uid"].as_str().unwrap().to_owned());
            }
            by.sort();
            assert_eq!(by, ["r1even", "strict"], "reviewed by others than planned");
        }
        let folder = self.get(&format!("{at}/folder")).await;
        assert_eq!(folder["merged"], tasks.len(), "work left behind: {folder}");
        let owner = folder["owner"]["seat"].as_str().unwrap();
        for name in files {
            let all = found(root, name);
            let there = |f: &PathBuf| f.parent().is_some_and(|d| d.ends_with(owner));
            assert!(all.iter().any(there), "{name} is only in {all:?}");
        }
    }

    fn said(&self) -> String {
        let mut all = String::new();
        for f in std::fs::read_dir(&self.logs).unwrap().flatten() {
            all += &format!("\n== {:?}\n", f.file_name());
            all += &std::fs::read_to_string(f.path()).unwrap();
        }
        all
    }
}

fn stand_in(root: &Path) -> (PathBuf, PathBuf) {
    let bin = root.join("ai");
    std::fs::create_dir_all(bin.join("flow-ai")).unwrap();
    let exe = bin.join(if cfg!(windows) {
        "claude.exe"
    } else {
        "claude"
    });
    std::fs::copy(env!("CARGO_BIN_EXE_aibd-fake-flow-ai"), &exe).unwrap();
    std::fs::write(bin.join("aibd-program"), env!("CARGO_BIN_EXE_aibd")).unwrap();
    (exe, bin.join("flow-ai"))
}

/// Every file of that name under `dir`.
fn found(dir: &Path, name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => out.extend(found(&e.path(), name)),
            Ok(_) if e.file_name() == name => out.push(e.path()),
            _ => {}
        }
    }
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_walked_from_the_first_word_to_done_and_nobody_is_called_by_hand() {
    std::env::set_var("AIBD_SEAT_INPUT_DGRS", "1");
    aibd::owner_ok::set_presence(Arc::new(Yes), Arc::new(Open));
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let (exe, logs) = stand_in(&root);
    harness::claude_is(&exe);
    let d = Daemon::start_max(&root, 16).await;
    let cards: serde_json::Map<String, Value> = [
        ("w0rker", "工程師"),
        ("r1even", "審查甲"),
        ("strict", "審查乙"),
    ]
    .into_iter()
    .map(|(u, n)| {
        (
            u.to_owned(),
            json!({"uid": u, "display_name": n, "persona_sha": "c".repeat(64)}),
        )
    })
    .collect();
    let doc = json!({"schema_version": "aib-cards/v2", "cards": cards});
    std::fs::write(root.join("cards.json"), doc.to_string()).unwrap();
    let cred = d.page(true).await;
    let p = Person {
        d,
        cred,
        logs,
        keys: std::cell::Cell::new(0),
        by_hand: std::cell::RefCell::default(),
    };

    p.act(json!({"type": "plugin_set", "name": "ai-dev-flow", "on": true}))
        .await;
    let one = Walk {
        says: "要一個 add.mjs,add(a, b) 回傳兩數相加",
        misses: Some("reviewer2"),
        hands_over: false,
        broken_off: false,
    };
    let two = Walk {
        says: "要一個 add.mjs,再一個 sum.mjs 用它把一串數字加起來",
        misses: None,
        hands_over: true,
        broken_off: false,
    };
    let three = Walk {
        says: "再要一個 add.mjs,做到一半會被打斷",
        misses: Some("reviewer"),
        hands_over: false,
        broken_off: true,
    };
    let (id, kinds) = p.walk("兩數相加", &one).await;
    println!("{kinds:?}");
    let said = |k: &str| kinds.iter().any(|x| x == k);
    assert!(said("reviewers"), "a missing reviewer unsaid: {kinds:?}");
    p.whole(&id, &root, &["add.mjs"]).await;

    let (id, kinds) = p.walk("一串數字相加", &two).await;
    println!("{kinds:?}");
    let said = |k: &str| kinds.iter().any(|x| x == k);
    assert!(!said("reviewers"), "two were opened: {kinds:?}");
    p.whole(&id, &root, &["add.mjs", "sum.mjs"]).await;

    let (id, kinds) = p.walk("做到一半被打斷", &three).await;
    println!("{kinds:?}");
    p.whole(&id, &root, &["add.mjs"]).await;

    let log = p.said();
    // what lay there while the plugin was off is not made up for by itself: one press, said why
    // (`dev_flow_desk::HELD_WAS_OFF`). Nothing else is asked again by hand.
    assert_eq!(
        *p.by_hand.borrow(),
        ["was_off"],
        "asked again by hand\n{log}"
    );
    // in each project a way of working was sent back, by whoever answered first
    let back = r#"\"verdict\":\"fail\""#;
    assert!(
        log.matches(back).count() >= 3,
        "nothing was sent back\n{log}"
    );
    let kept = |l: &&str| l.starts_with("NO ") || l.contains("this seat ");
    let kept: Vec<&str> = log.lines().filter(kept).collect();
    assert!(kept.is_empty(), "a tool or a letter was missing: {kept:?}");

    let four = Walk {
        says: "再要一個 add.mjs,開人開到一半外掛被關掉",
        misses: None,
        hands_over: false,
        broken_off: false,
    };
    let data = harness::data_path(&root);
    p.off_while_a_team_is_opened(&data, &four).await;
}
