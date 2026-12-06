// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host login-gate report [--since 72h] [--log <file>] [--keys <file>]` — is the
//! login gate ready to go from log mode to enforce (PLAN-host-login-gate-6770f-1205 r1 §1 part
//! e; the bar is GAP-host-manage-GA-08de5-1205 「可切的判準」 1–5, Andy 21:07: 2–3 days of log
//! mode, used every day, no wrong refusal).
//!
//! Read only. Three sources, each read once and bounded:
//! - **sshd's own count**: the journal of sshd since the start of the window, every
//!   `Accepted <method> for root from` line (one per root login, whatever the key).
//! - **the gate's lines**: logins.log (and its kept copies `.1` … `.3`) from the start of the
//!   window; lines the gate could not write there went to sshd's journal (D4), and are counted
//!   from there as red `gate-log-write-failed`.
//! - **root's authorized_keys**: each line's key type, whether it runs through the gate
//!   (`command="/usr/local/sbin/ez2-login-gate"`), its other options and its comment. The key
//!   itself is never printed.
//!
//! The verdict:
//! - **red**: sshd counted a different number of root logins than the gate wrote lines (a
//!   login went around the gate); any red line (the gate's own error); a root key that does
//!   not run through the gate; logins.log not readable.
//! - **yellow**: any yellow line (no ticket, let in by log mode). Each has to be put to a
//!   sheet or explained by a person; this command cannot do that.
//! - **ready for enforce** only when red and yellow are 0 and there are at least
//!   [`GREEN_MIN`] green lines covering a command, scp and sftp.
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
pub const KEYS: &str = "/root/.ssh/authorized_keys";
pub const GATE_BIN: &str = "/usr/local/sbin/ez2-login-gate";
/// The kept copies of logins.log the gate rotates to (`login_gate::LOG_KEEP`).
pub const LOG_KEEP: u32 = 3;
/// Green lines needed before enforce (GAP 判準 4: N ≥ 10).
pub const GREEN_MIN: u32 = 10;
const JOURNAL_MAX: usize = 32 * 1024 * 1024;
const JOURNAL_SECS: u64 = 60;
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

/// sshd's journal text: how many root logins it accepted, and the gate lines that went there
/// because logins.log could not be written.
pub fn read_journal(text: &str) -> (u32, Vec<GateLine>) {
    let mut accepted = 0;
    let mut gate = Vec::new();
    for l in text.lines() {
        if let Some(p) = l.find("Accepted ") {
            if l[p..].split(' ').nth(2) == Some("for") && l[p..].split(' ').nth(3) == Some("root") {
                accepted += 1;
                continue;
            }
        }
        if let Some(g) = parse_gate_line(l) {
            gate.push(g);
        }
    }
    (accepted, gate)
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
        let options = split_options(opts);
        let gate = options
            .iter()
            .any(|o| o == &format!("command=\"{GATE_BIN}\""));
        let options = options
            .into_iter()
            .filter(|o| o != &format!("command=\"{GATE_BIN}\""))
            .collect();
        out.push(KeyLine {
            kind,
            gate,
            options,
            comment,
        });
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub accepted: u32,
    pub lines: u32,
    pub colors: BTreeMap<String, u32>,
    pub red_reasons: BTreeMap<String, u32>,
    pub yellow_reasons: BTreeMap<String, u32>,
    pub green_kinds: BTreeMap<Kind, u32>,
    pub keys_around: u32,
    pub verdict: &'static str,
    pub why: Vec<String>,
    pub ready: bool,
}

