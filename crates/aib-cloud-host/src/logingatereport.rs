// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host login-gate report [--since 72h] [--log <file>]` — is the login gate ready to
//! go from log mode to enforce (PLAN-host-login-gate-6770f-1205 r1 §1 part e; the bar is
//! GAP-host-manage-GA-08de5-1205 「可切的判準」 1–5, Andy 21:07: 2–3 days of log mode, used every
//! day, no wrong refusal). r2: c2f0b REVIEW-lgreport-83efcdcbfa M1 / M2 / L1 / N1.
//!
//! Read only. Three sources, each read once and bounded:
//! - **sshd's own count**: the journal since the start of the window, every
//!   `Accepted <method> for root from` line. From OpenSSH 9.8 that line is written by
//!   `sshd-session` (10.0 adds `sshd-auth`), so the journal is asked for all three (c2f0b M1).
//! - **the gate's lines**: logins.log (and its kept copies `.1` … `.3`) from the start of the
//!   window. A line the gate could not write there goes to the client's stderr, not to any
//!   journal (c2f0b L1), so such a login shows only as one more sshd login than gate lines.
//! - **every way in as root** (c2f0b M2, r2 M1 / M2, f163c r2 M): each sshd listener of the
//!   host itself, found in /proc only (program `/usr/sbin/sshd`, real uid 0, pid 1's mount
//!   namespace; a title or a CT's process is never trusted), is asked `/usr/sbin/sshd -T -C
//!   user=root,…` with its own `-f` file: which key files, certificate authorities, principals,
//!   key commands and keyless logins apply to root. Every key file is read (each line: key type,
//!   whether it runs through the gate with `restrict`, other options, comment; never the key); a
//!   certificate path is read through its principals file. Its settings file and every file it
//!   `Include`s is read for `Match` blocks, which `-T` from one address does not show.
//!
//! The verdict:
//! - **red**: sshd counted a different number of root logins than the gate wrote lines (a
//!   login went around the gate); any red line (the gate's own error); any way in as root that
//!   does not run through the gate: a key line without `command="<gate>"` and `restrict`, an
//!   `AuthorizedKeysCommand` / `AuthorizedPrincipalsCommand`, certificate authorities without a
//!   principals file or with a principals line not forced to the gate, a key or principals file
//!   that cannot be read.
//! - **yellow**: any yellow line (no ticket, let in by log mode). Each has to be put to a
//!   sheet or explained by a person; this command cannot do that.
//! - **ready for enforce** only when red and yellow are 0 and there are at least
//!   [`GREEN_MIN`] green lines covering a command, scp and sftp.
//! - An sshd whose `permitrootlogin` is `no` has no way in as root and is listed only.
//! - Logins from the host provider's rescue system never reach this journal (another system
//!   booted), so they are not counted here; the install sheet lists them by hand.
//!
//! Exit: 0 ready, 1 not ready (green, yellow or red with reasons printed), 3 a source could not
//! be read (nothing judged).

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::probe::run_capture_bounded;

pub const LOG: &str = "/var/log/ez2-cloud/logins.log";
pub const GATE_BIN: &str = "/usr/local/sbin/ez2-login-gate";
/// root's home, for `%h` and relative paths in sshd's settings.
pub const ROOT_HOME: &str = "/root";
/// The kept copies of logins.log the gate rotates to (`login_gate::LOG_KEEP`).
pub const LOG_KEEP: u32 = 3;
/// Green lines needed before enforce (GAP 判準 4: N ≥ 10).
pub const GREEN_MIN: u32 = 10;
/// The processes whose journal lines are sshd's (c2f0b M1: OpenSSH 9.8+ / 10.0).
pub const SSHD_COMMS: [&str; 3] = ["sshd", "sshd-session", "sshd-auth"];
/// The only sshd program this report runs `-T` with (c2f0b r2 M1: never a path from a title).
pub const SSHD_BIN: &str = "/usr/sbin/sshd";
/// sshd's settings when a listener names no `-f` file; relative `Include`s are under its folder.
pub const SSHD_CONFIG: &str = "/etc/ssh/sshd_config";
/// How deep `Include` is followed before it is red.
pub const INCLUDE_DEPTH: u32 = 4;
const JOURNAL_MAX: usize = 32 * 1024 * 1024;
const JOURNAL_SECS: u64 = 60;
const SMALL_MAX: usize = 1024 * 1024;
const SMALL_SECS: u64 = 20;
const SINCE_DEFAULT: u64 = 72 * 3600;

/// One line of logins.log, the fields this report needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateLine {
    pub at: u64,
    pub result: String,
    pub reason: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Command,
    Scp,
    Sftp,
    None,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Command => "command",
            Kind::Scp => "scp",
            Kind::Sftp => "sftp",
            Kind::None => "none",
        }
    }
}

