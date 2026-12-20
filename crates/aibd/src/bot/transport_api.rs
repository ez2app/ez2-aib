//! The API transport (shared bot core plan §9, batch 5): a bot seat whose letters go as one
//! OpenAI-compatible chat completions request and whose reply comes back in the answer
//! ([`Sent::Answered`]). The first bot on it is Grok ([`GROK`], `grokapi` in
//! [`crate::bot::caps`]).
//!
//! What holds, whatever the bot:
//! - The address and the model are the owner's settings ([`Settings`], `<data>/<id>-api.json`);
//!   nothing about a host, a model or an account is written in this file's code. The address
//!   must be `https://` with a host and nothing else odd in it ([`url_ok`]).
//! - The key is read through [`crate::bot::accounts`] for one request ([`Slot`] `<id>.api_key`)
//!   and zeroed when dropped. It is put together as bytes on curl's standard input, never in an
//!   argument, an environment variable, a file or a log ([`config`]).
//! - The system's own curl ([`crate::duet_mailbox::system_curl`]) with a fixed argument list
//!   ([`CURL_ARGS`]): no `.curlrc`, https only, no redirect, at most [`TIMEOUT_SECS`], an
//!   answer of [`ANSWER_MAX`] at most, an empty environment.
//! - One letter is at most the row's `max_chars` (8000) and a seat sends at most the row's
//!   `per_min` (6) in a minute ([`check_letter`], [`Pace`]); the queue checks both too, these
//!   are the transport's own guard. A request that fails on the way is one try: the queue
//!   retries [`TransportError::Failed`] up to [`TRIES`] times in all (plan §2) and then shows
//!   the last error's words in the seat's conversation ([`Failure::words`]).
//! - The last few turns of the seat's conversation go with the letter ([`HISTORY_TURNS`]); a
//!   bot that sees pictures gets the pictures pasted with the letter ([`load_image`]).
//! - No streaming and no tools: the request asks for neither, and an answer that holds tool
//!   calls is read for its text only. What the bot answers is data: it becomes one reply in
//!   the seat's conversation and nothing else ([`reply_text`]); it opens no seat, changes no
//!   permission and calls no tool.
//! - Its health check asks the API for its model list (`GET <base>/models`), which reaches the
//!   service with the key and costs nothing; no letter is sent for it.

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

use base64::Engine as _;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::bot::accounts::{Key, KeyError, KeyStore, Slot};
use crate::bot::caps::Cap;
use crate::bot::transport::{
    Health, Letter, Response, Sent, Step, Transport, TransportError, Turn,
};

/// Grok's provider word (its row in [`crate::bot::caps`]).
pub const GROK: &str = "grokapi";
/// What the key is for, in its [`Slot`].
pub const KEY_WHAT: &str = "api_key";
/// Turns of the seat's conversation sent before the new letter, at most.
pub const HISTORY_TURNS: usize = 10;
/// Characters of earlier turns sent at most, in all (the newest kept first).
pub const HISTORY_CHARS: usize = 24_000;
/// Tries for one letter in all, the first included (the queue's; plan §2).
pub const TRIES: u32 = 3;
/// How long one request may take, in seconds (plan: two minutes).
pub const TIMEOUT_SECS: u64 = 120;
/// An answer longer than this is not read.
pub const ANSWER_MAX: usize = 1024 * 1024;
/// Pictures with one letter at most.
pub const IMAGES_MAX: usize = 4;
/// Bytes of one picture at most (before base64).
pub const IMAGE_BYTES_MAX: usize = 5 * 1024 * 1024;
/// The longest reply kept (the 1.x ledger's reason limit).
pub const REPLY_MAX: usize = aib_dmq::transition::WHY_MAX_CHARS;

/// The settings file of an API bot: `<data>/<id>-api.json`.
pub fn settings_file(id: &str) -> String {
    format!("{id}-api.json")
}

/// What the owner sets for one API bot.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The API's base address, up to and without `/chat/completions` (for Grok, the address
    /// xAI's documentation gives).
    pub base_url: String,
    /// The model's name, as the API takes it.
    pub model: String,
    /// An optional first message that tells the bot who it is in this seat.
    #[serde(default)]
    pub system: Option<String>,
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
        if !url_ok(&self.base_url) {
            return Err("base_url is not an https address".into());
        }
        if !model_ok(&self.model) {
            return Err("model is not a model name".into());
        }
        if self
            .system
            .as_ref()
            .is_some_and(|s| s.chars().count() > 4000)
        {
            return Err("system is longer than 4000 characters".into());
        }
        Ok(())
    }

    fn base(&self) -> &str {
        self.base_url.trim_end_matches('/')
    }

    /// The address every letter of this bot goes to.
    pub fn endpoint(&self) -> String {
        format!("{}/chat/completions", self.base())
    }

    /// The address the health check reads.
    pub fn models_url(&self) -> String {
        format!("{}/models", self.base())
    }
}

