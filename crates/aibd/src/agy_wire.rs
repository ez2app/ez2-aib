//! B4 (BUG-addai-picker, Andy 11-28 17:15 「我要今天五個ai能上線可用」): aibd speaking to
//! Antigravity's `agy` (1.5.19, measured 08de5 11-28, DESIGN-agy-wire-08de5-1128) one program a
//! turn through [`crate::turn_wire`]:
//! `agy --input-format stream-json --output-format stream-json --print= …`, the prompt one
//! `{"event":"user",…}` line on stdin (never argv), `--conversation=<id>` from turn 2 on with
//! the id agy named in turn 1.
//!
//! agy prints one JSON object a line: `init` (`conversation_id`, `init.tools`,
//! `init.permission_mode`), `step_update`, and `result` (`status`, `response`, `error`,
//! `usage`). Only `result` becomes Claude-style lines (`assistant` with the response, then
//! `result`), so `ctl`, `usage`, `session_output` and the page read every brand alike.

use crate::turn_wire::{Brand, PromptBy};
use serde_json::{json, Value};
use std::path::Path;

/// Whether `prog` is the `agy` binary (`agy`, `/…/agy` or `agy.exe`).
pub fn is_agy(prog: &str) -> bool {
    let base = prog.rsplit(['/', '\\']).next().unwrap_or(prog);
    let stem = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base);
    stem.eq_ignore_ascii_case("agy")
}

/// The one stdin line agy 1.5.19 reads a turn from (`--input-format stream-json`): measured,
/// an object without `event` or a `message` that is a string is refused, another event name
/// is ignored.
pub fn user_line(prompt: &str) -> String {
    json!({"event": "user", "message": {"role": "user", "content": prompt}}).to_string()
}

/// The permission mode a seat's `init` line must show: `strict`, which the seat's
/// `--settings` (`aib_seatopen::AGY_SAFE_SETTINGS`) gives. Measured 1.5.19 (08de5 11-28): the
/// default `request-review` runs a print turn's workspace writes and commands unasked, and
/// `--dangerously-skip-permissions` prints `always-proceed`; both end the turn.
pub const ASKS_FIRST: &str = "strict";

/// Why an agy turn failed, for the page: `logged_out` (measured: `authentication failed or
/// timed out`), `quota` (`Individual quota reached …` / `RESOURCE_EXHAUSTED`), else `other`.
pub fn error_kind(msg: &str) -> &'static str {
    let m = msg.to_ascii_lowercase();
    if m.contains("authentication") || m.contains("not signed in") || m.contains("log in") {
        "logged_out"
    } else if m.contains("quota") || m.contains("resource_exhausted") || m.contains("code 429") {
        "quota"
    } else {
        "other"
    }
}

/// A conversation id agy named: 8-4-4-4-12 hex, nothing else goes back into its words.
fn conv_id(v: &Value) -> Option<String> {
    let s = v.as_str()?;
    let ok = s.len() == 36
        && s.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    ok.then(|| s.to_owned())
}

/// The Claude-style lines one agy output line becomes. `conv` keeps the conversation id agy
/// named (from `init` or `result`) for the next turn's `--conversation`. An `init` whose
/// permission mode is not [`ASKS_FIRST`] is answered with an error `result`: the turn's tools
/// would run without asking.
pub fn translate_line(raw: &str, conv: &mut Option<String>) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<Value>(raw.trim()) else {
        return Vec::new();
    };
    match v.get("event").and_then(Value::as_str) {
        Some("init") => {
            if let Some(id) = v.get("conversation_id").and_then(conv_id) {
                *conv = Some(id);
            }
            let mode = v
                .get("init")
                .and_then(|i| i.get("permission_mode"))
                .and_then(Value::as_str);
            if mode == Some(ASKS_FIRST) {
                Vec::new()
            } else {
                let said: String = mode.unwrap_or("none").chars().take(40).collect();
                vec![json!({
                    "type": "result",
                    "subtype": "error",
                    "is_error": true,
                    "result": format!("agy would run tools without asking ({said}) (agy_permission_mode)"),
                })
                .to_string()]
            }
        }
        Some("result") => {
            let Some(r) = v.get("result") else {
                return Vec::new();
            };
            if let Some(id) = r.get("conversation_id").and_then(conv_id) {
                *conv = Some(id);
            }
            let text = |k: &str| r.get(k).and_then(Value::as_str).unwrap_or("");
            let error = text("error");
            // agy's own limit (`--print-timeout`) cut the turn: what it had is shown, as cut
            let late = text("finished_reason") == "print_timeout";
            let is_err = text("status").eq_ignore_ascii_case("error")
                || text("finished_reason").eq_ignore_ascii_case("error")
                || !error.is_empty();
            let mut out = Vec::new();
            if !is_err && !text("response").is_empty() {
                out.push(
                    json!({
                        "type": "assistant",
                        "message": {
                            "role": "assistant",
                            "content": [{"type": "text", "text": text("response")}]
                        }
                    })
                    .to_string(),
                );
            }
            let mut res = json!({
                "type": "result",
                "subtype": if is_err || late { "error" } else { "success" },
                "is_error": is_err || late,
                "result": if is_err { error } else { text("response") },
                "usage": r.get("usage").cloned().unwrap_or_else(|| json!({})),
            });
            if late {
                res["why"] = json!(crate::turn_wire::WHY_TIME);
                // the model's own words so far, not agy's: nothing is read from them
                res["result_is_answer"] = json!(true);
            } else if is_err {
                res["error_kind"] = json!(error_kind(error));
                if error_kind(error) == "quota" {
                    // the fixed word the page says plainly (crate::turn_wire::RESULT_WHYS)
                    res["why"] = json!(crate::turn_wire::WHY_PROVIDER_QUOTA);
                }
                // account-relay: the account is at its limit until agy says it resets
                out.extend(quota_line(error, now_secs()));
            }
            if let Some(id) = conv.as_deref() {
                res["session_id"] = json!(id);
            }
            out.push(res.to_string());
            out
        }
        _ => Vec::new(),
    }
}

