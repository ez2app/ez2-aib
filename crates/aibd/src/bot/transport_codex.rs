//! The Codex desktop transport (shared bot core plan §9, batch 8; 1.x `codexbot_bridge.py`'s
//! queue mode): Dots, a bot seat whose letters go to one conversation ("thread") of the Codex
//! desktop app on this computer, through the local Codex App Server's WebSocket ([`super::ws`]).
//!
//! How a letter travels (the 1.x queue mode, the one that never takes the conversation away from
//! the desktop app):
//! 1. connect to the App Server the owner names ([`Settings::endpoint`]: `ws://127.0.0.1:PORT`
//!    or `unix:///path`, this computer only) and say who we are (`initialize`, then
//!    `initialized`);
//! 2. put the letter in that thread's queue (`thread/queue/add`): whoever holds the thread (the
//!    desktop app, when it is open and the conversation is idle) runs it as the next turn, so
//!    the owner can keep typing in the desktop app at the same time;
//! 3. on later passes read the thread's last turns (`thread/turns/list`, or `thread/read` on an
//!    App Server without it) and find the turn whose user message is the letter (by its
//!    SHA-256, [`fingerprint`]): a turn that started is 已讀, a finished turn's agent messages
//!    are the reply ([`match_turns`]).
//!
//! What this transport never does: start or stop Codex or its server, `thread/resume` (take the
//! thread), `turn/start`, answer an approval or a tool request (an App Server request that
//! reaches it is refused, [`Rpc::call`]), or read Codex's own sign-in files. The reply is data:
//! it only becomes the seat's line in its conversation.
//!
//! NOT TESTED against a real Codex desktop app: the cloud this was written in has none. The
//! protocol words come from the 1.x bridge (App Server 0.156.1). The tests here drive the code
//! against a small fake App Server on the loopback. To test it on a computer with Codex:
//! 1. run an App Server on the loopback that shares the desktop app's conversations, e.g.
//!    `codex app-server --listen ws://127.0.0.1:PORT` (macOS/Linux may use
//!    `--listen unix:///path/to/app-server.sock`, as 1.x `codexbot_server.py` did);
//! 2. in the desktop app open the conversation that is Dots and copy its id (a UUID);
//! 3. on 「BOT 串接」's Dots tab keep the address and the id, then 「測一下」: steps 1 and 2 pass
//!    when the App Server answers and knows the conversation;
//! 4. open a Dots seat and send a line: it shows in the desktop conversation as queued, runs when
//!    the conversation is idle, and the reply comes back into the seat within a pass or two.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest as _;

use super::caps::Cap;
use super::limits::BY_AIBD;
use super::transport::{Health, Letter, Response, Sent, Step, Transport, TransportError};
use super::ws::{Conn, Endpoint, WsError};

/// Dots' provider word (its row in [`crate::bot::caps`]).
pub const DOTS: &str = "codexbot";
/// How long connecting and each answer may take.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// How long one call may take in all (notifications in between included).
pub const CALL_SECS: u64 = 30;
/// Turns read back on each look.
pub const TURNS: u32 = 10;
/// The longest reply kept (the same limit as the API's).
pub const REPLY_MAX: usize = super::transport_api::REPLY_MAX;

/// The settings file of a Codex desktop bot: `<data>/<id>-codex.json`.
pub fn settings_file(id: &str) -> String {
    format!("{id}-codex.json")
}

/// What the owner sets: where the App Server listens and which desktop conversation is Dots.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// `ws://127.0.0.1:PORT` (or `localhost`, `[::1]`), or `unix:///absolute/path`.
    pub endpoint: String,
    /// The desktop conversation's id (a UUID), as the Codex desktop app shows it.
    pub thread_id: String,
}

/// `8-4-4-4-12` hexadecimal digits.
pub fn uuid_ok(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

impl Settings {
    /// Read and checked; a missing file is `Ok(None)`, anything wrong is an error.
    pub fn load(data_dir: &Path, id: &str) -> Result<Option<Settings>, String> {
        let name = settings_file(id);
        let bytes = match std::fs::read(data_dir.join(&name)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{name}: {e}")),
        };
        let s: Settings = serde_json::from_slice(&bytes).map_err(|e| format!("{name}: {e}"))?;
        s.check()?;
        Ok(Some(s))
    }

    pub fn check(&self) -> Result<(), String> {
        if Endpoint::parse(&self.endpoint).is_none() {
            return Err("endpoint is not this computer's ws:// or unix:/// address".into());
        }
        if !uuid_ok(&self.thread_id) {
            return Err("thread_id is not a UUID".into());
        }
        Ok(())
    }

    /// Written beside, then renamed over.
    pub fn save(&self, data_dir: &Path, id: &str) -> Result<(), &'static str> {
        self.check().map_err(|_| "bot_codex_shape")?;
        let name = settings_file(id);
        let tmp = data_dir.join(format!("{name}.tmp"));
        let text = serde_json::to_vec_pretty(self).map_err(|_| "bot_codex_write")?;
        std::fs::write(&tmp, text).map_err(|_| "bot_codex_write")?;
        std::fs::rename(&tmp, data_dir.join(&name)).map_err(|_| "bot_codex_write")
    }

    fn ep(&self) -> Result<Endpoint, Failure> {
        Endpoint::parse(&self.endpoint).ok_or(Failure::NotSet)
    }
}

