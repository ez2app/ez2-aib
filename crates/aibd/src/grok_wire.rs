//! AP31 (`grok` 1.0.70): aibd speaking to `grok` turn-by-turn over `--output-format
//! streaming-json` (`-s <uuid>` on turn 1, `-r <uuid>` on later turns, persona prepended via
//! `--prompt-file` so nothing sensitive appears in `argv` / `ps`).
//!
//! Translates `grok` stdout `streaming-json` lines (`text`, `usage`, `end`, `error`) into
//! Claude-compatible `stream-json` lines (`assistant`, `result`) so `ctl`, `usage`,
//! `session_output`, and the web UI read them uniformly.

use crate::turn_wire::{Brand, PromptBy};
use serde_json::{json, Value};
use std::path::Path;

/// Whether `prog` is the `grok` binary: `grok`, `/…/grok`, `grok.exe`, or the file grok's own
/// installer keeps and links `grok` to, `grok-<version>-<platform>`
/// (`~/.grok/downloads/grok-1.0.70-macos-aarch64`). The gate asks this of the real path
/// ([`crate::sessions::admit`] runs what the link names): with the plain name only, a grok
/// installed its maker's way started with none of grok's checks and as a program that stays
/// open, and never answered (Andy 11-29 04:3x, n=60).
pub fn is_grok(prog: &str) -> bool {
    let base = prog.rsplit(['/', '\\']).next().unwrap_or(prog);
    let stem = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base);
    if stem.eq_ignore_ascii_case("grok") {
        return true;
    }
    let versioned = stem
        .get(..5)
        .filter(|head| head.eq_ignore_ascii_case("grok-"))
        .and_then(|_| stem.get(5..));
    versioned.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// The switches grok's own documentation gives for what it takes over from other programs'
/// set-up in the user's home (grok 1.0.70, "Harness compatibility": `[compat.claude]` and
/// `[compat.cursor]`, each cell also an environment variable; "env var > config.toml > default
/// (on)"). A grok seat gets every one turned off: Claude Code's and Cursor's MCP servers and
/// hooks are programs grok would start outside the seat's sandbox, and none of them is the
/// seat's (Andy's n=61 try 11-29: a Grok seat refused for 2 MCP servers and 2 hooks it would
/// load; 3e53b 05:31: only the maker's own switches, no folder moved, no login file copied).
/// What grok keeps in its own folder (`~/.grok/hooks`, its plugins) has no such switch and is
/// still refused by the listing below.
pub const COMPAT_OFF: [&str; 10] = [
    "GROK_CLAUDE_SKILLS_ENABLED",
    "GROK_CLAUDE_RULES_ENABLED",
    "GROK_CLAUDE_AGENTS_ENABLED",
    "GROK_CLAUDE_MCPS_ENABLED",
    "GROK_CLAUDE_HOOKS_ENABLED",
    "GROK_CURSOR_SKILLS_ENABLED",
    "GROK_CURSOR_RULES_ENABLED",
    "GROK_CURSOR_AGENTS_ENABLED",
    "GROK_CURSOR_MCPS_ENABLED",
    "GROK_CURSOR_HOOKS_ENABLED",
];

/// The value that turns a [`COMPAT_OFF`] switch off (grok counts `0`, `false`, `off`, `no` as
/// not set; these cells are booleans).
pub const COMPAT_OFF_VALUE: &str = "false";

/// Whether `(k, v)` is one of the entries aibd itself gives a grok seat ([`compat_off`]): the
/// gate lets these through whatever the policy's env list names, as a copilot seat's own.
pub fn compat_entry(k: &str, v: &str) -> bool {
    v == COMPAT_OFF_VALUE && COMPAT_OFF.contains(&k)
}

/// `env` with every [`COMPAT_OFF`] switch off: whatever a request said for one of those names
/// (any case) is dropped, aibd's own value put in. A seat cannot turn one back on.
pub fn compat_off(env: &mut Vec<(String, String)>) {
    env.retain(|(k, _)| !COMPAT_OFF.iter().any(|n| k.eq_ignore_ascii_case(n)));
    env.extend(
        COMPAT_OFF
            .iter()
            .map(|n| ((*n).to_owned(), COMPAT_OFF_VALUE.to_owned())),
    );
}

