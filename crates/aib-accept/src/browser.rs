//! A real browser under a script's hand (做法-真畫面走一遍-9ad07 r3): started on a profile of the
//! run's own, driven through its debugging port with real mouse presses, put away again whatever
//! happened. No package of its own: the few parts of the web socket it needs are here.
//!
//! What it keeps to (afb95 2f45ac7100f8cc97, 18992 020534e71e8ba904):
//! - [`flags`] is the whole list of switches; a test keeps [`NEVER`] out of it.
//! - The port and the path come from the profile's `DevToolsActivePort` alone, the address is
//!   always 127.0.0.1, and no `Origin` is sent.
//! - [`Browser::close`] runs on every way out (`Drop` too): `Browser.close`, then the handle,
//!   then the port is looked at and the profile is taken away. The page's credential is in the
//!   profile, so one that stays is a failure.
//! - Nothing is printed here; what is said goes through [`without`] first.
//!
//! A Ctrl-C runs no `Drop`: the profile, with the credential in it, is then left for the person
//! to take away (`<work>/browser`).
//!
//! While it runs, a program of this machine that reaches the port could have this browser open
//! `file://` as the person who runs it: run it only where nobody else is logged in.

use crate::daemon::{pause, run_env, wait_for};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The most one message may hold (a picture comes as one).
pub const MESSAGE_MAX: usize = 64 * 1024 * 1024;
/// Switches that would open the port to web pages or take the browser's own walls down.
pub const NEVER: [&str; 3] = [
    "--remote-allow-origins",
    "--no-sandbox",
    "--disable-web-security",
];
const ANSWER_S: u64 = 30;

/// Every switch the browser is started with, on the operating system `os`.
pub fn flags(profile: &Path, os: &str) -> Vec<OsString> {
    let mut data = OsString::from("--user-data-dir=");
    data.push(profile);
    let mut out = vec![data];
    out.extend(
        [
            "--headless=new",
            "--remote-debugging-port=0",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-sync",
            "--disable-extensions",
            "--disable-breakpad",
            "--no-proxy-server",
            "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
            "--window-size=1440,1000",
        ]
        .map(OsString::from),
    );
    match os {
        "macos" => out.push("--use-mock-keychain".into()),
        "linux" => out.push("--password-store=basic".into()),
        _ => {}
    }
    out.push("about:blank".into());
    out
}

/// The two lines of `DevToolsActivePort`: the port and the browser's own path.
pub fn active_port(text: &str) -> Result<(u16, String), String> {
    let mut lines = text.lines();
    let port = lines.next().and_then(|l| l.trim().parse::<u16>().ok());
    let port = port.filter(|p| *p > 0).ok_or("the port does not read")?;
    let path = lines.next().unwrap_or("").trim();
    let id = path.strip_prefix("/devtools/browser/").unwrap_or("");
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
    if id.is_empty() || !id.bytes().all(word) {
        return Err("the browser's path does not read".into());
    }
    Ok((port, path.to_owned()))
}

/// `text` with every one of `secrets` taken out.
pub fn without(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_owned();
    for s in secrets.iter().filter(|s| !s.is_empty()) {
        out = out.replace(s.as_str(), "[credential]");
    }
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn to_base64(b: &[u8]) -> String {
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, x| (n << 8) | u32::from(*x));
        let n = n << (8 * (3 - c.len()));
        for i in 0..4 {
            let at = (n >> (18 - 6 * i)) & 63;
            let one = if i <= c.len() { B64[at as usize] } else { b'=' };
            out.push(char::from(one));
        }
    }
    out
}

/// Standard base64, as the browser gives a picture.
pub fn from_base64(s: &str) -> Result<Vec<u8>, String> {
    let s = s.trim_end_matches('=');
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 2);
    let (mut n, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let at = B64.iter().position(|x| *x == c).ok_or("not base64")?;
        n = (n << 6) | u32::try_from(at).map_err(|_| "not base64")?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((n >> bits) & 0xff) as u8);
        }
    }
    Ok(out)
}

// ---- the web socket ----

const TEXT: u8 = 1;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// One frame as a client sends it: whole, and masked as the standard asks of a client.
pub fn frame(op: u8, body: &[u8], mask: [u8; 4]) -> Vec<u8> {
    let mut out = vec![0x80 | op];
    let n = body.len();
    if n < 126 {
        out.push(0x80 | n as u8);
    } else if let Ok(n) = u16::try_from(n) {
        out.push(0x80 | 126);
        out.extend_from_slice(&n.to_be_bytes());
    } else {
        out.push(0x80 | 127);
        out.extend_from_slice(&(n as u64).to_be_bytes());
    }
    out.extend_from_slice(&mask);
    out.extend(body.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
    out
}

/// One frame read off the front of a buffer.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub fin: bool,
    pub op: u8,
    pub body: Vec<u8>,
    /// How many bytes of the buffer it took.
    pub used: usize,
}