/// `https://host[:port][/path]`: no user, query, fragment, space, quote or control
/// character, at most 200 characters.
pub fn url_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    url.len() <= 200
        && !host.is_empty()
        && !host.starts_with(':')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'))
        && rest
            .bytes()
            .all(|b| b.is_ascii_graphic() && !matches!(b, b'@' | b'?' | b'#' | b'"' | b'\\'))
}

/// A model name: 1 to 100 of `A-Z a-z 0-9 . _ - : /`.
pub fn model_ok(m: &str) -> bool {
    (1..=100).contains(&m.len())
        && m.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
}

/// A picture pasted with the letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub bytes: Vec<u8>,
}

impl Image {
    /// The picture's kind, read from its first bytes (never from a name): PNG, JPEG, GIF or
    /// WebP; anything else is no picture.
    pub fn mime(&self) -> Option<&'static str> {
        let b = &self.bytes;
        if b.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some("image/png")
        } else if b.starts_with(&[0xff, 0xd8, 0xff]) {
            Some("image/jpeg")
        } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
            Some("image/gif")
        } else if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
            Some("image/webp")
        } else {
            None
        }
    }

    fn data_url(&self) -> Option<String> {
        let mime = self.mime()?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&self.bytes);
        Some(format!("data:{mime};base64,{b64}"))
    }
}

/// A picture from the seat's attachment folder: a plain file (no link) of at most
/// [`IMAGE_BYTES_MAX`] bytes that is a picture by its first bytes.
pub fn load_image(path: &Path) -> Result<Image, Failure> {
    let meta = std::fs::symlink_metadata(path).map_err(|_| Failure::BadImage)?;
    if !meta.file_type().is_file() || meta.len() > IMAGE_BYTES_MAX as u64 {
        return Err(Failure::BadImage);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    std::fs::File::open(path)
        .and_then(|f| f.take(IMAGE_BYTES_MAX as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| Failure::BadImage)?;
    let img = Image { bytes };
    if img.bytes.len() > IMAGE_BYTES_MAX || img.mime().is_none() {
        return Err(Failure::BadImage);
    }
    Ok(img)
}

/// Why a letter did not go or came back with nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The letter is longer than the row allows.
    TooLong { chars: usize, max: usize },
    /// The seat already sent its letters for this minute.
    TooFast { wait_secs: u64 },
    /// A picture that is not PNG, JPEG, GIF or WebP, too big, or too many.
    BadImage,
    /// No settings file, or one that is wrong.
    NotSet,
    /// No key for this bot on this computer (or one that does not read).
    NoKey,
    /// The API refused the key (401, 403).
    KeyRefused,
    /// The API said no to the request itself (another 4xx, or an answer too long).
    Refused(u16),
    /// The API is busy (429) or down (5xx).
    Busy(u16),
    /// No answer at all (no network, a timeout, curl missing).
    NoAnswer,
    /// An answer with no text in it.
    Empty,
}

impl Failure {
    /// What the seat's conversation shows (plain Traditional Chinese, no detail of the key).
    pub fn words(&self) -> String {
        match *self {
            Failure::TooLong { chars, max } => {
                format!("這封有 {chars} 字，超過上限 {max} 字，沒有送出。請拆成幾封再送。")
            }
            Failure::TooFast { wait_secs } => {
                format!("這一席這分鐘已經送滿了，約 {wait_secs} 秒後才能再送。")
            }
            Failure::BadImage => {
                "圖片沒有送出：只收 PNG、JPEG、GIF、WebP，一封最多 4 張、每張 5 MB 以內。".into()
            }
            Failure::NotSet => "這個 bot 還沒設定網址和模型，請到 BOT 串接外掛設好再送。".into(),
            Failure::NoKey => {
                "這台電腦還沒放這個 bot 的金鑰，或金鑰檔讀不到，請到 BOT 串接外掛放好再送。".into()
            }
            Failure::KeyRefused => {
                "對方不接受這把金鑰（可能打錯、過期或被停用），請換一把再試。".into()
            }
            Failure::Refused(code) => {
                format!("對方拒收這封信（代碼 {code}），多半是模型名稱或內容不合規定。")
            }
            Failure::Busy(code) => {
                format!("對方忙線或暫時故障（代碼 {code}），請稍後再送。")
            }
            Failure::NoAnswer => {
                format!("連不上對方，或等了 {TIMEOUT_SECS} 秒還沒有回應。")
            }
            Failure::Empty => "對方回了一封空的回覆。".into(),
        }
    }
}

impl From<Failure> for TransportError {
    fn from(f: Failure) -> Self {
        match f {
            Failure::NotSet => TransportError::NotSet,
            Failure::NoKey | Failure::KeyRefused => TransportError::NoCredentials,
            Failure::Busy(_) | Failure::NoAnswer | Failure::Empty => {
                TransportError::Failed(f.words())
            }
            Failure::TooLong { .. } | Failure::TooFast { .. } | Failure::BadImage => {
                TransportError::Refused(f.words())
            }
            Failure::Refused(_) => TransportError::Refused(f.words()),
        }
    }
}

/// The letter checked against the row: its length in characters and its pictures.
pub fn check_letter(cap: &Cap, text: &str, images: &[Image]) -> Result<(), Failure> {
    let chars = text.chars().count();
    if chars > cap.max_chars {
        return Err(Failure::TooLong {
            chars,
            max: cap.max_chars,
        });
    }
    if !images.is_empty() {
        let ok = cap.sees_images
            && images.len() <= IMAGES_MAX
            && images
                .iter()
                .all(|i| i.bytes.len() <= IMAGE_BYTES_MAX && i.mime().is_some());
        if !ok {
            return Err(Failure::BadImage);
        }
    }
    Ok(())
}

/// The turns that go before the letter: at most [`HISTORY_TURNS`], at most
/// [`HISTORY_CHARS`] in all, the newest kept; empty turns left out.
pub fn recent(history: &[Turn]) -> Vec<&Turn> {
    let mut out = Vec::new();
    let mut chars = 0;
    for t in history.iter().rev().filter(|t| !t.text.trim().is_empty()) {
        let n = t.text.chars().count();
        if out.len() == HISTORY_TURNS || chars + n > HISTORY_CHARS {
            break;
        }
        chars += n;
        out.push(t);
    }
    out.reverse();
    out
}

/// A line naming files the bot cannot take (by name only, never their folder).
pub fn files_note(files: &[PathBuf]) -> Option<String> {
    let names: Vec<String> = files
        .iter()
        .filter_map(|f| f.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "（另外附了 {} 個檔案：{}；這個 bot 收不了檔案，所以沒有附上。）",
            names.len(),
            names.join("、")
        )
    })
}

