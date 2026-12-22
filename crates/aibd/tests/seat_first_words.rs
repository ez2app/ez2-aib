#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the test polls the fake provider's log on a plain sleep
#![cfg(unix)]

//! What each brand's program is really given, from the open to the person's words and again after
//! 重開: aibd's rules (what the seat may do), then the persona card, each time a conversation
//! begins, and once. End to end on the fake provider, which writes down what it was given: no
//! account and no usage. Every brand is looked at before the test fails, so the failure names
//! each brand that is wrong.
//!
//! PENDING SECURITY REVIEW (R17): the card's text goes to three more brands (crate::seat_pack).
//! A copilot seat is refused off macOS, so it is looked at there only.

#[path = "support/seat_input_harness.rs"]
mod harness;
use harness::{read_log, seat_dir, Daemon};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const BODY: &str =
    "\n你是「網站企劃」。\n\n## 職責\n把需求整理成頁面。\n\n## 紅線\n- 價格不自己編。\n";

/// The persona's card in a vault of its own, with the attributes a real card has on top, and the
/// cards file that names it.
fn card(root: &Path) {
    use sha2::Digest;
    let mut cards = serde_json::Map::new();
    // the second has attributes and not a word
    for (uid, body) in [("un0eba", BODY), ("un0ebb", "\n")] {
        let text =
            format!("---\nuid: {uid}\nname: \"網站企劃\"\nmodel: auto\ntools: []\n---\n{body}");
        let at = root.join("vault").join("lib").join(uid);
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join("角色.md"), &text).unwrap();
        let sha: String = sha2::Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let one = json!({"uid": uid, "display_name": "網站企劃", "persona_sha": sha,
                         "card_path_rel": format!("lib/{uid}/角色.md")});
        cards.insert(uid.into(), one);
    }
    let doc = json!({
        "schema_version": "aib-cards/v2",
        "source": {"vault_root": root.join("vault").to_str().unwrap()},
        "cards": cards,
    });
    std::fs::write(root.join("cards.json"), doc.to_string()).unwrap();
}

/// A home signed in to every brand (nothing in the files), and nothing of copilot's in the
/// environment.
fn home(root: &Path) -> PathBuf {
    let user = root.join("user");
    for (d, f, text) in [
        (".claude", ".credentials.json", "{}"),
        (".codex", "auth.json", "{}"),
        (
            ".copilot",
            "config.json",
            r#"{"loggedInUsers":[{"host":"https://github.com","login":"octo-cat"}]}"#,
        ),
    ] {
        std::fs::create_dir_all(user.join(d)).unwrap();
        std::fs::write(user.join(d).join(f), text).unwrap();
    }
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };
    let pin = user
        .join("Library/Caches/copilot/pkg")
        .join(format!("darwin-{arch}"))
        .join(aib_seatopen::COPILOT_PINNED);
    std::fs::create_dir_all(pin).unwrap();
    let names: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
    for k in names {
        if ["COPILOT_", "XDG_", "GH_", "GITHUB_", "CODEX_", "CLAUDE_"]
            .iter()
            .any(|p| k.starts_with(p))
        {
            std::env::remove_var(k);
        }
    }
    std::env::set_var("HOME", &user);
    user
}

/// One turn as the program was given it: the words that hold its rules (the system prompt, the
/// developer instructions; none for a brand that has neither) and its message.
#[derive(Debug, Clone)]
struct Given {
    rules: Option<String>,
    message: String,
}

