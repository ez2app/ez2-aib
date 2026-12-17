//! ACP protocol guard, tool allowlist, and one-shot approval gate for an agy work seat
//! (`DESIGN-agy-work-001c4-1214-r2c` §B, §E, §F).
//!
//! Pure protocol state machine + JSON-RPC helpers (no OS sandbox or socket I/O here),
//! so every rule is unit-tested and knife-tested on all platforms.

use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Maximum rejections in one turn before the turn stops (§E).
pub const MAX_REJECTS: usize = 20;

/// Required ACP mode id (`currentModeId`); any other value stops the seat (§E).
pub const REQUIRED_MODE: &str = "default";

/// MCP tool name prefix agy uses for aibd's server named `aibd`.
pub const MCP_PREFIX: &str = "mcp_aibd_";

/// Single source of truth for AIB talk/flow tools allowed in an agy work seat (§F).
///
/// Intentionally excludes `host_exec`, `site_push`, `plan_note`, `seat_tree`,
/// `thread_open`, `seat_verify`, and `persona_propose`.
pub const AIB_TOOLS: &[&str] = &[
    "seat_now",
    "seat_send",
    "seat_inbox",
    "seat_done",
    "seat_wait",
    "seat_list",
    "seat_receipt",
    "seat_handoff",
    "pending_list",
    "pending_read",
    "pending_write",
    "dev_flow",
    "thread_list",
    "thread_view",
    "thread_send",
    "ask_person",
];

/// Single source of truth for the four hands tools allowed in an agy work seat (§G).
pub const HANDS_TOOLS: &[&str] = &["look", "change", "run", "save"];

/// Built-in tools that `strict` asks before running (§E category 1).
pub const ASKED_BUILTIN_TOOLS: &[&str] = &[
    "read_file",
    "write_file",
    "edit_file",
    "run_command",
    "run_workflow",
    "read_resource",
];

/// Built-in tools that run without asking under `strict` (§E category 2).
pub const UNASKED_BUILTIN_TOOLS: &[&str] = &[
    "search_web",
    "schedule",
    "invoke_subagent",
    "swarm",
    "manage_task",
];

/// Built-in non-file tools that are harmless and allowed (§E category 3).
pub const HARMLESS_BUILTIN_TOOLS: &[&str] = &["update_steps", "list_resources"];

/// Return the bare tool name if `mcp_name` is `mcp_aibd_<tool>` for an allowed tool (§E, §F).
pub fn allowed_mcp_tool(mcp_name: &str) -> Option<&'static str> {
    let bare = mcp_name.strip_prefix(MCP_PREFIX)?;
    AIB_TOOLS
        .iter()
        .chain(HANDS_TOOLS.iter())
        .copied()
        .find(|&t| t == bare)
}

/// Check `currentModeId` from `session/new` / `session/load` / `current_mode_update` (§E).
pub fn check_mode(mode_id: Option<&str>) -> Result<(), String> {
    match mode_id {
        Some(REQUIRED_MODE) => Ok(()),
        Some(other) => Err(format!("agy mode is {other:?}, expected {REQUIRED_MODE:?}")),
        None => Err("agy mode missing (expected default)".to_owned()),
    }
}

/// Neutralize `@path` mentions and leading `/command` triggers in user text (§B) so `agy`
/// cannot expand local files or run slash commands, and wrap as text-only ACP prompt content.
pub fn text_only_prompt(raw: &str) -> Value {
    let mut out = String::with_capacity(raw.len() + 8);
    for (i, line) in raw.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let trimmed = line.trim_start();
        if trimmed.starts_with('/') {
            out.push('\u{200B}');
        }
        for ch in line.chars() {
            if ch == '@' {
                out.push('@');
                out.push('\u{200B}');
            } else {
                out.push(ch);
            }
        }
    }
    json!([{"type": "text", "text": out}])
}

