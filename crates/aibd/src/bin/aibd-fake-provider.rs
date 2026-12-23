//! Test-only stand-in for a seat's provider (S89-input; 0eed7 SPEC-seatinput-tests §1). It acts
//! like `claude -p --input-format stream-json` as measured on claude 2.1.326:
//! - reads stdin a line at a time; a line that is not JSON ends the process with rc 1 and
//!   `Error parsing streaming input line` on stderr (the real provider dies the same way);
//! - a user message prints an init, an assistant echo of its text and a success result;
//! - stdin at its end ends the process with rc 0, unless it was started with `--hold-open`:
//!   then it stays up (at most [`STALL_FOR`]) until it is stopped. A session aibd starts for a
//!   terminal has no stdin (null), so without it the fake is gone in milliseconds and a test that
//!   wants it `running` races its exit (f1fae NOTE-seat-input-runner-image 11-19: the newer
//!   macOS runner image loses that race every time);
//! - the text `stall` makes it stop reading for good (a provider that hangs), so a test can fill
//!   the pipe;
//! - the text `mute` prints the init and nothing else (c44: the model never answers); its turn
//!   stays open like `hold`'s.
//! - the text `unpaid` or `signed out` ends the turn as failed in claude's own words ([`refused`]).
//! - the text `hold` prints the init and the echo but no result: its turn stays open until the
//!   next line, whose result ends it (N-workspace: a test can keep a seat in a turn).
//!
//! Every line read is also appended to `fake-provider.log` in the current folder as
//! `<pid> <hex of the raw line>`, so a test can count "one write, one line" and see that two
//! writes reached one process. The arguments (the pipe argv) are otherwise ignored; they are
//! appended to `fake-provider-args.log` as `<pid> <JSON list>` (N-revive: a test sees
//! `--resume <id>` after aibd restarted).
//!
//! S89-live-2: started with `--version` it prints `codex-cli 0.167.0`; started with `app-server`
//! as its first argument it acts like `codex app-server` as measured on 0.167.0 (r2): answers
//! `initialize`, answers `thread/start` with a thread id (`th-fake-<pid>`, and records the
//! developerInstructions it got as `persona` on that line of the log), and for each
//! `turn/start` prints an agentMessage item with the turn's text and `turn/completed` (the
//! text `hold`: no turn/completed; `used up`: it fails on the account's limit; `broken`: on an error of its own). The text `ask` makes it send aibd a request first (an
//! approval) and log aibd's answer. A turn/start before the thread exists ends it with rc 3.
//!
//! 08de5 11-25 (3e53b REVIEW-copilot e3d07aff L1): copied under the file name `copilot` it acts
//! like copilot 1.0.116 for aibd's checks only: `--version` prints `GitHub Copilot CLI 1.0.116`,
//! `mcp list --json` an empty list, and every start appends to `fake-copilot-env.log` in the
//! current folder one JSON line: its args, the `COPILOT_HOME` it was given (and the pin's two names) and the names in that
//! folder (a test sees which home each probe and turn ran with). A turn is answered as
//! [`brand_turn`] says. Called as `agy` it acts like agy 1.5.29 the same way, its turns logged in
//! its HOME (`fake-agy-turns.log`, with its folder and what is in it), and the text `@worker`
//! makes it call a worker as agy does: a copy of its folder under its root, and it stays. `grok`
//! is a grok aibd did not measure, or 1.0.70 in a folder that has `fake-grok-measured`.
//!
//! Never shipped: the release copies only `aibd` (aibd-release.yml).

use std::io::{BufRead, Write};

fn text_of(v: &serde_json::Value) -> Option<String> {
    let c = &v["message"]["content"];
    if let Some(s) = c.as_str() {
        return Some(s.to_owned());
    }
    let parts: Vec<&str> = c
        .as_array()?
        .iter()
        .filter_map(|p| p["text"].as_str())
        .collect();
    Some(parts.concat())
}