/// The words of a turn after the program: the seat's own (`base[1..]`), and from turn 2 on
/// `--conversation=<id>` with the id agy named in turn 1.
pub fn turn_args(base: &[String], conv: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = base.iter().skip(1).cloned().collect();
    if let Some(id) = conv {
        out.push(format!("--conversation={id}"));
    }
    out
}

/// A turn's words (the program first) without the `--conversation=<id>` [`turn_args`] put last:
/// the seat's own, which the gate reads. The flag is forbidden in a seat's words, so the gate
/// refused every second turn of an agy seat until 001c4 12-12. Only a last word with an id of
/// agy's form goes; anywhere else, twice or with another value the gate still sees it.
pub fn seat_words(turn: &[String]) -> &[String] {
    match turn.split_last() {
        Some((last, rest))
            if last
                .strip_prefix("--conversation=")
                .is_some_and(|id| conv_id(&json!(id)).is_some()) =>
        {
            rest
        }
        _ => turn,
    }
}

/// agy's own folder for a seat's environment: `.gemini` in `HOME` (`USERPROFILE` on
/// Windows, where agy's Go runtime reads the home from it). `GEMINI_CLI_HOME` is not read by
/// agy 1.5.19 (08de5 11-28: with it set, agy still made `$HOME/.gemini/config`), so it is not
/// read here either. `None` when the home is not known.
pub fn agy_root(env: &[(std::ffi::OsString, std::ffi::OsString)]) -> Option<std::path::PathBuf> {
    let home_var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env.iter()
        .find(|(n, _)| n == home_var)
        .map(|(_, v)| std::path::PathBuf::from(v))
        .filter(|p| !p.as_os_str().is_empty())
        .map(|h| h.join(".gemini"))
}

/// The seconds in agy's "Resets in 118h1m6s" (measured 1.5.19): `d` / `h` / `m` / `s` parts
/// after the words, at most 31 days. `None` when the message does not say.
pub fn resets_in(msg: &str) -> Option<u64> {
    let at = msg.find("Resets in ")? + "Resets in ".len();
    let mut total: u64 = 0;
    let mut n: Option<u64> = None;
    let mut any = false;
    for c in msg[at..].chars() {
        if let Some(d) = c.to_digit(10) {
            n = Some(n.unwrap_or(0).checked_mul(10)?.checked_add(u64::from(d))?);
            continue;
        }
        let unit = match c {
            'd' => 86_400,
            'h' => 3_600,
            'm' => 60,
            's' => 1,
            _ => break,
        };
        total = total.checked_add(n.take()?.checked_mul(unit)?)?;
        any = true;
    }
    (any && n.is_none() && total <= 31 * 86_400).then_some(total)
}

