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
/// The owner's fingerprint before a customer's own key is made (PLAN-onekey-per-customer §5).
pub const OP_KEY_NEW: &str = "host.ez2_key_new";
pub const DOES: &str = "加入一台 Ez2 主機(只能看狀態、容器狀態、用量;不能改東西)";

/// aibd's key for Ez2 hosts, `<data>/trusted/<KEY>`; the test code is signed for its `.pub`.
pub const KEY: &str = "ez2host_ed25519";
pub const COMMENT: &str = "aib-ez2host";
const KNOWN: &str = "ez2host_known_hosts";
pub const DIR: &str = "ez2host";
pub(crate) const BOOK: &str = "hosts.json";
const ENDPOINT: &str = "endpoint";
/// The account the host's gate runs as.
const USER: &str = "ez2host";
const ROLES: [&str; 6] = ["owner", "admin", "editor", "publisher", "analyst", "viewer"];
const CONNECT_SECS: u32 = 20;
const RUN_SECS: u64 = 40;
/// The most a gate answer may be (08de5 12-02, ebab8 12:42 item four: fc7f9 saw 64 lines cut the
/// sites list past 16 sites without a word). A plan holds at most 100 sites (site_operation_quota)
/// and `sites` prints up to 4 lines each (site, archive, remove, golive): 512 lines with room, each
/// at most about 300 bytes (a 253-character domain): 160 KiB. Past either, [`gate_read`] answers
/// `ez2_answer_too_long` and the page shows no partial list.
const MAX_ANSWER: u64 = 160 * 1024;
/// See [`MAX_ANSWER`].
const MAX_LINES: usize = 512;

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
    /// The key the card is signed for (PLAN-onekey-per-customer §4): none is the shared key
    /// [`KEY`] (every card before this field); else [`KEY`] or `ez2host-<customer>_ed25519` of
    /// this card's own customer ([`row_key`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// The key file name a card connects with: [`KEY`] for a card with none, or the one it names
/// when that is [`KEY`] or its own customer's key; any other name: `ez2_card_key` (R25, never a
/// guess and never another customer's key).
pub fn row_key(r: &Row) -> Result<String, &'static str> {
    match r.key.as_deref() {
        None | Some(KEY) => Ok(KEY.to_owned()),
        Some(k) if crate::sealed_key::customer_of_key(k) == Some(r.customer.as_str()) => {
            Ok(k.to_owned())
        }
        Some(_) => Err("ez2_card_key"),
    }
}

fn dir(data: &Path) -> PathBuf {
    data.join(DIR)
}

/// The card book as it is: none there is no card; a book that does not read, or a card whose
/// key is not its own ([`row_key`]), is `ez2_book_unreadable`, never an empty book (a write
/// over it would lose every card; PLAN-onekey-per-customer §4).
pub(crate) fn read_book(data: &Path) -> Result<Vec<Row>, &'static str> {
    let text = match std::fs::read_to_string(dir(data).join(BOOK)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("ez2_book_unreadable"),
    };
    let rows: Vec<Row> = serde_json::from_str(&text).map_err(|_| "ez2_book_unreadable")?;
    if rows.iter().any(|r| row_key(r).is_err()) {
        return Err("ez2_book_unreadable");
    }
    Ok(rows)
}

/// The cards for a read that shows them ([`read_book`]; one that does not read shows none).
/// Every write reads with [`read_book`] itself.
pub(crate) fn load(data: &Path) -> Vec<Row> {
    read_book(data).unwrap_or_default()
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

pub(crate) fn endpoint_of(data: &Path) -> Option<Endpoint> {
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
    /// A custom domain too (lowercase LDH, dotted, at most 253: [`crate::site_op_sign::domain_ok`]);
    /// the page sends it as `site` like [`Arg::Domain`].
    AnyDomain,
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
    /// [`Out::Lines`] and the DNS check's fields at the top ([`dns_check_of`]).
    DnsCheck,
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
            Out::DnsCheck => "dns_check",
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
    // 6770f r0 3: read only, owner and viewer, this tenant's own waiting_dns / running sites
    Action {
        name: "site-dns-check",
        arg: Arg::AnyDomain,
        min_role: "viewer",
        writes: false,
        finger: false,
        out: Out::DnsCheck,
    },
];

/// A main domain as the gate names it: lowercase LDH labels, dotted, the last with a letter (an
/// address's shape is not a domain; 3e53b L1), at most 47 (the gate's `DOMAIN_MAX`, ez2-host-gate
/// gate.rs: the longest `disk <domain> <u64> <u64>` line still fits [`clean`]'s 80). A line
/// naming anything else is left out, never guessed at.
pub(crate) fn domain_ok(s: &str) -> bool {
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
    // ebab8 12:48: a site line that cannot be read (too long, wrong shape) is never dropped
    // without a word: it becomes a row with no domain and no button (see the end)
    let mut unreadable = 0usize;
    for l in lines {
        if let ["site", d, st] = l.split(' ').collect::<Vec<_>>()[..] {
            if domain_ok(d) && !rows.iter().any(|r: &Value| r["domain"] == d) {
                // waiting_dns: a custom domain opened, its DNS not seen yet (6770f r0 2)
                let st = if matches!(st, "running" | "stopped" | "waiting_dns") {
                    st
                } else {
                    "unknown"
                };
                rows.push(json!({"domain": d, "state": st}));
            } else if !domain_ok(d) {
                unreadable += 1;
            }
        } else if l == "site" || l.starts_with("site ") {
            unreadable += 1;
        }
    }
    // CONTRACT §43: `archive <domain> <code> yes|no` (the owner's list only) gives the row its
    // public code and whether the archive button is offered; a row without it has neither.
    // ebab8 12-02 05:36 B: `remove <domain> <code> yes|no` (the gate's own reading: archived,
    // stopped, marked) the same way for the remove button, once per row, never another code.
    // ebab8 12:20 / 6770f 12:4x: `golive <domain> <code> yes|no` the same way for the go-live
    // button, on an own domain's site waiting for its DNS only (6770f a03fa705f1; no until going
    // live is open; no line = not offered, the page shows it only on yes)
    for (word, flag) in [
        ("archive", "can_archive"),
        ("remove", "can_remove"),
        ("golive", "can_golive"),
    ] {
        for l in lines {
            let [w, d, code, can] = l.split(' ').collect::<Vec<_>>()[..] else {
                continue;
            };
            // the gate's public code: 8 of a-z and 2-7
            let code_ok =
                code.len() == 8 && code.bytes().all(|b| matches!(b, b'a'..=b'z' | b'2'..=b'7'));
            if w != word || !code_ok || !matches!(can, "yes" | "no") {
                continue;
            }
            if let Some(r) = rows.iter_mut().find(|r| {
                r["domain"] == d
                    && r.get(flag).is_none()
                    && r.get("site_code").is_none_or(|c| c == code)
            }) {
                r["site_code"] = json!(code);
                r[flag] = json!(can == "yes");
            }
        }
    }
    // the unreadable rows: as many as the unreadable site lines, or as many public codes as the
    // owner's lines give for a domain that cannot be read; each carries a code when there is one
    // (the page shows it with "ask operations"), never a can_* flag, so never a button
    let mut lost: Vec<&str> = Vec::new();
    for l in lines {
        if let [w, d, code, _] = l.split(' ').collect::<Vec<_>>()[..] {
            if matches!(w, "archive" | "remove" | "golive")
                && !domain_ok(d)
                && crate::site_op_sign::site_code_ok(code)
                && !lost.contains(&code)
            {
                lost.push(code);
            }
        }
    }
    for i in 0..unreadable.max(lost.len()) {
        let mut r = json!({"state": "unknown", "unreadable": true});
        if let Some(c) = lost.get(i) {
            r["site_code"] = json!(c);
        }
        rows.push(r);
    }
    Value::Array(rows)
}

/// The main domain `d` belongs to: its public suffix and one label (`shop.abc.com.tw` is
/// `abc.com.tw`), from the suffix list aib-cloud already carries, never by cutting the last two
/// labels. None for a public suffix itself.
pub fn main_domain(d: &str) -> Option<String> {
    let labels: Vec<&str> = d.split('.').collect();
    let keep = aib_cloud::custom_domain::icann_suffix_len(&labels) + 1;
    (labels.len() >= keep).then(|| labels[labels.len() - keep..].join("."))
}

/// The page's rows: each readable one also says its `main` domain, so the page can put a main
/// domain's sites together. Only a name to show: nothing is allowed or refused by it.
fn grouped(mut rows: Value) -> Value {
    for r in rows.as_array_mut().into_iter().flatten() {
        if let Some(m) = r["domain"].as_str().and_then(main_domain) {
            r["main"] = json!(m);
        }
    }
    rows
}

/// Whether a [`sites_of`] answer names any of `codes` as stopped (an archived site is stopped).
pub fn stopped_in(rows: &Value, codes: &[String]) -> bool {
    rows.as_array().is_some_and(|rs| {
        rs.iter().any(|r| {
            r["state"] == "stopped"
                && r["site_code"]
                    .as_str()
                    .is_some_and(|c| codes.iter().any(|x| x == c))
        })
    })
}

/// The domain of site `code` in a card's own `sites` answer: `site_not_on_card` when the list does
/// not name it with a readable domain, `site_stopped` when it is stopped (an archived site is).
pub fn site_in(lines: &[String], code: &str) -> Result<String, &'static str> {
    let rows = sites_of(lines);
    if stopped_in(&rows, &[code.to_owned()]) {
        return Err("site_stopped");
    }
    rows.as_array()
        .and_then(|rs| rs.iter().find(|r| r["site_code"] == code))
        .and_then(|r| r["domain"].as_str())
        .map(str::to_owned)
        .ok_or("site_not_on_card")
}

/// The customer and domain of site `code` as the host lists it for `card` now (the card the
/// page's site row belongs to, an unexpired owner card): asked before the owner is, so a seat is
/// never opened on a site that card does not have. No other card is tried.
pub fn site_on_card(data: &Path, card: &str, code: &str) -> Result<(String, String), &'static str> {
    let (customer, lines) = sites_on_card(data, card)?;
    Ok((customer, site_in(&lines, code)?))
}

/// The customer `card` is kept for and the host's lines of its sites ([`site_in`] reads them).
pub fn sites_on_card(data: &Path, card: &str) -> Result<(String, Vec<String>), &'static str> {
    sites_answer(data, card).said
}

/// One card call's answer as the site seat watch keeps it: what was said, with the ssh exit and the
/// number of lines it came with. Numbers only, for the log when a seat is stopped (aeb5c 12-11: with
/// neither, this computer could not tell a no from a call that never arrived).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub said: Result<(String, Vec<String>), &'static str>,
    /// The ssh exit; none when the gate was not asked, or the call was killed.
    pub rc: Option<i32>,
    pub lines: usize,
}

impl Answer {
    /// Not asked: why, with no exit and no line.
    pub fn not_asked(code: &'static str) -> Self {
        Answer {
            said: Err(code),
            rc: None,
            lines: 0,
        }
    }

    /// The gate's lines and exit for a card of `customer`, read as [`gate_said`] reads them.
    pub fn of(customer: String, lines: Vec<String>, rc: Option<i32>) -> Self {
        let n = lines.len();
        Answer {
            said: gate_said(&lines, rc).map(|()| (customer, lines)),
            rc,
            lines: n,
        }
    }
}

/// [`sites_on_card`] with the exit and the line count.
pub fn sites_answer(data: &Path, card: &str) -> Answer {
    match sites_read(data, card) {
        Ok((customer, lines, rc)) => Answer::of(customer, lines, rc),
        Err(c) => Answer::not_asked(c),
    }
}

/// The card's customer and the gate's lines and exit, as they came.
fn sites_read(data: &Path, card: &str) -> Result<(String, Vec<String>, Option<i32>), &'static str> {
    let row = load(data)
        .into_iter()
        .find(|r| r.id == card && r.role == "owner")
        .ok_or("ez2_no_owner_card")?;
    if row.expires_at <= now_unix() {
        return Err("site_card_expired");
    }
    let e = endpoint_of(data).ok_or("ez2_no_endpoint")?;
    let line = command("sites", None).ok_or("invalid_request")?;
    let op = crate::timers::SITE_PUSH_STEP.begin(None);
    // the page itself may just have asked this card: a few turns, then the page is told
    let mut turns = 5;
    let got = loop {
        let got = gate_read(data, &row, &e, &line);
        if got != Err("ez2_too_fast") || turns == 0 || !op.tick() {
            break got;
        }
        turns -= 1;
    };
    let (lines, rc) = got?;
    Ok((row.customer, lines, rc))
}

/// What a gate's answer to a card call says when it is not the list asked for. Only the gate's own
/// `gate_refused` is a no (its listed code, else `ez2_refused`): a running site seat is stopped on
/// it. An exit that is not 0 without that line (ssh did not reach the gate: rc 255, nothing said;
/// or killed) is not known, `ez2_unreachable`, as the page reads the same answer (aeb5c / 5b560
/// 12-11: one round with no answer stopped a site seat as ez2_refused). Exit 0 with no line is the
/// gate's own answer for a card with no site (gate.rs), a list: the site is then not on the card.
pub(crate) fn gate_said(lines: &[String], rc: Option<i32>) -> Result<(), &'static str> {
    if lines.iter().any(|l| l == "gate_refused") {
        return Err(refused_code(lines));
    }
    if rc != Some(0) {
        return Err("ez2_unreachable");
    }
    Ok(())
}