/// Why a letter did not go, or a look found nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// No settings file, or one that is wrong.
    NotSet,
    /// Nothing listens at the address (the App Server is not running).
    NoServer,
    /// Something answers there, but not a WebSocket App Server.
    NotAppServer,
    /// The connection broke or an answer did not come in time.
    Lost,
    /// The App Server has no queue (an older Codex).
    NoQueue,
    /// The App Server does not know the conversation.
    NoThread,
    /// The App Server said no (its message, cut short).
    Refused(String),
}

impl Failure {
    /// The reason word the page and the health check read.
    pub fn word(&self) -> &'static str {
        match self {
            Failure::NotSet => "codex_not_set",
            Failure::NoServer => "codex_no_server",
            Failure::NotAppServer => "codex_not_app_server",
            Failure::Lost => "codex_lost",
            Failure::NoQueue => "codex_no_queue",
            Failure::NoThread => "codex_no_thread",
            Failure::Refused(_) => "codex_refused",
        }
    }

    /// What the seat's conversation shows.
    pub fn words(&self) -> String {
        match self {
            Failure::Refused(m) => format!("Codex 桌面版拒收這封信：{m}"),
            other => say(other.word()).to_owned(),
        }
    }
}

impl From<Failure> for TransportError {
    fn from(f: Failure) -> Self {
        match f {
            Failure::NotSet => TransportError::NotSet,
            Failure::NoServer | Failure::Lost => TransportError::Failed(f.words()),
            Failure::NotAppServer | Failure::NoQueue | Failure::NoThread | Failure::Refused(_) => {
                TransportError::Refused(f.words())
            }
        }
    }
}

/// A reason word of this transport in plain words (the health check's [`super::health::say`]
/// asks here for the words it does not know).
pub fn say(reason: &str) -> &'static str {
    match reason {
        "codex_not_set" => "還沒設定 Codex 桌面版的位址和對話編號",
        "codex_no_server" => {
            "連不上 Codex 桌面版（App Server 沒開，或位址設錯）；先打開 Codex 桌面版和它的 App Server"
        }
        "codex_not_app_server" => "這個位址有東西在聽，但不是 Codex 的 App Server",
        "codex_lost" => "連上 Codex 桌面版後斷線，或等太久沒回應，稍後再試",
        "codex_no_queue" => "這版 Codex 的 App Server 沒有對話佇列，請把 Codex 更新到新版",
        "codex_no_thread" => "Codex 桌面版找不到這個對話編號，請確認編號，或先在桌面版打開那條對話",
        "codex_refused" => "Codex 桌面版拒絕了這次要求",
        "codex_not_picked" => {
            "信已排進 Codex 桌面那條對話的佇列，還沒開始跑（桌面版要開著、那條對話閒著才會接手）"
        }
        "codex_reply_late" => "Codex 桌面版開始跑很久了還沒回",
        _ => "沒過（原因不明）",
    }
}

