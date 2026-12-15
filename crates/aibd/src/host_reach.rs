//! 「AIB 連得上那台」(the guide's `host_reach` step; Andy 11-28 21:38 「這些要完成」;
//! DESIGN-host-steps-6770f-1128 r1 B2, IFACE-host-reach-6770f-1128 r1): a read-only check that
//! aibd reaches each machine it already trusts, its answer kept with the time.
//!
//! - Only the machines of aibd's own pinned list (`<data>/trusted/hosts.json`, written only
//!   through the owner's fingerprint by `receipt.host_add`); never `~/.ssh/config` or
//!   `~/.ez2-aib/hosts.json`.
//! - Through the delegate key's ssh already reviewed ([`crate::receipt_link::SshLink`]: `-F none`,
//!   the pinned host key, no agent, no forwarding, a connect timeout, killed at its limit). On a
//!   test machine that key's line is `restrict,command="<aib-receipt-gate>"`: whatever is sent,
//!   only the gate answers.
//! - The one line sent is [`PROBE`], `status` of a run id that is never made: the gate only reads
//!   that run's files (none: `state none`), makes nothing and starts nothing. Its exact answer
//!   [`EXPECT`] says at once that the network is there, the host key is the pinned one, aibd's key
//!   is taken and the gate is installed.
//! - What is kept (`<data>/trusted/reach.json`) and answered is a machine's list name, a closed
//!   code, the time and how long it took: never its address, user, key path or what it printed
//!   (an unexpected answer keeps its length and the SHA-256 of its first 4 KB only; 3e53b L2).
//! - Each kept row carries the [`pin`] of the list entry it was checked against: a name taken off
//!   and added again for another machine (address, port, user or host key) is not reached until
//!   it is checked again (f163c L1).
//! - **A hint only** (3e53b L3): `reach.json` is a file any AI of this account can write. It is
//!   shown by the guide; nothing that guards a machine (handing it to a partner, a host seat,
//!   host_exec) may take a kept `ok` as given: it connects again there.
//! - The guide's GET only reads what was kept: it never connects (it waits for nothing).
//! - A managed server (DESIGN-host-steps r1, 3e53b PRE-READ r1: the hosting machine itself) is
//!   asked another way ([`SERVER`]): through aibd's **reach key** (`<data>/trusted/reach_ed25519`,
//!   never the delegate key), whose line there is [`reach_line`]: `restrict`, one fixed command
//!   that prints [`REACH_EXPECT`] whatever is sent, from this machine only, put by the owner's
//!   signed sheet for a user without sudo. A server is only ever reached, never given a command.

use crate::receipt_runner::Link;
use crate::trusted_hosts::TrustedHost;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The page act.
pub const KIND: &str = "host_reach";
/// Where the answers are kept, in `<data>/trusted/`.
pub const FILE: &str = "reach.json";
/// The line said to each machine: `status` of a run that is never made (the gate's run id shape:
/// `web-<5>-<9 hex>`).
pub const PROBE: &str = "status web-reach-000000000";
/// The gate's answer to [`PROBE`], exactly.
pub const EXPECT: &[u8] = b"OK status\nstate none\n";
/// The longest one machine may take, seconds.
pub const WAIT_S: u64 = 20;
/// The largest `reach.json` read.
const MAX_FILE: u64 = 64 * 1024;
/// How much of an unexpected answer is hashed.
const HASHED: usize = 4096;
/// The kind of machine in a [`pin`]: the receipt test machines of `trusted/hosts.json`.
pub const KIND_TEST: &str = "test";
/// The kind of a managed server (`managed_hosts` kind `server`).
pub const KIND_SERVER: &str = "server";
/// The reach key's file under `<data>/trusted/`.
pub const REACH_KEY: &str = "reach_ed25519";
/// The reach key's comment: what its line on a server ends with.
pub const REACH_COMMENT: &str = "aibd-reach";
/// The reach key's known hosts file under `<data>/trusted/` (the servers' host keys only).
pub const REACH_KNOWN: &str = "reach_known_hosts";
/// The one command a reach key's line runs on a server.
pub const REACH_COMMAND: &str = "echo OK reach";
/// What is said to a server (the line's command replaces it; it is only never empty).
pub const REACH_SAY: &str = "reach";
/// What [`REACH_COMMAND`] prints, exactly.
pub const REACH_EXPECT: &[u8] = b"OK reach\n";

/// How one kind of machine is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    /// [`KIND_TEST`] or [`KIND_SERVER`]: in each kept row's [`pin`].
    pub kind: &'static str,
    /// The line said.
    pub say: &'static str,
    /// The one answer that is `ok`.
    pub expect: &'static [u8],
}

/// A receipt test machine: its gate's `status` of a run never made.
pub const TEST: Probe = Probe {
    kind: KIND_TEST,
    say: PROBE,
    expect: EXPECT,
};

/// A managed server: the reach key's fixed command.
pub const SERVER: Probe = Probe {
    kind: KIND_SERVER,
    say: REACH_SAY,
    expect: REACH_EXPECT,
};