/// The card calls for one customer's sites go through: that customer's unexpired owner card, the
/// one that lasts longest when there are two (a code being renewed). Never another customer's.
pub(crate) fn card_of(data: &Path, customer: &str, now: u64) -> Result<Row, &'static str> {
    let mine: Vec<Row> = load(data)
        .into_iter()
        .filter(|r| r.role == "owner" && r.customer == customer)
        .collect();
    if mine.is_empty() {
        return Err("ez2_no_owner_card");
    }
    actor_of(&mine.iter().collect::<Vec<_>>(), now)
        .cloned()
        .ok_or("site_card_expired")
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

/// `plan`: `plan <bytes|none>`, `term <YYYY-MM-DD|none>`, `sites <n>`, `name <token|none>`,
/// `mem <bytes|none>`, `cpu <millicores|none>` ⇒ `{name, disk_cap, mem_cap, cpu_cap, term, sites}`:
/// `"none"` = the customer's table does not name it, `null` = not read.
pub fn plan_of(lines: &[String]) -> Value {
    let mut p = json!({
        "name": null,
        "disk_cap": null,
        "mem_cap": null,
        "cpu_cap": null,
        "term": null,
        "sites": null,
    });
    for l in lines {
        match l.split(' ').collect::<Vec<_>>()[..] {
            ["plan", w] => p["disk_cap"] = value_of(w, true),
            ["name", "none"] => p["name"] = json!("none"),
            ["name", w] if !w.is_empty() && !w.chars().any(|c| c.is_control()) => {
                p["name"] = json!(w)
            }
            ["mem", w] => p["mem_cap"] = value_of(w, true),
            ["cpu", w] => p["cpu_cap"] = value_of(w, true),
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
    // the first row read whole (an unreadable row has no domain: the card then shows none)
    let rows = sites_of(lines);
    if let Some(s) = rows
        .as_array()
        .and_then(|r| r.iter().find(|r| r["domain"].is_string()))
    {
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

/// The gate's lines as the page gets them: without the host's own check of what it hides from a
/// site (`mask …`), which says nothing to the site's people and should not be named to them.
fn page_lines(mut lines: Vec<String>) -> Vec<String> {
    lines.retain(|l| l != "mask" && !l.starts_with("mask "));
    lines
}

/// The card's fields for one action's answer, beside its lines.
fn shaped(out: Out, lines: &[String]) -> Option<(&'static str, Value)> {
    match out {
        Out::Lines => None,
        Out::Disk => Some(("disk", disk_of(lines))),
        Out::Sites => Some(("sites", grouped(sites_of(lines)))),
        Out::Usage => Some(("usage", usage_of(lines))),
        Out::Backup => Some(("backup", backup_of(lines))),
        Out::Plan => Some(("plan", plan_of(lines))),
        Out::Site => Some(("site", site_of(lines))),
        Out::DnsCheck => Some(("dns_check", dns_check_of(lines)?)),
    }
}

/// `site-dns-check` (6770f r0 3): one key a line, in the gate's order, each in its own words;
/// `txt_why` only when txt_ok is no, `a_names_missing` only when a_ok is no. Booleans for the
/// page (`{a_ok, txt_ok, ready, live}` as it reads them), `a_names_missing` a list. Any other
/// shape is `None` (the page then gets the lines only and shows no answer).
pub fn dns_check_of(lines: &[String]) -> Option<Value> {
    let mut it = lines.iter().map(|l| l.split_once(' ')).peekable();
    let mut next = |k: &str| match it.peek() {
        Some(Some((key, v))) if *key == k => {
            let v = (*v).to_owned();
            it.next();
            Some(v)
        }
        _ => None,
    };
    let yes = |v: Option<String>| match v.as_deref() {
        Some("yes") => Some(true),
        Some("no") => Some(false),
        _ => None,
    };
    let domain = next("domain").filter(|d| crate::site_op_sign::domain_ok(d))?;
    let state = next("state").filter(|s| s == "waiting_dns" || s == "running")?;
    let txt_ok = yes(next("txt_ok"))?;
    let txt_why = if txt_ok {
        None
    } else {
        Some(next("txt_why").filter(|w| {
            matches!(
                w.as_str(),
                "missing" | "wrong_value" | "one_resolver" | "resolver_error"
            )
        })?)
    };
    let a_ok = yes(next("a_ok"))?;
    let missing: Vec<String> = if a_ok {
        Vec::new()
    } else {
        let m = next("a_names_missing")?;
        let names: Vec<String> = m.split(',').map(str::to_owned).collect();
        if names.is_empty()
            || names.len() > 4
            || !names.iter().all(|d| crate::site_op_sign::domain_ok(d))
        {
            return None;
        }
        names
    };
    let ready = yes(next("ready"))?;
    let live = yes(next("live"))?;
    let checked_at = next("checked_at")
        .filter(|t| !t.starts_with('0') && t.len() <= 12 && t.bytes().all(|b| b.is_ascii_digit()))?
        .parse::<u64>()
        .ok()?;
    if it.next().is_some() {
        return None;
    }
    let mut v = json!({
        "domain": domain, "state": state, "txt_ok": txt_ok, "a_ok": a_ok, "ready": ready,
        "live": live, "checked_at": checked_at,
    });
    if let Some(w) = txt_why {
        v["txt_why"] = json!(w);
    }
    if !missing.is_empty() {
        v["a_names_missing"] = json!(missing);
    }
    Some(v)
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
        (Arg::AnyDomain, Some(d)) if crate::site_op_sign::domain_ok(d) => {
            Some(format!("{} {d}", a.name))
        }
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
                    "arg": match a.arg { Arg::None => "none", Arg::Ct => "ct", Arg::Domain | Arg::AnyDomain => "site" },
                    "min_role": a.min_role,
                    "writes": a.writes,
                    "finger": a.finger,
                    "out": a.out.word(),
                })
            })
            .collect(),
    )
}

/// The gate's refusal codes a page may read (6770f r0 1.4 / 3 / 4.1: domain kind, the tenant's
/// own plan, dns-check); `gate_refused` then `code <x>` on the next line. Not in this list, or
/// no such line: the one refusal (`ez2_refused`). A dns-check too soon is the page's own word.
const GATE_CODES: [&str; 40] = [
    "domain_ip_literal",
    "domain_shape",
    "domain_public_suffix",
    "domain_platform_zone",
    "domain_taken",
    "dns_name_taken",
    "www_mode_required",
    "www_mode_not_root",
    "custom_domain_off",
    "quota_exceeded",
    "not_waiting_dns",
    "not_registered",
    "too_fast",
    // 乙 (IFACE-site-push-host-aibd-001c4-1208 §1): the push refusals, a closed list
    "push_ops_closed",
    "site_not_yours",
    "push_too_big",
    "push_size_mismatch",
    "push_sha_mismatch",
    "push_put_busy",
    "push_stage_full",
    "push_put_unknown",
    "push_slug_bad",
    "push_kind_bad",
    "push_live_refused",
    "push_site_broken",
    "push_disk_low",
    "push_pkg_bad",
    "push_id_unknown",
    "push_not_latest",
    "push_stage_bad",
    "push_put_bad",
    // stage-push-apply (001c4 d308d0db8e)
    "push_apply_bad",
    "push_plan_unknown",
    "push_plan_expired",
    "push_sign_needed",
    "push_site_busy",
    "push_rate_limited",
    // any push of the site left for a person (needs_recovery): push and undo wait (afb95 M4)
    "push_needs_recovery",
    // signed plans (signedplan::open): the host has not opened them, or not for this customer;
    // the login card says login_closed (SPEC-site-login-card r7 N3)
    "ops_closed",
    "not_open_yet",
];

/// The push refusals among [`GATE_CODES`] (IFACE-site-push-host-aibd-001c4-1208 r1 §1): exactly
/// the host's closed list, fixtures/site-ops/push-refusals.txt (`site_push_stage::REFUSALS`).
#[cfg(test)]
fn push_codes() -> Vec<&'static str> {
    GATE_CODES
        .iter()
        .copied()
        .filter(|c| c.starts_with("push_") || *c == "site_not_yours")
        .collect()
}

/// What a refused gate answer says to the page: its listed code, else `ez2_refused`.
pub(crate) fn refused_code(lines: &[String]) -> &'static str {
    let code = lines
        .iter()
        .position(|l| l == "gate_refused")
        .and_then(|i| lines.get(i + 1))
        .and_then(|l| l.strip_prefix("code "))
        .and_then(|c| GATE_CODES.iter().find(|k| **k == c));
    match code {
        Some(&"too_fast") => "ez2_too_fast",
        Some(c) => c,
        None => "ez2_refused",
    }
}

/// Site-op answer lines that carry domains (a custom domain is up to 253, `dns_names` four),
/// and a stage push list row (id, time, kind, slug and state pass 80; site_push::parse_list
/// reads each row strictly after).
const WIDE_LINES: [&str; 7] = [
    "push ",
    "target ",
    "domain ",
    "dns_names ",
    "verify_txt_name ",
    "verify_txt_value ",
    "a_names_missing ",
];

/// What the gate printed, kept to its own alphabet: lowercase letters, digits, ` .:_-,`; at most
/// [`MAX_LINES`] lines of 80 ([`WIDE_LINES`] up to 1100). The plan's `name` line, `operation` lines and a
/// custom domain's `verify_txt_value` also keep `A`-`Z` (Andy 12-02 02:28: the plan is called
/// Max); the gate sends each as one token with no space or control character.
pub fn clean(out: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(out)
        .lines()
        .take(MAX_LINES)
        .map(|l| {
            // the gate's operation id is `YYYYMMDDTHHMMSSZ-…` (site_op_web::op_id_ok reads it
            // strictly after; Andy 12-02: without its T and Z every apply was unreadable); a
            // custom domain's TXT value is base64url (6770f r0 1.2: the owner copies it as is)
            // a login plan's WordPress user_login keeps A-Z and `@` too (the login card,
            // crate::site_login reads it strictly after)
            let login = l.starts_with("login ");
            let named = ["name ", "operation ", "verify_txt_value "]
                .iter()
                .any(|k| l.starts_with(k))
                || login;
            // a custom domain is up to 253, four of them on dns_names (r0 1.2 / 3): those lines
            // are read strictly after (site_op_sign / site_op_web), every other line keeps 80
            let wide = WIDE_LINES.iter().any(|k| l.starts_with(k));
            l.chars()
                .filter(|c| {
                    c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || matches!(c, ' ' | '.' | ':' | '_' | '-' | ',')
                        || (named && c.is_ascii_uppercase())
                        || (login && matches!(c, '@'))
                })
                .take(if wide { 1100 } else { 80 })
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
    // a customer's own key is sealed: its passphrase from aib-askpass, post-quantum only
    let sealed = key
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(crate::sealed_key::customer_of_key)
        .is_some();
    let mut a = if sealed {
        crate::trusted_hosts::ssh_args_sealed_key(&h, known, key, CONNECT_SECS)?
    } else {
        crate::trusted_hosts::ssh_args_file_key(&h, known, key, CONNECT_SECS)?
    };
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
        "store"
        | "keygen_failed"
        | "key_unsafe"
        | "bad_public_key"
        | "system_dir_unreadable"
        | "seal_failed"
        | "no_random"
        | "ez2_book_unreadable"
        | "ez2_card_key"
        | "ez2_askpass_missing"
        | "ez2_key_unsealed" => StatusCode::INTERNAL_SERVER_ERROR,
        "sealer_unavailable" => StatusCode::NOT_IMPLEMENTED,
        "ez2_key_need_own" | "ez2_key_other_customer" | "ez2_key_path_long" => StatusCode::CONFLICT,
        "ez2_code_known" => StatusCode::CONFLICT,
        c if GATE_CODES.contains(&c) => StatusCode::CONFLICT,
        "ez2_too_fast" => StatusCode::TOO_MANY_REQUESTS,
        "ez2_host_unknown" => StatusCode::NOT_FOUND,
        "ez2_no_endpoint"
        | "ez2_expired"
        | "ez2_refused"
        | "ez2_unreachable"
        | "ez2_timeout"
        | "ez2_answer_too_long" => StatusCode::CONFLICT,
        _ => StatusCode::BAD_REQUEST,
    }
}

fn this_key(data: &Path) -> Result<String, &'static str> {
    let (_, keygen) = crate::test_host_web::programs()?;
    crate::receipt_link::ensure_key_as(data, &keygen, KEY, COMMENT)
}

/// The shared key's public line when the key is here (checked as [`this_key`] checks it), never
/// made here: a new customer gets its own key (PLAN-onekey-per-customer §5).
fn shared_line(data: &Path) -> Option<String> {
    let key = data.join(crate::trusted_hosts::DIR).join(KEY);
    std::fs::symlink_metadata(key).ok()?;
    this_key(data).ok()
}

