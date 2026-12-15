//! The aibd under test for the acceptance scripts (`aib-accept-host`; `aib-accept-seatorder` retired with seat_acct_order, 9ad07 12-15):
//! started on a work folder of its own with a cleared environment (every home it may read is in
//! that folder: 3e53b L1, ebab8 11-28 21:55), paired by the script itself the way `aibd ctl pair`
//! does (AIBD_PAIRING=terminal-unverified). It never reads the owner's running aibd's token or
//! page credential, and refuses to start when the run's home is not apart from the owner's.

use crate::{parse_response, Answer};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

// ADR 0005 names one exception for one-shot command-line tools with no timer registry (same as
// aib-accept): this program's only clock is "poll again in a moment, until a deadline".
#[allow(clippy::disallowed_methods)]
pub fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

pub fn wait_for<T>(secs: u64, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(v) = f() {
            return Some(v);
        }
        if Instant::now() >= end {
            return None;
        }
        pause(200);
    }
}

/// The folder a run works in: the system's temp folder, except on Windows, where that is under
/// the person's profile (`%LOCALAPPDATA%\\Temp`): there a folder at the system drive's root.
pub fn work_root() -> PathBuf {
    if cfg!(windows) {
        let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        PathBuf::from(format!("{drive}\\")).join("aib-accept")
    } else {
        std::env::temp_dir()
    }
}

/// [`work_root`] under a folder whose name has a space, the shape of the owner's real data folder
/// (`~/Library/Application Support/app.Ez2.AIB`, a Windows profile `C:\\Users\\First Last`):
/// a path aibd hands to ssh that cannot hold a space fails here, not first on the owner's
/// machine (ebab8 22:33, 3e53b trusted_hosts::path_ok).
pub fn spaced_root() -> PathBuf {
    work_root().join(if cfg!(windows) {
        "First Last"
    } else {
        "Application Support"
    })
}

/// The run's own home (HOME / USERPROFILE / the AIB home all under it).
pub fn run_home(work: &Path) -> PathBuf {
    work.join("home")
}

/// The whole environment of the aibd under test: a system PATH, and every home it may read
/// pointed into the work folder.
pub fn run_env(work: &Path) -> Vec<(&'static str, std::ffi::OsString)> {
    let home = run_home(work);
    let aib = home.join(".ez2-aib");
    let tmp = work.join("tmp");
    let mut e: Vec<(&'static str, std::ffi::OsString)> = vec![
        ("HOME", home.clone().into()),
        ("USERPROFILE", home.clone().into()),
        // codex's login is read at CODEX_HOME before HOME/.codex (ebab8 / 08de5 22:20)
        ("CODEX_HOME", home.join(".codex").into()),
        ("EZ2_AIB_STATE_ROOT", aib.clone().into()),
        ("EZ2_AIB_HOME", aib.into()),
        ("TMPDIR", tmp.clone().into()),
        ("TEMP", tmp.clone().into()),
        ("TMP", tmp.into()),
        ("USER", "accept".into()),
        ("USERNAME", "accept".into()),
        ("LANG", "C".into()),
    ];
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let sys32 = PathBuf::from(&root).join("System32");
        let mut path = sys32.into_os_string();
        path.push(";");
        path.push(&root);
        e.push(("SystemRoot", root));
        e.push(("PATH", path));
        e.push(("LOCALAPPDATA", home.join("AppData").join("Local").into()));
        e.push(("APPDATA", home.join("AppData").join("Roaming").into()));
    } else {
        e.push(("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".into()));
    }
    e
}

