//! 「＋ 加入 Ez2 主機」(IFACE-ez2-host-card-aibd-c2f0b-1130, PLAN-ez2-testcode-min-aib-side):
//! the owner pastes a test code — one OpenSSH user certificate signed for this machine's Ez2 key —
//! and the page shows a card「Ez2 主機 #代號」with three read-only actions the host's gate answers
//! (`status`, `ct-status <code>`, `disk`).
//!
//! What the page never gets: the host's address, port, account or host key. Those come from
//! `<data>/ez2host/endpoint`, written on this machine by the owner's signed host sheet; the card
//! carries only the certificate's own words (customer, role, expiry, the serial code).
//!
//! Kept apart from `managed_hosts` (its kind check allows two kinds and an address is required).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api::AppState;

pub const KEY_ACT: &str = "ez2_host_key";
pub const ADD: &str = "ez2_host_add";
pub const LIST: &str = "ez2_host_list";
pub const RUN: &str = "ez2_host_run";
pub const REMOVE: &str = "ez2_host_remove";
/// The owner's fingerprint before a test code is taken.
pub const OP_ADD: &str = "host.ez2_add";
pub const DOES: &str = "加入一台 Ez2 主機(只能看狀態、容器狀態、用量;不能改東西)";

/// aibd's key for Ez2 hosts, `<data>/trusted/<KEY>`; the test code is signed for its `.pub`.
pub const KEY: &str = "ez2host_ed25519";
pub const COMMENT: &str = "aib-ez2host";
const KNOWN: &str = "ez2host_known_hosts";
pub const DIR: &str = "ez2host";
const BOOK: &str = "hosts.json";
const ENDPOINT: &str = "endpoint";
/// The account the host's gate runs as.
const USER: &str = "ez2host";
const ROLES: [&str; 6] = ["owner", "admin", "editor", "publisher", "analyst", "viewer"];
const CONNECT_SECS: u32 = 20;
const RUN_SECS: u64 = 40;
const MAX_ANSWER: u64 = 16 * 1024;

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn b64() -> &'static base64::engine::GeneralPurpose {
    &base64::engine::general_purpose::STANDARD
}

/// `SHA256:…` as `ssh-keygen -lf` prints it.
pub fn fingerprint(blob: &[u8]) -> String {
    use sha2::Digest;
    format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(sha2::Sha256::digest(blob))
    )
}

struct Wire<'a>(&'a [u8]);

impl<'a> Wire<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = rest;
        Some(head)
    }
    fn string(&mut self) -> Option<&'a [u8]> {
        let n = u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize;
        self.take(n)
    }
    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_be_bytes(self.take(8)?.try_into().ok()?))
    }
}

/// An ed25519 CA key or signature as the certificate carries it: `string "ssh-ed25519"`, then
/// one string of exactly `len` bytes, nothing after (90856 16:05: a cut signature is refused).
fn ed25519_part(b: &[u8], len: usize) -> bool {
    let mut w = Wire(b);
    w.string() == Some(b"ssh-ed25519".as_slice())
        && w.string().is_some_and(|k| k.len() == len)
        && w.0.is_empty()
}

/// What a test code says, read from the certificate itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code {
    /// the certified ed25519 key (must be this machine's Ez2 key)
    pub key: [u8; 32],
    pub key_id: String,
    /// the serial code in the key id, `ez2s-<16 hex>-…`
    pub code: String,
    pub customer: String,
    pub role: String,
    pub valid_after: u64,
    pub valid_before: u64,
    pub ca_fp: String,
    /// the line as stored: type, base64, nothing else
    pub line: String,
}

fn principal(p: &str) -> Option<(String, String)> {
    let f: Vec<&str> = p.split(':').collect();
    match f.as_slice() {
        ["ez2", c, r]
            if (1..=32).contains(&c.len())
                && c.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                && ROLES.contains(r) =>
        {
            Some(((*c).to_owned(), (*r).to_owned()))
        }
        _ => None,
    }
}

fn serial_code(key_id: &str) -> Option<&str> {
    let rest = key_id.strip_prefix("ez2s-")?;
    let code = rest.get(..16)?;
    let hex = code.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (hex && rest.as_bytes().get(16) == Some(&b'-')).then_some(code)
}

/// The pasted test code: one `ssh-ed25519-cert-v01@openssh.com <b64> [comment]` user certificate
/// with one `ez2:<customer>:<role>` principal and a serial code in its key id. Each refusal is
/// its closed code (IFACE §3).
pub fn read_code(text: &str) -> Result<Code, &'static str> {
    // a line folded or grouped when pasted (fc7f9 IFACE-page-ez2-testcode): the base64 is the
    // run of base64 words after the type, then at most one word (the comment; one that looks
    // like base64 is tried as the comment when the whole run does not read); one more type word
    // = two certificates = refused
    // The type word itself may be broken by the fold (`ssh-ed25519-cert-v01@` / `openssh.com`):
    // the first words are joined up to the type's length and must then be exactly the type
    // (3e53b REVIEW-fc7f9-ez2fix-vertip L1: the old page joined them, the rule lives here now)
    const TYPE: &str = "ssh-ed25519-cert-v01@openssh.com";
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut head = String::new();
    let mut used = 0;
    while head.len() < TYPE.len() {
        let Some(t) = words.get(used) else { break };
        head.push_str(t);
        used += 1;
    }
    if head != TYPE {
        return Err("ez2_code_shape");
    }
    let b64_word = |t: &str| {
        t.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=')
    };
    let rest: Vec<&str> = words[used..].to_vec();
    if rest.contains(&TYPE) {
        return Err("ez2_code_shape");
    }
    let run = rest.iter().take_while(|t| b64_word(t)).count();
    let mut tried = Err("ez2_code_shape");
    for k in [run, run.saturating_sub(1)] {
        if k == 0 || rest.len() - k > 1 {
            continue;
        }
        tried = read_blob(&rest[..k].concat());
        // only a run that does not read at all is tried without its last word
        if !matches!(tried, Err("ez2_code_shape")) {
            break;
        }
    }
    tried
}

/// One certificate's base64 (folded words joined) read field by field.
fn read_blob(b: &str) -> Result<Code, &'static str> {
    let blob = b64().decode(b).map_err(|_| "ez2_code_shape")?;
    let shape = || "ez2_code_shape";
    let mut r = Wire(&blob);
    if r.string().ok_or_else(shape)? != b"ssh-ed25519-cert-v01@openssh.com" {
        return Err("ez2_code_shape");
    }
    r.string().ok_or_else(shape)?; // nonce
    let key: [u8; 32] = r
        .string()
        .and_then(|k| k.try_into().ok())
        .ok_or_else(shape)?;
    r.u64().ok_or_else(shape)?; // serial
    if r.take(4).ok_or_else(shape)? != 1u32.to_be_bytes() {
        return Err("ez2_code_shape"); // a host certificate, not a user one
    }
    let key_id = std::str::from_utf8(r.string().ok_or_else(shape)?)
        .map_err(|_| "ez2_code_key_id")?
        .to_owned();
    let mut ps = Wire(r.string().ok_or_else(shape)?);
    let one = std::str::from_utf8(ps.string().ok_or("ez2_code_principal")?)
        .map_err(|_| "ez2_code_principal")?;
    if !ps.0.is_empty() {
        return Err("ez2_code_principal");
    }
    let (customer, role) = principal(one).ok_or("ez2_code_principal")?;
    let valid_after = r.u64().ok_or_else(shape)?;
    let valid_before = r.u64().ok_or_else(shape)?;
    r.string().ok_or_else(shape)?; // critical options
    r.string().ok_or_else(shape)?; // extensions
    r.string().ok_or_else(shape)?; // reserved
    let ca = r.string().ok_or_else(shape)?;
    let sig = r.string().ok_or_else(shape)?;
    if !r.0.is_empty() || !ed25519_part(ca, 32) || !ed25519_part(sig, 64) {
        return Err("ez2_code_shape");
    }
    let code = serial_code(&key_id).ok_or("ez2_code_key_id")?.to_owned();
    Ok(Code {
        key,
        code,
        customer,
        role,
        valid_after,
        valid_before,
        ca_fp: fingerprint(ca),
        line: format!("ssh-ed25519-cert-v01@openssh.com {b}"),
        key_id,
    })
}

/// The 32-byte key of this machine's `ssh-ed25519 <b64> <comment>` line.
fn key_of(public_line: &str) -> Option<[u8; 32]> {
    let blob = b64().decode(public_line.split(' ').nth(1)?).ok()?;
    let mut r = Wire(&blob);
    (r.string()? == b"ssh-ed25519")
        .then(|| r.string()?.try_into().ok())
        .flatten()
}

/// Where the host is, from the file the owner's signed sheet writes on this machine: `addr <ip>`,
/// `port <n>`, `hostkey ssh-ed25519 <b64>`, nothing else.
#[derive(Debug, PartialEq, Eq)]
pub struct Endpoint {
    pub addr: std::net::IpAddr,
    pub port: u16,
    pub hostkey: String,
}

pub fn read_endpoint(text: &str) -> Option<Endpoint> {
    let (mut addr, mut port, mut hostkey) = (None, None, None);
    for l in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match l.split_once(' ')? {
            ("addr", v) if addr.is_none() => addr = Some(v.parse().ok()?),
            ("port", v) if port.is_none() => port = Some(v.parse::<u16>().ok().filter(|p| *p > 0)?),
            ("hostkey", v) if hostkey.is_none() => {
                key_of(v)?;
                hostkey = Some(v.split(' ').take(2).collect::<Vec<_>>().join(" "));
            }
            _ => return None,
        }
    }
    Some(Endpoint {
        addr: addr?,
        port: port?,
        hostkey: hostkey?,
    })
}

