// SPDX-License-Identifier: Apache-2.0
//! `entry site <code> …`: what a host card may look at and clear in one of its customer's sites
//! (IFACE-host-site-ai r1 a). The code is the customer table's own of 8 characters; which site
//! that is was settled by [`crate::cardcall`] before anything here is reached.
//!
//! ```text
//! status
//! logs <wp|php|nginx|db|web> [lines <1..=2000>] [minutes <1..=10080> | since-push <push_id>]
//! cache flush
//! login-admins
//! info
//! ```
//!
//! * **`logs` says first what became of it**, on a line of its own; what a site wrote into its log
//!   comes after that line and is never read as an answer:
//!   `log ok lines=<n> cut=<yes|no> times=<read|unread>` and then exactly `n` lines, `log absent`
//!   (there is no such file), `log unread` (also for a site we do not go into), `log push_id_unknown`.
//!   Neither of the last three means "no errors".
//! * **`since-push`** takes its time from root's own ledger of pushes, never from who asks.
//! * **`web`** is the web server's error file, where PHP's fatal errors land; the journal of
//!   `nginx` does not have them. It names visitors, so [`web_line`] goes before the mask every log
//!   goes through.
//! * **`login-admins`** (SPEC-site-login-card r8 §二.2 1) lists the site's administrators for the
//!   login card, read only and for the card's owner only, as who may plan a login link
//!   ([`crate::loginlink::admins_answer`] says its lines). Nothing that cannot be read is said
//!   but `unavailable`.
//! * **`info`** (DESIGN-site-info-final-18992) is what the site was given, what it uses and which
//!   versions it runs, each a number, a version or `unread` ([`crate::siteinfocmd`]).
//! * A file has no index by time: a line without a time of its own belongs to the one before it. A
//!   time in a zone not known here starts a line of its own, which is sent and said (`times=unread`).
//!
//! Linux host only; nothing here is for Windows.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use aib_cloud::customer::Request;
use aib_cloud::entryline::{
    CUT_NO, CUT_YES, LOG_ABSENT, LOG_OK, LOG_PUSH_ID_UNKNOWN, LOG_UNREAD, TIMES_READ, TIMES_UNREAD,
};
use aib_cloud::errsum::line_time;
use aib_cloud::site::SiteSpec;
use aib_cloud::svc::{self, LogSource, HIDDEN, LOG_LINES_MAX, LOG_MINUTES_MAX};

use crate::site_push_plan as plan;

/// Where a log is read: the one type aibd writes the line with (DESIGN-site-seat-read-by-card r5
/// §12.1, afb95 r5 L1).
pub use aib_cloud::entryline::Source;

/// From when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Since<'a> {
    Minutes(u32),
    Push(&'a str),
}

/// One thing asked of one site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask<'a> {
    Status,
    Logs {
        source: Source,
        lines: u32,
        since: Since<'a>,
    },
    CacheFlush,
    /// The site's administrators, for the login card.
    LoginAdmins,
    /// What the site was given, what it uses, which versions it runs.
    Info,
}

/// What the words after the site's code ask, or `None`.
pub fn parse<'a>(words: &[&'a str]) -> Option<Ask<'a>> {
    let (source, mut more) = match words {
        ["status"] => return Some(Ask::Status),
        ["cache", "flush"] => return Some(Ask::CacheFlush),
        ["login-admins"] => return Some(Ask::LoginAdmins),
        ["info"] => return Some(Ask::Info),
        // the one word list aibd writes with (aib_cloud::entryline::Source::word)
        ["logs", s, more @ ..] => (Source::parse(s)?, more),
        _ => return None,
    };
    let (mut lines, mut since) = (None, None);
    while let [key, value, rest @ ..] = more {
        let within = |max: u32| {
            let n: u32 = value.parse().ok()?;
            ((1..=max).contains(&n) && n.to_string() == *value).then_some(n)
        };
        let twice = match *key {
            "lines" => lines.replace(within(LOG_LINES_MAX)?).is_some(),
            "minutes" => since
                .replace(Since::Minutes(within(LOG_MINUTES_MAX)?))
                .is_some(),
            "since-push" => since.replace(Since::Push(value)).is_some(),
            _ => return None,
        };
        if twice {
            return None;
        }
        more = rest;
    }
    more.is_empty().then_some(Ask::Logs {
        source,
        lines: lines.unwrap_or(200),
        since: since.unwrap_or(Since::Minutes(60)),
    })
}

impl Ask<'_> {
    /// The word of root's line, and the customer grammar's request whose right it needs.
    pub fn needs(&self) -> (&'static str, Request) {
        match self {
            Ask::Status => ("entry-status", Request::Status),
            Ask::CacheFlush => ("entry-cache-flush", Request::CacheFlush),
            // the right of the login link; card-call asks for the owner besides
            Ask::LoginAdmins => ("entry-login-admins", Request::LoginLink),
            Ask::Info => ("entry-info", Request::Status),
            Ask::Logs { .. } => (
                "entry-logs",
                Request::Logs {
                    source: LogSource::Nginx,
                    lines: 1,
                    minutes: 1,
                },
            ),
        }
    }
}