/// The start-up line's address (a loopback port) and the token its file holds.
pub fn start_line(info: &Value) -> Result<(SocketAddr, String), String> {
    let addr: SocketAddr = info["listening"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or("start-up line: bad address")?;
    if !addr.ip().is_loopback() || addr.port() == 0 {
        return Err(format!("aibd listens on {addr}, not a loopback port"));
    }
    let token = info["token_file"]
        .as_str()
        .ok_or("start-up line: no token_file")
        .and_then(|p| std::fs::read_to_string(p).map_err(|_| "token file unreadable"))?
        .trim()
        .to_string();
    if token.is_empty() {
        return Err("empty token".into());
    }
    Ok((addr, token))
}

/// The aibd under test, on the script's own data folder.
pub struct Aibd {
    child: Child,
    pub addr: SocketAddr,
    token: String,
    cred: Option<String>,
    pub data: PathBuf,
}

impl Aibd {
    pub fn start(exe: &Path, work: &Path) -> Result<Aibd, String> {
        Aibd::start_in(exe, work, &work.join("data"), "aibd", &[])
    }

    /// [`Aibd::start`] on the data folder `data` (inside `work`), its logs `<name>.out` /
    /// `<name>.err` in `work`, with `extra` set on top of [`run_env`] (a preview's switches).
    pub fn start_in(
        exe: &Path,
        work: &Path,
        data: &Path,
        name: &str,
        extra: &[(&str, &str)],
    ) -> Result<Aibd, String> {
        if !data.starts_with(work) {
            return Err(format!(
                "data folder {} is not in the work folder",
                data.display()
            ));
        }
        let data = data.to_path_buf();
        for d in [
            data.clone(),
            run_home(work).join(".ez2-aib"),
            work.join("tmp"),
        ] {
            std::fs::create_dir_all(&d).map_err(|e| format!("folder {}: {e}", d.display()))?;
        }
        let out_path = work.join(format!("{name}.out"));
        let out = std::fs::File::create(&out_path).map_err(|e| format!("log file: {e}"))?;
        let err = std::fs::File::create(work.join(format!("{name}.err")))
            .map_err(|e| format!("log file: {e}"))?;
        let mut child = Command::new(exe);
        // 3e53b L1: nothing of the owner's environment; every home the aibd may read is the run's
        child.env_clear();
        for (k, v) in run_env(work) {
            child.env(k, v);
        }
        for (k, v) in extra {
            child.env(k, v);
        }
        let mut child = child
            .env("AIBD_BIND", "127.0.0.1:0")
            .env("AIBD_DATA_DIR", &data)
            .env("AIBD_PAIRING", "terminal-unverified")
            // the receipt switch makes aibd's own key at start (receipt_link): what host_reach uses
            .env("AIBD_RECEIPT_RUN", "1")
            .env_remove("AIBD_ALLOWED_ORIGINS")
            .stdin(Stdio::null())
            .stdout(out)
            .stderr(err)
            .spawn()
            .map_err(|e| format!("start aibd: {e}"))?;
        let line = wait_for(30, || {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return Some(None);
            }
            let text = std::fs::read_to_string(&out_path).ok()?;
            text.lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .find(|v| v["listening"].is_string())
                .map(Some)
        });
        let info = match line {
            Some(Some(v)) => v,
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match other {
                    Some(None) => format!("aibd exited at start (see {})", work.display()),
                    _ => "no start-up line within 30 s".into(),
                });
            }
        };
        let parsed = start_line(&info);
        match parsed {
            Ok((addr, token)) => Ok(Aibd {
                child,
                addr,
                token,
                cred: None,
                data,
            }),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(e)
            }
        }
    }

    /// One request; `bearer` goes in a header only, never in the URL.
    pub fn raw(
        &self,
        method: &str,
        path: &str,
        bearer: Option<&str>,
        headers: &str,
        body: &[u8],
        read_s: u64,
    ) -> Result<Vec<u8>, String> {
        let mut s = TcpStream::connect_timeout(&self.addr, Duration::from_secs(5))
            .map_err(|e| format!("{method} {path}: connect: {e}"))?;
        s.set_read_timeout(Some(Duration::from_secs(read_s)))
            .map_err(|e| e.to_string())?;
        let auth = bearer
            .map(|b| format!("Authorization: Bearer {b}\r\n"))
            .unwrap_or_default();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: {}\r\n{auth}Connection: close\r\n{headers}\
             Content-Length: {}\r\n\r\n",
            self.addr,
            body.len()
        );
        s.write_all(head.as_bytes())
            .and_then(|()| s.write_all(body))
            .map_err(|e| format!("{method} {path}: send: {e}"))?;
        let mut raw = Vec::new();
        s.take(16 * 1024 * 1024)
            .read_to_end(&mut raw)
            .map_err(|e| format!("{method} {path}: read: {e}"))?;
        Ok(raw)
    }

    /// A JSON call as the start-up token (pairing) or, once paired, as the page.
    pub fn call(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        read_s: u64,
    ) -> Result<Answer, String> {
        let who = self.cred.as_deref().unwrap_or(&self.token);
        self.call_with(who, method, path, body, read_s)
    }

    /// A JSON call as the start-up token, paired or not (what `aibd ctl` sends).
    pub fn call_token(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        read_s: u64,
    ) -> Result<Answer, String> {
        self.call_with(&self.token, method, path, body, read_s)
    }

    /// `POST /api/v1/seats/open` as the start-up token, once under `key` (a page names no
    /// folder; `aibd ctl seat open` does).
    pub fn open_seat(&self, key: &str, body: &Value) -> Result<Answer, String> {
        let path = "/api/v1/seats/open";
        let headers = format!("Content-Type: application/json\r\nIdempotency-Key: {key}\r\n");
        let sent = body.to_string();
        let raw = self.raw(
            "POST",
            path,
            Some(&self.token),
            &headers,
            sent.as_bytes(),
            60,
        )?;
        parse_response(&raw).map_err(|e| format!("POST {path}: {e}"))
    }

    /// A JSON call as `who` (a bearer: the start-up token or a page credential).
    fn call_with(
        &self,
        who: &str,
        method: &str,
        path: &str,
        body: Option<&Value>,
        read_s: u64,
    ) -> Result<Answer, String> {
        let b = body.map(Value::to_string).unwrap_or_default();
        let raw = self.raw(
            method,
            path,
            Some(who),
            "Content-Type: application/json\r\n",
            b.as_bytes(),
            read_s,
        )?;
        parse_response(&raw).map_err(|e| format!("{method} {path}: {e}"))
    }

    /// `aibd ctl pair`'s steps, answered by the script: this aibd is its own.
    pub fn pair(&mut self) -> Result<String, String> {
        let cred = self.pair_form("")?;
        self.cred = Some(cred);
        Ok("paired, terminal-unverified, own data folder".into())
    }

    /// Another page credential of this aibd, the redeem form carrying `extra` (`&to=user`: a user
    /// folder page). The script's own credential stays what [`Aibd::pair`] set.
    pub fn pair_form(&self, extra: &str) -> Result<String, String> {
        let made = self.call_with(&self.token, "POST", "/api/v1/pair/codes", None, 30)?;
        if made.code != 200 && made.code != 201 {
            return Err(format!("pair code: http {} {}", made.code, made.json));
        }
        let id = made.json["pair_id"]
            .as_str()
            .ok_or("no pair_id")?
            .to_owned();
        let code = made.json["code"].as_str().ok_or("no code")?.to_owned();
        if !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("pair_id is not one word".into());
        }
        let headers = format!(
            "Origin: http://{}\r\nContent-Type: application/x-www-form-urlencoded\r\n",
            self.addr
        );
        let html = self.raw(
            "POST",
            "/api/v1/pair/redeem",
            None,
            &headers,
            format!("code={code}{extra}").as_bytes(),
            30,
        )?;
        let html = String::from_utf8_lossy(&html);
        let key = "setItem('aib.page_credential','";
        let cred = html
            .find(key)
            .map(|i| &html[i + key.len()..])
            .and_then(|r| r.split('\'').next())
            .filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or("the code was not redeemed")?
            .to_owned();
        let path = format!("/api/v1/pair/codes/{id}");
        let short = self.call_with(&self.token, "GET", &path, None, 30)?.json["short_code"]
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .ok_or("no short code")?
            .to_owned();
        let c = self.call_with(
            &self.token,
            "POST",
            &format!("{path}/confirm"),
            Some(&json!({"short_code": short})),
            30,
        )?;
        if c.code >= 300 {
            return Err(format!("confirm: http {} {}", c.code, c.json));
        }
        Ok(cred)
    }

    /// An act as another credential (a second page of [`Aibd::pair_form`]).
    pub fn act_as(&self, cred: &str, body: &Value, read_s: u64) -> Result<Answer, String> {
        let b = body.to_string();
        let raw = self.raw(
            "POST",
            "/api/v1/act",
            Some(cred),
            "Content-Type: application/json\r\n",
            b.as_bytes(),
            read_s,
        )?;
        parse_response(&raw).map_err(|e| format!("POST /api/v1/act: {e}"))
    }

    pub fn act(&self, body: &Value, read_s: u64) -> Result<Answer, String> {
        self.call("POST", "/api/v1/act", Some(body), read_s)
    }

    pub fn guide(&self) -> Result<Value, String> {
        let a = self.call("GET", "/api/v1/guide", None, 60)?;
        if a.code != 200 {
            return Err(format!("guide: http {} {}", a.code, a.json));
        }
        Ok(a.json)
    }

    pub fn list_path(&self) -> PathBuf {
        self.data.join("trusted").join("hosts.json")
    }

    pub fn key_path(&self) -> PathBuf {
        self.data.join("trusted").join("delegate_ed25519")
    }

    /// Write the pinned list of the script's own aibd (beside, then renamed over: aibd never
    /// reads half a file). `None` removes it.
    pub fn set_list(&self, hosts: Option<Vec<Value>>) -> Result<(), String> {
        let p = self.list_path();
        match hosts {
            None => match std::fs::remove_file(&p) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("remove list: {e}"))
                }
                _ => Ok(()),
            },
            Some(h) => {
                if let Some(d) = p.parent() {
                    std::fs::create_dir_all(d).map_err(|e| format!("trusted folder: {e}"))?;
                }
                let tmp = p.with_extension("json.accept");
                std::fs::write(&tmp, json!({ "hosts": h }).to_string())
                    .and_then(|()| std::fs::rename(&tmp, &p))
                    .map_err(|e| format!("write list: {e}"))
            }
        }
    }

    pub fn finish(mut self) {
        #[cfg(not(windows))]
        {
            let _ = Command::new("kill")
                .args(["-INT", &self.child.id().to_string()])
                .status();
            if wait_for(10, || self.child.try_wait().ok().flatten()).is_some() {
                return;
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Aibd {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The run's AIB home (`<work>/home/.ez2-aib`): what a script writes a fake book or switch into
/// before [`Aibd::start`].
pub fn aib_home(work: &Path) -> PathBuf {
    run_home(work).join(".ez2-aib")
}

/// The check every script makes before anything starts: the run's home is apart from the real
/// one (which must be readable). Prints the AIB home of the run.
pub fn home_check(work: &Path) -> Result<(), String> {
    let real =
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    println!("AIB home {}", aib_home(work).display());
    crate::host::home_is_apart(&run_home(work), real.as_deref())?;
    homes_in(work, &run_env(work))
}

/// The names in aibd's environment that say where a home is.
pub const HOME_NAMES: &[&str] = &[
    "HOME",
    "USERPROFILE",
    "CODEX_HOME",
    "EZ2_AIB_STATE_ROOT",
    "EZ2_AIB_HOME",
    "LOCALAPPDATA",
    "APPDATA",
];

/// Every home `env` names is inside `work` (ebab8 22:20: HOME / USERPROFILE / CODEX_HOME all in
/// the work folder, or the run stops); prints which were checked.
pub fn homes_in(work: &Path, env: &[(&'static str, std::ffi::OsString)]) -> Result<(), String> {
    let mut seen = Vec::new();
    for (k, v) in env.iter().filter(|(k, _)| HOME_NAMES.contains(k)) {
        if !Path::new(v).starts_with(work) {
            return Err(format!(
                "{k} is not in the work folder: {}",
                Path::new(v).display()
            ));
        }
        seen.push(*k);
    }
    for must in ["HOME", "USERPROFILE", "CODEX_HOME"] {
        if !seen.contains(&must) {
            return Err(format!("{must} is not set for aibd"));
        }
    }
    println!("HOMES IN WORK FOLDER {}", seen.join(" "));
    Ok(())
}
