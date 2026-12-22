//! Antigravity (`agy`) `work` mode driver (macOS dual-sandbox ACP + ToolGate).
//!
//! Bridges `sessions.rs` (`Input` / `Output` Claude-compatible `stream-json`) to
//! `agy acp --gemini-dir <state_dir>` running inside [`crate::agy_box`] (`Brain`), while
//! `tools/call` requests are gated by [`crate::agy_acp::TurnGuard`] and forwarded to
//! `aibd ctl mcp` in [`crate::agy_box`] (`Hands`).

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use crate::agy_acp::{
    acp_initialize_line, check_mode, secure_oauth_token_file, start_tool_gate, text_only_prompt,
    BrainLaunch, TurnGuard,
};
use crate::lineage::Lineage;
use crate::platform::session::{
    Exit, ExitWait, Input, Output, Running, SpawnFail, SpawnFn, Spec, Stop, StopStatus,
};

struct AgyWorkState {
    exit: Mutex<Option<Exit>>,
    cv: Condvar,
    stopping: AtomicBool,
    brain: Mutex<Option<Box<dyn Running>>>,
}

struct AgyInput {
    tx: mpsc::Sender<Vec<u8>>,
    buf: Vec<u8>,
}

impl Write for AgyInput {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(data);
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            self.tx.send(line).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::BrokenPipe, "agy work closed")
            })?;
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if !self.buf.is_empty() {
            let line = std::mem::take(&mut self.buf);
            self.tx.send(line).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::BrokenPipe, "agy work closed")
            })?;
        }
        Ok(())
    }
}

struct AgyExitWait(Arc<AgyWorkState>);

impl ExitWait for AgyExitWait {
    #[allow(clippy::disallowed_methods)]
    fn wait(&self, timeout: Duration) -> Option<Exit> {
        let g = self.0.exit.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = g.clone() {
            return Some(e);
        }
        let (g, _) = self
            .0
            .cv
            .wait_timeout_while(g, timeout, |e| e.is_none())
            .unwrap_or_else(|e| e.into_inner());
        g.clone()
    }
}

struct AgyRunning {
    state: Arc<AgyWorkState>,
    wake_tx: Option<mpsc::Sender<Vec<u8>>>,
    input: Option<Input>,
    output: Option<Output>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Running for AgyRunning {
    fn pid(&self) -> u32 {
        self.state
            .brain
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map_or(0, |b| b.pid())
    }

    fn take_input(&mut self) -> Option<Input> {
        self.input.take()
    }

    fn take_output(&mut self) -> Option<Output> {
        self.output.take()
    }

    fn try_exit(&mut self) -> std::io::Result<Option<Exit>> {
        Ok(self
            .state
            .exit
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone())
    }

    fn exit_wait(&self) -> Arc<dyn ExitWait> {
        Arc::new(AgyExitWait(Arc::clone(&self.state)))
    }

    fn stop(&mut self, grace: Duration) -> Stop {
        self.state.stopping.store(true, Ordering::SeqCst);
        if let Some(tx) = self.wake_tx.take() {
            let _ = tx.send(Vec::new());
        }
        let brain = self
            .state
            .brain
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        {
            let mut ex = self.state.exit.lock().unwrap_or_else(|e| e.into_inner());
            if ex.is_none() {
                *ex = Some(Exit::Code(0));
            }
        }
        self.state.cv.notify_all();
        let stop = match brain {
            Some(mut b) => b.stop(grace),
            None => Stop {
                status: StopStatus::Unverified("observed_clean".to_owned()),
                survivors: Vec::new(),
                tree_size: 0,
                signals: Vec::new(),
                blind_spots: Vec::new(),
                candidates: Default::default(),
            },
        };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        stop
    }
}

fn copy_oauth_if_present(state_dir: &Path, spec_env: &[(String, String)]) {
    let home = spec_env
        .iter()
        .find(|(k, _)| k == crate::account_relay::AGY_HOME_ENV)
        .map(|(_, v)| PathBuf::from(v))
        .filter(|p| !p.as_os_str().is_empty())
        .or_else(crate::workspace::seat_login_home);
    let Some(home) = home else {
        return;
    };
    let src = home
        .join(".gemini")
        .join("antigravity-cli")
        .join("antigravity-oauth-token");
    if !src.is_file() {
        return;
    }
    let dst_dir = state_dir.join("antigravity-cli");
    if crate::platform::create_private_dir(&dst_dir).is_err() {
        return;
    }
    let dst = dst_dir.join("antigravity-oauth-token");
    if let Ok(bytes) = std::fs::read(&src) {
        let _ = std::fs::write(&dst, bytes);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dst, std::fs::Permissions::from_mode(0o600));
        }
        let _ = secure_oauth_token_file(state_dir);
    }
}