/// The request's body: the model, the optional system message, the recent turns, then the
/// letter (with its pictures as parts). `stream` is off and no `tools` are offered.
pub fn body(s: &Settings, history: &[Turn], text: &str, images: &[Image]) -> String {
    let mut messages = Vec::new();
    if let Some(sys) = s.system.as_deref().filter(|t| !t.trim().is_empty()) {
        messages.push(json!({"role": "system", "content": sys}));
    }
    for t in recent(history) {
        let role = if t.from_bot { "assistant" } else { "user" };
        messages.push(json!({"role": role, "content": t.text}));
    }
    if images.is_empty() {
        messages.push(json!({"role": "user", "content": text}));
    } else {
        let mut parts = vec![json!({"type": "text", "text": text})];
        for url in images.iter().filter_map(Image::data_url) {
            parts.push(json!({"type": "image_url", "image_url": {"url": url}}));
        }
        messages.push(json!({"role": "user", "content": parts}));
    }
    json!({"model": s.model, "messages": messages, "stream": false}).to_string()
}

/// The text of an answer: `choices[0].message.content`, as a string or as text parts. Tool
/// calls and anything else are not read. Cut to [`REPLY_MAX`] characters.
pub fn reply_text(answer: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(answer).ok()?;
    let content = &v["choices"][0]["message"]["content"];
    let text = match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| p["type"] == "text")
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some(text.chars().take(REPLY_MAX).collect())
}

/// What an HTTP status means for the letter.
pub fn judge(status: u16, answer: &[u8]) -> Result<String, Failure> {
    match status {
        200 => reply_text(answer).ok_or(Failure::Empty),
        401 | 403 => Err(Failure::KeyRefused),
        429 | 500..=599 => Err(Failure::Busy(status)),
        _ => Err(Failure::Refused(status)),
    }
}

/// curl's whole argument list, always: no `.curlrc`, the rest read from standard input, https
/// only, no redirect, the time limit, and the status on a last line of its own.
pub const CURL_ARGS: [&str; 17] = [
    "-q",
    "--config",
    "-",
    "--silent",
    "--show-error",
    "--proto",
    "=https",
    "--max-redirs",
    "0",
    "--connect-timeout",
    "20",
    "--max-time",
    "120",
    "--max-filesize",
    "1048576",
    "--write-out",
    "\n%{http_code}",
];

/// What curl reads on its standard input for one request (a POST with `body`, or a GET).
pub fn config(url: &str, body: Option<&str>, key: &Key) -> Vec<u8> {
    let mut out = Vec::new();
    let mut line = |k: &str, v: &str| {
        out.extend_from_slice(format!("{k} = {}\n", crate::pr_api::quoted(v)).as_bytes());
    };
    line("url", url);
    line("request", if body.is_some() { "POST" } else { "GET" });
    line("header", "Accept: application/json");
    line("header", "User-Agent: aibd");
    if let Some(b) = body {
        line("header", "Content-Type: application/json");
        line("data", b);
    }
    // the key's own line is put together as bytes: it never becomes a String
    out.extend_from_slice(b"header = \"Authorization: Bearer ");
    out.extend_from_slice(key.expose());
    out.extend_from_slice(b"\"\n");
    out
}

/// curl's output: the answer, then the status on the last line.
pub fn answer(out: &[u8]) -> Result<(u16, Vec<u8>), Failure> {
    let cut = out
        .iter()
        .rposition(|b| *b == b'\n')
        .ok_or(Failure::NoAnswer)?;
    let status = std::str::from_utf8(&out[cut + 1..])
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|s| *s >= 100)
        .ok_or(Failure::NoAnswer)?;
    if cut > ANSWER_MAX {
        return Err(Failure::Refused(status));
    }
    Ok((status, out[..cut].to_vec()))
}