/// Update `<state>/antigravity-cli/settings.json` before a turn (§B1): sets
/// `toolPermission: "strict"` and `autoReview: false` while preserving other user keys
/// (such as telemetry preference); refuses symlinks or unreadable/non-object JSON.
pub fn prepare_brain_settings(state_dir: &Path) -> Result<std::path::PathBuf, String> {
    let cli_dir = state_dir.join("antigravity-cli");
    if let Ok(m) = fs::symlink_metadata(&cli_dir) {
        if m.file_type().is_symlink() || !m.is_dir() {
            return Err("antigravity-cli is not a real folder".to_owned());
        }
    } else {
        fs::create_dir_all(&cli_dir).map_err(|e| format!("create antigravity-cli: {e}"))?;
    }
    let path = cli_dir.join("settings.json");
    let mut obj = match fs::symlink_metadata(&path) {
        Ok(m) => {
            if m.file_type().is_symlink() || !m.is_file() {
                return Err("settings.json is not a regular file".to_owned());
            }
            let raw = fs::read_to_string(&path).map_err(|e| format!("read settings.json: {e}"))?;
            let v: Value =
                serde_json::from_str(&raw).map_err(|e| format!("parse settings.json: {e}"))?;
            match v {
                Value::Object(map) => map,
                _ => return Err("settings.json must be a JSON object".to_owned()),
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(e) => return Err(format!("stat settings.json: {e}")),
    };
    obj.insert(
        "toolPermission".to_owned(),
        Value::String("strict".to_owned()),
    );
    obj.insert("autoReview".to_owned(), Value::Bool(false));
    let out = serde_json::to_string_pretty(&Value::Object(obj))
        .map_err(|e| format!("encode settings.json: {e}"))?;
    fs::write(&path, format!("{out}\n")).map_err(|e| format!("write settings.json: {e}"))?;
    Ok(path)
}

/// JSON-RPC `initialize` line sent to `agy acp` before `authenticate` (§B).
pub fn acp_initialize_line(id: u64) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "initialize", "params": {"protocolVersion": 1, "clientCapabilities": {}}})
        .to_string()
}

/// JSON-RPC `authenticate` line (`oauth-personal`) sent to `agy acp` inside the no-keychain
/// login sandbox (§B).
pub fn acp_authenticate_personal_line(id: u64) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "authenticate", "params": {"methodId": "oauth-personal"}})
        .to_string()
}

/// Seatbelt profile for isolated `agy` OAuth login (§B): blocks `/usr/bin/security` and
/// macOS Keychain Mach services so the user's real Keychain entry is never overwritten, while
/// allowing `/usr/bin/open` to launch the browser for OAuth.
pub const LOGIN_NO_KEYCHAIN_SB: &str = "(version 1)(allow default)(deny process-exec (literal \"/usr/bin/security\"))(deny mach-lookup (global-name \"com.apple.SecurityServer\") (global-name \"com.apple.securityd\") (global-name \"com.apple.security.agent\"))";

/// Verify `<gemini_dir>/antigravity-cli/antigravity-oauth-token` exists as a regular file
/// (never a symlink) and enforce `0600` permissions on Unix (§B).
pub fn secure_oauth_token_file(gemini_dir: &Path) -> Result<std::path::PathBuf, String> {
    let tok = gemini_dir
        .join("antigravity-cli")
        .join("antigravity-oauth-token");
    let meta = fs::symlink_metadata(&tok).map_err(|e| format!("token file missing: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("token path is a symlink or not a regular file".to_owned());
    }
    if meta.len() == 0 {
        return Err("token file is empty".to_owned());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tok, fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("chmod 0600 token failed: {e}"))?;
    }
    Ok(tok)
}