/// The limit line an agy quota error becomes, in the shape [`crate::usage::quota_of`] reads
/// (`rate_limit_event`, `provider` `agy`): at its limit, until `now` + [`resets_in`] (unsaid:
/// no reset time, account-relay takes an hour). `None` when the error is not the quota.
pub fn quota_line(error: &str, now: u64) -> Option<String> {
    if error_kind(error) != "quota" {
        return None;
    }
    let mut info = json!({
        "status": "rejected",
        "rateLimitType": "individual",
        "utilization": 1.0,
    });
    if let Some(s) = resets_in(error) {
        info["resetsAt"] = json!(now.saturating_add(s));
    }
    Some(
        json!({"type": "rate_limit_event", "provider": "agy", "rate_limit_info": info}).to_string(),
    )
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Where agy runs a user's hooks from (docs/hooks.md in agy 1.5.19): `hooks.json` in the
/// global customization root `<agy root>/config`, and in every `.agents` folder from the
/// seat's folder up. `Err` names the first one found: a hook runs a command of the user's own.
pub fn no_hooks(root: &Path, cwd: &Path) -> Result<(), String> {
    let global = root.join("config").join("hooks.json");
    if global.exists() {
        return Err("agy would run the hooks in ~/.gemini/config/hooks.json".to_owned());
    }
    for dir in cwd.ancestors() {
        if dir.join(".agents").join("hooks.json").exists() {
            return Err(format!(
                "agy would run the hooks in {}",
                dir.join(".agents").join("hooks.json").display()
            ));
        }
    }
    Ok(())
}

/// What `agy mcp list` printed (1.5.19 has no `--json` for it): only the measured "none" line
/// starts a seat; any server listed, or anything else printed, is refused.
pub fn no_mcp(listed: &str) -> Result<(), String> {
    if listed.trim() == "No MCP servers configured." {
        Ok(())
    } else {
        Err("agy lists MCP servers of the user's own; turn them off for agy first".to_owned())
    }
}

/// At most this many plugin names are listed in a refusal.
pub const PLUGIN_NAMES_MAX: usize = 8;

/// A plugin's name as a refusal may list it: 1-64 ASCII letters, digits and `. _ -` (agy keys a
/// plugin by its folder's name); any other name is counted and not shown.
fn plugin_name(p: &Value) -> Option<&str> {
    p.get("name").and_then(Value::as_str).filter(|n| {
        (1..=64).contains(&n.len())
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    })
}

/// What `agy plugin list --json` printed: an array where no plugin is on. agy has no switch
/// that turns plugins off for one run (its own documentation: whether a plugin is on is kept
/// in the user's `config.json`, changed by its settings page or `agy plugin disable`), so a
/// seat is refused and the refusal names them, at most [`PLUGIN_NAMES_MAX`], for the person to
/// turn off themselves (3e53b 11-29 05:40; aibd changes nothing of the user's set-up).
pub fn no_plugins(listed: &str) -> Result<(), String> {
    let v: Value = serde_json::from_str(listed.trim())
        .map_err(|_| "its plugin listing could not be read".to_owned())?;
    let a = v.as_array().ok_or("its plugin listing is not a list")?;
    let on: Vec<&Value> = a
        .iter()
        .filter(|p| p.get("enabled").and_then(Value::as_bool) != Some(false))
        .collect();
    if on.is_empty() {
        return Ok(());
    }
    let names: Vec<&str> = on
        .iter()
        .filter_map(|p| plugin_name(p))
        .take(PLUGIN_NAMES_MAX)
        .collect();
    let n = on.len();
    Err(if names.is_empty() {
        format!("agy would load {n} plugin(s) of the user's own; turn them off for agy first")
    } else {
        format!(
            "agy would load {n} plugin(s) of the user's own: {}; turn them off for agy first (agy plugin disable <name>)",
            names.join(", ")
        )
    })
}

#[derive(Default)]
struct Agy {
    conv: Option<String>,
    /// This turn's first event was a `strict` init.
    seen_init: bool,
    /// This turn must end (3e53b M1): its first event was not a `strict` init.
    stop: bool,
}

/// The error a turn ends with when agy's first event is not an `init` (a result first, a
/// step, a changed output): the `strict` check never ran, so nothing of the turn is kept.
fn no_init_result() -> String {
    json!({
        "type": "result",
        "subtype": "error",
        "is_error": true,
        "result": "agy did not say its permission mode first (agy_no_init)",
        "error_kind": "other",
    })
    .to_string()
}

/// The tools an agy seat's turn may be seen to use (1.5.29, 001c4 12-12,
/// MEASURE-agy-1529-001c4-1212): Google's search and two that only talk, by the names agy's
/// own tool list gives them (none of the three was seen in a turn yet), and the five the
/// seat's deny rules refuse, seen and measured ([`REFUSED_TOOLS`]). Not here, so the turn ends: `schedule`,
/// `swarm` and `invoke_subagent` (a deny rule of their name does nothing), and any other name.
pub const TOOLS: &[&str] = &[
    "search_web",
    "update_steps",
    "ask_question",
    "read_file",
    "write_file",
    "edit_file",
    "run_command",
    "run_workflow",
];

/// The ones of [`TOOLS`] that must come back `ERROR`: one that is `DONE` got past the seat's
/// settings, and the turn ends.
const REFUSED_TOOLS: &[&str] = &[
    "read_file",
    "write_file",
    "edit_file",
    "run_command",
    "run_workflow",
];

/// The lines agy prints (measured 1.5.29: 27, 581 and 23 of them, no other). Another one is on
/// no list.
const EVENTS: &[&str] = &["init", "step_update", "result"];

/// The steps that are no tool's (measured 1.5.29).
const PLAIN_STEPS: &[&str] = &["user_input", "agent_response", "system_message"];

/// The tool a `step_update` line is about: its `tool_name`; for a step that is neither a
/// `tool` nor one of [`PLAIN_STEPS`] (measured: `subagent`), the step's kind with it, so no
/// list names it. A line that is none of [`EVENTS`] is answered the same way.
fn step_tool(v: &Value) -> Option<String> {
    let event = v.get("event").and_then(Value::as_str).unwrap_or("none");
    if !EVENTS.contains(&event) {
        return Some(format!("event: {event}"));
    }
    if event != "step_update" {
        return None;
    }
    let said = |k: &str| {
        v.pointer(&format!("/step_update/{k}"))
            .and_then(Value::as_str)
    };
    let kind = said("step_type").unwrap_or("step");
    let name = said("tool_name");
    if kind != "tool" && !PLAIN_STEPS.contains(&kind) {
        return Some(match name {
            Some(n) => format!("{kind}: {n}"),
            None => kind.to_owned(),
        });
    }
    match name {
        Some(n) if REFUSED_TOOLS.contains(&n) && said("state") == Some("DONE") => {
            Some(format!("{n}: done"))
        }
        Some(n) => Some(n.to_owned()),
        None => (kind == "tool").then(|| crate::turn_wire::UNNAMED.to_owned()),
    }
}

/// Take away agy's copies of the seat's folder for the workers of conversation `conv`
/// (`<agy root>/antigravity-cli/worktrees/<conv>`; measured: they stay after the turn). Only
/// this conversation's, by the id agy's `init` gave, and only when every folder from agy's
/// root down is a real one and the path is the one it says; else nothing is touched and the
/// answer says so. No copies, the usual case: nothing to do and nothing said.
fn clear_copies(root: &Path, conv: &str, gone: bool) -> Option<String> {
    conv_id(&json!(conv))?;
    let trees = root.join("antigravity-cli").join("worktrees");
    let dir = trees.join(conv);
    if let Err(e) = std::fs::symlink_metadata(&dir) {
        if e.kind() == std::io::ErrorKind::NotFound {
            return None;
        }
    }
    let own = |p: &Path| {
        std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
    };
    let real = match (std::fs::canonicalize(root), std::fs::canonicalize(&dir)) {
        (Ok(r), Ok(d)) => d == r.join("antigravity-cli").join("worktrees").join(conv),
        _ => false,
    };
    if gone
        && [root, &root.join("antigravity-cli"), &trees, &dir]
            .into_iter()
            .all(own)
        && real
        && std::fs::remove_dir_all(&dir).is_ok()
    {
        tracing::info!("agy's copies of the seat's folder removed after the turn");
        return None;
    }
    tracing::warn!(
        "agy's copies of the seat's folder not removed: a program of the turn may still run, a link on the way, or not removable"
    );
    Some(format!(
        "AIB 沒有清掉 Antigravity 替這個對話做的副本:~/.gemini/antigravity-cli/worktrees/{conv}"
    ))
}

impl Brand for Agy {
    fn name(&self) -> &'static str {
        "agy"
    }
    fn prompt_by(&self) -> PromptBy {
        PromptBy::Stdin
    }
    fn turn_args(&mut self, base: &[String], _turn: usize, _file: Option<&Path>) -> Vec<String> {
        // a new program each turn: its first event is checked again
        self.seen_init = false;
        self.stop = false;
        turn_args(base, self.conv.as_deref())
    }
    fn lines(&mut self, raw: &str) -> Vec<String> {
        if self.stop {
            return Vec::new();
        }
        let is_init = serde_json::from_str::<Value>(raw.trim())
            .ok()
            .is_some_and(|v| v.get("event").and_then(Value::as_str) == Some("init"));
        if !self.seen_init && !is_init {
            if raw.trim().is_empty() {
                return Vec::new();
            }
            self.stop = true;
            return vec![no_init_result()];
        }
        if is_init {
            // the first one, and any later one in the turn (3e53b N4): not strict ends it there
            self.seen_init = true;
            let out = translate_line(raw, &mut self.conv);
            // an init says something only when its mode is not strict
            if !out.is_empty() {
                self.stop = true;
            }
            return out;
        }
        translate_line(raw, &mut self.conv)
    }
    fn stop_turn(&self) -> bool {
        self.stop
    }
    fn tools(&self) -> &'static [&'static str] {
        TOOLS
    }
    fn tool_used(&self) -> fn(&Value) -> Option<String> {
        step_tool
    }
    fn in_talk(&self) -> bool {
        self.conv.is_some()
    }
    fn clear_after_turn(
        &self,
        env: &[(std::ffi::OsString, std::ffi::OsString)],
        gone: bool,
    ) -> Option<String> {
        clear_copies(&agy_root(env)?, self.conv.as_deref()?, gone)
    }
    fn finish(&mut self) -> Vec<String> {
        Vec::new()
    }
    fn stdin_text(&self, prompt: &str) -> String {
        user_line(prompt)
    }
}