/// The frame at the front of `buf`; none while it is not all there. A masked one (a server never
/// masks), one with a reserved bit and one over `max` are errors.
pub fn parse(buf: &[u8], max: usize) -> Result<Option<Frame>, String> {
    let [a, b, rest @ ..] = buf else {
        return Ok(None);
    };
    if a & 0x70 != 0 {
        return Err("a frame with a reserved bit".into());
    }
    if b & 0x80 != 0 {
        return Err("a masked frame from the browser".into());
    }
    let (n, head) = match b & 0x7f {
        126 => match rest {
            [x, y, ..] => (u64::from(u16::from_be_bytes([*x, *y])), 4),
            _ => return Ok(None),
        },
        127 => match rest.first_chunk::<8>() {
            Some(x) => (u64::from_be_bytes(*x), 10),
            None => return Ok(None),
        },
        n => (u64::from(n), 2),
    };
    let n = usize::try_from(n).unwrap_or(usize::MAX);
    if n > max {
        return Err(format!("a frame of {n} bytes"));
    }
    let used = head + n;
    let body = buf.get(head..used).map(<[u8]>::to_vec);
    Ok(body.map(|body| Frame {
        fin: a & 0x80 != 0,
        op: a & 0x0f,
        body,
        used,
    }))
}

/// A web socket to the browser over `S`: whole messages out, whole messages in.
pub struct Socket<S> {
    s: S,
    buf: Vec<u8>,
    part: Option<Vec<u8>>,
    masks: u32,
    max: usize,
}

impl<S: Read + Write> Socket<S> {
    /// The upgrade at `path` of `at`. No `Origin` goes out: the browser refuses one it was not
    /// told to take, and it is told to take none. What it answers to our key is not looked at:
    /// the path holds an id only the browser we started wrote into our own profile.
    pub fn open(mut s: S, at: SocketAddr, path: &str, max: usize) -> Result<Socket<S>, String> {
        let key = to_base64(&std::process::id().to_be_bytes().repeat(4));
        let ask = format!(
            "GET {path} HTTP/1.1\r\nHost: {at}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        s.write_all(ask.as_bytes())
            .map_err(|e| format!("ask for the web socket: {e}"))?;
        let mut buf = Vec::new();
        let end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            if buf.len() > 16 * 1024 {
                return Err("the web socket's answer has no end".into());
            }
            let mut one = [0u8; 1024];
            match s.read(&mut one) {
                Ok(0) => return Err("the browser hung up on the web socket".into()),
                Ok(n) => buf.extend_from_slice(&one[..n]),
                Err(e) => return Err(format!("the web socket's answer: {e}")),
            }
        };
        if !buf.starts_with(b"HTTP/1.1 101 ") {
            return Err("the browser did not open the web socket".into());
        }
        buf.drain(..end);
        Ok(Socket {
            s,
            buf,
            part: None,
            masks: 0x5bd1_e995,
            max,
        })
    }

    fn send(&mut self, op: u8, body: &[u8]) -> Result<(), String> {
        self.masks = self.masks.wrapping_mul(0x9e37_79b1).wrapping_add(1);
        self.s
            .write_all(&frame(op, body, self.masks.to_be_bytes()))
            .map_err(|e| format!("send to the browser: {e}"))
    }

    pub fn say(&mut self, text: &str) -> Result<(), String> {
        self.send(TEXT, text.as_bytes())
    }

    /// The next whole message already here; a ping is answered on the way.
    fn taken(&mut self) -> Result<Option<String>, String> {
        while let Some(f) = parse(&self.buf, self.max)? {
            self.buf.drain(..f.used);
            match f.op {
                PING => self.send(PONG, &f.body)?,
                PONG => {}
                CLOSE => return Err("the browser closed the web socket".into()),
                0 | TEXT => {
                    if (f.op == TEXT) == self.part.is_some() {
                        return Err("a message's parts out of order".into());
                    }
                    let mut all = self.part.take().unwrap_or_default();
                    all.extend_from_slice(&f.body);
                    if all.len() > self.max {
                        return Err(format!("a message of {} bytes", all.len()));
                    }
                    if !f.fin {
                        self.part = Some(all);
                        continue;
                    }
                    let text = String::from_utf8(all).map_err(|_| "a message not UTF-8")?;
                    return Ok(Some(text));
                }
                op => return Err(format!("a frame of kind {op}")),
            }
        }
        Ok(None)
    }