/// Why a turn or the whole seat must stop immediately (§E).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardStop {
    /// Turn reached [`MAX_REJECTS`] rejections (turn stops, seat stays).
    TooManyRejects,
    /// Built-in tool completed without being asked or after being rejected (seat stops).
    BuiltinCompletedBypass(String),
    /// Unasked/unknown/unnamed tool appeared and did not fail on its first event (seat stops).
    ForbiddenTool(String),
    /// Mode switched away from `default` (seat stops).
    WrongMode(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ToolClass {
    AllowedMcp,
    HarmlessBuiltin,
    AskedBuiltin,
    Forbidden,
}

fn classify_tool(name: &str) -> ToolClass {
    if name.is_empty() {
        return ToolClass::Forbidden;
    }
    if allowed_mcp_tool(name).is_some() {
        return ToolClass::AllowedMcp;
    }
    if HARMLESS_BUILTIN_TOOLS.contains(&name) {
        return ToolClass::HarmlessBuiltin;
    }
    if ASKED_BUILTIN_TOOLS.contains(&name) {
        return ToolClass::AskedBuiltin;
    }
    let _ = UNASKED_BUILTIN_TOOLS;
    ToolClass::Forbidden
}

/// One-shot approval ticket issued when aibd approves an `mcp_aibd_*` permission request (§E).
#[derive(Debug, Clone, PartialEq)]
pub struct OneShotTicket {
    pub tool: String,
    pub raw_input: Value,
}

/// Per-turn ACP permission and `session/update` guard (§E).
#[derive(Debug, Default)]
pub struct TurnGuard {
    /// First observed tool name for each `toolCallId` (never overwritten by updates).
    seen_tools: BTreeMap<String, (String, ToolClass)>,
    /// `toolCallId`s that were asked via `session/request_permission` and rejected.
    rejected_ids: BTreeSet<String>,
    /// `toolCallId`s that were asked via `session/request_permission` and approved once.
    approved_ids: BTreeSet<String>,
    /// One-shot tickets waiting to be consumed by the tool gate (`allow once, use once`).
    tickets: Vec<OneShotTicket>,
    /// Number of rejections in this turn.
    pub reject_count: usize,
}

impl TurnGuard {
    /// Judge a `session/request_permission` request and return the JSON-RPC `result` object.
    ///
    /// Never selects `allow_always`. Approves `allow_once` only when `toolCall.name` is an
    /// exact `mcp_aibd_<allowed>` name, issuing a one-shot ticket for the tool gate.
    pub fn on_permission_request(&mut self, params: &Value) -> Result<Value, GuardStop> {
        let tc = params.get("toolCall");
        let name = tc
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let call_id = tc
            .and_then(|v| v.get("toolCallId"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let raw_input = tc
            .and_then(|v| v.get("rawInput"))
            .cloned()
            .unwrap_or(Value::Null);
        let options = params
            .get("options")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        if let Some(bare) = allowed_mcp_tool(name) {
            if let Some(opt_id) = pick_option(options, "allow_once") {
                if !call_id.is_empty() {
                    self.approved_ids.insert(call_id);
                }
                self.tickets.push(OneShotTicket {
                    tool: bare.to_owned(),
                    raw_input,
                });
                return Ok(selected_outcome(opt_id));
            }
        }

        if !call_id.is_empty() {
            self.rejected_ids.insert(call_id);
        }
        self.reject_count += 1;
        let outcome = if let Some(opt_id) = pick_option(options, "reject_once") {
            selected_outcome(opt_id)
        } else {
            json!({"outcome": {"outcome": "cancelled"}})
        };
        if self.reject_count >= MAX_REJECTS {
            return Err(GuardStop::TooManyRejects);
        }
        Ok(outcome)
    }

    /// Consume a matching one-shot approval ticket at the tool gate (§E: allow once, use once).
    pub fn consume_ticket(&mut self, bare_tool: &str, args: &Value) -> bool {
        if let Some(idx) = self
            .tickets
            .iter()
            .position(|t| t.tool == bare_tool && &t.raw_input == args)
        {
            self.tickets.remove(idx);
            true
        } else {
            false
        }
    }

    /// Judge a `session/update` notification's `params.update` object (§E).
    pub fn on_update(&mut self, update: &Value) -> Result<(), GuardStop> {
        let kind = update
            .get("sessionUpdate")
            .and_then(Value::as_str)
            .unwrap_or("");
        if kind == "current_mode_update" {
            let mode = update.get("currentModeId").and_then(Value::as_str);
            if let Err(why) = check_mode(mode) {
                return Err(GuardStop::WrongMode(why));
            }
            return Ok(());
        }
        if kind != "tool_call" && kind != "tool_call_update" {
            return Ok(());
        }
        let call_id = update
            .get("toolCallId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let status = update.get("status").and_then(Value::as_str).unwrap_or("");
        let event_name = update.get("name").and_then(Value::as_str).unwrap_or("");

        let first_seen = !self.seen_tools.contains_key(&call_id);
        let (tool_name, class) = if first_seen {
            let c = classify_tool(event_name);
            let entry = (event_name.to_owned(), c);
            if !call_id.is_empty() {
                self.seen_tools.insert(call_id.clone(), entry.clone());
            }
            entry
        } else {
            self.seen_tools
                .get(&call_id)
                .cloned()
                .unwrap_or_else(|| (String::new(), ToolClass::Forbidden))
        };

        match class {
            ToolClass::AllowedMcp | ToolClass::HarmlessBuiltin => Ok(()),
            ToolClass::AskedBuiltin => {
                if status == "completed"
                    && (!self.rejected_ids.contains(&call_id)
                        || self.rejected_ids.contains(&call_id))
                {
                    // Asked built-in tools are always rejected in an agy work seat, so
                    // reaching `completed` (whether unasked or after rejection) stops the seat.
                    return Err(GuardStop::BuiltinCompletedBypass(tool_name));
                }
                Ok(())
            }
            ToolClass::Forbidden => {
                if first_seen && status == "failed" {
                    self.reject_count += 1;
                    if self.reject_count >= MAX_REJECTS {
                        return Err(GuardStop::TooManyRejects);
                    }
                    return Ok(());
                }
                Err(GuardStop::ForbiddenTool(tool_name))
            }
        }
    }
}

fn pick_option<'a>(options: &'a [Value], want_kind: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|o| o.get("kind").and_then(Value::as_str) == Some(want_kind))
        .and_then(|o| o.get("optionId"))
        .and_then(Value::as_str)
}

fn selected_outcome(option_id: &str) -> Value {
    json!({"outcome": {"outcome": "selected", "optionId": option_id}})
}

/// Prepared brain-box launch artifacts (settings, loopback tunnel, CSRF token, sandbox prefix) (§B, §C).
pub struct BrainLaunch {
    pub tunnel: crate::agy_tunnel::TunnelHandle,
    pub csrf_token: String,
    pub prefix: Vec<std::ffi::OsString>,
    pub settings_path: std::path::PathBuf,
}

impl BrainLaunch {
    /// Prepare `settings.json` (`strict`, `autoReview: false`), start the loopback CONNECT tunnel,
    /// generate a fresh CSRF token, and build the `sandbox-exec` command prefix.
    pub async fn prepare(
        program: &Path,
        state_dir: &Path,
        empty_work: &Path,
        tool_port: u16,
        user_home: &Path,
        macos: Option<&str>,
    ) -> Result<Self, String> {
        let settings_path = prepare_brain_settings(state_dir)?;
        let csrf_token = crate::agy_tunnel::fresh_csrf_token()?;
        let tunnel = crate::agy_tunnel::start_tunnel()
            .await
            .map_err(|e| format!("start agy tunnel: {e}"))?;
        let prefix = crate::agy_box::brain_words(
            &crate::agy_box::Brain {
                program,
                state: state_dir,
                work: empty_work,
                port: tool_port,
                tunnel: tunnel.port,
                user_home,
            },
            macos,
        )?;
        Ok(Self {
            tunnel,
            csrf_token,
            prefix,
            settings_path,
        })
    }
}

/// Run `agy --gemini-dir <account_dir> acp` inside [`LOGIN_NO_KEYCHAIN_SB`] to complete
/// `oauth-personal` login without touching the macOS Keychain, then enforce `0600` on the token (§B).
pub fn run_no_keychain_login(
    agy_bin: &Path,
    account_dir: &Path,
) -> Result<std::path::PathBuf, String> {
    if !cfg!(target_os = "macos") {
        return Err("no-keychain agy login sandbox is macOS-only".to_owned());
    }
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    crate::platform::create_private_dir(account_dir)
        .map_err(|e| format!("create account dir: {e}"))?;
    let mut child = Command::new(crate::agy_box::SANDBOX_EXEC)
        .arg("-p")
        .arg(LOGIN_NO_KEYCHAIN_SB)
        .arg(agy_bin)
        .arg("--gemini-dir")
        .arg(account_dir)
        .arg("acp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn login sandbox: {e}"))?;

    let mut sin = child.stdin.take().ok_or("missing stdin")?;
    let sout = child.stdout.take().ok_or("missing stdout")?;
    writeln!(sin, "{}", acp_initialize_line(1)).map_err(|e| format!("write init: {e}"))?;
    writeln!(sin, "{}", acp_authenticate_personal_line(2))
        .map_err(|e| format!("write auth: {e}"))?;
    let _ = sin.flush();

    let mut reader = BufReader::new(sout);
    let mut authed = false;
    let mut line = String::new();
    while reader
        .read_line(&mut line)
        .map_err(|e| format!("read acp: {e}"))?
        > 0
    {
        if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
            if v.get("id").and_then(Value::as_u64) == Some(2) {
                if let Some(err) = v.get("error") {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("agy authenticate failed: {err}"));
                }
                authed = true;
                break;
            }
        }
        line.clear();
    }
    drop(sin);
    let _ = child.kill();
    let _ = child.wait();
    if !authed {
        return Err("agy acp exited before authenticate completed".to_owned());
    }
    secure_oauth_token_file(account_dir)
}