/// One machine's last check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    /// `ok` / `no_key` / `no_answer` / `refused` / `unexpected`.
    pub code: String,
    /// Unix seconds.
    pub at: u64,
    /// From the ssh's start to its end.
    pub ms: u64,
    /// The gate's own code, when it refused (`ERR <code>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_code: Option<String>,
    /// `no_key`: what is missing, `key` (aibd's) or `ssh` (the system's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing: Option<String>,
    /// `unexpected`: how many bytes came back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub len: Option<u64>,
    /// `unexpected`: the first 16 hex of the SHA-256 of its first 4 KB (never the text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha: Option<String>,
    /// The [`pin`] of the list entry checked; a row without one is never taken.
    #[serde(default)]
    pub pin: String,
}

/// The closed codes.
pub const CODES: [&str; 5] = ["ok", "no_key", "no_answer", "refused", "unexpected"];

fn gate_code_ok(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

fn hex16(d: &[u8]) -> String {
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// What a receipt test machine's list entry is, for the kept rows ([`pin_as`] of [`KIND_TEST`]).
pub fn pin(h: &TrustedHost) -> String {
    pin_as(KIND_TEST, h)
}

/// What a list entry of `kind` is, for the kept rows: the first 16 hex of the SHA-256 of its
/// kind, name, address, port, user and host key, each ended by a zero byte.
pub fn pin_as(kind: &str, h: &TrustedHost) -> String {
    let mut d = Sha256::new();
    let port = h.port.to_string();
    for part in [kind, &h.name, &h.hostname, &port, &h.user, &h.hostkey] {
        d.update(part.as_bytes());
        d.update([0u8]);
    }
    hex16(&d.finalize())
}

/// The list's names with their [`pin`]s.
pub fn listed(hosts: &[TrustedHost]) -> Vec<(String, String)> {
    hosts.iter().map(|h| (h.name.clone(), pin(h))).collect()
}

/// What one answer says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// One of [`CODES`].
    pub code: &'static str,
    /// `refused`: the gate's code, when it is a clean one.
    pub gate_code: Option<String>,
    /// `no_key`: `key` or `ssh`.
    pub missing: Option<&'static str>,
    /// `unexpected`: its length.
    pub len: Option<u64>,
    /// `unexpected`: the hash of its first 4 KB.
    pub sha: Option<String>,
}

fn said(code: &'static str) -> Said {
    Said {
        code,
        gate_code: None,
        missing: None,
        len: None,
        sha: None,
    }
}

/// What a machine's answer says: `expect` is the one `ok` answer, `missing` what keeps the link
/// from being ready (`key` or `ssh`; none: ready), `out` what it printed (nothing: it did not
/// answer in time or could not be reached).
pub fn code_of(expect: &[u8], missing: Option<&'static str>, out: &[u8]) -> Said {
    if missing.is_some() {
        return Said {
            missing,
            ..said("no_key")
        };
    }
    if out.is_empty() {
        return said("no_answer");
    }
    if out == expect {
        return said("ok");
    }
    if let Some(rest) = out.strip_prefix(b"ERR ") {
        let gate_code = std::str::from_utf8(rest)
            .ok()
            .map(str::trim_end)
            .filter(|c| gate_code_ok(c))
            .map(str::to_owned);
        return Said {
            gate_code,
            ..said("refused")
        };
    }
    let head = &out[..out.len().min(HASHED)];
    Said {
        len: u64::try_from(out.len()).ok(),
        sha: Some(hex16(&Sha256::digest(head))),
        ..said("unexpected")
    }
}

/// Checks receipt test machines ([`check_as`] with [`TEST`]).
pub fn check(
    link: &dyn Link,
    hosts: &[TrustedHost],
    name: Option<&str>,
    now: u64,
    ssh_there: bool,
) -> Vec<(String, Seen)> {
    check_as(&TEST, link, hosts, name, now, ssh_there)
}

/// Checks `hosts` of one kind (`probe`; only `name` when given) one after the other through
/// `link`, at `now`; `ssh_there`: the system's ssh is found (a link not ready then lacks aibd's
/// key).
pub fn check_as(
    probe: &Probe,
    link: &dyn Link,
    hosts: &[TrustedHost],
    name: Option<&str>,
    now: u64,
    ssh_there: bool,
) -> Vec<(String, Seen)> {
    let ready = link.ready();
    let missing = match (ready, ssh_there) {
        (true, _) => None,
        (false, true) => Some("key"),
        (false, false) => Some("ssh"),
    };
    hosts
        .iter()
        .filter(|h| name.is_none_or(|n| n == h.name))
        .map(|h| {
            let t = Instant::now();
            let out = if ready {
                link.say(h, probe.say, None, WAIT_S)
            } else {
                Vec::new()
            };
            let s = code_of(probe.expect, missing, &out);
            let ms = u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX);
            (
                h.name.clone(),
                Seen {
                    code: s.code.to_owned(),
                    at: now,
                    ms,
                    gate_code: s.gate_code,
                    missing: s.missing.map(str::to_owned),
                    len: s.len,
                    sha: s.sha,
                    pin: pin_as(probe.kind, h),
                },
            )
        })
        .collect()
}

/// The reach key's public line, making the pair first (the system's ssh-keygen, as the delegate
/// key: [`crate::receipt_link::ensure_key_as`]).
pub fn reach_key(data: &Path, keygen: &Path) -> Result<String, &'static str> {
    crate::receipt_link::ensure_key_as(data, keygen, REACH_KEY, REACH_COMMENT)
}