/// What claude prints when the account it runs on is at its limit, not paid for, or not signed in.
fn refused(text: &str) -> Option<&'static str> {
    match text {
        "unpaid" => Some("Claude Code can't use your Claude subscription, usually because a payment is past due \u{b7} Pay or renew at https://claude.ai/settings/billing"),
        "at its limit" | "at its limit, with its numbers" => {
            Some("You've hit your session limit \u{b7} resets 3pm (Asia/Taipei)")
        }
        "signed out" => Some("Not logged in \u{b7} Please run /login"),
        _ => None,
    }
}

fn codex(pid: u32, log: &mut Option<std::fs::File>) -> ! {
    let mut out = std::io::stdout();
    let mut input = std::io::stdin().lock();
    let mut line = Vec::new();
    let mut thread: Option<String> = None;
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => std::process::exit(0),
            Ok(_) => {}
        }
        if let Some(f) = log.as_mut() {
            let hex: String = line.iter().map(|b| format!("{b:02x}")).collect();
            let _ = writeln!(f, "{pid} {hex}");
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&line) else {
            std::process::exit(1);
        };
        let id = v["id"].clone();
        let say = |out: &mut std::io::Stdout, m: serde_json::Value| {
            let _ = writeln!(out, "{m}");
            let _ = out.flush();
        };
        match v["method"].as_str() {
            Some("initialize") => say(
                &mut out,
                serde_json::json!({"id": id, "result": {"userAgent": "fake"}}),
            ),
            Some("thread/start") => {
                // `codex-slow-start` in the folder: its thread is there only after that many ms
                let slow = std::fs::read_to_string("codex-slow-start").unwrap_or_default();
                #[allow(clippy::disallowed_methods)]
                std::thread::sleep(std::time::Duration::from_millis(
                    slow.trim().parse().unwrap_or(0),
                ));
                let t = format!("th-fake-{pid}");
                thread = Some(t.clone());
                say(
                    &mut out,
                    serde_json::json!({"id": id, "result": {"thread": {"id": t}}}),
                );
            }
            Some("turn/start") => {
                if thread.as_deref() != v["params"]["threadId"].as_str() {
                    std::process::exit(3);
                }
                let text: String = v["params"]["input"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|i| i["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default();
                say(
                    &mut out,
                    serde_json::json!({"id": id, "result": {"turn": {"id": "tu"}}}),
                );
                if text == "mute" {
                    // c44: codex took the text and its model says nothing (0eed7 at 47788:
                    // turn_aborted after 3 minutes, no token): only codex's own lines
                    say(
                        &mut out,
                        serde_json::json!({"method": "turn/started", "params": {"turn": {"id": "tu"}}}),
                    );
                    say(
                        &mut out,
                        serde_json::json!({"method": "item/started",
                        "params": {"item": {"type": "userMessage", "id": "it"}}}),
                    );
                    continue;
                }
                // a timed sentence comes under a line of aibd's own
                let own = text.starts_with("[AIB 排程");
                let said = text.rsplit('\n').next().filter(|_| own).unwrap_or(&text);
                if said == "broken" {
                    say(
                        &mut out,
                        serde_json::json!({"method": "turn/completed", "params": {"turn": {
                            "id": "tu", "status": "failed", "error": {
                                "message": "stream disconnected before completion"}}}}),
                    );
                    continue;
                }
                if said == "used up" || text.lines().last() == Some("used up") {
                    // codex's own words on a plan at its limit (0.173.0)
                    say(
                        &mut out,
                        serde_json::json!({"method": "turn/completed", "params": {"turn": {
                            "id": "tu", "status": "failed", "error": {
                                "message": "You\u{2019}ve hit your usage limit. Try again later.",
                                "codexErrorInfo": "usageLimitExceeded",
                                "additionalDetails": null}}}}),
                    );
                    continue;
                }
                if text == "ask" {
                    say(
                        &mut out,
                        serde_json::json!({"id": 900, "method": "item/commandExecution/requestApproval", "params": {}}),
                    );
                }
                say(
                    &mut out,
                    serde_json::json!({"method": "item/completed",
                    "params": {"item": {"type": "agentMessage", "text": text}}}),
                );
                if text != "hold" {
                    say(
                        &mut out,
                        serde_json::json!({"method": "turn/completed", "params": {}}),
                    );
                }
            }
            _ => {}
        }
    }
}