/// The SHA-256 of a letter as it was queued (trimmed), in hex: how its turn is found again.
pub fn fingerprint(text: &str) -> String {
    sha2::Sha256::digest(text.trim().as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The UUID a letter's submission carries (`clientUserMessageId`), made from the letter's id, so
/// the same letter tried again (the line dropped before the answer came) names the same message.
/// Whether the App Server drops the second one is not known (not tested against a real one).
pub fn client_id(letter: &str) -> String {
    let d = sha2::Sha256::digest(format!("aibd letter {letter}").as_bytes());
    let mut uid = [0u8; 16];
    uid.copy_from_slice(&d[..16]);
    uid[6] = (uid[6] & 0x0f) | 0x40;
    uid[8] = (uid[8] & 0x3f) | 0x80;
    let h: String = uid.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

/// A JSON-RPC conversation with the App Server (the 1.x wire: `id`, `method`, `params`, no
/// `jsonrpc` member).
pub struct Rpc {
    conn: Conn,
    next: u64,
}

fn ws_failure(e: WsError) -> Failure {
    match e {
        WsError::Connect => Failure::NoServer,
        WsError::Handshake => Failure::NotAppServer,
        WsError::Closed | WsError::Protocol => Failure::Lost,
    }
}

/// Whether an error answer says the method does not exist.
fn method_missing(err: &Value) -> bool {
    err["code"].as_i64() == Some(-32601) || {
        let m = err["message"].as_str().unwrap_or("").to_ascii_lowercase();
        m.contains("method not found")
            || m.contains("unknown method")
            || m.contains("unknown variant")
    }
}

/// Whether an error answer says the thread is not there.
fn thread_missing(err: &Value) -> bool {
    let m = err["message"].as_str().unwrap_or("").to_ascii_lowercase();
    m.contains("thread")
        && (m.contains("not found") || m.contains("no such") || m.contains("not loaded"))
}

fn short(err: &Value) -> String {
    err["message"]
        .as_str()
        .unwrap_or("（沒有說明）")
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect()
}

impl Rpc {
    /// Connect and introduce ourselves.
    pub fn open(ep: &Endpoint) -> Result<Rpc, Failure> {
        let conn = Conn::connect(ep, TIMEOUT).map_err(ws_failure)?;
        let mut rpc = Rpc { conn, next: 0 };
        rpc.call(
            "initialize",
            json!({
                "clientInfo": {"name": "ez2_aibd", "title": "aibd", "version": env!("CARGO_PKG_VERSION")},
                // thread/queue/* are experimental in the App Server (1.x: 0.156.1)
                "capabilities": {"experimentalApi": true},
            }),
        )
        .map_err(|e| match e {
            Err(v) => Failure::Refused(short(&v)),
            Ok(f) => f,
        })?;
        rpc.notify("initialized")?;
        Ok(rpc)
    }

    fn notify(&mut self, method: &str) -> Result<(), Failure> {
        let m = json!({"method": method, "params": {}}).to_string();
        self.conn.send_text(&m).map_err(ws_failure)
    }

    /// One call: `Ok(result)`, or `Err(Ok(failure))` when the wire failed, or `Err(Err(error))`
    /// with the App Server's error member. A request from the App Server that arrives meanwhile
    /// (an approval, a tool call) is refused: those belong to the desktop app and its owner.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, Result<Failure, Value>> {
        self.next += 1;
        let id = self.next;
        let m = json!({"id": id, "method": method, "params": params}).to_string();
        self.conn.send_text(&m).map_err(|e| Ok(ws_failure(e)))?;
        let deadline = Instant::now() + Duration::from_secs(CALL_SECS);
        loop {
            if Instant::now() > deadline {
                return Err(Ok(Failure::Lost));
            }
            let raw = match self.conn.recv_text() {
                Ok(Some(t)) => t,
                Ok(None) => return Err(Ok(Failure::Lost)),
                Err(e) => return Err(Ok(ws_failure(e))),
            };
            let Ok(msg) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            if msg.get("method").is_some() {
                if let Some(their) = msg.get("id") {
                    let no = json!({"id": their, "error": {
                        "code": -32000,
                        "message": "aibd does not answer this; it belongs to the Codex desktop app",
                    }})
                    .to_string();
                    let _ = self.conn.send_text(&no);
                }
                continue;
            }
            if msg.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            if let Some(err) = msg.get("error") {
                return Err(Err(err.clone()));
            }
            return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
        }
    }

    /// Put `text` in the thread's queue; the queued submission's id ("" when not given).
    /// `client_id` is [`client_id`] of the letter.
    pub fn queue_add(
        &mut self,
        thread: &str,
        text: &str,
        client_id: &str,
    ) -> Result<String, Failure> {
        let r = self.call(
            "thread/queue/add",
            json!({"threadId": thread, "clientUserMessageId": client_id,
                   "input": [{"type": "text", "text": text}]}),
        );
        match r {
            Ok(v) => Ok(v["queuedSubmission"]["id"]
                .as_str()
                .unwrap_or("")
                .to_owned()),
            Err(Ok(f)) => Err(f),
            Err(Err(e)) if method_missing(&e) => Err(Failure::NoQueue),
            Err(Err(e)) if thread_missing(&e) => Err(Failure::NoThread),
            Err(Err(e)) => Err(Failure::Refused(short(&e))),
        }
    }

    /// The thread's last [`TURNS`] turns, oldest first.
    pub fn turns(&mut self, thread: &str) -> Result<Vec<TurnView>, Failure> {
        let paged = self.call(
            "thread/turns/list",
            json!({"threadId": thread, "limit": TURNS, "sortDirection": "desc"}),
        );
        let list = match paged {
            Ok(v) if v["data"].is_array() => {
                let mut d = v["data"].as_array().cloned().unwrap_or_default();
                d.reverse();
                d
            }
            Ok(_) | Err(Err(_)) => {
                if let Err(Err(e)) = &paged {
                    if thread_missing(e) {
                        return Err(Failure::NoThread);
                    }
                }
                // an older App Server: the whole conversation, the last turns kept
                match self.call(
                    "thread/read",
                    json!({"threadId": thread, "includeTurns": true}),
                ) {
                    Ok(v) => {
                        let all = v["thread"]["turns"].as_array().cloned().unwrap_or_default();
                        let skip = all.len().saturating_sub(TURNS as usize);
                        all.into_iter().skip(skip).collect()
                    }
                    Err(Ok(f)) => return Err(f),
                    Err(Err(e)) if thread_missing(&e) => return Err(Failure::NoThread),
                    Err(Err(e)) => return Err(Failure::Refused(short(&e))),
                }
            }
            Err(Ok(f)) => return Err(f),
        };
        Ok(list.iter().map(TurnView::of).collect())
    }

    /// Whether the App Server knows the thread (without its turns).
    pub fn thread_known(&mut self, thread: &str) -> Result<(), Failure> {
        match self.call(
            "thread/read",
            json!({"threadId": thread, "includeTurns": false}),
        ) {
            Ok(v) if v["thread"].is_object() => Ok(()),
            Ok(_) => Err(Failure::NoThread),
            Err(Ok(f)) => Err(f),
            Err(Err(e)) if thread_missing(&e) => Err(Failure::NoThread),
            Err(Err(e)) => Err(Failure::Refused(short(&e))),
        }
    }

    /// Say goodbye.
    pub fn close(self) {
        self.conn.close();
    }
}

/// What one turn of the desktop conversation holds, as far as this transport reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TurnView {
    pub id: String,
    /// `completed`, `inProgress`, `interrupted`, `failed` (as the App Server says).
    pub status: String,
    /// The person's words that started it (its user message's text parts).
    pub user_text: String,
    /// What the agent said, in order (tool items are not read).
    pub agent: Vec<String>,
}

impl TurnView {
    pub fn of(turn: &Value) -> TurnView {
        let mut t = TurnView {
            id: turn["id"].as_str().unwrap_or("").to_owned(),
            status: turn["status"].as_str().unwrap_or("").to_owned(),
            ..TurnView::default()
        };
        for it in turn["items"].as_array().into_iter().flatten() {
            match it["type"].as_str() {
                Some("userMessage") if t.user_text.is_empty() => {
                    t.user_text = match &it["content"] {
                        Value::Array(parts) => parts
                            .iter()
                            .filter(|p| matches!(p["type"].as_str(), Some("text" | "input_text")))
                            .filter_map(|p| p["text"].as_str())
                            .collect::<Vec<_>>()
                            .join("\n"),
                        Value::String(s) => s.clone(),
                        _ => it["text"].as_str().unwrap_or("").to_owned(),
                    };
                }
                Some("agentMessage") => {
                    if let Some(s) = it["text"].as_str().filter(|s| !s.trim().is_empty()) {
                        t.agent.push(s.to_owned());
                    }
                }
                _ => {}
            }
        }
        t
    }

    fn finished(&self) -> bool {
        matches!(self.status.as_str(), "completed" | "interrupted" | "failed")
    }
}

/// One letter in the desktop queue, waiting for its turn (kept by [`super::codex_pass`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Pending {
    /// The letter's id (the delivery row's).
    pub id: String,
    pub seat: String,
    pub thread: String,
    #[serde(default)]
    pub post_id: Option<String>,
    /// [`fingerprint`] of the text as queued.
    pub sha: String,
    /// When it was queued, unix seconds.
    pub at: i64,
    /// Whether its turn has started.
    #[serde(default)]
    pub read: bool,
    /// The turn that took it, once seen.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub turn: String,
}