/// Whether the environment a grok program is about to start with has every [`COMPAT_OFF`]
/// switch off: each name is there, and every entry of that name, in any case (Windows has one
/// name whatever its case), has aibd's value (3e53b 05:36 on 0c7fa17e89: a second entry of the
/// same name with another value is not "off", whichever the program would take). The gate asks
/// it of the very environment it reads grok's listing with and the seat's program starts with.
pub fn compat_is_off(env: &[(std::ffi::OsString, std::ffi::OsString)]) -> bool {
    COMPAT_OFF.iter().all(|n| {
        let mut same = env
            .iter()
            .filter(|(k, _)| k.to_str().is_some_and(|k| k.eq_ignore_ascii_case(n)))
            .peekable();
        same.peek().is_some() && same.all(|(_, v)| v.to_str() == Some(COMPAT_OFF_VALUE))
    })
}

/// What `grok inspect --json` (1.0.70) lists that would run in a safe seat: none may be there.
/// MCP servers and LSP servers are programs grok starts outside the seat's sandbox; hooks run
/// commands; an enabled plugin brings any of them. `Err` says which, with how many; a listing
/// that is not a JSON object, or lacks one of these keys, is refused too (08de5 11-25: grok
/// on this Mac lists 2 MCP servers from ~/.cursor/mcp.json, 2 hooks and 4 plugins from
/// ~/.claude/plugins, 2 LSP servers, with no flag to turn them off).
pub fn nothing_loaded(listed: &str) -> Result<(), String> {
    let v: Value = serde_json::from_str(listed.trim())
        .map_err(|_| "its set-up listing could not be read".to_owned())?;
    let mut found = Vec::new();
    // a key this listing did not have when it was read (1.0.70, 08de5 11-25) that is not
    // empty: something grok loads now that nobody looked at (3e53b REVIEW-grok L2)
    let top = v.as_object().ok_or("its set-up listing is not an object")?;
    for (key, val) in top {
        let empty = match val {
            Value::Null | Value::Bool(false) => true,
            Value::Array(a) => a.is_empty(),
            Value::Object(o) => o.is_empty(),
            Value::String(s) => s.is_empty(),
            _ => false,
        };
        if !INSPECT_KEYS.contains(&key.as_str()) && !empty {
            found.push(format!(
                "{} (not known to aibd)",
                key.chars().take(40).collect::<String>()
            ));
        }
    }
    for key in ["mcpServers", "hooks", "lspServers"] {
        let n = v
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("its set-up listing has no {key}"))?
            .len();
        if n > 0 {
            found.push(format!("{key} {n}"));
        }
    }
    let on = v
        .get("plugins")
        .and_then(Value::as_array)
        .ok_or("its set-up listing has no plugins")?
        .iter()
        .filter(|p| p.get("enabled").and_then(Value::as_bool) != Some(false))
        .count();
    if on > 0 {
        found.push(format!("plugins {on}"));
    }
    if found.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "grok would load the user's own {}; turn them off for grok first",
            found.join(", ")
        ))
    }
}

pub use crate::turn_wire::{turn_prompt, user_text};

/// The top-level keys `grok inspect --json` printed on 1.0.70 (08de5 11-25, this Mac signed in).
pub const INSPECT_KEYS: &[&str] = &[
    "grokVersion",
    "channel",
    "updateChannel",
    "cwd",
    "projectRoot",
    "projectTrusted",
    "projectInstructions",
    "permissions",
    "loginPolicy",
    "hooks",
    "skills",
    "agents",
    "plugins",
    "marketplaces",
    "mcpServers",
    "lspServers",
    "configSources",
    "experiments",
    "externalCompat",
    "configWarnings",
];