/// The line the owner's signed sheet puts in a server's `authorized_keys` (for a user without
/// sudo, 3e53b PRE-READ r1 L1): the reach key may only print [`REACH_EXPECT`] (`restrict` also
/// takes forwarding, a terminal and `~/.ssh/rc` away); from this machine's one address when it
/// has a fixed one (its tailnet address), none when it has not (ebab8 / 3e53b 22:05: an exit
/// address that changes is never pinned, and no wide range is written to have a `from=`).
pub fn reach_line(public_line: &str, from_ip: Option<&str>) -> Result<String, &'static str> {
    if !crate::receipt_link::public_ok_as(public_line, REACH_COMMENT) {
        return Err("bad_public_key");
    }
    let from = match from_ip {
        Some(ip) if crate::receipt_link::from_ok(ip) => format!(",from=\"{ip}\""),
        Some(_) => return Err("bad_from_address"),
        None => String::new(),
    };
    Ok(format!(
        "restrict,command=\"{REACH_COMMAND}\"{from} {}",
        public_line.trim_end()
    ))
}

/// The reach key's ssh for `servers` only (their host keys, never the receipt list's).
pub fn server_link(
    data: PathBuf,
    ssh: PathBuf,
    servers: Vec<TrustedHost>,
) -> crate::receipt_link::SshLink {
    crate::receipt_link::SshLink::with_key(data, ssh, REACH_KEY, REACH_KNOWN, servers)
}

/// `<data>/trusted/reach.json`.
pub fn file(data: &Path) -> PathBuf {
    data.join(crate::trusted_hosts::DIR).join(FILE)
}

/// The kept answers; none yet is an empty map; `Err`: there but not readable as the file aibd
/// writes (too big, not a plain file, another shape).
pub(crate) fn read(p: &Path) -> Result<BTreeMap<String, Seen>, ()> {
    let meta = match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(_) => return Err(()),
        Ok(m) => m,
    };
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err(());
    }
    let bytes = std::fs::read(p).map_err(|_| ())?;
    let m: BTreeMap<String, Seen> = serde_json::from_slice(&bytes).map_err(|_| ())?;
    if m.values().any(|s| !CODES.contains(&s.code.as_str())) {
        return Err(());
    }
    Ok(m)
}

/// Whether a kept row is of an entry still on the list as it is now (same name, same [`pin`]).
fn still_listed(listed: &[(String, String)], name: &str, s: &Seen) -> bool {
    listed.iter().any(|(n, p)| n == name && *p == s.pin)
}

/// The kept answers with `new` on top, only for the machines still on the list as they are
/// (`listed`): one taken off, or put back as another machine, leaves no row.
pub fn merged(
    old: BTreeMap<String, Seen>,
    new: Vec<(String, Seen)>,
    listed: &[(String, String)],
) -> BTreeMap<String, Seen> {
    let mut m = old;
    m.extend(new);
    m.retain(|k, s| still_listed(listed, k, s));
    m
}

/// Writes `m` to `p` whole: a temporary file of a random name, made new (never one already
/// there, 3e53b REVIEW N1), renamed over it.
pub fn write(p: &Path, m: &BTreeMap<String, Seen>) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).map_err(|_| std::io::Error::other("no random"))?;
    let tmp = p.with_extension(format!("json.{}.tmp", hex16(&r)));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let written = f
        .write_all(&serde_json::to_vec(m)?)
        .and_then(|()| f.sync_all());
    drop(f);
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, p)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// The guide's `host_reach` step from the machines on the list (`listed`) and what was kept
/// (`None`: it could not be read): `(done, why, next_act, reach_at)`.
pub fn guide_word(listed: &[(String, String)], seen: Option<&BTreeMap<String, Seen>>) -> Word {
    if listed.is_empty() {
        return (Some(false), "after_add", None, None);
    }
    let Some(seen) = seen else {
        return (None, "source_error", None, None);
    };
    let at = seen
        .iter()
        .filter(|(n, s)| still_listed(listed, n, s))
        .map(|(_, s)| s)
        .filter(|s| s.code == "ok")
        .map(|s| s.at)
        .max();
    match at {
        Some(at) => (Some(true), "ok", None, Some(at)),
        None => (Some(false), "not_yet", Some("check_reach"), None),
    }
}

/// The guide's `host_reach` step: `(done, why, next_act, reach_at)`.
pub type Word = (
    Option<bool>,
    &'static str,
    Option<&'static str>,
    Option<u64>,
);

/// The pinned list (none there: empty); `Err`: there but unreadable.
fn load_list(data: &Path) -> Result<Vec<TrustedHost>, ()> {
    let list = data
        .join(crate::trusted_hosts::DIR)
        .join(crate::trusted_hosts::FILE);
    match std::fs::symlink_metadata(&list) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(_) => Err(()),
        Ok(_) => crate::trusted_hosts::load(&list)
            .map(|(h, _)| h)
            .map_err(|_| ()),
    }
}