    /// The next message; none when the stream's own read time ran out first.
    pub fn hear(&mut self) -> Result<Option<String>, String> {
        loop {
            if let Some(m) = self.taken()? {
                return Ok(Some(m));
            }
            let mut more = [0u8; 64 * 1024];
            match self.s.read(&mut more) {
                Ok(0) => return Err("the browser hung up".into()),
                Ok(n) => self.buf.extend_from_slice(&more[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Ok(None)
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(format!("read from the browser: {e}")),
            }
        }
    }
}

// ---- what the page did ----

/// One request of the page as the browser told of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: String,
    pub method: String,
    pub url: String,
    /// What it sent, as text.
    pub body: String,
    /// 0: no answer yet, or none came.
    pub status: u16,
    /// Why none came; a request the page itself let go of (a reload) has none.
    pub lost: Option<String>,
}

/// What the browser told of the page since it was opened.
#[derive(Debug, Default)]
pub struct Told {
    pub asked: Vec<Asked>,
    pub thrown: Vec<String>,
    pub console: Vec<String>,
    /// What the page's own safety rules stopped.
    pub stopped: Vec<String>,
    /// The addresses the browser wrote a network error of.
    pub net: Vec<String>,
    /// Every line the page wrote to its console, whatever its kind.
    pub lines: Vec<String>,
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

impl Told {
    fn at(&mut self, id: &Value) -> Option<&mut Asked> {
        let id = id.as_str()?;
        self.asked.iter_mut().rev().find(|a| a.id == id)
    }

    /// Takes one event in.
    pub fn note(&mut self, method: &str, p: &Value) {
        match method {
            "Network.requestWillBeSent" => self.asked.push(Asked {
                id: text_of(&p["requestId"]),
                method: text_of(&p["request"]["method"]),
                url: text_of(&p["request"]["url"]),
                body: text_of(&p["request"]["postData"]),
                status: 0,
                lost: None,
            }),
            // asked for outside of the plain requests; one of them is never of the run's aibd's
            // http origin, so the walk is red on it
            "Network.webSocketCreated" => self.asked.push(Asked {
                id: text_of(&p["requestId"]),
                method: "GET".into(),
                url: text_of(&p["url"]),
                body: String::new(),
                status: 0,
                lost: None,
            }),
            "Network.responseReceived" => {
                let status = p["response"]["status"].as_u64().unwrap_or(0);
                if let Some(a) = self.at(&p["requestId"]) {
                    a.status = u16::try_from(status).unwrap_or(0);
                }
            }
            "Network.loadingFailed" if p["canceled"] != true => {
                let why = text_of(&p["errorText"]);
                if let Some(a) = self.at(&p["requestId"]) {
                    a.lost = Some(why);
                }
            }
            "Runtime.exceptionThrown" => {
                let d = &p["exceptionDetails"];
                let said = text_of(&d["exception"]["description"]);
                self.thrown.push(format!("{} {said}", text_of(&d["text"])));
            }
            "Runtime.consoleAPICalled" => {
                let args = p["args"].as_array().cloned().unwrap_or_default();
                let words = args.iter().map(|a| match &a["value"] {
                    Value::Null => text_of(&a["description"]),
                    v => text_of(v),
                });
                let line = words.collect::<Vec<_>>().join(" ");
                if matches!(p["type"].as_str(), Some("error" | "assert")) {
                    self.console.push(line.clone());
                }
                self.lines.push(line);
            }
            "Log.entryAdded" => {
                let e = &p["entry"];
                let line = text_of(&e["text"]);
                self.lines.push(line.clone());
                if line.contains("Content Security Policy") || e["source"] == "security" {
                    self.stopped.push(line);
                } else if e["level"] == "error" && e["source"] == "network" {
                    self.net.push(text_of(&e["url"]));
                } else if e["level"] == "error" {
                    self.console.push(line);
                }
            }
            _ => {}
        }
    }

