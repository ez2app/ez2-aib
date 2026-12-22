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
pub const COMPAT_OFF: [&str; 13] = [
    "GROK_CLAUDE_SKILLS_ENABLED",
    "GROK_CLAUDE_RULES_ENABLED",
    "GROK_CLAUDE_AGENTS_ENABLED",
    "GROK_CLAUDE_MCPS_ENABLED",
    "GROK_CLAUDE_HOOKS_ENABLED",
    "GROK_CLAUDE_SESSIONS_ENABLED",
    "GROK_CURSOR_SKILLS_ENABLED",
    "GROK_CURSOR_RULES_ENABLED",
    "GROK_CURSOR_AGENTS_ENABLED",
    "GROK_CURSOR_MCPS_ENABLED",
    "GROK_CURSOR_HOOKS_ENABLED",
    "GROK_CURSOR_SESSIONS_ENABLED",
    "GROK_CODEX_SESSIONS_ENABLED",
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

/// Whether leaving out of the count what grok's own listing says the [`COMPAT_OFF`] switches
/// turned off is proven for grok 1.0.70. It is not (3e53b 11-29 05:48). Measured in a home of
/// its own with a stand-in hook and stand-in MCP servers (08de5 11-29, PLAN-n60four r21):
/// with the switches off the listing says each cell `enabled: false`, `source: "env"`, and
/// still lists Claude Code's and Cursor's entries, marked `disabled: true`,
/// `compatibilityStatus: "disabled"`; with them on, a turn ran the hook and started both
/// servers. That a turn with them off runs none was not seen (a turn needs a login). What
/// the listing says of itself is a setting, not proof of what runs: until a turn is seen to
/// run none, a grok seat on a computer with Claude Code's or Cursor's set-up stays refused.
/// The proof is of one version and one file (its sha256): another grok is measured again.
pub const PROVEN_1_0_70: bool = false;

/// The home whose `.claude` and `.cursor` entries [`nothing_loaded_in`] may leave out for a
/// grok starting with `env`: none while [`PROVEN_1_0_70`] is not so; else `HOME`
/// (`USERPROFILE` on Windows) of `env`, when absolute.
pub fn deduct_home(env: &[(std::ffi::OsString, std::ffi::OsString)]) -> Option<std::path::PathBuf> {
    if !PROVEN_1_0_70 {
        return None;
    }
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env.iter()
        .find(|(k, _)| k.to_str().is_some_and(|k| k.eq_ignore_ascii_case(name)))
        .map(|(_, v)| std::path::PathBuf::from(v))
        .filter(|h| h.is_absolute())
}

/// Whether the listing says every [`COMPAT_OFF`] cell is off, and off by the environment:
/// each of the ten `(vendor, surface)` cells is there, and every cell of that name is
/// `enabled: false` with `source: "env"` (3e53b 05:48 第 1 條). One cell on, off by a file, or
/// missing: nothing is left out of the count.
fn cells_off_by_env(v: &Value) -> bool {
    let Some(cells) = v.pointer("/externalCompat/cells").and_then(Value::as_array) else {
        return false;
    };
    ["claude", "cursor"].iter().all(|vendor| {
        ["skills", "rules", "agents", "mcps", "hooks"]
            .iter()
            .all(|surface| {
                let mut same = cells
                    .iter()
                    .filter(|c| c["vendor"] == *vendor && c["surface"] == *surface)
                    .peekable();
                same.peek().is_some() && same.all(|c| c["enabled"] == false && c["source"] == "env")
            })
    })
}

/// Whether the listed entry `e` is one the switches turned off: its `vendor` is Claude Code or
/// Cursor, it is `disabled: true` and `compatibilityStatus: "disabled"` both (one without the
/// other counts, 第 4 條), and its source's real path is inside that vendor's own place in
/// `home` (`.claude/` or `.claude.json`; `.cursor/`). A path that does not resolve, or
/// resolves outside (a link), counts (第 2 條); an entry with no source path counts, and so
/// does one from `.claude/plugins/` (a plugin's own files: no switch turns a plugin off).
fn turned_off(e: &Value, home: &Path) -> bool {
    if e["disabled"] != true || e["compatibilityStatus"] != "disabled" {
        return false;
    }
    let Some(path) = e.pointer("/source/path").and_then(Value::as_str) else {
        return false;
    };
    let (Ok(real), Ok(home)) = (std::fs::canonicalize(path), std::fs::canonicalize(home)) else {
        return false;
    };
    match e["vendor"].as_str() {
        Some("claude") => {
            let own = home.join(".claude");
            // a plugin's files are under `.claude` too, and no switch turns a plugin off: what
            // comes from there counts, whatever the listing calls it (3e53b 05:52 N1)
            let in_own = real.starts_with(&own) && !real.starts_with(own.join("plugins"));
            in_own || real == home.join(".claude.json")
        }
        Some("cursor") => real.starts_with(home.join(".cursor")),
        _ => false,
    }
}

/// `listed` without the MCP servers and hooks grok's listing says the [`COMPAT_OFF`] switches
/// turned off ([`cells_off_by_env`], [`turned_off`]), when `deduct` gives the user's home
/// ([`deduct_home`]: `None` today, so the listing is as it came). A listing that is not read,
/// or whose cells are not all off by the environment, is as it came too: nothing is left out
/// on a guess. LSP servers and plugins have no such switch and are never taken out.
pub fn without_turned_off(listed: &str, deduct: Option<&Path>) -> String {
    let Some(home) = deduct else {
        return listed.to_owned();
    };
    let Ok(mut v) = serde_json::from_str::<Value>(listed.trim()) else {
        return listed.to_owned();
    };
    if !cells_off_by_env(&v) {
        return listed.to_owned();
    }
    for key in ["mcpServers", "hooks"] {
        if let Some(a) = v.get_mut(key).and_then(Value::as_array_mut) {
            a.retain(|e| !turned_off(e, home));
        }
    }
    v.to_string()
}

/// [`nothing_loaded`] of [`without_turned_off`].
pub fn nothing_loaded_in(listed: &str, deduct: Option<&Path>) -> Result<(), String> {
    nothing_loaded(&without_turned_off(listed, deduct))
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
            if is_err {
                // the answer so far, not words of an error: nothing is read from it
                out["result_is_answer"] = json!(true);
            }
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

/// Build `grok` CLI flags for a sandboxed `work` seat (`DESIGN-grok-work-001c4-1214` §C).
pub fn work_args(base: &[String], state_dir: &Path) -> Vec<String> {
    let mut out = base.to_vec();
    let leader_sock = state_dir.join("leader.sock").to_string_lossy().into_owned();
    for flag in [
        "--no-subagents".to_owned(),
        "--disable-web-search".to_owned(),
        "--no-memory".to_owned(),
        "--permission-mode".to_owned(),
        "dontAsk".to_owned(),
        "--leader-socket".to_owned(),
        leader_sock,
    ] {
        if !out.contains(&flag) {
            out.push(flag);
        }
    }
    out
}

/// Build environment overrides for a `grok` `work` seat (`GROK_AUTH_PATH`, `HTTPS_PROXY`,
/// `OTEL_SDK_DISABLED`, and all 13 `COMPAT_OFF` switches).
pub fn work_env(env: &mut Vec<(String, String)>, auth_path: &Path, tunnel_port: u16) {
    compat_off(env);
    let drop_keys = [
        "GROK_AUTH_PATH",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "OTEL_SDK_DISABLED",
        "HOME",
        "TMPDIR",
    ];
    env.retain(|(k, _)| !drop_keys.iter().any(|d| k.eq_ignore_ascii_case(d)));
    if let Some(state_dir) = auth_path.parent() {
        env.push(("HOME".to_owned(), state_dir.to_string_lossy().into_owned()));
        env.push((
            "TMPDIR".to_owned(),
            state_dir.join("tmp").to_string_lossy().into_owned(),
        ));
    }
    env.push((
        "GROK_AUTH_PATH".to_owned(),
        auth_path.to_string_lossy().into_owned(),
    ));
    let proxy = format!("http://127.0.0.1:{tunnel_port}");
    env.push(("HTTPS_PROXY".to_owned(), proxy.clone()));
    env.push(("HTTP_PROXY".to_owned(), proxy));
    env.push((
        "SSL_CERT_FILE".to_owned(),
        "/private/etc/ssl/cert.pem".to_owned(),
    ));
    env.push(("OTEL_SDK_DISABLED".to_owned(), "true".to_owned()));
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

/// The one tool a grok safe seat's turns were seen to use (08de5 11-25, grok 1.0.70 with the
/// seat's words, EVIDENCE-brand-grok): xAI's own search of X posts, by the name its `tool_call`
/// line gives. Nothing on this machine; the seat's words take every other tool away.
const SEEN_TOOLS: &[&str] = &["X search:"];

/// The tool a `tool_call` line names.
fn tool_call(line: &Value) -> Option<String> {
    (line.get("type").and_then(Value::as_str) == Some("tool_call")).then(|| {
        line.get("toolName")
            .and_then(Value::as_str)
            .unwrap_or(crate::turn_wire::UNNAMED)
            .to_owned()
    })
}

/// grok as a [`Brand`] of [`crate::turn_wire`]: the prompt in a private file
/// (`--prompt-file`), `-s` on turn 1 and `-r` after; its `text` pieces gathered into one
/// `assistant` line said before the `result`.
#[derive(Default)]
struct Grok {
    text: String,
    /// The conversation is there: a turn of it said something. Until then a turn begins one.
    made: bool,
    /// Its id, when it is not the one the seat was started with.
    id: Option<String>,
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
        // a first turn that said nothing may or may not have left its conversation behind: `-r`
        // of one that is not there fails, and so does `-s` of one that is. A new id is neither
        if turn > 0 && !self.made {
            self.id = crate::seats::new_uuid().ok().or(self.id.take());
        }
        let mut words = base.to_vec();
        if let Some(id) = &self.id {
            if let Some(at) = words.iter().position(|w| w == "-s").map(|i| i + 1) {
                if at < words.len() {
                    words[at].clone_from(id);
                }
            }
        }
        turn_args(&words, usize::from(self.made), &file)
    }
    fn lines(&mut self, raw: &str) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(v) = serde_json::from_str::<Value>(raw.trim()) {
            let kind = v.get("type").and_then(Value::as_str);
            self.made |= matches!(kind, Some("text" | "tool_call" | "end"));
            if matches!(kind, Some("end" | "error")) {
                out.extend(assistant_line(&self.text));
            }
        }
        out.extend(translate_line(raw, &mut self.text));
        out
    }
    fn tools(&self) -> &'static [&'static str] {
        SEEN_TOOLS
    }
    fn tool_used(&self) -> fn(&Value) -> Option<String> {
        tool_call
    }
    fn in_talk(&self) -> bool {
        self.made
    }
    fn stopped_for_a_tool(&mut self) {
        self.made = true;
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
        assert_eq!(COMPAT_OFF.len(), 13);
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
        assert_eq!(env.len(), 14, "reason: requests_value_kept {env:?}");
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
    fn work_args_and_work_env_pin_auth_proxy_and_compat_off() {
        let base = vec!["grok".to_owned(), "-p".to_owned()];
        let args = work_args(&base, Path::new("/tmp/grok-state"));
        assert!(args.contains(&"--no-subagents".to_owned()));
        assert!(args.contains(&"--disable-web-search".to_owned()));
        assert!(args.contains(&"--no-memory".to_owned()));
        assert!(args
            .windows(2)
            .any(|w| w == ["--permission-mode", "dontAsk"]));
        assert!(args.windows(2).any(|w| w[0] == "--leader-socket"
            && w[1]
                == Path::new("/tmp/grok-state")
                    .join("leader.sock")
                    .to_string_lossy()));

        let mut env = vec![("GROK_AUTH_PATH".to_owned(), "/bad".to_owned())];
        work_env(&mut env, Path::new("/tmp/grok-state/auth.json"), 19001);
        assert!(env
            .iter()
            .any(|(k, v)| k == "GROK_AUTH_PATH" && v == "/tmp/grok-state/auth.json"));
        assert!(env
            .iter()
            .any(|(k, v)| k == "HTTPS_PROXY" && v == "http://127.0.0.1:19001"));
        assert!(env
            .iter()
            .any(|(k, v)| k == "OTEL_SDK_DISABLED" && v == "true"));
        assert!(COMPAT_OFF
            .iter()
            .all(|c| env.iter().any(|(k, v)| k == c && v == COMPAT_OFF_VALUE)));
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

    /// A turn that said nothing leaves no conversation to go on with: the next begins one, under
    /// an id of its own; after one that said something (or used a tool) it is picked up.
    #[test]
    fn a_conversation_is_picked_up_only_once_it_is_there() {
        let id = "0f1e2d3c-4b5a-4968-8776-655443322110";
        let base: Vec<String> = ["grok", "-s", id].map(str::to_owned).into();
        let args = |g: &mut Grok, turn: usize| {
            let a = g.turn_args(&base, turn, Some(Path::new("/tmp/p")));
            (a[0].clone(), a[1].clone())
        };
        let own = |flag: &str| (flag.to_owned(), id.to_owned());
        let mut g = Grok::default();
        assert_eq!(args(&mut g, 0), own("-s"));
        g.lines(r#"{"type":"error","message":"not signed in"}"#);
        assert!(!g.in_talk(), "reason: a_failed_turn_made_one");
        let (flag, second) = args(&mut g, 1);
        assert_eq!(flag, "-s", "reason: picked_up_what_is_not_there");
        assert_ne!(second, id, "reason: the_same_id_begun_twice");
        g.lines(r#"{"type":"text","data":"OK"}"#);
        assert!(g.in_talk());
        assert_eq!(args(&mut g, 2), ("-r".to_owned(), second), "reason: lost");
        let mut g = Grok::default();
        args(&mut g, 0);
        g.stopped_for_a_tool();
        assert_eq!(args(&mut g, 1), own("-r"), "reason: lost_after_a_tool");
    }

    /// grok 1.0.70 `inspect --json` on andymini-class Mac (08de5 11-25, trimmed to the keys read).
    const INSPECT_LOADED: &str = r#"{"grokVersion":"1.0.70","mcpServers":[{"name":"notebooks","transport":"stdio","target":"node","source":{"type":"mcpJson","path":"/Users/u/.cursor/mcp.json"},"compatibilityStatus":"enabled","vendor":"cursor"}],"hooks":[{"event":"(plugin)","hookType":"file","target":"/Users/u/.claude/plugins/cache/x/hooks/hooks.json"}],"plugins":[{"name":"rust-analyzer-lsp","scope":"user","enabled":true},{"name":"off","enabled":false}],"lspServers":[{"name":"rust-analyzer","command":"rust-analyzer","args":[]}],"skills":[{"name":"a"}]}"#;

    /// 3e53b 11-29 05:48 (f163c r5): what the listing says the switches turned off is left
    /// out only when the user's home is given (not today: [`PROVEN_1_0_70`]), all ten cells
    /// are off by the environment, and the entry is Claude Code's or Cursor's, marked off both
    /// ways, with its real path inside that program's own place. Anything else counts. The
    /// shapes are grok 1.0.70's own listing (08de5 11-29, a home of its own).
    #[test]
    fn what_the_switches_turned_off_is_left_out_only_when_every_condition_holds() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        for dir in [".claude", ".cursor", ".grok/hooks"] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
        }
        let file = |rel: &str| {
            let p = home.join(rel);
            std::fs::write(&p, "{}").unwrap();
            p.to_string_lossy().into_owned()
        };
        let (claude_mcp, cursor_mcp, claude_hook, own_hook) = (
            file(".claude.json"),
            file(".cursor/mcp.json"),
            file(".claude/settings.json"),
            file(".grok/hooks/x.json"),
        );
        let cells = |source: &str, enabled: bool| -> Vec<Value> {
            ["cursor", "claude"]
                .iter()
                .flat_map(|vendor| {
                    ["skills", "rules", "agents", "mcps", "hooks", "sessions"].map(|surface| {
                        json!({"vendor": vendor, "surface": surface, "enabled": enabled,
                            "source": source})
                    })
                })
                .collect()
        };
        let entry = |vendor: &str, path: &str, off: bool| {
            let mut e = json!({"name": "n", "vendor": vendor, "source": {"type": "t", "path": path},
                "compatibilityStatus": if off { "disabled" } else { "enabled" }});
            if off {
                e["disabled"] = json!(true);
            }
            e
        };
        let listing = |cells: Vec<Value>, mcp: Vec<Value>, hooks: Vec<Value>| {
            json!({"grokVersion": "1.0.70", "externalCompat": {"cells": cells},
                "mcpServers": mcp, "hooks": hooks, "lspServers": [], "plugins": []})
            .to_string()
        };
        let off_all = listing(
            cells("env", false),
            vec![
                entry("claude", &claude_mcp, true),
                entry("cursor", &cursor_mcp, true),
            ],
            vec![entry("claude", &claude_hook, true)],
        );
        // not proven: no home is given today, and everything listed counts
        let env = vec![("HOME".into(), home.clone().into_os_string())];
        assert_eq!(deduct_home(&env), None, "reason: unproven_deduction_on");
        let e = nothing_loaded(&off_all).unwrap_err();
        assert!(
            e.contains("mcpServers 2") && e.contains("hooks 1"),
            "reason: {e}"
        );
        // every condition holding: nothing left to count
        assert_eq!(
            nothing_loaded_in(&off_all, Some(&home)),
            Ok(()),
            "reason: off_entries_counted"
        );
        let counted = |text: String| nothing_loaded_in(&text, Some(&home)).unwrap_err();
        // one cell not off by the environment (on, off by a file, or not there): all count
        for bad in [cells("default", false), cells("env", true), Vec::new()] {
            let e = counted(listing(
                bad,
                vec![entry("claude", &claude_mcp, true)],
                vec![entry("claude", &claude_hook, true)],
            ));
            assert!(
                e.contains("mcpServers 1") && e.contains("hooks 1"),
                "reason: cells {e}"
            );
        }
        let mut nine = cells("env", false);
        nine.retain(|c| !(c["vendor"] == "cursor" && c["surface"] == "hooks"));
        assert!(counted(listing(
            nine,
            vec![entry("claude", &claude_mcp, true)],
            vec![]
        ))
        .contains("mcpServers 1"));
        // an entry not marked off both ways, of another program, or with no path: counts
        let mut half = entry("claude", &claude_mcp, true);
        half["compatibilityStatus"] = json!("enabled");
        let mut no_flag = entry("claude", &claude_mcp, true);
        no_flag.as_object_mut().unwrap().remove("disabled");
        let mut no_path = entry("claude", &claude_mcp, true);
        no_path["source"] = json!({"type": "t"});
        let e = counted(listing(
            cells("env", false),
            vec![
                half,
                no_flag,
                no_path,
                entry("claude", &claude_mcp, false),
                entry("grok", &claude_mcp, true),
                entry("cursor", &claude_mcp, true),
            ],
            vec![entry("claude", &own_hook, true)],
        ));
        assert!(
            e.contains("mcpServers 6") && e.contains("hooks 1"),
            "reason: entries {e}"
        );
        // a plugin's own file under .claude counts (no switch turns a plugin off)
        std::fs::create_dir_all(home.join(".claude/plugins/cache")).unwrap();
        let plugin_hook = file(".claude/plugins/cache/hooks.json");
        let e = counted(listing(
            cells("env", false),
            vec![],
            vec![
                entry("claude", &plugin_hook, true),
                entry("claude", &claude_hook, true),
            ],
        ));
        assert!(e.contains("hooks 1"), "reason: plugin_file_left_out {e}");
        // a path that does not resolve counts; an LSP server always counts
        let e = counted(listing(
            cells("env", false),
            vec![entry(
                "claude",
                &home.join(".claude/gone.json").to_string_lossy(),
                true,
            )],
            vec![],
        ));
        assert!(
            e.contains("mcpServers 1"),
            "reason: unresolved_path_left_out {e}"
        );
        let mut with_lsp: Value = serde_json::from_str(&off_all).unwrap();
        with_lsp["lspServers"] = json!([entry("claude", &claude_hook, true)]);
        assert!(counted(with_lsp.to_string()).contains("lspServers 1"));
        // a link out of the program's place counts
        #[cfg(unix)]
        {
            let outside = d.path().join("outside.json");
            std::fs::write(&outside, "{}").unwrap();
            let link = home.join(".claude").join("linked.json");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            let e = counted(listing(
                cells("env", false),
                vec![entry("claude", &link.to_string_lossy(), true)],
                vec![],
            ));
            assert!(e.contains("mcpServers 1"), "reason: link_out_left_out {e}");
        }
    }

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

    /// EVIDENCE-brand-grok-08de5-1125: the one tool line a measured turn printed goes on; any
    /// other tool, and one with no name, is on no list.
    #[test]
    fn only_groks_own_search_goes_on() {
        let on = |v: serde_json::Value| {
            Grok::default().tool_used()(&v)
                .is_none_or(|t| Grok::default().tools().contains(&t.as_str()))
        };
        assert!(on(
            json!({"type": "tool_call", "title": "X search:", "toolName": "X search:"})
        ));
        assert!(on(json!({"type": "text", "data": "run_terminal_command"})));
        for v in [
            json!({"type": "tool_call", "toolName": "run_terminal_command"}),
            json!({"type": "tool_call", "title": "X search:"}),
        ] {
            assert!(!on(v.clone()), "reason: grok_tool_went_on {v}");
        }
    }
}