/// The judgment, from what was read; `since` cuts the gate lines to the window.
pub fn judge(
    accepted: u32,
    logged: &[GateLine],
    spilled: &[GateLine],
    keys: &[KeyLine],
    since: u64,
) -> Report {
    let mut colors = BTreeMap::new();
    let mut red_reasons = BTreeMap::new();
    let mut yellow_reasons = BTreeMap::new();
    let mut green_kinds = BTreeMap::new();
    let mut lines = 0;
    let all = logged
        .iter()
        .map(|g| (g, false))
        .chain(spilled.iter().map(|g| (g, true)));
    for (g, spill) in all.filter(|(g, _)| g.at >= since) {
        lines += 1;
        let color = if spill { "red" } else { g.result.as_str() };
        *colors.entry(color.to_owned()).or_insert(0) += 1;
        match color {
            "red" => {
                let r = if spill {
                    "gate-log-write-failed"
                } else {
                    g.reason.as_str()
                };
                *red_reasons.entry(r.to_owned()).or_insert(0) += 1;
            }
            "yellow" => *yellow_reasons.entry(g.reason.clone()).or_insert(0) += 1,
            _ => *green_kinds.entry(g.kind).or_insert(0) += 1,
        }
    }
    let keys_around = u32::try_from(keys.iter().filter(|k| !k.gate).count()).unwrap_or(u32::MAX);
    let mut why = Vec::new();
    if accepted != lines {
        why.push(format!(
            "sshd accepted {accepted} root logins, the gate wrote {lines} lines"
        ));
    }
    if !red_reasons.is_empty() {
        why.push("red gate lines".to_owned());
    }
    if keys_around > 0 {
        why.push(format!(
            "{keys_around} root key(s) do not run through the gate"
        ));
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
        keys_around,
        verdict,
        why,
        ready,
    }
}