/// Translate one `grok --output-format streaming-json` line into zero or one
/// Claude-compatible `stream-json` JSON line (without trailing newline).
pub fn translate_line(raw: &str, buf: &mut String) -> Option<String> {
    let v: Value = serde_json::from_str(raw.trim()).ok()?;
    match v.get("type").and_then(Value::as_str)? {
        "text" => {
            if let Some(d) = v.get("data").and_then(Value::as_str) {
                buf.push_str(d);
            }
            None
        }
        "end" => {
            let text = std::mem::take(buf);
            let usage = v.get("usage").cloned().unwrap_or_else(|| json!({}));
            let is_err = v
                .get("stopReason")
                .and_then(Value::as_str)
                .is_some_and(|r| r == "error");
            let mut out = json!({
                "type": "result",
                "subtype": if is_err { "error" } else { "success" },
                "is_error": is_err,
                "result": text,
                "usage": usage,
            });
            if let Some(sid) = v.get("sessionId").and_then(Value::as_str) {
                out["session_id"] = json!(sid);
            }
            Some(out.to_string())
        }
        "error" => {
            let msg = v
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("grok error");
            Some(
                json!({
                    "type": "result",
                    "subtype": "error",
                    "is_error": true,
                    "result": msg,
                })
                .to_string(),
            )
        }
        _ => None,
    }
}

/// Wrap accumulated assistant text into one Claude-style `assistant` event line if non-empty.
pub fn assistant_line(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    Some(
        json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [{"type": "text", "text": text}]
            }
        })
        .to_string(),
    )
}

/// Build `grok` args for turn `turn_idx` (`0` keeps `-s`, later turns switch to `-r`) and
/// append `--prompt-file <path>`.
pub fn turn_args(base_argv: &[String], turn_idx: usize, prompt_file: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(base_argv.len() + 2);
    for arg in base_argv.iter().skip(1) {
        if turn_idx > 0 && arg == "-s" {
            out.push("-r".to_owned());
        } else {
            out.push(arg.clone());
        }
    }
    out.push("--prompt-file".to_owned());
    out.push(prompt_file.to_owned());
    out
}

/// grok as a [`Brand`] of [`crate::turn_wire`]: the prompt in a private file
/// (`--prompt-file`), `-s` on turn 1 and `-r` after; its `text` pieces gathered into one
/// `assistant` line said before the `result`.
#[derive(Default)]
struct Grok {
    text: String,
}

impl Brand for Grok {
    fn name(&self) -> &'static str {
        "grok"
    }
    fn prompt_by(&self) -> PromptBy {
        PromptBy::File
    }
    fn turn_args(&mut self, base: &[String], turn: usize, file: Option<&Path>) -> Vec<String> {
        let file = file
            .map(|f| f.to_string_lossy().into_owned())
            .unwrap_or_default();
        turn_args(base, turn, &file)
    }
    fn lines(&mut self, raw: &str) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(v) = serde_json::from_str::<Value>(raw.trim()) {
            if matches!(v.get("type").and_then(Value::as_str), Some("end" | "error")) {
                out.extend(assistant_line(&self.text));
            }
        }
        out.extend(translate_line(raw, &mut self.text));
        out
    }
    fn finish(&mut self) -> Vec<String> {
        assistant_line(&std::mem::take(&mut self.text))
            .into_iter()
            .collect()
    }
}