/// The receipt test machines and the managed servers, each named with its kind's [`pin`].
pub fn listed_all(tests: &[TrustedHost], servers: &[TrustedHost]) -> Vec<(String, String)> {
    let mut l = listed(tests);
    l.extend(
        servers
            .iter()
            .map(|h| (h.name.clone(), pin_as(KIND_SERVER, h))),
    );
    l
}

/// The managed servers (`managed_hosts` rows of kind `server`, [`crate::managed_server::servers`]).
pub(crate) fn servers_in(db: &aib_store::MessageDb) -> Result<Vec<TrustedHost>, ()> {
    db.managed_host_list()
        .map(|rows| crate::managed_server::servers(&rows))
        .map_err(|_| ())
}

/// [`guide_word`] from `<data>` and the managed servers: the pinned list, the servers and the
/// kept answers (any of them there but unreadable: `source_error`).
pub fn guide_facts(data: &Path, servers: Result<Vec<TrustedHost>, ()>) -> Word {
    let (Ok(hosts), Ok(servers)) = (load_list(data), servers) else {
        return (None, "source_error", None, None);
    };
    let seen = read(&file(data)).ok();
    guide_word(&listed_all(&hosts, &servers), seen.as_ref())
}

/// The last check of each server in `servers`, for the page to show with its time after a reload
/// (`{code, at, missing?}`), by name: only of the server as it is listed now (its [`pin`]) and by the
/// reach key there now (`key_at`: when its file was written). The key gone, or made after the check:
/// only a `no_key` of before it still says anything. A hint, as all that is kept here.
pub fn last_of(
    servers: &[TrustedHost],
    seen: &BTreeMap<String, Seen>,
    key_at: Option<u64>,
    now: u64,
) -> BTreeMap<String, Value> {
    let stands = |s: &Seen| match key_at {
        Some(k) => k <= s.at && s.at <= now,
        None => s.code == "no_key" && s.at <= now,
    };
    servers
        .iter()
        .filter_map(|h| {
            let s = seen
                .get(&h.name)
                .filter(|s| s.pin == pin_as(KIND_SERVER, h) && stands(s))?;
            let mut v = json!({"code": s.code, "at": s.at});
            if let Some(m) = &s.missing {
                v["missing"] = json!(m);
            }
            Some((h.name.clone(), v))
        })
        .collect()
}

/// [`last_of`] from `<data>`; what cannot be read is not known. Connects to nothing.
pub fn last_in(data: &Path, servers: &[TrustedHost]) -> BTreeMap<String, Value> {
    let secs = |t: std::time::SystemTime| {
        t.duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs())
    };
    let key = data.join(crate::trusted_hosts::DIR).join(REACH_KEY);
    let key_at = std::fs::metadata(key)
        .and_then(|m| m.modified())
        .ok()
        .and_then(secs);
    let now = secs(std::time::SystemTime::now()).unwrap_or(0);
    last_of(servers, &read(&file(data)).unwrap_or_default(), key_at, now)
}

/// The act's answer for the machines checked (never `sha` or `pin`: those stay in the file).
pub fn answer(rows: &[(String, Seen)]) -> Value {
    let hosts: Vec<Value> = rows
        .iter()
        .map(|(name, s)| {
            let mut v = json!({"name": name, "code": s.code, "at": s.at, "ms": s.ms});
            if let Some(g) = &s.gate_code {
                v["gate_code"] = json!(g);
            }
            if let Some(m) = &s.missing {
                v["missing"] = json!(m);
            }
            if let Some(n) = s.len {
                v["len"] = json!(n);
            }
            v
        })
        .collect();
    json!({"state": "ok", "hosts": hosts})
}

/// The body asks all machines or one by `name`; nothing else.
pub(crate) fn asked(body: &Value) -> Result<Option<String>, ()> {
    let o = body.as_object().ok_or(())?;
    if o.keys().any(|k| k != "type" && k != "name") {
        return Err(());
    }
    match o.get("name") {
        None => Ok(None),
        Some(Value::String(n)) if (1..=32).contains(&n.len()) => Ok(Some(n.clone())),
        Some(_) => Err(()),
    }
}

/// One round at a time: a second ask waits for the first.
static ROUND: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn refuse(status: axum::http::StatusCode, code: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    (status, axum::Json(json!({"code": code}))).into_response()
}

