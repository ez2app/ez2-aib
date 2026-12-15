//! A card entry's answer, read strictly from its bytes (DESIGN-site-seat-read-by-card-18992-1211
//! r4 §11, r5 §12). A 管理網站 seat's `status`, `logs` and `cache flush` go on the owner card's
//! gate as `entry site <code> …` ([`crate::ez2_host::entry_read`]); the gate hands the card entry's
//! answer back as it was printed, so this reads it here, no I/O:
//!
//! - its size first ([`crate::ez2_host::entry_cap`]), before anything is decoded;
//! - a gate's refusal, a stop, an empty answer;
//! - then the table of r5 §12.4, one row per kind of answer, each with the exit code it must come
//!   with: an answer and an exit code that do not agree are not read (`site_answer_unread`).
//!
//! The protocol is split on `\n` only, its lines are printable ASCII (a `\r` is not read), its
//! words are [`aib_cloud::entryline`]'s, the host's own. JSON is read from the bytes as they are
//! (not UTF-8: not read). Only the lines of a log are text from the site: each is read lossily
//! and whatever could steer whoever reads it ([`steers`]) becomes `�`.
use aib_cloud::entryline::{self as el, EntryAsk};
use serde_json::{Map, Value};

/// More bytes than [`crate::ez2_host::entry_cap`] for the ask.
pub const TOO_LONG: &str = "site_answer_too_long";
/// An answer that is not one of the table's, or that does not agree with its exit code.
pub const UNREAD: &str = "site_answer_unread";
/// Nothing said and exit 3: the host could not answer this time (why stays in its journal); a
/// cache flush's `unavailable`.
pub const UNAVAILABLE: &str = "site_unavailable";
/// Nothing said and exit 2: the host's entry did not let this card read this site (r5 §12.4,
/// aeb5c L9; it cannot be told which refusal).
pub const ENTRY_REFUSED: &str = "site_entry_refused";
/// `log push_id_unknown`.
pub const PUSH_ID_UNKNOWN: &str = "site_push_id_unknown";
/// `log unread`.
pub const LOG_UNREAD: &str = "site_log_unread";
/// `cache_too_soon <seconds>`.
pub const CACHE_TOO_SOON: &str = "site_cache_too_soon";
/// `info busy`: another reading of the site is under way on the host.
pub const INFO_BUSY: &str = "site_info_busy";
/// Beside [`UNREAD`]: a status answered with another shape, an opening site's (afb95 r3 N2).
pub const MAY_BE_OPENING: &str = "site_may_be_opening";

/// What the answer said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// `log ok`: its lines ([`steady`]), whether the host cut them, whether it read their times.
    Log {
        text: Vec<String>,
        cut: bool,
        timed: bool,
    },
    /// `log absent`: no line, or the site does not keep this log.
    LogAbsent,
    /// The site's checks: its record's name (never shown), the exit (0 green, 1 red, 2 warn,
    /// 3 unknown: `verify::exit_code`), the checks as the host lists them.
    Status {
        name: Option<String>,
        exit: u8,
        checks: Vec<Value>,
    },
    /// A cache flush's three parts.
    Cache {
        wordpress: String,
        page_cache: String,
        cloudflare: String,
    },
    /// The site's administrators (the login card): each login and its display name, [`steady`];
    /// and whether the site has more than the host lists (`cut=yes`).
    Admins(Vec<(String, String)>, bool),
    /// What the site was given, uses and runs: the agreed fields only, each checked again.
    Info(Box<aib_cloud::siteinfo::Info>),
    /// The host's own no, read: a fixed code, the seconds to wait, a note.
    No {
        code: &'static str,
        wait_secs: Option<u64>,
        note: Option<&'static str>,
    },
}

fn no(code: &'static str) -> Read {
    Read::No {
        code,
        wait_secs: None,
        note: None,
    }
}