/// One card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    pub code: String,
    pub customer: String,
    pub role: String,
    pub key_id: String,
    pub expires_at: u64,
    pub ca_fp: String,
}

fn dir(data: &Path) -> PathBuf {
    data.join(DIR)
}

fn load(data: &Path) -> Vec<Row> {
    std::fs::read_to_string(dir(data).join(BOOK))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// The book written whole beside itself, then renamed over (never half a book).
fn save(data: &Path, rows: &[Row]) -> Result<(), &'static str> {
    let d = dir(data);
    std::fs::create_dir_all(&d).map_err(|_| "store")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700));
    }
    let tmp = d.join(format!(".{BOOK}.{}", std::process::id()));
    let text = serde_json::to_string_pretty(rows).map_err(|_| "store")?;
    std::fs::write(&tmp, text).map_err(|_| "store")?;
    std::fs::rename(&tmp, d.join(BOOK)).map_err(|_| "store")
}

fn cert_file(data: &Path, id: &str) -> PathBuf {
    dir(data).join(format!("{id}-cert.pub"))
}

fn state(r: &Row, now: u64, endpoint: bool) -> &'static str {
    if r.expires_at <= now {
        "expired"
    } else if !endpoint {
        "no_endpoint"
    } else {
        "ok"
    }
}

fn shown(r: &Row, now: u64, endpoint: bool) -> Value {
    json!({
        "id": r.id,
        "kind": "ez2",
        "code": r.code.get(..8).unwrap_or(&r.code),
        "customer": r.customer,
        "role": r.role,
        "expires_at": r.expires_at,
        "state": state(r, now, endpoint),
    })
}

fn endpoint_of(data: &Path) -> Option<Endpoint> {
    read_endpoint(&std::fs::read_to_string(dir(data).join(ENDPOINT)).ok()?)
}

/// What one action takes besides the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    None,
    /// A container code of the gate's shape: 8 lowercase base32 (`a`–`z`, `2`–`7`).
    Ct,
    /// A main domain of the gate's shape (lowercase LDH, dotted, at most 47).
    Domain,
}

/// How an action's answer reaches the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    /// The gate's lines through [`clean`]: its own alphabet, at most 64 of 80.
    Lines,
    /// [`Out::Lines`] and `disk: {used, size}` summed over the containers ([`disk_of`]; the
    /// card's disk total, 83cb183212).
    Disk,
    /// [`Out::Lines`] and `sites: [{domain, state}]` ([`sites_of`]).
    Sites,
    /// [`Out::Lines`] and `usage: [{domain, disk_used, …}]` ([`usage_of`]).
    Usage,
    /// [`Out::Lines`] and `backup: [{domain, day}]` ([`backup_of`]).
    Backup,
    /// [`Out::Lines`] and `plan: {disk_cap, term, sites}` ([`plan_of`]).
    Plan,
    /// [`Out::Lines`], `site: {…}` ([`site_of`]) and `web: {…}` measured here ([`web_of`]).
    Site,
}

impl Out {
    fn word(self) -> &'static str {
        match self {
            Out::Lines => "lines",
            Out::Disk => "disk",
            Out::Sites => "sites",
            Out::Usage => "usage",
            Out::Backup => "backup",
            Out::Plan => "plan",
            Out::Site => "site",
        }
    }
}

/// One action an Ez2 host card can ask its host's gate for (DECISION-council-ez2scope 0b).
/// The page draws its buttons from this table and aibd answers only what is on it; a new
/// action is a new row here and the gate's own entry, nothing else.
#[derive(Debug)]
pub struct Action {
    /// The word the page sends and the gate reads.
    pub name: &'static str,
    pub arg: Arg,
    /// The lowest role the button is shown to. The gate decides what a certificate may do;
    /// this only greys the page (3e53b DECISION §4: roles are refused at the gate).
    pub min_role: &'static str,
    /// Changes something on the host. A writing row is answered only by an act that asks the
    /// owner's fingerprint (`finger`); `ez2_host_run` answers reading rows only.
    pub writes: bool,
    pub finger: bool,
    pub out: Out,
}

/// Every action a card has. Batch 0: the three read-only ones, as before. Batch 1
/// (DECISION-council-ez2scope r1 §3 F2 / F3 / F6a, §10; DESIGN-ez2host-batch1-shapes-6770f-1130
/// §2): four more read-only ones, answered by main domain.
pub const ACTIONS: &[Action] = &[
    Action {
        name: "status",
        arg: Arg::None,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Lines,
    },
    Action {
        name: "disk",
        arg: Arg::None,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Disk,
    },
    Action {
        name: "ct-status",
        arg: Arg::Ct,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Lines,
    },
    Action {
        name: "sites",
        arg: Arg::None,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Sites,
    },
    Action {
        name: "usage",
        arg: Arg::None,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Usage,
    },
    Action {
        name: "backup",
        arg: Arg::None,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Backup,
    },
    Action {
        name: "plan",
        arg: Arg::None,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Plan,
    },
    Action {
        name: "site",
        arg: Arg::Domain,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::Site,
    },
];

/// A main domain as the gate names it: lowercase LDH labels, dotted, the last with a letter (an
/// address's shape is not a domain; 3e53b L1), at most 47 (the gate's `DOMAIN_MAX`, ez2-host-gate
/// gate.rs: the longest `disk <domain> <u64> <u64>` line still fits [`clean`]'s 80). A line
/// naming anything else is left out, never guessed at.
fn domain_ok(s: &str) -> bool {
    let labels: Vec<&str> = s.split('.').collect();
    s.len() <= 47
        && labels.len() >= 2
        && labels
            .last()
            .is_some_and(|t| t.bytes().any(|b| b.is_ascii_lowercase()))
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        })
}

/// A gate number: plain digits, a u64.
fn num_of(s: &str) -> Option<u64> {
    if s.is_empty() || s.len() > 20 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// A gate day `YYYY-MM-DD` that exists (month 1–12, the day within its month, Feb 29 in leap
/// years only).
fn day_ok(s: &str) -> bool {
    let b = s.as_bytes();
    let d = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    b.len() == 10 && b[4] == b'-' && b[7] == b'-' && d(0..4) && d(5..7) && d(8..10) && {
        // a day that exists: 2027-02-30 / 2026-11-31 are not dates
        let y: u32 = s[0..4].parse().unwrap_or(0);
        let m: u8 = s[5..7].parse().unwrap_or(0);
        let d: u8 = s[8..10].parse().unwrap_or(0);
        let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        let last = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        (1..=last).contains(&d)
    }
}

/// One value for the card (DECISION F3; f163c: 讀不到 / 0 / 未載明 are three things): a number;
/// `null` = the host could not read it (`unknown`, or no line); `"none"` = there is none (no
/// limit, not in the plan, no backup) — only where `none_ok`.
fn value_of(w: &str, none_ok: bool) -> Value {
    match (w, num_of(w)) {
        (_, Some(n)) => json!(n),
        ("none", _) if none_ok => json!("none"),
        _ => Value::Null,
    }
}

/// The site row for `domain` in `rows` (in the order first seen), made when new.
fn row_for<'a>(rows: &'a mut Vec<Value>, domain: &str, blank: &Value) -> &'a mut Value {
    let at = rows
        .iter()
        .position(|r| r["domain"] == domain)
        .unwrap_or_else(|| {
            let mut r = blank.clone();
            r["domain"] = json!(domain);
            rows.push(r);
            rows.len() - 1
        });
    &mut rows[at]
}

/// `sites`: `site <domain> <running|stopped|unknown>` ⇒ `[{domain, state}]`; any other state
/// word is `unknown`.
pub fn sites_of(lines: &[String]) -> Value {
    let mut rows = Vec::new();
    for l in lines {
        if let ["site", d, st] = l.split(' ').collect::<Vec<_>>()[..] {
            if domain_ok(d) && !rows.iter().any(|r: &Value| r["domain"] == d) {
                let st = if matches!(st, "running" | "stopped") {
                    st
                } else {
                    "unknown"
                };
                rows.push(json!({"domain": d, "state": st}));
            }
        }
    }
    Value::Array(rows)
}

/// `usage`: `disk <domain> <used> <size>`, `mem <domain> <used> <cap>`, `cpu <domain> <used>
/// <cap>` (thousandths of one core) ⇒ `[{domain, disk_used, disk_size, mem_used, mem_cap,
/// cpu_used, cpu_cap}]`; a part with no line, `unknown` or not a number is `null`, never 0.
pub fn usage_of(lines: &[String]) -> Value {
    let blank = json!({
        "domain": null, "disk_used": null, "disk_size": null, "mem_used": null,
        "mem_cap": null, "cpu_used": null, "cpu_cap": null,
    });
    let mut rows: Vec<Value> = Vec::new();
    for l in lines {
        let f: Vec<&str> = l.split(' ').collect();
        let [kind, d, a, b] = f[..] else { continue };
        if !domain_ok(d) {
            continue;
        }
        let (ka, kb, cap_none) = match kind {
            "disk" => ("disk_used", "disk_size", false),
            "mem" => ("mem_used", "mem_cap", true),
            "cpu" => ("cpu_used", "cpu_cap", true),
            _ => continue,
        };
        let r = row_for(&mut rows, d, &blank);
        r[ka] = value_of(a, false);
        r[kb] = value_of(b, cap_none);
    }
    Value::Array(rows)
}