/// What the turns say about the letters in the queue: each letter is matched to the turn that
/// took it, or else to the oldest turn not matched yet whose user message has its fingerprint; a
/// turn that started is 已讀, a finished one is the reply (its agent messages, or a line saying
/// it stopped). `used` are the turns that answered earlier letters: the same words sent again
/// wait for a turn of their own, never the old answer. Each response comes with its turn's id.
pub fn match_turns(
    pending: &[Pending],
    turns: &[TurnView],
    used: &[String],
) -> Vec<(Response, String)> {
    let known = |t: &TurnView| {
        !t.id.is_empty() && (used.contains(&t.id) || pending.iter().any(|p| p.turn == t.id))
    };
    let mut taken: Vec<bool> = turns.iter().map(known).collect();
    let mut out = Vec::new();
    let mut order: Vec<&Pending> = pending.iter().collect();
    order.sort_by_key(|p| p.at);
    for p in order {
        let own = turns
            .iter()
            .position(|t| !p.turn.is_empty() && t.id == p.turn);
        let Some(i) = own.or_else(|| {
            (0..turns.len()).find(|&i| !taken[i] && fingerprint(&turns[i].user_text) == p.sha)
        }) else {
            continue;
        };
        taken[i] = true;
        let t = &turns[i];
        if t.finished() {
            let text = if t.status == "completed" && !t.agent.is_empty() {
                t.agent.join("\n\n")
            } else if t.status == "completed" {
                format!("{BY_AIBD}Dots 這一輪跑完了，但沒有留下文字回覆。")
            } else {
                format!(
                    "{BY_AIBD}Dots 這一輪沒有跑完（{}），可以在 Codex 桌面版看原因。",
                    t.status
                )
            };
            out.push((
                Response::Reply {
                    letter: p.id.clone(),
                    text: text.chars().take(REPLY_MAX).collect(),
                },
                t.id.clone(),
            ));
        } else if !p.read {
            out.push((
                Response::Read {
                    letter: p.id.clone(),
                },
                t.id.clone(),
            ));
        }
    }
    out
}

/// The text that goes into the desktop queue: the letter, and a line naming the files Dots
/// cannot take (pictures included: Dots does not see them here).
pub fn queued_text(cap: &Cap, letter: &Letter) -> String {
    let mut all: Vec<PathBuf> = Vec::new();
    if !cap.sees_images {
        all.extend(letter.images.iter().cloned());
    }
    if !cap.takes_files {
        all.extend(letter.files.iter().cloned());
    }
    match super::transport_api::files_note(&all) {
        Some(note) => format!("{}\n\n{note}", letter.text),
        None => letter.text.clone(),
    }
}