/// What `out` (with exit `rc`, `None` when stopped) answers to `ask`; a fixed code when it is
/// not read.
pub fn read(ask: &EntryAsk, out: &[u8], rc: Option<i32>) -> Result<Read, &'static str> {
    // its size before anything else (afb95 r4 condition 1): never cut and taken
    if out.len() as u64 > crate::ez2_host::entry_cap(ask) {
        return Err(TOO_LONG);
    }
    // the gate refuses before anything runs, so its refusal is the answer's first line; a log
    // below it is written by the site and its visitors and may say anything (afb95 L1)
    if out.starts_with(b"gate_refused\n") {
        let lines: Vec<String> = String::from_utf8_lossy(out)
            .split('\n')
            .map(str::to_owned)
            .collect();
        return Err(crate::ez2_host::refused_code(&lines));
    }
    let Some(rc) = rc else {
        return Err("ez2_timeout");
    };
    if out.is_empty() {
        // the entry's own refusals and failures go to its standard error, which the gate drops
        return match rc {
            255 => Err("ez2_unreachable"),
            3 => Ok(no(UNAVAILABLE)),
            2 => Err(ENTRY_REFUSED),
            _ => Err(UNREAD),
        };
    }
    match ask {
        EntryAsk::Logs { lines, .. } => logs(*lines, out, rc),
        EntryAsk::Status => status(out, rc),
        EntryAsk::CacheFlush => cache(out, rc),
        EntryAsk::LoginAdmins => admins(out, rc),
        EntryAsk::Info => info(out, rc),
    }
}

/// The first line (printable ASCII, so no `\r`) and what follows its `\n`.
fn head(out: &[u8]) -> Option<(&str, &[u8])> {
    let at = out.iter().position(|b| *b == b'\n')?;
    let (h, rest) = (&out[..at], &out[at + 1..]);
    if !h.iter().all(|b| (0x20..0x7f).contains(b)) {
        return None;
    }
    Some((std::str::from_utf8(h).ok()?, rest))
}

/// A number as the host writes one (`u32::to_string`): no sign, no leading zero, no space.
fn number(w: &str) -> Option<u32> {
    let n: u32 = w.parse().ok()?;
    (n.to_string() == w).then_some(n)
}

fn logs(asked: u32, out: &[u8], rc: i32) -> Result<Read, &'static str> {
    let (h, rest) = head(out).ok_or(UNREAD)?;
    let alone = rest.is_empty();
    match (h, rc) {
        (el::LOG_ABSENT, 0) if alone => Ok(Read::LogAbsent),
        (el::LOG_PUSH_ID_UNKNOWN, 2) if alone => Ok(no(PUSH_ID_UNKNOWN)),
        (el::LOG_UNREAD, 3) if alone => Ok(no(LOG_UNREAD)),
        (h, 0) => log_ok(asked, h, rest),
        _ => Err(UNREAD),
    }
}

/// `admins ok count=N cut=yes|no`, then exactly N lines `login <user_login> <display name>`, each
/// login of WordPress's shape and listed once; or `unavailable` (exit 3).
fn admins(out: &[u8], rc: i32) -> Result<Read, &'static str> {
    let (h, rest) = head(out).ok_or(UNREAD)?;
    if h == "unavailable" && rest.is_empty() && rc == 3 {
        return Ok(no(UNAVAILABLE));
    }
    let words = h.strip_prefix(el::ADMINS_OK).filter(|_| rc == 0);
    let words: Vec<&str> = words.ok_or(UNREAD)?.split(' ').collect();
    let (n, more) = match words[..] {
        ["", n, "cut=yes"] => (n, true),
        ["", n, "cut=no"] => (n, false),
        _ => return Err(UNREAD),
    };
    let n = n
        .strip_prefix("count=")
        .and_then(number)
        .filter(|n| *n <= el::ADMINS_MAX)
        .ok_or(UNREAD)?;
    let mut list: Vec<(String, String)> = Vec::new();
    for l in log_lines(rest, n).ok_or(UNREAD)? {
        let (login, name) = l
            .strip_prefix("login ")
            .and_then(|l| l.split_once(' '))
            .ok_or(UNREAD)?;
        if !crate::site_login::login_ok(login) || list.iter().any(|(a, _)| a == login) {
            return Err(UNREAD);
        }
        list.push((login.to_owned(), name.to_owned()));
    }
    Ok(Read::Admins(list, more))
}

