//! What each brand's fake program was given, read from what it wrote down: shared by the tests that
//! go through every brand's seat. The test has `harness` beside it.

use crate::harness::{read_log, Daemon};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const BODY: &str =
    "\n你是「網站企劃」。\n\n## 職責\n把需求整理成頁面。\n\n## 紅線\n- 價格不自己編。\n";

/// The persona's card in a vault of its own, with the attributes a real card has on top, and the
/// cards file that names it.
pub fn card(root: &Path) {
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
pub fn home(root: &Path) -> PathBuf {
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
pub struct Given {
    pub rules: Option<String>,
    pub message: String,
}

/// The words of a message, one block after the other: aibd may put blocks before the person's.
fn blocks(v: &Value) -> Option<String> {
    let all: Vec<&str> = v
        .as_array()?
        .iter()
        .filter_map(|b| b["text"].as_str())
        .collect();
    (!all.is_empty()).then(|| all.join("\n"))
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
pub fn given(brand: &str, cwd: &Path, user: &Path) -> (Vec<Given>, String) {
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
                    let text = blocks(&v["message"]["content"])?;
                    Some(Given {
                        rules: of(pid),
                        message: text,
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
                        message: blocks(&v["params"]["input"]).unwrap_or_default(),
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
pub async fn say(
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

/// Every running program stopped (only a few seats run at once).
pub async fn stop_all(d: &Daemon) {
    let r = d.call("GET", "/api/v1/sessions", None, None).await;
    let all = r.json["sessions"].as_array().unwrap().clone();
    for s in all.iter().filter(|s| s["state"] == "running") {
        let at = format!("/api/v1/sessions/{}", s["id"].as_str().unwrap());
        let r = d.call("DELETE", &at, None, None).await;
        assert!(r.code < 300, "{} {}", r.code, r.body);
    }
}