/// How a request travels: its curl config in, the status and the answer out.
pub trait Wire: Send + Sync {
    fn post(&self, cfg: &[u8]) -> Result<(u16, Vec<u8>), Failure>;
}

/// [`Wire`] through a curl program (the system's own outside tests).
pub struct Curl(pub PathBuf);

impl Wire for Curl {
    fn post(&self, cfg: &[u8]) -> Result<(u16, Vec<u8>), Failure> {
        let mut cmd = Command::new(&self.0);
        cmd.args(CURL_ARGS)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        // Windows' curl.exe cannot open a socket without SystemRoot (Winsock)
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", root);
        }
        let mut child = cmd.spawn().map_err(|_| Failure::NoAnswer)?;
        let wrote = child.stdin.take().map(|mut i| i.write_all(cfg));
        let out = child.wait_with_output().map_err(|_| Failure::NoAnswer)?;
        if !matches!(wrote, Some(Ok(()))) || !out.status.success() {
            return Err(Failure::NoAnswer);
        }
        answer(&out.stdout)
    }
}

/// The wire on this computer: the system's own curl.
pub fn system_wire() -> Curl {
    Curl(crate::duet_mailbox::system_curl(|k| std::env::var(k).ok()))
}

/// One letter, one request: checked against the row, then sent once. The key and the config
/// holding it are zeroed when this returns.
pub fn send_once(
    cap: &Cap,
    s: &Settings,
    key: Key,
    wire: &dyn Wire,
    history: &[Turn],
    text: &str,
    images: &[Image],
) -> Result<String, Failure> {
    check_letter(cap, text, images)?;
    let mut cfg = config(&s.endpoint(), Some(&body(s, history, text, images)), &key);
    drop(key);
    let got = wire.post(&cfg).and_then(|(status, a)| judge(status, &a));
    cfg.fill(0);
    std::hint::black_box(&cfg);
    got
}

/// A seat's letters in the last minute, to keep to the row's `per_min`.
#[derive(Debug, Default, Clone)]
pub struct Pace {
    sent: Vec<i64>,
}

impl Pace {
    /// `now` in seconds: Ok and counted if the seat has room this minute, else how long to
    /// wait.
    pub fn take(&mut self, cap: &Cap, now: i64) -> Result<(), Failure> {
        self.sent.retain(|t| now - *t < 60);
        if self.sent.len() >= cap.per_min as usize {
            let oldest = self.sent.iter().min().copied().unwrap_or(now);
            let wait_secs = (60 - (now - oldest)).max(1) as u64;
            return Err(Failure::TooFast { wait_secs });
        }
        self.sent.push(now);
        Ok(())
    }
}

