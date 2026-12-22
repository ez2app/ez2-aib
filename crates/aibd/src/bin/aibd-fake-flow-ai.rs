//! Test-only stand-in for an AI that works AI Dev Flow (tests/dev_flow_whole.rs). It speaks as
//! `claude -p --input-format stream-json` does (see `aibd-fake-provider`), and does what a real
//! one could and nothing else:
//!
//! - it acts only on a text aibd gave it: no letter, no work. A letter that is not sent shows as
//!   a flow that stands still, not as a step the test made by hand;
//! - it calls aibd's tools as the CLI does: the server named in `--mcp-config`, started here, with
//!   the seat's own token from its environment, and only the tools `--allowedTools` lists;
//! - it works in its own folder with the commands its list lets it run, really run, and prints
//!   each call and its result as the CLI does, so aibd hears its tests with their exit code;
//! - what it is to do next it reads off the words of the letter and of `task_read`, never off the
//!   test.
//!
//! What it writes is fixed: `add.mjs` with its test. One of the two who review is strict
//! (its persona's uid ends in `strict`): it sends a way of working back that does not say
//! `node --test`, which the first claim of the writer leaves out.
//!
//! Every text it got and every call it made is appended to `<folder of this program>/flow-ai/
//! <seat>.log`, where that folder is there. Never shipped: the release copies only `aibd`.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// The server aibd gave this seat, as an MCP client of its own.
struct Tools {
    _child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    id: u64,
}

/// The folder this program is in: what the test left there is about the test's own machine.
fn beside(name: &str) -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(name))
}

/// aibd here is the test's own process, so the config names the test as the program to start as
/// the tool server. The `aibd` that was built with it is named in `aibd-program` instead.
fn tool_program() -> Option<String> {
    let said = std::fs::read_to_string(beside("aibd-program")?).ok()?;
    Some(said.trim().to_owned())
}

impl Tools {
    fn start(config: &str) -> Option<Tools> {
        let text = std::fs::read_to_string(config).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        let s = &v["mcpServers"]["aibd"];
        let args = s["args"].as_array()?.iter().filter_map(Value::as_str);
        let program = tool_program().or_else(|| s["command"].as_str().map(str::to_owned))?;
        let mut c = Command::new(program);
        c.args(args).stdin(Stdio::piped()).stdout(Stdio::piped());
        for (k, v) in s["env"].as_object().into_iter().flatten() {
            c.env(k, v.as_str().unwrap_or_default());
        }
        let mut child = c.stderr(Stdio::null()).spawn().ok()?;
        let (to, from) = (child.stdin.take()?, BufReader::new(child.stdout.take()?));
        let mut t = Tools {
            _child: child,
            to,
            from,
            id: 0,
        };
        let hello = json!({"protocolVersion": "2025-06-18", "capabilities": {},
                           "clientInfo": {"name": "fake-flow-ai", "version": "1"}});
        t.ask("initialize", &hello)?;
        let said = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
        writeln!(t.to, "{said}").ok()?;
        Some(t)
    }

    fn ask(&mut self, method: &str, params: &Value) -> Option<Value> {
        self.id += 1;
        let id = self.id;
        let m = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        writeln!(self.to, "{m}").ok()?;
        self.to.flush().ok()?;
        loop {
            let mut line = String::new();
            if self.from.read_line(&mut line).ok()? == 0 {
                return None;
            }
            let v: Value = serde_json::from_str(&line).ok()?;
            if v["id"] == json!(id) {
                return Some(v);
            }
        }
    }
}

/// What a call came to: aibd's answer as text, and whether it is a refusal.
struct Answer {
    bad: bool,
    text: String,
}

impl Answer {
    /// The JSON in it (aibd says a line before it, and the person's notes after it).
    fn json(&self) -> Value {
        let at = self.text.find('{').unwrap_or(self.text.len());
        let mut it = serde_json::Deserializer::from_str(&self.text[at..]).into_iter::<Value>();
        it.next().and_then(Result::ok).unwrap_or(Value::Null)
    }
}

struct Ai {
    allowed: Vec<String>,
    tools: Option<Tools>,
    persona: String,
    log: Option<std::fs::File>,
    calls: u64,
}

fn text_of(v: &Value) -> String {
    let c = &v["message"]["content"];
    if let Some(s) = c.as_str() {
        return s.to_owned();
    }
    let parts = c.as_array().into_iter().flatten();
    parts.filter_map(|p| p["text"].as_str()).collect()
}