fn forward_to_aibd_mcp(
    data_dir: &Path,
    work_dir: &Path,
    tmp_dir: &Path,
    user_home: &Path,
    seat_name: &str,
    body: &str,
) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("current_exe: {e}"))?;
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("ctl")
        .arg("mcp")
        .arg("--data-dir")
        .arg(data_dir)
        .env("AIBD_AGY_WORK_DIR", work_dir)
        .env("AIBD_AGY_TMP_DIR", tmp_dir)
        .env("AIBD_AGY_USER_HOME", user_home)
        .env("AIBD_AGY_SEAT_NAME", seat_name)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("spawn mcp: {e}"))?;
    if let Some(mut sin) = child.stdin.take() {
        let _ = writeln!(sin, "{body}");
        let _ = sin.flush();
    }
    let mut out = String::new();
    if let Some(mut sout) = child.stdout.take() {
        let _ = sout.read_to_string(&mut out);
    }
    let _ = child.wait();
    out.lines()
        .find(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "empty mcp response".to_owned())
}

fn emit_line(out: &mut impl Write, v: &Value) {
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}

/// How one turn of a [`Talk`] ended.
enum Turn {
    /// Over, answered or not.
    Over,
    /// The program takes nothing more.
    Closed,
    /// The guard ended the program's whole run: nothing more is said to it.
    Stopped,
}

/// The one conversation a work seat's program keeps for all its turns.
struct Talk {
    session: String,
    next_id: u64,
    /// Its mode and persona ([`crate::seat_pack`]), until a turn that carried them was heard.
    first: crate::seat_pack::FirstWords,
}