/// A customer's own key's public line when it has one (its key file and `.pub` there); the
/// key itself is checked where it is made and where it connects.
fn own_line(trusted: &Path, customer: &str) -> Option<String> {
    let f = crate::sealed_key::files(trusted, customer)?;
    std::fs::symlink_metadata(&f.key).ok()?;
    let line = std::fs::read_to_string(&f.public).ok()?;
    key_of(line.trim_end())?;
    Some(line.trim_end().to_owned())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyRaw {
    #[serde(rename = "type")]
    _kind: String,
    #[serde(default)]
    customer: Option<String>,
    #[serde(default)]
    ticket: Option<String>,
}

/// `ez2_host_key {customer?, ticket?}` for the built-in page `by` (PLAN-onekey-per-customer §5):
/// with no customer, the shared key's fingerprint when it is here (never made now:
/// `ez2_key_need_own`); with a customer, its own key's fingerprint, made first, sealed, once the
/// owner approved it (202 + ticket first). A machine with no sealer yet answers 501
/// `sealer_unavailable` before any ask, and never makes a plain key. Only fingerprints go back.
pub async fn key(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<KeyRaw>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "ez2_body");
    };
    let data = crate::registry::data_of(&st);
    let Some(customer) = req.customer else {
        let line =
            tokio::task::spawn_blocking(move || shared_line(&data).ok_or("ez2_key_need_own"))
                .await
                .unwrap_or(Err("store"));
        return key_answer(line);
    };
    if !crate::sealed_key::customer_ok(&customer) {
        return refuse(StatusCode::BAD_REQUEST, "ez2_customer");
    }
    let trusted = data.join(crate::trusted_hosts::DIR);
    if let Some(line) = own_line(&trusted, &customer) {
        return key_answer(Ok(line));
    }
    if let Some(answer) = key_gate(
        &trusted,
        &customer,
        req.ticket,
        by,
        crate::sealed_key::sealer_ready(),
        &crate::repos::asked,
        &crate::owner_ok::approved_for,
    ) {
        return answer;
    }
    let made = tokio::task::spawn_blocking(move || {
        let (_, keygen) = crate::test_host_web::programs()?;
        let askpass = askpass_path().ok_or("ez2_askpass_missing")?;
        let tool = crate::sealed_key::SshKeygen {
            keygen,
            askpass,
            data,
        };
        let sealer = crate::sealed_key::this_sealer();
        crate::sealed_key::ensure_customer_key(&trusted, &customer, sealer.as_ref(), &tool)
    })
    .await
    .unwrap_or(Err("store"));
    key_answer(made)
}

/// Everything [`key`] decides before a customer's key is made (afb95 REVIEW-onekey-full L1 / L3):
/// a key path ssh shows whole (`ez2_key_path_long`), a sealer here (`sealer_unavailable`, no
/// window asked), then the owner's window for this very customer: no ticket, asked (202); a
/// ticket not approved for this customer's key, refused. The answer to give, or none: make it.
fn key_gate(
    trusted: &Path,
    customer: &str,
    ticket: Option<String>,
    by: String,
    ready: bool,
    ask: &dyn Fn(&crate::owner_ok::Ask) -> Response,
    approved: &dyn Fn(&str, &crate::owner_ok::Ask) -> bool,
) -> Option<Response> {
    let Some(f) = crate::sealed_key::files(trusted, customer) else {
        return Some(refuse(StatusCode::BAD_REQUEST, "ez2_customer"));
    };
    if !crate::sealed_key::key_path_fits(&f.key) {
        return Some(refuse(status_of("ez2_key_path_long"), "ez2_key_path_long"));
    }
    if !ready {
        return Some(refuse(
            status_of("sealer_unavailable"),
            "sealer_unavailable",
        ));
    }
    let a = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_KEY_NEW,
        resource: format!("ez2key:{customer}"),
        params: serde_json::to_vec(&json!({ "customer": customer })).unwrap_or_default(),
        by,
    };
    let Some(key_ticket) = ticket else {
        return Some(ask(&a));
    };
    if !approved(&key_ticket, &a) {
        return Some(crate::repos::not_approved());
    }
    None
}

/// A key's public line as the page gets it: its fingerprint only.
fn key_answer(line: Result<String, &'static str>) -> Response {
    match line {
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

/// This machine's keys as [`check`] reads them: the shared key's public line (none: not here)
/// and each customer's own key's (none: that customer has none).
pub struct Keys<'a> {
    pub shared: Option<String>,
    pub own: &'a dyn Fn(&str) -> Option<String>,
}

/// Everything decided before the owner is asked (PLAN-onekey-per-customer §4, C3: the key is
/// the code's customer's): the code's shape; signed for its customer's own key when there is
/// one, else for the shared key only when that customer has a card on the shared key already
/// (a renewal of a customer that has always used it), never for a new customer
/// (`ez2_key_need_own`); the key on no card of another customer (`ez2_key_other_customer`, a
/// hint: the host's own check is the guard); not expired, not already here. With the code, the
/// key file name the card connects with.
pub fn check(
    code: &str,
    keys: &Keys<'_>,
    now: u64,
    have: &[Row],
) -> Result<(Code, String), &'static str> {
    if code.len() > 4096 {
        return Err("ez2_code_shape");
    }
    let c = read_code(code)?;
    let name = match (keys.own)(&c.customer) {
        Some(own) => {
            if key_of(&own) != Some(c.key) {
                return Err("ez2_code_not_this_machine");
            }
            crate::sealed_key::key_name(&c.customer).ok_or("ez2_code_shape")?
        }
        None => {
            if keys.shared.as_deref().and_then(key_of) != Some(c.key) {
                return Err("ez2_code_not_this_machine");
            }
            let on_shared = |r: &Row| row_key(r).is_ok_and(|k| k == KEY);
            if !have
                .iter()
                .any(|r| r.customer == c.customer && on_shared(r))
            {
                return Err("ez2_key_need_own");
            }
            KEY.to_owned()
        }
    };
    let same_key = |r: &Row| row_key(r).is_ok_and(|k| k == name);
    if have.iter().any(|r| r.customer != c.customer && same_key(r)) {
        return Err("ez2_key_other_customer");
    }
    if c.valid_before <= now {
        return Err("ez2_code_expired");
    }
    if have.iter().any(|r| r.code == c.code) {
        return Err("ez2_code_known");
    }
    Ok((c, name))
}

/// `ez2_host_add {code, ticket?}` for the built-in page `by`: 202 + ticket first, then the card.
pub async fn add(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<AddRaw>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "ez2_body");
    };
    let data = crate::registry::data_of(&st);
    let (d, text) = (data.clone(), req.code.clone());
    let checked = tokio::task::spawn_blocking(move || {
        let trusted = d.join(crate::trusted_hosts::DIR);
        let own = |c: &str| own_line(&trusted, c);
        let keys = Keys {
            shared: shared_line(&d),
            own: &own,
        };
        check(&text, &keys, now_unix(), &read_book(&d)?)
    })
    .await
    .unwrap_or(Err("store"));
    let (c, key_name) = match checked {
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
        key: Some(key_name),
    };
    let (d, r2, line) = (data.clone(), row.clone(), c.line.clone());
    let saved = tokio::task::spawn_blocking(move || {
        let mut rows = read_book(&d)?;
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
    let (hosts, groups) = tokio::task::spawn_blocking(move || {
        let rows = load(&data);
        let endpoint = endpoint_of(&data);
        let read = |row: &Row, command: &str| match endpoint.as_ref() {
            Some(e) => match gate_read(&data, row, e, command) {
                Ok((lines, Some(0))) => Some(lines),
                _ => None,
            },
            None => None,
        };
        let l = listed(&rows, now_unix(), endpoint.is_some(), &names_known(), read);
        for (id, zone) in &l.zones {
            remember_zone(id, zone);
        }
        (l.hosts, l.groups)
    })
    .await
    .unwrap_or_default();
    Json(json!({"hosts": hosts, "groups": groups, "actions": actions_shown()})).into_response()
}

/// What [`listed`] gives [`list`]: the cards (one per code, as before, each with its `group`),
/// one entry per customer, and the zones to remember per card id.
struct Listed {
    hosts: Vec<Value>,
    groups: Vec<Value>,
    zones: Vec<(String, String)>,
}

/// The code a customer's actions and gate reads go with (PLAN-host-card-by-plan r1 N2): an
/// owner code not yet expired, the one that expires last; the first in the book on a tie.
fn actor_of<'a>(rows: &[&'a Row], now: u64) -> Option<&'a Row> {
    rows.iter()
        .copied()
        .filter(|r| r.expires_at > now && r.role == "owner")
        .fold(None, |best: Option<&Row>, r| match best {
            Some(b) if b.expires_at >= r.expires_at => Some(b),
            _ => Some(r),
        })
}

/// The list, grouped by customer (H6 甲: Andy 12-05 21:5x「兩張一樣為什麼顯示兩次」, ebab8 12-06
/// 23:08): the host's plan is one per customer (gate `read_table_plan`), so codes of one customer
/// are one plan and one card on the page. Each customer's gate is asked `site-ops-zones` once,
/// with [`actor_of`]'s code, instead of once per owner code; `read` gives the lines of an answer
/// that ended 0. The plan's name is not asked here: a card is asked at most once a second
/// ([`take_turn`]) and the page reads `plan` of the actor's card right after the list, so asking
/// it here would make the page's ask `ez2_too_fast`. The cards keep their old shape and order, so
/// a page that does not know `groups` draws what it drew before: every owner code not yet expired
/// carries its customer's `site_ops`. Each card also carries its customer's `group` for the page
/// (fc7f9 12-06 22:45): `{key, name, name_state}`, the name the last `plan` answer of that
/// customer gave ([`remember_name`]): `ok` with the word, `none` (the table names none) or
/// `unread` (not asked since aibd started).
fn listed(
    rows: &[Row],
    now: u64,
    endpoint: bool,
    names: &[(String, String)],
    mut read: impl FnMut(&Row, &str) -> Option<Vec<String>>,
) -> Listed {
    let mut customers: Vec<&str> = Vec::new();
    for r in rows {
        if !customers.contains(&r.customer.as_str()) {
            customers.push(&r.customer);
        }
    }
    let mut site_ops: Vec<(&str, Value, String)> = Vec::new();
    let mut groups = Vec::new();
    for c in customers {
        let mut mine: Vec<&Row> = rows.iter().filter(|r| r.customer == c).collect();
        // latest expiry first (stable: the book's order on a tie)
        mine.sort_by_key(|r| std::cmp::Reverse(r.expires_at));
        let actor = if endpoint { actor_of(&mine, now) } else { None };
        if let Some(a) = actor {
            if let Some(lines) = read(a, SITE_OPS_ZONES) {
                if let Some((zones, custom)) = site_ops_zones(&lines) {
                    let mut ops = json!({ "zones": zones });
                    if let Some(x) = custom {
                        ops["custom_domain"] = json!(x);
                    }
                    site_ops.push((c, ops, zones[0].to_owned()));
                }
            }
        }
        groups.push(json!({
            "customer": c,
            "actor": actor.map(|a| a.id.as_str()),
            "ids": mine.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        }));
    }
    let mut zones = Vec::new();
    let hosts = rows
        .iter()
        .map(|row| {
            let mut card = shown(row, now, endpoint);
            let name = names
                .iter()
                .find(|(k, _)| *k == row.customer)
                .map(|(_, n)| n.as_str());
            card["group"] = match name {
                Some("none") => json!({"key": row.customer, "name": null, "name_state": "none"}),
                Some(n) => json!({"key": row.customer, "name": n, "name_state": "ok"}),
                None => json!({"key": row.customer, "name": null, "name_state": "unread"}),
            };
            if row.role == "owner" && row.expires_at > now {
                if let Some((_, ops, zone)) = site_ops.iter().find(|(c, _, _)| *c == row.customer) {
                    card["site_ops"] = ops.clone();
                    zones.push((row.id.clone(), zone.clone()));
                }
            }
            card
        })
        .collect();
    Listed {
        hosts,
        groups,
        zones,
    }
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

/// Run one prepared ssh and read at most `cap` ([`MAX_ANSWER`] for a gate's own words) and one
/// byte more (so [`too_long`] can tell), stopped at [`RUN_SECS`]: what it
/// printed and its exit code (`None` = not started, or stopped at the limit).
fn say(ssh: &Path, args: &[String], cap: u64) -> Option<(Vec<u8>, Option<i32>)> {
    say_env(ssh, args, cap, &[])
}

/// [`say`] with `env` added after [`crate::hosts::child_env`] ([`askpass_env`]).
fn say_env(
    ssh: &Path,
    args: &[String],
    cap: u64,
    env: &[(&str, std::ffi::OsString)],
) -> Option<(Vec<u8>, Option<i32>)> {
    let mut c = Command::new(ssh);
    crate::hosts::child_env(&mut c);
    c.envs(env.iter().map(|(k, v)| (*k, v)));
    let mut child = c
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    let full = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let seen = full.clone();
    let reader = std::thread::Builder::new()
        .name("aibd-ez2-host".into())
        .spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.take(cap + 1).read_to_end(&mut bytes);
            if bytes.len() as u64 > cap {
                seen.store(true, std::sync::atomic::Ordering::Relaxed);
            }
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
        // read past the limit: the rest is not wanted, and ssh ignores SIGPIPE, so it would
        // wait out RUN_SECS on a full pipe (f163c / 3e53b 12:48 L1)
        if full.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = child.kill();
            ended = Some(None);
            break;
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

/// What [`gate_read`] gives back: the cleaned lines, or `ez2_answer_too_long` past the limit
/// (ebab8 12:42: say so; a partial list could light a button on half a site).
fn answer_of(out: &[u8], rc: Option<i32>) -> Result<(Vec<String>, Option<i32>), &'static str> {
    if too_long(out) {
        return Err("ez2_answer_too_long");
    }
    Ok((clean(out), rc))
}

/// More than [`MAX_ANSWER`] bytes or [`MAX_LINES`] lines: [`clean`] would drop the rest.
fn too_long(out: &[u8]) -> bool {
    out.len() as u64 > MAX_ANSWER || String::from_utf8_lossy(out).lines().count() > MAX_LINES
}

/// A local port nobody listens on, for the test that runs the real ssh to it.
#[cfg(test)]
const REFUSED_PORT: u16 = 1;

/// A data folder with these cards `(id, customer, role, expires_at)` and an endpoint nobody listens
/// on (another module's tests: a call goes as far as the host and no further).
#[cfg(test)]
pub(crate) fn test_cards(data: &Path, cards: &[(&str, &str, &str, u64)]) {
    let rows: Vec<Row> = cards
        .iter()
        .map(|(id, customer, role, expires_at)| Row {
            id: (*id).into(),
            code: "0a1b2c3d4e5f6071".into(),
            customer: (*customer).into(),
            role: (*role).into(),
            key_id: "ez2s-0a1b2c3d4e5f6071-test".into(),
            expires_at: *expires_at,
            ca_fp: String::new(),
            key: None,
        })
        .collect();
    save(data, &rows).expect("reason: card_not_kept");
    let hk = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3";
    let text = format!("addr 127.0.0.1\nport {REFUSED_PORT}\nhostkey {hk}\n");
    std::fs::write(dir(data).join(ENDPOINT), text).expect("reason: endpoint_not_kept");
    assert!(endpoint_of(data).is_some() && load(data).len() == cards.len());
}

/// The environment an ssh run gets: names and values (aib-askpass for a sealed key).
type SshEnv = Vec<(&'static str, std::ffi::OsString)>;

/// The environment ssh needs for a card's key: none for the shared key; for a customer's sealed
/// key, aib-askpass beside aibd (`ez2_askpass_missing` when it is not there: never a connection
/// without it), asked whatever the terminal, and the data folder it reads the seal under.
fn askpass_env(data: &Path, key: &str, askpass: Option<PathBuf>) -> Result<SshEnv, &'static str> {
    let Some(customer) = crate::sealed_key::customer_of_key(key) else {
        return Ok(Vec::new());
    };
    // the seal there and of its shape before ssh is started (T3: never a run that can only
    // fail, never another key in its place)
    let trusted = data.join(crate::trusted_hosts::DIR);
    // ssh would show aib-askpass a cut path (afb95 L1): never started
    if !crate::sealed_key::key_path_fits(&trusted.join(key)) {
        return Err("ez2_key_path_long");
    }
    let f = crate::sealed_key::files(&trusted, customer).ok_or("ez2_key_unsealed")?;
    crate::sealed_key::read_seal(&f.seal).map_err(|_| "ez2_key_unsealed")?;
    let askpass = askpass.ok_or("ez2_askpass_missing")?;
    Ok(vec![
        ("SSH_ASKPASS", askpass.into_os_string()),
        ("SSH_ASKPASS_REQUIRE", "force".into()),
        ("AIBD_DATA_DIR", data.as_os_str().to_owned()),
    ])
}

/// aib-askpass beside this aibd (installed and signed with it).
fn askpass_path() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "aib-askpass.exe"
    } else {
        "aib-askpass"
    };
    let p = std::env::current_exe().ok()?.parent()?.join(name);
    std::fs::symlink_metadata(&p).ok().filter(|m| m.is_file())?;
    Some(p)
}