/// `info ok`, then one line of JSON, read field by field ([`aib_cloud::siteinfo::Info::of_json`]:
/// a field it does not know is dropped, one not of its shape is `unread`); or `info busy` /
/// `unavailable` alone (exit 3).
fn info(out: &[u8], rc: i32) -> Result<Read, &'static str> {
    use aib_cloud::siteinfo as si;
    let (h, rest) = head(out).ok_or(UNREAD)?;
    match (h, rc) {
        (si::INFO_BUSY, 3) if rest.is_empty() => return Ok(no(INFO_BUSY)),
        ("unavailable", 3) if rest.is_empty() => return Ok(no(UNAVAILABLE)),
        (si::INFO_OK, 0) => {}
        _ => return Err(UNREAD),
    }
    let line = rest.strip_suffix(b"\n").ok_or(UNREAD)?;
    if line.contains(&b'\n') {
        return Err(UNREAD);
    }
    let v: Value = serde_json::from_slice(line).map_err(|_| UNREAD)?;
    let i = si::Info::of_json(&v).ok_or(UNREAD)?;
    Ok(Read::Info(Box::new(i)))
}

/// `log ok lines=N cut=yes|no times=read|unread`, then exactly N lines, each ended by `\n` (an
/// empty one is a line).
fn log_ok(asked: u32, h: &str, rest: &[u8]) -> Result<Read, &'static str> {
    let words = h
        .strip_prefix(el::LOG_OK)
        .and_then(|w| w.strip_prefix(" "))
        .ok_or(UNREAD)?;
    let [n, cut, times] = words.split(' ').collect::<Vec<_>>()[..] else {
        return Err(UNREAD);
    };
    let n = n
        .strip_prefix("lines=")
        .and_then(number)
        .filter(|n| *n <= asked)
        .ok_or(UNREAD)?;
    let cut = match cut.strip_prefix("cut=") {
        Some(el::CUT_YES) => true,
        Some(el::CUT_NO) => false,
        _ => return Err(UNREAD),
    };
    let timed = match times.strip_prefix("times=") {
        Some(el::TIMES_READ) => true,
        Some(el::TIMES_UNREAD) => false,
        _ => return Err(UNREAD),
    };
    let text = log_lines(rest, n).ok_or(UNREAD)?;
    Ok(Read::Log { text, cut, timed })
}

/// Exactly `n` lines, each ended by `\n`, [`steady`].
fn log_lines(rest: &[u8], n: u32) -> Option<Vec<String>> {
    if n == 0 {
        return rest.is_empty().then(Vec::new);
    }
    let body = rest.strip_suffix(b"\n")?;
    let lines: Vec<&[u8]> = body.split(|b| *b == b'\n').collect();
    (lines.len() == n as usize).then(|| lines.into_iter().map(steady).collect())
}

/// One line of a log as text: lossy UTF-8, and each character that [`steers`] a reader becomes
/// `�` (r5 §12.7). aibd's own masking comes after ([`crate::site_seat::mask`]).
pub fn steady(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .chars()
        .map(|c| if steers(c) { '\u{FFFD}' } else { c })
        .collect()
}