/// The API transport for one bot row.
pub struct Api {
    cap: &'static Cap,
    data_dir: PathBuf,
    keys: Arc<dyn KeyStore>,
    wire: Arc<dyn Wire>,
    pace: Mutex<HashMap<String, Pace>>,
    now: fn() -> i64,
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Api {
    /// The transport of row `cap` (whose `via` is the API), reading its settings in
    /// `data_dir`, its key from `keys`, and sending through `wire`.
    pub fn new(
        cap: &'static Cap,
        data_dir: PathBuf,
        keys: Arc<dyn KeyStore>,
        wire: Arc<dyn Wire>,
    ) -> Self {
        Api {
            cap,
            data_dir,
            keys,
            wire,
            pace: Mutex::new(HashMap::new()),
            now: unix_now,
        }
    }

    /// The key's slot for this bot.
    pub fn slot(&self) -> Slot {
        Slot {
            bot: self.cap.id,
            what: KEY_WHAT,
        }
    }

    fn settings(&self) -> Result<Settings, Failure> {
        Settings::load(&self.data_dir, self.cap.id)
            .ok()
            .flatten()
            .ok_or(Failure::NotSet)
    }

    fn key(&self) -> Result<Key, Failure> {
        self.keys.read(&self.slot()).map_err(|e| match e {
            KeyError::Missing | KeyError::TooOpen(_) | KeyError::Unreadable => Failure::NoKey,
        })
    }

    fn send_letter(&self, letter: &Letter) -> Result<String, Failure> {
        let s = self.settings()?;
        let mut text = letter.text.clone();
        if !self.cap.takes_files {
            if let Some(note) = files_note(&letter.files) {
                text = format!("{text}\n\n{note}");
            }
        }
        let images = if self.cap.sees_images {
            letter
                .images
                .iter()
                .map(|p| load_image(p))
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        // the person's own text is what the limit counts (the note above is aibd's)
        check_letter(self.cap, &letter.text, &images)?;
        let key = self.key()?;
        self.pace
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(letter.seat.clone())
            .or_default()
            .take(self.cap, (self.now)())?;
        let mut cap = *self.cap;
        // the note may push the text past the row's limit; the person's part was checked
        cap.max_chars = cap.max_chars.max(text.chars().count());
        send_once(
            &cap,
            &s,
            key,
            self.wire.as_ref(),
            &letter.history,
            &text,
            &images,
        )
    }
}

impl Transport for Api {
    fn cap(&self) -> &'static Cap {
        self.cap
    }

    fn send(&self, letter: &Letter) -> Result<Sent, TransportError> {
        self.send_letter(letter)
            .map(|text| Sent::Answered { text })
            .map_err(TransportError::from)
    }

    /// The reply came back with the request: nothing waits here.
    fn poll(&self) -> Result<Vec<Response>, TransportError> {
        Ok(Vec::new())
    }

    fn health(&self) -> Health {
        let mut h = Health::untried();
        let set = |h: &mut Health, step: Step, ok: bool, why: Option<&str>| {
            if let Some(r) = h.steps.iter_mut().find(|r| r.step == step) {
                r.ok = Some(ok);
                r.why = why.map(str::to_owned);
            }
        };
        let Ok(s) = self.settings() else {
            set(&mut h, Step::Settings, false, Some("not_set"));
            return h;
        };
        set(&mut h, Step::Settings, true, None);
        let key = match self.keys.read(&self.slot()) {
            Ok(k) => k,
            Err(e) => {
                set(&mut h, Step::Credentials, false, Some(e.word()));
                return h;
            }
        };
        let mut cfg = config(&s.models_url(), None, &key);
        drop(key);
        let got = self.wire.post(&cfg);
        cfg.fill(0);
        match got {
            Ok((200, _)) => {
                set(&mut h, Step::Credentials, true, None);
                set(&mut h, Step::Send, true, None);
                // an API answers in the same request: it has seen whatever it answers
                set(&mut h, Step::Seen, true, None);
            }
            Ok((401 | 403, _)) => set(&mut h, Step::Credentials, false, Some("key_refused")),
            Ok((status, _)) => {
                set(&mut h, Step::Credentials, true, None);
                let why = if status == 429 || status >= 500 {
                    "busy"
                } else {
                    "refused"
                };
                set(&mut h, Step::Send, false, Some(why));
            }
            Err(_) => {
                set(&mut h, Step::Send, false, Some("no_answer"));
            }
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::accounts::FileStore;

    fn grok() -> &'static Cap {
        crate::bot::caps::of(GROK).unwrap()
    }

    fn settings() -> Settings {
        Settings {
            base_url: "https://api.example.test/v1".into(),
            model: "test-model".into(),
            system: None,
        }
    }

    fn key() -> Key {
        Key::new(b"xk-TEST_key.1".to_vec()).unwrap()
    }

    fn turn(from_bot: bool, text: &str) -> Turn {
        Turn {
            from_bot,
            text: text.into(),
        }
    }

    type Answer = Result<(u16, Vec<u8>), Failure>;

    /// A wire that answers from a list and keeps what it was given.
    struct Fake {
        answers: Mutex<Vec<Answer>>,
        seen: Mutex<Vec<Vec<u8>>>,
    }

    impl Fake {
        fn new(a: Vec<Answer>) -> Arc<Self> {
            Arc::new(Self {
                answers: Mutex::new(a),
                seen: Mutex::new(Vec::new()),
            })
        }
        fn count(&self) -> usize {
            self.seen.lock().unwrap().len()
        }
        fn last(&self) -> String {
            String::from_utf8(self.seen.lock().unwrap().last().unwrap().clone()).unwrap()
        }
    }

    impl Wire for Fake {
        fn post(&self, cfg: &[u8]) -> Result<(u16, Vec<u8>), Failure> {
            self.seen.lock().unwrap().push(cfg.to_vec());
            self.answers.lock().unwrap().remove(0)
        }
    }

    fn ok_answer(text: &str) -> Result<(u16, Vec<u8>), Failure> {
        let v = json!({"choices": [{"message": {"role": "assistant", "content": text}}]});
        Ok((200, v.to_string().into_bytes()))
    }

    /// A data folder with settings and a private key file, and the transport over it.
    fn setup(wire: Arc<Fake>) -> (tempfile::TempDir, Api) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join(settings_file(GROK)),
            r#"{"base_url":"https://api.example.test/v1","model":"test-model"}"#,
        )
        .unwrap();
        let keys = crate::bot::accounts::key_dir(d.path());
        std::fs::create_dir_all(&keys).unwrap();
        let kf = keys.join("grokapi.api_key.key");
        std::fs::write(&kf, b"xk-TEST_key.1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&kf, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let api = Api::new(
            grok(),
            d.path().to_owned(),
            Arc::new(FileStore { dir: keys }),
            wire,
        );
        (d, api)
    }

    fn letter(text: &str) -> Letter {
        Letter {
            seat: "seat_a".into(),
            id: "L1".into(),
            text: text.into(),
            ..Letter::default()
        }
    }

    #[test]
    fn settings_take_https_addresses_and_model_names_only() {
        assert!(settings().check().is_ok());
        assert_eq!(
            settings().endpoint(),
            "https://api.example.test/v1/chat/completions"
        );
        assert_eq!(
            settings().models_url(),
            "https://api.example.test/v1/models"
        );
        for bad in [
            "http://api.example.test/v1",
            "https://",
            "https://u:p@host/v1",
            "https://host/v1?x=1",
            "https://host/v1#f",
            "https://host/v 1",
            "https://host/\"v1",
            "ftp://host",
        ] {
            assert!(!url_ok(bad), "{bad}");
        }
        assert!(url_ok("https://host.example:8443/v1/"));
        assert!(model_ok("grok-x.y") && !model_ok("") && !model_ok("a b") && !model_ok("a\"b"));
    }