/// How long a "stall" text keeps the fake from reading before it exits.
const STALL_FOR: std::time::Duration = std::time::Duration::from_secs(90);
/// §20 試用預覽版 tests: run as the preview build (AIBD_PREVIEW=1) it writes what it was given
/// (its environment and open descriptors, 5d33a M1 / L2) to `<AIBD_DATA_DIR>/seen.json`, then its
/// port to `run/aibd.json` as aibd does, and waits to be stopped (at most 120 s).
fn preview_fake() {
    let Some(data) = std::env::var_os("AIBD_DATA_DIR") else {
        std::process::exit(3);
    };
    let data = std::path::PathBuf::from(data);
    let env: std::collections::BTreeMap<String, String> = std::env::vars().collect();
    let fds: Vec<String> = std::fs::read_dir("/dev/fd")
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    let seen = serde_json::json!({"env": env, "fds": fds});
    let _ = std::fs::write(data.join("seen.json"), seen.to_string());
    let _ = std::fs::create_dir_all(data.join("run"));
    let _ = std::fs::write(
        data.join("run").join("aibd.json"),
        serde_json::json!({"port": 45678, "pid": std::process::id()}).to_string(),
    );
    // what the parent hands down stdin (preview passes), one line each, to passes.txt
    let passes = data.join("passes.txt");
    std::thread::spawn(move || {
        use std::io::{BufRead, Write};
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&passes)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    });
    let until = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
        // ADR 0005 named exception: a test fake, not aibd; nothing else runs here
        #[allow(clippy::disallowed_methods)]
        std::thread::park_timeout(left);
    }
}

/// Stay up until stopped (at most [`STALL_FOR`]), then end with rc 0.
fn hold_then_exit() -> ! {
    let until = std::time::Instant::now() + STALL_FOR;
    while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
        // ADR 0005 named exception: a test fake, not aibd; nothing else runs here
        #[allow(clippy::disallowed_methods)]
        std::thread::park_timeout(left);
    }
    std::process::exit(0);
}

/// The `copilot` stand-in (see the file's head).
fn copilot(args: &[String]) {
    let home = std::env::var("COPILOT_HOME").ok();
    let names: Vec<String> = home
        .as_deref()
        .and_then(|h| std::fs::read_dir(h).ok())
        .map(|d| {
            let mut v: Vec<String> = d
                .filter_map(|e| e.ok())
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        })
        .unwrap_or_default();
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("fake-copilot-env.log")
    {
        let pin = |k: &str| std::env::var(k).ok();
        let line = serde_json::json!({"args": args, "COPILOT_HOME": home, "files": names,
            "COPILOT_AUTO_UPDATE": pin("COPILOT_AUTO_UPDATE"), "COPILOT_CLI_DIST_DIR": pin("COPILOT_CLI_DIST_DIR")});
        let _ = writeln!(f, "{line}");
    }
    if args.first().map(String::as_str) == Some("--version") {
        println!("GitHub Copilot CLI {}", aib_seatopen::COPILOT_PINNED);
        return;
    }
    if args.ends_with(&["mcp".to_owned(), "list".to_owned(), "--json".to_owned()]) {
        println!(r#"{{"mcpServers":{{}}}}"#);
        return;
    }
    let text = stdin_text();
    brand_turn(args, &text, TURNS);
    println!(
        "{}",
        serde_json::json!({"type": "assistant.message", "data": {"content": "REPLY-OK"}})
    );
    println!(
        "{}",
        serde_json::json!({"type": "result", "exitCode": 0, "sessionId": CONV})
    );
}

/// The conversation the `copilot` and `agy` stand-ins name.
const CONV: &str = "0f1e2d3c-4b5a-4968-8776-655443322110";

fn stdin_text() -> String {
    let mut all = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::stdin(), &mut all);
    String::from_utf8_lossy(&all).into_owned()
}