/// What a log's answer is when it is not the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    Absent,
    Unread,
    PushUnknown,
}

impl No {
    fn answer(self) -> (&'static str, u8) {
        match self {
            No::Absent => (LOG_ABSENT, 0),
            No::Unread => (LOG_UNREAD, 3),
            No::PushUnknown => (LOG_PUSH_ID_UNKNOWN, 2),
        }
    }
}

/// The second a log is wanted from. `ledger` is root's list of the site's pushes: `Ok(None)` when
/// there never was one, `Err` when it could not be read.
fn since_of(since: Since, ledger: Result<Option<String>, ()>, now: u64) -> Result<u64, No> {
    let id = match since {
        Since::Minutes(m) => return Ok(now.saturating_sub(u64::from(m) * 60)),
        Since::Push(id) => id,
    };
    let text = ledger.map_err(|()| No::Unread)?.ok_or(No::PushUnknown)?;
    let rows = plan::ledger_rows(&text).ok_or(No::Unread)?;
    let row = rows
        .iter()
        .find(|r| r.push_id == id)
        .ok_or(No::PushUnknown)?;
    plan::ledger_secs(&row.at).ok_or(No::Unread)
}

/// Root's ledger of the site with this code of 8.
fn ledger(state: &Path, code: &str) -> Result<Option<String>, ()> {
    let path = plan::ledger_path(state, code);
    match std::fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => aib_cloud_host::site_operation_proof::read_host_policy(&path, 0, 1024 * 1024)
            .map(Some)
            .ok_or(()),
    }
}

/// The last lines of the first of the files `$3…` that is there: `$1` lines of it and at most
/// `$2` bytes, the newest kept. First one line: `ok` and the container's offset from UTC (the web
/// server writes local time), `absent`, or `unread`. A folder that cannot be looked into is
/// `unread`, and so is a link: neither says the file is not there.
///
/// A file just rotated is empty while the error is in the one before it, so `.1` is read in front of
/// it. Older ones are packed and not read: ` older` after the offset says there are some.
const FILE_SH: &str = "n=\"$1\"; b=\"$2\"; shift 2; for f in \"$@\"; do d=\"${f%/*}\"; \
[ -d \"$d\" ] && [ -x \"$d\" ] || { echo unread; exit 0; }; \
[ -e \"$f\" ] || [ -L \"$f\" ] || continue; \
[ -f \"$f\" ] && [ ! -L \"$f\" ] && [ -r \"$f\" ] || { echo unread; exit 0; }; \
p=\"$f.1\"; [ -e \"$p\" ] || [ -L \"$p\" ] || p=; \
[ -z \"$p\" ] || { [ -f \"$p\" ] && [ ! -L \"$p\" ] && [ -r \"$p\" ]; } || { echo unread; exit 0; }; \
m=; for g in \"$f.1.gz\" \"$f.2\" \"$f.2.gz\"; do [ ! -e \"$g\" ] || m=' older'; done; \
echo \"ok $(date +%z)$m\"; \
{ [ -z \"$p\" ] || tail -n \"$n\" -- \"$p\"; tail -n \"$n\" -- \"$f\"; } \
| tail -n \"$n\" | tail -c \"$b\"; exit 0; done; echo absent";

/// The same of a journal: unit `$3` since `$4`.
const JOURNAL_SH: &str = "o=$(journalctl -q --no-pager -o short-iso -u \"$3\" --since \"$4\" \
-n \"$1\") || { echo unread; exit 0; }; echo 'ok +0000'; \
[ -z \"$o\" ] || printf '%s\\n' \"$o\" | tail -c \"$2\"";

/// The most bytes of a log read.
fn bytes_max() -> usize {
    svc::log_bytes_max(LOG_LINES_MAX)
}

/// The command that reads a log in the site's container. WordPress's file is in the site's own
/// folders and is read as the site's user; the web server's is not, and is read as the
/// container's root, at a path of ours.
fn argv(spec: &SiteSpec, source: Source, since: u64) -> Vec<String> {
    let mut a: Vec<String> = ["pct", "exec", &spec.ct.to_string(), "--"]
        .map(str::to_owned)
        .into();
    let (sh, rest) = match source {
        Source::Of(LogSource::Wp) => {
            a.extend(["sudo", "-u", &spec.code, "--"].map(str::to_owned));
            (FILE_SH, vec![svc::wp_log_path(spec)])
        }
        // a site's own file where its server block names one, else the server's
        Source::Web => (
            FILE_SH,
            vec![
                format!("/var/log/nginx/{}.error.log", spec.code),
                crate::errorscmd::NGINX_LOG.to_owned(),
            ],
        ),
        Source::Of(LogSource::Nginx) => (JOURNAL_SH, vec!["nginx.service".to_owned()]),
        Source::Of(LogSource::Php) => (JOURNAL_SH, vec!["php*-fpm.service".to_owned()]),
        Source::Of(LogSource::Db) => (JOURNAL_SH, vec!["mariadb.service".to_owned()]),
    };
    a.extend(["sh", "-c", sh, "sh"].map(str::to_owned));
    // one line more than may be sent tells "that many" from "more than that"
    a.extend([(LOG_LINES_MAX + 1).to_string(), bytes_max().to_string()]);
    a.extend(rest);
    if sh == JOURNAL_SH {
        a.push(format!("@{since}"));
    }
    a
}