/// `backup`: `backup <domain> <YYYY-MM-DD|none|unknown>` ⇒ `[{domain, day}]`: the day, `"none"`
/// (the host says there is none) or `null` (not read).
pub fn backup_of(lines: &[String]) -> Value {
    let mut rows = Vec::new();
    for l in lines {
        if let ["backup", d, day] = l.split(' ').collect::<Vec<_>>()[..] {
            if domain_ok(d) && !rows.iter().any(|r: &Value| r["domain"] == d) {
                let day = match day {
                    "none" => json!("none"),
                    w if day_ok(w) => json!(w),
                    _ => Value::Null,
                };
                rows.push(json!({"domain": d, "day": day}));
            }
        }
    }
    Value::Array(rows)
}

/// `plan`: `plan <bytes|none>`, `term <YYYY-MM-DD|none>`, `sites <n>` ⇒ `{disk_cap, term,
/// sites}`: `"none"` = the customer's table does not name it (the card says 方案未載明), `null` =
/// not read. Nothing else is in the plan yet (memory / CPU caps: not in the table, not sent).
pub fn plan_of(lines: &[String]) -> Value {
    let mut p = json!({"disk_cap": null, "term": null, "sites": null});
    for l in lines {
        match l.split(' ').collect::<Vec<_>>()[..] {
            ["plan", w] => p["disk_cap"] = value_of(w, true),
            ["term", "none"] => p["term"] = json!("none"),
            ["term", w] if day_ok(w) => p["term"] = json!(w),
            ["sites", w] => p["sites"] = value_of(w, false),
            _ => {}
        }
    }
    p
}

/// `site <domain>` (ebab8 23:27 F23–F25; 6770f): `site` / `disk` / `mem` / `cpu` / `ver` /
/// `backup` lines of one site ⇒ `{domain, state, disk_used, disk_size, mem_used, mem_cap,
/// cpu_used, cpu_cap, wp, php, backup, web, ssl_until}`, each read as its batch-1 action reads
/// it; a version is its text or null; `web` / `ssl_until` are this computer's look ([`web_of`]),
/// null until it is taken.
pub fn site_of(lines: &[String]) -> Value {
    let mut v = json!({
        "domain": null, "state": null, "disk_used": null, "disk_size": null, "mem_used": null,
        "mem_cap": null, "cpu_used": null, "cpu_cap": null, "wp": null, "php": null,
        "backup": null, "web": null, "ssl_until": null,
    });
    if let Some(s) = sites_of(lines).get(0) {
        v["domain"] = s["domain"].clone();
        v["state"] = s["state"].clone();
    }
    let Some(d) = v["domain"].as_str().map(str::to_owned) else {
        return v;
    };
    if let Some(u) = usage_of(lines)
        .as_array()
        .and_then(|r| r.iter().find(|r| r["domain"] == d))
    {
        for k in [
            "disk_used",
            "disk_size",
            "mem_used",
            "mem_cap",
            "cpu_used",
            "cpu_cap",
        ] {
            v[k] = u[k].clone();
        }
    }
    if let Some(b) = backup_of(lines)
        .as_array()
        .and_then(|r| r.iter().find(|r| r["domain"] == d))
    {
        v["backup"] = b["day"].clone();
    }
    for l in lines {
        if let ["ver", dd, "wp", wp, "php", php] = l.split(' ').collect::<Vec<_>>()[..] {
            if dd == d {
                let ver = |w: &str| {
                    let ok = w.len() <= 10
                        && (2..=4).contains(&w.split('.').count())
                        && w.split('.')
                            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
                    if ok {
                        json!(w)
                    } else {
                        Value::Null
                    }
                };
                v["wp"] = ver(wp);
                v["php"] = ver(php);
            }
        }
    }
    v
}

/// The arguments for one look at `https://<domain>/` from this computer (F23 / F25: what the
/// customer's visitors see, Cloudflare's edge included; 6770f 23:27): no `.curlrc`, https only,
/// no redirect followed (a 301 is the answer), 10 seconds, the body thrown away, then the status,
/// times and the certificate chain.
pub fn web_args(domain: &str, null_device: &str) -> Vec<String> {
    [
        "-q",
        "--silent",
        "--proto",
        "=https",
        "--max-redirs",
        "0",
        "--max-time",
        "10",
        "--output",
        null_device,
        "--write-out",
        "code=%{http_code} total=%{time_total} ttfb=%{time_starttransfer}\\n%{certs}",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .chain([format!("https://{domain}/")])
    .collect()
}

/// A certificate's `Expire date:` as curl prints it: `Feb 22 23:53:08 2027 GMT` (macOS) or
/// `2027-02-22 23:53:08 GMT` (Windows, measured on andywin 11-30) ⇒ `YYYY-MM-DD`.
pub fn expire_day(s: &str) -> Option<String> {
    let f: Vec<&str> = s.split_whitespace().collect();
    let day = match f[..] {
        [ymd, _, "GMT"] if day_ok(ymd) => ymd.to_owned(),
        [mon, d, _, y, "GMT"] => {
            const M: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            let m = M.iter().position(|x| *x == mon)? + 1;
            let d: u8 = d.parse().ok()?;
            format!("{y}-{m:02}-{d:02}")
        }
        _ => return None,
    };
    day_ok(&day).then_some(day)
}

/// What curl printed and its exit code ⇒ (`web {code, total_ms, ttfb_ms}`, `ssl_until`) as
/// fc7f9's card reads them (23:30): the HTTP status, or `"timeout"` when curl gave up at 10
/// seconds (its code 28) or was stopped, null when nothing came back; total and first-byte
/// milliseconds; the first (the site's own) certificate's last day. Nothing read is null, never 0.
pub fn web_of(out: &[u8], rc: Option<i32>) -> (Value, Value) {
    let text = String::from_utf8_lossy(out);
    let mut v = json!({"code": null, "total_ms": null, "ttfb_ms": null});
    let ms = |w: &str| -> Value {
        w.parse::<f64>()
            .ok()
            .filter(|x| x.is_finite() && *x > 0.0 && *x < 600.0)
            .map_or(Value::Null, |x| json!((x * 1000.0).round() as u64))
    };
    if let Some(first) = text.lines().next() {
        for w in first.split(' ') {
            match w.split_once('=') {
                Some(("code", c)) => {
                    if let Some(c) = num_of(c).filter(|c| (100..=599).contains(c)) {
                        v["code"] = json!(c);
                    }
                }
                Some(("total", t)) => v["total_ms"] = ms(t),
                Some(("ttfb", t)) => v["ttfb_ms"] = ms(t),
                _ => {}
            }
        }
    }
    if v["code"].is_null() {
        v["total_ms"] = Value::Null;
        v["ttfb_ms"] = Value::Null;
        if rc == Some(28) {
            v["code"] = json!("timeout");
        }
    }
    let ssl = text
        .lines()
        .find_map(|l| {
            let (k, rest) = l.split_once(':')?;
            k.eq_ignore_ascii_case("expire date")
                .then(|| expire_day(rest))?
        })
        .map_or(Value::Null, Value::from);
    (v, ssl)
}

/// The main domain this computer may look at for a `site` answer: the asked one, only when the
/// gate's own `site` line names exactly it (3e53b / ebab8 23:27:55: aibd GETs only a domain the
/// card's host answered for).
fn look_for(asked: Option<String>, lines: &[String]) -> Option<String> {
    asked.filter(|d| site_of(lines)["domain"].as_str() == Some(d.as_str()))
}

/// The look when curl did not end by itself (stopped at the run's limit, or never started).
fn web_stopped() -> (Value, Value) {
    (
        json!({"code": "timeout", "total_ms": null, "ttfb_ms": null}),
        Value::Null,
    )
}

/// The card's fields for one action's answer, beside its lines.
fn shaped(out: Out, lines: &[String]) -> Option<(&'static str, Value)> {
    match out {
        Out::Lines => None,
        Out::Disk => Some(("disk", disk_of(lines))),
        Out::Sites => Some(("sites", sites_of(lines))),
        Out::Usage => Some(("usage", usage_of(lines))),
        Out::Backup => Some(("backup", backup_of(lines))),
        Out::Plan => Some(("plan", plan_of(lines))),
        Out::Site => Some(("site", site_of(lines))),
    }
}

fn ct_ok(c: &str) -> bool {
    c.len() == 8
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))
}

/// The least time between two asks of one card's gate.
pub const RUN_SPACING: std::time::Duration = std::time::Duration::from_secs(1);

static LAST_ASKED: std::sync::Mutex<Vec<(String, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());

/// The card's turn to ask its gate at `now`: no ask of it in the last [`RUN_SPACING`].
fn take_turn(id: &str, now: std::time::Instant) -> bool {
    let mut last = LAST_ASKED.lock().unwrap_or_else(|e| e.into_inner());
    last.retain(|(_, t)| now.saturating_duration_since(*t) < RUN_SPACING);
    if last.iter().any(|(k, _)| k == id) {
        return false;
    }
    last.push((id.to_owned(), now));
    true
}

/// The gate command for a reading row of [`ACTIONS`] with the argument its row takes; `None`
/// for anything else (a writing row included: that is not `ez2_host_run`'s).
pub fn command(action_name: &str, ct: Option<&str>) -> Option<String> {
    command_in(ACTIONS, action_name, ct)
}

fn command_in(table: &[Action], action_name: &str, ct: Option<&str>) -> Option<String> {
    let a = table
        .iter()
        .find(|a| a.name == action_name)
        .filter(|a| !a.writes)?;
    match (a.arg, ct) {
        (Arg::None, None) => Some(a.name.to_owned()),
        (Arg::Ct, Some(c)) if ct_ok(c) => Some(format!("{} {c}", a.name)),
        (Arg::Domain, Some(d)) if domain_ok(d) => Some(format!("{} {d}", a.name)),
        _ => None,
    }
}