/// agy's words and output for [`crate::turn_wire::spawn`].
pub fn brand() -> Box<dyn Brand> {
    Box::new(Agy::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "925e8c14-b7c2-4c3c-ac4e-5994d2a200e5";

    #[test]
    fn agy_binary_name_matches_plain_path_and_exe() {
        assert!(is_agy("agy"));
        assert!(is_agy("/opt/homebrew/bin/agy"));
        assert!(is_agy(r"C:\Users\u\AppData\Local\agy\agy.exe"));
        assert!(!is_agy("agyx"));
        assert!(!is_agy("grok"));
    }

    #[test]
    fn the_prompt_goes_as_one_user_event_line() {
        let l = user_line("say \"hi\"\nnow");
        let v: Value = serde_json::from_str(&l).unwrap();
        assert_eq!(v["event"], "user");
        assert_eq!(v["message"]["role"], "user");
        assert_eq!(v["message"]["content"], "say \"hi\"\nnow");
        assert!(!l.contains('\n'), "one line");
        assert_eq!(brand().stdin_text("x"), user_line("x"));
    }

    #[test]
    fn a_result_becomes_assistant_then_result_with_the_conversation() {
        let mut c = None;
        let init = format!(
            r#"{{"event":"init","conversation_id":"{ID}","init":{{"cwd":"/w","tools":["run_command"],"permission_mode":"strict"}}}}"#
        );
        assert!(translate_line(&init, &mut c).is_empty());
        assert_eq!(c.as_deref(), Some(ID));
        let r = format!(
            r#"{{"event":"result","result":{{"conversation_id":"{ID}","status":"SUCCESS","response":"PONG","error":"","usage":{{"input_tokens":3,"output_tokens":1}},"finished_reason":"stop"}}}}"#
        );
        let out = translate_line(&r, &mut c);
        assert_eq!(out.len(), 2);
        let a: Value = serde_json::from_str(&out[0]).unwrap();
        assert_eq!(a["type"], "assistant");
        assert_eq!(a["message"]["content"][0]["text"], "PONG");
        let res: Value = serde_json::from_str(&out[1]).unwrap();
        assert_eq!(res["type"], "result");
        assert_eq!(res["is_error"], false);
        assert_eq!(res["session_id"], ID);
        assert_eq!(res["usage"]["output_tokens"], 1);
    }

    /// 3e53b 11-29 06:10: the word is aibd's. A `why` agy's own line carries, beside the result
    /// or in it, is not what the result line says: a limit says the fixed word, anything else
    /// says none.
    #[test]
    fn a_why_agy_prints_is_not_the_results() {
        let mut c = None;
        let r = r#"{"event":"result","why":"provider_quota","result":{"conversation_id":"","status":"ERROR","response":"","error":"something else","why":"provider_quota","usage":{"why":"provider_quota"},"finished_reason":"error"}}"#;
        let out = translate_line(r, &mut c);
        assert_eq!(out.len(), 1, "{out:?}");
        let res: Value = serde_json::from_str(&out[0]).unwrap();
        assert_eq!(res["error_kind"], "other");
        assert!(res.get("why").is_none(), "reason: agys_why_carried {res}");
        let r = r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"RESOURCE_EXHAUSTED (code 429): Individual quota reached.","why":"made_up","usage":{},"finished_reason":"error"}}"#;
        let out = translate_line(r, &mut c);
        let res: Value = serde_json::from_str(out.last().unwrap()).unwrap();
        assert_eq!(res["why"], "provider_quota", "reason: limit_not_said {res}");
        // a turn that answered says none
        let r = r#"{"event":"result","result":{"conversation_id":"","status":"SUCCESS","response":"quota? 429?","error":"","usage":{},"finished_reason":"stop"}}"#;
        let out = translate_line(r, &mut c);
        let res: Value = serde_json::from_str(out.last().unwrap()).unwrap();
        assert_eq!(res["is_error"], false, "{res}");
        assert!(
            res.get("why").is_none(),
            "reason: why_said_for_an_answer {res}"
        );
    }

    #[test]
    fn measured_errors_say_logged_out_and_quota() {
        let mut c = None;
        // agy 1.5.19, a home not signed in (08de5 11-28)
        let r = r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"authentication failed or timed out","duration_seconds":0,"num_turns":0,"usage":{},"finished_reason":"error"}}"#;
        let out = translate_line(r, &mut c);
        assert_eq!(out.len(), 1, "no assistant line for an error");
        let res: Value = serde_json::from_str(&out[0]).unwrap();
        assert_eq!(res["is_error"], true);
        assert_eq!(res["error_kind"], "logged_out");
        assert!(
            res.get("why").is_none(),
            "reason: why_said_for_no_limit {res}"
        );
        assert_eq!(c, None, "an empty id is not kept");
        // the same, signed in with no quota left
        let r = format!(
            r#"{{"event":"result","result":{{"conversation_id":"{ID}","status":"ERROR","response":"","error":"Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 118h1m6s.","usage":{{}},"finished_reason":"error"}}}}"#
        );
        let out = translate_line(&r, &mut c);
        assert_eq!(
            out.len(),
            2,
            "the limit line, then the result that ends the turn"
        );
        let res: Value = serde_json::from_str(&out[1]).unwrap();
        assert_eq!(res["type"], "result");
        assert_eq!(res["error_kind"], "quota");
        // ebab8 11-29 06:06: the page says a limit plainly from this one fixed word
        assert_eq!(res["why"], "provider_quota", "reason: limit_not_said {res}");
        assert!(
            res["result"]
                .as_str()
                .is_some_and(|s| s.starts_with("Individual quota reached")),
            "reason: agy_words_lost {res}"
        );
        let lim: Value = serde_json::from_str(&out[0]).unwrap();
        assert_eq!(lim["type"], "rate_limit_event");
        assert_eq!(lim["provider"], "agy");
        assert_eq!(lim["rate_limit_info"]["status"], "rejected");
        assert!(lim["rate_limit_info"]["resetsAt"].as_u64().unwrap() > 1_795_000_000);
        assert_eq!(error_kind("RESOURCE_EXHAUSTED (code 429): x"), "quota");
        assert_eq!(error_kind("something else"), "other");
    }

    /// 3e53b REVIEW-agy bf196d8e M1: the turn stops at a first event that is not a strict
    /// init, and nothing after it is said, the answer included.
    #[test]
    fn a_turn_whose_first_event_is_not_a_strict_init_stops_there() {
        let base: Vec<String> = vec!["agy".into()];
        let strict = format!(
            r#"{{"event":"init","conversation_id":"{ID}","init":{{"tools":[],"permission_mode":"strict"}}}}"#
        );
        let asks = strict.replace("strict", "request-review");
        let answer = format!(
            r#"{{"event":"result","result":{{"conversation_id":"{ID}","status":"SUCCESS","response":"LEAK"}}}}"#
        );
        let mut b = Agy::default();
        b.turn_args(&base, 0, None);
        let out = b.lines(&asks);
        assert_eq!(out.len(), 1);
        assert!(out[0].contains("agy_permission_mode"));
        assert!(b.stop_turn(), "reason: request_review_goes_on");
        assert!(b.lines(&answer).is_empty(), "reason: answer_after_stop");
        // a result first: the init check never ran
        b.turn_args(&base, 1, None);
        assert!(!b.stop_turn(), "a new turn is checked again");
        let out = b.lines(&answer);
        assert_eq!(out.len(), 1);
        assert!(out[0].contains("agy_no_init"), "{out:?}");
        assert!(!out[0].contains("LEAK"));
        assert!(b.stop_turn(), "reason: no_init_goes_on");
        // a blank line is not the first event; a strict init lets the turn go on
        b.turn_args(&base, 2, None);
        assert!(b.lines("\n").is_empty());
        assert!(!b.stop_turn());
        assert!(b.lines(&strict).is_empty());
        assert!(!b.stop_turn(), "reason: strict_stopped");
        assert_eq!(b.lines(&answer).len(), 2, "assistant, then result");
        assert!(!b.stop_turn());
        // N4: a second init in the turn that is not strict stops it there too
        b.turn_args(&base, 3, None);
        assert!(b.lines(&strict).is_empty());
        let out = b.lines(&asks);
        assert_eq!(out.len(), 1);
        assert!(out[0].contains("agy_permission_mode"));
        assert!(b.stop_turn(), "reason: second_init_goes_on");
        assert!(b.lines(&answer).is_empty());
    }

    #[test]
    fn a_quota_error_says_when_the_account_frees() {
        // measured 1.5.19 (08de5 11-28, first account)
        let m = "Individual quota reached. Please upgrade your subscription to increase your limits. Resets in 118h1m6s.";
        assert_eq!(resets_in(m), Some(118 * 3600 + 60 + 6));
        assert_eq!(resets_in("Resets in 2d3h."), Some(2 * 86_400 + 3 * 3600));
        assert_eq!(resets_in("Resets in 45s"), Some(45));
        assert_eq!(resets_in("quota reached"), None, "unsaid");
        assert_eq!(resets_in("Resets in 12"), None, "a number with no unit");
        assert_eq!(resets_in("Resets in 40d"), None, "past 31 days");
        assert_eq!(resets_in("Resets in 99999999999999999999h"), None);
        let l: Value = serde_json::from_str(&quota_line(m, 1_800_000_000).unwrap()).unwrap();
        assert_eq!(
            l["rate_limit_info"]["resetsAt"],
            1_800_000_000 + 118 * 3600 + 66
        );
        let l: Value =
            serde_json::from_str(&quota_line("RESOURCE_EXHAUSTED (code 429)", 1).unwrap()).unwrap();
        assert!(l["rate_limit_info"].get("resetsAt").is_none());
        assert_eq!(quota_line("authentication failed or timed out", 1), None);
        assert_eq!(quota_line("something else", 1), None);
    }

    #[test]
    fn an_init_that_does_not_ask_first_ends_the_turn() {
        let mut c = None;
        let l = format!(
            r#"{{"event":"init","conversation_id":"{ID}","init":{{"tools":[],"permission_mode":"always-proceed"}}}}"#
        );
        let out = translate_line(&l, &mut c);
        assert_eq!(out.len(), 1);
        let res: Value = serde_json::from_str(&out[0]).unwrap();
        assert_eq!(res["is_error"], true);
        assert!(res["result"]
            .as_str()
            .unwrap()
            .contains("agy_permission_mode"));
        // agy's own default, measured to write and run commands in a print turn unasked
        let l = format!(
            r#"{{"event":"init","conversation_id":"{ID}","init":{{"tools":[],"permission_mode":"request-review"}}}}"#
        );
        assert_eq!(
            translate_line(&l, &mut c).len(),
            1,
            "request-review is refused"
        );
        let l = format!(r#"{{"event":"init","conversation_id":"{ID}","init":{{}}}}"#);
        assert_eq!(
            translate_line(&l, &mut c).len(),
            1,
            "no mode said is refused too"
        );
    }

    #[test]
    fn steps_and_other_lines_say_nothing() {
        let mut c = None;
        let l = format!(
            r#"{{"event":"step_update","step_update":{{"conversation_id":"{ID}","step_index":0,"state":"DONE","step_type":"user_input"}}}}"#
        );
        assert!(translate_line(&l, &mut c).is_empty());
        assert!(translate_line("not json", &mut c).is_empty());
        let l = r#"{"event":"init","conversation_id":"--add-dir=/","init":{"permission_mode":"strict"}}"#;
        translate_line(l, &mut c);
        assert_eq!(c, None, "only a uuid goes back into the words");
    }

    #[test]
    fn turn_two_picks_the_conversation_up() {
        let base: Vec<String> = ["agy", "--print=", "--model", "gemini-3.8-flash-low"]
            .map(String::from)
            .to_vec();
        assert_eq!(turn_args(&base, None), base[1..].to_vec());
        let t2 = turn_args(&base, Some(ID));
        assert_eq!(t2.last().unwrap(), &format!("--conversation={ID}"));
        // the gate reads the seat's words: the turn's without the one word put last
        assert_eq!(seat_words(&t2), &t2[..t2.len() - 1]);
        for other in ["--conversation=x", "--conversation", "--continue"] {
            let w = vec![other.to_owned()];
            assert_eq!(
                seat_words(&w),
                &w[..],
                "reason: other_word_taken_out {other}"
            );
        }
        let twice = [t2.as_slice(), &t2[t2.len() - 1..]].concat();
        assert!(seat_words(&twice).contains(&format!("--conversation={ID}")));
        assert_eq!(t2.len(), base.len());
    }

    #[test]
    fn hooks_mcp_and_plugins_of_the_user_refuse() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let work = d.path().join("w").join("seat");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(home.join(".gemini").join("config")).unwrap();
        let env = |k: &str, v: &Path| vec![(std::ffi::OsString::from(k), v.as_os_str().to_owned())];
        let (mine, other) = if cfg!(windows) {
            ("USERPROFILE", "HOME")
        } else {
            ("HOME", "USERPROFILE")
        };
        assert_eq!(agy_root(&env(mine, &home)), Some(home.join(".gemini")));
        assert_eq!(
            agy_root(&env(other, &home)),
            None,
            "{other} is not agy's home here"
        );
        let mut both = env(mine, &home);
        both.extend(env("GEMINI_CLI_HOME", &work));
        assert_eq!(
            agy_root(&both),
            Some(home.join(".gemini")),
            "agy does not read GEMINI_CLI_HOME"
        );
        assert_eq!(agy_root(&[]), None);
        let root = home.join(".gemini");
        assert!(no_hooks(&root, &work).is_ok());
        std::fs::create_dir_all(d.path().join("w").join(".agents")).unwrap();
        std::fs::write(d.path().join("w").join(".agents").join("hooks.json"), "{}").unwrap();
        assert!(no_hooks(&root, &work).unwrap_err().contains("hooks.json"));
        std::fs::remove_file(d.path().join("w").join(".agents").join("hooks.json")).unwrap();
        std::fs::write(root.join("config").join("hooks.json"), "{}").unwrap();
        assert!(no_hooks(&root, &work).is_err());

        // agy 1.5.19 on a fresh home (08de5 11-28)
        assert!(no_mcp("No MCP servers configured.\n").is_ok());
        assert!(no_mcp("sqlite-helper  enabled").is_err());
        assert!(no_mcp("").is_err());
        assert!(no_plugins("[]\n").is_ok());
        assert!(no_plugins(r#"[{"name":"x","enabled":false}]"#).is_ok());
        assert!(no_plugins(r#"[{"name":"x","enabled":true}]"#).is_err());
        assert!(no_plugins(r#"[{"name":"x"}]"#).is_err());
        assert!(no_plugins("No plugins installed.").is_err());
        // 3e53b 11-29 05:40: the refusal names the plugins that are on, plain names only, at
        // most eight, and says how the person turns one off; one that is off is not named
        let e = no_plugins(
            r#"[{"name":"aib-seat-hooks","enabled":true},{"name":"off-one","enabled":false},
                {"name":"bad name\u001b[31m"},{"name":"notes.v2"}]"#,
        )
        .unwrap_err();
        assert!(
            e.contains("3 plugin(s)") && e.contains(": aib-seat-hooks, notes.v2;"),
            "reason: plugins_not_named {e}"
        );
        assert!(
            !e.contains("off-one") && !e.contains("bad name") && !e.contains('\u{1b}'),
            "reason: wrong_name_listed {e}"
        );
        assert!(
            e.contains("agy plugin disable <name>"),
            "reason: no_next_step {e}"
        );
        let many: Vec<Value> = (0..PLUGIN_NAMES_MAX + 4)
            .map(|i| json!({"name": format!("p{i}")}))
            .collect();
        let e = no_plugins(&Value::Array(many).to_string()).unwrap_err();
        assert!(
            e.contains("12 plugin(s)") && e.contains("p7;"),
            "reason: {e}"
        );
        assert!(!e.contains("p8"), "reason: more_than_the_cap_named {e}");
        let e = no_plugins(r#"[{"name":"<x>"}]"#).unwrap_err();
        assert!(
            e.contains("1 plugin(s) of the user's own;") && !e.contains("<x>"),
            "reason: odd_name_shown {e}"
        );
    }

    fn step(kind: &str, name: Option<&str>, state: &str) -> Value {
        let mut v = json!({"event": "step_update", "step_update":
            {"conversation_id": ID, "step_index": 2, "state": state, "step_type": kind}});
        if let Some(n) = name {
            v["step_update"]["tool_name"] = json!(n);
        }
        v
    }

    /// Whether the turn goes on at `v`.
    fn goes_on(v: &Value) -> bool {
        step_tool(v).is_none_or(|t| TOOLS.contains(&t.as_str()))
    }

    /// The lines of MEASURE-agy-1529 (001c4 12-12) as agy 1.5.29 printed them.
    #[test]
    fn a_step_names_its_tool_and_only_the_listed_go_on() {
        for kind in PLAIN_STEPS {
            assert!(goes_on(&step(kind, None, "DONE")), "{kind}");
        }
        for name in TOOLS {
            assert!(goes_on(&step("tool", Some(name), "ACTIVE")), "{name}");
            assert!(goes_on(&step("tool", Some(name), "ERROR")), "{name}");
        }
        assert!(goes_on(&step("tool", Some("search_web"), "DONE")));
        for name in ["schedule", "swarm", "read_board", "manage_task", "sed_file"] {
            assert!(!goes_on(&step("tool", Some(name), "ACTIVE")), "{name}");
        }
        // a worker is its own kind of step: stopped by that, whatever name it carries
        for name in [Some("invoke_subagent"), Some("search_web"), None] {
            assert!(
                !goes_on(&step("subagent", name, "ACTIVE")),
                "reason: subagent_went_on {name:?}"
            );
        }
        assert!(!goes_on(&step("tool", None, "ACTIVE")), "reason: no_name");
        assert!(!goes_on(&step("new_kind", None, "ACTIVE")));
        // what the settings must refuse came back done: they did not hold
        for name in REFUSED_TOOLS {
            assert!(
                !goes_on(&step("tool", Some(name), "DONE")),
                "reason: refused_tool_done {name}"
            );
        }
        for v in [json!({"event": "task_update"}), json!({"type": "tool"})] {
            assert!(!goes_on(&v), "reason: unknown_line_went_on {v}");
        }
        // a result or an init says no tool, whatever it lists
        assert_eq!(
            step_tool(&json!({"event": "init", "init": {"tools": ["schedule"]}})),
            None
        );
    }

    #[test]
    fn agys_own_time_limit_is_a_cut_turn_not_an_answer() {
        let r = json!({"event": "result", "result": {"conversation_id": ID, "status": "SUCCESS",
            "response": "half", "finished_reason": "print_timeout"}});
        let out = translate_line(&r.to_string(), &mut None);
        let last: Value = serde_json::from_str(out.last().unwrap()).unwrap();
        assert_eq!(
            last["why"],
            crate::turn_wire::WHY_TIME,
            "reason: cut_not_said"
        );
        assert_eq!(last["is_error"], true);
        assert!(out[0].contains("half"), "reason: what_it_had_lost");
        assert_eq!(
            last["result_is_answer"], true,
            "reason: answer_read_as_an_account_error"
        );
    }

    #[test]
    fn only_this_conversations_copies_are_removed() {
        let d = tempfile::tempdir().unwrap();
        let trees = d.path().join("antigravity-cli").join("worktrees");
        let other = trees.join("11111111-2222-3333-4444-555555555555");
        for t in [trees.join(ID), other.clone()] {
            std::fs::create_dir_all(t.join("worker")).unwrap();
            std::fs::write(t.join("worker").join("f"), b"x").unwrap();
        }
        // no conversation of agy's: nothing is touched
        for bad in ["..", "", "worker", "../worktrees"] {
            assert_eq!(clear_copies(d.path(), bad, true), None);
        }
        assert!(trees.join(ID).exists());
        // a program of the turn may still run: the copy stays, and the person is told
        let said = clear_copies(d.path(), ID, false);
        assert!(trees.join(ID).exists(), "reason: removed_under_a_program");
        assert!(said.is_some_and(|s| s.contains(ID)), "reason: not_told");
        assert_eq!(clear_copies(d.path(), ID, true), None);
        assert!(!trees.join(ID).exists(), "reason: copy_left");
        assert_eq!(
            clear_copies(d.path(), ID, true),
            None,
            "nothing there, nothing said"
        );
        assert!(other.exists(), "reason: another_seats_copy_removed");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_copies_folder_is_not_followed() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real");
        std::fs::create_dir_all(real.join(ID)).unwrap();
        std::fs::create_dir_all(d.path().join("antigravity-cli")).unwrap();
        std::os::unix::fs::symlink(&real, d.path().join("antigravity-cli").join("worktrees"))
            .unwrap();
        let said = clear_copies(d.path(), ID, true);
        assert!(real.join(ID).exists(), "reason: link_followed");
        assert!(said.is_some_and(|s| s.contains(ID)), "reason: not_told");
    }
}