/// The ssh words and environment for one action of `row`: the card's own key
/// ([`row_key`]), its certificate, and for a customer's sealed key aib-askpass ([`askpass_env`]).
fn card_ssh(
    data: &Path,
    row: &Row,
    endpoint: &Endpoint,
    known: &Path,
    command: &str,
    askpass: Option<PathBuf>,
) -> Result<(Vec<String>, SshEnv), &'static str> {
    let trusted = data.join(crate::trusted_hosts::DIR);
    let key = row_key(row)?;
    let env = askpass_env(data, &key, askpass)?;
    let args = ssh_args(
        endpoint,
        known,
        &trusted.join(&key),
        &cert_file(data, &row.id),
        command,
    )?;
    Ok((args, env))
}

pub(crate) fn gate_read(
    data: &Path,
    row: &Row,
    endpoint: &Endpoint,
    command: &str,
) -> Result<(Vec<String>, Option<i32>), &'static str> {
    let (ssh, _) = crate::test_host_web::programs()?;
    let trusted = data.join(crate::trusted_hosts::DIR);
    let known = trusted.join(KNOWN);
    std::fs::write(&known, format!("ez2host {}\n", endpoint.hostkey)).map_err(|_| "store")?;
    let (args, env) = card_ssh(data, row, endpoint, &known, command, askpass_path())?;
    // 3e53b REVIEW-ctlread 6: a gate is asked at most once a second per card, from the page
    // or the start-up token alike, so its audit is not washed out
    if !take_turn(&row.id, std::time::Instant::now()) {
        return Err("ez2_too_fast");
    }
    let (out, rc) = say_env(&ssh, &args, MAX_ANSWER, &env).ok_or("ez2_timeout")?;
    answer_of(&out, rc)
}

/// The most a card entry's status or cache flush answer may be: one JSON line (DESIGN-site-seat-
/// read-by-card r5 §12.5; the receipt measures it against the host's real views).
pub(crate) const ENTRY_SMALL_MAX: u64 = 16 * 1024;
/// The most a log answer's first line (`log ok lines=N cut=… times=…`) may be.
pub(crate) const ENTRY_HEAD_MAX: u64 = 128;

/// The most [`entry_read`] reads for `ask`: a log's `lines` lines each at most the host's own
/// [`aib_cloud::svc::LOG_LINE_MAX`] and its `\n`, after its first line; else [`ENTRY_SMALL_MAX`].
pub(crate) fn entry_cap(ask: &aib_cloud::entryline::EntryAsk) -> u64 {
    use aib_cloud::entryline::EntryAsk;
    match ask {
        EntryAsk::Logs { lines, .. } => {
            u64::from(*lines) * (aib_cloud::svc::LOG_LINE_MAX as u64 + 1) + ENTRY_HEAD_MAX
        }
        // a login of 60 and a name of 80 characters, 4 bytes each, and the words: under 400 a row
        EntryAsk::LoginAdmins => u64::from(aib_cloud::entryline::ADMINS_MAX) * 400 + ENTRY_HEAD_MAX,
        EntryAsk::Info => aib_cloud::siteinfo::ANSWER_MAX,
        EntryAsk::Status | EntryAsk::CacheFlush => ENTRY_SMALL_MAX,
    }
}

/// What [`entry_read`] gives back: the raw answer and its exit code, or why nothing was said.
pub(crate) type EntrySaid = Result<(Vec<u8>, Option<i32>), &'static str>;

/// One `entry site <code> …` line on the card's gate (DESIGN-site-seat-read-by-card r4 §11.2, r5
/// §12.1): the same card, certificate, known host and one-a-second turn as [`gate_read`], but its
/// answer is not [`clean`]ed (that drops a log's `=`, a JSON's quotes, a PHP error's capitals):
/// the raw bytes, at most [`entry_cap`] and one more, and the exit code, for
/// `site_card_read::read` to read strictly. The line is only ever [`aib_cloud::entryline::line`]'s,
/// from types, never a text from the AI or the page.
pub(crate) fn entry_read(
    data: &Path,
    row: &Row,
    endpoint: &Endpoint,
    site8: &aib_cloud::entryline::Code8,
    ask: &aib_cloud::entryline::EntryAsk,
) -> EntrySaid {
    let (ssh, _) = crate::test_host_web::programs()?;
    entry_read_by(&ssh, data, row, endpoint, site8, ask)
}

/// The body of [`entry_read`] with the ssh program named (a test names its own).
pub(crate) fn entry_read_by(
    ssh: &Path,
    data: &Path,
    row: &Row,
    endpoint: &Endpoint,
    site8: &aib_cloud::entryline::Code8,
    ask: &aib_cloud::entryline::EntryAsk,
) -> EntrySaid {
    let line = aib_cloud::entryline::line(site8, ask).ok_or("invalid_request")?;
    let trusted = data.join(crate::trusted_hosts::DIR);
    let known = trusted.join(KNOWN);
    std::fs::write(&known, format!("ez2host {}\n", endpoint.hostkey)).map_err(|_| "store")?;
    // the card's own key, as gate_read: a customer's sealed one, never the shared one in its place
    let (args, env) = card_ssh(data, row, endpoint, &known, &line, askpass_path())?;
    // one call a second per card, shared with gate_read (the page, a push and a seat alike)
    let at = std::time::Instant::now();
    if !take_turn(&row.id, at) {
        return Err("ez2_too_fast");
    }
    say_env(ssh, &args, entry_cap(ask), &env).ok_or("ez2_timeout")
}

/// [`gate_read`] for a command that takes bytes on stdin (the gate's `site-push-put <code> <sha256>
/// <size>`, IFACE-site-push-host-aibd-001c4-1208 §1): the same card key, certificate, known host
/// and one-a-second turn; `body` (a package aibd packed itself, never from the page or the seat)
/// written whole then closed; stopped at `secs`.
pub(crate) fn gate_put(
    data: &Path,
    row: &Row,
    endpoint: &Endpoint,
    command: &str,
    body: Vec<u8>,
    secs: u64,
) -> Result<(Vec<String>, Option<i32>), &'static str> {
    let (ssh, _) = crate::test_host_web::programs()?;
    let trusted = data.join(crate::trusted_hosts::DIR);
    let known = trusted.join(KNOWN);
    std::fs::write(&known, format!("ez2host {}\n", endpoint.hostkey)).map_err(|_| "store")?;
    let (args, env) = card_ssh(data, row, endpoint, &known, command, askpass_path())?;
    // one call a second per card, as gate_read (its own line: knives-ctlread CR4 anchors there)
    let at = std::time::Instant::now();
    if !take_turn(&row.id, at) {
        return Err("ez2_too_fast");
    }
    let ran =
        crate::site_seat::run_env(&ssh, &args, Some(body), secs, &env).ok_or("ez2_timeout")?;
    if ran.rc.is_none() {
        return Err("ez2_timeout");
    }
    answer_of(&ran.out, ran.rc)
}

const SITE_OPS_ZONES: &str = "site-ops-zones";

/// The platform zone each owner card's gate last answered (`site-ops-zones`), kept so a create
/// plan can say whether the host sets the DNS itself (ebab8 12-02 04:21).
static ZONES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

fn remember_zone(id: &str, zone: &str) {
    let mut z = ZONES.lock().unwrap_or_else(|e| e.into_inner());
    z.retain(|(k, _)| k != id);
    z.push((id.to_owned(), zone.to_owned()));
}