impl Talk {
    /// Say `words` to the program (`sin`), read its turn to the end (`reader`) and write what the
    /// page is shown to `out_w`; `failed` is given the words of its error before the page is.
    fn turn(
        &mut self,
        words: &str,
        (sin, reader): (&mut impl Write, &mut impl BufRead),
        out_w: &mut impl Write,
        guard: &Mutex<TurnGuard>,
        failed: impl Fn(&str),
    ) -> Turn {
        let full_prompt = self.first.before(words);
        if let Ok(mut g) = guard.lock() {
            *g = TurnGuard::default();
        }
        let pid = self.next_id;
        self.next_id += 1;
        let req = json!({
            "jsonrpc": "2.0",
            "id": pid,
            "method": "session/prompt",
            "params": {
                "sessionId": self.session,
                "prompt": text_only_prompt(&full_prompt)
            }
        });
        if writeln!(sin, "{req}").is_err() || sin.flush().is_err() {
            return Turn::Closed;
        }

        let mut reply_buf = String::new();
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap_or(0) > 0 {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                let method = v.get("method").and_then(Value::as_str);
                if method == Some("session/request_permission") {
                    // it asks for a tool: it has read what it was told
                    self.first.turn_over(true);
                    let req_id = v.get("id").cloned().unwrap_or(Value::Null);
                    let res = guard
                        .lock()
                        .map(|mut g| g.on_permission_request(&v["params"]))
                        .unwrap_or_else(|_| Ok(json!({"outcome":{"outcome":"cancelled"}})));
                    match res {
                        Ok(ans) => {
                            let resp = json!({"jsonrpc":"2.0","id":req_id,"result":ans});
                            let _ = writeln!(sin, "{resp}");
                            let _ = sin.flush();
                        }
                        Err(stop_why) => {
                            let resp = json!({"jsonrpc":"2.0","id":req_id,"result":{"outcome":{"outcome":"cancelled"}}});
                            let _ = writeln!(sin, "{resp}");
                            let _ = sin.flush();
                            emit_line(
                                out_w,
                                &json!({"type":"result","subtype":"error","is_error":true,"result":format!("guard stop: {stop_why:?}")}),
                            );
                            return Turn::Over;
                        }
                    }
                } else if method == Some("session/update") {
                    let upd = &v["params"]["update"];
                    if let Some(txt) = upd["content"]["text"].as_str() {
                        if upd["sessionUpdate"].as_str() == Some("agent_message_chunk") {
                            reply_buf.push_str(txt);
                        }
                    }
                    if let Ok(mut g) = guard.lock() {
                        if let Err(stop_why) = g.on_update(&v["params"]) {
                            emit_line(
                                out_w,
                                &json!({"type":"result","subtype":"error","is_error":true,"result":format!("guard stop: {stop_why:?}")}),
                            );
                            return Turn::Stopped;
                        }
                    }
                } else if v.get("id").and_then(Value::as_u64) == Some(pid) {
                    if !reply_buf.is_empty() {
                        emit_line(
                            out_w,
                            &json!({
                                "type": "assistant",
                                "message": {"role": "assistant", "content": [{"type": "text", "text": reply_buf}]}
                            }),
                        );
                    }
                    let is_err = v.get("error").is_some();
                    // told only once the turn that carried it was answered
                    self.first.turn_over(!is_err);
                    let res_text = if is_err {
                        v["error"]["message"]
                            .as_str()
                            .unwrap_or("agy acp error")
                            .to_owned()
                    } else {
                        reply_buf.clone()
                    };
                    if is_err {
                        failed(&res_text);
                    }
                    emit_line(
                        out_w,
                        &json!({"type":"result","subtype": if is_err { "error" } else { "success" },"is_error":is_err,"result":res_text,"session_id":self.session}),
                    );
                    return Turn::Over;
                }
            }
            line.clear();
        }
        // its output closed before the turn's answer: the next words find that out
        Turn::Over
    }
}