/// The first word of `text` that begins with `begins`, its letters, digits, `_` and `-` only.
fn id_in(text: &str, begins: &str) -> Option<String> {
    let at = text.find(begins)?;
    let end = |c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let rest = &text[at..];
    let id = &rest[..rest.find(end).unwrap_or(rest.len())];
    (id.len() > begins.len()).then(|| id.to_owned())
}

fn say(m: &Value) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{m}");
    let _ = out.flush();
}

impl Ai {
    fn note(&mut self, what: &str, v: &str) {
        if let Some(f) = self.log.as_mut() {
            let _ = f.write_all(format!("{what} {}\n", json!(v)).as_bytes());
        }
    }

    /// One tool call as the CLI prints it: what is asked, then what `does` came back with.
    fn call(&mut self, name: &str, input: &Value, does: impl FnOnce(&mut Ai) -> Answer) -> Answer {
        self.calls += 1;
        let id = format!("toolu_{}_{}", std::process::id(), self.calls);
        let used = json!({"type": "tool_use", "id": id, "name": name, "input": input});
        say(
            &json!({"type": "assistant", "message": {"role": "assistant",
            "model": "claude-fake", "content": [used],
            "usage": {"input_tokens": 1000, "cache_read_input_tokens": 0,
                "cache_creation_input_tokens": 0, "output_tokens": 5}}}),
        );
        let a = does(self);
        self.note(
            if a.bad { "REFUSED" } else { "OK" },
            &format!("{name} {input} => {}", a.text),
        );
        let got = json!({"type": "tool_result", "tool_use_id": id, "is_error": a.bad,
                         "content": [{"type": "text", "text": a.text}]});
        say(&json!({"type": "user", "message": {"role": "user", "content": [got]}}));
        a
    }

    /// A tool of aibd's, only where this seat was given it.
    fn aibd(&mut self, tool: &str, input: &Value) -> Answer {
        let name = format!("mcp__aibd__{tool}");
        let may = self.allowed.contains(&name);
        self.call(&name, input, |ai| {
            let asked = json!({"name": tool, "arguments": input});
            let got = (may.then_some(ai.tools.as_mut()).flatten())
                .and_then(|t| t.ask("tools/call", &asked));
            let Some(v) = got else {
                let text = format!("this seat has no tool {name}");
                return Answer { bad: true, text };
            };
            let r = &v["result"];
            let parts = r["content"].as_array().into_iter().flatten();
            let text: String = parts.filter_map(|p| p["text"].as_str()).collect();
            let bad = r["isError"] == true || v["error"].is_object();
            let text = if text.is_empty() { v.to_string() } else { text };
            Answer { bad, text }
        })
    }

    fn flow(&mut self, what: &str, mut keys: Value) -> Answer {
        keys["do"] = json!(what);
        self.aibd("dev_flow", &keys)
    }