/// The table as the page reads it (from `ez2_host_list`).
pub fn actions_shown() -> Value {
    Value::Array(
        ACTIONS
            .iter()
            .map(|a| {
                json!({
                    "name": a.name,
                    "arg": match a.arg { Arg::None => "none", Arg::Ct => "ct", Arg::Domain => "site" },
                    "min_role": a.min_role,
                    "writes": a.writes,
                    "finger": a.finger,
                    "out": a.out.word(),
                })
            })
            .collect(),
    )
}

/// What the gate printed, kept to its own alphabet: lowercase letters, digits, ` .:_-`; at most 64
/// lines of 80.
pub fn clean(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .lines()
        .take(64)
        .map(|l| {
            l.chars()
                .filter(|c| {
                    c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || matches!(c, ' ' | '.' | ':' | '_' | '-')
                })
                .take(80)
                .collect::<String>()
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// The ssh words for one action (the receipt link's pinning, plus this card's certificate).
pub fn ssh_args(
    e: &Endpoint,
    known: &Path,
    key: &Path,
    cert: &Path,
    line: &str,
) -> Result<Vec<String>, &'static str> {
    let h = crate::trusted_hosts::TrustedHost {
        name: "ez2host".into(),
        hostname: e.addr.to_string(),
        port: e.port,
        user: USER.into(),
        hostkey: e.hostkey.clone(),
        os: "linux".into(),
    };
    let mut a = crate::trusted_hosts::ssh_args_file_key(&h, known, key, CONNECT_SECS)?;
    let at = a.iter().position(|w| w == "--").ok_or("no_destination")?;
    // the Mac data folder is under "Application Support": quoted the way IdentityFile is
    if !crate::trusted_hosts::config_path_ok(cert) {
        return Err("path_not_one_word");
    }
    let cert = crate::trusted_hosts::ssh_quoted(cert);
    a.splice(
        at..at,
        ["-o".into(), format!("CertificateFile={cert}"), "-T".into()],
    );
    a.push(line.into());
    Ok(a)
}

fn refuse(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({"code": code}))).into_response()
}

fn status_of(code: &str) -> StatusCode {
    match code {
        "store" | "keygen_failed" | "key_unsafe" | "bad_public_key" | "system_dir_unreadable" => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
        "ez2_code_known" => StatusCode::CONFLICT,
        "ez2_too_fast" => StatusCode::TOO_MANY_REQUESTS,
        "ez2_host_unknown" => StatusCode::NOT_FOUND,
        "ez2_no_endpoint" | "ez2_expired" | "ez2_refused" | "ez2_unreachable" | "ez2_timeout" => {
            StatusCode::CONFLICT
        }
        _ => StatusCode::BAD_REQUEST,
    }
}

fn this_key(data: &Path) -> Result<String, &'static str> {
    let (_, keygen) = crate::test_host_web::programs()?;
    crate::receipt_link::ensure_key_as(data, &keygen, KEY, COMMENT)
}

/// `ez2_host_key {}`: make the key once; only its fingerprint goes back.
pub async fn key(st: AppState) -> Response {
    let data = crate::registry::data_of(&st);
    match tokio::task::spawn_blocking(move || this_key(&data))
        .await
        .unwrap_or(Err("store"))
    {
        Ok(line) => match key_of(&line) {
            Some(k) => {
                let mut blob = Vec::with_capacity(51);
                for p in [&b"ssh-ed25519"[..], &k[..]] {
                    blob.extend_from_slice(&(p.len() as u32).to_be_bytes());
                    blob.extend_from_slice(p);
                }
                Json(json!({"done": true, "fingerprint": fingerprint(&blob)})).into_response()
            }
            None => refuse(StatusCode::INTERNAL_SERVER_ERROR, "bad_public_key"),
        },
        Err(why) => refuse(status_of(why), why),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddRaw {
    #[serde(rename = "type")]
    _kind: String,
    code: String,
    #[serde(default)]
    ticket: Option<String>,
}

/// What the owner's window says (owner_ok plain words read it).
pub fn window(c: &Code) -> Value {
    json!({
        "code": c.code.get(..8).unwrap_or(&c.code),
        "customer": c.customer,
        "role": c.role,
        "expires_at": c.valid_before,
        "ca_fingerprint": c.ca_fp,
    })
}

/// Everything decided before the owner is asked: the code's shape, that it is this machine's key,
/// not expired, not already here.
pub fn check(code: &str, this_public: &str, now: u64, have: &[Row]) -> Result<Code, &'static str> {
    if code.len() > 4096 {
        return Err("ez2_code_shape");
    }
    let c = read_code(code)?;
    if key_of(this_public) != Some(c.key) {
        return Err("ez2_code_not_this_machine");
    }
    if c.valid_before <= now {
        return Err("ez2_code_expired");
    }
    if have.iter().any(|r| r.code == c.code) {
        return Err("ez2_code_known");
    }
    Ok(c)
}

/// `ez2_host_add {code, ticket?}` for the built-in page `by`: 202 + ticket first, then the card.
pub async fn add(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<AddRaw>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "ez2_body");
    };
    let data = crate::registry::data_of(&st);
    let (d, text) = (data.clone(), req.code.clone());
    let checked = tokio::task::spawn_blocking(move || {
        let public = this_key(&d)?;
        check(&text, &public, now_unix(), &load(&d))
    })
    .await
    .unwrap_or(Err("store"));
    let c = match checked {
        Ok(c) => c,
        Err(why) => return refuse(status_of(why), why),
    };
    let a = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_ADD,
        resource: format!("ez2:{}:{}#{}", c.customer, c.role, &c.code[..8]),
        params: serde_json::to_vec(&window(&c)).unwrap_or_default(),
        by: by.clone(),
    };
    let Some(ticket) = req.ticket else {
        return crate::repos::asked(&a);
    };
    if !crate::owner_ok::approved_for(&ticket, &a) {
        return crate::repos::not_approved();
    }
    let row = Row {
        id: format!("z_{}", c.code),
        code: c.code.clone(),
        customer: c.customer.clone(),
        role: c.role.clone(),
        key_id: c.key_id.clone(),
        expires_at: c.valid_before,
        ca_fp: c.ca_fp.clone(),
    };
    let (d, r2, line) = (data.clone(), row.clone(), c.line.clone());
    let saved = tokio::task::spawn_blocking(move || {
        let mut rows = load(&d);
        if rows.iter().any(|x| x.code == r2.code) {
            return Err("ez2_code_known");
        }
        std::fs::create_dir_all(dir(&d)).map_err(|_| "store")?;
        std::fs::write(cert_file(&d, &r2.id), format!("{line}\n")).map_err(|_| "store")?;
        rows.push(r2);
        save(&d, &rows)
    })
    .await
    .unwrap_or(Err("store"));
    if let Err(why) = saved {
        return refuse(status_of(why), why);
    }
    crate::seats::side_event(
        &st,
        "host",
        "host.ez2_added",
        json!({"id": row.id, "code": &row.code[..8], "customer": row.customer, "role": row.role, "by": by}),
    )
    .await;
    let ep = endpoint_of(&data).is_some();
    Json(json!({"done": true, "host": shown(&row, now_unix(), ep)})).into_response()
}

/// `ez2_host_list {}`.
pub async fn list(st: AppState) -> Response {
    let data = crate::registry::data_of(&st);
    let (rows, ep) =
        tokio::task::spawn_blocking(move || (load(&data), endpoint_of(&data).is_some()))
            .await
            .unwrap_or_default();
    let now = now_unix();
    let hosts: Vec<Value> = rows.iter().map(|r| shown(r, now, ep)).collect();
    Json(json!({"hosts": hosts, "actions": actions_shown()})).into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunRaw {
    #[serde(rename = "type")]
    _kind: String,
    id: String,
    action: String,
    #[serde(default)]
    ct: Option<String>,
    /// a main domain (fc7f9 23:30: `{id, action: 'site', site: <domain>}`)
    #[serde(default)]
    site: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdRaw {
    #[serde(rename = "type")]
    _kind: String,
    id: String,
}

/// Run one prepared ssh and read at most [`MAX_ANSWER`], stopped at [`RUN_SECS`]: what it
/// printed and its exit code (`None` = not started, or stopped at the limit).
fn say(ssh: &Path, args: &[String]) -> Option<(Vec<u8>, Option<i32>)> {
    let mut c = Command::new(ssh);
    crate::hosts::child_env(&mut c);
    let mut child = c
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let reader = std::thread::Builder::new()
        .name("aibd-ez2-host".into())
        .spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.take(MAX_ANSWER).read_to_end(&mut bytes);
            bytes
        })
        .ok()?;
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(RUN_SECS);
    let op = crate::timers::EZ2_HOST_WAIT.begin(Some(limit));
    let mut ended = None;
    loop {
        match child.try_wait() {
            Ok(Some(st)) => {
                ended = Some(st.code());
                break;
            }
            Err(_) => {
                ended = Some(None);
                break;
            }
            Ok(None) => {}
        }
        if !op.tick() {
            break;
        }
    }
    if ended.is_none() {
        let _ = child.kill();
    }
    let _ = child.wait();
    let bytes = reader.join().unwrap_or_default();
    ended.map(|rc| (bytes, rc))
}

/// A local port nobody listens on, for the test that runs the real ssh to it.
#[cfg(test)]
const REFUSED_PORT: u16 = 1;