/// grok's words and output for [`crate::turn_wire::spawn`].
pub fn brand() -> Box<dyn Brand> {
    Box::new(Grok::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3e53b 11-29 05:31: a grok seat's environment turns off every cell grok documents for
    /// Claude Code's and Cursor's set-up, with aibd's own value; a request's value for one of
    /// them (any case) is dropped; one missing or with another value is not "off".
    #[test]
    fn a_grok_seat_turns_off_what_grok_takes_from_other_programs() {
        assert_eq!(COMPAT_OFF.len(), 10);
        for tool in ["CLAUDE", "CURSOR"] {
            for cell in ["SKILLS", "RULES", "AGENTS", "MCPS", "HOOKS"] {
                let name = format!("GROK_{tool}_{cell}_ENABLED");
                assert!(
                    COMPAT_OFF.contains(&name.as_str()),
                    "reason: cell_left_on {name}"
                );
            }
        }
        let mut env = vec![
            ("GROK_CLAUDE_HOOKS_ENABLED".to_owned(), "true".to_owned()),
            ("grok_cursor_mcps_enabled".to_owned(), "1".to_owned()),
            ("AIB_SEAT_ID".to_owned(), "seat_1".to_owned()),
        ];
        compat_off(&mut env);
        assert_eq!(env.len(), 11, "reason: requests_value_kept {env:?}");
        assert_eq!(env[0].0, "AIB_SEAT_ID", "reason: another_name_dropped");
        assert!(
            env[1..].iter().all(|(k, v)| compat_entry(k, v)),
            "reason: not_aibds_value {env:?}"
        );
        assert!(!compat_entry("GROK_CLAUDE_HOOKS_ENABLED", "true"));
        assert!(!compat_entry("GROK_HOME", COMPAT_OFF_VALUE));
        let os = |e: &[(String, String)]| -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
            e.iter().map(|(k, v)| (k.into(), v.into())).collect()
        };
        assert!(compat_is_off(&os(&env)), "reason: off_not_seen");
        // a second entry of one name, in any case, with another value: not off
        for other in ["GROK_CURSOR_HOOKS_ENABLED", "grok_cursor_hooks_enabled"] {
            let mut twice = env.clone();
            twice.push((other.to_owned(), "true".to_owned()));
            assert!(
                !compat_is_off(&os(&twice)),
                "reason: second_entry_on_is_off {other}"
            );
            let mut first = vec![(other.to_owned(), "true".to_owned())];
            first.extend(env.clone());
            assert!(
                !compat_is_off(&os(&first)),
                "reason: first_entry_on_is_off {other}"
            );
        }
        for gone in 1..env.len() {
            let mut less = env.clone();
            less.remove(gone);
            assert!(
                !compat_is_off(&os(&less)),
                "reason: one_missing_is_off {gone}"
            );
            let mut on = env.clone();
            on[gone].1 = "true".to_owned();
            assert!(!compat_is_off(&os(&on)), "reason: one_on_is_off {gone}");
        }
    }

    #[test]
    fn grok_binary_name_matches_plain_and_path() {
        assert!(is_grok("grok"));
        assert!(is_grok("/Users/u/.local/bin/grok"));
        assert!(is_grok(r"C:\bin\grok.exe"));
        assert!(!is_grok("claude"));
        // the file its installer links `grok` to (Andy's Mac 11-29), and names that only start alike
        assert!(
            is_grok("/Users/u/.grok/downloads/grok-1.0.70-macos-aarch64"),
            "reason: installer_file_not_grok"
        );
        assert!(is_grok(
            r"C:\Users\u\.grok\downloads\grok-1.0.70-windows-x64.exe"
        ));
        for other in [
            "grok-helper",
            "grokx",
            "grok-",
            "groks-1.0",
            "gro",
            "grøk-1",
        ] {
            assert!(!is_grok(other), "reason: taken_as_grok {other}");
        }
    }

    #[test]
    fn extracts_user_text_and_prepends_persona_only_on_first_turn() {
        let line = br#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"hello"}]}}"#;
        let t = user_text(line).unwrap();
        assert_eq!(t, "hello");
        assert_eq!(
            turn_prompt(Some("You are A."), &t, true),
            "You are A.\n\nhello"
        );
        assert_eq!(turn_prompt(Some("You are A."), &t, false), "hello");
    }

    #[test]
    fn translates_streaming_json_text_and_end_to_result() {
        let mut buf = String::new();
        assert_eq!(
            translate_line(r#"{"type":"text","data":"HE"}"#, &mut buf),
            None
        );
        assert_eq!(
            translate_line(r#"{"type":"text","data":"LLO"}"#, &mut buf),
            None
        );
        assert_eq!(
            assistant_line(&buf).as_deref(),
            Some(
                r#"{"message":{"content":[{"text":"HELLO","type":"text"}],"role":"assistant"},"type":"assistant"}"#
            )
        );
        let res = translate_line(
            r#"{"type":"end","stopReason":"end_turn","sessionId":"abc","usage":{"input_tokens":10}}"#,
            &mut buf,
        )
        .unwrap();
        let v: Value = serde_json::from_str(&res).unwrap();
        assert_eq!(v["type"], "result");
        assert_eq!(v["is_error"], false);
        assert_eq!(v["result"], "HELLO");
        assert_eq!(v["session_id"], "abc");
        assert_eq!(v["usage"]["input_tokens"], 10);
        assert!(buf.is_empty());
    }

    #[test]
    fn turn_args_switches_s_to_r_after_first_turn() {
        let base = vec![
            "grok".to_owned(),
            "--output-format".to_owned(),
            "streaming-json".to_owned(),
            "-s".to_owned(),
            "0f1e2d3c-4b5a-4968-8776-655443322110".to_owned(),
        ];
        let t0 = turn_args(&base, 0, "/tmp/p0.txt");
        assert!(t0
            .windows(2)
            .any(|w| w == ["-s", "0f1e2d3c-4b5a-4968-8776-655443322110"]));
        assert_eq!(&t0[t0.len() - 2..], ["--prompt-file", "/tmp/p0.txt"]);
        let t1 = turn_args(&base, 1, "/tmp/p1.txt");
        assert!(t1
            .windows(2)
            .any(|w| w == ["-r", "0f1e2d3c-4b5a-4968-8776-655443322110"]));
        assert!(!t1.iter().any(|w| w == "-s"));
    }

    /// grok 1.0.70 `inspect --json` on andymini-class Mac (08de5 11-25, trimmed to the keys read).
    const INSPECT_LOADED: &str = r#"{"grokVersion":"1.0.70","mcpServers":[{"name":"notebooks","transport":"stdio","target":"node","source":{"type":"mcpJson","path":"/Users/u/.cursor/mcp.json"},"compatibilityStatus":"enabled","vendor":"cursor"}],"hooks":[{"event":"(plugin)","hookType":"file","target":"/Users/u/.claude/plugins/cache/x/hooks/hooks.json"}],"plugins":[{"name":"rust-analyzer-lsp","scope":"user","enabled":true},{"name":"off","enabled":false}],"lspServers":[{"name":"rust-analyzer","command":"rust-analyzer","args":[]}],"skills":[{"name":"a"}]}"#;

    #[test]
    fn a_grok_that_would_load_the_users_own_set_up_is_refused() {
        let e = nothing_loaded(INSPECT_LOADED).unwrap_err();
        for part in ["mcpServers 1", "hooks 1", "lspServers 1", "plugins 1"] {
            assert!(e.contains(part), "reason: {part}_not_said {e}");
        }
        let empty = r#"{"mcpServers":[],"hooks":[],"lspServers":[],"plugins":[{"name":"off","enabled":false}],"skills":[{"name":"a"}]}"#;
        assert_eq!(nothing_loaded(empty), Ok(()));
        for key in ["mcpServers", "hooks", "lspServers"] {
            let mut v: Value = serde_json::from_str(empty).unwrap();
            v[key] = json!([{"name": "x"}]);
            assert!(
                nothing_loaded(&v.to_string()).is_err(),
                "reason: {key}_opened"
            );
            v.as_object_mut().unwrap().remove(key);
            assert!(
                nothing_loaded(&v.to_string()).is_err(),
                "reason: no_{key}_opened"
            );
        }
        let mut v: Value = serde_json::from_str(empty).unwrap();
        v["plugins"] = json!([{"name": "p"}]);
        assert!(
            nothing_loaded(&v.to_string()).is_err(),
            "reason: plugin_without_enabled_opened"
        );
        // 3e53b L2: a key the measured listing did not have, not empty: refused; empty: not
        let mut v: Value = serde_json::from_str(empty).unwrap();
        v["commands"] = json!([{"name": "run", "shell": "x"}]);
        let e = nothing_loaded(&v.to_string()).unwrap_err();
        assert!(
            e.contains("commands (not known to aibd)"),
            "reason: unknown_key_opened {e}"
        );
        v["commands"] = json!([]);
        v["newFlag"] = Value::Null;
        assert_eq!(
            nothing_loaded(&v.to_string()),
            Ok(()),
            "reason: empty_unknown_refused"
        );
        for bad in ["", "not json", "[]"] {
            assert!(
                nothing_loaded(bad).is_err(),
                "reason: unread_listing_opened {bad}"
            );
        }
    }
}