/// The queue's record as the transport reads it ([`super::codex_pass`] keeps it).
pub trait Record: Send + Sync {
    /// The letters in the queue.
    fn pending(&self) -> Vec<Pending> {
        Vec::new()
    }
    /// The turns that answered earlier letters.
    fn used(&self) -> Vec<String> {
        Vec::new()
    }
    /// The turn `turn` took the letter `letter`.
    fn took(&self, _letter: &str, _turn: &str) {}
}

/// No record: a transport that is only asked whether it is reached.
pub struct NoRecord;

impl Record for NoRecord {}

/// The Codex desktop transport for one bot row.
pub struct Codex {
    cap: &'static Cap,
    data_dir: PathBuf,
    record: Box<dyn Record>,
}

impl Codex {
    /// The transport of row `cap`, reading its settings in `data_dir`; `record` gives the
    /// letters in the queue when it looks for replies.
    pub fn new(cap: &'static Cap, data_dir: PathBuf, record: Box<dyn Record>) -> Self {
        Codex {
            cap,
            data_dir,
            record,
        }
    }

    fn settings(&self) -> Result<Settings, Failure> {
        Settings::load(&self.data_dir, self.cap.id)
            .ok()
            .flatten()
            .ok_or(Failure::NotSet)
    }

    fn send_letter(&self, letter: &Letter) -> Result<String, Failure> {
        let s = self.settings()?;
        let text = queued_text(self.cap, letter);
        let mut rpc = Rpc::open(&s.ep()?)?;
        let r = rpc.queue_add(&s.thread_id, &text, &client_id(&letter.id));
        rpc.close();
        r.map(|_| fingerprint(&text))
    }

    fn look(&self) -> Result<Vec<Response>, Failure> {
        let pending = self.record.pending();
        if pending.is_empty() {
            return Ok(Vec::new());
        }
        let s = self.settings()?;
        let mut rpc = Rpc::open(&s.ep()?)?;
        let turns = rpc.turns(&s.thread_id);
        rpc.close();
        let found = match_turns(&pending, &turns?, &self.record.used());
        for (r, turn) in &found {
            let (Response::Read { letter } | Response::Reply { letter, .. }) = r;
            self.record.took(letter, turn);
        }
        Ok(found.into_iter().map(|(r, _)| r).collect())
    }

    /// Steps 1 and 2 of the health check: the settings, then the App Server reached and the
    /// thread known. Nothing is queued for it.
    pub fn reach(&self) -> Result<(), Failure> {
        let s = self.settings()?;
        let mut rpc = Rpc::open(&s.ep()?)?;
        let r = rpc.thread_known(&s.thread_id);
        rpc.close();
        r
    }
}

impl Transport for Codex {
    fn cap(&self) -> &'static Cap {
        self.cap
    }

    /// Queued: the reply comes on a later look; `remote` is the letter's [`fingerprint`].
    fn send(&self, letter: &Letter) -> Result<Sent, TransportError> {
        self.send_letter(letter)
            .map(|remote| Sent::Posted { remote })
            .map_err(TransportError::from)
    }

    fn poll(&self) -> Result<Vec<Response>, TransportError> {
        self.look().map_err(TransportError::from)
    }

    /// Settings and reach only; the queue's own record fills the rest ([`super::codex_pass::health`]).
    fn health(&self) -> Health {
        let mut h = Health::untried();
        let mut set = |step: Step, ok: bool, why: Option<&str>| {
            if let Some(r) = h.steps.iter_mut().find(|r| r.step == step) {
                r.ok = Some(ok);
                r.why = why.map(str::to_owned);
            }
        };
        match self.settings() {
            Err(f) => set(Step::Settings, false, Some(f.word())),
            Ok(_) => {
                set(Step::Settings, true, None);
                match self.reach() {
                    Ok(()) => set(Step::Credentials, true, None),
                    Err(f) => set(Step::Credentials, false, Some(f.word())),
                }
            }
        }
        h
    }
}

#[cfg(test)]
pub(crate) mod fake {
    //! A small fake App Server on the loopback: enough of the 1.x wire to drive the transport.
    use super::*;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    /// What the fake knows and what it was asked.
    #[derive(Default)]
    pub struct World {
        pub thread: String,
        pub queued: Vec<String>,
        pub turns: Vec<Value>,
        pub has_turns_list: bool,
        pub asked: Vec<String>,
        /// Send an approval request before answering the next call.
        pub nag: bool,
        /// Answers the App Server's approval request got.
        pub answers_to_nag: Vec<Value>,
    }

