// SPDX-License-Identifier: Apache-2.0
//! `entry site <code> …`: what a host card may look at and clear in one of its customer's sites
//! (IFACE-host-site-ai r1 a). The code is the customer table's own of 8 characters; which site
//! that is was settled by [`crate::cardcall`] before anything here is reached.
//!
//! ```text
//! status
//! logs <wp|php|nginx|db|web> [lines <1..=2000>] [minutes <1..=10080> | since-push <push_id>]
//! cache flush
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
//! * A file has no index by time: a line without a time of its own belongs to the one before it.
//!
//! Linux host only; nothing here is for Windows.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use aib_cloud::customer::Request;
use aib_cloud::errsum::line_time;
use aib_cloud::site::SiteSpec;
use aib_cloud::svc::{self, LogSource, HIDDEN, LOG_LINES_MAX, LOG_MINUTES_MAX};

use crate::site_push_plan as plan;

/// Where a log is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// WordPress's own file, and the journals.
    Of(LogSource),
    /// The web server's error file.
    Web,
}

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
}

/// What the words after the site's code ask, or `None`.
pub fn parse<'a>(words: &[&'a str]) -> Option<Ask<'a>> {
    let (source, mut more) = match words {
        ["status"] => return Some(Ask::Status),
        ["cache", "flush"] => return Some(Ask::CacheFlush),
        ["logs", "web", more @ ..] => (Source::Web, more),
        ["logs", s, more @ ..] => (Source::Of(LogSource::parse(s)?), more),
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
            No::Absent => ("log absent\n", 0),
            No::Unread => ("log unread\n", 3),
            No::PushUnknown => ("log push_id_unknown\n", 2),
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
            // only the web server's own times are the container's local ones
            let off = if source == Source::Web { off } else { 0 };
            let at = |l: &str| {
                let t = i64::try_from(line_time(l)?).ok()?;
                u64::try_from(t - off).ok()
            };
            let times: Vec<Option<u64>> = all.iter().map(|l| at(l)).collect();
            // written in order: what follows the last old line is new, with its own further lines
            let old = times.iter().rposition(|t| t.is_some_and(|t| t < since));
            let from = old.map_or(0, |i| {
                let next = times[i + 1..].iter().position(Option::is_some);
                next.map_or(all.len(), |n| i + 1 + n)
            });
            (from, all.is_empty() || times.iter().any(Option::is_some))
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
/// `client:`, every other IPv4 address, and what follows a `?` in an address they asked for.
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
    // asked-for addresses: `?` up to the next blank or quote
    let text = std::mem::take(&mut out);
    let mut rest = text.as_str();
    while let Some(at) = rest.find('?') {
        let after = &rest[at + 1..];
        let end = after.find([' ', '"', '\'', ',']).unwrap_or(after.len());
        out.push_str(&rest[..=at]);
        if end > 0 {
            out.push_str(HIDDEN);
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    hide_v4(&out)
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
        "log ok lines={} cut={} times={}\n",
        p.lines.len(),
        yes(p.cut, "yes", "no"),
        yes(p.timed, "read", "unread"),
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

/// `logs` and `cache flush` of a site the card reaches. `None`: `status`, which the customer's
/// own grammar answers.
pub fn run(site: &str, code: &str, ask: Ask, now: u64) -> Option<(String, u8)> {
    match ask {
        Ask::Status => None,
        Ask::CacheFlush => Some(cache(site)),
        Ask::Logs {
            source,
            lines,
            since,
        } => Some(logs(site, code, (source, lines, since), now).map_or_else(
            |no| {
                let (word, rc) = no.answer();
                (word.to_owned(), rc)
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
        assert_eq!(No::Absent.answer(), ("log absent\n", 0));
        assert_eq!(No::Unread.answer(), ("log unread\n", 3));
        assert_eq!(No::PushUnknown.answer(), ("log push_id_unknown\n", 2));
    }

    /// afb95 L5: who came to the site is not the AI's to read; what broke is.
    #[test]
    fn a_visitor_is_not_in_the_web_servers_lines() {
        let hide = svc::HostHide::new(&["node7".to_owned()], "", 112);
        let line = "2026/11/30 11:00:00 [error] 8#8: *9 FastCGI sent in stderr: \"PHP message: \
            PHP Fatal error: Uncaught Error: no such function in \
            /var/www/s-abc123/wp-content/plugins/foo/x.php:31 for 198.51.100.8, ver 8.5.12\" while \
            reading, client: 2001:db8::7, server: shop.example.test, request: \"GET \
            /reset/?login=ann&k=Zq81 HTTP/2.0\", referrer: \"https://shop.example.test/?mail=a@b.c\" \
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
            "server: shop.example.test",
        ] {
            assert!(out.contains(kept), "reason: {kept} not in {out}");
        }
        assert_eq!(hide_v4("1.2.3.4. v1.2.3 ..5 9"), "[hidden]. v1.2.3 ..5 9");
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