/// `+0800` as seconds.
fn offset(z: &str) -> Option<i64> {
    let sign = match z.get(..1)? {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let n = z.get(1..)?;
    if n.len() != 4 || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (i64, i64) = (n[..2].parse().ok()?, n[2..].parse().ok()?);
    Some(sign * (h * 3600 + m * 60))
}

/// When a line that has a time of its own was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    At(u64),
    /// In a zone that is not known here.
    Unknown,
}

/// The offset of a zone as PHP names it. A plugin that sets its own zone changes what PHP writes
/// into the same file (aeb5c M1); there is no table of zones here, only the one most sites have.
fn zone_offset(zone: &str) -> Option<i64> {
    match zone {
        "UTC" | "GMT" | "Etc/UTC" => Some(0),
        "Asia/Taipei" => Some(8 * 3600),
        _ => offset(&zone.replace(':', "")),
    }
}

/// The time at the start of a line, in the one form its writer uses: a further line of a message
/// that happens to start with another form's date is not a line of its own. `off`: the container's.
fn when(line: &str, source: Source, off: i64) -> Option<When> {
    let (t, off) = if source == Source::Web {
        // 2026/11/30 12:34:56 [error] …, local
        let own = line.get(4..5) == Some("/") && line.get(19..21) == Some(" [");
        (line_time(line).filter(|_| own)?, Some(off))
    } else {
        // [30-Nov-2026 12:34:56 UTC] …
        let (stamp, _) = line.strip_prefix('[')?.split_once(']')?;
        let (clock, zone) = stamp.rsplit_once(' ')?;
        (line_time(&format!("[{clock} UTC]"))?, zone_offset(zone))
    };
    let at = off.and_then(|o| u64::try_from(i64::try_from(t).ok()? - o).ok());
    Some(at.map_or(When::Unknown, When::At))
}

/// What is sent of a log.
#[derive(Debug, PartialEq, Eq)]
struct Picked<'t> {
    lines: Vec<&'t str>,
    cut: bool,
    /// Whether the lines could be told apart by time.
    timed: bool,
}

/// The newest `want` lines from `since` on, out of what the container printed. `more`: it printed
/// beyond what is read.
fn pick(out: &str, source: Source, since: u64, want: u32, more: bool) -> Result<Picked<'_>, No> {
    let (head, body) = out.split_once('\n').ok_or(No::Unread)?;
    let (head, older) = match head.strip_suffix(" older") {
        Some(h) => (h, true),
        None => (head, false),
    };
    let off = match head.split_once(' ') {
        None if head == "absent" => return Err(No::Absent),
        Some(("ok", z)) => offset(z).ok_or(No::Unread)?,
        _ => return Err(No::Unread),
    };
    let full = body.len() >= bytes_max();
    // cut by bytes, the first line may start in the middle: a secret without its name in front
    // would not be masked
    let body = if full {
        body.split_once('\n').map_or("", |(_, rest)| rest)
    } else {
        body
    };
    let all: Vec<&str> = body.lines().collect();
    let (from, timed) = match source {
        Source::Web | Source::Of(LogSource::Wp) => {
            let times: Vec<Option<When>> = all.iter().map(|l| when(l, source, off)).collect();
            let is_old = |t: &Option<When>| matches!(t, Some(When::At(t)) if *t < since);
            // written in order: what follows the last old line is new, with its own further lines
            let old = times.iter().rposition(is_old);
            let from = old.map_or(0, |i| {
                let next = times[i + 1..].iter().position(Option::is_some);
                next.map_or(all.len(), |n| i + 1 + n)
            });
            let known = times.iter().any(|t| matches!(t, Some(When::At(_))));
            let unsure = times[from..].contains(&Some(When::Unknown));
            (from, all.is_empty() || (known && !unsure))
        }
        // the journal was asked by time
        Source::Of(LogSource::Nginx | LogSource::Php | LogSource::Db) => (0, true),
    };
    let new = &all[from..];
    let want = usize::try_from(want).unwrap_or(usize::MAX);
    let skip = new.len().saturating_sub(want);
    Ok(Picked {
        lines: new[skip..].to_vec(),
        // the file went on before what was read, and all that was read is wanted
        cut: more || skip > 0 || (from == 0 && (full || older)),
        timed,
    })
}

