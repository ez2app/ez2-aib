// SPDX-License-Identifier: Apache-2.0
//! The line a host card's entry is asked about one site with, and the words of a log answer's
//! first line (DESIGN-site-seat-read-by-card r5 §12.1, §12.3). aibd writes the line with
//! [`line`] and nothing else; the host reads it with its own grammar (aib-cloud-host
//! `cardcall::entry` → `cardentry::parse`) and writes its first line with the words here, so the
//! two sides cannot drift apart: the host's tests read every line [`line`] makes.
//!
//! ```text
//! entry site <code> status
//! entry site <code> cache flush
//! entry site <code> logs <nginx|php|db|wp|web> lines <1..=2000> minutes <1..=10080>
//! entry site <code> logs <nginx|php|db|wp|web> lines <1..=2000> since-push <push id>
//! entry site <code> login-admins
//! entry site <code> info
//! ```
//!
//! `lines` and the span are always written: the host's defaults (200 lines, 60 minutes) are
//! never relied on. Every value is one of these types, checked when made, so a line with a
//! space, an empty word or a number the host would refuse cannot be made.

use alloc::format;
use alloc::string::String;

use crate::svc::{LogSource, LOG_LINES_MAX, LOG_MINUTES_MAX};

/// `log ok lines=<n> cut=<yes|no> times=<read|unread>`: the first line of a log that was read.
pub const LOG_OK: &str = "log ok";
/// There is no such log file.
pub const LOG_ABSENT: &str = "log absent";
/// The log could not be read (also for a site the host does not go into).
pub const LOG_UNREAD: &str = "log unread";
/// `since-push` named a push the site's ledger does not have.
pub const LOG_PUSH_ID_UNKNOWN: &str = "log push_id_unknown";
/// `cut=`: whether the host cut the log to its bytes.
pub const CUT_YES: &str = "yes";
pub const CUT_NO: &str = "no";
/// `times=`: whether every line's time was read.
pub const TIMES_READ: &str = "read";
pub const TIMES_UNREAD: &str = "unread";

/// `admins ok count=<n> cut=<yes|no>`, then `n` lines `login <user_login> <display name>`: a
/// site's administrators (the login card; aib-cloud-host `loginlink::admins_answer`).
pub const ADMINS_OK: &str = "admins ok";
/// The most administrators one answer lists.
pub const ADMINS_MAX: u32 = 50;

/// Where a log is read: one of the service's own ([`LogSource`]), or the web server's error file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// WordPress's own file, and the journals.
    Of(LogSource),
    /// The web server's error file (where PHP's fatal errors land).
    Web,
}

impl Source {
    /// The word on the line.
    pub fn word(self) -> &'static str {
        match self {
            Source::Of(LogSource::Nginx) => "nginx",
            Source::Of(LogSource::Php) => "php",
            Source::Of(LogSource::Db) => "db",
            Source::Of(LogSource::Wp) => "wp",
            Source::Web => "web",
        }
    }

    /// The source a word names, or `None`.
    pub fn parse(word: &str) -> Option<Source> {
        match word {
            "web" => Some(Source::Web),
            _ => LogSource::parse(word).map(Source::Of),
        }
    }
}

/// A site's code in the customer's table: 8 lowercase base32 letters (a–z, 2–7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Code8(String);