/// The plan name each customer's gate last answered to `plan` (H6: the card's name), kept so
/// the next list can name the card without asking the gate itself ([`listed`]).
static NAMES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Keep `name` (the `plan` answer's: a word, or `"none"`) for `customer`; anything else is not
/// an answer and keeps what was there.
fn remember_name(customer: &str, name: &Value) {
    let Some(n) = name.as_str() else { return };
    let mut z = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    z.retain(|(k, _)| k != customer);
    z.push((customer.to_owned(), n.to_owned()));
}

fn names_known() -> Vec<(String, String)> {
    NAMES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The zone [`remember_zone`] kept for card `id`; none before its gate answered one.
pub fn zone_of(id: &str) -> Option<String> {
    let z = ZONES.lock().unwrap_or_else(|e| e.into_inner());
    z.iter().find(|(k, _)| k == id).map(|(_, v)| v.clone())
}

/// `site-ops-zones`: `zone <domain>`, then (SPEC-custom-domain-fields 6770f r0 1.5) at most one
/// `custom_domain yes|no` (whether this tenant may open its own domain; `None` when the gate
/// does not say). Any other shape is no answer.
fn site_ops_zones(lines: &[String]) -> Option<([&str; 1], Option<bool>)> {
    let (line, custom) = match lines {
        [line] => (line, None),
        [line, c] => match c.as_str() {
            "custom_domain yes" => (line, Some(true)),
            "custom_domain no" => (line, Some(false)),
            _ => return None,
        },
        _ => return None,
    };
    let zone = line.strip_prefix("zone ").filter(|zone| domain_ok(zone))?;
    Some(([zone], custom))
}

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
    let read_zones = req.action == SITE_OPS_ZONES && arg.is_none();
    let line = if read_zones {
        SITE_OPS_ZONES.to_owned()
    } else if let Some(line) = command(&req.action, arg) {
        line
    } else {
        return refuse(StatusCode::BAD_REQUEST, "ez2_action");
    };
    let look_at = (req.action == "site").then(|| req.site.clone()).flatten();
    let out = ACTIONS
        .iter()
        .find(|a| a.name == req.action)
        .map_or(Out::Lines, |a| a.out);
    let data = crate::registry::data_of(&st);
    let card_id = req.id.clone();
    type Look = Option<(Value, Value)>;
    let done = tokio::task::spawn_blocking(
        move || -> Result<(Vec<String>, Look, String), &'static str> {
            let row = load(&data)
                .into_iter()
                .find(|r| r.id == req.id)
                .ok_or("ez2_host_unknown")?;
            if read_zones && row.role != "owner" {
                return Err("ez2_refused");
            }
            if row.expires_at <= now_unix() {
                return Err("ez2_expired");
            }
            let e = endpoint_of(&data).ok_or("ez2_no_endpoint")?;
            let (lines, rc) = gate_read(&data, &row, &e, &line)?;
            if read_zones && rc != Some(0) {
                return Err("ez2_refused");
            }
            if lines.is_empty() {
                Err("ez2_unreachable")
            } else if lines.iter().any(|l| l == "gate_refused") {
                Err(refused_code(&lines))
            } else {
                // F23 / F25: the site as its visitors reach it, only for the main domain the gate
                // itself answered for (ebab8 23:27:55 / 3e53b: never a name only the page sent)
                let web = look_for(look_at, &lines).map(|d| {
                    let (curl, null_device) = crate::platform::system_curl();
                    say(&curl, &web_args(&d, null_device), MAX_ANSWER)
                        .map_or_else(web_stopped, |(o, rc)| web_of(&o, rc))
                });
                Ok((lines, web, row.customer))
            }
        },
    )
    .await
    .unwrap_or(Err("store"));
    match done {
        Ok((lines, web, customer)) => {
            if read_zones {
                return match site_ops_zones(&lines) {
                    Some((zones, custom)) => {
                        remember_zone(&card_id, zones[0]);
                        let mut v = json!({"done": true, "zones": zones});
                        if let Some(c) = custom {
                            v["custom_domain"] = json!(c);
                        }
                        Json(v).into_response()
                    }
                    None => refuse(status_of("ez2_refused"), "ez2_refused"),
                };
            }
            let fields = shaped(out, &lines);
            if let Some(("plan", p)) = &fields {
                remember_name(&customer, &p["name"]);
            }
            let mut v = json!({"done": true, "lines": page_lines(lines)});
            match fields {
                // the page reads the check's fields at the top (ae921 66fd939967)
                Some(("dns_check", Value::Object(m))) => {
                    for (k, f) in m {
                        v[k] = f;
                    }
                }
                Some((k, f)) => v[k] = f,
                None => {}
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
        let mut rows = read_book(&data)?;
        let Some(i) = rows.iter().position(|r| r.id == id) else {
            return Err("ez2_host_unknown");
        };
        let customer = rows.remove(i).customer;
        rows.retain(|r| r.id != id);
        let _ = std::fs::remove_file(cert_file(&data, &id));
        save(&data, &rows).map(|()| customer)
    })
    .await
    .unwrap_or(Err("store"));
    let customer = match gone {
        Ok(c) => c,
        Err(why) => return refuse(status_of(why), why),
    };
    // beside the answer: a stop takes seconds
    let s = st.clone();
    tokio::spawn(async move {
        let s2 = s.clone();
        let _ =
            tokio::task::spawn_blocking(move || crate::site_bind_watch::card_gone(&s2, &customer))
                .await;
        crate::site_seat::changed(&s).await;
    });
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
        let good = blob(1, "ez2s-0123456789abcdef-t", &["ez2:acmetrade:owner"], b"");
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
                blob(2, "ez2s-0123456789abcdef-t", &["ez2:acmetrade:owner"], b""),
                "ez2_code_shape",
            ),
            (
                blob(1, "ez2s-0123456789abcdef-t", &["ez2:acmetrade:owner"], b"x"),
                "ez2_code_shape",
            ),
            (
                blob(
                    1,
                    "ez2s-0123456789abcdef-t",
                    &["ez2:acmetrade:owner", "ez2:x:owner"],
                    b"",
                ),
                "ez2_code_principal",
            ),
            (
                blob(1, "ez2s-0123456789abcdef-t", &["ez2:acmetrade:root"], b""),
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
                blob(1, "u1-test", &["ez2:acmetrade:owner"], b""),
                "ez2_code_key_id",
            ),
            (
                blob(1, "ez2s-0123456789ABCDEF-t", &["ez2:acmetrade:owner"], b""),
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

    fn card(customer: &str, code: &str, key: Option<&str>) -> Row {
        Row {
            id: format!("z_{code}"),
            code: code.into(),
            customer: customer.into(),
            role: "owner".into(),
            key_id: "k".into(),
            expires_at: TO,
            ca_fp: CA.into(),
            key: key.map(str::to_owned),
        }
    }

    /// PLAN-onekey-per-customer T6: the code's customer decides the key. Its own key when it has
    /// one; else the shared key only for a customer already on it; a key on another customer's
    /// card is a hint refused; expired, known and shape as before.
    #[test]
    fn only_this_machines_unexpired_new_code_is_taken() {
        let other = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3 aib-ez2host";
        let mine_own = |c: &str| (c == "sonar").then(|| MINE.to_owned());
        let other_own = |c: &str| (c == "sonar").then(|| other.to_owned());
        let no_own = |_: &str| None;
        fn keys<'a>(shared: Option<&str>, own: &'a dyn Fn(&str) -> Option<String>) -> Keys<'a> {
            Keys {
                shared: shared.map(str::to_owned),
                own,
            }
        }
        let earlier = card("sonar", "0000000000000001", None);
        // 1. its own key: taken, the card on that key
        let (c, name) = check(CERT, &keys(None, &mine_own), FROM + 10, &[]).unwrap();
        assert_eq!(c.customer, "sonar");
        assert_eq!(name, "ez2host-sonar_ed25519", "reason: own_key_not_named");
        // T7: a renewal on its own key beside its earlier card (the same key, the same customer)
        let renewed = card("sonar", "0000000000000009", Some("ez2host-sonar_ed25519"));
        let (_, name) = check(CERT, &keys(None, &mine_own), FROM, &[renewed]).unwrap();
        assert_eq!(name, "ez2host-sonar_ed25519", "reason: renewal_refused");
        assert_eq!(
            check(
                CERT,
                &keys(Some(MINE), &other_own),
                FROM,
                std::slice::from_ref(&earlier)
            )
            .err(),
            Some("ez2_code_not_this_machine"),
            "reason: own_key_not_compared"
        );
        // 2. the shared key: a customer already on it renews; a new customer does not
        let (_, name) = check(
            CERT,
            &keys(Some(MINE), &no_own),
            FROM,
            std::slice::from_ref(&earlier),
        )
        .unwrap();
        assert_eq!(name, KEY, "reason: renewal_on_shared_refused");
        assert_eq!(
            check(
                CERT,
                &keys(Some(other), &no_own),
                FROM,
                std::slice::from_ref(&earlier)
            )
            .err(),
            Some("ez2_code_not_this_machine")
        );
        assert_eq!(
            check(CERT, &keys(Some(MINE), &no_own), FROM, &[]).err(),
            Some("ez2_key_need_own"),
            "reason: new_customer_on_shared"
        );
        // ...nor does one whose only cards are another customer's on the shared key, or its own
        // card on its own key (both halves of "this customer, on the shared key")
        let acme_shared = card("acme", "0000000000000004", None);
        let own_name = crate::sealed_key::key_name("sonar").unwrap();
        let sonar_own = card("sonar", "0000000000000005", Some(&own_name));
        for have in [acme_shared, sonar_own] {
            assert_eq!(
                check(
                    CERT,
                    &keys(Some(MINE), &no_own),
                    FROM,
                    std::slice::from_ref(&have)
                )
                .err(),
                Some("ez2_key_need_own"),
                "reason: new_customer_on_shared {}",
                have.customer
            );
        }
        assert_eq!(
            check(
                CERT,
                &keys(None, &no_own),
                FROM,
                std::slice::from_ref(&earlier)
            )
            .err(),
            Some("ez2_code_not_this_machine")
        );
        // 3. the key on another customer's card
        let acme = card("acme", "0000000000000002", Some(KEY));
        assert_eq!(
            check(
                CERT,
                &keys(Some(MINE), &no_own),
                FROM,
                &[earlier.clone(), acme]
            )
            .err(),
            Some("ez2_key_other_customer"),
            "reason: other_customer_key"
        );
        // expired, known, shape
        assert_eq!(
            check(CERT, &keys(None, &mine_own), TO, &[]).err(),
            Some("ez2_code_expired"),
            "reason: expired"
        );
        let had = card("sonar", "a761b1f2e8f7082a", None);
        assert_eq!(
            check(CERT, &keys(None, &mine_own), FROM, &[had]).err(),
            Some("ez2_code_known")
        );
        assert_eq!(
            check(&"A".repeat(5000), &keys(None, &mine_own), FROM, &[]).err(),
            Some("ez2_code_shape")
        );
    }

    /// PLAN-onekey-per-customer T3 / K5: a card on a customer's key connects with that key,
    /// sealed (askpass, post-quantum), never with the shared key; its seal gone, nothing runs
    /// and the shared key is not used in its place.
    #[test]
    fn a_card_on_its_own_key_connects_with_it_or_not_at_all() {
        let d = tempfile::tempdir().unwrap();
        let data = d.path();
        let trusted = data.join(crate::trusted_hosts::DIR);
        std::fs::create_dir_all(&trusted).unwrap();
        let own = card("sonar", "c1", Some("ez2host-sonar_ed25519"));
        let shared = card("sonar", "c2", None);
        let fake_askpass = Some(data.join("aib-askpass"));
        let known = trusted.join(KNOWN);
        let e = Endpoint {
            addr: "127.0.0.1".parse().unwrap(),
            port: 9,
            hostkey:
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3"
                    .into(),
        };
        // no seal: refused before any ssh, the shared key never asked instead
        assert_eq!(
            card_ssh(data, &own, &e, &known, "status", fake_askpass.clone()).err(),
            Some("ez2_key_unsealed"),
            "reason: unsealed_key_run"
        );
        if crate::test_host_web::programs().is_ok() {
            assert_eq!(
                gate_read(data, &own, &e, "status").err(),
                Some("ez2_key_unsealed"),
                "reason: unsealed_key_run"
            );
        }
        // nor by the card's site lines (a read, a login): no ssh is started to say so
        let site8 = aib_cloud::entryline::Code8::new("abcd2345").expect("code");
        let ask = aib_cloud::entryline::EntryAsk::Status;
        let no_ssh = data.join("no-ssh-here");
        assert_eq!(
            entry_read_by(&no_ssh, data, &own, &e, &site8, &ask).err(),
            Some("ez2_key_unsealed"),
            "reason: entry_on_another_key"
        );
        // sealed, but no aib-askpass beside aibd: refused too
        let (s, k) = (
            crate::sealed_key::tests::FakeSealer::default(),
            crate::sealed_key::tests::FakeKeygen::default(),
        );
        crate::sealed_key::ensure_customer_key(&trusted, "sonar", &s, &k).unwrap();
        assert_eq!(
            card_ssh(data, &own, &e, &known, "status", None).err(),
            Some("ez2_askpass_missing"),
            "reason: run_without_askpass"
        );
        // the shared key's card needs nothing more
        let (b, env) = card_ssh(data, &shared, &e, &known, "status", None).unwrap();
        assert!(env.is_empty(), "reason: shared_key_env");
        // the card's own key, sealed, askpass in its environment
        let (a, env) = card_ssh(data, &own, &e, &known, "status", fake_askpass.clone()).unwrap();
        let has = |a: &[String], o: &str| a.windows(2).any(|w| w[0] == "-o" && w[1] == o);
        assert!(
            env.iter().any(|(k, v)| *k == "SSH_ASKPASS"
                && Some(v)
                    == fake_askpass
                        .as_ref()
                        .map(|p| p.as_os_str().to_owned())
                        .as_ref()),
            "reason: askpass_not_set"
        );
        assert!(
            env.iter()
                .any(|(k, v)| *k == "SSH_ASKPASS_REQUIRE" && v == "force"),
            "reason: askpass_not_forced"
        );
        let own_file = trusted.join("ez2host-sonar_ed25519");
        assert!(
            has(
                &a,
                &format!(
                    "IdentityFile={}",
                    crate::trusted_hosts::ssh_quoted(&own_file)
                )
            ),
            "reason: card_key_not_offered"
        );
        assert!(
            has(
                &a,
                &format!("KexAlgorithms={}", crate::trusted_hosts::PQ_KEX)
            ),
            "reason: sealed_args_not_used"
        );
        assert!(has(&a, "BatchMode=no"), "reason: sealed_args_not_used");
        assert!(has(&b, "BatchMode=yes") && !b.iter().any(|w| w.starts_with("KexAlgorithms")));
        let shared_file = trusted.join(KEY);
        assert!(
            has(
                &b,
                &format!(
                    "IdentityFile={}",
                    crate::trusted_hosts::ssh_quoted(&shared_file)
                )
            ),
            "reason: shared_card_key"
        );
    }

    /// PLAN-onekey-per-customer T8: a card with no key is on the shared key; a card naming
    /// another customer's key, or a name of another shape, makes the book unreadable, never
    /// an empty book.
    #[test]
    fn a_card_names_its_own_customers_key_or_the_book_is_refused() {
        assert_eq!(row_key(&card("sonar", "c1", None)), Ok(KEY.to_owned()));
        assert_eq!(row_key(&card("sonar", "c1", Some(KEY))), Ok(KEY.to_owned()));
        assert_eq!(
            row_key(&card("sonar", "c1", Some("ez2host-sonar_ed25519"))),
            Ok("ez2host-sonar_ed25519".to_owned())
        );
        for bad in [
            "ez2host-acme_ed25519",
            "../x",
            "delegate_ed25519",
            "ez2host-sonar",
        ] {
            assert_eq!(
                row_key(&card("sonar", "c1", Some(bad))),
                Err("ez2_card_key"),
                "reason: card_key_not_checked {bad}"
            );
        }
        let d = tempfile::tempdir().unwrap();
        assert_eq!(
            read_book(d.path()),
            Ok(Vec::new()),
            "reason: no_book_not_empty"
        );
        let good = vec![
            card("sonar", "c1", None),
            card("acme", "c2", Some("ez2host-acme_ed25519")),
        ];
        save(d.path(), &good).unwrap();
        assert_eq!(read_book(d.path()).unwrap(), good);
        save(
            d.path(),
            &[card("sonar", "c1", Some("ez2host-acme_ed25519"))],
        )
        .unwrap();
        assert_eq!(
            read_book(d.path()),
            Err("ez2_book_unreadable"),
            "reason: book_bad_key_read"
        );
        std::fs::write(dir(d.path()).join(BOOK), "not json").unwrap();
        assert_eq!(
            read_book(d.path()),
            Err("ez2_book_unreadable"),
            "reason: book_bad_read_as_empty"
        );
    }

    #[test]
    fn the_card_carries_no_address_account_or_host_key() {
        let r = Row {
            id: "z_a761b1f2e8f7082a".into(),
            code: "a761b1f2e8f7082a".into(),
            customer: "acmetrade".into(),
            role: "owner".into(),
            key_id: "ez2s-a761b1f2e8f7082a-test".into(),
            expires_at: TO,
            ca_fp: CA.into(),
            key: None,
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
        let (out, rc) = say(&ssh, &args, MAX_ANSWER).expect("reason: ssh_stopped_at_limit");
        assert_eq!(
            (clean(&out), rc),
            (vec![], Some(255)),
            "reason: unreachable_not_ssh"
        );
        // and that answer is not known, never the gate's no: a site seat goes on (aeb5c / 5b560
        // 12-11: one such round stopped a site seat as ez2_refused)
        assert_eq!(
            gate_said(&clean(&out), rc),
            Err("ez2_unreachable"),
            "reason: unreached_host_read_as_refused"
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

    /// ebab8 12-02 04:21: the zone a card's gate answered is kept per card, the newest wins,
    /// and a card never read has none (its plan keeps the A + TXT words).
    #[test]
    fn each_card_keeps_the_zone_its_gate_answered() {
        assert_eq!(zone_of("ez2s-zone-never-read"), None, "reason: unread_none");
        remember_zone("ez2s-zone-a", "one.example");
        remember_zone("ez2s-zone-b", "two.example");
        remember_zone("ez2s-zone-a", "three.example");
        assert_eq!(
            zone_of("ez2s-zone-a").as_deref(),
            Some("three.example"),
            "reason: newest"
        );
        assert_eq!(
            zone_of("ez2s-zone-b").as_deref(),
            Some("two.example"),
            "reason: per_card"
        );
    }

    /// 6770f r0 3: the DNS check's lines become the page's booleans, in the gate's order only;
    /// a long custom domain is a `site` argument of this action (not of `site`).
    #[test]
    fn the_dns_check_lines_become_the_page_s_fields() {
        let all =
            "domain own.example\nstate waiting_dns\ntxt_ok no\ntxt_why one_resolver\na_ok no\n\
                   a_names_missing www.own.example\nready no\nlive no\nchecked_at 1764650000\n";
        assert_eq!(
            dns_check_of(&ls(all)),
            Some(json!({
                "domain": "own.example", "state": "waiting_dns", "txt_ok": false,
                "txt_why": "one_resolver", "a_ok": false, "a_names_missing": ["www.own.example"],
                "ready": false, "live": false, "checked_at": 1_764_650_000u64,
            })),
            "reason: dns_check_read"
        );
        let ok = "domain own.example\nstate running\ntxt_ok yes\na_ok yes\nready yes\nlive yes\nchecked_at 1764650000\n";
        assert_eq!(
            dns_check_of(&ls(ok)).map(|v| (v["txt_ok"].clone(), v["live"].clone())),
            Some((json!(true), json!(true))),
            "reason: dns_check_all_yes"
        );
        for (why, bad) in [
            (
                "why_when_ok",
                ok.replacen("txt_ok yes\n", "txt_ok yes\ntxt_why missing\n", 1),
            ),
            ("no_why_when_no", ok.replacen("txt_ok yes", "txt_ok no", 1)),
            ("why_unknown", all.replacen("one_resolver", "gone", 1)),
            (
                "order",
                ok.replacen("a_ok yes\nready yes", "ready yes\na_ok yes", 1),
            ),
            (
                "state_other",
                ok.replacen("state running", "state stopped", 1),
            ),
            ("extra", format!("{ok}x y\n")),
            ("checked_zero", ok.replacen("1764650000", "01764650000", 1)),
            ("bool_word", ok.replacen("live yes", "live true", 1)),
        ] {
            assert_eq!(dns_check_of(&ls(&bad)), None, "reason: {why}");
        }
        let long = format!("{}.example", "a".repeat(60));
        assert_eq!(
            command("site-dns-check", Some(&long)),
            Some(format!("site-dns-check {long}")),
            "reason: dns_check_long_domain"
        );
        assert_eq!(command("site", Some(&long)), None, "reason: site_still_47");
        assert_eq!(
            command("site-dns-check", None),
            None,
            "reason: dns_check_needs_domain"
        );
    }

    /// 6770f r0 1.4: `gate_refused` then `code <x>` gives the page that code when it is one of
    /// the listed ones; another code, a code not right after, or none is the one refusal.
    #[test]
    fn a_refusal_s_listed_code_reaches_the_page() {
        let r = |t: &str| refused_code(&ls(t));
        assert_eq!(
            r("gate_refused\ncode domain_taken\n"),
            "domain_taken",
            "reason: listed"
        );
        assert_eq!(
            r("gate_refused\ncode too_fast\n"),
            "ez2_too_fast",
            "reason: too_fast_page_word"
        );
        for (t, why) in [
            ("gate_refused\n", "reason: no_code"),
            (
                "gate_refused\ncode owner_not_registered\n",
                "reason: not_listed",
            ),
            ("code domain_taken\ngate_refused\n", "reason: code_before"),
            (
                "gate_refused\nx\ncode domain_taken\n",
                "reason: code_not_next",
            ),
            (
                "gate_refused\ncode domain_taken extra\n",
                "reason: code_extra_word",
            ),
        ] {
            assert_eq!(r(t), "ez2_refused", "{why}");
        }
        assert_eq!(
            status_of("domain_taken"),
            StatusCode::CONFLICT,
            "reason: listed_conflict"
        );
    }

    #[test]
    fn the_site_zone_reply_is_a_single_valid_domain() {
        assert_eq!(
            site_ops_zones(&["zone example.com".into()]),
            Some((["example.com"], None))
        );
        // 6770f r0 1.5: one more line says whether the tenant may open its own domain
        for (c, want) in [("custom_domain yes", true), ("custom_domain no", false)] {
            assert_eq!(
                site_ops_zones(&["zone example.com".into(), c.into()]),
                Some((["example.com"], Some(want))),
                "reason: zones_custom_domain {c}"
            );
        }
        for bad in [
            vec![],
            vec!["zone Example.com".into()],
            vec!["zone example.com extra".into()],
            vec!["zone example.com".into(), "zone another.example".into()],
            vec!["gate_refused".into()],
            vec!["zone example.com".into(), "custom_domain maybe".into()],
            vec!["custom_domain yes".into(), "zone example.com".into()],
            vec![
                "zone example.com".into(),
                "custom_domain yes".into(),
                "custom_domain yes".into(),
            ],
        ] {
            assert_eq!(site_ops_zones(&bad), None);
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
                "site",
                "site-dns-check"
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

    /// The push refusals aibd passes on are the host's closed list, both ways: a word the host
    /// added and aibd does not list (or one aibd lists the host dropped) turns this red; each one
    /// reaches the page as itself after `gate_refused`.
    #[test]
    fn push_refusals_are_the_host_s_list() {
        let text = include_str!("../../aib-cloud-host/fixtures/site-ops/push-refusals.txt");
        let mut host: Vec<&str> = text.lines().collect();
        let mut ours = push_codes();
        host.sort_unstable();
        ours.sort_unstable();
        assert_eq!(ours, host);
        for w in &host {
            let lines = vec!["gate_refused".to_owned(), format!("code {w}")];
            assert_eq!(refused_code(&lines), *w);
        }
        let lines = vec!["gate_refused".to_owned(), "code push_made_up".to_owned()];
        assert_eq!(refused_code(&lines), "ez2_refused");
    }

    #[test]
    fn the_archive_lines_give_rows_their_code_and_button() {
        let v = sites_of(&ls(
            "site blog.example.com stopped\nsite shop.example.com running\nsite new.example.com running\n\
             archive blog.example.com qrst6723 no\narchive shop.example.com abcd2345 yes\n\
             archive shop.example.com zzzz7777 yes\narchive new.example.com ABCD2345 yes\n\
             archive gone.example.com bcde3456 yes\n",
        ));
        assert_eq!(
            v,
            json!([
                {"domain": "blog.example.com", "state": "stopped", "site_code": "qrst6723", "can_archive": false},
                {"domain": "shop.example.com", "state": "running", "site_code": "abcd2345", "can_archive": true},
                {"domain": "new.example.com", "state": "running"},
            ]),
            "reason: sites_can_archive_rows"
        );
    }

    /// f163c M1: the gate's own owner `sites` answer (its gate.rs test pins the same file,
    /// fixtures/site-ops/README.md) gives the archived site its code and can_remove.
    #[test]
    fn the_gate_s_own_sites_answer_gives_can_remove() {
        let v = sites_of(&clean(
            include_str!("../../aib-cloud-host/fixtures/site-ops/sites-owner.txt").as_bytes(),
        ));
        assert_eq!(
            v,
            json!([
                {"domain": "blog.example.com", "state": "stopped", "site_code": "qrst6723", "can_archive": false, "can_remove": true},
                {"domain": "shop.example.com", "state": "running", "site_code": "abcd2345", "can_archive": true},
            ]),
            "reason: gate_sites_can_remove"
        );
    }

    /// The host's `mask` lines reach the page in no form: not in a row, not among the lines.
    #[test]
    fn the_mask_lines_never_reach_the_page() {
        let l = ls(
            "site a.example.com running\nsite b.example.com running\nmask a.example.com ok 42\n\
             mask b.example.com fail mask_userns_open 700\n",
        );
        let (_, rows) = shaped(Out::Sites, &l).expect("sites");
        assert_eq!(rows.as_array().map(Vec::len), Some(2));
        assert!(!rows.to_string().contains("mask"), "reason: mask_in_row");
        assert_eq!(
            page_lines(l),
            ["site a.example.com running", "site b.example.com running"],
            "reason: mask_in_lines"
        );
    }

    /// ebab8 12:20 / 6770f 12:4x: `golive <domain> <code> yes|no` gives can_golive the way
    /// remove gives can_remove: yes only on yes, once per row, the row's own code only, a bad
    /// word or another code left out (the page then shows go-live as not open yet)
    #[test]
    fn the_golive_line_gives_can_golive_only_on_yes() {
        let v = sites_of(&ls(
            "site own.example.com running\nsite two.example.com running\nsite old.example.com running\n\
             golive own.example.com abcd2345 yes\ngolive own.example.com abcd2345 no\n\
             golive two.example.com efgh2345 no\ngolive old.example.com mnop2345 maybe\n\
             golive zzz.example.com qrst6723 yes\n",
        ));
        assert_eq!(
            v,
            json!([
                {"domain": "own.example.com", "state": "running", "site_code": "abcd2345", "can_golive": true},
                {"domain": "two.example.com", "state": "running", "site_code": "efgh2345", "can_golive": false},
                {"domain": "old.example.com", "state": "running"},
            ]),
            "reason: sites_can_golive_rows"
        );
        let v = sites_of(&ls(
            "site own.example.com running\narchive own.example.com abcd2345 yes\n\
             golive own.example.com zzzz2345 yes\n",
        ));
        assert_eq!(
            v,
            json!([{"domain": "own.example.com", "state": "running", "site_code": "abcd2345", "can_archive": true}]),
            "reason: golive_other_code_left_out"
        );
    }

    /// A seat is opened on a site only as the card's own list names it.
    #[test]
    fn a_site_is_bound_only_as_its_cards_list_names_it() {
        let l = |t: &[&str]| t.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        let list = l(&[
            "site a.example running",
            "site b.example stopped",
            "site c.example running",
            "archive a.example abcd2345 yes",
            "archive b.example qrst6723 no",
        ]);
        assert_eq!(site_in(&list, "abcd2345"), Ok("a.example".into()));
        assert_eq!(site_in(&list, "qrst6723"), Err("site_stopped"));
        assert_eq!(
            site_in(&list, "zzzz2345"),
            Err("site_not_on_card"),
            "reason: site_of_nobody"
        );
        assert_eq!(site_in(&[], "abcd2345"), Err("site_not_on_card"));
        // the card asked for must be an unexpired owner card, and no other one stands in for it
        let d = tempfile::tempdir().unwrap();
        let far = now_unix() + 3600;
        test_cards(
            d.path(),
            &[
                ("z_old", "t-a", "owner", 1),
                ("z_view", "t-a", "viewer", far),
                ("z_b", "t-b", "owner", far),
            ],
        );
        let on = |card: &str| site_on_card(d.path(), card, "abcd2345");
        assert_eq!(
            on("z_old"),
            Err("site_card_expired"),
            "reason: expired_card"
        );
        assert_eq!(
            on("z_view"),
            Err("ez2_no_owner_card"),
            "reason: viewer_card"
        );
        assert_eq!(on("z_none"), Err("ez2_no_owner_card"));
        // a host that cannot be reached is never a yes
        assert!(on("z_b").is_err(), "reason: unread_host_bound");
    }

    /// A card call's answer: only the gate's own `gate_refused` is a no; an exit that is not 0
    /// without it is not known; exit 0 and nothing said is a list with no site (aeb5c / 5b560 12-11).
    #[test]
    fn only_the_gates_own_refusal_is_a_no() {
        let l = |t: &str| t.lines().map(String::from).collect::<Vec<_>>();
        for (lines, rc, want, why) in [
            // lines but a bad exit and no refusal: not known, the seat goes on
            (
                "site abcd2345 a.example",
                Some(1),
                Err("ez2_unreachable"),
                "reason: bad_exit_refused",
            ),
            (
                "site abcd2345 a.ex",
                Some(255),
                Err("ez2_unreachable"),
                "reason: bad_exit_refused",
            ),
            // nothing said (ssh did not reach the gate): not known, the seat goes on
            (
                "",
                Some(255),
                Err("ez2_unreachable"),
                "reason: ssh_failure_refused",
            ),
            ("", None, Err("ez2_unreachable"), "reason: killed_refused"),
            // exit 0, nothing said: the gate's list of a card with no site (aeb5c M1)
            ("", Some(0), Ok(()), "reason: empty_list_unreachable"),
            // the gate's own no, its code not one listed: a no all the same, the seat is stopped
            (
                "gate_refused\ncode made_up_word",
                Some(2),
                Err("ez2_refused"),
                "reason: refusal_unlisted_not_a_no",
            ),
            (
                "gate_refused",
                Some(2),
                Err("ez2_refused"),
                "reason: refusal_not_a_no",
            ),
            (
                "gate_refused\ncode not_registered",
                Some(1),
                Err("not_registered"),
                "reason: refusal_code_lost",
            ),
            (
                "gate_refused\ncode not_registered",
                Some(0),
                Err("not_registered"),
                "reason: refusal_with_0_taken",
            ),
            (
                "site abcd2345 a.example",
                Some(0),
                Ok(()),
                "reason: list_refused",
            ),
        ] {
            assert_eq!(gate_said(&l(lines), rc), want, "{why}");
        }
    }

    /// Two customers' live cards: each customer's sites go through its own, the longer one while a
    /// code is renewed; an expired customer is told so and never served by the other's card.
    #[test]
    fn a_customers_calls_take_that_customers_card() {
        let d = tempfile::tempdir().unwrap();
        test_cards(
            d.path(),
            &[
                ("z_b", "t-b", "owner", 9000),
                ("z_a1", "t-a", "owner", 200),
                ("z_a2", "t-a", "owner", 500),
                ("z_a3", "t-a", "viewer", 9000),
                ("z_c", "t-c", "owner", 100),
            ],
        );
        let of = |c: &str, now: u64| card_of(d.path(), c, now).map(|r| r.id);
        assert_eq!(of("t-a", 150), Ok("z_a2".into()), "reason: card_of_renewal");
        assert_eq!(of("t-b", 150), Ok("z_b".into()), "reason: card_of_other");
        assert_eq!(
            of("t-a", 500),
            Err("site_card_expired"),
            "reason: lent_card"
        );
        assert_eq!(of("t-c", 150), Err("site_card_expired"));
        assert_eq!(of("t-d", 150), Err("ez2_no_owner_card"));
    }

    /// ebab8 12-02 05:36 B: `remove <domain> <code> yes|no` gives can_remove like archive gives
    /// can_archive; a remove line with another code than the row's, a second one, or a bad
    /// word is left out. A: `stopped_in` names a stopped row by its code only.
    #[test]
    fn the_remove_line_gives_can_remove_and_stopped_rows_are_found() {
        let v = sites_of(&ls(
            "site blog.example.com stopped\nsite shop.example.com running\nsite old.example.com stopped\n\
             archive blog.example.com qrst6723 no\narchive shop.example.com abcd2345 yes\n\
             remove blog.example.com qrst6723 yes\nremove blog.example.com qrst6723 no\n\
             remove shop.example.com zzzz2345 yes\nremove old.example.com mnop2345 maybe\n",
        ));
        assert_eq!(
            v,
            json!([
                {"domain": "blog.example.com", "state": "stopped", "site_code": "qrst6723", "can_archive": false, "can_remove": true},
                {"domain": "shop.example.com", "state": "running", "site_code": "abcd2345", "can_archive": true},
                {"domain": "old.example.com", "state": "stopped"},
            ]),
            "reason: sites_can_remove_rows"
        );
        let v = sites_of(&ls(
            "site old.example.com stopped\nremove old.example.com mnop2345 no\n",
        ));
        assert_eq!(
            v,
            json!([{"domain": "old.example.com", "state": "stopped", "site_code": "mnop2345", "can_remove": false}]),
            "reason: remove_line_alone"
        );
        let codes = |c: &[&str]| c.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let rows = sites_of(&ls(
            "site blog.example.com stopped\nsite shop.example.com running\n\
             archive blog.example.com qrst6723 no\narchive shop.example.com abcd2345 yes\n",
        ));
        assert!(
            stopped_in(&rows, &codes(&["qrst6723"])),
            "reason: stopped_found"
        );
        assert!(
            !stopped_in(&rows, &codes(&["abcd2345", "zzzz2345"])),
            "reason: running_or_unknown_not_stopped"
        );
    }

    /// F2 (DECISION-council-ez2scope §3; 6770f shapes §2): the gate's `site` lines become the
    /// card's rows; a state not running / stopped is `unknown`; a domain twice is left out; a line
    /// naming no domain of the gate's shape is a row with no domain and no button (ebab8 12-02
    /// 12:48: never dropped without a word)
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
                {"state": "unknown", "unreadable": true},
                {"state": "unknown", "unreadable": true},
                {"state": "unknown", "unreadable": true},
            ]),
            "reason: sites_rows"
        );
        // the gate's longest domain is 47: one more is not a domain it sends
        let d47 = format!("{}.example.com", "a".repeat(35));
        let v = sites_of(&ls(&format!("site {d47} running\nsite a{d47} running\n")));
        assert_eq!(
            (
                v.as_array().map(Vec::len),
                &v[0]["domain"],
                &v[1]["unreadable"],
                v[1].get("domain")
            ),
            (Some(2), &json!(d47), &json!(true), None),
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
                "plan 320000000000\nterm 2028-11-11\nsites 3\nname pro\nmem 4294967296\ncpu 2000\n",
                json!({"name": "pro", "disk_cap": 320000000000u64, "mem_cap": 4294967296u64, "cpu_cap": 2000u64, "term": "2028-11-11", "sites": 3}),
            ),
            (
                "plan none\nterm 2028-11-11\nsites 3\nname none\nmem none\ncpu none\n",
                json!({"name": "none", "disk_cap": "none", "mem_cap": "none", "cpu_cap": "none", "term": "2028-11-11", "sites": 3}),
            ),
            (
                "plan 320000000000\nterm none\nsites 3\n",
                json!({"name": null, "disk_cap": 320000000000u64, "mem_cap": null, "cpu_cap": null, "term": "none", "sites": 3}),
            ),
            (
                "plan none\nterm none\nsites 0\n",
                json!({"name": null, "disk_cap": "none", "mem_cap": null, "cpu_cap": null, "term": "none", "sites": 0}),
            ),
            (
                "plan 1e3\nterm 2028-1-1\nsites none\nmem -1\ncpu abc\n",
                json!({"name": null, "disk_cap": null, "mem_cap": null, "cpu_cap": null, "term": null, "sites": null}),
            ),
            (
                "",
                json!({"name": null, "disk_cap": null, "mem_cap": null, "cpu_cap": null, "term": null, "sites": null}),
            ),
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
            (Out::Sites, grouped(sites_of(&l))),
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

    /// The page's site rows say their main domain, by the public suffix list.
    #[test]
    fn the_site_rows_say_their_main_domain() {
        for (d, want) in [
            ("example.com", Some("example.com")),
            ("a.b.example.com", Some("example.com")),
            ("example.com.tw", Some("example.com.tw")),
            ("shop.example.com.tw", Some("example.com.tw")),
            ("com.tw", None),
        ] {
            assert_eq!(
                main_domain(d).as_deref(),
                want,
                "reason: main_domain_by_suffix {d}"
            );
        }
        let l = ls("site shop.example.com.tw running\nsite 10.0.3.5 running\n");
        let (_, v) = shaped(Out::Sites, &l).expect("sites");
        assert_eq!(v[0]["main"], "example.com.tw", "reason: main_domain_on_row");
        assert!(v[1].get("main").is_none(), "reason: main_domain_unreadable");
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
        let ip = sites_of(&ls("site 10.0.3.5 running\n"));
        assert_eq!(
            ip,
            json!([{"state": "unknown", "unreadable": true}]),
            "reason: ip_shape"
        );
        assert!(!ip.to_string().contains("10.0.3"), "reason: ip_never_shown");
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
        assert_eq!(clean(&b"a\n".repeat(600)).len(), MAX_LINES);
        // the plan's name keeps its capitals; no other line does (08de5 12-02, Andy 02:28)
        assert_eq!(
            clean(b"name Max\nsite Shop.EXAMPLE.com\nxname Max\n"),
            ["name Max", "site hop..com", "xname ax"],
            "reason: capitals_only_on_the_name_line"
        );
        // 6770f r0 1.2 (custom domain): the TXT value keeps its base64url capitals, dns_names
        // its commas, a 253 long domain its whole length; other lines as before
        let long = format!(
            "{}.{}.{}.{}",
            "a".repeat(63),
            "b".repeat(63),
            "c".repeat(63),
            "d".repeat(61)
        );
        assert_eq!(long.len(), 253);
        let text = format!(
            "verify_txt_value Ab-9_zQ\ndns_names own.example,www.own.example\ntarget {long}\n\
             site {long} running\nsite_code AbcD\n"
        );
        assert_eq!(
            clean(text.as_bytes()),
            [
                "verify_txt_value Ab-9_zQ".to_owned(),
                "dns_names own.example,www.own.example".to_owned(),
                format!("target {long}"),
                format!("site {}", &long[..75]),
                "site_code bc".to_owned(),
            ],
            "reason: custom_domain_lines_kept"
        );
        // 3e53b 02:3x: the name line still loses bidi controls and CJK
        assert_eq!(
            clean("name Pr\u{202e}o\u{4e2d}\u{200b}\n".as_bytes()),
            ["name Pro"],
            "reason: name_line_keeps_ascii_only"
        );
        assert_eq!(
            plan_of(&clean(
                b"plan 256000000000\nname START\nmem 17179869184\ncpu 8000\n"
            ))["name"],
            "START",
            "reason: plan_name_keeps_capitals"
        );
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
            customer: "acmetrade".into(),
            role: "owner".into(),
            key_id: "ez2s-0123456789abcdef-t".into(),
            expires_at: TO,
            ca_fp: CA.into(),
            key: None,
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

    /// ebab8 12:42 item four (fc7f9 saw it): a plan's most sites, every line at its longest,
    /// comes back whole; one line or one byte past the limit is `too_long`, never a cut list
    #[test]
    fn a_full_plan_of_sites_is_read_whole_and_past_the_limit_is_said() {
        // 100 sites (site_operation_quota), each 4 lines, each domain 47 characters (the longest
        // domain_ok takes, so the longest row sites_of keeps)
        let mut text = String::new();
        for i in 0..100 {
            let domain = format!("s{i:03}{}.example.com", "a".repeat(31));
            assert!(
                domain.len() == 47 && domain_ok(&domain),
                "reason: longest_domain"
            );
            let code = format!(
                "ab{}{}cdef",
                (b'a' + (i / 26) as u8) as char,
                (b'a' + (i % 26) as u8) as char
            );
            text.push_str(&format!("site {domain} running\n"));
            text.push_str(&format!("archive {domain} {code} no\n"));
            text.push_str(&format!("remove {domain} {code} yes\n"));
            text.push_str(&format!("golive {domain} {code} no\n"));
        }
        assert!(!too_long(text.as_bytes()), "reason: full_plan_fits");
        let lines = clean(text.as_bytes());
        assert_eq!(lines.len(), 400, "reason: full_plan_every_line_kept");
        let rows = sites_of(&lines);
        assert_eq!(
            rows.as_array().map(Vec::len),
            Some(100),
            "reason: full_plan_every_site_row"
        );
        assert_eq!(
            (
                &rows[99]["site_code"],
                &rows[99]["can_remove"],
                &rows[99]["can_golive"]
            ),
            (&json!("abdvcdef"), &json!(true), &json!(false)),
            "reason: full_plan_last_row_whole"
        );
        assert_eq!(
            lines.last().map(String::as_str),
            Some(format!("golive s099{}.example.com abdvcdef no", "a".repeat(31)).as_str()),
            "reason: full_plan_last_line_whole"
        );
        // lines: MAX_LINES is kept, one more is said
        assert!(
            !too_long(&b"a\n".repeat(MAX_LINES)),
            "reason: max_lines_fits"
        );
        assert!(
            too_long(&b"a\n".repeat(MAX_LINES + 1)),
            "reason: one_line_over_said"
        );
        // bytes: MAX_ANSWER is kept, one more is said (in few lines, so only the bytes count)
        let n = MAX_ANSWER as usize;
        assert!(!too_long(&vec![b'a'; n]), "reason: max_bytes_fits");
        assert!(too_long(&vec![b'a'; n + 1]), "reason: one_byte_over_said");
        assert_eq!(
            answer_of(&b"a\n".repeat(MAX_LINES + 1), Some(0)),
            Err("ez2_answer_too_long"),
            "reason: gate_read_says_too_long"
        );
        assert_eq!(
            answer_of(b"site a.example running\n", Some(0)),
            Ok((vec!["site a.example running".to_string()], Some(0))),
            "reason: gate_read_short_answer"
        );
        assert_eq!(
            status_of("ez2_answer_too_long"),
            StatusCode::CONFLICT,
            "reason: too_long_is_conflict"
        );
    }

    /// `say` reads one byte past [`MAX_ANSWER`], so a longer answer is seen as longer (with only
    /// MAX_ANSWER read it would look exactly full and pass)
    #[cfg(unix)]
    #[test]
    fn say_reads_one_byte_past_the_limit() {
        // like ssh: SIGPIPE ignored, 1 MB (past the pipe's buffer), then still running; say must
        // stop it once it has read past the limit, not wait out RUN_SECS (f163c / 3e53b 12:48 L1)
        let args = [
            "-c".to_string(),
            "trap '' PIPE; /usr/bin/head -c 1048576 /dev/zero; exec /bin/sleep 30".to_string(),
        ];
        let t0 = std::time::Instant::now();
        let (out, _) =
            say(Path::new("/bin/sh"), &args, MAX_ANSWER).expect("reason: stopped_not_timed_out");
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(10),
            "reason: stopped_once_full {:?}",
            t0.elapsed()
        );
        assert_eq!(out.len() as u64, MAX_ANSWER + 1, "reason: read_one_past");
        assert!(too_long(&out), "reason: past_limit_said");
        let args = [
            "-c".to_string(),
            "printf 'site a.example running\\n'".to_string(),
        ];
        let (out, rc) = say(Path::new("/bin/sh"), &args, MAX_ANSWER).expect("reason: sh_ran");
        assert_eq!(
            (clean(&out), rc),
            (vec!["site a.example running".to_string()], Some(0)),
            "reason: short_answer_whole"
        );
    }

    /// ebab8 12:48 (3e53b / f163c saw it): a site line that cannot be read is never dropped
    /// without a word, nor does it fail the list: it is a row with no domain and no button,
    /// carrying the public code when the owner's lines give one
    #[test]
    fn unreadable_site_lines_become_rows_without_buttons() {
        let long = format!("{}.example.com", "a".repeat(48));
        assert!(!domain_ok(&long), "reason: past_domain_ok");
        let lines = ls(&format!(
            "site ok.example.com running\nsite {long} running\nsite cut\narchive ok.example.com abcd2345 yes\narchive {long} efgh2345 yes\ngolive {long} efgh2345 yes\n"
        ));
        let v = sites_of(&lines);
        assert_eq!(
            v,
            json!([
                {"domain": "ok.example.com", "state": "running", "site_code": "abcd2345", "can_archive": true},
                {"state": "unknown", "unreadable": true, "site_code": "efgh2345"},
                {"state": "unknown", "unreadable": true},
            ]),
            "reason: unreadable_rows_listed"
        );
        // a card's own site: the first row read whole, never an unreadable one
        let one = site_of(&ls(&format!("site {long} running\n")));
        assert_eq!(
            one["domain"],
            Value::Null,
            "reason: site_of_skips_unreadable"
        );
    }

    fn grow(id: &str, customer: &str, role: &str, expires_at: u64) -> Row {
        Row {
            id: id.into(),
            code: format!("{id}0000000000000000"),
            customer: customer.into(),
            role: role.into(),
            key_id: format!("ez2s-{id}-test"),
            expires_at,
            ca_fp: CA.into(),
            key: None,
        }
    }

    /// H6 甲 (ebab8 12-06 23:08): two codes of one customer are one card's group; its gate is asked
    /// once, with the owner code that expires last, and both owner cards carry the answer.
    #[test]
    fn one_customer_is_asked_once_with_the_owner_code_that_expires_last() {
        let rows = vec![
            grow("a", "acmetrade", "owner", FROM + 100),
            grow("b", "acmetrade", "owner", FROM + 900),
            grow("c", "other", "owner", FROM + 500),
            grow("d", "acmetrade", "viewer", FROM + 50),
        ];
        let mut asked = Vec::new();
        let l = listed(&rows, FROM, true, &[], |r, cmd| {
            asked.push((r.id.clone(), cmd.to_owned()));
            Some(vec![
                format!("zone {}.example", r.customer),
                "custom_domain yes".into(),
            ])
        });
        assert_eq!(
            asked,
            vec![
                ("b".to_owned(), SITE_OPS_ZONES.to_owned()),
                ("c".to_owned(), SITE_OPS_ZONES.to_owned())
            ],
            "reason: group_asks_once_per_customer"
        );
        assert_eq!(
            l.groups,
            vec![
                json!({"customer": "acmetrade", "actor": "b", "ids": ["b", "a", "d"]}),
                json!({"customer": "other", "actor": "c", "ids": ["c"]}),
            ],
            "reason: group_entries"
        );
        // the cards keep the book's order and shape, plus their group
        let ids: Vec<&str> = l.hosts.iter().map(|h| h["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["a", "b", "c", "d"], "reason: group_cards_keep_order");
        // a viewer card is in its customer's group but never carries the owner's answer
        assert!(
            l.hosts[3].get("site_ops").is_none(),
            "reason: group_no_site_ops_on_viewer"
        );
        assert_eq!(
            l.hosts[3]["group"]["key"],
            json!("acmetrade"),
            "reason: group_viewer_grouped"
        );
        for h in &l.hosts[..3] {
            let zone = format!("{}.example", h["group"]["key"].as_str().unwrap());
            assert_eq!(
                h["site_ops"],
                json!({"zones": [zone], "custom_domain": true}),
                "reason: group_site_ops_on_every_owner_card {h}"
            );
        }
        assert_eq!(
            l.zones,
            vec![
                ("a".to_owned(), "acmetrade.example".to_owned()),
                ("b".to_owned(), "acmetrade.example".to_owned()),
                ("c".to_owned(), "other.example".to_owned()),
            ],
            "reason: group_zones_remembered_per_card"
        );
    }

    /// PLAN r1 N2: a viewer code that expires later is shown, but the gate is asked with the owner
    /// code; an expired owner code is never the actor, and a group with no owner code left asks
    /// nothing; no endpoint asks nothing.
    #[test]
    fn the_actor_is_an_owner_code_not_yet_expired() {
        let rows = vec![
            grow("o", "acmetrade", "owner", FROM + 100),
            grow("v", "acmetrade", "viewer", FROM + 900),
            grow("x", "gone", "owner", FROM),
            grow("y", "gone", "viewer", FROM + 900),
        ];
        let mut asked = Vec::new();
        let l = listed(&rows, FROM, true, &[], |r, _| {
            asked.push(r.id.clone());
            None
        });
        assert_eq!(asked, ["o"], "reason: group_actor_owner_only");
        assert_eq!(l.groups[0]["actor"], json!("o"), "reason: group_actor_o");
        assert_eq!(
            l.groups[0]["ids"],
            json!(["v", "o"]),
            "reason: group_ids_latest_first"
        );
        assert_eq!(l.groups[1]["actor"], Value::Null, "reason: group_no_actor");
        assert!(
            l.hosts.iter().all(|h| h.get("site_ops").is_none()) && l.zones.is_empty(),
            "reason: group_no_answer_no_site_ops"
        );
        let mut n = 0;
        let l = listed(&rows, FROM, false, &[], |_, _| {
            n += 1;
            None
        });
        assert_eq!(n, 0, "reason: group_no_endpoint_asks_nothing");
        assert!(
            l.groups.iter().all(|g| g["actor"].is_null()),
            "reason: group_no_endpoint_no_actor"
        );
        assert_eq!(
            l.hosts[0]["state"],
            json!("no_endpoint"),
            "reason: group_state_kept"
        );
    }

    /// fc7f9 22:45: every card says its customer's group; the name is the last `plan` answer kept
    /// for that customer, `unread` before one, `none` when the table names none; a `plan` answer
    /// without a name keeps the one before.
    #[test]
    fn the_group_names_the_plan_the_gate_last_answered() {
        let rows = [
            grow("a", "acmetrade", "owner", FROM + 9),
            grow("b", "nameless", "owner", FROM + 9),
            grow("c", "fresh", "owner", FROM + 9),
        ];
        let names = vec![
            ("acmetrade".to_owned(), "Max".to_owned()),
            ("nameless".to_owned(), "none".to_owned()),
        ];
        let l = listed(&rows, FROM, true, &names, |_, _| None);
        let g: Vec<&Value> = l.hosts.iter().map(|h| &h["group"]).collect();
        assert_eq!(
            *g[0],
            json!({"key": "acmetrade", "name": "Max", "name_state": "ok"}),
            "reason: group_name_ok"
        );
        assert_eq!(
            *g[1],
            json!({"key": "nameless", "name": null, "name_state": "none"}),
            "reason: group_name_none"
        );
        assert_eq!(
            *g[2],
            json!({"key": "fresh", "name": null, "name_state": "unread"}),
            "reason: group_name_unread"
        );
        // the book of names: a word or none is kept, anything else keeps the one before
        remember_name("t-h6-name", &json!("Pro"));
        remember_name("t-h6-name", &Value::Null);
        remember_name("t-h6-name", &json!(7));
        assert!(
            names_known().contains(&("t-h6-name".to_owned(), "Pro".to_owned())),
            "reason: group_name_kept"
        );
        remember_name("t-h6-name", &json!("Max"));
        let mine: Vec<_> = names_known()
            .into_iter()
            .filter(|(k, _)| k == "t-h6-name")
            .collect();
        assert_eq!(
            mine,
            [("t-h6-name".to_owned(), "Max".to_owned())],
            "reason: group_name_replaced"
        );
    }

    /// Two owner codes that expire together: the first in the book is the actor (stable).
    #[test]
    fn a_tie_goes_to_the_first_in_the_book() {
        let rows = [
            grow("p", "c", "owner", FROM + 5),
            grow("q", "c", "owner", FROM + 5),
        ];
        let refs: Vec<&Row> = rows.iter().collect();
        assert_eq!(
            actor_of(&refs, FROM).map(|r| r.id.as_str()),
            Some("p"),
            "reason: group_tie_first"
        );
    }

    /// afb95 REVIEW-onekey-full L3: the server's own window for a customer's key, apart from the
    /// sealer (on in this test, off in the product until T10): no sealer, no window asked; no
    /// ticket, the window asked for this customer; a ticket approved for another customer,
    /// refused; approved, made, and only that customer's key.
    #[test]
    fn a_customers_key_is_made_only_on_its_own_approved_ticket() {
        use crate::owner_ok::{Ask, Asked};
        let d = tempfile::tempdir().unwrap();
        let trusted = d.path().join(crate::trusted_hosts::DIR);
        let by = "page:p1".to_owned();
        let asked: std::cell::RefCell<Vec<String>> = Default::default();
        let ask = |a: &Ask| {
            asked.borrow_mut().push(a.resource.clone());
            crate::repos::asked_as(Asked::Ticket("t".into()))
        };
        // the owner approved acme's key (ticket t-acme) and nothing else, as owner_ok keeps it
        let approved = |t: &str, a: &Ask| {
            t == "t-acme"
                && a.operation == OP_KEY_NEW
                && a.resource == "ez2key:acme"
                && a.params == serde_json::to_vec(&json!({"customer": "acme"})).unwrap()
                && a.by == "page:p1"
        };
        let gate = |customer: &str, ticket: Option<&str>, ready: bool| {
            key_gate(
                &trusted,
                customer,
                ticket.map(str::to_owned),
                by.clone(),
                ready,
                &ask,
                &approved,
            )
            .map(|r| r.status())
        };
        assert_eq!(
            gate("acme", Some("t-acme"), false),
            Some(StatusCode::NOT_IMPLEMENTED),
            "reason: no_sealer_asked"
        );
        assert!(asked.borrow().is_empty(), "reason: no_sealer_asked");
        assert_eq!(
            gate("sonar", None, true),
            Some(StatusCode::ACCEPTED),
            "reason: not_asked"
        );
        assert_eq!(
            asked.borrow().as_slice(),
            ["ez2key:sonar"],
            "reason: not_asked"
        );
        assert_eq!(
            gate("sonar", Some("t-acme"), true),
            Some(StatusCode::FORBIDDEN),
            "reason: other_customer_ticket"
        );
        assert_eq!(gate("acme", Some("t-acme"), true), None);
        // what key() then makes: that customer's key only
        let (s, k) = (
            crate::sealed_key::tests::FakeSealer::default(),
            crate::sealed_key::tests::FakeKeygen::default(),
        );
        crate::sealed_key::ensure_customer_key(&trusted, "acme", &s, &k).unwrap();
        let names: Vec<String> = std::fs::read_dir(&trusted)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert!(
            names.iter().all(|n| n.contains("acme")) && names.len() == 3,
            "reason: other_key_made {names:?}"
        );
    }

    /// afb95 L1: a key path ssh would cut in its prompt (100 bytes or more) is refused before
    /// the owner is asked, and a card on such a key never starts ssh; 99 bytes goes on.
    #[test]
    fn a_key_path_ssh_would_cut_is_refused_before_asking_or_connecting() {
        use crate::sealed_key::tests::trusted_of_len;
        use crate::sealed_key::PROMPT_PATH_MAX;
        let d = tempfile::tempdir().unwrap();
        let asked = std::cell::Cell::new(0);
        let ask = |_: &crate::owner_ok::Ask| {
            asked.set(asked.get() + 1);
            crate::repos::asked_as(crate::owner_ok::Asked::Ticket("t".into()))
        };
        let never = |_: &str, _: &crate::owner_ok::Ask| false;
        for (n, want) in [
            (PROMPT_PATH_MAX - 1, StatusCode::ACCEPTED),
            (PROMPT_PATH_MAX, StatusCode::CONFLICT),
        ] {
            let t = trusted_of_len(d.path(), "sonar", n);
            let got = key_gate(&t, "sonar", None, "page:p1".into(), true, &ask, &never);
            assert_eq!(
                got.map(|r| r.status()),
                Some(want),
                "reason: long_path_asked {n}"
            );
        }
        assert_eq!(asked.get(), 1, "reason: long_path_asked");
        // a card: data/trusted/<key> of 100 bytes never starts ssh; of 99 it goes on to the seal
        let key = crate::sealed_key::key_name("sonar").unwrap();
        for (n, want) in [
            (PROMPT_PATH_MAX - 1, "ez2_key_unsealed"),
            (PROMPT_PATH_MAX, "ez2_key_path_long"),
        ] {
            // <d>/<pad>/trusted/<key>
            let fixed = d.path().display().to_string().len()
                + 1
                + 1
                + crate::trusted_hosts::DIR.len()
                + 1
                + key.len();
            let data = d.path().join("d".repeat(n - fixed));
            assert_eq!(
                data.join(crate::trusted_hosts::DIR)
                    .join(&key)
                    .display()
                    .to_string()
                    .len(),
                n
            );
            assert_eq!(
                askpass_env(&data, &key, Some(d.path().join("aib-askpass"))).err(),
                Some(want),
                "reason: long_path_run {n}"
            );
        }
    }
}