    /// The addresses asked for that are not of `origin` (`http://127.0.0.1:port`).
    pub fn outside(&self, origin: &str) -> Vec<String> {
        let ours = |url: &str| {
            let rest = url.strip_prefix(origin);
            rest.is_some_and(|r| r.is_empty() || r.starts_with(['/', '?', '#']))
                || ["data:", "blob:", "about:"]
                    .iter()
                    .any(|s| url.starts_with(s))
        };
        let all = self.asked.iter().map(|a| &a.url);
        all.filter(|u| !ours(u)).cloned().collect()
    }
}

/// The failed requests (`method path status code`, ids taken out of the path by the caller)
/// against what the steps were meant to bring: one more and one less are both said.
pub fn differs(want: &[String], got: &[String]) -> Vec<String> {
    let mut n: BTreeMap<&str, i64> = BTreeMap::new();
    got.iter().for_each(|g| *n.entry(g).or_default() += 1);
    want.iter().for_each(|w| *n.entry(w).or_default() -= 1);
    n.into_iter()
        .filter(|(_, n)| *n != 0)
        .map(|(what, n)| match n > 0 {
            true => format!("{n} more than meant: {what}"),
            false => format!("{} less than meant: {what}", -n),
        })
        .collect()
}

// ---- the browser ----

pub struct Browser {
    child: Child,
    socket: Socket<TcpStream>,
    at: SocketAddr,
    profile: PathBuf,
    session: String,
    asked: u64,
    until: Instant,
    put_away: bool,
    pub told: Told,
}

/// Where the profile goes: in the run's work folder, beside nothing the run keeps.
pub fn profile_of(work: &Path) -> PathBuf {
    work.join("browser")
}

/// Stops `child` and takes `profile` away (see [`Browser::close`]).
fn put_away(child: &mut Child, at: Option<SocketAddr>, profile: &Path) -> Result<(), String> {
    if wait_for(10, || child.try_wait().ok().flatten()).is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let shut = |at: SocketAddr| {
        let closed = || TcpStream::connect_timeout(&at, Duration::from_secs(1)).is_err();
        wait_for(10, || closed().then_some(())).is_some()
    };
    let port = at.is_none_or(shut);
    let gone = wait_for(15, || {
        let _ = std::fs::remove_dir_all(profile);
        (!profile.exists()).then_some(())
    });
    left(port, gone.is_some(), profile)
}

/// What stayed of a browser put away, all of it: the profile has the credential in it.
fn left(port: bool, gone: bool, profile: &Path) -> Result<(), String> {
    let mut all = Vec::new();
    if !port {
        all.push("the browser's port still answers".to_owned());
    }
    if !gone {
        let at = profile.display();
        all.push(format!("the profile stays, a credential in it: {at}"));
    }
    match all.is_empty() {
        true => Ok(()),
        false => Err(all.join("; ")),
    }
}

/// Nothing is asked of the browser once the whole walk's time is over.
fn in_time(now: Instant, until: Instant) -> Result<(), String> {
    match now < until {
        true => Ok(()),
        false => Err("the walk's time is over".into()),
    }
}

impl Browser {
    /// Starts `exe` on a new profile in `work` and takes its first page. Every call after `until`
    /// is refused.
    pub fn start(exe: &Path, work: &Path, until: Instant) -> Result<Browser, String> {
        let profile = profile_of(work);
        std::fs::create_dir_all(work).map_err(|e| format!("work folder: {e}"))?;
        std::fs::create_dir(&profile).map_err(|e| format!("the browser's profile: {e}"))?;
        // what it says of itself: why it did not start, on a machine it was never tried on
        let said = work.join("browser.err");
        let err = std::fs::File::create(&said).map_err(|e| format!("log file: {e}"))?;
        let mut child = Command::new(exe)
            .env_clear()
            .envs(run_env(work))
            .args(flags(&profile, std::env::consts::OS))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(err)
            .spawn()
            .map_err(|e| format!("start the browser: {e}"))?;
        let mut at = None;
        match reach(&mut child, &profile, &mut at) {
            Ok((socket, at)) => {
                let mut b = Browser {
                    child,
                    socket,
                    at,
                    profile,
                    session: String::new(),
                    asked: 0,
                    until,
                    put_away: false,
                    told: Told::default(),
                };
                // from here its Drop puts it away
                b.take_page()?;
                Ok(b)
            }
            Err(e) => {
                let e = format!("{e} (see {})", said.display());
                let _ = child.kill();
                match put_away(&mut child, at, &profile) {
                    Ok(()) => Err(e),
                    Err(and) => Err(format!("{e}; {and}")),
                }
            }
        }
    }

    fn take_page(&mut self) -> Result<(), String> {
        let made = self.call("Target.createTarget", json!({ "url": "about:blank" }))?;
        let page = json!({ "targetId": made["targetId"], "flatten": true });
        let got = self.call("Target.attachToTarget", page)?;
        let session = got["sessionId"].as_str().ok_or("no page to drive")?;
        self.session = session.to_owned();
        for on in ["Page", "Runtime", "Network", "Log"] {
            self.call(&format!("{on}.enable"), json!({}))?;
        }
        Ok(())
    }