/// A line of the web server's error file without who the visitor was: the address after
/// `client:`, every other address, and what follows a `?` in an address they asked for.
fn web_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("client: ") {
        let after = &rest[at + "client: ".len()..];
        out.push_str(&rest[..at + "client: ".len()]);
        out.push_str(HIDDEN);
        rest = &after[after.find([',', ' ']).unwrap_or(after.len())..];
    }
    out.push_str(rest);
    // asked-for addresses: `?` up to the next blank or `"`. A comma and a `'` may be in one, and the
    // web server writes a `"` in one as `\x22` (afb95 L1)
    let text = std::mem::take(&mut out);
    let mut rest = text.as_str();
    while let Some(at) = rest.find('?') {
        let after = &rest[at + 1..];
        let end = after.find([' ', '"']).unwrap_or(after.len());
        out.push_str(&rest[..=at]);
        if end > 0 {
            out.push_str(HIDDEN);
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    hide_v4(&hide_v6(&out))
}

/// Every word of hex digits, `:` and `.` that reads as an IPv6 address, hidden (afb95 L2). Not a
/// part of a longer word and not without a digit: `Foo::add` and `DB::add` are code.
fn hide_v6(text: &str) -> String {
    let part = |c: char| c.is_ascii_hexdigit() || c == ':' || c == '.';
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let address = |w: &str| {
        w.parse::<std::net::Ipv6Addr>().is_ok() && w.contains(|c: char| c.is_ascii_digit())
    };
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut inside = false;
    while let Some(c) = rest.chars().next() {
        if inside || !part(c) {
            out.push(c);
            inside = word(c);
            rest = &rest[c.len_utf8()..];
            continue;
        }
        let run = &rest[..rest.find(|c| !part(c)).unwrap_or(rest.len())];
        // a `.` or a `:` after an address is the sentence's
        let found = [
            run,
            run.trim_end_matches('.'),
            run.strip_suffix(':').unwrap_or(run),
        ]
        .into_iter()
        .find(|w| address(w) && !rest[w.len()..].starts_with(word));
        out.push_str(if found.is_some() { HIDDEN } else { run });
        rest = &rest[found.unwrap_or(run).len()..];
        inside = found.is_none() && run.ends_with(word);
    }
    out
}

/// Every run of digits and dots that reads as an IPv4 address, hidden.
fn hide_v4(text: &str) -> String {
    let part = |c: char| c.is_ascii_digit() || c == '.';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(|c: char| c.is_ascii_digit()) {
        let run = &rest[at..];
        let end = run.find(|c| !part(c)).unwrap_or(run.len());
        let word = run[..end].trim_end_matches('.');
        out.push_str(&rest[..at]);
        if word.parse::<std::net::Ipv4Addr>().is_ok() {
            out.push_str(HIDDEN);
        } else {
            out.push_str(word);
        }
        rest = &run[word.len()..];
        // the dots left after a word are text
        let dots = rest.len() - rest.trim_start_matches('.').len();
        out.push_str(&rest[..dots]);
        rest = &rest[dots..];
    }
    out.push_str(rest);
    out
}

/// The whole answer of a log.
fn answer(p: &Picked, source: Source, hide: &svc::HostHide) -> String {
    let yes = |b: bool, y: &'static str, n: &'static str| if b { y } else { n };
    let mut out = format!(
        "{LOG_OK} lines={} cut={} times={}\n",
        p.lines.len(),
        yes(p.cut, CUT_YES, CUT_NO),
        yes(p.timed, TIMES_READ, TIMES_UNREAD),
    );
    for l in &p.lines {
        let sent = if source == Source::Web {
            svc::send_line(&web_line(l), hide)
        } else {
            svc::send_line(l, hide)
        };
        out.push_str(&sent);
        out.push('\n');
    }
    out
}

/// A log of the site `site`, whose code of 8 is `code`.
fn logs(
    site: &str,
    code: &str,
    (source, lines, since): (Source, u32, Since),
    now: u64,
) -> Result<String, No> {
    let since = since_of(since, ledger(Path::new(STATE), code), now)?;
    let spec = crate::quarantinecmd::load_spec(site, crate::sitecreatecmd::RECORDS)
        .map_err(|_| No::Unread)?;
    if !crate::customercmd::may_enter(spec.ct) {
        return Err(No::Unread);
    }
    let hide = crate::customercmd::read_host_hide(spec.ct).ok_or(No::Unread)?;
    let a = argv(&spec, source, since);
    let mut cmd = Command::new(&a[0]);
    cmd.args(&a[1..]).env("LC_ALL", "C");
    // the host counts by itself: what prints the log runs in the container
    let (out, more) =
        crate::probe::run_capture_bounded(&mut cmd, Duration::from_secs(30), bytes_max() + 64)
            .map_err(|_| No::Unread)?;
    pick(&out, source, since, lines, more).map(|p| answer(&p, source, &hide))
}

/// What the host keeps for the gate: the pushes' ledgers are in it.
const STATE: &str = "/var/lib/ez2-host-state";

/// The site's caches cleared: what each part did, or how long to wait.
fn cache(site: &str) -> (String, u8) {
    let no = || ("unavailable\n".to_owned(), 3);
    let Ok(spec) = crate::quarantinecmd::load_spec(site, crate::sitecreatecmd::RECORDS) else {
        return no();
    };
    if !crate::customercmd::may_enter(spec.ct) {
        return no();
    }
    let paths = crate::sitecreatecmd::HostPaths::host();
    let runner = &mut crate::sitecreatecmd::HostRunner;
    let done = crate::opstore::OpPlace::host()
        .and_then(|place| crate::cachecmd::customer_clear(&place, &paths, site, runner));
    cache_answer(done)
}

fn cache_answer(done: Result<crate::cachecmd::Cleared, String>) -> (String, u8) {
    match done {
        Ok(c) => (format!("{}\n", c.to_json()), c.exit()),
        // why stays on the host, but for how long to wait
        Err(e) => match crate::cachecmd::too_soon(&e) {
            Some(left) => (format!("cache_too_soon {left}\n"), 2),
            None => ("unavailable\n".to_owned(), 3),
        },
    }
}

/// The site's administrators, read as the site's user; nothing is written.
fn login_admins(site: &str) -> (String, u8) {
    let no = || ("unavailable\n".to_owned(), 3);
    let Ok(spec) = crate::quarantinecmd::load_spec(site, crate::sitecreatecmd::RECORDS) else {
        return no();
    };
    if !crate::customercmd::may_enter(spec.ct) {
        return no();
    }
    match crate::loginlink::admins(&mut crate::sitecreatecmd::HostRunner, &spec) {
        Ok(a) => (crate::loginlink::admins_answer(&a), 0),
        Err(_) => no(),
    }
}

/// `logs`, `cache flush`, `login-admins` and `info` of a site the card reaches. `None`: `status`, which
/// the customer's own grammar answers.
pub fn run(site: &str, code: &str, ask: Ask, now: u64) -> Option<(String, u8)> {
    match ask {
        Ask::Status => None,
        Ask::CacheFlush => Some(cache(site)),
        Ask::LoginAdmins => Some(login_admins(site)),
        Ask::Info => Some(crate::siteinfocmd::answer(site)),
        Ask::Logs {
            source,
            lines,
            since,
        } => Some(logs(site, code, (source, lines, since), now).map_or_else(
            |no| {
                let (word, rc) = no.answer();
                (format!("{word}\n"), rc)
            },
            |text| (text, 0),
        )),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::fs;

    const ID: &str = "0123456789abcdef0123456789abcdef";
    const WP: Source = Source::Of(LogSource::Wp);

    fn ask(line: &str) -> Option<Ask<'_>> {
        parse(&line.split(' ').collect::<Vec<_>>())
    }

    #[test]
    fn the_words_and_nothing_else() {
        assert_eq!(ask("status"), Some(Ask::Status));
        assert_eq!(ask("cache flush"), Some(Ask::CacheFlush));
        assert_eq!(ask("login-admins"), Some(Ask::LoginAdmins));
        assert_eq!(ask("info"), Some(Ask::Info), "reason: info_word");
        // the right it needs is the status's: who may see the one may see the other
        assert_eq!(
            Ask::Info.needs(),
            ("entry-info", Request::Status),
            "reason: info_right"
        );
        let logs = |source, lines, since| {
            Some(Ask::Logs {
                source,
                lines,
                since,
            })
        };
        assert_eq!(ask("logs wp"), logs(WP, 200, Since::Minutes(60)));
        assert_eq!(
            ask("logs web lines 2000 minutes 10080"),
            logs(Source::Web, 2000, Since::Minutes(10080))
        );
        let line = format!("logs web since-push {ID} lines 5");
        assert_eq!(ask(&line), logs(Source::Web, 5, Since::Push(ID)));
        for bad in [
            "",
            "status now",
            "cache",
            "cache flush all",
            "logs",
            "logs access",
            "logs web lines",
            "logs web lines 0",
            "logs web lines 2001",
            "logs web lines 05",
            "logs web lines +5",
            "logs web lines 5 lines 6",
            "logs web minutes 10081",
            "logs web  lines 5",
            "logs web since-push a minutes 5",
            "logs web minutes 5 since-push a",
            "logs web /etc/passwd",
            "login-link",
            "login-admins all",
            "login-admins ops",
            "info all",
            "info php",
            "restart",
            "php-reload",
            "backup",
        ] {
            assert_eq!(ask(bad), None, "reason: {bad:?}");
        }
    }

    #[test]
    fn a_pushs_time_is_the_ledgers() {
        let row = format!("push {ID} 20261130t110000z plugin foo restored\n");
        let of = |id, l| since_of(Since::Push(id), l, 1_900_000_000);
        assert_eq!(of(ID, Ok(Some(row.clone()))), Ok(1_796_036_400));
        assert_eq!(of("other", Ok(Some(row.clone()))), Err(No::PushUnknown));
        assert_eq!(of(ID, Ok(None)), Err(No::PushUnknown));
        assert_eq!(of(ID, Err(())), Err(No::Unread));
        assert_eq!(of(ID, Ok(Some(row + "junk\n"))), Err(No::Unread));
        assert_eq!(since_of(Since::Minutes(2), Err(()), 1000), Ok(880));
    }

    fn spec() -> SiteSpec {
        let rec = serde_json::json!({"site": "s-abc123", "ct": 112, "ip": "10.77.0.12",
            "hosts": "shop.example.test"});
        aib_cloud::site::spec_from_record(&rec).unwrap()
    }

    #[test]
    fn each_source_is_read_where_it_is_and_as_whom() {
        let wp = argv(&spec(), WP, 7);
        assert_eq!(
            wp[..8],
            ["pct", "exec", "112", "--", "sudo", "-u", "s-abc123", "--"]
        );
        assert_eq!(wp.last().unwrap(), "/var/www/s-abc123/wp-content/debug.log");
        let web = argv(&spec(), Source::Web, 7);
        assert_eq!(web[4..7], ["sh", "-c", FILE_SH]);
        assert_eq!(
            web[web.len() - 2..],
            [
                "/var/log/nginx/s-abc123.error.log",
                "/var/log/nginx/error.log"
            ]
        );
        for (s, unit) in [
            (LogSource::Nginx, "nginx.service"),
            (LogSource::Php, "php*-fpm.service"),
            (LogSource::Db, "mariadb.service"),
        ] {
            let a = argv(&spec(), Source::Of(s), 7);
            assert_eq!(a[4..7], ["sh", "-c", JOURNAL_SH]);
            assert_eq!(a[a.len() - 2..], [unit, "@7"], "reason: {unit}");
        }
    }

    /// The script itself, run here on files of the test's own.
    #[cfg(unix)]
    #[test]
    fn a_file_that_is_not_there_is_not_one_that_cannot_be_read() {
        let d = std::env::temp_dir().join(format!("aib-cardentry-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("folder")).unwrap();
        fs::write(d.join("a.log"), "one\ntwo\nthree\n").unwrap();
        std::os::unix::fs::symlink(d.join("a.log"), d.join("link")).unwrap();
        std::os::unix::fs::symlink(d.join("nowhere"), d.join("dangling")).unwrap();
        let sh = |n: &str, b: &str, files: &[&str]| {
            let files = files.iter().map(|f| d.join(f));
            let o = Command::new("sh")
                .args(["-c", FILE_SH, "sh", n, b])
                .args(files)
                .env("TZ", "UTC")
                .output()
                .unwrap();
            String::from_utf8(o.stdout).unwrap()
        };
        assert_eq!(sh("2", "99", &["a.log"]), "ok +0000\ntwo\nthree\n");
        assert_eq!(sh("2", "4", &["a.log"]), "ok +0000\nree\n");
        assert_eq!(sh("1", "99", &["gone", "a.log"]), "ok +0000\nthree\n");
        assert_eq!(sh("2", "99", &["gone", "gone2"]), "absent\n");
        for f in ["link", "dangling", "folder", "nofolder/x"] {
            assert_eq!(sh("2", "99", &[f, "a.log"]), "unread\n", "reason: {f}");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    /// aeb5c B8: the error is in the file before, and the new one is empty.
    #[cfg(unix)]
    #[test]
    fn a_file_just_rotated_is_read_with_the_one_before() {
        let d = std::env::temp_dir().join(format!("aib-cardentry-rot-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let sh = |n: &str| {
            let o = Command::new("sh")
                .args(["-c", FILE_SH, "sh", n, "999"])
                .arg(d.join("e.log"))
                .env("TZ", "UTC")
                .output()
                .unwrap();
            String::from_utf8(o.stdout).unwrap()
        };
        fs::write(d.join("e.log"), "").unwrap();
        assert_eq!(sh("9"), "ok +0000\n");
        fs::write(d.join("e.log.1"), "one\ntwo\n").unwrap();
        assert_eq!(sh("9"), "ok +0000\none\ntwo\n");
        fs::write(d.join("e.log"), "three\n").unwrap();
        assert_eq!(sh("9"), "ok +0000\none\ntwo\nthree\n");
        assert_eq!(sh("2"), "ok +0000\ntwo\nthree\n");
        fs::write(d.join("e.log.2.gz"), "packed").unwrap();
        assert_eq!(sh("1"), "ok +0000 older\nthree\n");
        fs::remove_file(d.join("e.log.1")).unwrap();
        std::os::unix::fs::symlink(d.join("e.log"), d.join("e.log.1")).unwrap();
        assert_eq!(sh("9"), "unread\n");
        fs::remove_dir_all(&d).unwrap();
    }

    /// Packed files are not read: that is a cut, unless what was read goes back far enough.
    #[test]
    fn older_files_are_a_cut_when_they_could_matter() {
        let out = "ok +0000 older\n2026/11/30 11:00:00 [error] 1#1: *1 x\n";
        let cut = |since| pick(out, Source::Web, since, 9, false).map(|p| p.cut);
        assert_eq!(cut(AT), Ok(true));
        assert_eq!(cut(AT + 1), Ok(false));
        let all = out.replace(" older", "");
        assert!(!pick(&all, Source::Web, AT, 9, false).unwrap().cut);
    }

    // 2026-11-30 11:00:00 UTC
    const AT: u64 = 1_796_036_400;

    #[test]
    fn only_what_came_after_with_its_further_lines() {
        let out = "ok +0800\n\
                   #0 of something older\n\
                   [30-Nov-2026 10:59:59 UTC] PHP Warning: old\n\
                   #1 old's own\n\
                   [30-Nov-2026 11:00:00 UTC] PHP Fatal error: new\n\
                   Stack trace:\n\
                   #0 new's own\n";
        let p = pick(out, WP, AT, 200, false).unwrap();
        assert_eq!(
            p.lines,
            [
                "[30-Nov-2026 11:00:00 UTC] PHP Fatal error: new",
                "Stack trace:",
                "#0 new's own"
            ]
        );
        assert!(p.timed && !p.cut, "reason: {p:?}");
        // nothing new is an empty log, not an old one
        let p = pick(out, WP, AT + 1, 200, false).unwrap();
        assert_eq!(p.lines.len(), 0);
        // what cannot be told apart by time is sent and said
        let p = pick("ok +0000\nsomething\n", WP, AT, 200, false).unwrap();
        assert_eq!((p.lines.len(), p.timed), (1, false));
        let p = pick("ok +0000\n", WP, AT, 200, false).unwrap();
        assert_eq!((p.lines.len(), p.timed), (0, true));
    }

    /// aeb5c M1, seen in a real debug.log: WordPress writes UTC, and after a plugin set its own zone
    /// PHP writes that one. The new error is not a further line of the old one.
    #[test]
    fn an_error_in_another_zone_is_a_line_of_its_own() {
        let of = |stamp: &str, since| {
            let out = format!(
                "ok +0000\n[30-Nov-2026 10:59:59 UTC] PHP Warning: old\n#0 old's own\n\
                 [30-Nov-2026 {stamp}] PHP Fatal error: new\n#0 new's own\n"
            );
            let p = pick(&out, WP, since, 200, false).unwrap();
            assert!(
                p.lines.first().is_none_or(|l| l.ends_with("new")),
                "reason: {stamp} {p:?}"
            );
            (p.lines.len(), p.timed)
        };
        for known in ["19:00:00 Asia/Taipei", "12:00:00 +01:00", "11:00:00 GMT"] {
            assert_eq!(of(known, AT), (2, true), "reason: {known}");
            assert_eq!(of(known, AT + 1), (0, true), "reason: {known}");
        }
        // a zone that is not known: sent, and said
        assert_eq!(of("06:00:00 America/New_York", AT), (2, false));
        assert_eq!(of("06:00:00 America/New_York", AT + 1), (2, false));
    }

    /// aeb5c L2: what a message prints may start with a date of another form.
    #[test]
    fn a_further_line_that_starts_with_a_date_is_not_a_line_of_its_own() {
        let iso = "2026-11-30T08:00:00+0000 printed";
        let php = "[30-Nov-2026 08:00:00 UTC] printed";
        let web = "2026/11/30 08:00:00 printed";
        let n = |source, first: &str, more: &str| {
            let out = format!("ok +0000\n{first}\n{more}\n");
            pick(&out, source, AT, 9, false).unwrap().lines.len()
        };
        for more in [iso, web] {
            let first = "[30-Nov-2026 11:00:00 UTC] new";
            assert_eq!(n(WP, first, more), 2, "reason: {more}");
        }
        for more in [iso, php, web] {
            let first = "2026/11/30 11:00:00 [error] 1#1: *1 new";
            assert_eq!(n(Source::Web, first, more), 2, "reason: {more}");
        }
    }

    /// The web server writes the container's local time; WordPress says its own zone.
    #[test]
    fn the_web_servers_times_are_local() {
        let line = "2026/11/30 19:00:00 [error] 1#1: *1 x\n";
        let n = |z: &str, since| {
            let out = format!("ok {z}\n{line}");
            pick(&out, Source::Web, since, 9, false).map(|p| p.lines.len())
        };
        assert_eq!(n("+0800", AT), Ok(1));
        assert_eq!(n("+0800", AT + 1), Ok(0));
        assert_eq!(n("+0000", AT + 8 * 3600), Ok(1));
        assert_eq!(n("-0330", AT + 8 * 3600 + 12_600), Ok(1));
        assert_eq!(n("-0330", AT + 8 * 3600 + 12_601), Ok(0));
        for bad in ["", "0800", "+08", "+08:00", "UTC"] {
            assert_eq!(n(bad, AT), Err(No::Unread), "reason: {bad:?}");
        }
    }

    #[test]
    fn the_newest_are_kept_and_a_cut_is_said() {
        let j = Source::Of(LogSource::Php);
        let p = pick("ok +0000\na\nb\nc\n", j, 0, 2, false).unwrap();
        assert_eq!((p.lines, p.cut), (vec!["b", "c"], true));
        let p = pick("ok +0000\na\nb\nc\n", j, 0, 3, false).unwrap();
        assert_eq!((p.lines.len(), p.cut), (3, false));
        assert!(pick("ok +0000\na\n", j, 0, 3, true).unwrap().cut);
        // cut by bytes in the middle of a line: that line is not sent
        let half = format!("ok +0000\nhunter2 {}\nlast\n", "x".repeat(bytes_max()));
        let p = pick(&half, j, 0, 9, false).unwrap();
        assert_eq!((p.lines, p.cut), (vec!["last"], true));
    }

    #[test]
    fn what_is_not_a_log_is_never_an_empty_one() {
        for (out, no) in [
            ("absent\n", No::Absent),
            ("unread\n", No::Unread),
            ("", No::Unread),
            ("absent", No::Unread),
            ("log ok\n", No::Unread),
        ] {
            assert_eq!(pick(out, WP, 0, 9, false), Err(no), "reason: {out:?}");
        }
        assert_eq!(No::Absent.answer(), ("log absent", 0));
        assert_eq!(No::Unread.answer(), ("log unread", 3));
        assert_eq!(No::PushUnknown.answer(), ("log push_id_unknown", 2));
    }

    /// afb95 L5: who came to the site is not the AI's to read; what broke is.
    #[test]
    fn a_visitor_is_not_in_the_web_servers_lines() {
        let hide = svc::HostHide::new(&["node7".to_owned()], "", 112);
        let line = "2026/11/30 11:00:00 [error] 8#8: *9 FastCGI sent in stderr: \"PHP message: \
            PHP Fatal error: Uncaught Error: no such function in \
            /var/www/s-abc123/wp-content/plugins/foo/x.php:31 for 198.51.100.8, ver 8.5.12\" while \
            reading, client: 2001:db8::7, server: shop.example.test, request: \"GET \
            /reset/?login=ann&k=Zq81,Bea&t='0912 HTTP/2.0\", referrer: \"https://shop.example.test/?mail=a@b.c\" \
            token=abcdef on node7";
        let p = Picked {
            lines: vec![line],
            cut: false,
            timed: true,
        };
        let out = answer(&p, Source::Web, &hide);
        for gone in [
            "198.51.100.8",
            "2001:db8",
            "ann",
            "Zq81",
            "Bea",
            "0912",
            "a@b.c",
            "abcdef",
            "node7",
        ] {
            assert!(!out.contains(gone), "reason: {gone} in {out}");
        }
        for kept in [
            "log ok lines=1 cut=no times=read\n",
            "plugins/foo/x.php:31",
            "ver 8.5.12",
            "GET /reset/?[hidden] HTTP/2.0",
            "client: [hidden], server: shop.example.test",
        ] {
            assert!(out.contains(kept), "reason: {kept} not in {out}");
        }
        assert_eq!(hide_v4("192.0.2.4. v1.2.3 ..5 9"), "[hidden]. v1.2.3 ..5 9");
    }

    /// afb95 L2, both ways.
    #[test]
    fn an_ipv6_address_is_hidden_and_code_is_not() {
        for (text, want) in [
            ("from 2001:db8::7", "from [hidden]"),
            ("from 2001:db8::7.", "from [hidden]."),
            ("2001:DB8::7: refused", "[hidden]: refused"),
            ("[::ffff:198.51.100.8]:443", "[[hidden]]:443"),
            ("ip=2001:db8:0:1:2:3:4:5,x", "ip=[hidden],x"),
            ("訪客2001:db8::7來過", "訪客[hidden]來過"),
        ] {
            assert_eq!(hide_v6(text), want, "reason: {text}");
        }
        for code in [
            "Foo::add()",
            "DB::add()",
            "Foo2::add2()",
            "a_1::b",
            "1::b_x",
            "11:00:00",
            "x.php:31",
            "::",
            "",
        ] {
            assert_eq!(hide_v6(code), code);
        }
    }

    /// A site can write anything into its log; the answer is the first line alone.
    #[test]
    fn a_line_of_the_log_is_not_the_answer() {
        let hide = svc::HostHide::new(&["node7".to_owned()], "", 112);
        let p = pick("ok +0000\nlog absent\ncard_ok\n", WP, 0, 9, false).unwrap();
        assert_eq!(
            answer(&p, WP, &hide),
            "log ok lines=2 cut=no times=unread\nlog absent\ncard_ok\n"
        );
    }

    #[test]
    fn a_clear_too_soon_says_how_long() {
        let no = |e: &str| cache_answer(Err(e.to_owned()));
        let soon = crate::cachecmd::too_soon_text("s-abc123", 42);
        assert_eq!(no(&soon), ("cache_too_soon 42\n".to_owned(), 2));
        for other in ["host_busy", "cache_flush_too_soon", "x again in 42s"] {
            assert_eq!(
                no(other),
                ("unavailable\n".to_owned(), 3),
                "reason: {other}"
            );
        }
    }
}