    #[test]
    fn the_settings_file_refuses_unknown_fields_and_is_optional() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(dir.path(), GROK), Ok(None));
        let f = dir.path().join(settings_file(GROK));
        std::fs::write(&f, r#"{"base_url":"https://a.test/v1","model":"m"}"#).unwrap();
        assert!(Settings::load(dir.path(), GROK).unwrap().is_some());
        // a key never goes in the settings: the field is refused
        std::fs::write(
            &f,
            r#"{"base_url":"https://a.test/v1","model":"m","key":"x"}"#,
        )
        .unwrap();
        assert!(Settings::load(dir.path(), GROK).is_err());
        std::fs::write(&f, r#"{"base_url":"http://a.test/v1","model":"m"}"#).unwrap();
        assert!(Settings::load(dir.path(), GROK).is_err());
    }

    #[test]
    fn the_key_goes_on_its_own_line_and_nowhere_else() {
        let cfg = config("https://a.test/v1/chat/completions", Some("{}"), &key());
        let text = String::from_utf8(cfg).unwrap();
        assert!(text.starts_with("url = \"https://a.test/v1/chat/completions\"\n"));
        assert!(text.contains("request = \"POST\"\n"));
        assert!(text.ends_with("header = \"Authorization: Bearer xk-TEST_key.1\"\n"));
        assert_eq!(text.matches("xk-TEST").count(), 1);
        let get = String::from_utf8(config("https://a.test/v1/models", None, &key())).unwrap();
        assert!(get.contains("request = \"GET\"\n") && !get.contains("data = "));
        // the fixed argument list holds no address, key or body
        assert!(CURL_ARGS
            .iter()
            .all(|a| !a.contains("https://") && !a.contains("Bearer")));
        assert!(CURL_ARGS.contains(&"=https") && CURL_ARGS.contains(&"0"));
    }

    #[test]
    fn a_body_with_quotes_and_line_breaks_stays_one_config_line() {
        let b = body(&settings(), &[], "say \"hi\"\nand \\ bye", &[]);
        let cfg = String::from_utf8(config("https://a.test/c", Some(&b), &key())).unwrap();
        let data = cfg.lines().find(|l| l.starts_with("data = ")).unwrap();
        // undo curl's quoting (\\ and \" only) and the JSON reads back whole
        let inner = &data["data = \"".len()..data.len() - 1];
        let back = inner
            .replace("\\\\", "\u{1}")
            .replace("\\\"", "\"")
            .replace('\u{1}', "\\");
        let v: Value = serde_json::from_str(&back).unwrap();
        assert_eq!(v["messages"][0]["content"], "say \"hi\"\nand \\ bye");
    }

    #[test]
    fn the_body_asks_for_no_stream_and_no_tools_and_carries_recent_turns() {
        let mut s = settings();
        s.system = Some("你是 Grok 席".into());
        let hist = vec![turn(false, "早"), turn(true, "早安"), turn(false, "  ")];
        let v: Value = serde_json::from_str(&body(&s, &hist, "今天呢", &[])).unwrap();
        assert_eq!(v["model"], "test-model");
        assert_eq!(v["stream"], false);
        assert!(v.get("tools").is_none() && v.get("tool_choice").is_none());
        let m = v["messages"].as_array().unwrap();
        let roles: Vec<_> = m.iter().map(|x| x["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"]);
        assert_eq!(m[3]["content"], "今天呢");
    }

    #[test]
    fn only_the_newest_turns_go() {
        let hist: Vec<Turn> = (0..30)
            .map(|i| turn(i % 2 == 1, &format!("t{i}")))
            .collect();
        let r = recent(&hist);
        assert_eq!(r.len(), HISTORY_TURNS);
        assert_eq!(r.last().unwrap().text, "t29");
        assert_eq!(r[0].text, "t20");
        let long = vec![turn(false, &"a".repeat(HISTORY_CHARS)), turn(true, "b")];
        assert_eq!(recent(&long).len(), 1);
    }

    #[test]
    fn pictures_go_as_parts_and_only_real_pictures_go() {
        let png = Image {
            bytes: b"\x89PNG\r\n\x1a\nrest".to_vec(),
        };
        let v: Value =
            serde_json::from_str(&body(&settings(), &[], "看圖", std::slice::from_ref(&png)))
                .unwrap();
        let parts = v["messages"][0]["content"].as_array().unwrap();
        assert_eq!(parts[0]["type"], "text");
        assert_eq!(parts[1]["type"], "image_url");
        assert!(parts[1]["image_url"]["url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        let cap = grok();
        assert!(check_letter(cap, "看圖", std::slice::from_ref(&png)).is_ok());
        let not_png = Image {
            bytes: b"<svg>".to_vec(),
        };
        assert_eq!(check_letter(cap, "x", &[not_png]), Err(Failure::BadImage));
        let five = vec![png.clone(); IMAGES_MAX + 1];
        assert_eq!(check_letter(cap, "x", &five), Err(Failure::BadImage));
        let mut blind = *cap;
        blind.sees_images = false;
        assert_eq!(check_letter(&blind, "x", &[png]), Err(Failure::BadImage));
        for (b, m) in [
            (&[0xff, 0xd8, 0xff, 0xe0][..], "image/jpeg"),
            (b"GIF89a..", "image/gif"),
            (b"RIFF\0\0\0\0WEBPVP8 ", "image/webp"),
        ] {
            assert_eq!(Image { bytes: b.to_vec() }.mime(), Some(m));
        }
    }

    #[test]
    fn pictures_are_read_from_plain_files_only() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.png");
        std::fs::write(&p, b"\x89PNG\r\n\x1a\nrest").unwrap();
        assert!(load_image(&p).is_ok());
        let t = d.path().join("a.txt");
        std::fs::write(&t, b"hello").unwrap();
        assert_eq!(load_image(&t), Err(Failure::BadImage));
        assert_eq!(
            load_image(&d.path().join("none.png")),
            Err(Failure::BadImage)
        );
        #[cfg(unix)]
        {
            let l = d.path().join("link.png");
            std::os::unix::fs::symlink(&p, &l).unwrap();
            assert_eq!(load_image(&l), Err(Failure::BadImage));
        }
    }

    #[test]
    fn the_seat_sends_and_gets_the_answer_back_at_once() {
        let wire = Fake::new(vec![ok_answer("你好，我是 Grok")]);
        let (d, api) = setup(wire.clone());
        let png = d.path().join("p.png");
        std::fs::write(&png, b"\x89PNG\r\n\x1a\nrest").unwrap();
        let mut l = letter("幫我看這張");
        l.images = vec![png];
        l.files = vec![d.path().join("報價.pdf")];
        l.history = vec![turn(false, "早"), turn(true, "早安")];
        let got = api.send(&l).unwrap();
        assert_eq!(
            got,
            Sent::Answered {
                text: "你好，我是 Grok".into()
            }
        );
        let cfg = wire.last();
        assert!(cfg.contains("url = \"https://api.example.test/v1/chat/completions\""));
        assert!(cfg.contains("Authorization: Bearer xk-TEST_key.1"));
        assert!(cfg.contains("data:image/png;base64,"));
        // a file is named, its folder is not
        assert!(cfg.contains("報價.pdf") && !cfg.contains(&d.path().display().to_string()));
        assert_eq!(api.poll().unwrap(), Vec::<Response>::new());
    }

    #[test]
    fn missing_settings_or_key_stop_before_anything_is_sent() {
        let wire = Fake::new(vec![]);
        let (d, api) = setup(wire.clone());
        std::fs::remove_file(crate::bot::accounts::key_dir(d.path()).join("grokapi.api_key.key"))
            .unwrap();
        assert_eq!(api.send(&letter("hi")), Err(TransportError::NoCredentials));
        std::fs::remove_file(d.path().join(settings_file(GROK))).unwrap();
        assert_eq!(api.send(&letter("hi")), Err(TransportError::NotSet));
        assert_eq!(wire.count(), 0);
    }

    #[test]
    fn a_letter_over_the_limit_is_stopped_before_anything_is_sent() {
        let wire = Fake::new(vec![]);
        let (_d, api) = setup(wire.clone());
        let long = "字".repeat(grok().max_chars + 1);
        let got = api.send(&letter(&long));
        assert!(matches!(&got, Err(TransportError::Refused(w)) if w.contains("8000")));
        assert!(!got.unwrap_err().retry());
        assert_eq!(wire.count(), 0);
    }

    #[test]
    fn six_letters_a_minute_per_seat() {
        let wire = Fake::new((0..7).map(|_| ok_answer("ok")).collect());
        let (_d, mut api) = setup(wire.clone());
        api.now = || 1000;
        for _ in 0..grok().per_min {
            assert!(api.send(&letter("hi")).is_ok());
        }
        let got = api.send(&letter("hi"));
        assert!(matches!(&got, Err(TransportError::Refused(w)) if w.contains("60 秒")));
        // another seat has its own minute
        let mut other = letter("hi");
        other.seat = "seat_b".into();
        assert!(api.send(&other).is_ok());
        let mut p = Pace::default();
        for i in 0..6 {
            assert!(p.take(grok(), 1000 + i).is_ok());
        }
        assert_eq!(
            p.take(grok(), 1010),
            Err(Failure::TooFast { wait_secs: 50 })
        );
        assert!(p.take(grok(), 1060).is_ok());
    }

    #[test]
    fn busy_and_silent_answers_are_for_the_queue_to_retry_and_refusals_are_not() {
        for (a, retry) in [
            (Ok((429, vec![])), true),
            (Ok((503, vec![])), true),
            (Err(Failure::NoAnswer), true),
            (Ok((200, b"{}".to_vec())), true),
            (Ok((400, vec![])), false),
            (Ok((404, vec![])), false),
        ] {
            let wire = Fake::new(vec![a]);
            let (_d, api) = setup(wire.clone());
            let e = api.send(&letter("hi")).unwrap_err();
            assert_eq!(e.retry(), retry, "{e:?}");
            assert_eq!(wire.count(), 1);
        }
        let wire = Fake::new(vec![Ok((401, vec![]))]);
        let (_d, api) = setup(wire);
        assert_eq!(api.send(&letter("hi")), Err(TransportError::NoCredentials));
        // no words hold the key
        for f in [Failure::KeyRefused, Failure::NoKey, Failure::NoAnswer] {
            assert!(!f.words().contains("xk-"));
        }
    }

    #[test]
    fn the_reply_is_text_only_and_cut() {
        assert_eq!(
            reply_text(br#"{"choices":[{"message":{"content":"  hi  "}}]}"#).as_deref(),
            Some("hi")
        );
        let parts = json!({"choices":[{"message":{"content":[
            {"type":"text","text":"a"},{"type":"image_url","image_url":{"url":"x"}},{"type":"text","text":"b"}]}}]});
        assert_eq!(
            reply_text(parts.to_string().as_bytes()).as_deref(),
            Some("a\nb")
        );
        // tool calls are not read; with no text there is no reply
        let tools = json!({"choices":[{"message":{"content":null,"tool_calls":[{"function":{"name":"open_seat"}}]}}]});
        assert_eq!(reply_text(tools.to_string().as_bytes()), None);
        assert_eq!(
            judge(200, tools.to_string().as_bytes()),
            Err(Failure::Empty)
        );
        let long = json!({"choices":[{"message":{"content":"x".repeat(REPLY_MAX + 9)}}]});
        assert_eq!(
            reply_text(long.to_string().as_bytes())
                .unwrap()
                .chars()
                .count(),
            REPLY_MAX
        );
        assert_eq!(reply_text(b"not json"), None);
    }

    #[test]
    fn health_reads_the_model_list_and_sends_no_letter() {
        let wire = Fake::new(vec![Ok((200, b"{\"data\":[]}".to_vec()))]);
        let (_d, api) = setup(wire.clone());
        let h = api.health();
        assert!(h.stuck_at().is_none());
        assert_eq!(h.steps[2].ok, Some(true));
        assert_eq!(h.steps[4].ok, None);
        let cfg = wire.last();
        assert!(cfg.contains("/v1/models\"") && cfg.contains("request = \"GET\""));
        assert!(!cfg.contains("chat/completions"));

        let wire = Fake::new(vec![Ok((401, vec![]))]);
        let (_d, api) = setup(wire);
        assert_eq!(
            api.health().stuck_at().map(|s| s.step),
            Some(Step::Credentials)
        );
        let wire = Fake::new(vec![Err(Failure::NoAnswer)]);
        let (d, api) = setup(wire);
        assert_eq!(api.health().stuck_at().map(|s| s.step), Some(Step::Send));
        std::fs::remove_file(d.path().join(settings_file(GROK))).unwrap();
        assert_eq!(
            api.health().stuck_at().map(|s| s.step),
            Some(Step::Settings)
        );
    }

    #[test]
    fn curls_output_is_the_answer_and_a_last_line_of_status() {
        assert_eq!(answer(b"{\"a\":1}\n200"), Ok((200, b"{\"a\":1}".to_vec())));
        assert_eq!(answer(b"\n000"), Err(Failure::NoAnswer));
        assert_eq!(answer(b"nothing"), Err(Failure::NoAnswer));
    }

    #[cfg(unix)]
    #[test]
    fn curl_gets_a_fixed_argument_list_an_empty_environment_and_the_key_on_stdin() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("curl");
        let args = dir.path().join("args");
        let input = dir.path().join("stdin");
        let envf = dir.path().join("env");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\nfor a in \"$@\"; do printf '[%s]' \"$a\"; done > '{}'\ncat > '{}'\nenv > '{}'\nprintf '{{\"choices\":[{{\"message\":{{\"content\":\"pong\"}}}}]}}\\n200'\n",
                args.display(),
                input.display(),
                envf.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let got = send_once(
            grok(),
            &settings(),
            key(),
            &Curl(fake.clone()),
            &[],
            "ping",
            &[],
        );
        assert_eq!(got.as_deref(), Ok("pong"));
        let want: String = CURL_ARGS.iter().map(|a| format!("[{a}]")).collect();
        assert_eq!(std::fs::read_to_string(&args).unwrap(), want);
        let i = std::fs::read_to_string(&input).unwrap();
        assert!(i.contains("Authorization: Bearer xk-TEST_key.1"));
        assert!(i.contains("https://api.example.test/v1/chat/completions"));
        let e = std::fs::read_to_string(&envf).unwrap();
        assert!(!e.contains("xk-TEST") && !e.contains("HOME="));
        // a curl that fails is no answer
        std::fs::write(&fake, "#!/bin/sh\nexit 7\n").unwrap();
        assert_eq!(Curl(fake).post(b""), Err(Failure::NoAnswer));
    }
}