/// `2026-12-06T07:00:00Z` → seconds since 1970 (UTC only, as the gate writes it).
pub fn parse_iso_utc(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() != 20 || b[4] != b'-' || b[7] != b'-' || b[10] != b'T' || b[19] != b'Z' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<u64>().ok();
    let (y, mo, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, se) = (n(11..13)?, n(14..16)?, n(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    // days from civil (Howard Hinnant), y >= 1970
    let (y, m) = if mo <= 2 {
        (y - 1, mo + 9)
    } else {
        (y, mo - 3)
    };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era * 146_097 + doe).checked_sub(719_468)?;
    Some(days * 86_400 + h * 3600 + mi * 60 + se)
}

/// What kind of login the (masked) command was. sftp-server's path is masked to `/usr...`.
pub fn kind_of(cmd: &str) -> Kind {
    let c = cmd.trim();
    if c.is_empty() {
        Kind::None
    } else if c == "internal-sftp" || c.starts_with("/usr...") || c.contains("sftp-server") {
        Kind::Sftp
    } else if c == "scp" || c.starts_with("scp ") {
        Kind::Scp
    } else {
        Kind::Command
    }
}

/// One gate line (`<iso> run=… result=<color> reason=<word> … cmd="<masked>"`); anything else
/// in the text (a journal prefix before the time) is skipped up to the time.
pub fn parse_gate_line(line: &str) -> Option<GateLine> {
    let start = line.find(" run=")?;
    let at_text = line[..start].rsplit(' ').next()?;
    let at = parse_iso_utc(at_text)?;
    let field = |k: &str| {
        let p = line.find(&format!(" {k}="))? + k.len() + 2;
        line[p..].split(' ').next().map(str::to_owned)
    };
    let result = field("result")?;
    if !matches!(result.as_str(), "green" | "yellow" | "red") {
        return None;
    }
    let reason = field("reason")?;
    let cmd = line
        .find(" cmd=\"")
        .map(|p| &line[p + 6..])
        .and_then(|r| r.strip_suffix('"'))?;
    Some(GateLine {
        at,
        result,
        reason,
        kind: kind_of(cmd),
    })
}

/// journalctl's arguments: every sshd process name, from `from` on.
pub fn journal_args(from: u64) -> Vec<String> {
    let mut a: Vec<String> = ["--no-pager", "-o", "cat"].map(str::to_owned).to_vec();
    a.extend(SSHD_COMMS.iter().map(|c| format!("_COMM={c}")));
    a.push("--since".to_owned());
    a.push(format!("@{from}"));
    a
}

/// sshd's journal text: how many root logins it accepted.
pub fn count_accepted(text: &str) -> u32 {
    let mut accepted = 0;
    for l in text.lines() {
        if let Some(p) = l.find("Accepted ") {
            let mut w = l[p..].split(' ');
            if w.nth(2) == Some("for") && w.next() == Some("root") {
                accepted += 1;
            }
        }
    }
    accepted
}

/// One line of authorized_keys as the report shows it (never the key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyLine {
    pub kind: String,
    pub gate: bool,
    pub options: Vec<String>,
    pub comment: String,
}

const KEY_TYPES: [&str; 7] = [
    "ssh-ed25519",
    "ssh-rsa",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];

/// Split an options field on commas outside quotes.
fn split_options(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Take the options field off the front of a line (it may hold quoted spaces).
fn take_options(line: &str) -> (&str, &str) {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => return (&line[..i], line[i..].trim_start()),
            _ => {}
        }
    }
    (line, "")
}

pub fn read_keys(text: &str) -> Vec<KeyLine> {
    let mut out = Vec::new();
    for l in text.lines().map(str::trim) {
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let first = l.split_whitespace().next().unwrap_or("");
        let (opts, rest) = if KEY_TYPES.contains(&first) {
            ("", l)
        } else {
            take_options(l)
        };
        let mut parts = rest.split_whitespace();
        let kind = parts.next().unwrap_or("?").to_owned();
        let _key = parts.next();
        let comment = parts.collect::<Vec<_>>().join(" ");
        let (gate, options) = gate_options(opts);
        out.push(KeyLine {
            kind,
            gate,
            options,
            comment,
        });
    }
    out
}

/// Whether an options field forces the gate with `restrict` (c2f0b N1: `ssh -N` runs no
/// command, so a gate line must also forbid forwarding), and the other options.
fn gate_options(opts: &str) -> (bool, Vec<String>) {
    let forced = format!("command=\"{GATE_BIN}\"");
    let options = split_options(opts);
    let gate = options.iter().any(|o| o == &forced) && options.iter().any(|o| o == "restrict");
    let rest = options.into_iter().filter(|o| o != &forced).collect();
    (gate, rest)
}

/// One principals line (`[options] principal…`): forced to the gate with `restrict`?
pub fn principal_line_gated(line: &str) -> bool {
    let (opts, _) = take_options(line.trim());
    gate_options(opts).0
}

/// `sshd -T` output: lower-case keyword → the rest of its line(s) (repeated keywords joined by a
/// space, as sshd prints several `authorizedkeysfile` paths on one line).
pub fn parse_sshd_t(text: &str) -> BTreeMap<String, String> {
    let mut m: BTreeMap<String, String> = BTreeMap::new();
    for l in text.lines() {
        let mut it = l.trim().splitn(2, ' ');
        let (Some(k), Some(v)) = (it.next(), it.next()) else {
            continue;
        };
        let e = m.entry(k.to_ascii_lowercase()).or_default();
        if !e.is_empty() {
            e.push(' ');
        }
        e.push_str(v.trim());
    }
    m
}

/// A path from sshd's settings for root: `%h`, `%u`, `%%`; relative = under root's home.
pub fn root_path(p: &str) -> String {
    let mut out = String::new();
    let mut it = p.chars();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('h') => out.push_str(ROOT_HOME),
            Some('u') => out.push_str("root"),
            Some('%') => out.push('%'),
            Some(o) => {
                out.push('%');
                out.push(o);
            }
            None => out.push('%'),
        }
    }
    if out.starts_with('/') {
        out
    } else {
        format!("{ROOT_HOME}/{out}")
    }
}

/// Ways in that use no key line, so no forced command (c2f0b r2 M2).
pub const KEYLESS_AUTH: [&str; 5] = [
    "passwordauthentication",
    "kbdinteractiveauthentication",
    "challengeresponseauthentication",
    "hostbasedauthentication",
    "gssapiauthentication",
];

/// What one sshd lets in as root.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Route {
    pub label: String,
    pub root_closed: bool,
    pub keys: Vec<(String, Vec<KeyLine>)>,
    pub red: Vec<String>,
}