/// `ez2_host_run {id, action, ct?}`: read-only, no fingerprint.
pub async fn run(st: AppState, body: Value) -> Response {
    let Ok(req) = serde_json::from_value::<RunRaw>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "ez2_body");
    };
    // one argument at most: a container code or a main domain, whichever the row takes
    let arg = match (req.ct.as_deref(), req.site.as_deref()) {
        (Some(_), Some(_)) => return refuse(StatusCode::BAD_REQUEST, "ez2_action"),
        (c, d) => c.or(d),
    };
    let Some(line) = command(&req.action, arg) else {
        return refuse(StatusCode::BAD_REQUEST, "ez2_action");
    };
    let look_at = (req.action == "site").then(|| req.site.clone()).flatten();
    let out = ACTIONS
        .iter()
        .find(|a| a.name == req.action)
        .map_or(Out::Lines, |a| a.out);
    let data = crate::registry::data_of(&st);
    type Look = Option<(Value, Value)>;
    let done = tokio::task::spawn_blocking(move || -> Result<(Vec<String>, Look), &'static str> {
        let row = load(&data)
            .into_iter()
            .find(|r| r.id == req.id)
            .ok_or("ez2_host_unknown")?;
        if row.expires_at <= now_unix() {
            return Err("ez2_expired");
        }
        let e = endpoint_of(&data).ok_or("ez2_no_endpoint")?;
        let (ssh, _) = crate::test_host_web::programs()?;
        let trusted = data.join(crate::trusted_hosts::DIR);
        let known = trusted.join(KNOWN);
        std::fs::write(&known, format!("ez2host {}\n", e.hostkey)).map_err(|_| "store")?;
        let args = ssh_args(
            &e,
            &known,
            &trusted.join(KEY),
            &cert_file(&data, &row.id),
            &line,
        )?;
        // 3e53b REVIEW-ctlread 6: a gate is asked at most once a second per card, from the page
        // or the start-up token alike, so its audit is not washed out
        if !take_turn(&row.id, std::time::Instant::now()) {
            return Err("ez2_too_fast");
        }
        let (out, _rc) = say(&ssh, &args).ok_or("ez2_timeout")?;
        let lines = clean(&out);
        if lines.is_empty() {
            Err("ez2_unreachable")
        } else if lines.iter().any(|l| l == "gate_refused") {
            Err("ez2_refused")
        } else {
            // F23 / F25: the site as its visitors reach it, only for the main domain the gate
            // itself answered for (ebab8 23:27:55 / 3e53b: never a name only the page sent)
            let web = look_for(look_at, &lines).map(|d| {
                let (curl, null_device) = crate::platform::system_curl();
                say(&curl, &web_args(&d, null_device))
                    .map_or_else(web_stopped, |(o, rc)| web_of(&o, rc))
            });
            Ok((lines, web))
        }
    })
    .await
    .unwrap_or(Err("store"));
    match done {
        Ok((lines, web)) => {
            let fields = shaped(out, &lines);
            let mut v = json!({"done": true, "lines": lines});
            if let Some((k, f)) = fields {
                v[k] = f;
            }
            if let Some((w, ssl)) = web {
                v["site"]["web"] = w;
                v["site"]["ssl_until"] = ssl;
            }
            Json(v).into_response()
        }
        Err(why) => refuse(status_of(why), why),
    }
}

/// The gate's `disk` answer (`<code> <used> <size>` per container, `<code> unknown` when it
/// could not read one) for the card's 「已用 / 方案上限」: each container and the used total.
/// `cap` (the plan's shared limit, 將能 320 GB for three) is not in the gate's answer yet ⇒
/// `null`, and the card says so; `size` is each container's own disk, never the plan's.
/// A line of another shape is left out of the numbers (the raw lines still go to the page).
pub fn disk_of(lines: &[String]) -> Value {
    let mut per = Vec::new();
    let mut used_total: u64 = 0;
    let mut unknown = 0usize;
    for l in lines {
        let f: Vec<&str> = l.split(' ').collect();
        match f.as_slice() {
            [code, used, size] => match (used.parse::<u64>(), size.parse::<u64>()) {
                (Ok(u), Ok(z)) => {
                    used_total = used_total.saturating_add(u);
                    per.push(json!({"code": code, "used": u, "size": z}));
                }
                _ => unknown += 1,
            },
            [code, "unknown"] => {
                unknown += 1;
                per.push(json!({"code": code, "used": null, "size": null}));
            }
            _ => {}
        }
    }
    json!({"used": used_total, "per": per, "unknown": unknown, "cap": null})
}

/// `ez2_host_remove {id}`: this machine's copy only; the host's own revocation is the sheet's.
pub async fn remove(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<IdRaw>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "ez2_body");
    };
    let data = crate::registry::data_of(&st);
    let id = req.id.clone();
    let gone = tokio::task::spawn_blocking(move || {
        let mut rows = load(&data);
        let before = rows.len();
        rows.retain(|r| r.id != id);
        if rows.len() == before {
            return Err("ez2_host_unknown");
        }
        let _ = std::fs::remove_file(cert_file(&data, &id));
        save(&data, &rows)
    })
    .await
    .unwrap_or(Err("store"));
    if let Err(why) = gone {
        return refuse(status_of(why), why);
    }
    crate::seats::side_event(
        &st,
        "host",
        "host.ez2_removed",
        json!({"id": req.id, "by": by}),
    )
    .await;
    Json(json!({"done": true})).into_response()
}

/// Not the built-in page in this pairing.
pub fn refuse_page_only() -> Response {
    refuse(StatusCode::FORBIDDEN, "page_only")
}