fn json_lines(at: &Path) -> Vec<Value> {
    std::fs::read_to_string(at)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// Every message the seat's programs were given so far, oldest first, each with the rules its
/// program was started with; and every argument they were started with.
fn given(brand: &str, cwd: &Path, user: &Path) -> (Vec<Given>, String) {
    let args_log = std::fs::read_to_string(cwd.join("fake-provider-args.log")).unwrap_or_default();
    match brand {
        "claude" => {
            let starts: std::collections::HashMap<&str, Vec<String>> = args_log
                .lines()
                .filter_map(|l| l.split_once(' '))
                .map(|(pid, a)| (pid, serde_json::from_str(a).unwrap()))
                .collect();
            let of = |pid: &str| {
                let a = &starts[pid];
                let i = a.iter().position(|w| w == "--append-system-prompt-file")?;
                std::fs::read_to_string(&a[i + 1]).ok()
            };
            let got = read_log(cwd)
                .iter()
                .filter_map(|(pid, l)| {
                    let v: Value = serde_json::from_slice(l).ok()?;
                    let text = v["message"]["content"][0]["text"].as_str()?;
                    Some(Given {
                        rules: of(pid),
                        message: text.to_owned(),
                    })
                })
                .collect();
            (got, args_log)
        }
        "codex" => {
            let (mut rules, mut got) = (None, Vec::new());
            for (_, l) in read_log(cwd) {
                let v: Value = serde_json::from_slice(&l).unwrap_or_default();
                match v["method"].as_str() {
                    Some("thread/start") => {
                        rules = v["params"]["developerInstructions"]
                            .as_str()
                            .map(str::to_owned);
                    }
                    Some("turn/start") => got.push(Given {
                        rules: rules.clone(),
                        message: v["params"]["input"][0]["text"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                    }),
                    _ => {}
                }
            }
            (got, args_log)
        }
        _ => {
            // agy is not given the seat's folder: the fake writes its turns in its HOME
            let turns = json_lines(&if brand == "agy" {
                user.join("fake-agy-turns.log")
            } else {
                cwd.join("fake-turns.log")
            });
            let args = turns.iter().map(|v| v["args"].to_string()).collect();
            let got = turns
                .iter()
                .map(|v| {
                    // agy's stdin is one stream-json line, the others' the text itself
                    let raw = v["text"].as_str().unwrap_or_default();
                    let text = aibd::turn_wire::user_text(raw.as_bytes());
                    Given {
                        rules: None,
                        message: text.unwrap_or_else(|| raw.to_owned()),
                    }
                })
                .collect();
            (got, args)
        }
    }
}

/// Say `text` once the seat takes it and wait until its program has it (`n` messages in all).
async fn say(
    (d, page, user): (&Daemon, &str, &Path),
    brand: &str,
    (seat, cwd): (&str, &Path),
    text: &str,
    n: usize,
) -> (Vec<Given>, String) {
    let mut last = String::new();
    for _ in 0..150 {
        let r = d.act(Some(page), seat, text).await;
        if r.code == 200 {
            last.clear();
            break;
        }
        let code = r.json["code"].as_str().unwrap_or_default();
        assert!(
            ["seat_starting", "seat_not_running"].contains(&code),
            "reason: not_taken {brand} {}",
            r.body
        );
        last = r.body;
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(last.is_empty(), "reason: seat_not_started {brand} {last}");
    for _ in 0..150 {
        let got = given(brand, cwd, user);
        if got.0.len() >= n {
            // the turn is over before the next words go (a turn brand takes one at a time)
            std::thread::sleep(Duration::from_millis(300));
            return got;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("reason: message_{n}_not_given {brand}");
}

/// What is wrong with the first message of a conversation, by name; `words` is what was typed.
fn wrong(g: &Given, words: &str) -> Vec<&'static str> {
    wrong_in("安全", g, words)
}

/// The same for a seat in the mode a page calls `name`.
fn wrong_in(name: &str, g: &Given, words: &str) -> Vec<&'static str> {
    let mut bad = Vec::new();
    // a brand with no place for rules has them in front of the words, in the message
    let rules = g.rules.as_deref().unwrap_or(&g.message);
    let mode = rules.find(&format!("你這一席是【{name}】模式"));
    let body = rules.find(BODY.trim());
    if mode.is_none() {
        bad.push("mode_not_told");
    }
    if rules.matches("你這一席是【").count() > 1 {
        bad.push("another_mode_told");
    }
    if !rules.contains("前面的贏後面的") {
        bad.push("order_not_told");
    }
    if body.is_none() {
        bad.push("persona_not_given");
    }
    if matches!((mode, body), (Some(m), Some(b)) if m > b) {
        bad.push("persona_before_mode");
    }
    if rules.contains("model: auto") || rules.contains("tools: []") {
        bad.push("attributes_given");
    }
    if rules.matches(BODY.trim()).count() > 1 {
        bad.push("persona_given_twice");
    }
    if !g.message.trim_end().ends_with(words) {
        bad.push("words_not_last");
    }
    if g.rules.is_some() && g.message.contains("你是「網站企劃」") {
        bad.push("persona_in_the_message_too");
    }
    bad
}

/// What aibd put its marks around in a message, marks and all.
fn g_marks(g: &Given) -> String {
    let from = g.message.split("【AIB").nth(1);
    from.unwrap_or_default().chars().take(16).collect()
}

/// Every running program stopped (only a few seats run at once).
async fn stop_all(d: &Daemon) {
    let r = d.call("GET", "/api/v1/sessions", None, None).await;
    let all = r.json["sessions"].as_array().unwrap().clone();
    for s in all.iter().filter(|s| s["state"] == "running") {
        let at = format!("/api/v1/sessions/{}", s["id"].as_str().unwrap());
        let r = d.call("DELETE", &at, None, None).await;
        assert!(r.code < 300, "{} {}", r.code, r.body);
    }
}

/// The seat stopped and started again in `mode` (written as another permission would write it:
/// which switches are allowed is tests/perm_switch.rs's).
async fn again_in(d: &Daemon, page: &str, root: &Path, seat: &str, mode: &str, key: &str) {
    stop_all(d).await;
    let db = rusqlite::Connection::open(harness::data_path(root).join("aibd.sqlite")).unwrap();
    db.busy_timeout(Duration::from_secs(10)).unwrap();
    let set = "UPDATE seat_meta SET mode = ?1 WHERE seat_id = ?2";
    assert_eq!(db.execute(set, [mode, seat]).unwrap(), 1);
    let body = json!({"type": "seat_restart", "seat_id": seat, "idem_key": key});
    let r = d
        .call("POST", "/api/v1/act", Some(page), Some(&body.to_string()))
        .await;
    assert_eq!(r.code, 200, "reason: not_restarted {}", r.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn every_brand_is_given_its_mode_and_persona_when_a_conversation_begins() {
    let dir = tempfile::tempdir().unwrap();
    let user = home(dir.path());
    let mut d = Daemon::start_turn_brands(dir.path()).await;
    card(dir.path());
    let page = d.page(true).await;
    let with = (&d, page.as_str(), user.as_path());
    let mut bad: Vec<String> = Vec::new();
    for b in ["claude", "codex", "grok", "copilot", "agy"] {
        if b == "copilot" && !cfg!(target_os = "macos") {
            continue;
        }
        let cwd = seat_dir(dir.path(), b);
        std::fs::write(cwd.join("fake-grok-measured"), "").unwrap();
        // what the page is told before it opens: never 「已套用」 of a brand that has it later
        let body = json!({"persona_uid": "un0eba", "provider": b, "mode": "safe",
            "cwd": cwd.to_str().unwrap(), "dry_run": true});
        let r = d
            .call("POST", "/api/v1/seats/open", None, Some(&body.to_string()))
            .await;
        let (applied, by) = match b {
            "claude" => (true, "system_prompt"),
            "codex" => (true, "developer_instructions"),
            _ => (false, "first_message"),
        };
        let told = &r.json["plan"]["persona"];
        if told["applied"] != applied || told["by"] != by {
            bad.push(format!("{b}/plan: wrongly_told {told}"));
        }
        let none = body.to_string().replace("un0eba", "un0ebb");
        let r = d
            .call("POST", "/api/v1/seats/open", None, Some(&none))
            .await;
        let told = &r.json["plan"]["persona"];
        if told["applied"] != false || !told["by"].is_null() {
            bad.push(format!("{b}/plan: told_of_no_words {told}"));
        }
        let (seat, session) = d.open_as(b, "safe", &cwd).await;
        let at = (seat.as_str(), cwd.as_path());
        let mut find = |when: &str, what: Vec<&'static str>| {
            bad.extend(what.iter().map(|w| format!("{b}/{when}: {w}")));
        };

        let (got, _) = say(with, b, at, "one-first", 1).await;
        find("open", wrong(&got[0], "one-first"));

        let (got, _) = say(with, b, at, "two-second", 2).await;
        if got[1].message.contains("你是「網站企劃」") {
            find("second", vec!["persona_given_again"]);
        }

        // 重開 is every later start's way (rejoin_with): another account, model or brand, 清對話,
        // aibd's own start
        let r = d
            .call("DELETE", &format!("/api/v1/sessions/{session}"), None, None)
            .await;
        assert!(r.code < 300, "{} {}", r.code, r.body);
        let body =
            json!({"type": "seat_restart", "seat_id": seat, "idem_key": format!("again-{b}")});
        let r = d
            .call("POST", "/api/v1/act", Some(&page), Some(&body.to_string()))
            .await;
        assert_eq!(r.code, 200, "reason: not_restarted_{b} {}", r.body);
        let (got, args) = say(with, b, at, "three-third", 3).await;
        find("restart", wrong(&got[2], "three-third"));
        // the same words both times: one place makes them
        // (but for the marks around them, new each time)
        let rules = |g: &Given, w: &str| match &g.rules {
            Some(r) => r.clone(),
            None => {
                let code = g
                    .message
                    .split_once("【AIB 開席說明 ")
                    .and_then(|(_, r)| r.get(..6));
                g.message.replace(w, "").replace(code.unwrap_or("?"), "")
            }
        };
        if g_marks(&got[0]) == g_marks(&got[2]) && b != "claude" && b != "codex" {
            find("restart", vec!["the_same_marks"]);
        }
        if rules(&got[0], "one-first") != rules(&got[2], "three-third") {
            find("restart", vec!["not_what_the_open_gave"]);
        }
        // `ps` shows arguments to everyone on the machine
        if args.contains("網站企劃") || args.contains("價格不自己編") {
            find("args", vec!["persona_in_an_argument"]);
        }
    }
    // the rules said are the mode's the seat has now, at its open and after each switch. Work
    // seats of the three brands with a first message start a Mac's sandbox: looked at in
    // crate::seat_pack only
    for b in ["claude", "codex"] {
        if !aib_seatopen::pipe_modes(b).contains(&"work") {
            continue;
        }
        stop_all(&d).await;
        let cwd = harness::work_dir(dir.path(), &format!("mode-{b}"));
        let (seat, _) = d.open_as(b, "work", &cwd).await;
        let at = (seat.as_str(), cwd.as_path());
        for (n, (mode, name)) in [("work", "工作"), ("safe", "安全"), ("work", "工作")]
            .into_iter()
            .enumerate()
        {
            if n > 0 {
                again_in(&d, &page, dir.path(), &seat, mode, &format!("mode-{b}-{n}")).await;
            }
            let words = format!("words-{n}");
            let (got, _) = say(with, b, at, &words, n + 1).await;
            let what = wrong_in(name, &got[n], &words);
            bad.extend(what.iter().map(|w| format!("{b}/start {n} in {mode}: {w}")));
        }
    }
    d.shutdown().await;
    assert!(bad.is_empty(), "reason: first_words\n{}", bad.join("\n"));
}