/// One sshd's settings judged for root. `read` gives a file's text, `Ok(None)` when it is not
/// there (no keys from it), `Err` when it is there but cannot be read.
pub fn judge_route(
    label: &str,
    t: &BTreeMap<String, String>,
    read: &dyn Fn(&str) -> Result<Option<String>, String>,
) -> Route {
    let mut r = Route {
        label: label.to_owned(),
        ..Route::default()
    };
    let get = |k: &str| t.get(k).map(String::as_str).unwrap_or("none");
    if get("permitrootlogin") == "no" {
        r.root_closed = true;
        return r;
    }
    if get("permitrootlogin") == "yes" {
        // c2f0b r2 M2: with root allowed every way, a login without a key never meets a
        // forced command
        for k in KEYLESS_AUTH {
            if get(k) == "yes" {
                r.red.push(format!(
                    "permitrootlogin yes and {k} yes: root gets in without a key, around the gate"
                ));
            }
        }
    }
    for f in get("authorizedkeysfile").split_whitespace() {
        if f == "none" {
            continue;
        }
        let path = root_path(f);
        match read(&path) {
            Ok(Some(text)) => {
                let ks = read_keys(&text);
                for k in ks.iter().filter(|k| !k.gate) {
                    r.red.push(format!(
                        "{path}: a {} key not forced to the gate with restrict",
                        k.kind
                    ));
                }
                r.keys.push((path, ks));
            }
            Ok(None) => {}
            Err(e) => r
                .red
                .push(format!("{path}: a key file that cannot be read ({e})")),
        }
    }
    for k in ["authorizedkeyscommand", "authorizedprincipalscommand"] {
        // a command decides who gets in: nothing here can judge it
        if get(k) != "none" {
            r.red
                .push(format!("{k} is set; what it lets in cannot be judged"));
        }
    }
    if get("trustedusercakeys") != "none" {
        let pf = get("authorizedprincipalsfile");
        if pf == "none" {
            r.red.push("certificate authorities trusted and no principals file: a certificate for root gets in without the gate".to_owned());
        } else {
            let path = root_path(pf);
            match read(&path) {
                Ok(Some(text)) => {
                    let bad = text
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !l.starts_with('#'))
                        .filter(|l| !principal_line_gated(l))
                        .count();
                    if bad > 0 {
                        r.red.push(format!(
                            "{path}: {bad} principal line(s) not forced to the gate with restrict"
                        ));
                    }
                }
                Ok(None) => {}
                Err(e) => r.red.push(format!("{path}: cannot be read ({e})")),
            }
        }
    }
    r
}

/// Whether a process is the host's own sshd listener, from what /proc says of it (c2f0b r2
/// M1: a title is anyone's to write, and the sites' CTs' processes are seen from the host too).
/// Its program must be [`SSHD_BIN`], its real uid 0 and its mount namespace pid 1's; only then
/// is its `-f` file taken from its own command line. `None` = not such a listener;
/// `Some(None)` = one with the default settings file.
pub fn host_listener(
    exe: &str,
    status: &str,
    mnt: &str,
    init_mnt: &str,
    cmdline: &[u8],
) -> Option<Option<String>> {
    if exe != SSHD_BIN || mnt.is_empty() || mnt != init_mnt {
        return None;
    }
    let uid = status
        .lines()
        .find_map(|l| l.strip_prefix("Uid:"))
        .and_then(|v| v.split_whitespace().next());
    if uid != Some("0") {
        return None;
    }
    let text = String::from_utf8_lossy(cmdline).replace('\0', " ");
    let text = text.trim();
    let cmd = if let Some(rest) = text.strip_prefix("sshd: ") {
        &rest[..rest.find(" [listener]")?]
    } else if text.split_whitespace().any(|w| w == "-D") {
        text
    } else {
        return None;
    };
    let words: Vec<&str> = cmd.split_whitespace().collect();
    Some(
        words
            .iter()
            .position(|w| *w == "-f")
            .and_then(|i| words.get(i + 1))
            .map(|s| (*s).to_owned()),
    )
}

/// A settings line's keyword and the rest: sshd takes `Keyword value` and `Keyword=value`
/// (f163c r3 L1, c2f0b r3 N2: `Include=/x` and `Match=…` are read too).
pub fn keyword(line: &str) -> (&str, &str) {
    let l = line.trim();
    let end = l
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(l.len());
    let rest = l[end..].trim_start();
    let rest = rest.strip_prefix('=').unwrap_or(rest).trim_start();
    (&l[..end], rest)
}

/// What `/proc/<pid>/exe` says of a process: `Some(false)` the sshd program, `Some(true)` the
/// sshd program replaced on disk since it started (`… (deleted)`: updated and not restarted;
/// f163c r3 N2, c2f0b r3 N1), `None` anything else.
pub fn exe_kind(exe: &str) -> Option<bool> {
    if exe == SSHD_BIN {
        Some(false)
    } else if exe.strip_prefix(SSHD_BIN) == Some(" (deleted)") {
        Some(true)
    } else {
        None
    }
}

/// One `*` in a file name: `prefix*suffix`.
fn name_matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((a, b)) => {
            !b.contains('*')
                && name.len() >= a.len() + b.len()
                && name.starts_with(a)
                && name.ends_with(b)
        }
        None => pattern == name,
    }
}