/// `host_reach` (the built-in page only; the gate is in `seat_input`).
pub async fn act(st: &crate::api::AppState, body: &Value) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    let Ok(name) = asked(body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_host_reach");
    };
    let data = crate::registry::data_of(st);
    let db = st.messages.clone();
    let _round = ROUND.lock().await;
    let got = tokio::task::spawn_blocking(move || {
        let hosts = load_list(&data).map_err(|()| "list_error")?;
        let servers = servers_in(&db).map_err(|()| "list_error")?;
        if hosts.is_empty() && servers.is_empty() {
            return Ok(json!({"state": "no_hosts", "hosts": []}));
        }
        if let Some(n) = &name {
            if !hosts.iter().chain(&servers).any(|h| &h.name == n) {
                return Err("host_not_in_list");
            }
        }
        let ssh = crate::host_ssh::system_ssh().unwrap_or_default();
        let ssh_there = ssh.is_file();
        let link = crate::receipt_link::SshLink::new(data.clone(), ssh.clone());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut rows = check(&link, &hosts, name.as_deref(), now, ssh_there);
        // a server through the reach key, its own host keys only (never the delegate key)
        let reach = server_link(data.clone(), ssh, servers.clone());
        rows.extend(check_as(
            &SERVER,
            &reach,
            &servers,
            name.as_deref(),
            now,
            ssh_there,
        ));
        let p = file(&data);
        let old = read(&p).unwrap_or_default();
        // a file that cannot be written loses this round's record only; the answer still goes
        let _ = write(
            &p,
            &merged(old, rows.clone(), &listed_all(&hosts, &servers)),
        );
        Ok(answer(&rows))
    })
    .await;
    match got {
        Ok(Ok(v)) => axum::Json(v).into_response(),
        Ok(Err("host_not_in_list")) => refuse(StatusCode::NOT_FOUND, "host_not_in_list"),
        Ok(Err(_)) => axum::Json(json!({"state": "list_error", "hosts": []})).into_response(),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "host_reach_failed"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use std::sync::Mutex;

    struct Fake {
        ready: bool,
        out: Vec<u8>,
        said: Mutex<Vec<(String, String)>>,
    }

    impl Link for Fake {
        fn ready(&self) -> bool {
            self.ready
        }
        fn say(&self, h: &TrustedHost, line: &str, stdin: Option<&Path>, secs: u64) -> Vec<u8> {
            assert!(stdin.is_none(), "reason: probe_sends_input");
            assert_eq!(secs, WAIT_S);
            self.said
                .lock()
                .unwrap()
                .push((h.name.clone(), line.to_owned()));
            self.out.clone()
        }
    }

    fn host(name: &str) -> TrustedHost {
        TrustedHost {
            name: name.into(),
            hostname: "192.0.2.10".into(),
            port: 22,
            user: "u".into(),
            hostkey: "ssh-ed25519 AAAA".into(),
            os: "macos".into(),
        }
    }

    fn fake(ready: bool, out: &[u8]) -> Fake {
        Fake {
            ready,
            out: out.to_vec(),
            said: Mutex::new(Vec::new()),
        }
    }

    fn seen(code: &str, at: u64, pin: &str) -> Seen {
        Seen {
            code: code.into(),
            at,
            ms: 5,
            gate_code: None,
            missing: None,
            len: None,
            sha: None,
            pin: pin.into(),
        }
    }

    /// B2: only the gate's exact answer to the probe is `ok`; a refusal keeps a clean gate code
    /// only; nothing, or no key / no ssh, is said as such; an unexpected answer keeps its length
    /// and a hash, never its text (3e53b L2).
    #[test]
    fn only_the_gate_s_exact_answer_is_reached() {
        assert_eq!(code_of(EXPECT, None, EXPECT), said("ok"));
        assert_eq!(code_of(EXPECT, None, b""), said("no_answer"));
        let k = code_of(EXPECT, Some("key"), EXPECT);
        assert_eq!((k.code, k.missing), ("no_key", Some("key")));
        assert_eq!(code_of(EXPECT, Some("ssh"), b"").missing, Some("ssh"));
        let r = code_of(EXPECT, None, b"ERR verb_unknown\n");
        assert_eq!(
            (r.code, r.gate_code),
            ("refused", Some("verb_unknown".into()))
        );
        assert_eq!(code_of(EXPECT, None, b"ERR Bad Code!\n").gate_code, None);
        assert_eq!(
            code_of(EXPECT, None, b"OK status\nstate done\n").code,
            "unexpected",
            "reason: any_answer_reached"
        );
        let text = b"Last login: x\n";
        let u = code_of(EXPECT, None, text);
        assert_eq!(u.code, "unexpected");
        assert_eq!(u.len, Some(14));
        assert_eq!(u.sha.as_deref(), Some(&hex16(&Sha256::digest(text))[..]));
        // only the first 4 KB are hashed; the length is the whole
        let long = vec![b'x'; HASHED + 10];
        let l = code_of(EXPECT, None, &long);
        assert_eq!(l.len, Some(4106));
        assert_eq!(
            l.sha.as_deref(),
            Some(&hex16(&Sha256::digest(&long[..HASHED]))[..]),
            "reason: hash_not_first_4k"
        );
    }

    /// Shown again after a reload: only of the same server, user, host key and reach key.
    #[test]
    fn the_last_check_is_of_the_server_as_it_is_now() {
        let h = host("web-1");
        let kept = |code: &str, at| {
            BTreeMap::from([(h.name.clone(), seen(code, at, &pin_as(KIND_SERVER, &h)))])
        };
        let of = |h: &TrustedHost, m: &BTreeMap<String, Seen>, key| {
            last_of(std::slice::from_ref(h), m, key, 1000)
                .remove("web-1")
                .map(|v| (v["code"].clone(), v["at"].clone()))
        };
        let ok = Some((json!("ok"), json!(100)));
        assert_eq!(of(&h, &kept("ok", 100), Some(50)), ok, "reason: last_lost");
        for other in [
            TrustedHost {
                hostname: "192.0.2.11".into(),
                ..h.clone()
            },
            TrustedHost {
                user: "v".into(),
                ..h.clone()
            },
            TrustedHost {
                hostkey: "ssh-ed25519 BBBB".into(),
                ..h.clone()
            },
        ] {
            assert_eq!(
                of(&other, &kept("ok", 100), Some(50)),
                None,
                "reason: last_of_another_server"
            );
        }
        // a test machine of the same name
        let test = BTreeMap::from([(h.name.clone(), seen("ok", 100, &pin(&h)))]);
        assert_eq!(
            of(&h, &test, Some(50)),
            None,
            "reason: last_of_another_kind"
        );
        // the reach key made after it, or gone
        for key in [Some(101), None] {
            assert_eq!(
                of(&h, &kept("ok", 100), key),
                None,
                "reason: last_by_another_key"
            );
        }
        assert!(of(&h, &kept("no_key", 100), None).is_some());
        assert_eq!(
            of(&h, &kept("no_key", 100), Some(101)),
            None,
            "reason: key_still_missing"
        );
        assert_eq!(of(&h, &kept("ok", 1001), Some(50)), None);
    }

    /// B2: each machine (or the one named) gets the one fixed line, nothing on its input; no
    /// key ⇒ nothing is said to anyone, and what is missing is told apart (3e53b N1).
    #[test]
    fn each_machine_is_asked_the_fixed_line_only() {
        let hosts = [host("lin-mini"), host("andymini")];
        let f = fake(true, EXPECT);
        let rows = check(&f, &hosts, None, 7, true);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|(_, s)| s.code == "ok" && s.at == 7));
        assert_eq!(rows[0].1.pin, pin(&hosts[0]));
        assert_eq!(
            *f.said.lock().unwrap(),
            vec![
                ("lin-mini".to_owned(), PROBE.to_owned()),
                ("andymini".to_owned(), PROBE.to_owned())
            ]
        );
        let one = fake(true, EXPECT);
        assert_eq!(check(&one, &hosts, Some("andymini"), 7, true).len(), 1);
        assert_eq!(one.said.lock().unwrap()[0].0, "andymini");
        let off = fake(false, EXPECT);
        let rows = check(&off, &hosts, None, 7, true);
        assert!(rows
            .iter()
            .all(|(_, s)| s.code == "no_key" && s.missing.as_deref() == Some("key")));
        assert!(
            off.said.lock().unwrap().is_empty(),
            "reason: said_without_key"
        );
        let rows = check(&fake(false, EXPECT), &hosts, None, 7, false);
        assert_eq!(
            rows[0].1.missing.as_deref(),
            Some("ssh"),
            "reason: missing_ssh_said_as_key"
        );
    }

    /// B2 + f163c L1: a list entry's pin changes with any of its name, address, port, user or
    /// host key.
    #[test]
    fn the_pin_is_the_whole_entry() {
        let a = host("lin-mini");
        let p = pin(&a);
        assert_eq!(p.len(), 16);
        assert_eq!(pin(&host("lin-mini")), p);
        let mut b = a.clone();
        b.hostname = "192.0.2.11".into();
        assert_ne!(pin(&b), p, "reason: address_not_pinned");
        let mut b = a.clone();
        b.port = 2222;
        assert_ne!(pin(&b), p);
        let mut b = a.clone();
        b.user = "v".into();
        assert_ne!(pin(&b), p);
        let mut b = a.clone();
        b.hostkey = "ssh-ed25519 BBBB".into();
        assert_ne!(pin(&b), p);
        // the os is not where it connects
        let mut b = a;
        b.os = "linux".into();
        assert_eq!(pin(&b), p);
    }

    /// B2: what is kept follows the list as it is (a machine taken off, or put back under the
    /// same name as another machine, leaves no row) and is read back; a file of another shape
    /// is unreadable, never half read.
    #[test]
    fn the_kept_answers_follow_the_list() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        assert_eq!(read(&p), Ok(BTreeMap::new()));
        let list = vec![
            ("a".to_owned(), "pa".to_owned()),
            ("b".to_owned(), "pb".to_owned()),
        ];
        let old = BTreeMap::from([
            ("gone".to_owned(), seen("ok", 1, "pg")),
            ("a".to_owned(), seen("no_answer", 1, "pa")),
            ("b".to_owned(), seen("ok", 1, "old-b")),
        ]);
        let m = merged(old, vec![("a".into(), seen("ok", 9, "pa"))], &list);
        assert_eq!(
            m.keys().collect::<Vec<_>>(),
            ["a"],
            "reason: removed_or_replaced_machine_kept"
        );
        assert_eq!(m["a"].code, "ok");
        write(&p, &m).unwrap();
        assert_eq!(read(&p), Ok(m));
        assert_eq!(
            std::fs::read_dir(d.path()).unwrap().count(),
            1,
            "reason: temporary_left"
        );
        std::fs::write(&p, br#"{"a":{"code":"maybe","at":1,"ms":1}}"#).unwrap();
        assert_eq!(read(&p), Err(()), "reason: unknown_code_read");
        std::fs::write(
            &p,
            br#"{"a":{"code":"ok","at":1,"ms":1,"addr":"192.0.2.10"}}"#,
        )
        .unwrap();
        assert_eq!(read(&p), Err(()));
    }

    /// B2: the guide's step: done once a machine on the list, as it is now, was last reached; a
    /// check never made or failed, or made on another machine of the same name, sends to the
    /// check; no machine yet waits for host_add.
    #[test]
    fn the_guide_step_is_done_once_a_listed_machine_was_reached() {
        let a = vec![("a".to_owned(), "pa".to_owned())];
        assert_eq!(
            guide_word(&[], None),
            (Some(false), "after_add", None, None)
        );
        assert_eq!(guide_word(&a, None), (None, "source_error", None, None));
        let none = BTreeMap::new();
        assert_eq!(
            guide_word(&a, Some(&none)),
            (Some(false), "not_yet", Some("check_reach"), None)
        );
        let m = BTreeMap::from([
            ("a".to_owned(), seen("no_answer", 3, "pa")),
            ("off".to_owned(), seen("ok", 4, "po")),
        ]);
        assert_eq!(
            guide_word(&a, Some(&m)).1,
            "not_yet",
            "reason: failed_or_unlisted_counted"
        );
        let m = BTreeMap::from([("a".to_owned(), seen("ok", 3, "another"))]);
        assert_eq!(
            guide_word(&a, Some(&m)).1,
            "not_yet",
            "reason: same_name_other_machine_counted"
        );
        let ab = vec![
            ("a".to_owned(), "pa".to_owned()),
            ("b".to_owned(), "pb".to_owned()),
        ];
        let m = BTreeMap::from([
            ("a".to_owned(), seen("no_answer", 3, "pa")),
            ("b".to_owned(), seen("ok", 8, "pb")),
        ]);
        assert_eq!(guide_word(&ab, Some(&m)), (Some(true), "ok", None, Some(8)));
    }

    /// IFACE-host-reach r1: the shared fixtures are what the act answers, field for field; the
    /// hash and the pin stay in the file.
    #[test]
    fn the_fixtures_are_the_act_s_answers() {
        let f: Value =
            serde_json::from_str(include_str!("host_reach.fixtures.json")).expect("json");
        let mut refused = seen("refused", 1_795_870_000, "p");
        refused.ms = 640;
        refused.gate_code = Some("bad_words".into());
        let mut ok = seen("ok", 1_795_870_000, "p");
        ok.ms = 812;
        let mut no_key = seen("no_key", 1_795_870_000, "p");
        no_key.ms = 0;
        no_key.missing = Some("ssh".into());
        let mut odd = seen("unexpected", 1_795_870_000, "p");
        odd.ms = 700;
        odd.len = Some(14);
        odd.sha = Some("0123456789abcdef".into());
        let rows = vec![
            ("lin-mini".to_owned(), ok),
            ("andymini".to_owned(), refused),
            ("win-a".to_owned(), no_key),
            ("win-b".to_owned(), odd),
        ];
        assert_eq!(f["checked"], answer(&rows));
        assert_eq!(f["no_hosts"]["state"], "no_hosts");
        for h in f["checked"]["hosts"].as_array().unwrap() {
            assert!(CODES.contains(&h["code"].as_str().unwrap()));
            assert!(
                h.get("sha").is_none() && h.get("pin").is_none(),
                "reason: hash_answered"
            );
        }
    }

    /// DESIGN-host-steps r1 B2: a managed server is said the reach line and only its fixed
    /// command's answer is `ok`: a receipt gate's answer there is not (the kinds never cross),
    /// and its kept row is pinned as a server's.
    #[test]
    fn a_server_is_reached_by_its_own_fixed_answer_only() {
        let hosts = [host("srv-a")];
        let f = fake(true, REACH_EXPECT);
        let rows = check_as(&SERVER, &f, &hosts, None, 7, true);
        assert_eq!(rows[0].1.code, "ok");
        assert_eq!(f.said.lock().unwrap()[0].1, REACH_SAY);
        assert_eq!(rows[0].1.pin, pin_as(KIND_SERVER, &hosts[0]));
        assert_ne!(
            rows[0].1.pin,
            pin(&hosts[0]),
            "reason: server_pinned_as_test"
        );
        let gate = fake(true, EXPECT);
        assert_eq!(
            check_as(&SERVER, &gate, &hosts, None, 7, true)[0].1.code,
            "unexpected",
            "reason: gate_answer_reaches_server"
        );
        let srv = fake(true, REACH_EXPECT);
        assert_eq!(
            check(&srv, &hosts, None, 7, true)[0].1.code,
            "unexpected",
            "reason: server_answer_reaches_test"
        );
    }

    /// DESIGN-host-steps r1 B2 + 3e53b PRE-READ r1: the server's line lets the reach key print
    /// its one answer from this machine only, nothing else.
    #[test]
    fn the_reach_line_only_prints_ok_from_here() {
        const PUB: &str =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl aibd-reach";
        let line = reach_line(PUB, Some("192.0.2.7")).unwrap();
        assert_eq!(
            line,
            format!("restrict,command=\"echo OK reach\",from=\"192.0.2.7\" {PUB}")
        );
        // no fixed address: no from=, still restrict and the one command
        assert_eq!(
            reach_line(PUB, None).unwrap(),
            format!("restrict,command=\"echo OK reach\" {PUB}"),
            "reason: no_from_line"
        );
        assert!(
            line.starts_with("restrict,"),
            "reason: shell_or_forwarding_left"
        );
        for bad in ["*", "192.0.2.*", "host.example", "", "192.0.2.7,*"] {
            assert_eq!(
                reach_line(PUB, Some(bad)),
                Err("bad_from_address"),
                "{bad:?}"
            );
        }
        // the delegate key, or any other line, is not the reach key
        let delegate = PUB.replace("aibd-reach", "aibd-delegate");
        assert_eq!(
            reach_line(&delegate, Some("192.0.2.7")),
            Err("bad_public_key"),
            "reason: delegate_key_on_server"
        );
        assert_eq!(
            reach_line(&format!("command=\"sh\" {PUB}"), None),
            Err("bad_public_key")
        );
        assert_eq!(
            REACH_EXPECT,
            format!("{}\n", REACH_COMMAND.trim_start_matches("echo ")).as_bytes()
        );
    }

    /// ebab8 21:56 condition 5: a server added by hand is on the guide's list as a server: its
    /// kept `ok` (pinned as a server) is the step done; the same name pinned as a test machine
    /// is not; managed_hosts unreadable is a source error.
    #[test]
    fn a_managed_server_is_on_the_guide_s_list() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(crate::trusted_hosts::DIR)).unwrap();
        let srv = host("srv-a");
        assert_eq!(
            guide_facts(d.path(), Ok(vec![srv.clone()])),
            (Some(false), "not_yet", Some("check_reach"), None)
        );
        let kept = |p: String| BTreeMap::from([("srv-a".to_owned(), seen("ok", 9, &p))]);
        write(&file(d.path()), &kept(pin(&srv))).unwrap();
        assert_eq!(
            guide_facts(d.path(), Ok(vec![srv.clone()])).1,
            "not_yet",
            "reason: server_pinned_as_test_taken"
        );
        write(&file(d.path()), &kept(pin_as(KIND_SERVER, &srv))).unwrap();
        assert_eq!(
            guide_facts(d.path(), Ok(vec![srv])),
            (Some(true), "ok", None, Some(9)),
            "reason: server_not_listed"
        );
        assert_eq!(guide_facts(d.path(), Err(())).1, "source_error");
    }

    /// The body is the type and maybe one name; anything else is refused.
    #[test]
    fn the_ask_is_all_or_one_name() {
        assert_eq!(asked(&json!({"type": KIND})), Ok(None));
        assert_eq!(
            asked(&json!({"type": KIND, "name": "lin-mini"})),
            Ok(Some("lin-mini".into()))
        );
        assert_eq!(asked(&json!({"type": KIND, "addr": "192.0.2.10"})), Err(()));
        assert_eq!(asked(&json!({"type": KIND, "name": 3})), Err(()));
    }

    /// RH22 (ebab8 / 3e53b 22:33): aibd's folder on a Mac is under `Application Support` (a
    /// space): the reach check is run from the folder's own paths up to the ssh command, which
    /// holds the key and the known hosts whole (quoted), the server's fixed answer is read, and
    /// the system ssh reads both options back as one path each (`ssh -G`, nothing connects)
    #[cfg(unix)]
    #[test]
    fn a_folder_with_a_space_reaches_the_ssh_command_whole() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("Application Support").join("app.Ez2.AIB");
        std::fs::create_dir_all(data.join(crate::trusted_hosts::DIR)).unwrap();
        let out = d.path().join("argv.txt");
        let fake = d.path().join("ssh");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\"; done > '{}'\nprintf 'OK reach\\n'\n",
                out.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        let srv = TrustedHost {
            name: "hostbox".into(),
            hostname: "192.0.2.10".into(),
            port: 22,
            user: "aibreach".into(),
            hostkey:
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"
                    .into(),
            os: "linux".into(),
        };
        let link = server_link(data.clone(), fake, vec![srv.clone()]);
        let said = link.say(&srv, "reach", None, 5);
        assert_eq!(said, REACH_EXPECT, "reason: space_path_refused_before_ssh");
        let argv: Vec<String> = std::fs::read_to_string(&out)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        let key = data.join(crate::trusted_hosts::DIR).join(REACH_KEY);
        let known = data.join(crate::trusted_hosts::DIR).join(REACH_KNOWN);
        assert!(
            argv.contains(&format!("IdentityFile=\"{}\"", key.display())),
            "reason: key_not_whole {argv:?}"
        );
        assert!(
            argv.contains(&format!("UserKnownHostsFile=\"{}\"", known.display())),
            "reason: known_not_whole {argv:?}"
        );
        assert_eq!(argv.last().map(String::as_str), Some("reach"));
        // the system ssh reads the options back as one path each (-G: nothing connects)
        let ssh = crate::host_ssh::system_ssh().unwrap_or_default();
        if ssh.is_file() {
            let g = std::process::Command::new(&ssh)
                .arg("-G")
                .args(&argv[..argv.len() - 1])
                .env_clear()
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&g.stdout).to_lowercase();
            let want = |p: &Path| p.display().to_string().to_lowercase();
            assert!(
                text.lines()
                    .any(|l| l.starts_with("identityfile ") && l.contains(&want(&key))),
                "reason: ssh_reads_key_split {text}"
            );
            assert!(
                text.lines()
                    .any(|l| l.starts_with("userknownhostsfile ") && l.contains(&want(&known))),
                "reason: ssh_reads_known_split {text}"
            );
        }
    }
}