pub fn render(r: &Report, keys: &[KeyLine], since: u64) -> String {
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
    for (i, k) in keys.iter().enumerate() {
        s.push_str(&format!(
            "key {} type={} gate={} options={} comment={}\n",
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

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let mut since = SINCE_DEFAULT;
    let mut log = LOG.to_owned();
    let mut keys = KEYS.to_owned();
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
            "--keys" => keys = it.next().ok_or("--keys needs a file")?.clone(),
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
    let Ok(keys_text) = fs::read_to_string(&keys) else {
        eprintln!("could not read {keys}");
        return Ok(3);
    };
    let mut j = Command::new("journalctl");
    j.args(["--no-pager", "-o", "cat", "_COMM=sshd", "--since"])
        .arg(format!("@{from}"));
    let text = match run_capture_bounded(&mut j, Duration::from_secs(JOURNAL_SECS), JOURNAL_MAX) {
        Ok((t, false)) => t,
        Ok((_, true)) => {
            eprintln!("sshd's journal is larger than {JOURNAL_MAX} bytes; use a shorter --since");
            return Ok(3);
        }
        Err(e) => {
            eprintln!("could not read sshd's journal: {e}");
            return Ok(3);
        }
    };
    let (accepted, spilled) = read_journal(&text);
    let key_lines = read_keys(&keys_text);
    let r = judge(accepted, &logged, &spilled, &key_lines, from);
    print!("{}", render(&r, &key_lines, from));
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

    fn gate_key() -> KeyLine {
        read_keys(&format!(
            "restrict,command=\"{GATE_BIN}\" ssh-ed25519 AAAAC3Nz owner@mac\n"
        ))
        .remove(0)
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
    fn a_gate_line_reads_with_or_without_a_journal_prefix() {
        let l = line("2026-12-06T07:00:00Z", "yellow", "no-ticket", "uptime");
        let g = parse_gate_line(&l).unwrap();
        assert_eq!(
            (g.result.as_str(), g.reason.as_str(), g.kind),
            ("yellow", "no-ticket", Kind::Command)
        );
        assert_eq!(parse_gate_line(&format!("sshd[42]: {l}")), Some(g));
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
    fn the_journal_counts_root_logins_and_spilled_gate_lines() {
        let text = format!(
            "Accepted publickey for root from 192.0.2.1 port 1 ssh2: ED25519 SHA256:x\n\
             Accepted publickey for backup from 192.0.2.1 port 1 ssh2\n\
             Accepted password for root from 192.0.2.2 port 2 ssh2\n\
             Failed publickey for root from 192.0.2.3 port 3 ssh2\n\
             {}\n",
            line("2026-12-06T07:00:00Z", "green", "-", "uptime")
        );
        let (n, spilled) = read_journal(&text);
        assert_eq!(n, 2);
        assert_eq!(spilled.len(), 1);
    }

    #[test]
    fn authorized_keys_lines_show_the_gate_and_never_the_key() {
        let k = read_keys(&format!(
            "# comment\n\
             restrict,command=\"{GATE_BIN}\" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAA owner@mac\n\
             from=\"192.0.2.0/24\",command=\"/bin/echo a,b\" ssh-rsa AAAAB3Nza backup job\n\
             ssh-ed25519 AAAAC3NzaC1lZDI1NTE5BBBB\n"
        ));
        assert_eq!(k.len(), 3);
        assert!(k[0].gate);
        assert_eq!(k[0].options, ["restrict"]);
        assert_eq!(k[0].comment, "owner@mac");
        assert!(!k[1].gate);
        assert_eq!(
            k[1].options,
            ["from=\"192.0.2.0/24\"", "command=\"/bin/echo a,b\""]
        );
        assert_eq!(k[1].comment, "backup job");
        assert!(!k[2].gate && k[2].options.is_empty() && k[2].kind == "ssh-ed25519");
        let out = render(&judge(0, &[], &[], &k, 0), &k, 0);
        assert!(!out.contains("AAAA"), "{out}");
    }

    fn ready_lines() -> Vec<GateLine> {
        let mut g = green(8, "pct list");
        g.extend(green(1, "scp -t /x"));
        g.extend(green(1, "internal-sftp"));
        g
    }

    #[test]
    fn ten_green_of_three_kinds_with_equal_counts_is_ready() {
        let g = ready_lines();
        let r = judge(10, &g, &[], &[gate_key()], 0);
        assert!(r.ready, "{:?}", r.why);
        assert_eq!(r.verdict, "green");
    }

    #[test]
    fn a_login_around_the_gate_is_red() {
        let r = judge(11, &ready_lines(), &[], &[gate_key()], 0);
        assert_eq!(r.verdict, "red");
        assert!(!r.ready);
    }

    #[test]
    fn a_red_line_is_red() {
        let mut g = ready_lines();
        g.push(
            parse_gate_line(&line("2026-12-06T08:00:00Z", "red", "gate-error-keys", "x")).unwrap(),
        );
        let r = judge(11, &g, &[], &[gate_key()], 0);
        assert_eq!(r.verdict, "red");
        assert_eq!(r.red_reasons.get("gate-error-keys"), Some(&1));
    }

    #[test]
    fn a_spilled_line_is_red_whatever_its_color() {
        let s = green(1, "uptime");
        let r = judge(11, &ready_lines(), &s, &[gate_key()], 0);
        assert_eq!(r.verdict, "red");
        assert_eq!(r.red_reasons.get("gate-log-write-failed"), Some(&1));
    }

    #[test]
    fn a_key_around_the_gate_is_red() {
        let around = read_keys("ssh-ed25519 AAAA other\n").remove(0);
        let r = judge(10, &ready_lines(), &[], &[gate_key(), around], 0);
        assert_eq!(r.verdict, "red");
        assert_eq!(r.keys_around, 1);
    }

    #[test]
    fn a_yellow_line_keeps_it_from_enforce() {
        let mut g = ready_lines();
        g.push(parse_gate_line(&line("2026-12-06T08:00:00Z", "yellow", "no-ticket", "x")).unwrap());
        let r = judge(11, &g, &[], &[gate_key()], 0);
        assert_eq!(r.verdict, "yellow");
        assert!(!r.ready);
    }

    #[test]
    fn too_few_greens_or_a_missing_kind_is_not_ready() {
        let mut nine = green(7, "pct list");
        nine.extend(green(1, "scp -t /x"));
        nine.extend(green(1, "internal-sftp"));
        let r = judge(9, &nine, &[], &[gate_key()], 0);
        assert_eq!(r.verdict, "green");
        assert!(!r.ready, "nine greens of three kinds");
        let r = judge(10, &green(10, "pct list"), &[], &[gate_key()], 0);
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
        let r = judge(10, &g, &[], &[gate_key()], since);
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