/// C0 but the tab, DEL, C1; the bidirectional controls; zero widths and the BOM (afb95 r4 N1); the
/// soft hyphen, the Arabic letter mark, the Mongolian vowel separator, line and paragraph separators,
/// variation selectors and the tag characters, all unseen (afb95 N1, aeb5c L1 on c9b1ea3992).
pub fn steers(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{8}'
            | '\u{a}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{ad}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{2029}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'
            | '\u{2066}'..='\u{2069}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// The whole answer is one JSON object on one line, ended by its `\n` (afb95 r1 N3).
fn one_json(out: &[u8]) -> Option<Map<String, Value>> {
    let body = out.strip_suffix(b"\n")?;
    if body.iter().any(|b| *b == b'\n' || *b == b'\r') {
        return None;
    }
    match serde_json::from_slice(body).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

/// Exactly these keys, no other.
fn keys_are(m: &Map<String, Value>, keys: &[&str]) -> bool {
    m.len() == keys.len() && keys.iter().all(|k| m.contains_key(*k))
}

/// `{site, exit, checks}` with `exit` the exit code (aeb5c r3 L5); another object is a site still
/// opening (its exit not looked at).
fn status(out: &[u8], rc: i32) -> Result<Read, &'static str> {
    let m = one_json(out).ok_or(UNREAD)?;
    if !keys_are(&m, &["site", "exit", "checks"]) {
        return Ok(Read::No {
            code: UNREAD,
            wait_secs: None,
            note: Some(MAY_BE_OPENING),
        });
    }
    let exit = m["exit"]
        .as_u64()
        .and_then(|e| u8::try_from(e).ok())
        .filter(|e| *e <= 3)
        .ok_or(UNREAD)?;
    if rc != i32::from(exit) {
        return Err(UNREAD);
    }
    let checks = m["checks"].as_array().ok_or(UNREAD)?.clone();
    let name = match &m["site"] {
        Value::String(s) => Some(s.clone()),
        Value::Null => None,
        _ => return Err(UNREAD),
    };
    Ok(Read::Status { name, exit, checks })
}

/// A cache part's word: lowercase and `_`, short.
fn part(v: &Value) -> Option<String> {
    v.as_str()
        .filter(|s| {
            (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        })
        .map(str::to_owned)
}

/// `{wordpress, page_cache, cloudflare}` (exit 3 exactly when one is `failed`), `cache_too_soon
/// <seconds>` (exit 2) or `unavailable` (exit 3).
fn cache(out: &[u8], rc: i32) -> Result<Read, &'static str> {
    if let Some((h, b"")) = head(out) {
        if let Some(w) = h.strip_prefix("cache_too_soon ") {
            let secs = number(w).ok_or(UNREAD)?;
            return match rc {
                2 => Ok(Read::No {
                    code: CACHE_TOO_SOON,
                    wait_secs: Some(u64::from(secs)),
                    note: None,
                }),
                _ => Err(UNREAD),
            };
        }
        if h == "unavailable" {
            return match rc {
                3 => Ok(no(UNAVAILABLE)),
                _ => Err(UNREAD),
            };
        }
    }
    let m = one_json(out).ok_or(UNREAD)?;
    if !keys_are(&m, &["wordpress", "page_cache", "cloudflare"]) {
        return Err(UNREAD);
    }
    let (wordpress, page_cache, cloudflare) = (
        part(&m["wordpress"]).ok_or(UNREAD)?,
        part(&m["page_cache"]).ok_or(UNREAD)?,
        part(&m["cloudflare"]).ok_or(UNREAD)?,
    );
    let failed = [&wordpress, &page_cache, &cloudflare]
        .iter()
        .any(|p| p.as_str() == "failed");
    if rc != if failed { 3 } else { 0 } {
        return Err(UNREAD);
    }
    Ok(Read::Cache {
        wordpress,
        page_cache,
        cloudflare,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_cloud::entryline::{PushId, Source, Span};
    use aib_cloud::svc::LogSource;

    fn logs(lines: u32) -> EntryAsk {
        EntryAsk::Logs {
            source: Source::Of(LogSource::Wp),
            lines,
            span: Span::Minutes(60),
        }
    }

    /// A PHP fatal error as WordPress's debug.log has it: capitals, `/`, `()`, `:`, `=`.
    const FATAL: &str = "[11-Dec-2026 12:00:00 UTC] PHP Fatal error:  Uncaught Error: Call to undefined function ez2_x() in /var/www/html/wp-content/plugins/p/p.php:15 (a=1)";

    fn log_answer(head: &str, lines: &[&str]) -> Vec<u8> {
        let mut o = format!("{head}\n");
        for l in lines {
            o.push_str(l);
            o.push('\n');
        }
        o.into_bytes()
    }

    #[test]
    fn a_log_is_read_as_the_host_wrote_it_and_only_so() {
        let ask = logs(50);
        let three = log_answer(
            "log ok lines=3 cut=no times=read",
            &[
                FATAL,
                "#0 {main}",
                "  thrown in /var/www/html/x.php on line 15",
            ],
        );
        assert_eq!(
            read(&ask, &three, Some(0)),
            Ok(Read::Log {
                text: vec![
                    FATAL.to_owned(),
                    "#0 {main}".to_owned(),
                    "  thrown in /var/www/html/x.php on line 15".to_owned()
                ],
                cut: false,
                timed: true
            }),
            "reason: log_ok_whole"
        );
        let cut = log_answer("log ok lines=1 cut=yes times=unread", &[FATAL]);
        assert!(
            matches!(
                read(&ask, &cut, Some(0)),
                Ok(Read::Log {
                    cut: true,
                    timed: false,
                    ..
                })
            ),
            "reason: cut_and_times_read"
        );
        // an empty line is a line, kept
        let blank = log_answer("log ok lines=3 cut=no times=read", &["a", "", "b"]);
        assert!(
            matches!(read(&ask, &blank, Some(0)), Ok(Read::Log { ref text, .. }) if text.len() == 3 && text[1].is_empty()),
            "reason: empty_line_is_a_line"
        );
        // two lines said three, four said three, one missing its end
        for (bad, why) in [
            (
                log_answer("log ok lines=3 cut=no times=read", &["a", "b"]),
                "fewer",
            ),
            (
                log_answer("log ok lines=3 cut=no times=read", &["a", "b", "c", "d"]),
                "more",
            ),
            (b"log ok lines=1 cut=no times=read\na".to_vec(), "no_end"),
            (
                log_answer("log ok lines=01 cut=no times=read", &["a"]),
                "zero_led",
            ),
            (
                log_answer("log ok lines=+1 cut=no times=read", &["a"]),
                "signed",
            ),
            (
                log_answer("log ok lines=1 cut=maybe times=read", &["a"]),
                "cut_word",
            ),
            (
                log_answer("log ok lines=1 cut=no times=none", &["a"]),
                "times_word",
            ),
            (log_answer("log ok lines=1 cut=no", &["a"]), "short_head"),
            (
                log_answer("log ok lines=1 cut=no times=read x", &["a"]),
                "long_head",
            ),
            (
                log_answer("log ok  lines=1 cut=no times=read", &["a"]),
                "two_spaces",
            ),
            (
                log_answer("log ok lines=51 cut=no times=read", &["a"; 51]),
                "past_asked",
            ),
            (
                log_answer("log ok lines=1 cut=no times=read\r", &["a"]),
                "cr_in_head",
            ),
            (
                log_answer("LOG OK lines=1 cut=no times=read", &["a"]),
                "capitals",
            ),
            (log_answer("log maybe", &[]), "other_head"),
            (log_answer("log absent", &["a"]), "absent_with_a_line"),
        ] {
            assert_eq!(read(&ask, &bad, Some(0)), Err(UNREAD), "reason: {why}");
        }
        assert_eq!(
            read(&ask, b"log ok lines=0 cut=no times=read\n", Some(0)),
            Ok(Read::Log {
                text: vec![],
                cut: false,
                timed: true
            }),
            "reason: zero_lines"
        );
    }

    #[test]
    fn each_log_answer_comes_with_its_own_exit_code() {
        let ask = logs(50);
        let ok = log_answer("log ok lines=1 cut=no times=read", &["a"]);
        for (out, rc, want) in [
            (
                ok.clone(),
                0,
                Ok(Read::Log {
                    text: vec!["a".into()],
                    cut: false,
                    timed: true,
                }),
            ),
            (ok.clone(), 3, Err(UNREAD)),
            (ok, 2, Err(UNREAD)),
            (b"log absent\n".to_vec(), 0, Ok(Read::LogAbsent)),
            (b"log absent\n".to_vec(), 3, Err(UNREAD)),
            (
                b"log push_id_unknown\n".to_vec(),
                2,
                Ok(no(PUSH_ID_UNKNOWN)),
            ),
            (b"log push_id_unknown\n".to_vec(), 0, Err(UNREAD)),
            (b"log unread\n".to_vec(), 3, Ok(no(LOG_UNREAD))),
            (b"log unread\n".to_vec(), 0, Err(UNREAD)),
        ] {
            let said = String::from_utf8_lossy(&out);
            assert_eq!(
                read(&ask, &out, Some(rc)),
                want,
                "reason: log_answer_rc {rc} {said:?}"
            );
        }
    }

    /// rc 2 means four things; each is read as its own (r4 §11.5).
    #[test]
    fn nothing_said_a_stop_and_a_refusal_are_told_apart() {
        let ask = logs(50);
        let refused = b"gate_refused\ncode role_forbidden\n";
        assert_eq!(
            read(&ask, refused, Some(2)),
            Err(crate::ez2_host::refused_code(&[
                "gate_refused".into(),
                "code role_forbidden".into()
            ])),
            "reason: gate_refusal"
        );
        assert_ne!(read(&ask, refused, Some(2)), Err(UNREAD));
        assert_eq!(
            read(&ask, b"gate_refused\ncode too_fast\n", Some(2)),
            Err("ez2_too_fast"),
            "reason: gate_too_fast"
        );
        assert_eq!(
            read(&ask, b"", Some(2)),
            Err(ENTRY_REFUSED),
            "reason: rc2_empty"
        );
        assert_eq!(
            read(&ask, b"log push_id_unknown\n", Some(2)),
            Ok(no(PUSH_ID_UNKNOWN)),
            "reason: rc2_push_id"
        );
        let warn = b"{\"site\":\"s-abc123\",\"exit\":2,\"checks\":[]}\n";
        assert!(
            matches!(
                read(&EntryAsk::Status, warn, Some(2)),
                Ok(Read::Status { exit: 2, .. })
            ),
            "reason: rc2_status_warn"
        );
        assert_eq!(
            read(&ask, b"", Some(3)),
            Ok(no(UNAVAILABLE)),
            "reason: rc3_empty"
        );
        assert_eq!(read(&ask, b"", Some(0)), Err(UNREAD), "reason: rc0_empty");
        // afb95 L1: a log line saying the gate's words is the site's text, not a refusal
        let forged = b"log ok lines=3 cut=no times=read\nGET /x\ngate_refused\ncode too_fast\n";
        assert!(
            matches!(read(&ask, forged, Some(0)), Ok(Read::Log { .. })),
            "reason: refusal_in_a_log_is_text"
        );
        assert_eq!(read(&ask, b"", Some(255)), Err("ez2_unreachable"));
        assert_eq!(read(&ask, b"log unread\n", None), Err("ez2_timeout"));
    }

    #[test]
    fn a_log_line_is_lossy_and_nothing_in_it_steers() {
        let ask = logs(50);
        let mut out = b"log ok lines=4 cut=no times=read\n".to_vec();
        out.extend_from_slice(b"esc \x1b[31mred\x1b[0m\n");
        out.extend_from_slice(b"nul \x00 del \x7f tab\tkept\n");
        out.extend_from_slice("rlo \u{202e}txt.php zw\u{200b} bom\u{feff} c1\u{85}\n".as_bytes());
        out.extend_from_slice(b"bad \xff\xfe utf8\r\n");
        let Ok(Read::Log { text, .. }) = read(&ask, &out, Some(0)) else {
            panic!("reason: log_not_read");
        };
        assert_eq!(text[0], "esc \u{FFFD}[31mred\u{FFFD}[0m", "reason: esc");
        assert_eq!(
            text[1], "nul \u{FFFD} del \u{FFFD} tab\tkept",
            "reason: nul_del"
        );
        assert_eq!(
            text[2], "rlo \u{FFFD}txt.php zw\u{FFFD} bom\u{FFFD} c1\u{FFFD}",
            "reason: rlo_zero_width"
        );
        assert_eq!(
            text[3], "bad \u{FFFD}\u{FFFD} utf8\u{FFFD}",
            "reason: lossy_and_cr"
        );
        let seen_not =
            "\u{2066}\u{2069}\u{2060}\u{200f}\u{9f}\u{2028}\u{2029}\u{61c}\u{180e}\u{ad}\
                        \u{fe00}\u{fe0f}\u{e0000}\u{e0041}\u{e007f}\u{e0100}\u{e01ef}";
        for c in seen_not.chars() {
            assert!(steers(c), "reason: {c:?}");
        }
        for c in "\t é中\u{a0}\u{2070}\u{fe10}\u{e0080}\u{e01f0}\u{ae}".chars() {
            assert!(!steers(c), "reason: kept {c:?}");
        }
    }

    #[test]
    fn a_status_is_one_line_of_its_three_keys_with_its_exit() {
        let st = EntryAsk::Status;
        let red = b"{\"site\":\"s-abc123\",\"exit\":1,\"checks\":[{\"id\":\"S01\",\"result\":\"red\",\"code\":\"site_down\"}]}\n";
        assert_eq!(
            read(&st, red, Some(1)),
            Ok(Read::Status {
                name: Some("s-abc123".into()),
                exit: 1,
                checks: vec![serde_json::json!({"id":"S01","result":"red","code":"site_down"})]
            }),
            "reason: red_read"
        );
        assert_eq!(read(&st, red, Some(0)), Err(UNREAD), "reason: exit_not_rc");
        let mut two = red.to_vec();
        two.extend_from_slice(red);
        assert_eq!(read(&st, &two, Some(1)), Err(UNREAD), "reason: two_lines");
        let spread = b"{\"site\":\"s-abc123\",\n\"exit\":0,\"checks\":[]}\n";
        assert_eq!(
            read(&st, spread, Some(0)),
            Err(UNREAD),
            "reason: json_over_two_lines"
        );
        assert_eq!(
            read(&st, &red[..red.len() - 1], Some(1)),
            Err(UNREAD),
            "reason: no_end"
        );
        let cr = b"{\"site\":\"s-abc123\",\"exit\":0,\"checks\":[]}\r\n";
        assert_eq!(read(&st, cr, Some(0)), Err(UNREAD), "reason: cr");
        let latin = b"{\"site\":\"s-\xe9\",\"exit\":0,\"checks\":[]}\n";
        assert_eq!(read(&st, latin, Some(0)), Err(UNREAD), "reason: not_utf8");
        let extra = b"{\"site\":\"s-a\",\"exit\":0,\"checks\":[],\"x\":1}\n";
        let opening = b"{\"state\":\"opening\",\"step\":3}\n";
        for (o, rc) in [(&extra[..], 0), (&opening[..], 0), (&opening[..], 1)] {
            assert_eq!(
                read(&st, o, Some(rc)),
                Ok(Read::No {
                    code: UNREAD,
                    wait_secs: None,
                    note: Some(MAY_BE_OPENING)
                }),
                "reason: other_shape"
            );
        }
        for bad in [
            &b"{\"site\":\"s-a\",\"exit\":4,\"checks\":[]}\n"[..],
            b"{\"site\":\"s-a\",\"exit\":\"0\",\"checks\":[]}\n",
            b"{\"site\":\"s-a\",\"exit\":0,\"checks\":{}}\n",
            b"{\"site\":1,\"exit\":0,\"checks\":[]}\n",
            b"[1]\n",
        ] {
            assert_eq!(read(&st, bad, Some(0)), Err(UNREAD), "reason: {bad:?}");
        }
    }

    #[test]
    fn a_cache_flush_is_its_three_parts_or_its_words() {
        let c = EntryAsk::CacheFlush;
        let ok = b"{\"wordpress\":\"flushed\",\"page_cache\":\"absent\",\"cloudflare\":\"cf_skipped\"}\n";
        assert_eq!(
            read(&c, ok, Some(0)),
            Ok(Read::Cache {
                wordpress: "flushed".into(),
                page_cache: "absent".into(),
                cloudflare: "cf_skipped".into()
            })
        );
        assert_eq!(
            read(&c, ok, Some(3)),
            Err(UNREAD),
            "reason: rc3_without_failed"
        );
        let failed =
            b"{\"wordpress\":\"flushed\",\"page_cache\":\"failed\",\"cloudflare\":\"purged\"}\n";
        assert!(
            matches!(read(&c, failed, Some(3)), Ok(Read::Cache { .. })),
            "reason: failed_rc3"
        );
        assert_eq!(read(&c, failed, Some(0)), Err(UNREAD), "reason: failed_rc0");
        assert_eq!(
            read(&c, b"cache_too_soon 42\n", Some(2)),
            Ok(Read::No {
                code: CACHE_TOO_SOON,
                wait_secs: Some(42),
                note: None
            })
        );
        assert_eq!(read(&c, b"cache_too_soon 42\n", Some(0)), Err(UNREAD));
        assert_eq!(read(&c, b"cache_too_soon 042\n", Some(2)), Err(UNREAD));
        assert_eq!(read(&c, b"unavailable\n", Some(3)), Ok(no(UNAVAILABLE)));
        assert_eq!(read(&c, b"unavailable\n", Some(0)), Err(UNREAD));
        for bad in [
            &b"{\"wordpress\":\"flushed\",\"page_cache\":\"absent\"}\n"[..],
            b"{\"wordpress\":\"Flushed\",\"page_cache\":\"absent\",\"cloudflare\":\"purged\"}\n",
            b"{\"wordpress\":\"flushed\",\"page_cache\":\"absent\",\"cloudflare\":\"purged\",\"x\":\"y\"}\n",
            b"cache_too_soon\n",
        ] {
            assert_eq!(read(&c, bad, Some(0)), Err(UNREAD), "reason: {bad:?}");
        }
    }

    /// The size is looked at before anything is decoded (afb95 r4 condition 1), at exactly
    /// The host's answer to `info`, read strictly: its first line with its exit, one line of JSON,
    /// and of that only the agreed fields.
    #[test]
    fn a_site_s_info_is_read_as_the_agreed_fields_only() {
        let i = |out: &str, rc| read(&EntryAsk::Info, out.as_bytes(), Some(rc));
        let js = |o: &str| format!("info ok\n{o}\n");
        let php = |r: Result<Read, &'static str>| match r {
            Ok(Read::Info(i)) => i.to_json()["versions"]["php"].clone(),
            r => panic!("reason: info_read {r:?}"),
        };
        let good = r#"{"v":1,"versions":{"php":"8.4.11"}}"#;
        assert_eq!(php(i(&js(good), 0)), "8.4.11", "reason: info_read");
        let odd =
            r#"{"v":1,"host":"node02host","versions":{"php":"10.77.0.5","kernel":"7.0-pve"}}"#;
        let Ok(Read::Info(got)) = i(&js(odd), 0) else {
            panic!("reason: info_read");
        };
        let text = got.to_json().to_string();
        assert!(
            !text.contains("node02") && !text.contains("pve") && !text.contains("10.77"),
            "reason: info_more_than_agreed {text}"
        );
        assert_eq!(i("info busy\n", 3), Ok(no(INFO_BUSY)), "reason: info_busy");
        assert_eq!(i("unavailable\n", 3), Ok(no(UNAVAILABLE)));
        assert_eq!(i("", 3), Ok(no(UNAVAILABLE)));
        for (bad, rc) in [
            (js(good), 3),
            ("info busy\n".to_owned(), 0),
            ("info busy\nx\n".to_owned(), 3),
            (format!("info ok\n{good}"), 0),
            (format!("info ok\n{good}\n{good}\n"), 0),
            (format!("{good}\n"), 0),
            (js("node02host"), 0),
            (js(r#"{"v":2}"#), 0),
        ] {
            assert_eq!(i(&bad, rc), Err(UNREAD), "reason: info_shape {rc} {bad:?}");
        }
        let cap = aib_cloud::siteinfo::ANSWER_MAX as usize;
        let long = vec![b' '; cap + 1];
        assert_eq!(read(&EntryAsk::Info, &long, Some(0)), Err(TOO_LONG));
    }

    /// `entry_cap`: one more is too long, the cap itself is read.
    #[test]
    fn an_answer_past_its_cap_is_too_long_and_one_at_it_is_read() {
        let ask = logs(2000);
        let cap = crate::ez2_host::entry_cap(&ask);
        assert_eq!(cap, 8_194_128, "reason: cap_2000");
        let line = "x".repeat(aib_cloud::svc::LOG_LINE_MAX);
        let mut full = b"log ok lines=2000 cut=no times=read\n".to_vec();
        for _ in 0..2000 {
            full.extend_from_slice(line.as_bytes());
            full.push(b'\n');
        }
        assert!(full.len() as u64 <= cap, "reason: whole_log_fits");
        assert!(
            matches!(read(&ask, &full, Some(0)), Ok(Read::Log { .. })),
            "reason: full_read"
        );
        let mut at = full.clone();
        at.resize(cap as usize, b'x');
        assert_ne!(
            read(&ask, &at, Some(0)),
            Err(TOO_LONG),
            "reason: cap_is_read"
        );
        at.push(b'x');
        assert_eq!(
            read(&ask, &at, Some(0)),
            Err(TOO_LONG),
            "reason: cap_plus_one"
        );
        // a refusal past the cap is still too long: the size first
        let mut big = b"gate_refused\n".to_vec();
        big.resize(cap as usize + 1, b'x');
        assert_eq!(
            read(&ask, &big, Some(2)),
            Err(TOO_LONG),
            "reason: size_first"
        );
        let st = vec![b' '; crate::ez2_host::ENTRY_SMALL_MAX as usize + 1];
        assert_eq!(read(&EntryAsk::Status, &st, Some(0)), Err(TOO_LONG));
        assert_eq!(read(&EntryAsk::CacheFlush, &st, Some(0)), Err(TOO_LONG));
        // a log of 2000 lines would not fit the gate's own limit (r5 §12.8)
        assert!(cap > 160 * 1024, "reason: gate_limit_too_small_for_logs");
        let since = EntryAsk::Logs {
            source: Source::Web,
            lines: 1,
            span: Span::SincePush(PushId::new("0123456789abcdef0123456789abcdef").unwrap()),
        };
        assert_eq!(crate::ez2_host::entry_cap(&since), 4097 + 128);
    }
}