/// Every `Match` block in an sshd settings file and the files it `Include`s (f163c / c2f0b r2:
/// `sshd -T` for root from 127.0.0.1 does not show what a `Match Address` block sets for
/// another address, so any `Match` is red for a person to judge). A file or include that cannot
/// be read or followed is red too. `read` as in [`judge_route`]; `list` gives a folder's names.
pub fn match_reds(
    path: &str,
    read: &dyn Fn(&str) -> Result<Option<String>, String>,
    list: &dyn Fn(&str) -> Result<Vec<String>, String>,
    depth: u32,
    out: &mut Vec<String>,
) {
    let text = match read(path) {
        Ok(Some(t)) => t,
        Ok(None) if depth > 0 => return,
        Ok(None) => {
            out.push(format!("{path}: the settings file is not there"));
            return;
        }
        Err(e) => {
            out.push(format!("{path}: cannot be read ({e})"));
            return;
        }
    };
    for l in text.lines().map(str::trim) {
        let (first, rest) = keyword(l);
        if first.is_empty() || first.starts_with('#') {
            continue;
        }
        let w = rest.split_whitespace();
        match first.to_ascii_lowercase().as_str() {
            "match" => out.push(format!(
                "{path}: a Match block ({}) that sshd -T for root from 127.0.0.1 does not show; a person judges it",
                w.collect::<Vec<_>>().join(" ")
            )),
            "include" if depth + 1 >= INCLUDE_DEPTH => {
                out.push(format!("{path}: Include deeper than {INCLUDE_DEPTH}"));
            }
            "include" => {
                for pat in w {
                    let full = if pat.starts_with('/') {
                        pat.to_owned()
                    } else {
                        format!("/etc/ssh/{pat}")
                    };
                    let (dir, name) = full.rsplit_once('/').unwrap_or(("", full.as_str()));
                    if dir.contains(['*', '?', '['])
                        || name.contains(['?', '['])
                        || name.matches('*').count() > 1
                    {
                        out.push(format!("{path}: Include {pat} is a pattern this report cannot follow"));
                    } else if name.contains('*') {
                        match list(if dir.is_empty() { "/" } else { dir }) {
                            Ok(mut names) => {
                                names.sort();
                                for n in names.iter().filter(|n| name_matches(name, n)) {
                                    match_reds(&format!("{dir}/{n}"), read, list, depth + 1, out);
                                }
                            }
                            Err(e) => out.push(format!("{path}: Include {pat}: the folder cannot be listed ({e})")),
                        }
                    } else {
                        match_reds(&full, read, list, depth + 1, out);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub accepted: u32,
    pub lines: u32,
    pub colors: BTreeMap<String, u32>,
    pub red_reasons: BTreeMap<String, u32>,
    pub yellow_reasons: BTreeMap<String, u32>,
    pub green_kinds: BTreeMap<Kind, u32>,
    pub routes_red: u32,
    pub verdict: &'static str,
    pub why: Vec<String>,
    pub ready: bool,
}

/// The judgment, from what was read; `since` cuts the gate lines to the window.
pub fn judge(accepted: u32, logged: &[GateLine], routes: &[Route], since: u64) -> Report {
    let mut colors = BTreeMap::new();
    let mut red_reasons = BTreeMap::new();
    let mut yellow_reasons = BTreeMap::new();
    let mut green_kinds = BTreeMap::new();
    let mut lines = 0;
    for g in logged.iter().filter(|g| g.at >= since) {
        lines += 1;
        *colors.entry(g.result.clone()).or_insert(0) += 1;
        match g.result.as_str() {
            "red" => *red_reasons.entry(g.reason.clone()).or_insert(0) += 1,
            "yellow" => *yellow_reasons.entry(g.reason.clone()).or_insert(0) += 1,
            _ => *green_kinds.entry(g.kind).or_insert(0) += 1,
        }
    }
    let routes_red =
        u32::try_from(routes.iter().map(|r| r.red.len()).sum::<usize>()).unwrap_or(u32::MAX);
    let mut why = Vec::new();
    if accepted != lines {
        why.push(format!(
            "sshd accepted {accepted} root logins, the gate wrote {lines} lines"
        ));
    }
    if !red_reasons.is_empty() {
        why.push("red gate lines".to_owned());
    }
    if routes.is_empty() {
        why.push("no sshd listener was judged".to_owned());
    }
    for r in routes {
        for w in &r.red {
            why.push(format!("{}: {w}", r.label));
        }
    }
    let red = !why.is_empty();
    let yellow = !yellow_reasons.is_empty();
    if yellow {
        why.push("yellow lines: each needs a sheet or a person's reason".to_owned());
    }
    let green = colors.get("green").copied().unwrap_or(0);
    let kinds_ok = [Kind::Command, Kind::Scp, Kind::Sftp]
        .iter()
        .all(|k| green_kinds.get(k).copied().unwrap_or(0) > 0);
    if green < GREEN_MIN {
        why.push(format!("{green} green lines, {GREEN_MIN} needed"));
    }
    if !kinds_ok {
        why.push("green lines do not cover command, scp and sftp".to_owned());
    }
    let ready = !red && !yellow && green >= GREEN_MIN && kinds_ok;
    let verdict = if red {
        "red"
    } else if yellow {
        "yellow"
    } else {
        "green"
    };
    Report {
        accepted,
        lines,
        colors,
        red_reasons,
        yellow_reasons,
        green_kinds,
        routes_red,
        verdict,
        why,
        ready,
    }
}

pub fn render(r: &Report, routes: &[Route], since: u64) -> String {
    let join = |m: &BTreeMap<String, u32>| {
        if m.is_empty() {
            "-".to_owned()
        } else {
            m.iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect::<Vec<_>>()
                .join(",")
        }
    };
    let mut s = String::new();
    s.push_str(&format!("since {}\n", iso_utc(since)));
    s.push_str(&format!("sshd root_logins={}\n", r.accepted));
    s.push_str(&format!(
        "gate lines={} green={} yellow={} red={}\n",
        r.lines,
        r.colors.get("green").copied().unwrap_or(0),
        r.colors.get("yellow").copied().unwrap_or(0),
        r.colors.get("red").copied().unwrap_or(0),
    ));
    s.push_str(&format!("red_reasons {}\n", join(&r.red_reasons)));
    s.push_str(&format!("yellow_reasons {}\n", join(&r.yellow_reasons)));
    s.push_str(&format!(
        "green_kinds {}\n",
        [Kind::Command, Kind::Scp, Kind::Sftp, Kind::None]
            .iter()
            .map(|k| format!(
                "{}:{}",
                k.word(),
                r.green_kinds.get(k).copied().unwrap_or(0)
            ))
            .collect::<Vec<_>>()
            .join(",")
    ));
    for rt in routes {
        s.push_str(&format!(
            "sshd {} root={} red={}\n",
            rt.label,
            if rt.root_closed { "closed" } else { "open" },
            rt.red.len()
        ));
        for (file, keys) in &rt.keys {
            for (i, k) in keys.iter().enumerate() {
                s.push_str(&format!(
                    "key {file}#{} type={} gate={} options={} comment={}\n",
                    i + 1,
                    k.kind,
                    if k.gate { "yes" } else { "no" },
                    if k.options.is_empty() {
                        "-".to_owned()
                    } else {
                        k.options.join(",")
                    },
                    if k.comment.is_empty() {
                        "-"
                    } else {
                        &k.comment
                    },
                ));
            }
        }
    }
    s.push_str(&format!("verdict {}\n", r.verdict));
    for w in &r.why {
        s.push_str(&format!("why {w}\n"));
    }
    s.push_str(&format!(
        "enforce_ready {}\n",
        if r.ready { "yes" } else { "no" }
    ));
    s
}

/// Seconds since 1970 → `2026-12-06T07:00:00Z` (the inverse of [`parse_iso_utc`]).
pub fn iso_utc(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (h, m, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(mo <= 2);
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{m:02}:{s:02}Z")
}

/// `72h`, `3d`, `90m` → seconds.
pub fn parse_since(s: &str) -> Option<u64> {
    let (n, unit) = s.split_at(s.len().checked_sub(1)?);
    let n: u64 = n.parse().ok().filter(|n| *n > 0)?;
    let mul = match unit {
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return None,
    };
    n.checked_mul(mul).filter(|s| *s <= 31 * 86_400)
}

/// logins.log and its kept copies, oldest first; a missing copy is fine, a missing or
/// unreadable logins.log is not.
fn read_logs(log: &str) -> Result<Vec<GateLine>, String> {
    let mut out = Vec::new();
    for n in (1..=LOG_KEEP).rev() {
        if let Ok(t) = fs::read_to_string(format!("{log}.{n}")) {
            out.extend(t.lines().filter_map(parse_gate_line));
        }
    }
    let t = fs::read_to_string(log).map_err(|e| format!("{log}: {e}"))?;
    out.extend(t.lines().filter_map(parse_gate_line));
    Ok(out)
}

fn read_opt(p: &str) -> Result<Option<String>, String> {
    match fs::read_to_string(p) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.kind().to_string()),
    }
}

fn capture(c: &mut Command, secs: u64, max: usize) -> Result<String, String> {
    match run_capture_bounded(c, Duration::from_secs(secs), max) {
        Ok((t, false)) => Ok(t),
        Ok((_, true)) => Err(format!("more than {max} bytes")),
        Err(e) => Err(e),
    }
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let mut since = SINCE_DEFAULT;
    let mut log = LOG.to_owned();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--since" => {
                since = it
                    .next()
                    .and_then(|s| parse_since(s))
                    .ok_or("--since needs <N>m|h|d, up to 31d")?;
            }
            "--log" => log = it.next().ok_or("--log needs a file")?.clone(),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let from = now.saturating_sub(since);
    let logged = match read_logs(&log) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("could not read the gate log: {e}");
            return Ok(3);
        }
    };
    let link = |p: String| {
        fs::read_link(p)
            .map(|x| x.display().to_string())
            .unwrap_or_default()
    };
    let init_mnt = link("/proc/1/ns/mnt".to_owned());
    let Ok(procs) = fs::read_dir("/proc") else {
        eprintln!("could not read /proc");
        return Ok(3);
    };
    if init_mnt.is_empty() {
        eprintln!("could not read pid 1's mount namespace");
        return Ok(3);
    }
    let mut listeners: Vec<Option<String>> = Vec::new();
    let mut stale = false;
    for e in procs.flatten() {
        let name = e.file_name();
        let Some(pid) = name
            .to_str()
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        else {
            continue;
        };
        let exe = link(format!("/proc/{pid}/exe"));
        let Some(deleted) = exe_kind(&exe) else {
            continue;
        };
        let status = fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let mnt = link(format!("/proc/{pid}/ns/mnt"));
        let cmdline = fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
        if let Some(f) = host_listener(SSHD_BIN, &status, &mnt, &init_mnt, &cmdline) {
            stale |= deleted;
            if !listeners.contains(&f) {
                listeners.push(f);
            }
        }
    }
    if listeners.is_empty() {
        eprintln!("no sshd listener of the host found in /proc");
        return Ok(3);
    }
    let list = |d: &str| -> Result<Vec<String>, String> {
        fs::read_dir(d)
            .map_err(|e| e.kind().to_string())?
            .map(|e| {
                e.map(|e| e.file_name().to_string_lossy().into_owned())
                    .map_err(|e| e.kind().to_string())
            })
            .collect()
    };
    let mut routes = Vec::new();
    if stale {
        routes.push(Route {
            label: SSHD_BIN.to_owned(),
            red: vec![format!(
                "a listener still runs a {SSHD_BIN} replaced on disk (updated, not restarted): what it allows is the old program's; restart sshd and run this again"
            )],
            ..Route::default()
        });
    }
    for file in &listeners {
        if file.as_ref().is_some_and(|f| !f.starts_with('/')) {
            eprintln!("an sshd listener's -f file is not an absolute path");
            return Ok(3);
        }
        let mut c = Command::new(SSHD_BIN);
        c.args(["-T", "-C", "user=root,host=x,addr=127.0.0.1"]);
        if let Some(f) = file {
            c.args(["-f", f]);
        }
        let label = format!(
            "{SSHD_BIN}{}",
            file.as_ref()
                .map(|f| format!(" -f {f}"))
                .unwrap_or_default()
        );
        let text = match capture(&mut c, SMALL_SECS, SMALL_MAX) {
            Ok(t) if !t.trim().is_empty() => t,
            Ok(_) => {
                eprintln!("{label} -T printed nothing");
                return Ok(3);
            }
            Err(e) => {
                eprintln!("{label} -T: {e}");
                return Ok(3);
            }
        };
        let mut r = judge_route(&label, &parse_sshd_t(&text), &read_opt);
        let config = file.as_deref().unwrap_or(SSHD_CONFIG);
        match_reds(config, &read_opt, &list, 0, &mut r.red);
        routes.push(r);
    }
    let mut j = Command::new("journalctl");
    j.args(journal_args(from));
    let text = match capture(&mut j, JOURNAL_SECS, JOURNAL_MAX) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("could not read sshd's journal: {e}; a shorter --since may help");
            return Ok(3);
        }
    };
    let r = judge(count_accepted(&text), &logged, &routes, from);
    print!("{}", render(&r, &routes, from));
    Ok(if r.ready { 0 } else { 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at: &str, result: &str, reason: &str, cmd: &str) -> String {
        format!(
            "{at} run=r1 sheet=0123456789abcdef rid=x result={result} reason={reason} ran=yes mode=log src=tailnet count=1 cmd=\"{cmd}\""
        )
    }

    fn green(n: u32, kind_cmd: &str) -> Vec<GateLine> {
        (0..n)
            .map(|i| {
                parse_gate_line(&line(
                    &format!("2026-12-06T07:00:{i:02}Z"),
                    "green",
                    "-",
                    kind_cmd,
                ))
                .unwrap()
            })
            .collect()
    }

    const GATED: &str = "restrict,command=\"/usr/local/sbin/ez2-login-gate\"";

    fn files(m: &[(&str, &str)]) -> impl Fn(&str) -> Result<Option<String>, String> {
        let m: Vec<(String, String)> = m
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |p: &str| match m.iter().find(|(k, _)| k == p) {
            Some((_, v)) if v == "EACCES" => Err("denied".to_owned()),
            Some((_, v)) => Ok(Some(v.clone())),
            None => Ok(None),
        }
    }

    fn t(text: &str) -> BTreeMap<String, String> {
        parse_sshd_t(text)
    }

    fn good_route() -> Route {
        let keys = format!("{GATED} ssh-ed25519 AAAAC3Nz owner@mac\n");
        judge_route(
            "sshd",
            &t("permitrootlogin prohibit-password\nauthorizedkeysfile .ssh/authorized_keys .ssh/authorized_keys2\ntrustedusercakeys none\n"),
            &files(&[("/root/.ssh/authorized_keys", &keys)]),
        )
    }

    #[test]
    fn iso_time_reads_as_the_gate_writes_it() {
        assert_eq!(parse_iso_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_iso_utc("2026-12-06T07:00:00Z"), Some(1_796_540_400));
        assert_eq!(parse_iso_utc("2024-02-29T12:00:00Z"), Some(1_709_208_000));
        for bad in [
            "2026-12-06 07:00:00Z",
            "2026-13-06T07:00:00Z",
            "2026-12-06T07:00:00",
            "x",
        ] {
            assert_eq!(parse_iso_utc(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_gate_line_reads_with_or_without_a_prefix() {
        let l = line("2026-12-06T07:00:00Z", "yellow", "no-ticket", "uptime");
        let g = parse_gate_line(&l).unwrap();
        assert_eq!(
            (g.result.as_str(), g.reason.as_str(), g.kind),
            ("yellow", "no-ticket", Kind::Command)
        );
        assert_eq!(parse_gate_line(&format!("x[42]: {l}")), Some(g));
        assert_eq!(
            parse_gate_line("2026-12-06T07:00:00Z run=a result=blue reason=- cmd=\"x\""),
            None
        );
        assert_eq!(
            parse_gate_line("Accepted publickey for root from 192.0.2.1"),
            None
        );
    }

    #[test]
    fn kinds_follow_the_masked_command() {
        assert_eq!(kind_of("internal-sftp"), Kind::Sftp);
        assert_eq!(kind_of("/usr..."), Kind::Sftp);
        assert_eq!(kind_of("scp -t /root/x"), Kind::Scp);
        assert_eq!(kind_of("pct list"), Kind::Command);
        assert_eq!(kind_of(""), Kind::None);
    }

    #[test]
    fn the_journal_is_asked_for_sshd_session_too() {
        let a = journal_args(5);
        for c in ["_COMM=sshd", "_COMM=sshd-session", "_COMM=sshd-auth"] {
            assert!(a.iter().any(|x| x == c), "{c} in {a:?}");
        }
        assert_eq!(a.last().map(String::as_str), Some("@5"));
    }

    #[test]
    fn the_journal_counts_root_logins_only() {
        let text = "Accepted publickey for root from 192.0.2.1 port 1 ssh2: ED25519 SHA256:x\n\
             Accepted publickey for backup from 192.0.2.1 port 1 ssh2\n\
             Accepted password for root from 192.0.2.2 port 2 ssh2\n\
             Failed publickey for root from 192.0.2.3 port 3 ssh2\n";
        assert_eq!(count_accepted(text), 2);
    }

    #[test]
    fn authorized_keys_lines_show_the_gate_and_never_the_key() {
        let k = read_keys(&format!(
            "# comment\n\
             {GATED} ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA owner@mac\n\
             from=\"192.0.2.0/24\",command=\"/bin/echo a,b\" ssh-rsa AAAAB3Nza backup job\n\
             command=\"/usr/local/sbin/ez2-login-gate\" ssh-ed25519 AAAAC3Nzbbbb no-restrict\n\
             ssh-ed25519 AAAAC3NzaC1lZDI1NTE5BBBB\n"
        ));
        assert_eq!(k.len(), 4);
        assert!(k[0].gate);
        assert_eq!(k[0].options, ["restrict"]);
        assert_eq!(k[0].comment, "owner@mac");
        assert!(!k[1].gate);
        assert_eq!(
            k[1].options,
            ["from=\"192.0.2.0/24\"", "command=\"/bin/echo a,b\""]
        );
        assert_eq!(k[1].comment, "backup job");
        assert!(!k[2].gate, "the gate without restrict lets ssh -N forward");
        assert!(!k[3].gate && k[3].options.is_empty() && k[3].kind == "ssh-ed25519");
        let rt = Route {
            label: "sshd".into(),
            keys: vec![("/root/.ssh/authorized_keys".into(), k)],
            ..Route::default()
        };
        let out = render(&judge(0, &[], std::slice::from_ref(&rt), 0), &[rt], 0);
        assert!(!out.contains("AAAA"), "{out}");
    }

    #[test]
    fn sshd_t_and_root_paths_read_as_sshd_prints_them() {
        let m = t("PermitRootLogin prohibit-password\nauthorizedkeysfile .ssh/authorized_keys .ssh/authorized_keys2\n");
        assert_eq!(m["permitrootlogin"], "prohibit-password");
        assert_eq!(
            m["authorizedkeysfile"],
            ".ssh/authorized_keys .ssh/authorized_keys2"
        );
        assert_eq!(
            root_path(".ssh/authorized_keys"),
            "/root/.ssh/authorized_keys"
        );
        assert_eq!(root_path("/etc/ssh/keys/%u"), "/etc/ssh/keys/root");
        assert_eq!(root_path("%h/.ssh/k"), "/root/.ssh/k");
        assert_eq!(root_path("/a/%%x"), "/a/%x");
    }

    #[test]
    fn a_gated_root_with_a_missing_keys2_is_clean() {
        let r = good_route();
        assert!(r.red.is_empty(), "{:?}", r.red);
        assert_eq!(r.keys.len(), 1);
    }

    #[test]
    fn a_key_in_authorized_keys2_around_the_gate_is_red() {
        let r = judge_route(
            "sshd",
            &t("authorizedkeysfile .ssh/authorized_keys .ssh/authorized_keys2\n"),
            &files(&[("/root/.ssh/authorized_keys2", "ssh-ed25519 AAAA other\n")]),
        );
        assert_eq!(r.red.len(), 1, "{:?}", r.red);
        assert!(r.red[0].starts_with("/root/.ssh/authorized_keys2"));
    }

    #[test]
    fn a_key_file_that_cannot_be_read_is_red() {
        let r = judge_route(
            "sshd",
            &t("authorizedkeysfile .ssh/authorized_keys\n"),
            &files(&[("/root/.ssh/authorized_keys", "EACCES")]),
        );
        assert_eq!(r.red.len(), 1, "{:?}", r.red);
    }

    #[test]
    fn a_key_command_is_red() {
        for k in ["authorizedkeyscommand", "authorizedprincipalscommand"] {
            let r = judge_route("sshd", &t(&format!("{k} /usr/bin/x %u\n")), &files(&[]));
            assert_eq!(r.red.len(), 1, "{k}: {:?}", r.red);
        }
    }

    #[test]
    fn certificates_for_root_must_be_forced_to_the_gate() {
        let cas = "trustedusercakeys /etc/ssh/ca.pub\n";
        let r = judge_route("sshd", &t(cas), &files(&[]));
        assert_eq!(r.red.len(), 1, "no principals file: {:?}", r.red);
        let with = format!("{cas}authorizedprincipalsfile /etc/ssh/principals/%u\n");
        let r = judge_route(
            "sshd",
            &t(&with),
            &files(&[("/etc/ssh/principals/root", "ez2:jn:owner\n")]),
        );
        assert_eq!(r.red.len(), 1, "a principal not forced: {:?}", r.red);
        let ok = format!("{GATED} ez2:jn:owner\n");
        let r = judge_route(
            "sshd",
            &t(&with),
            &files(&[("/etc/ssh/principals/root", &ok)]),
        );
        assert!(r.red.is_empty(), "{:?}", r.red);
    }

    #[test]
    fn root_login_no_closes_the_way() {
        let r = judge_route(
            "sshd",
            &t("permitrootlogin no\nauthorizedkeysfile .ssh/authorized_keys\nauthorizedkeyscommand /x\n"),
            &files(&[("/root/.ssh/authorized_keys", "ssh-ed25519 AAAA other\n")]),
        );
        assert!(r.root_closed && r.red.is_empty());
    }

    const ST0: &str = "Name:\tsshd\nUid:\t0\t0\t0\t0\n";
    const NS: &str = "mnt:[4026531841]";

    #[test]
    fn only_the_hosts_own_root_sshd_is_a_listener() {
        let title =
            b"sshd: /usr/sbin/sshd -D -f /etc/ssh/sshd_config_cert [listener] 0 of 10-100 startups";
        assert_eq!(
            host_listener(SSHD_BIN, ST0, NS, NS, title),
            Some(Some("/etc/ssh/sshd_config_cert".to_owned()))
        );
        assert_eq!(
            host_listener(
                SSHD_BIN,
                ST0,
                NS,
                NS,
                b"sshd: /usr/sbin/sshd -D [listener] 0 of 10"
            ),
            Some(None)
        );
        assert_eq!(
            host_listener(
                SSHD_BIN,
                ST0,
                NS,
                NS,
                b"/usr/sbin/sshd\0-D\0-f\0/etc/ssh/other\0"
            ),
            Some(Some("/etc/ssh/other".to_owned()))
        );
        // a CT's sshd (another mount namespace), another program, another user, a child
        assert_eq!(
            host_listener(SSHD_BIN, ST0, "mnt:[4026532999]", NS, title),
            None
        );
        assert_eq!(host_listener("/tmp/sshd", ST0, NS, NS, title), None);
        assert_eq!(
            host_listener(SSHD_BIN, "Uid:\t1000\t0\t0\t0\n", NS, NS, title),
            None
        );
        assert_eq!(
            host_listener(SSHD_BIN, ST0, NS, NS, b"sshd: root@notty"),
            None
        );
        assert_eq!(host_listener(SSHD_BIN, ST0, "", "", title), None);
    }

    #[test]
    fn root_with_a_keyless_way_in_is_red() {
        for k in KEYLESS_AUTH {
            let r = judge_route(
                "sshd",
                &t(&format!("permitrootlogin yes\n{k} yes\n")),
                &files(&[]),
            );
            assert_eq!(r.red.len(), 1, "{k}: {:?}", r.red);
        }
        let r = judge_route(
            "sshd",
            &t("permitrootlogin prohibit-password\npasswordauthentication yes\n"),
            &files(&[]),
        );
        assert!(r.red.is_empty(), "keys only for root: {:?}", r.red);
    }

    fn dirs(m: &[(&str, &[&str])]) -> impl Fn(&str) -> Result<Vec<String>, String> {
        let m: Vec<(String, Vec<String>)> = m
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.iter().map(|s| (*s).to_owned()).collect()))
            .collect();
        move |d: &str| {
            m.iter()
                .find(|(k, _)| k == d)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| "not found".to_owned())
        }
    }

    #[test]
    fn a_match_block_anywhere_in_the_settings_is_red() {
        let mut out = Vec::new();
        let f = files(&[
            (
                "/etc/ssh/sshd_config",
                "Include /etc/ssh/sshd_config.d/*.conf\nPermitRootLogin prohibit-password\n",
            ),
            (
                "/etc/ssh/sshd_config.d/10-a.conf",
                "PasswordAuthentication no\n",
            ),
            (
                "/etc/ssh/sshd_config.d/20-b.conf",
                "  match Address 192.0.2.0/24\n  PermitRootLogin yes\n",
            ),
            ("/etc/ssh/sshd_config.d/note.txt", "Match All\n"),
        ]);
        let d = dirs(&[(
            "/etc/ssh/sshd_config.d",
            &["20-b.conf", "10-a.conf", "note.txt"],
        )]);
        match_reds("/etc/ssh/sshd_config", &f, &d, 0, &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].starts_with("/etc/ssh/sshd_config.d/20-b.conf: a Match block"),
            "{out:?}"
        );
        let mut clean = Vec::new();
        let f = files(&[(
            "/etc/ssh/sshd_config",
            "# Match User x\nPermitRootLogin no\n",
        )]);
        match_reds("/etc/ssh/sshd_config", &f, &dirs(&[]), 0, &mut clean);
        assert!(clean.is_empty(), "{clean:?}");
    }

    #[test]
    fn keyword_equals_value_is_read_like_keyword_space_value() {
        assert_eq!(keyword("Include=/etc/x.conf"), ("Include", "/etc/x.conf"));
        assert_eq!(
            keyword("  Match = Address 192.0.2.0/24"),
            ("Match", "Address 192.0.2.0/24")
        );
        assert_eq!(keyword("PermitRootLogin no"), ("PermitRootLogin", "no"));
        let mut out = Vec::new();
        let f = files(&[
            ("/etc/ssh/sshd_config", "Include=/etc/ssh/extra.conf\n"),
            ("/etc/ssh/extra.conf", "Match=Address 192.0.2.0/24\n"),
        ]);
        match_reds("/etc/ssh/sshd_config", &f, &dirs(&[]), 0, &mut out);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(
            out[0].starts_with("/etc/ssh/extra.conf: a Match block"),
            "{out:?}"
        );
    }

    #[test]
    fn a_replaced_sshd_program_is_told_apart() {
        assert_eq!(exe_kind("/usr/sbin/sshd"), Some(false));
        assert_eq!(exe_kind("/usr/sbin/sshd (deleted)"), Some(true));
        assert_eq!(exe_kind("/usr/sbin/sshd-x"), None);
        assert_eq!(exe_kind("/tmp/usr/sbin/sshd"), None);
    }

    #[test]
    fn settings_that_cannot_be_followed_are_red() {
        let mut out = Vec::new();
        match_reds("/etc/ssh/sshd_config", &files(&[]), &dirs(&[]), 0, &mut out);
        assert_eq!(out.len(), 1, "missing main file: {out:?}");
        let mut out = Vec::new();
        let f = files(&[(
            "/etc/ssh/sshd_config",
            "Include /etc/ssh/d?/x.conf\nInclude rel.d/*.conf\n",
        )]);
        match_reds("/etc/ssh/sshd_config", &f, &dirs(&[]), 0, &mut out);
        assert_eq!(
            out.len(),
            2,
            "a ? pattern and a folder that cannot be listed: {out:?}"
        );
        let mut out = Vec::new();
        let f = files(&[("/etc/ssh/sshd_config", "Include /etc/ssh/d/*a*.conf\n")]);
        match_reds(
            "/etc/ssh/sshd_config",
            &f,
            &dirs(&[("/etc/ssh/d", &["xay.conf"])]),
            0,
            &mut out,
        );
        assert_eq!(out.len(), 1, "two * in a name: {out:?}");
        let mut out = Vec::new();
        let f = files(&[("/etc/ssh/sshd_config", "Include /etc/ssh/sshd_config\n")]);
        match_reds("/etc/ssh/sshd_config", &f, &dirs(&[]), 0, &mut out);
        assert_eq!(out.len(), 1, "a loop stops at the depth: {out:?}");
    }

    fn ready_lines() -> Vec<GateLine> {
        let mut g = green(8, "pct list");
        g.extend(green(1, "scp -t /x"));
        g.extend(green(1, "internal-sftp"));
        g
    }

    #[test]
    fn ten_green_of_three_kinds_with_equal_counts_is_ready() {
        let r = judge(10, &ready_lines(), &[good_route()], 0);
        assert!(r.ready, "{:?}", r.why);
        assert_eq!(r.verdict, "green");
    }

    #[test]
    fn a_login_around_the_gate_is_red() {
        let r = judge(11, &ready_lines(), &[good_route()], 0);
        assert_eq!(r.verdict, "red");
        assert!(!r.ready);
    }

    #[test]
    fn a_red_line_is_red() {
        let mut g = ready_lines();
        g.push(
            parse_gate_line(&line("2026-12-06T08:00:00Z", "red", "gate-error-keys", "x")).unwrap(),
        );
        let r = judge(11, &g, &[good_route()], 0);
        assert_eq!(r.verdict, "red");
        assert_eq!(r.red_reasons.get("gate-error-keys"), Some(&1));
    }

    #[test]
    fn a_way_in_around_the_gate_is_red() {
        let around = judge_route("sshd", &t("authorizedkeyscommand /x\n"), &files(&[]));
        let r = judge(10, &ready_lines(), &[good_route(), around], 0);
        assert_eq!(r.verdict, "red");
        assert_eq!(r.routes_red, 1);
        assert!(!r.ready);
    }

    #[test]
    fn no_sshd_judged_is_red() {
        let r = judge(10, &ready_lines(), &[], 0);
        assert_eq!(r.verdict, "red");
    }

    #[test]
    fn a_yellow_line_keeps_it_from_enforce() {
        let mut g = ready_lines();
        g.push(parse_gate_line(&line("2026-12-06T08:00:00Z", "yellow", "no-ticket", "x")).unwrap());
        let r = judge(11, &g, &[good_route()], 0);
        assert_eq!(r.verdict, "yellow");
        assert!(!r.ready);
    }

    #[test]
    fn too_few_greens_or_a_missing_kind_is_not_ready() {
        let mut nine = green(7, "pct list");
        nine.extend(green(1, "scp -t /x"));
        nine.extend(green(1, "internal-sftp"));
        let r = judge(9, &nine, &[good_route()], 0);
        assert_eq!(r.verdict, "green");
        assert!(!r.ready, "nine greens of three kinds");
        let r = judge(10, &green(10, "pct list"), &[good_route()], 0);
        assert_eq!(r.verdict, "green");
        assert!(!r.ready);
    }

    #[test]
    fn lines_before_the_window_are_not_counted() {
        let mut g = ready_lines();
        g.push(
            parse_gate_line(&line("2026-12-01T00:00:00Z", "red", "gate-error-keys", "x")).unwrap(),
        );
        let since = parse_iso_utc("2026-12-05T00:00:00Z").unwrap();
        let r = judge(10, &g, &[good_route()], since);
        assert!(r.ready, "{:?}", r.why);
    }

    #[test]
    fn iso_utc_and_parse_go_both_ways() {
        for s in [0, 1_709_208_000, 1_796_540_400, 4_102_444_799] {
            assert_eq!(parse_iso_utc(&iso_utc(s)), Some(s));
        }
    }

    #[test]
    fn since_takes_minutes_hours_days_up_to_31_days() {
        assert_eq!(parse_since("72h"), Some(259_200));
        assert_eq!(parse_since("3d"), Some(259_200));
        assert_eq!(parse_since("90m"), Some(5400));
        for bad in ["0h", "32d", "h", "", "5s", "-1h"] {
            assert_eq!(parse_since(bad), None, "{bad}");
        }
    }
}