    fn read_frame(s: &mut TcpStream) -> Option<(u8, Vec<u8>)> {
        let mut h = [0u8; 2];
        s.read_exact(&mut h).ok()?;
        let mut len = u64::from(h[1] & 0x7f);
        if len == 126 {
            let mut b = [0u8; 2];
            s.read_exact(&mut b).ok()?;
            len = u64::from(u16::from_be_bytes(b));
        } else if len == 127 {
            let mut b = [0u8; 8];
            s.read_exact(&mut b).ok()?;
            len = u64::from_be_bytes(b);
        }
        let mut key = [0u8; 4];
        s.read_exact(&mut key).ok()?;
        let mut p = vec![0u8; len as usize];
        s.read_exact(&mut p).ok()?;
        for (i, b) in p.iter_mut().enumerate() {
            *b ^= key[i % 4];
        }
        Some((h[0] & 0x0f, p))
    }

    /// A server frame (unmasked); long messages come in two pieces to test continuation.
    fn write_text(s: &mut TcpStream, text: &str) {
        let b = text.as_bytes();
        let cut = if b.len() > 200 { b.len() / 2 } else { b.len() };
        let piece = |op: u8, fin: bool, p: &[u8]| {
            let mut f = vec![(if fin { 0x80 } else { 0 }) | op];
            if p.len() < 126 {
                f.push(p.len() as u8);
            } else {
                f.push(126);
                f.extend_from_slice(&(p.len() as u16).to_be_bytes());
            }
            f.extend_from_slice(p);
            f
        };
        let _ = s.write_all(&piece(0x9, true, b"ping"));
        if cut == b.len() {
            let _ = s.write_all(&piece(0x1, true, b));
        } else {
            let _ = s.write_all(&piece(0x1, false, &b[..cut]));
            let _ = s.write_all(&piece(0x0, true, &b[cut..]));
        }
    }