/// One turn of a brand that runs one program a turn: a flag of claude's ends it (rc 2) as the
/// real ones end on a flag they do not know; else its args, text, folder and pid go to `log`
/// ([`TURNS`] in its folder), one JSON line a turn, and the caller answers.
fn brand_turn(args: &[String], text: &str, log: impl AsRef<std::path::Path>) {
    if let Some(w) = args
        .iter()
        .find(|w| ["--mcp-config", "--allowedTools"].contains(&w.as_str()))
    {
        eprintln!("error: unexpected argument '{w}' found");
        std::process::exit(2);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
    {
        let cwd = std::env::current_dir().unwrap_or_default();
        let inside = std::fs::read_dir(&cwd).map(|d| d.count()).ok();
        let line = format!(
            "{}\n",
            serde_json::json!({"args": args, "text": text, "cwd": cwd, "inside": inside,
                "pid": std::process::id()})
        );
        let _ = f.write_all(line.as_bytes());
    }
}

/// Where [`brand_turn`] writes, in the turn's folder.
const TURNS: &str = "fake-turns.log";

/// The `agy` stand-in (see the file's head).
fn agy(args: &[String]) {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["--version"] => println!("{}", aib_seatopen::AGY_MEASURED),
        ["mcp", "list"] => println!("No MCP servers configured."),
        ["plugin", "list", "--json"] => println!("[]"),
        _turn => {
            let text = stdin_text();
            let home = std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
            // not in its folder: aibd runs a turn only in an empty one
            brand_turn(args, &text, home.join("fake-agy-turns.log"));
            println!(
                "{}",
                serde_json::json!({"event": "init", "conversation_id": CONV,
                    "init": {"permission_mode": "strict"}})
            );
            if text.contains("@worker") {
                let trees = home.join(".gemini/antigravity-cli/worktrees");
                let _ = std::fs::create_dir_all(trees.join(CONV).join("worker"));
                println!(
                    "{}",
                    serde_json::json!({"event": "step_update", "step_update":
                        {"conversation_id": CONV, "step_index": 2, "state": "ACTIVE",
                         "step_type": "subagent", "tool_name": "invoke_subagent"}})
                );
                let _ = std::io::stdout().flush();
                hold_then_exit();
            }
            println!(
                "{}",
                serde_json::json!({"event": "result", "result": {"conversation_id": CONV,
                    "status": "SUCCESS", "response": "REPLY-OK"}})
            );
        }
    }
}