    /// The browser's own words for what it is (`Chrome/…`).
    pub fn version(&mut self) -> Result<String, String> {
        Ok(text_of(
            &self.call("Browser.getVersion", json!({}))?["product"],
        ))
    }

    /// One message heard: an event is noted, an answer handed back with its number.
    fn hear(&mut self) -> Result<Option<(u64, Value)>, String> {
        let Some(m) = self.socket.hear()? else {
            return Ok(None);
        };
        let v: Value = serde_json::from_str(&m).map_err(|_| "a message not JSON")?;
        if let Some(id) = v["id"].as_u64() {
            return Ok(Some((id, v)));
        }
        if let Some(kind) = v["method"].as_str() {
            self.told.note(kind, &v["params"]);
        }
        Ok(None)
    }

    /// One call of the debugging protocol, its answer waited for.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        in_time(Instant::now(), self.until)?;
        self.asked += 1;
        let mut ask = json!({ "id": self.asked, "method": method, "params": params });
        if !self.session.is_empty() && !method.starts_with("Browser.") {
            ask["sessionId"] = json!(self.session);
        }
        self.socket.say(&ask.to_string())?;
        let end = (Instant::now() + Duration::from_secs(ANSWER_S)).min(self.until);
        loop {
            if let Some((id, v)) = self.hear()? {
                if id == self.asked {
                    return match v.get("error") {
                        Some(e) => Err(format!("{method}: {}", text_of(&e["message"]))),
                        None => Ok(v["result"].clone()),
                    };
                }
            }
            if Instant::now() >= end {
                return Err(format!("{method}: no answer in time"));
            }
        }
    }

    /// `js` worked out in the page.
    pub fn ask(&mut self, js: &str) -> Result<Value, String> {
        let p = json!({ "expression": js, "returnByValue": true, "awaitPromise": true });
        let got = self.call("Runtime.evaluate", p)?;
        match got.get("exceptionDetails") {
            Some(d) => Err(format!(
                "in the page: {}",
                text_of(&d["exception"]["description"])
            )),
            None => Ok(got["result"]["value"].clone()),
        }
    }

    /// Waits until `js` is something in the page (not null, not false); past `secs` it is an
    /// error that says `what` was waited for.
    pub fn wait(&mut self, what: &str, secs: u64, js: &str) -> Result<Value, String> {
        let end = (Instant::now() + Duration::from_secs(secs)).min(self.until);
        loop {
            match self.ask(js) {
                Ok(Value::Null | Value::Bool(false)) => {}
                Ok(v) => return Ok(v),
                // the page is being opened again: there is no page to ask for a moment
                Err(e) if Instant::now() >= end => return Err(format!("{what}: {e}")),
                Err(_) => {}
            }
            if Instant::now() >= end {
                return Err(format!("waited {secs} s for {what}"));
            }
            pause(100);
        }
    }

    /// Opens `url` in the page, until it is all there.
    pub fn open(&mut self, url: &str) -> Result<(), String> {
        let got = self.call("Page.navigate", json!({ "url": url }))?;
        if let Some(e) = got["errorText"].as_str() {
            return Err(format!("the page did not open: {e}"));
        }
        self.wait("the page to open", 30, "document.readyState === 'complete'")
            .map(|_| ())
    }

    /// A press of the mouse at a place of the page, as a hand does it.
    pub fn press(&mut self, x: f64, y: f64) -> Result<(), String> {
        for (kind, n) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 1)] {
            let button = if n == 0 { "none" } else { "left" };
            let p = json!({ "type": kind, "x": x, "y": y, "button": button, "clickCount": n });
            self.call("Input.dispatchMouseEvent", p)?;
        }
        Ok(())
    }

    /// Words typed where the page's cursor is.
    pub fn write(&mut self, words: &str) -> Result<(), String> {
        self.call("Input.insertText", json!({ "text": words }))?;
        Ok(())
    }

    /// The page as it looks now, written to `to` (a new file).
    pub fn picture(&mut self, to: &Path) -> Result<(), String> {
        let got = self.call("Page.captureScreenshot", json!({ "format": "png" }))?;
        let png = from_base64(got["data"].as_str().unwrap_or(""))?;
        if !png.starts_with(b"\x89PNG") {
            return Err("the browser gave no picture".into());
        }
        std::fs::File::create_new(to)
            .and_then(|mut f| f.write_all(&png))
            .map_err(|e| format!("picture {}: {e}", to.display()))
    }

    /// The text answered to a request of this page, until the page is opened again.
    pub fn answer_of(&mut self, id: &str) -> Result<String, String> {
        let got = self.call("Network.getResponseBody", json!({ "requestId": id }))?;
        let text = text_of(&got["body"]);
        if got["base64Encoded"] == true {
            return Ok(String::from_utf8_lossy(&from_base64(&text)?).into_owned());
        }
        Ok(text)
    }

    /// Puts the browser away: asks it to close, stops it when it does not, looks that its port
    /// is shut and takes the profile away. What stays is the error.
    pub fn close(mut self) -> Result<(), String> {
        self.end()
    }

    fn end(&mut self) -> Result<(), String> {
        if self.put_away {
            return Ok(());
        }
        self.put_away = true;
        self.session.clear();
        self.asked += 1;
        let bye = json!({ "id": self.asked, "method": "Browser.close" });
        let _ = self.socket.say(&bye.to_string());
        put_away(&mut self.child, Some(self.at), &self.profile)
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // a way out that did not call close() has failed already; what stays is said all the same
        if let Err(e) = self.end() {
            eprintln!("BROWSER NOT PUT AWAY: {e}");
        }
    }
}