    fn serve(mut s: TcpStream, w: Arc<Mutex<World>>) {
        let mut head = Vec::new();
        let mut b = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if s.read_exact(&mut b).is_err() {
                return;
            }
            head.push(b[0]);
        }
        let head = String::from_utf8_lossy(&head).to_string();
        let key = head
            .lines()
            .find_map(|l| l.strip_prefix("Sec-WebSocket-Key: "))
            .unwrap_or("")
            .trim()
            .to_owned();
        let ans = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {}\r\n\r\n",
            crate::bot::ws::accept_of(&key)
        );
        let _ = s.write_all(ans.as_bytes());
        while let Some((op, p)) = read_frame(&mut s) {
            match op {
                0x8 => return,
                0xA => continue,
                _ => {}
            }
            let msg: Value = serde_json::from_slice(&p).unwrap_or(Value::Null);
            let mut w = w.lock().unwrap();
            if msg.get("method").is_none() {
                // an answer to our approval request
                w.answers_to_nag.push(msg);
                continue;
            }
            let method = msg["method"].as_str().unwrap_or("").to_owned();
            w.asked.push(method.clone());
            let Some(id) = msg.get("id").cloned() else {
                continue;
            };
            if w.nag {
                w.nag = false;
                write_text(
                    &mut s,
                    &json!({"id": 900, "method": "item/commandExecution/requestApproval",
                            "params": {"command": "rm -rf /"}})
                    .to_string(),
                );
                write_text(
                    &mut s,
                    &json!({"method": "turn/started", "params": {}}).to_string(),
                );
            }
            let p = &msg["params"];
            let wrong_thread = p.get("threadId").is_some() && p["threadId"] != w.thread.as_str();
            let answer = if wrong_thread {
                json!({"id": id, "error": {"code": -32000, "message": "thread not found"}})
            } else {
                match method.as_str() {
                    "initialize" => json!({"id": id, "result": {"userAgent": "fake/0.156.1"}}),
                    "thread/queue/add" => {
                        let text = p["input"][0]["text"].as_str().unwrap_or("").to_owned();
                        w.queued.push(text);
                        json!({"id": id, "result": {"queuedSubmission": {"id": "qs_1"}}})
                    }
                    "thread/turns/list" if w.has_turns_list => {
                        let mut d = w.turns.clone();
                        d.reverse();
                        json!({"id": id, "result": {"data": d}})
                    }
                    "thread/read" => {
                        let mut th = json!({"id": w.thread});
                        if p["includeTurns"] == true {
                            th["turns"] = json!(w.turns);
                        }
                        json!({"id": id, "result": {"thread": th}})
                    }
                    _ => {
                        json!({"id": id, "error": {"code": -32601, "message": "Method not found"}})
                    }
                }
            };
            write_text(&mut s, &answer.to_string());
        }
    }

    /// Start the fake; its `ws://127.0.0.1:PORT` address.
    pub fn start(w: Arc<Mutex<World>>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(s) = s else { return };
                let w = w.clone();
                std::thread::spawn(move || serve(s, w));
            }
        });
        format!("ws://127.0.0.1:{port}")
    }

    pub fn turn(id: &str, status: &str, user: &str, agent: &[&str]) -> Value {
        let mut items = vec![json!({"type": "userMessage", "id": format!("{id}u"),
                                    "content": [{"type": "text", "text": user}]})];
        items.push(json!({"type": "commandExecution", "id": format!("{id}c"), "command": "ls"}));
        for (i, a) in agent.iter().enumerate() {
            items.push(json!({"type": "agentMessage", "id": format!("{id}a{i}"), "text": a}));
        }
        json!({"id": id, "status": status, "items": items})
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{start, turn, World};
    use super::*;
    use std::sync::{Arc, Mutex};

    const THREAD: &str = "0199a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b";

    fn cap() -> &'static Cap {
        super::super::caps::of(DOTS).unwrap()
    }

    fn setup(w: &Arc<Mutex<World>>) -> (tempfile::TempDir, Settings) {
        w.lock().unwrap().thread = THREAD.into();
        let d = tempfile::tempdir().unwrap();
        let s = Settings {
            endpoint: start(w.clone()),
            thread_id: THREAD.into(),
        };
        s.save(d.path(), DOTS).unwrap();
        (d, s)
    }

    fn pending(id: &str, text: &str, at: i64) -> Pending {
        Pending {
            id: id.into(),
            seat: "seat_x".into(),
            thread: "th".into(),
            post_id: None,
            sha: fingerprint(text),
            at,
            read: false,
            turn: String::new(),
        }
    }

    /// A record the test fills.
    struct Kept(Arc<Mutex<Vec<Pending>>>);
    impl Record for Kept {
        fn pending(&self) -> Vec<Pending> {
            self.0.lock().unwrap().clone()
        }
    }

    #[test]
    fn settings_take_only_a_local_address_and_a_uuid() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(d.path(), DOTS), Ok(None));
        let good = Settings {
            endpoint: "ws://127.0.0.1:4500".into(),
            thread_id: THREAD.into(),
        };
        good.save(d.path(), DOTS).unwrap();
        assert_eq!(Settings::load(d.path(), DOTS), Ok(Some(good.clone())));
        let far = Settings {
            endpoint: "ws://192.0.2.1:4500".into(),
            ..good.clone()
        };
        assert_eq!(far.save(d.path(), DOTS), Err("bot_codex_shape"));
        let bad_id = Settings {
            thread_id: "seat-12345".into(),
            ..good
        };
        assert_eq!(bad_id.save(d.path(), DOTS), Err("bot_codex_shape"));
        std::fs::write(
            d.path().join(settings_file(DOTS)),
            br#"{"endpoint":"ws://127.0.0.1:1","thread_id":"x","more":1}"#,
        )
        .unwrap();
        assert!(Settings::load(d.path(), DOTS).is_err());
    }

    #[test]
    fn a_letter_is_queued_and_its_turn_answers_it() {
        let w = Arc::new(Mutex::new(World {
            has_turns_list: true,
            nag: true,
            ..World::default()
        }));
        let (d, _) = setup(&w);
        let kept: Arc<Mutex<Vec<Pending>>> = Arc::default();
        let k = kept.clone();
        let t = Codex::new(cap(), d.path().to_path_buf(), Box::new(Kept(k)));
        let letter = Letter {
            seat: "seat_x".into(),
            id: "q_0000000000000001".into(),
            text: "幫我看一下這段".into(),
            files: vec![PathBuf::from("/a/plan.pdf")],
            ..Letter::default()
        };
        let Ok(Sent::Posted { remote }) = t.send(&letter) else {
            panic!("not posted");
        };
        {
            let w = w.lock().unwrap();
            assert_eq!(w.queued.len(), 1);
            assert!(w.queued[0].starts_with("幫我看一下這段") && w.queued[0].contains("plan.pdf"));
            assert_eq!(remote, fingerprint(&w.queued[0]));
            // never takes the thread, never starts a turn
            assert!(!w
                .asked
                .iter()
                .any(|m| m == "thread/resume" || m == "turn/start"));
            // the approval request it saw was refused, not approved
            assert_eq!(w.answers_to_nag.len(), 1);
            assert!(w.answers_to_nag[0]["error"].is_object());
        }
        // nothing pending: no look at all
        assert_eq!(t.poll(), Ok(vec![]));
        let queued = w.lock().unwrap().queued[0].clone();
        kept.lock().unwrap().push(Pending {
            sha: remote.clone(),
            ..pending(&letter.id, "", 10)
        });
        // its turn started: 已讀
        w.lock().unwrap().turns = vec![
            turn("t0", "completed", "別的話", &["別的回答"]),
            turn("t1", "inProgress", &queued, &[]),
        ];
        assert_eq!(
            t.poll(),
            Ok(vec![Response::Read {
                letter: letter.id.clone()
            }])
        );
        // finished: the reply is its agent messages (a long one comes in pieces)
        let long = "長".repeat(300);
        w.lock().unwrap().turns[1] = turn("t1", "completed", &queued, &["看過了。", &long]);
        assert_eq!(
            t.poll(),
            Ok(vec![Response::Reply {
                letter: letter.id.clone(),
                text: format!("看過了。\n\n{long}")
            }])
        );
    }

    #[test]
    fn an_older_app_server_is_read_whole_and_a_wrong_thread_is_named() {
        let w = Arc::new(Mutex::new(World::default()));
        let (d, s) = setup(&w);
        w.lock().unwrap().turns = vec![turn("t1", "completed", "你好", &["嗨"])];
        let mut rpc = Rpc::open(&Endpoint::parse(&s.endpoint).unwrap()).unwrap();
        let got = rpc.turns(THREAD).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].user_text, "你好");
        assert_eq!(got[0].agent, vec!["嗨".to_owned()]);
        assert_eq!(
            rpc.turns("0199a1b2-c3d4-7e5f-8a9b-000000000000"),
            Err(Failure::NoThread)
        );
        rpc.close();
        // the health check's first two steps: reached and known
        let t = Codex::new(cap(), d.path().to_path_buf(), Box::new(NoRecord));
        let h = t.health();
        assert_eq!(h.steps[0].ok, Some(true));
        assert_eq!(h.steps[1].ok, Some(true));
    }

    #[test]
    fn nothing_listening_is_said_plainly() {
        let d = tempfile::tempdir().unwrap();
        let t = Codex::new(cap(), d.path().to_path_buf(), Box::new(NoRecord));
        assert_eq!(t.health().stuck_at().map(|s| s.step), Some(Step::Settings));
        // a port nothing listens on
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        drop(l);
        Settings {
            endpoint: format!("ws://127.0.0.1:{port}"),
            thread_id: THREAD.into(),
        }
        .save(d.path(), DOTS)
        .unwrap();
        let h = t.health();
        assert_eq!(h.steps[1].ok, Some(false));
        assert_eq!(h.steps[1].why.as_deref(), Some("codex_no_server"));
        let e = t.send(&Letter::default()).unwrap_err();
        assert!(e.retry(), "no server is worth trying again");
        assert!(!say("codex_no_server").contains("沒過"));
    }

    #[test]
    fn the_oldest_letter_takes_the_oldest_matching_turn() {
        let p = vec![pending("q_b", "同一句", 20), pending("q_a", "同一句", 10)];
        let turns = vec![
            TurnView {
                id: "t1".into(),
                status: "completed".into(),
                user_text: "同一句\n".into(),
                agent: vec!["第一".into()],
            },
            TurnView {
                id: "t2".into(),
                status: "interrupted".into(),
                user_text: "同一句".into(),
                agent: vec![],
            },
        ];
        let r = match_turns(&p, &turns, &[]);
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[0],
            (
                Response::Reply {
                    letter: "q_a".into(),
                    text: "第一".into()
                },
                "t1".into()
            )
        );
        let Response::Reply { letter, text } = &r[1].0 else {
            panic!()
        };
        assert_eq!(letter, "q_b");
        assert!(text.starts_with(BY_AIBD) && text.contains("interrupted"));
        // a letter already read is not read again; one with no turn yet says nothing
        let mut seen = pending("q_c", "還在跑", 30);
        seen.read = true;
        let running = TurnView {
            id: "t3".into(),
            status: "inProgress".into(),
            user_text: "還在跑".into(),
            agent: vec![],
        };
        assert!(match_turns(&[seen, pending("q_d", "沒排到", 40)], &[running], &[]).is_empty());
    }

    /// The same words sent twice: the second letter waits for its own turn; the turn that
    /// answered the first never answers it too.
    #[test]
    fn the_same_words_again_wait_for_a_turn_of_their_own() {
        let t = |id: &str, status: &str, said: &str| TurnView {
            id: id.into(),
            status: status.into(),
            user_text: "繼續".into(),
            agent: vec![said.into()],
        };
        let used = vec!["t1".to_owned()];
        let old = [t("t1", "completed", "舊的回答")];
        let p = [pending("q_b", "繼續", 20)];
        assert!(
            match_turns(&p, &old, &used).is_empty(),
            "reason: old_answer_given_again"
        );
        let both = [
            t("t1", "completed", "舊的回答"),
            t("t2", "completed", "新的回答"),
        ];
        let r = match_turns(&p, &both, &used);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].1, "t2");
        // a letter whose turn is known keeps it, whatever else matches
        let mut mine = pending("q_a", "繼續", 10);
        mine.turn = "t2".into();
        let r = match_turns(&[mine, pending("q_b", "繼續", 20)], &both, &[]);
        assert_eq!((r[0].1.as_str(), r[1].1.as_str()), ("t2", "t1"));
    }

    /// A letter tried again after the line dropped names the same message.
    #[test]
    fn a_letter_tried_again_carries_the_same_message_id() {
        let a = client_id("q_0000000000000001");
        assert!(uuid_ok(&a));
        assert_eq!(a, client_id("q_0000000000000001"));
        assert_ne!(a, client_id("q_0000000000000002"));
    }

    #[test]
    fn every_failure_has_plain_words() {
        for f in [
            Failure::NotSet,
            Failure::NoServer,
            Failure::NotAppServer,
            Failure::Lost,
            Failure::NoQueue,
            Failure::NoThread,
        ] {
            assert!(!f.words().contains("沒過"), "{f:?}");
        }
        assert!(Failure::Refused("x".into()).words().contains('x'));
        assert!(!TransportError::from(Failure::NoQueue).retry());
        assert!(TransportError::from(Failure::Lost).retry());
    }
}