/// Spawn an Antigravity (`agy`) `work` seat using macOS `sandbox-exec` + `agy acp` + ToolGate.
pub fn spawn(
    spec: &Spec,
    persona: Option<String>,
    seat_id: Option<&str>,
    data_dir: &Path,
    lineage: Option<Arc<Lineage>>,
    spawn_fn: SpawnFn,
) -> Result<Box<dyn Running>, SpawnFail> {
    if !cfg!(target_os = "macos") {
        return Err(SpawnFail {
            tag: "agy_work_macos_only".to_owned(),
            left_running: None,
        });
    }
    let seat_key = seat_id.unwrap_or(&spec.id);
    let state_dir = crate::agy_box::make_state(data_dir, seat_key).map_err(|e| SpawnFail {
        tag: format!("agy_state: {e}"),
        left_running: None,
    })?;
    let places = crate::agy_folder::places(data_dir);
    let empty_work = crate::agy_folder::make(data_dir, &places).map_err(|e| SpawnFail {
        tag: format!("agy_empty_dir: {e}"),
        left_running: None,
    })?;
    let tmp_dir = state_dir.join("tmp");
    crate::platform::create_private_dir(&tmp_dir).map_err(|e| SpawnFail {
        tag: format!("agy_tmp_dir: {e}"),
        left_running: None,
    })?;
    copy_oauth_if_present(&state_dir, &spec.env);

    let pipe_err = |e: std::io::Error| SpawnFail::from_io(&e);
    let (out_r, mut out_w) = std::io::pipe().map_err(pipe_err)?;
    let (err_r, _err_w) = std::io::pipe().map_err(pipe_err)?;
    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
    let wake_tx = in_tx.clone();
    let state = Arc::new(AgyWorkState {
        exit: Mutex::new(None),
        cv: Condvar::new(),
        stopping: AtomicBool::new(false),
        brain: Mutex::new(None),
    });

    let prog = PathBuf::from(&spec.argv[0]);
    let requested_model = spec
        .argv
        .windows(2)
        .find(|w| w[0] == "--model")
        .map(|w| w[1].clone());
    let work_dir = spec.cwd.clone();
    let data_dir = data_dir.to_path_buf();
    // what the sandbox closes is in the home: not known, not started
    let user_home = crate::work_folder::home().map_err(|e| pipe_err(std::io::Error::other(e)))?;
    let seat_name = seat_key.to_owned();
    let spec_id = spec.id.clone();
    let base_env = spec.env.clone();
    let pass = spec.pass.clone();
    let st = Arc::clone(&state);

    let join = std::thread::Builder::new()
        .name("aibd-agy-work".to_owned())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(r) => r,
                Err(e) => {
                    emit_line(
                        &mut out_w,
                        &json!({"type":"result","subtype":"error","is_error":true,"result":format!("agy runtime: {e}")}),
                    );
                    return;
                }
            };

            let guard = Arc::new(Mutex::new(TurnGuard::default()));
            let guard_for_gate = Arc::clone(&guard);
            let d_mcp = data_dir.clone();
            let w_mcp = work_dir.clone();
            let t_mcp = tmp_dir.clone();
            let h_mcp = user_home.clone();
            let s_mcp = seat_name.clone();

            let gate = match rt.block_on(start_tool_gate(guard_for_gate, move |body| {
                forward_to_aibd_mcp(&d_mcp, &w_mcp, &t_mcp, &h_mcp, &s_mcp, body)
            })) {
                Ok(g) => g,
                Err(e) => {
                    emit_line(
                        &mut out_w,
                        &json!({"type":"result","subtype":"error","is_error":true,"result":format!("tool gate: {e}")}),
                    );
                    return;
                }
            };

            let macos = sysinfo::System::os_version().unwrap_or_default();
            let launch = match rt.block_on(BrainLaunch::prepare(
                &prog,
                &state_dir,
                &empty_work,
                gate.port,
                &user_home,
                Some(&macos),
            )) {
                Ok(l) => l,
                Err(e) => {
                    emit_line(
                        &mut out_w,
                        &json!({"type":"result","subtype":"error","is_error":true,"result":format!("brain prepare: {e}")}),
                    );
                    return;
                }
            };

            let argv: Vec<String> = launch
                .prefix
                .iter()
                .map(|o| o.to_string_lossy().into_owned())
                .chain([
                    prog.to_string_lossy().into_owned(),
                    "acp".to_owned(),
                    "--gemini-dir".to_owned(),
                    state_dir.to_string_lossy().into_owned(),
                ])
                .collect();
            let mut env = base_env;
            let proxy = format!("http://127.0.0.1:{}", launch.tunnel.port);
            env.push(("HTTPS_PROXY".to_owned(), proxy.clone()));
            env.push(("HTTP_PROXY".to_owned(), proxy));
            env.push((
                "SSL_CERT_FILE".to_owned(),
                "/private/etc/ssl/cert.pem".to_owned(),
            ));
            env.push((
                "ANTIGRAVITY_SERVER_CSRF_TOKEN".to_owned(),
                launch.csrf_token.clone(),
            ));

            let brain_spec = Spec {
                id: spec_id,
                argv,
                cwd: empty_work.clone(),
                env,
                pass,
                input: true,
            };
            let mut child = match (spawn_fn)(&brain_spec, lineage) {
                Ok(c) => c,
                Err(f) => {
                    emit_line(
                        &mut out_w,
                        &json!({"type":"result","subtype":"error","is_error":true,"result":format!("agy brain spawn failed: {}", f.tag)}),
                    );
                    return;
                }
            };
            let Some(mut sin) = child.take_input() else {
                return;
            };
            let Some(sout) = child.take_output() else {
                return;
            };
            *st.brain.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);

            let mut reader = BufReader::new(sout.stdout);
            let _ = writeln!(sin, "{}", acp_initialize_line(1));
            let _ = sin.flush();
            let mut initialized = false;
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if v.get("id").and_then(Value::as_u64) == Some(1) {
                        if let Some(err) = v.get("error") {
                            emit_line(
                                &mut out_w,
                                &json!({"type":"result","subtype":"error","is_error":true,"result":format!("agy initialize: {err}")}),
                            );
                            return;
                        }
                        initialized = true;
                        break;
                    }
                }
                line.clear();
            }
            if !initialized {
                emit_line(
                    &mut out_w,
                    &json!({"type":"result","subtype":"error","is_error":true,"result":"agy acp exited before initialize"}),
                );
                return;
            }

            let new_req = json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "session/new",
                "params": {
                    "cwd": empty_work.to_string_lossy(),
                    "mcpServers": [{
                        "name": "aib",
                        "type": "http",
                        "url": format!("http://127.0.0.1:{}/mcp", gate.port),
                        "headers": [{"name": "Authorization", "value": format!("Bearer {}", gate.bearer_token)}]
                    }]
                }
            });
            let _ = writeln!(sin, "{new_req}");
            let _ = sin.flush();
            let mut acp_session_id = String::new();
            let mut default_model: Option<String> = None;
            line.clear();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if v.get("id").and_then(Value::as_u64) == Some(2) {
                        if let Some(err) = v.get("error") {
                            emit_line(
                                &mut out_w,
                                &json!({"type":"result","subtype":"error","is_error":true,"result":format!("agy session/new: {err}")}),
                            );
                            return;
                        }
                        acp_session_id = v["result"]["sessionId"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned();
                        default_model = v["result"]["models"]["availableModels"]
                            .as_array()
                            .and_then(|arr| arr.first())
                            .and_then(|m| m["modelId"].as_str())
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned);
                        let mode_id = v["result"]["modes"]["currentModeId"].as_str();
                        if let Err(why) = check_mode(mode_id) {
                            emit_line(
                                &mut out_w,
                                &json!({"type":"result","subtype":"error","is_error":true,"result":why}),
                            );
                            return;
                        }
                        break;
                    }
                }
                line.clear();
            }
            if acp_session_id.is_empty() {
                emit_line(
                    &mut out_w,
                    &json!({"type":"result","subtype":"error","is_error":true,"result":"agy acp exited before session/new"}),
                );
                return;
            }

            let mut rpc_id: u64 = 3;
            let chosen_model = requested_model
                .or(default_model)
                .unwrap_or_else(|| "gemini-4-neon-medium".to_owned());
            let set_model_id = rpc_id;
            rpc_id += 1;
            let set_model_req = json!({
                "jsonrpc": "2.0",
                "id": set_model_id,
                "method": "session/set_model",
                "params": {
                    "sessionId": acp_session_id,
                    "modelId": chosen_model
                }
            });
            let _ = writeln!(sin, "{set_model_req}");
            let _ = sin.flush();
            line.clear();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    if v.get("id").and_then(Value::as_u64) == Some(set_model_id) {
                        tracing::debug!(model = %chosen_model, resp = %v, "agy session/set_model");
                        break;
                    }
                }
                line.clear();
            }

            let mut talk = Talk {
                session: acp_session_id,
                next_id: rpc_id,
                first: crate::seat_pack::FirstWords::new(persona),
            };
            while let Ok(raw_in) = in_rx.recv() {
                if st.stopping.load(Ordering::SeqCst) {
                    break;
                }
                let Some(words) = crate::turn_wire::user_text(&raw_in) else {
                    continue;
                };
                let failed = |why: &str| {
                    crate::account_relay::saw_rate_limit(Some(&seat_name), "agy", why);
                };
                match talk.turn(&words, (&mut sin, &mut reader), &mut out_w, &guard, failed) {
                    Turn::Over => {}
                    Turn::Closed => break,
                    Turn::Stopped => return,
                }
            }

            let _ = crate::agy_hands::clear_stale_index_lock(&work_dir);
            drop(gate);
            drop(launch);
            let mut g = st.exit.lock().unwrap_or_else(|e| e.into_inner());
            *g = Some(Exit::Code(0));
            st.cv.notify_all();
        })
        .map_err(pipe_err)?;

    Ok(Box::new(AgyRunning {
        state,
        wake_tx: Some(wake_tx),
        input: Some(Box::new(AgyInput {
            tx: in_tx,
            buf: Vec::new(),
        })),
        output: Some(Output {
            stdout: Box::new(out_r),
            stderr: Box::new(err_r),
        }),
        join: Some(join),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One turn of the program: what it was sent, given that it answers `says`.
    fn turn(talk: &mut Talk, words: &str, says: &[Value]) -> (String, String) {
        let guard = Mutex::new(TurnGuard::default());
        let said: String = says.iter().map(|v| format!("{v}\n")).collect();
        let (mut sin, mut out) = (Vec::new(), Vec::new());
        let mut reader = std::io::Cursor::new(said.into_bytes());
        talk.turn(words, (&mut sin, &mut reader), &mut out, &guard, |_| {});
        let sent = String::from_utf8(sin).unwrap();
        let first: Value = serde_json::from_str(sent.lines().next().unwrap()).unwrap();
        assert_eq!(first["method"], "session/prompt");
        assert_eq!(first["params"]["sessionId"], "s1");
        let text = first["params"]["prompt"][0]["text"].as_str().unwrap();
        (text.to_owned(), String::from_utf8(out).unwrap())
    }

    fn talk(words: Option<&str>) -> Talk {
        Talk {
            session: "s1".into(),
            next_id: 7,
            first: crate::seat_pack::FirstWords::new(words.map(str::to_owned)),
        }
    }

    /// What the seat is told first (crate::seat_pack) goes with its words until a turn heard it.
    #[test]
    fn a_work_seat_is_told_its_rules_until_a_turn_heard_them() {
        let mut t = talk(Some("RULES"));
        let failed = json!({"id": 7, "error": {"message": "not signed in"}});
        let (sent, out) = turn(&mut t, "one", &[failed]);
        assert_eq!(sent, "RULES\n\none", "reason: rules_not_sent");
        assert!(out.contains("not signed in"), "{out}");
        // its output closed with no answer at all
        assert_eq!(turn(&mut t, "two", &[]).0, "RULES\n\ntwo", "reason: lost");
        let chunk = json!({"method": "session/update", "params": {"update":
            {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "OK"}}}});
        let (sent, out) = turn(&mut t, "three", &[chunk, json!({"id": 9, "result": {}})]);
        assert_eq!(sent, "RULES\n\nthree", "reason: lost");
        assert!(
            out.contains("\"assistant\"") && out.contains("\"success\""),
            "{out}"
        );
        assert_eq!(turn(&mut t, "four", &[]).0, "four", "reason: said_again");
        assert_eq!(turn(&mut talk(None), "one", &[]).0, "one");
    }

    /// A turn that asks for a tool has read them, however it ends.
    #[test]
    fn a_turn_that_asked_for_a_tool_heard_its_rules() {
        let mut t = talk(Some("RULES"));
        let asks = json!({"id": 1, "method": "session/request_permission",
            "params": {"toolCall": {"name": "unknown_tool", "toolCallId": "c"}, "options": []}});
        assert_eq!(turn(&mut t, "one", &[asks]).0, "RULES\n\none");
        assert_eq!(turn(&mut t, "two", &[]).0, "two", "reason: said_again");
    }
}