/// The browser's port and the web socket to it, once it wrote them down.
fn reach(
    child: &mut Child,
    profile: &Path,
    found: &mut Option<SocketAddr>,
) -> Result<(Socket<TcpStream>, SocketAddr), String> {
    let file = profile.join("DevToolsActivePort");
    let said = wait_for(30, || {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return Some(Err("the browser ended at its start".to_owned()));
        }
        // the file is made before its two lines are in it
        let text = std::fs::read_to_string(&file).ok()?;
        (text.lines().count() >= 2).then(|| active_port(&text))
    });
    let (port, path) = said.ok_or("the browser told of no port within 30 s")??;
    let at = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    *found = Some(at);
    let s = TcpStream::connect_timeout(&at, Duration::from_secs(5))
        .map_err(|e| format!("reach the browser: {e}"))?;
    s.set_read_timeout(Some(Duration::from_secs(5)))
        .and_then(|()| s.set_write_timeout(Some(Duration::from_secs(5))))
        .and_then(|()| s.set_nodelay(true))
        .map_err(|e| format!("reach the browser: {e}"))?;
    let reads = s
        .try_clone()
        .map_err(|e| format!("the browser's line: {e}"))?;
    let socket = Socket::open(s, at, &path, MESSAGE_MAX)?;
    // from here a read comes back soon, so a wait can look at its clock
    reads
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|e| format!("the browser's line: {e}"))?;
    Ok((socket, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A line whose reads are written beforehand, a few bytes at a time.
    struct Line {
        from: Vec<u8>,
        to: Vec<u8>,
        step: usize,
    }

    impl Read for Line {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            if self.from.is_empty() {
                return Err(ErrorKind::WouldBlock.into());
            }
            let n = self.step.min(b.len()).min(self.from.len());
            b[..n].copy_from_slice(&self.from[..n]);
            self.from.drain(..n);
            Ok(n)
        }
    }

    impl Write for Line {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.to.extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    const HELLO: &[u8] = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n";

    fn from_server(first: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![first];
        match body.len() {
            n if n < 126 => out.push(n as u8),
            n if n < 65536 => {
                out.push(126);
                out.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                out.push(127);
                out.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        out.extend_from_slice(body);
        out
    }

    fn socket(frames: &[Vec<u8>], step: usize, max: usize) -> Result<Socket<Line>, String> {
        let from = [HELLO.to_vec(), frames.concat()].concat();
        let to = Vec::new();
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, 9));
        Socket::open(Line { from, to, step }, at, "/devtools/browser/a", max)
    }

    // AB1 a message of any length comes whole, however it is cut on its way
    #[test]
    fn a_message_comes_whole_at_every_length() {
        for n in [0, 1, 125, 126, 65535, 65536, 70000] {
            let body = vec![b'a'; n];
            let mut s = socket(&[from_server(0x81, &body)], 1000, MESSAGE_MAX).expect("open");
            let got = s.hear().expect("hear").expect("a message");
            assert_eq!(got.len(), n, "reason: cut {n}");
            assert_eq!(s.hear(), Ok(None), "reason: more_than_one {n}");
        }
    }

    // AB2 in parts, with a ping between them: one message, and the ping is answered
    #[test]
    fn parts_are_put_together_and_a_ping_is_answered() {
        let frames = [
            from_server(0x01, b"pe"),
            from_server(0x89, b"hi"),
            from_server(0x80, b"ar"),
        ];
        let mut s = socket(&frames, 1, MESSAGE_MAX).expect("open");
        s.s.to.clear();
        assert_eq!(s.hear(), Ok(Some("pear".into())), "reason: parts");
        assert_eq!(s.s.to[0], 0x80 | PONG, "reason: ping_not_answered");
        assert_eq!(s.s.to.len(), 2 + 4 + 2, "reason: not_masked");
    }

    // AB3 what a browser never sends is an error, not a guess
    #[test]
    fn a_broken_frame_is_refused() {
        let masked = frame(TEXT, b"pear", [1, 2, 3, 4]);
        let parts = [from_server(0x80, b"ar")];
        let twice = [from_server(0x01, b"pe"), from_server(0x81, b"ar")];
        let long = [from_server(0x01, b"pea"), from_server(0x80, b"rs")];
        for (name, frames) in [
            ("masked", &[masked][..]),
            ("reserved", &[from_server(0xc1, b"pear")][..]),
            ("a part alone", &parts[..]),
            ("a new one inside", &twice[..]),
            ("long", &[from_server(0x81, b"pears")][..]),
            ("long in parts", &long[..]),
            ("closed", &[from_server(0x88, b"")][..]),
        ] {
            let mut s = socket(frames, 7, 4).expect("open");
            assert!(s.hear().is_err(), "reason: taken {name}");
        }
    }

    // AB4 what goes out is masked, and reads back under its mask
    #[test]
    fn what_goes_out_is_masked() {
        for n in [4usize, 126, 65536] {
            let body: Vec<u8> = (0..n).map(|i| i as u8).collect();
            let out = frame(TEXT, &body, [9, 8, 7, 6]);
            assert_eq!(out[0], 0x81);
            assert_eq!(out[1] & 0x80, 0x80, "reason: not_masked");
            let at = out.len() - n;
            assert_eq!(out[at - 4..at], [9, 8, 7, 6]);
            assert_ne!(out[at..], body[..], "reason: plain");
        }
    }

    // AB5 no Origin goes out, and an answer that is no upgrade opens nothing
    #[test]
    fn the_upgrade_sends_no_origin() {
        let s = socket(&[], 5, MESSAGE_MAX).expect("open");
        let sent = String::from_utf8(s.s.to).expect("text").to_lowercase();
        assert!(sent.starts_with("get /devtools/browser/a http/1.1\r\n"));
        assert!(sent.contains("host: 127.0.0.1:9\r\n"), "reason: host");
        assert!(!sent.contains("origin"), "reason: origin_sent");
        let line = Line {
            from: b"HTTP/1.1 403 Forbidden\r\n\r\n".to_vec(),
            to: Vec::new(),
            step: 9,
        };
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, 9));
        assert!(Socket::open(line, at, "/", 9).is_err(), "reason: opened");
    }

    // AB6 the switches, the whole list of them: the walls stay up, the profile is the run's,
    // nothing is looked up outside
    #[test]
    fn the_switches_keep_the_walls_up() {
        for os in ["macos", "windows", "linux"] {
            let all: Vec<String> = flags(Path::new("run"), os)
                .iter()
                .map(|f| f.to_string_lossy().into_owned())
                .collect();
            for no in NEVER {
                let there = all.iter().any(|f| f.starts_with(no));
                assert!(!there, "reason: {no} on {os}");
            }
            let mut want = vec![
                "--user-data-dir=run",
                "--headless=new",
                "--remote-debugging-port=0",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-background-networking",
                "--disable-component-update",
                "--disable-sync",
                "--disable-extensions",
                "--disable-breakpad",
                "--no-proxy-server",
                "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1",
                "--window-size=1440,1000",
            ];
            match os {
                "macos" => want.push("--use-mock-keychain"),
                "linux" => want.push("--password-store=basic"),
                _ => {}
            }
            want.push("about:blank");
            assert_eq!(all, want, "reason: switches {os}");
        }
    }

    // AB7 the port's file: two plain lines or nothing
    #[test]
    fn the_port_file_is_read_strictly() {
        let good = active_port("4321\n/devtools/browser/0a-1b\n");
        assert_eq!(good, Ok((4321, "/devtools/browser/0a-1b".into())));
        for bad in [
            "",
            "0\n/devtools/browser/a",
            "70000\n/devtools/browser/a",
            "4321",
            "4321\n/devtools/browser/",
            "4321\n/devtools/browser/a b",
            "4321\n/devtools/page/a",
            "4321\nhttp://192.0.2.10/devtools/browser/a",
        ] {
            assert!(active_port(bad).is_err(), "reason: taken {bad:?}");
        }
    }

    // AB8 a credential never gets out in a line
    #[test]
    fn a_credential_is_taken_out_of_every_line() {
        let secrets = ["pear-1".to_owned(), String::new()];
        let line = without("got pear-1 and pear-1.", &secrets);
        assert_eq!(line, "got [credential] and [credential].");
    }

    // AB9 base64 there and back
    #[test]
    fn base64_reads_back() {
        for s in [&b""[..], b"p", b"pe", b"pea", b"pear", &[0, 255, 254, 1]] {
            assert_eq!(from_base64(&to_base64(s)).as_deref(), Ok(s));
        }
        assert_eq!(to_base64(b"pea"), "cGVh");
        assert_eq!(to_base64(b"pe"), "cGU=");
        assert!(from_base64("c*").is_err(), "reason: not_base64_taken");
    }

    // AB10 one failed request more or less than meant is said
    #[test]
    fn one_more_and_one_less_are_both_said() {
        let a = || "POST /act 409 item_running".to_owned();
        let b = || "GET /x 404 not_found".to_owned();
        assert!(differs(&[a(), a()], &[a(), a()]).is_empty());
        let more = differs(&[a()], &[a(), b()]);
        assert_eq!(more, ["1 more than meant: GET /x 404 not_found"]);
        let less = differs(&[a(), a()], &[a()]);
        assert_eq!(less, ["1 less than meant: POST /act 409 item_running"]);
    }

    // AB11 only the run's own aibd is ours: another port, host or name is not
    #[test]
    fn an_address_outside_is_told() {
        let mut t = Told::default();
        for url in [
            "http://127.0.0.1:80/dev-flow.html",
            "data:,x",
            "http://127.0.0.1:8080/x",
            "http://192.0.2.10/x",
            "http://127.0.0.1:80.example.invalid/x",
        ] {
            let p = json!({ "requestId": url, "request": { "method": "GET", "url": url } });
            t.note("Network.requestWillBeSent", &p);
        }
        let socket = json!({ "requestId": "s", "url": "ws://127.0.0.1:80/x" });
        t.note("Network.webSocketCreated", &socket);
        assert_eq!(t.outside("http://127.0.0.1:80").len(), 4);
    }

    // AB13 once the walk's time is over nothing more is asked, an answer in time or not
    #[test]
    fn nothing_is_asked_after_the_time_is_over() {
        let now = Instant::now();
        let later = now + Duration::from_secs(1);
        assert!(in_time(now, later).is_ok(), "reason: refused_in_time");
        assert!(in_time(now, now).is_err(), "reason: asked_at_the_end");
        assert!(in_time(later, now).is_err(), "reason: asked_after");
    }

    // AB14 the port and the profile both left: both are said
    #[test]
    fn all_that_stays_is_said() {
        let at = Path::new("run/browser");
        assert_eq!(left(true, true, at), Ok(()));
        for (port, gone, n) in [(false, true, 1), (true, false, 1), (false, false, 2)] {
            let said = left(port, gone, at).expect_err("reason: let_through");
            assert_eq!(said.split("; ").count(), n, "reason: {said}");
            assert_eq!(said.contains("credential"), !gone, "reason: {said}");
        }
    }

    /// An error the browser itself logged.
    fn logged(source: &str, text: &str) -> Value {
        let e = json!({ "source": source, "level": "error", "text": text, "url": "u" });
        json!({ "entry": e })
    }

    // AB12 the kinds are kept apart: thrown, console, the safety rules, the network
    #[test]
    fn what_went_wrong_is_told_apart() {
        let mut t = Told::default();
        t.note("Log.entryAdded", &logged("network", "409"));
        t.note("Log.entryAdded", &logged("security", "blocked"));
        t.note("Log.entryAdded", &logged("other", "odd"));
        let thrown = json!({ "exceptionDetails": { "text": "Uncaught" } });
        t.note("Runtime.exceptionThrown", &thrown);
        for kind in ["error", "log"] {
            let p = json!({ "type": kind, "args": [{ "value": kind }] });
            t.note("Runtime.consoleAPICalled", &p);
        }
        assert_eq!(t.net, ["u"]);
        assert_eq!(t.stopped, ["blocked"]);
        assert_eq!(t.console, ["odd", "error"]);
        assert_eq!(t.thrown.len(), 1);
        assert_eq!(t.lines.len(), 5, "reason: a_line_not_kept");
        let gone = json!({ "requestId": "r", "errorText": "ERR", "canceled": true });
        let ask = json!({ "requestId": "r", "request": { "method": "GET", "url": "u" } });
        t.note("Network.requestWillBeSent", &ask);
        t.note("Network.loadingFailed", &gone);
        assert_eq!(t.asked[0].lost, None, "reason: a_reload_counted");
    }
}