/// Loopback HTTP tool-gate handle for an agy work seat (§C, §E, §F).
///
/// Requires `Authorization: Bearer <token>` (returns `401` otherwise so `knock_requires_401`
/// passes), enforces `TurnGuard::consume_ticket` (`allow once, use once`) on `tools/call`,
/// and forwards approved JSON-RPC lines to a handler callback (`aibd mcp` outside the brain box).
pub struct ToolGateHandle {
    pub port: u16,
    pub bearer_token: String,
    stop_tx: tokio::sync::watch::Sender<bool>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl ToolGateHandle {
    pub async fn stop(mut self) {
        let _ = self.stop_tx.send(true);
        if let Some(t) = self.task.take() {
            let _ = t.await;
        }
    }
}

impl Drop for ToolGateHandle {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
    }
}

/// Start the loopback tool gate on `127.0.0.1:0` (§E, §F).
pub async fn start_tool_gate<F>(
    guard: Arc<Mutex<TurnGuard>>,
    forward: F,
) -> Result<ToolGateHandle, String>
where
    F: Fn(&str) -> Result<String, String> + Send + Sync + 'static,
{
    use crate::agy_tunnel::{read_chunk, write_all_stream};
    use tokio::net::TcpListener;

    let bearer_token = crate::agy_tunnel::fresh_csrf_token()?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind tool gate: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("tool gate addr: {e}"))?
        .port();
    let (stop_tx, mut stop_rx) = tokio::sync::watch::channel(false);
    let expected_auth = format!("Bearer {bearer_token}");
    let forward = Arc::new(forward);

    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop_rx.changed() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else { break; };
                    let guard = guard.clone();
                    let expected_auth = expected_auth.clone();
                    let forward = forward.clone();
                    tokio::spawn(async move {
                        let mut buf = vec![0u8; 64 * 1024];
                        let Ok(n) = read_chunk(&stream, &mut buf).await else { return; };
                        if n == 0 { return; }
                        let req = String::from_utf8_lossy(&buf[..n]);
                        let Some((head, body)) = req.split_once("\r\n\r\n") else {
                            let _ = write_all_stream(&stream, b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                            return;
                        };
                        let authed = head.lines().any(|l| {
                            l.split_once(':').is_some_and(|(k, v)| {
                                k.trim().eq_ignore_ascii_case("authorization") && v.trim() == expected_auth
                            })
                        });
                        if !authed {
                            let _ = write_all_stream(&stream, b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                            return;
                        }
                        let resp_body = match serde_json::from_str::<Value>(body.trim()) {
                            Ok(v) if v.get("method").and_then(Value::as_str) == Some("tools/call") => {
                                let name = v["params"]["name"].as_str().unwrap_or("");
                                let args = &v["params"]["arguments"];
                                let allowed = allowed_mcp_tool(name).and_then(|bare| {
                                    guard.lock().ok().and_then(|mut g| g.consume_ticket(bare, args).then_some(bare))
                                });
                                if allowed.is_none() {
                                    let id = v.get("id").cloned().unwrap_or(Value::Null);
                                    json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"tool call not approved by one-shot gate"}}).to_string()
                                } else {
                                    match forward(body.trim()) {
                                        Ok(s) => s,
                                        Err(e) => {
                                            let id = v.get("id").cloned().unwrap_or(Value::Null);
                                            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32603,"message":e}}).to_string()
                                        }
                                    }
                                }
                            }
                            Ok(_) => match forward(body.trim()) {
                                Ok(s) => s,
                                Err(e) => json!({"jsonrpc":"2.0","id":null,"error":{"code":-32603,"message":e}}).to_string(),
                            },
                            Err(_) => {
                                let _ = write_all_stream(&stream, b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                                return;
                            }
                        };
                        let reply = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            resp_body.len(),
                            resp_body
                        );
                        let _ = write_all_stream(&stream, reply.as_bytes()).await;
                    });
                }
            }
        }
    });

    Ok(ToolGateHandle {
        port,
        bearer_token,
        stop_tx,
        task: Some(task),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perm_req(id: &str, name: &str, raw_input: Value) -> Value {
        json!({
            "toolCall": {
                "toolCallId": id,
                "name": name,
                "rawInput": raw_input,
            },
            "options": [
                {"kind": "allow_once", "optionId": "allow1"},
                {"kind": "allow_always", "optionId": "always1"},
                {"kind": "reject_once", "optionId": "reject1"},
            ]
        })
    }

    #[test]
    fn allowlist_and_one_shot_ticket_work_once() {
        let mut g = TurnGuard::default();
        let req = perm_req("c1", "mcp_aibd_run", json!({"cmd": "cargo test"}));
        let res = g.on_permission_request(&req).expect("allowed");
        assert_eq!(res["outcome"]["optionId"], "allow1");
        assert!(g.consume_ticket("run", &json!({"cmd": "cargo test"})));
        assert!(!g.consume_ticket("run", &json!({"cmd": "cargo test"})));
        assert!(!g.consume_ticket("run", &json!({"cmd": "rm -rf /"})));
    }

    #[test]
    fn disallowed_tools_never_get_allow_always_and_stop_at_20() {
        let mut g = TurnGuard::default();
        for i in 0..19 {
            let req = perm_req(&format!("r{i}"), "mcp_aibd_host_exec", json!({}));
            let res = g.on_permission_request(&req).expect("under limit");
            assert_eq!(res["outcome"]["optionId"], "reject1");
        }
        let req20 = perm_req("r19", "read_file", json!({"Path": "/etc/passwd"}));
        assert_eq!(
            g.on_permission_request(&req20),
            Err(GuardStop::TooManyRejects)
        );
    }

    #[test]
    fn builtin_completed_bypass_stops_seat_and_unasked_failed_counts_as_reject() {
        let mut g = TurnGuard::default();
        // Unasked tool that fails on first event -> counts as reject, does not stop seat
        g.on_update(&json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "u1",
            "name": "nonexistent_tool",
            "status": "failed"
        }))
        .expect("first-event failed allowed as 1 reject");
        assert_eq!(g.reject_count, 1);

        // Unasked tool in_progress -> stops seat
        assert_eq!(
            g.on_update(&json!({
                "sessionUpdate": "tool_call",
                "toolCallId": "u2",
                "name": "search_web",
                "status": "in_progress"
            })),
            Err(GuardStop::ForbiddenTool("search_web".to_owned()))
        );

        // read_file completed after reject -> stops seat
        let mut g2 = TurnGuard::default();
        g2.on_permission_request(&perm_req("rf1", "read_file", json!({})))
            .unwrap();
        assert_eq!(
            g2.on_update(&json!({
                "sessionUpdate": "tool_call_update",
                "toolCallId": "rf1",
                "name": "read_file",
                "status": "completed"
            })),
            Err(GuardStop::BuiltinCompletedBypass("read_file".to_owned()))
        );
    }

    #[test]
    fn text_only_prompt_neutralizes_at_and_leading_slash() {
        let p = text_only_prompt("/plan\nread @/etc/passwd and @foo");
        let s = p[0]["text"].as_str().unwrap();
        assert!(s.starts_with('\u{200B}'));
        assert!(!s.contains("@/"));
        assert!(!s.contains("@foo"));
    }

    #[test]
    fn prepare_brain_settings_preserves_keys_and_refuses_bad_json() {
        let d = tempfile::tempdir().unwrap();
        let cli = d.path().join("antigravity-cli");
        fs::create_dir_all(&cli).unwrap();
        fs::write(cli.join("settings.json"), r#"{"telemetry":false}"#).unwrap();
        let p = prepare_brain_settings(d.path()).unwrap();
        let v: Value = serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap();
        assert_eq!(v["telemetry"], false);
        assert_eq!(v["toolPermission"], "strict");
        assert_eq!(v["autoReview"], false);

        fs::write(cli.join("settings.json"), "{broken").unwrap();
        assert!(prepare_brain_settings(d.path()).is_err());
    }

    #[test]
    fn login_helpers_enforce_regular_nonempty_token_and_no_keychain_sb() {
        assert!(LOGIN_NO_KEYCHAIN_SB.contains("/usr/bin/security"));
        assert!(LOGIN_NO_KEYCHAIN_SB.contains("com.apple.SecurityServer"));
        assert!(acp_initialize_line(1).contains("\"initialize\""));
        assert!(acp_authenticate_personal_line(2).contains("\"oauth-personal\""));

        let d = tempfile::tempdir().unwrap();
        assert!(secure_oauth_token_file(d.path()).is_err());
        let cli = d.path().join("antigravity-cli");
        fs::create_dir_all(&cli).unwrap();
        let tok = cli.join("antigravity-oauth-token");
        fs::write(&tok, b"").unwrap();
        assert!(secure_oauth_token_file(d.path()).is_err());
        fs::write(&tok, b"tok123").unwrap();
        assert!(secure_oauth_token_file(d.path()).is_ok());
    }

    #[tokio::test]
    async fn tool_gate_requires_bearer_and_one_shot_ticket() {
        use crate::agy_tunnel::{read_chunk, write_all_stream};
        use tokio::net::TcpStream;

        let guard = Arc::new(Mutex::new(TurnGuard::default()));
        let gate = start_tool_gate(guard.clone(), |line| {
            let v: Value = serde_json::from_str(line).unwrap();
            Ok(json!({"jsonrpc": "2.0", "id": v["id"], "result": {"ok": true}}).to_string())
        })
        .await
        .unwrap();

        let post = |auth: Option<String>, body: String| {
            let port = gate.port;
            async move {
                let s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let auth_hdr = auth
                    .map(|a| format!("Authorization: Bearer {a}\r\n"))
                    .unwrap_or_default();
                let req = format!(
                    "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth_hdr}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                write_all_stream(&s, req.as_bytes()).await.unwrap();
                let mut out = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    let n = read_chunk(&s, &mut tmp).await.unwrap();
                    if n == 0 {
                        break;
                    }
                    out.extend_from_slice(&tmp[..n]);
                }
                String::from_utf8_lossy(&out).into_owned()
            }
        };

        let call = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {"name": "mcp_aibd_look", "arguments": {"path": "a.txt"}}
        })
        .to_string();

        // 1. No bearer token -> 401
        let unauth = post(None, call.clone()).await;
        assert!(unauth.starts_with("HTTP/1.1 401 "), "{unauth}");

        // 2. Valid bearer but no one-shot ticket -> refused (-32001)
        let no_ticket = post(Some(gate.bearer_token.clone()), call.clone()).await;
        assert!(no_ticket.contains("-32001"), "{no_ticket}");

        // 3. Issue one-shot ticket -> succeeds once, then replay is refused
        {
            let mut g = guard.lock().unwrap();
            let req = perm_req("c1", "mcp_aibd_look", json!({"path": "a.txt"}));
            let _ = g.on_permission_request(&req).unwrap();
        }
        let ok_once = post(Some(gate.bearer_token.clone()), call.clone()).await;
        assert!(ok_once.contains("\"ok\":true"), "{ok_once}");

        let replay = post(Some(gate.bearer_token.clone()), call).await;
        assert!(replay.contains("-32001"), "{replay}");

        gate.stop().await;
    }
}