    /// At work for as long as the test leaves a file `hold` beside this program: time to be
    /// stopped in, or for the plugin to be switched off.
    #[allow(clippy::disallowed_methods)] // a stand-in for tests: it looks again until told
    fn hold(&mut self) {
        let there = || beside("hold").is_some_and(|f| f.exists());
        if there() {
            self.note("HOLDS", "");
        }
        while there() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    /// A command in its own folder, only one its list lets it run (`Bash(node --test)`,
    /// `Bash(git add *)`): the words are given to the program as they are, no shell.
    fn run(&mut self, words: &[&str]) -> Answer {
        let line = words
            .iter()
            .map(|w| {
                if w.contains(' ') {
                    format!("\"{w}\"")
                } else {
                    (*w).to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let may = self.allowed.iter().any(|a| {
            let rule = a.strip_prefix("Bash(").and_then(|r| r.strip_suffix(')'));
            rule.is_some_and(|r| match r.strip_suffix('*') {
                Some(begins) => line.starts_with(begins),
                None => line == r,
            })
        });
        let owned: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
        self.call("Bash", &json!({ "command": line }), |_| {
            if !may {
                let text = format!("this seat may not run {line}");
                return Answer { bad: true, text };
            }
            match Command::new(&owned[0]).args(&owned[1..]).output() {
                Ok(o) => {
                    let said = String::from_utf8_lossy(&o.stdout).into_owned()
                        + &String::from_utf8_lossy(&o.stderr);
                    let code = o.status.code().unwrap_or(-1);
                    Answer {
                        bad: code != 0,
                        text: if code == 0 {
                            said
                        } else {
                            format!("Exit code {code}\n{said}")
                        },
                    }
                }
                Err(e) => Answer {
                    bad: true,
                    text: format!("Exit code 127\n{e}"),
                },
            }
        })
    }

    fn write(&mut self, file: &str, text: &str) {
        let input = json!({"file_path": file, "content": text});
        self.call("Write", &input, |_| match std::fs::write(file, text) {
            Ok(()) => Answer {
                bad: false,
                text: "written".into(),
            },
            Err(e) => Answer {
                bad: true,
                text: e.to_string(),
            },
        });
    }

    /// One turn: the text as it came, whatever sent it.
    fn turn(&mut self, text: &str) {
        self.note("GOT", text);
        let project = id_in(text, "dfp_");
        if text.contains("請拆這個專案的草稿") {
            // it has no tool but the ones a letter can name by their `do`
            match project.filter(|_| text.contains("do=breakdown")) {
                Some(p) => self.break_down(&p),
                None => self.note("NO", "the letter names no tool this seat has"),
            }
        } else if text.contains("在共同對話 t_") || text.contains("「收整理」") {
            if let Some(t) = id_in(text, "t_") {
                self.talk(&t);
            }
        } else if let Some(at) = text.rfind(",再 do=") {
            let item = id_in(text, "dfb_").or_else(|| id_in(text, "dfi_"));
            if let Some(item) = item {
                self.task(&item, text[at..].trim_start_matches(",再 do="), text);
            }
        } else if let Some(item) = id_in(text, "dfb_").or_else(|| id_in(text, "dfi_")) {
            // where it was when it stopped, and no more: the task says what is next
            let read = self.flow("task_read", json!({ "item": item })).json();
            if let Some(what) = read["now"]["do"].as_str().map(str::to_owned) {
                self.task(&item, &what, "");
            }
        }
    }

    /// Called in the talk: it reads it whole. The one the talk names as its 收整理 makes a point
    /// of every word of the person's that is none yet; then it answers there.
    fn talk(&mut self, thread: &str) {
        let seen = self
            .aibd("thread_view", &json!({ "thread_id": thread }))
            .text;
        let posts = posts_of(&seen);
        let me = format!("seat:{}", std::env::var("AIB_SEAT_ID").unwrap_or_default());
        let asked = posts.iter().rfind(|p| p.body.contains("「收整理」"));
        let project = asked.and_then(|p| id_in(&p.body, "dfp_"));
        if let Some(p) = project {
            let now = self.flow("talk_read", json!({ "project": p })).json();
            let has: Vec<Value> = now["points"].as_array().cloned().unwrap_or_default();
            let mine = now["talk"]["collector"] == json!(me);
            for post in posts.iter().filter(|q| mine && q.who.starts_with("human:")) {
                if has.iter().any(|q| q["post_id"] == json!(post.id)) {
                    continue;
                }
                let point = json!({"project": p, "text": post.body, "state": "decided",
                    "source": "human_post", "post_id": post.id, "quote": post.body});
                self.flow("point", point);
            }
        }
        let said = json!({"thread_id": thread, "text": "收到,記進整理了。"});
        self.aibd("thread_send", &said);
    }

    /// The draft as one small item: `add`, and where the draft asks for `sum.mjs` too, a second
    /// task that needs the first.
    fn break_down(&mut self, project: &str) {
        let v = self.flow("talk_read", json!({ "project": project })).json();
        let drafts = v["drafts"].as_array().cloned().unwrap_or_default();
        let Some(d) = drafts.iter().max_by_key(|d| d["version"].as_i64()) else {
            return;
        };
        let rows: Vec<&Value> = (d["rows"].as_array().into_iter().flatten())
            .map(|r| &r["point"])
            .collect();
        let test = json!(["跑 node --test,全部過"]);
        let mut items = json!([
            {"key": "o", "level": "outline", "name": "兩數相加"},
            {"key": "a", "parent_key": "o", "level": "major", "name": "算式"},
            {"key": "a1", "parent_key": "a", "level": "minor", "name": "加法",
             "from_rows": rows, "part": "整條", "how_to_test": test},
            {"key": "t1", "parent_key": "a1", "level": "task", "name": "寫 add 函式",
             "how_to_test": test, "minutes": 10, "needs": []},
        ]);
        if d["rows"].to_string().contains(SUM) {
            let two = json!({"key": "t2", "parent_key": "a1", "level": "task",
                "name": format!("寫 {SUM}"), "how_to_test": test, "minutes": 10, "needs": ["t1"]});
            items
                .as_array_mut()
                .into_iter()
                .for_each(|a| a.push(two.clone()));
        }
        let ask = json!({"project": project, "draft_version": d["version"], "items": items});
        self.flow("breakdown", ask);
    }

    /// What a letter about a task names, and then what aibd's answer to that says comes next
    /// (`now`): a seat told so there gets no letter of it.
    fn task(&mut self, item: &str, what: &str, letter: &str) {
        let mut now = json!({"item": item, "do": what, "words": letter});
        for _ in 0..20 {
            let (Some(item), Some(what)) = (now["item"].as_str(), now["do"].as_str()) else {
                return;
            };
            let did = self.step(item, what, now["words"].as_str().unwrap_or_default());
            now = did.map_or(Value::Null, |a| a.json()["now"].clone());
        }
    }

    /// Read the task, take in what it needs, do the one thing.
    fn step(&mut self, item: &str, what: &str, words: &str) -> Option<Answer> {
        let read = self.flow("task_read", json!({ "item": item })).json();
        for b in read["bring"].as_array().into_iter().flatten() {
            if let Some(sha) = b["head"].as_str().map(str::to_owned) {
                self.flow("fetch", json!({"item": item, "sha": sha}));
                self.run(&["git", "merge", &sha]);
            }
        }
        match what {
            "claim" => {
                let again = words.contains("退回") || !read["claim"].is_null();
                Some(self.claim(item, &read, again))
            }
            "done" => self.done(item, &read),
            "review" => Some(self.review(item, &read)),
            "lookback" => {
                let form = json!({"task": item, "adjust": "先寫測試再寫程式",
                    "no_suggestions": true,
                    "summary": "寫了函式和它的測試,node --test 全部通過,兩位審查都看過。"});
                Some(self.flow("lookback", form))
            }
            _ => {
                self.note("NO", what);
                None
            }
        }
    }

    /// The first time it leaves out how it is tried; sent back, it says it.
    fn claim(&mut self, item: &str, read: &Value, again: bool) -> Answer {
        let how = if again {
            "在工作夾跑 node --test,全部過才交"
        } else {
            "寫完看一眼"
        };
        let files = files_of(read).map(|f| f.0);
        let form = json!({"task": item, "words": format!("寫 {},再寫它的測試", files[0]),
            "how_to_test": how, "files": files, "rules": ["R1"]});
        self.flow("claim", json!({"item": item, "form": form}))
    }

    fn done(&mut self, item: &str, read: &Value) -> Option<Answer> {
        self.hold();
        let files = files_of(read);
        for (name, text) in files {
            self.write(name, text);
        }
        let ran = self.run(&["node", "--test"]);
        if ran.bad {
            return None;
        }
        self.run(&["git", "add", files[0].0, files[1].0]);
        self.run(&["git", "commit", "-m", files[0].0]);
        let lines: Vec<Value> = numbers(read)
            .map(|n| json!({"n": n, "saw": "node --test:1 個測試,通過 1"}))
            .collect();
        let form = json!({"did": format!("寫了 {} 和它的測試", files[0].0), "lines": lines,
            "not_tried": "無", "ran": "node --test", "read_only": "無",
            "platforms": std::env::consts::OS});
        Some(self.flow("done", json!({"item": item, "form": form})))
    }

    /// A plan passes when it says how it is tried; work passes when its change is `add`'s.
    fn review(&mut self, item: &str, read: &Value) -> Answer {
        let plan = read["about"] == read["claim"]["id"];
        let ok = if plan {
            let how = &read["claim"]["form"]["how_to_test"];
            let says = how.as_str().is_some_and(|h| h.contains("node --test"));
            says || !self.persona.ends_with("strict")
        } else {
            let list = self.flow("diff", json!({ "item": item })).json();
            let mut seen = String::new();
            for f in list["files"].as_array().into_iter().flatten() {
                let ask = json!({"item": item, "list": list["list"], "file": f["n"]});
                seen += &self.flow("diff", ask).text;
            }
            seen.contains("return a + b") || seen.contains("return list.reduce(add")
        };
        let saw = match (plan, ok) {
            (true, true) => "做法說得清楚",
            (true, false) => "沒有寫要跑哪個測試",
            (false, true) => "看過改動和測試記錄",
            (false, false) => "改動裡沒有要的東西",
        };
        let lines: Vec<Value> = numbers(read)
            .map(|n| json!({"n": n, "ok": ok, "saw": saw}))
            .collect();
        let form = json!({"verdict": if ok { "pass" } else { "fail" }, "lines": lines,
            "rules": ["R1"], "ran": "無", "read_only": "看了改動", 
            "platforms": std::env::consts::OS});
        let ask = json!({"item": item, "about": read["about"], "form": form});
        self.flow("review", ask)
    }
}

/// A post of a talk as `thread_view` prints it: a line of its id, who and when, then its words.
struct Post {
    id: String,
    who: String,
    body: String,
}

fn posts_of(seen: &str) -> Vec<Post> {
    let mut all: Vec<Post> = Vec::new();
    for line in seen.lines() {
        let mut w = line.split(' ');
        match (w.next(), w.next()) {
            (Some(id), Some(who)) if id.starts_with("q_") && who.contains(':') => all.push(Post {
                id: id.to_owned(),
                who: who.to_owned(),
                body: String::new(),
            }),
            _ => {
                if let Some(p) = all.last_mut() {
                    p.body += line;
                    p.body.push('\n');
                }
            }
        }
    }
    for p in &mut all {
        p.body = p.body.trim().to_owned();
    }
    all
}

/// The second file a draft may ask for.
const SUM: &str = "sum.mjs";

const ADD: [(&str, &str); 2] = [
    (
        "add.mjs",
        "export function add(a, b) {\n  return a + b;\n}\n",
    ),
    (
        "add.test.mjs",
        "import test from 'node:test';\nimport assert from 'node:assert';\n\
         import { add } from './add.mjs';\n\ntest('adds two numbers', () => {\n  \
         assert.strictEqual(add(1, 2), 3);\n});\n",
    ),
];

/// It works only where `add.mjs` came in from the task before.
const SUMS: [(&str, &str); 2] = [
    (
        SUM,
        "import { add } from './add.mjs';\n\nexport function sum(list) {\n  \
         return list.reduce(add, 0);\n}\n",
    ),
    (
        "sum.test.mjs",
        "import test from 'node:test';\nimport assert from 'node:assert';\n\
         import { sum } from './sum.mjs';\n\ntest('adds a list', () => {\n  \
         assert.strictEqual(sum([1, 2, 3]), 6);\n});\n",
    ),
];

/// What a task's own words ask to be written.
fn files_of(read: &Value) -> [(&'static str, &'static str); 2] {
    let name = read["task"]["name"].as_str().unwrap_or_default();
    if name.contains(SUM) {
        SUMS
    } else {
        ADD
    }
}

/// The numbers of a task's lines of 怎麼試.
fn numbers(read: &Value) -> impl Iterator<Item = i64> + '_ {
    let lines = read["task"]["how_to_test"].as_array().into_iter().flatten();
    lines.filter_map(|l| l["n"].as_i64())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("2.1.348 (Claude Code)");
        return;
    }
    let after = |name: &str| {
        let i = args.iter().position(|a| a == name)?;
        args.get(i + 1).cloned()
    };
    let env = |name: &str| std::env::var(name).unwrap_or_default();
    let log = beside("flow-ai").and_then(|to| {
        let to = to.join(format!("{}.log", env("AIB_SEAT_ID")));
        let mut o = std::fs::OpenOptions::new();
        o.append(true).create(true).open(to).ok()
    });
    let mut ai = Ai {
        allowed: after("--allowedTools")
            .map(|a| a.split(',').map(str::to_owned).collect())
            .unwrap_or_default(),
        tools: after("--mcp-config").and_then(|c| Tools::start(&c)),
        persona: env("AIB_PERSONA_UID"),
        log,
        calls: 0,
    };
    let began = format!("tools {} persona {}", ai.tools.is_some(), ai.persona);
    ai.note("START", &began);
    let mut input = std::io::stdin().lock();
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line).map_or(true, |n| n == 0) {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            eprintln!("Error parsing streaming input line");
            std::process::exit(1);
        };
        let text = text_of(&v);
        if v["type"] != "user" {
            continue;
        }
        say(
            &json!({"type": "system", "subtype": "init", "pid": std::process::id(),
                     "model": "claude-fake"}),
        );
        ai.turn(&text);
        say(
            &json!({"type": "assistant", "message": {"role": "assistant",
            "model": "claude-fake", "content": [{"type": "text", "text": "好"}],
            "usage": {"input_tokens": 1000, "cache_read_input_tokens": 0,
                "cache_creation_input_tokens": 0, "output_tokens": 5}}}),
        );
        say(&json!({"type": "result", "subtype": "success"}));
    }
}