/// grok 1.0.70 as far as aibd's checks and a turn go: `-s` makes a conversation and ends (rc 1)
/// on an id it has.
fn grok_measured(args: &[String]) {
    let after = |flag: &str| {
        let at = args.iter().position(|w| w == flag)?;
        args.get(at + 1).cloned()
    };
    if args.first().map(String::as_str) == Some("--version") {
        println!("grok 1.0.70 (test)");
        return;
    }
    if args.first().map(String::as_str) == Some("inspect") {
        println!(r#"{{"mcpServers":[],"hooks":[],"lspServers":[],"plugins":[]}}"#);
        return;
    }
    let file = after("--prompt-file").unwrap_or_default();
    let text = std::fs::read_to_string(file).unwrap_or_default();
    if let Some(id) = after("-s") {
        let made = std::path::Path::new("fake-grok-conversations").join(&id);
        if made.exists() {
            eprintln!("Error: Session ID {id} is already in use.");
            std::process::exit(1);
        }
        let _ = std::fs::create_dir_all(made);
    }
    brand_turn(args, &text, TURNS);
    println!(
        "{}",
        serde_json::json!({"type": "text", "data": "REPLY-OK"})
    );
    println!(
        "{}",
        serde_json::json!({"type": "end", "stopReason": "EndTurn"})
    );
}

/// Called as `grok` (08de5 11-25, 3e53b REVIEW-grok 4733597f N1): a grok of a version aibd did
/// not measure (1.0.71). It writes each call's args to `fake-grok-calls.log` in its folder and
/// does nothing else, so a seat started on it shows as a line other than `--version`.
fn grok(args: &[String]) {
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("fake-grok-calls.log")
    {
        let _ = writeln!(f, "{}", serde_json::json!(args));
    }
    if args.first().map(String::as_str) == Some("--version") {
        println!("grok 1.0.71 (test)");
    }
}

/// The tools the init says, as claude does: its `--tools`, and in a folder that has
/// `fake-more-tools` each name in it too (a program that has more than it was given).
fn tools_of(args: &[String]) -> Vec<String> {
    let given = args
        .iter()
        .position(|a| a == "--tools")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .unwrap_or_default();
    let more = std::fs::read_to_string("fake-more-tools").unwrap_or_default();
    given
        .split(',')
        .chain(more.lines())
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

fn main() {
    if std::env::var("AIBD_PREVIEW").as_deref() == Ok("1") {
        preview_fake();
        return;
    }
    let pid = std::process::id();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let me = std::env::args().next().unwrap_or_default();
    if std::path::Path::new(&me)
        .file_stem()
        .is_some_and(|n| n == "copilot")
    {
        copilot(&args);
        return;
    }
    if std::path::Path::new(&me)
        .file_stem()
        .is_some_and(|n| n == "grok")
    {
        if std::path::Path::new("fake-grok-measured").exists() {
            grok_measured(&args);
        } else {
            grok(&args);
        }
        return;
    }
    if std::path::Path::new(&me)
        .file_stem()
        .is_some_and(|n| n == "agy")
    {
        agy(&args);
        return;
    }
    if args.first().map(String::as_str) == Some("--version") {
        println!("codex-cli 0.167.0");
        return;
    }
    // N-codex-user-mcp: `codex <flags> mcp list --json` before a codex seat starts (not in the
    // args log, which holds the seat's start): one of the user's that is on, one off, and aibd
    // when its -c is among the flags (codex merges it in, as the real one does)
    if args.ends_with(&["mcp".to_owned(), "list".to_owned(), "--json".to_owned()]) {
        let ours = if args.iter().any(|a| a.starts_with("mcp_servers.aibd.")) {
            r#"{"name":"aibd","enabled":true},"#
        } else {
            ""
        };
        println!(
            r#"[{ours}{{"name":"userx","enabled":true}},{{"name":"node_repl","enabled":false}}]"#
        );
        return;
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("fake-provider-args.log")
    {
        // one write for the whole line: writeln! on a File is several writes, and a seat
        // stopped right after it started (seat_restart's DELETE) could leave half a line
        // with no line end, the next start's line then glued to it (08de5 receipt
        // 08de5-s2q-df1d5dcfa7-r2: a_restarted_codex_seat_keeps_the_talk_tools saw one line)
        let line = format!("{pid} {}\n", serde_json::json!(args));
        let _ = f.write_all(line.as_bytes());
    }
    // Andy 12-16 (measured by Andy's Claude Code, claude 2.1.347 and 2.1.348): `--session-id
    // <id>` when the folder claude reads (CLAUDE_CONFIG_DIR, else ~/.claude) has `<id>.jsonl`
    // in a project ends at once, rc 1, `Error: Session ID <id> is already in use.`; `--resume`
    // goes on. Only in a folder that has `fake-claude-session-ids` (the tests that ask for it)
    if std::path::Path::new("fake-claude-session-ids").exists() {
        if let Some(id) = args
            .iter()
            .position(|a| a == "--session-id")
            .and_then(|i| args.get(i + 1))
        {
            let config = std::env::var_os("CLAUDE_CONFIG_DIR")
                .map(std::path::PathBuf::from)
                .or_else(|| {
                    std::env::var_os("HOME").map(|h| std::path::Path::new(&h).join(".claude"))
                });
            let kept = config
                .and_then(|c| std::fs::read_dir(c.join("projects")).ok())
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| e.path().join(format!("{id}.jsonl")).is_file());
            if kept {
                eprintln!("Error: Session ID {id} is already in use.");
                std::process::exit(1);
            }
        }
    }
    // 39ac5 12-16 (why=session_in_use): in a folder that has `fake-exit-1`, the start says its
    // one line (`stderr:<text>` or `stdout:<text>`) and ends at once, rc 1 (`stderr0:`: rc 0)
    if let Ok(said) = std::fs::read_to_string("fake-exit-1") {
        let (to, text) = said.trim_end().split_once(':').unwrap_or(("stderr", ""));
        if to == "stdout" {
            println!("{text}");
        } else {
            eprintln!("{text}");
        }
        std::process::exit(if to == "stderr0" { 0 } else { 1 });
    }
    // G1 (RETRO-pv17 C7): what aibd itself set for the seat, as the started program sees it
    // (AIB_SEAT_* / AIB_PERSONA_*, names and values), one line a start
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("fake-provider-env.log")
    {
        let own: std::collections::BTreeMap<String, String> = std::env::vars()
            .filter(|(k, _)| k.starts_with("AIB_SEAT_") || k.starts_with("AIB_PERSONA_"))
            .collect();
        let _ = writeln!(f, "{pid} {}", serde_json::json!(own));
    }
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("fake-provider.log")
        .ok();
    if args.first().map(String::as_str) == Some("app-server") {
        codex(pid, &mut log);
    }
    let hold_open = args.iter().any(|a| a == "--hold-open");
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    let mut line = Vec::new();
    let mut input = stdin.lock();
    loop {
        line.clear();
        match input.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) if hold_open => hold_then_exit(),
            Ok(0) | Err(_) => std::process::exit(0),
            Ok(_) => {}
        }
        if let Some(f) = log.as_mut() {
            let hex: String = line.iter().map(|b| format!("{b:02x}")).collect();
            let _ = writeln!(f, "{pid} {hex}");
        }
        let v: serde_json::Value = match serde_json::from_slice(&line) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("Error parsing streaming input line: {e}");
                std::process::exit(1);
            }
        };
        let text = text_of(&v).unwrap_or_default();
        if text == "stall" {
            // stops reading, then goes after STALL_FOR: a write aibd never bounds (knife SI12)
            // would otherwise hold the test process past its failure for good (#860 macOS:
            // knives-04 stuck 2 h). A passing test stops the seat long before.
            hold_then_exit();
        }
        let ends = text != "hold";
        // N-workspace usage: `usage <n>` makes the assistant report n input tokens (the context
        // a real provider would report); any other text reports 1000
        let tokens: u64 = text
            .strip_prefix("usage ")
            .and_then(|n| n.trim().parse().ok())
            .unwrap_or(1000);
        // the line a real claude may print of its account's windows before the turn's end
        if text == "at its limit, with its numbers" {
            let gone = serde_json::json!({"utilization": 1.0, "resetsAt": 4_102_444_800_u64,
                "status": "rejected"});
            let info = serde_json::json!({"status": "rejected", "rateLimitType": "five_hour",
                "resetsAt": 4_102_444_800_u64, "isUsingOverage": false,
                "unifiedWindows": {"five_hour": gone}});
            let line = serde_json::json!({"type": "rate_limit_event", "rate_limit_info": info});
            let _ = writeln!(out, "{line}");
        }
        for msg in [
            serde_json::json!({"type": "system", "subtype": "init", "pid": pid,
                "model": "claude-fake", "tools": tools_of(&args)}),
            serde_json::json!({"type": "assistant", "message": {"role": "assistant",
                "model": "claude-fake", "content": [{"type": "text", "text": text}],
                "usage": {"input_tokens": tokens, "cache_read_input_tokens": 0,
                    "cache_creation_input_tokens": 0, "output_tokens": 5}},
                "len": text.len()}),
            match refused(&text) {
                Some(why) => serde_json::json!({"type": "result", "subtype": "success",
                    "is_error": true, "result": why}),
                None => serde_json::json!({"type": "result", "subtype": "success", "usage": {},
                    "modelUsage": {"claude-fake": {"contextWindow": 200_000}}}),
            },
        ]
        .iter()
        // a folder with `fake-no-init`: a program that never says its tools
        .skip(usize::from(std::path::Path::new("fake-no-init").exists()))
        // c44: `mute` prints the init only (a provider that took the text, no word from the model)
        .take(match text.as_str() {
            "mute" => 1,
            _ if ends => 3,
            _ => 2,
        }) {
            let _ = writeln!(out, "{msg}");
        }
        let _ = out.flush();
    }
}