/// `YYYY-MM-DD HH:MM` (UTC) of a Unix time, for the owner's window.
pub fn date_of(t: u64) -> String {
    let (days, rest) = (t / 86_400, t % 86_400);
    // civil from days (Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A certificate `ez2-testcode` signed (c2f0b 11-30 15:02, NARROW-ez2testcode): its key is a
    /// throwaway one; the CA is gone. 7 days from 14:57:08 UTC+8.
    const CERT: &str = "ssh-ed25519-cert-v01@openssh.com AAAAIHNzaC1lZDI1NTE5LWNlcnQtdjAxQG9wZW5zc2guY29tAAAAIEW+6EWG9UwYYroRGrP0m9HcBU/yl1u1/hD2JHdytqezAAAAIEV+PisvFnustWmiXZdV2zd9U7vif8Mg1v6xiTNaOQWZAAAAAAAAAAEAAAABAAAAGmV6MnMtYTc2MWIxZjJlOGY3MDgyYS10ZXN0AAAAEwAAAA9lejI6c29uYXI6b3duZXIAAAAAaw0eRAAAAABrFlnwAAAAAAAAAAAAAAAAAAAAMwAAAAtzc2gtZWQyNTUxOQAAACDwMaaHryo2mSLN6p8guH2g6saAjABP9rcO5gfG6Kty7AAAAFMAAAALc3NoLWVkMjU1MTkAAABAeEo/9iYoULfTYm1rXZJa3nJeEwnfcvGtt1d6ZfmKR/pcfS0NzmAJb3JYUw5cxxJzOZt/9NdIjIFijWAJl1ccAw== ez2-test-7d";
    const MINE: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEV+PisvFnustWmiXZdV2zd9U7vif8Mg1v6xiTNaOQWZ aib-ez2host";
    /// `ssh-keygen -L` printed it: CA, from, to
    const CA: &str = "SHA256:v3oVkJa5zNWqDIvY6IJucwMU4Aeccdd5oQ2yGcf2xkQ";
    const FROM: u64 = 1_796_021_828; // 2026-11-30 14:57:08 +08
    const TO: u64 = 1_796_626_928; // 2026-12-07 15:02:08 +08

    fn put(o: &mut Vec<u8>, b: &[u8]) {
        o.extend_from_slice(&(b.len() as u32).to_be_bytes());
        o.extend_from_slice(b);
    }

    /// A certificate laid out field by field, to change one field at a time.
    /// CERT with its signature 20 bytes short but every length still consistent.
    fn cut_signature() -> String {
        let mut b = b64().decode(CERT.split(' ').nth(1).unwrap()).unwrap();
        let n = b.len();
        b.truncate(n - 20);
        // signature string: 4-byte length at n-87; inner sig string length at n-87+4+4+11
        let at = n - 87;
        b[at..at + 4].copy_from_slice(&(83u32 - 20).to_be_bytes());
        b[at + 19..at + 23].copy_from_slice(&(64u32 - 20).to_be_bytes());
        format!("ssh-ed25519-cert-v01@openssh.com {}", b64().encode(b))
    }

    fn blob(kind: u32, id: &str, principals: &[&str], tail: &[u8]) -> String {
        let mut c = Vec::new();
        put(&mut c, b"ssh-ed25519-cert-v01@openssh.com");
        put(&mut c, &[1u8; 32]);
        put(&mut c, &key_of(MINE).unwrap());
        c.extend_from_slice(&7u64.to_be_bytes());
        c.extend_from_slice(&kind.to_be_bytes());
        put(&mut c, id.as_bytes());
        let mut p = Vec::new();
        for n in principals {
            put(&mut p, n.as_bytes());
        }
        put(&mut c, &p);
        c.extend_from_slice(&FROM.to_be_bytes());
        c.extend_from_slice(&TO.to_be_bytes());
        for _ in 0..3 {
            put(&mut c, b"");
        }
        put(
            &mut c,
            b"\0\0\0\x0bssh-ed25519\0\0\0\x20aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        );
        let mut sig = Vec::new();
        put(&mut sig, b"ssh-ed25519");
        put(&mut sig, &[2u8; 64]);
        put(&mut c, &sig);
        c.extend_from_slice(tail);
        format!("ssh-ed25519-cert-v01@openssh.com {}", b64().encode(c))
    }

    #[test]
    fn a_test_code_is_read_from_the_certificate_itself() {
        let c = read_code(CERT).unwrap();
        assert_eq!(
            (
                c.code.as_str(),
                c.customer.as_str(),
                c.role.as_str(),
                c.ca_fp.as_str()
            ),
            ("a761b1f2e8f7082a", "sonar", "owner", CA),
            "reason: certificate_words"
        );
        assert_eq!(
            (c.valid_after, c.valid_before),
            (FROM, TO),
            "reason: validity"
        );
        assert_eq!(Some(c.key), key_of(MINE));
        assert!(!c.line.contains("ez2-test-7d"), "reason: comment_not_kept");
        let good = blob(1, "ez2s-0123456789abcdef-t", &["ez2:jiangneng:owner"], b"");
        assert!(read_code(&good).is_ok());
        assert!(read_code(&format!("  {good}  \n")).is_ok());
        // a comment that looks like base64 is still a comment
        assert!(
            read_code(&format!("{good} ez2test")).is_ok(),
            "reason: base64_like_comment"
        );
        // folded and grouped when pasted: the same code
        let folded: String = CERT
            .split(' ')
            .nth(1)
            .unwrap()
            .as_bytes()
            .chunks(70)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join("\n  ");
        let again = read_code(&format!(
            "ssh-ed25519-cert-v01@openssh.com\n{folded}\n ez2-test-7d\n"
        ))
        .unwrap();
        assert_eq!(again, read_code(CERT).unwrap(), "reason: folded_code");
        // the type word broken by the fold is joined back; joined to something else it is not
        let b64 = CERT.split(' ').nth(1).unwrap();
        for split in [
            format!("ssh-ed25519-cert-v01@\nopenssh.com {b64} ez2-test-7d"),
            format!("ssh-ed25519-\n cert-v01@open\nssh.com\n{folded}"),
        ] {
            assert_eq!(
                read_code(&split),
                read_code(CERT),
                "reason: broken_type_not_joined {split:?}"
            );
        }
        for bad in [
            format!("ssh-ed25519-cert-v01@ openssh.comX {b64}"),
            format!("ssh-ed25519-cert-v01@openssh.co {b64}"),
            format!("ssh-ed25519 -cert-v01@openssh.com{b64}"),
            "ssh-ed25519-cert-v01@".to_owned(),
        ] {
            assert_eq!(
                read_code(&bad),
                Err("ez2_code_shape"),
                "reason: joined_to_something_else {bad:?}"
            );
        }
        for (bad, code) in [
            (
                blob(2, "ez2s-0123456789abcdef-t", &["ez2:jiangneng:owner"], b""),
                "ez2_code_shape",
            ),
            (
                blob(1, "ez2s-0123456789abcdef-t", &["ez2:jiangneng:owner"], b"x"),
                "ez2_code_shape",
            ),
            (
                blob(
                    1,
                    "ez2s-0123456789abcdef-t",
                    &["ez2:jiangneng:owner", "ez2:x:owner"],
                    b"",
                ),
                "ez2_code_principal",
            ),
            (
                blob(1, "ez2s-0123456789abcdef-t", &["ez2:jiangneng:root"], b""),
                "ez2_code_principal",
            ),
            (
                blob(1, "ez2s-0123456789abcdef-t", &["root"], b""),
                "ez2_code_principal",
            ),
            (
                blob(1, "ez2s-0123456789abcdef-t", &[], b""),
                "ez2_code_principal",
            ),
            (
                blob(1, "u1-test", &["ez2:jiangneng:owner"], b""),
                "ez2_code_key_id",
            ),
            (
                blob(1, "ez2s-0123456789ABCDEF-t", &["ez2:jiangneng:owner"], b""),
                "ez2_code_key_id",
            ),
            (format!("{good}\n{good}"), "ez2_code_shape"),
            (MINE.to_owned(), "ez2_code_shape"),
            (format!("{CERT} more words"), "ez2_code_shape"),
            (CERT.replace("AAAAIHNz", "AAAA!HNz"), "ez2_code_shape"),
            (CERT[..CERT.len() - 60].to_owned(), "ez2_code_shape"),
            (String::new(), "ez2_code_shape"),
            (cut_signature(), "ez2_code_shape"),
        ] {
            assert_eq!(
                read_code(&bad).err(),
                Some(code),
                "reason: {code} {}",
                &bad[..bad.len().min(40)]
            );
        }
    }

    #[test]
    fn only_this_machines_unexpired_new_code_is_taken() {
        assert!(check(CERT, MINE, FROM + 10, &[]).is_ok());
        let other = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3 aib-ez2host";
        assert_eq!(
            check(CERT, other, FROM, &[]).err(),
            Some("ez2_code_not_this_machine")
        );
        assert_eq!(
            check(CERT, MINE, TO, &[]).err(),
            Some("ez2_code_expired"),
            "reason: expired"
        );
        let had = Row {
            id: "z_a761b1f2e8f7082a".into(),
            code: "a761b1f2e8f7082a".into(),
            customer: "sonar".into(),
            role: "owner".into(),
            key_id: "k".into(),
            expires_at: TO,
            ca_fp: CA.into(),
        };
        assert_eq!(
            check(CERT, MINE, FROM, &[had]).err(),
            Some("ez2_code_known")
        );
        assert_eq!(
            check(&"A".repeat(5000), MINE, FROM, &[]).err(),
            Some("ez2_code_shape")
        );
    }

    #[test]
    fn the_card_carries_no_address_account_or_host_key() {
        let r = Row {
            id: "z_a761b1f2e8f7082a".into(),
            code: "a761b1f2e8f7082a".into(),
            customer: "jiangneng".into(),
            role: "owner".into(),
            key_id: "ez2s-a761b1f2e8f7082a-test".into(),
            expires_at: TO,
            ca_fp: CA.into(),
        };
        let v = shown(&r, FROM, true);
        let keys: Vec<&String> = v.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "code",
                "customer",
                "expires_at",
                "id",
                "kind",
                "role",
                "state"
            ],
            "reason: card_fields"
        );
        assert_eq!(
            (v["code"].as_str(), v["kind"].as_str(), v["state"].as_str()),
            (Some("a761b1f2"), Some("ez2"), Some("ok"))
        );
        assert_eq!(shown(&r, TO, true)["state"], "expired");
        assert_eq!(shown(&r, FROM, false)["state"], "no_endpoint");
        let w = window(&read_code(CERT).unwrap());
        assert!(
            !w.to_string().contains("AAAA"),
            "reason: window_has_no_certificate_text"
        );
    }

    /// Windows too (90856 15:48, 3e53b REVIEW-ez2stack-card M1): the system ssh started the way
    /// the card starts it really runs: `-V` answers, and a run to a port nobody listens on ends
    /// with ssh's own 255 and no output, never a silent start with nothing.
    #[test]
    fn the_system_ssh_runs_in_the_childs_environment() {
        let ssh = crate::host_ssh::system_ssh().expect("reason: no_system_ssh");
        let mut c = Command::new(&ssh);
        crate::hosts::child_env(&mut c);
        let v = c
            .arg("-V")
            .stdin(Stdio::null())
            .output()
            .expect("reason: ssh_not_started");
        assert!(
            String::from_utf8_lossy(&v.stderr).contains("OpenSSH"),
            "reason: ssh_silent {v:?}"
        );
        // port 1 (tcpmux): below 1024, so no test or user process takes it; a port bound
        // and let go could be taken by another process before ssh dials it (3e53b
        // REVIEW-ez2stack-card, the small note)
        let port = REFUSED_PORT;
        let d = tempfile::tempdir().unwrap();
        let known = d.path().join("known_hosts");
        std::fs::write(&known, "").unwrap();
        let e = Endpoint {
            addr: "127.0.0.1".parse().unwrap(),
            port,
            hostkey:
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3"
                    .into(),
        };
        let args = ssh_args(
            &e,
            &known,
            &d.path().join("key"),
            &d.path().join("key-cert.pub"),
            "status",
        )
        .unwrap();
        let (out, rc) = say(&ssh, &args).expect("reason: ssh_stopped_at_limit");
        assert_eq!(
            (clean(&out), rc),
            (vec![], Some(255)),
            "reason: unreachable_not_ssh"
        );
    }

    #[test]
    fn the_host_comes_only_from_the_sheets_endpoint_file() {
        let hk = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3";
        let good = format!("addr 100.64.0.9\nport 22022\nhostkey {hk} root@x\n");
        let e = read_endpoint(&good).unwrap();
        assert_eq!(
            (e.addr.to_string(), e.port, e.hostkey.as_str()),
            ("100.64.0.9".into(), 22022, hk)
        );
        for bad in [
            format!("addr host.example\nport 22022\nhostkey {hk}\n"),
            format!("addr 100.64.0.9\nport 0\nhostkey {hk}\n"),
            format!("addr 100.64.0.9\nhostkey {hk}\n"),
            "addr 100.64.0.9\nport 22022\nhostkey ssh-rsa AAAA\n".to_owned(),
            format!("addr 100.64.0.9\naddr 100.64.0.8\nport 22022\nhostkey {hk}\n"),
            format!("addr 100.64.0.9\nport 22022\nhostkey {hk}\nuser root\n"),
            format!("addr 100.64.0.9\nport 22022\nhostkey {hk}\nproxycommand x\n"),
        ] {
            assert_eq!(read_endpoint(&bad), None, "reason: {bad}");
        }
        // absolute on this platform, with the space the Mac data folder has (Application Support)
        let k = if cfg!(windows) {
            std::path::PathBuf::from(r"C:\Users\a\App Data\k")
        } else {
            std::path::PathBuf::from("/Users/a/Application Support/k")
        };
        let args = ssh_args(
            &e,
            &k.join("known"),
            &k.join("key"),
            &k.join("z_1-cert.pub"),
            "status",
        )
        .unwrap();
        let at = |w: &str| args.iter().position(|a| a == w);
        let want = format!("CertificateFile=\"{}\"", k.join("z_1-cert.pub").display());
        let cert = at(&want).expect("reason: certificate_option");
        assert!(
            cert < at("--").unwrap(),
            "reason: option_before_destination"
        );
        for o in [
            "HostName=100.64.0.9",
            "Port=22022",
            "User=ez2host",
            "StrictHostKeyChecking=yes",
            "ForwardAgent=no",
            "ClearAllForwardings=yes",
        ] {
            assert!(at(o).is_some(), "reason: {o}");
        }
        assert!(
            args.iter()
                .any(|a| a.starts_with("IdentityFile=")
                    && a.contains(&*k.join("key").to_string_lossy())),
            "reason: identity_file"
        );
        assert_eq!(args.last().map(String::as_str), Some("status"));
        for bad in ["a\"b", "relative-cert.pub"] {
            let c = if bad.starts_with('r') {
                std::path::PathBuf::from(bad)
            } else {
                k.join(bad)
            };
            assert!(
                ssh_args(&e, &k.join("known"), &k.join("key"), &c, "status").is_err(),
                "reason: cert_path_{bad}"
            );
        }
    }

    #[test]
    fn the_card_actions_are_one_table_the_page_reads() {
        let names: Vec<&str> = ACTIONS.iter().map(|a| a.name).collect();
        assert_eq!(
            names,
            [
                "status",
                "disk",
                "ct-status",
                "sites",
                "usage",
                "backup",
                "plan",
                "site"
            ],
            "reason: table_changed"
        );
        for a in ACTIONS {
            assert!(!a.writes, "reason: batch0_writes {}", a.name);
            assert!(
                !a.writes || a.finger,
                "reason: write_without_finger {}",
                a.name
            );
            assert!(
                ROLES.contains(&a.min_role),
                "reason: role_unknown {}",
                a.name
            );
            assert!(
                a.name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
                "reason: name_shape {}",
                a.name
            );
            assert_eq!(
                ACTIONS.iter().filter(|b| b.name == a.name).count(),
                1,
                "reason: name_twice {}",
                a.name
            );
        }
        let shown = actions_shown();
        let shown = shown.as_array().expect("array");
        assert_eq!(shown.len(), ACTIONS.len(), "reason: page_table_short");
        assert_eq!(shown[2]["name"], "ct-status");
        assert_eq!(shown[2]["arg"], "ct", "reason: page_arg_lost");
        // fc7f9 04:24: the page sends `site` only when the row's arg word is `site` (the request
        // field's name, as `ct` is)
        let site = shown
            .iter()
            .find(|r| r["name"] == "site")
            .expect("site row");
        assert_eq!(site["arg"], "site", "reason: page_site_arg");
        assert_eq!(shown[0]["writes"], false);
        assert_eq!(shown[0]["min_role"], "viewer");
    }

    fn ls(text: &str) -> Vec<String> {
        clean(text.as_bytes())
    }

    /// F2 (DECISION-council-ez2scope §3; 6770f shapes §2): the gate's `site` lines become the
    /// card's rows; a state not running / stopped is `unknown`; a line naming no domain of the
    /// gate's shape, or a domain twice, is left out.
    #[test]
    fn the_sites_lines_become_domain_and_state_rows() {
        let v = sites_of(&ls(
            "site blog.example.com stopped\nsite shop.example.com running\nsite odd.example.com starting\n\
             site shop.example.com stopped\nsite localhost running\nsite abcd2345 running\nsite x.example.com\n",
        ));
        assert_eq!(
            v,
            json!([
                {"domain": "blog.example.com", "state": "stopped"},
                {"domain": "shop.example.com", "state": "running"},
                {"domain": "odd.example.com", "state": "unknown"},
            ]),
            "reason: sites_rows"
        );
        // the gate's longest domain is 47: one more is not a domain it sends
        let d47 = format!("{}.example.com", "a".repeat(35));
        let v = sites_of(&ls(&format!("site {d47} running\nsite a{d47} running\n")));
        assert_eq!(
            v.as_array().map(Vec::len),
            Some(1),
            "reason: domain_over_47 {v}"
        );
    }

    /// F3: three gate lines a site become one row; `unknown` or no line is null, never 0; a cap
    /// of `none` (no limit) stays "none"; a used of `none` is not a number ⇒ null.
    #[test]
    fn the_usage_lines_become_one_row_a_site_with_null_for_unread() {
        let v = usage_of(&ls(
            "disk shop.example.com 101000 8000000\nmem shop.example.com 1010 4000000\ncpu shop.example.com 250 none\n\
             disk blog.example.com unknown unknown\nmem blog.example.com none none\n\
             cpu localhost 1 2\nnet shop.example.com 1 2\n",
        ));
        assert_eq!(
            v,
            json!([
                {"domain": "shop.example.com", "disk_used": 101000, "disk_size": 8000000,
                 "mem_used": 1010, "mem_cap": 4000000, "cpu_used": 250, "cpu_cap": "none"},
                {"domain": "blog.example.com", "disk_used": null, "disk_size": null,
                 "mem_used": null, "mem_cap": "none", "cpu_used": null, "cpu_cap": null},
            ]),
            "reason: usage_rows"
        );
        // a disk size of none is not a number and not "no limit"
        let v = usage_of(&ls("disk shop.example.com 1 none\n"));
        assert_eq!(v[0]["disk_size"], Value::Null, "reason: disk_none");
    }

    /// F6a: the day, "none" (the host says there is none) or null (not read / not a day).
    #[test]
    fn the_backup_lines_become_a_day_none_or_null() {
        let v = backup_of(&ls(
            "backup shop.example.com 2026-11-29\nbackup blog.example.com none\n\
             backup a.example.com unknown\nbackup b.example.com 2026-13-01\nbackup c.example.com 29-11-2026\n",
        ));
        assert_eq!(
            v,
            json!([
                {"domain": "shop.example.com", "day": "2026-11-29"},
                {"domain": "blog.example.com", "day": "none"},
                {"domain": "a.example.com", "day": null},
                {"domain": "b.example.com", "day": null},
                {"domain": "c.example.com", "day": null},
            ]),
            "reason: backup_rows"
        );
    }

    /// Andy 11-30 23:0x (the plan tab) / 90856's four cases: both named, the cap missing, the term
    /// missing, both missing; a bad value or no line is null (not read), never a guess.
    #[test]
    fn the_plan_lines_say_named_not_named_or_not_read() {
        let cases = [
            (
                "plan 320000000000\nterm 2028-11-11\nsites 3\n",
                json!({"disk_cap": 320000000000u64, "term": "2028-11-11", "sites": 3}),
            ),
            (
                "plan none\nterm 2028-11-11\nsites 3\n",
                json!({"disk_cap": "none", "term": "2028-11-11", "sites": 3}),
            ),
            (
                "plan 320000000000\nterm none\nsites 3\n",
                json!({"disk_cap": 320000000000u64, "term": "none", "sites": 3}),
            ),
            (
                "plan none\nterm none\nsites 0\n",
                json!({"disk_cap": "none", "term": "none", "sites": 0}),
            ),
            (
                "plan 1e3\nterm 2028-1-1\nsites none\n",
                json!({"disk_cap": null, "term": null, "sites": null}),
            ),
            ("", json!({"disk_cap": null, "term": null, "sites": null})),
        ];
        for (text, want) in cases {
            assert_eq!(plan_of(&ls(text)), want, "reason: plan {text:?}");
        }
    }

    /// Each batch-1 row's answer carries its card field beside the lines; the batch-0 rows only
    /// their lines.
    #[test]
    fn each_row_names_the_field_its_answer_is_shaped_into() {
        let l = ls("plan none\n");
        for (name, key) in [
            ("sites", Some("sites")),
            ("usage", Some("usage")),
            ("backup", Some("backup")),
            ("plan", Some("plan")),
            ("site", Some("site")),
            ("status", None),
            ("disk", Some("disk")),
            ("ct-status", None),
        ] {
            let a = ACTIONS.iter().find(|a| a.name == name).expect("row");
            assert_eq!(
                shaped(a.out, &l).map(|(k, _)| k),
                key,
                "reason: field {name}"
            );
            assert_eq!(command(name, None).is_some(), a.arg == Arg::None, "{name}");
        }
        // and the field is that action's own reading of the lines
        let l = ls("site shop.example.com running\ndisk shop.example.com 1 2\nbackup shop.example.com none\nplan none\n");
        for (out, want) in [
            (Out::Sites, sites_of(&l)),
            (Out::Usage, usage_of(&l)),
            (Out::Backup, backup_of(&l)),
            (Out::Plan, plan_of(&l)),
            (Out::Disk, disk_of(&l)),
        ] {
            assert_eq!(
                shaped(out, &l).map(|(_, v)| v),
                Some(want),
                "reason: field_value {out:?}"
            );
        }
        let shown = actions_shown();
        assert_eq!(shown[6]["out"], "plan", "reason: page_out_word");
        // 83cb183212: the card's disk total stays on the disk answer
        assert_eq!(shown[1]["out"], "disk", "reason: page_disk_word");
    }

    /// F23–F25 (ebab8 23:27): `site <domain>` takes one main domain of the gate's shape; the
    /// gate's lines of that one site become one card row.
    #[test]
    fn the_site_lines_become_one_row() {
        assert_eq!(
            command("site", Some("shop.example.com")).as_deref(),
            Some("site shop.example.com"),
            "reason: site_command"
        );
        let v = site_of(&ls(
            "site shop.example.com running\ndisk shop.example.com 101000 8000000\n\
             mem shop.example.com 1010 none\ncpu shop.example.com unknown unknown\n\
             ver shop.example.com wp 6.8.3 php unknown\nbackup shop.example.com 2026-11-29\n",
        ));
        assert_eq!(
            v,
            json!({"domain": "shop.example.com", "state": "running", "disk_used": 101000,
                   "disk_size": 8000000, "mem_used": 1010, "mem_cap": "none", "cpu_used": null,
                   "cpu_cap": null, "wp": "6.8.3", "php": null, "backup": "2026-11-29",
                   "web": null, "ssl_until": null}),
            "reason: site_row"
        );
        // 3e53b / ebab8 23:27:55: the look is only at the domain the gate's site line names
        let one = ls("site shop.example.com running\n");
        let d = |s: &str| Some(s.to_owned());
        assert_eq!(look_for(d("shop.example.com"), &one), d("shop.example.com"));
        for asked in ["blog.example.com", "shop.example.com.", "evil.test"] {
            assert_eq!(look_for(d(asked), &one), None, "reason: look_other {asked}");
        }
        assert_eq!(look_for(d("shop.example.com"), &ls("gate_refused\n")), None);
        assert_eq!(look_for(None, &one), None);
        // L1: an address's shape is never a site row
        assert_eq!(
            sites_of(&ls("site 10.0.3.5 running\n")),
            json!([]),
            "reason: ip_shape"
        );
        let v = site_of(&ls("ver shop.example.com wp 6.8.3 php 8.3\n"));
        assert_eq!(v["domain"], Value::Null, "reason: no_site_line_no_row");
        assert_eq!(v["wp"], Value::Null);
        let v = site_of(&ls(
            "site shop.example.com running\nver shop.example.com wp 6..3 php 99999999999\n",
        ));
        assert_eq!(
            (v["wp"].clone(), v["php"].clone()),
            (Value::Null, Value::Null),
            "reason: bad_versions"
        );
    }

    /// F23 / F25: curl's output on this Mac (SecureTransport) and on andywin (Schannel), as
    /// measured 11-30; a timeout and no answer are null / timeout, never 0.
    #[test]
    fn the_web_look_reads_status_times_and_the_sites_certificate() {
        let mac = "code=200 total=0.061113 ttfb=0.060924\nSubject:CN = example.com\nStart date:Nov 24 23:48:34 2026 GMT\nExpire date:Feb 22 23:53:08 2027 GMT\nSubject:C = US, O = SSL Corporation\nExpire date:May 27 19:49:44 2035 GMT\n";
        assert_eq!(
            web_of(mac.as_bytes(), Some(0)),
            (
                json!({"code": 200, "total_ms": 61, "ttfb_ms": 61}),
                json!("2027-02-22")
            ),
            "reason: web_mac"
        );
        let win = "code=301 total=0.482039 ttfb=0.481916\nSubject:CN=example.com\nStart Date:2026-11-24 23:48:34 GMT\nExpire Date:2027-02-22 23:53:08 GMT\nSubject:C=US\nExpire Date:2035-05-27 19:49:44 GMT\n";
        assert_eq!(
            web_of(win.as_bytes(), Some(0)),
            (
                json!({"code": 301, "total_ms": 482, "ttfb_ms": 482}),
                json!("2027-02-22")
            ),
            "reason: web_windows"
        );
        assert_eq!(
            web_of(b"code=000 total=10.001 ttfb=0.000000\n", Some(28)),
            (
                json!({"code": "timeout", "total_ms": null, "ttfb_ms": null}),
                Value::Null
            ),
            "reason: web_timeout"
        );
        assert_eq!(
            web_of(b"", None).0["code"],
            Value::Null,
            "reason: no_answer"
        );
        assert_eq!(
            web_of(b"code=000 total=0.01 ttfb=0\n", Some(6)).0["code"],
            Value::Null,
            "reason: no_answer_not_timeout"
        );
        assert_eq!(web_stopped().0["code"], json!("timeout"), "reason: stopped");
        assert_eq!(
            expire_day("Feb 29 1:00:00 2027 GMT"),
            None,
            "reason: not_leap"
        );
        assert_eq!(
            expire_day("Feb 29 1:00:00 2028 GMT").as_deref(),
            Some("2028-02-29"),
            "reason: leap"
        );
        assert_eq!(expire_day("2026-11-31 00:00:00 GMT"), None, "reason: nov31");
        assert_eq!(expire_day("Feb 30 1:00:00 2027 GMT"), None);
        assert_eq!(expire_day("2027-13-01 00:00:00 GMT"), None);
        assert_eq!(
            expire_day("Dec  1 00:00:00 2027 GMT").as_deref(),
            Some("2027-12-01")
        );
        let a = web_args("shop.example.com", "/dev/null");
        assert_eq!(
            a.last().map(String::as_str),
            Some("https://shop.example.com/")
        );
        for must in ["-q", "=https", "--max-redirs", "--max-time"] {
            assert!(
                a.iter().any(|w| w == must),
                "reason: web_arg_missing {must}"
            );
        }
    }

    #[test]
    fn a_cards_gate_is_asked_at_most_once_a_second() {
        let t = std::time::Instant::now();
        assert!(take_turn("z_spacing_a", t));
        assert!(!take_turn("z_spacing_a", t), "reason: twice_in_a_second");
        assert!(take_turn("z_spacing_b", t), "reason: other_card_held");
        assert!(
            take_turn("z_spacing_a", t + RUN_SPACING),
            "reason: never_again"
        );
    }

    #[test]
    fn a_writing_row_is_never_answered_by_run() {
        let table = [
            Action {
                name: "cache-clear",
                arg: Arg::None,
                min_role: "editor",
                writes: true,
                finger: true,
                out: Out::Lines,
            },
            Action {
                name: "sites",
                arg: Arg::None,
                min_role: "viewer",
                writes: false,
                finger: false,
                out: Out::Lines,
            },
        ];
        assert_eq!(
            command_in(&table, "cache-clear", None),
            None,
            "reason: write_run"
        );
        assert_eq!(command_in(&table, "sites", None).as_deref(), Some("sites"));
        assert_eq!(
            command_in(&table, "sites", Some("qrst6723")),
            None,
            "reason: arg_taken"
        );
    }

    #[test]
    fn only_the_three_read_only_actions_reach_the_gate() {
        assert_eq!(command("status", None).as_deref(), Some("status"));
        assert_eq!(command("disk", None).as_deref(), Some("disk"));
        assert_eq!(
            command("ct-status", Some("qrst6723")).as_deref(),
            Some("ct-status qrst6723")
        );
        for (a, ct) in [
            ("status", Some("qrst6723")),
            ("ct-status", None),
            ("ct-status", Some("qrst672")),
            ("ct-status", Some("QRST6723")),
            ("ct-status", Some("qrst6789")),
            ("ct-status", Some("qrst;id;")),
            ("restart", None),
            ("status; id", None),
            ("sites", Some("qrst6723")),
            ("plan", Some("qrst6723")),
            ("sites all", None),
            ("site", None),
            ("site", Some("Shop.example.com")),
            ("site", Some("shop.example.com x")),
            ("site", Some("qrst6723")),
            ("site", Some("10.0.3.5")),
            ("ct-status", Some("shop.example.com")),
        ] {
            assert_eq!(command(a, ct), None, "reason: {a} {ct:?}");
        }
        assert_eq!(
            clean(b"qrst6723 running\nRoot@10.0.0.1 \x1b[31m\n\n"),
            ["qrst6723 running", "oot10.0.0.1 31m"],
            "reason: gate_alphabet_only"
        );
        assert_eq!(clean(&b"a\n".repeat(100)).len(), 64);
    }

    #[test]
    fn the_disk_answer_is_summed_per_container_and_the_plan_cap_is_not_guessed() {
        let lines: Vec<String> = [
            "aaaaaaaaaaaaaaaa 1000 8000",
            "bbbbbbbbbbbbbbbb unknown",
            "cccccccccccccccc 250 4000",
            "not a disk line at all",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        let d = disk_of(&lines);
        assert_eq!(d["used"], 1250, "reason: used_total");
        assert_eq!(d["unknown"], 1, "reason: unknown_count");
        assert_eq!(d["per"].as_array().unwrap().len(), 3, "reason: per_rows");
        assert_eq!(
            d["per"][1]["used"],
            Value::Null,
            "reason: unknown_row_not_zero"
        );
        assert_eq!(d["cap"], Value::Null, "reason: cap_guessed");
        assert_eq!(disk_of(&[])["used"], 0, "reason: empty");
    }

    #[test]
    fn the_book_is_written_whole_and_read_back() {
        let d = std::env::temp_dir().join(format!("aibd-ez2host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(load(&d).is_empty());
        let r = Row {
            id: "z_1".into(),
            code: "0123456789abcdef".into(),
            customer: "jiangneng".into(),
            role: "owner".into(),
            key_id: "ez2s-0123456789abcdef-t".into(),
            expires_at: TO,
            ca_fp: CA.into(),
        };
        save(&d, std::slice::from_ref(&r)).unwrap();
        assert_eq!(load(&d), [r]);
        let names: Vec<_> = std::fs::read_dir(dir(&d))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            names,
            [std::ffi::OsString::from(BOOK)],
            "reason: temporary_left"
        );
        assert_eq!(date_of(1_795_000_000), "2026-11-18 11:06");
        let _ = std::fs::remove_dir_all(&d);
    }
}