impl Code8 {
    pub fn new(s: &str) -> Option<Code8> {
        let ok = s.len() == 8
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b));
        ok.then(|| Code8(String::from(s)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A push's id: 128 bits as 32 lowercase hex, as the push ledger keeps it. Nothing else (empty,
/// a space, a capital, anything not printable) is one (afb95 r5 N1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushId(String);

impl PushId {
    pub fn new(s: &str) -> Option<PushId> {
        let ok = s.len() == 32
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        ok.then(|| PushId(String::from(s)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// How far back a log goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    /// The last minutes, 1..=[`LOG_MINUTES_MAX`].
    Minutes(u32),
    /// Since that push.
    SincePush(PushId),
}

/// What is asked of one site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryAsk {
    Status,
    /// `lines` 1..=[`LOG_LINES_MAX`].
    Logs {
        source: Source,
        lines: u32,
        span: Span,
    },
    CacheFlush,
    /// The site's administrators, for the login card: the owner's page only, no seat asks it.
    LoginAdmins,
    /// What the site was given, what it uses, which versions it runs ([`crate::siteinfo`]).
    Info,
}

/// The entry's line for `ask` of the site `code`, or `None` when a number is outside what the
/// host takes (never sent, so never refused there).
pub fn line(code: &Code8, ask: &EntryAsk) -> Option<String> {
    let c = code.as_str();
    Some(match ask {
        EntryAsk::Status => format!("entry site {c} status"),
        EntryAsk::CacheFlush => format!("entry site {c} cache flush"),
        EntryAsk::LoginAdmins => format!("entry site {c} login-admins"),
        EntryAsk::Info => format!("entry site {c} info"),
        EntryAsk::Logs {
            source,
            lines,
            span,
        } => {
            if !(1..=LOG_LINES_MAX).contains(lines) {
                return None;
            }
            let span = match span {
                Span::Minutes(m) if (1..=LOG_MINUTES_MAX).contains(m) => format!("minutes {m}"),
                Span::Minutes(_) => return None,
                Span::SincePush(id) => format!("since-push {}", id.as_str()),
            };
            format!("entry site {c} logs {} lines {lines} {span}", source.word())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn code() -> Code8 {
        Code8::new("xean46jw").unwrap()
    }

    /// Every source there is ([`Source::word`]'s match has no `_`: a source added to svc does not
    /// compile until it has a word, and is then added here).
    fn every_source() -> Vec<Source> {
        [
            LogSource::Nginx,
            LogSource::Php,
            LogSource::Db,
            LogSource::Wp,
        ]
        .into_iter()
        .map(Source::Of)
        .chain([Source::Web])
        .collect()
    }

    #[test]
    fn the_lines_are_the_hosts_grammar_word_for_word() {
        let c = code();
        assert_eq!(
            line(&c, &EntryAsk::Status).unwrap(),
            "entry site xean46jw status"
        );
        assert_eq!(
            line(&c, &EntryAsk::CacheFlush).unwrap(),
            "entry site xean46jw cache flush"
        );
        assert_eq!(
            line(&c, &EntryAsk::LoginAdmins).unwrap(),
            "entry site xean46jw login-admins",
            "reason: admins_line"
        );
        assert_eq!(
            line(&c, &EntryAsk::Info).unwrap(),
            "entry site xean46jw info",
            "reason: info_line"
        );
        let logs = |source, lines, span| {
            line(
                &c,
                &EntryAsk::Logs {
                    source,
                    lines,
                    span,
                },
            )
        };
        assert_eq!(
            logs(Source::Of(LogSource::Wp), 50, Span::Minutes(60)).unwrap(),
            "entry site xean46jw logs wp lines 50 minutes 60"
        );
        assert_eq!(
            logs(Source::Web, 50, Span::SincePush(PushId::new(ID).unwrap())).unwrap(),
            "entry site xean46jw logs web lines 50 since-push 0123456789abcdef0123456789abcdef"
        );
    }

    #[test]
    fn a_number_the_host_would_refuse_is_never_written() {
        let c = code();
        let logs = |lines, span| {
            line(
                &c,
                &EntryAsk::Logs {
                    source: Source::Of(LogSource::Php),
                    lines,
                    span,
                },
            )
        };
        assert!(logs(1, Span::Minutes(1)).is_some());
        assert!(logs(LOG_LINES_MAX, Span::Minutes(LOG_MINUTES_MAX)).is_some());
        assert_eq!(logs(0, Span::Minutes(60)), None);
        assert_eq!(
            logs(LOG_LINES_MAX + 1, Span::Minutes(60)),
            None,
            "reason: log_lines_past_max"
        );
        assert_eq!(logs(50, Span::Minutes(0)), None);
        assert_eq!(logs(50, Span::Minutes(LOG_MINUTES_MAX + 1)), None);
    }

    #[test]
    fn a_source_reads_back_from_its_word() {
        for s in every_source() {
            assert_eq!(Source::parse(s.word()), Some(s), "{s:?}");
        }
        assert_eq!(Source::parse("web"), Some(Source::Web));
        for bad in ["", "WP", "web ", "journal", "nginx.service"] {
            assert_eq!(Source::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_push_id_as_the_ledger_keeps_it_is_one() {
        assert!(PushId::new(ID).is_some());
        for bad in [
            "",
            " ",
            "0123456789abcdef0123456789abcde",
            "0123456789abcdef0123456789abcdef0",
            "0123456789ABCDEF0123456789abcdef",
            "0123456789abcdef 123456789abcdef",
            "0123456789abcdef\u{7}123456789abcdef",
            "0123456789abcdeg0123456789abcdef",
        ] {
            assert_eq!(PushId::new(bad), None, "reason: push_id_shape {bad:?}");
        }
    }

    #[test]
    fn only_a_code_of_eight_base32_letters_is_one() {
        assert!(Code8::new("xean46jw").is_some());
        for bad in [
            "",
            "xean46j",
            "xean46jwx",
            "Xean46jw",
            "xean18jw",
            "xean46j ",
            "s-abc123",
        ] {
            assert_eq!(Code8::new(bad), None, "{bad:?}");
        }
    }
}
