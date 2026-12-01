// SPDX-License-Identifier: Apache-2.0
//! `site errors` as decisions (DECISION-council-ez2scope F4a; 3e53b SPEC-site-errors-mask):
//! a site's error logs turned into a **summary** a customer may see — what kind of error,
//! from which part of the site, how often in the last day, when last — and nothing else.
//!
//! The summary carries only enumerated words, one short name (the plugin's or theme's
//! folder, `slug`) and numbers. The message, the file, the line, any path, address, name or
//! secret in the log line is read here and dropped: what keeps the host and the visitors out
//! of the answer is **not sending**, not masking. The slug is the one free string, so it
//! passes three checks before it is sent ([`slug_ok`]): its shape, not all digits, and none
//! of the words the host says to keep out (its names, its list, every CT number, site code
//! and customer name). A slug that fails is sent empty; the row is kept.
//!
//! No I/O: the host reads the logs (bounded, inside the CT) and hands the lines in.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// What kind of error a line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// `PHP Fatal error`, `PHP Parse error`, `PHP Recoverable fatal error`.
    Fatal,
    /// `PHP Warning`.
    Warning,
    /// `PHP Notice`, `PHP Deprecated`, `PHP Strict Standards`.
    Notice,
    /// The web server's own error about the PHP behind it (`upstream …`): what a visitor
    /// sees as a 5xx page.
    Http500,
}

impl Kind {
    /// The word sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Fatal => "fatal",
            Kind::Warning => "warning",
            Kind::Notice => "notice",
            Kind::Http500 => "http500",
        }
    }
}

/// Which part of the site a line points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// `wp-content/plugins/<slug>/…` or `wp-content/mu-plugins/<slug>`.
    Plugin,
    /// `wp-content/themes/<slug>/…`.
    Theme,
    /// `wp-includes/…` or `wp-admin/…`.
    Core,
    /// Anything else, or no path at all.
    Other,
}

impl Source {
    /// The word sent.
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Plugin => "plugin",
            Source::Theme => "theme",
            Source::Core => "core",
            Source::Other => "other",
        }
    }
}

/// Most rows one answer carries.
pub const ROWS_MAX: usize = 50;
/// Longest slug sent. 3e53b's SPEC allows 64; the answer goes through aibd's `clean()`,
/// which keeps 80 characters a line, and `err warning plugin <slug> <count> <time>` must fit.
pub const SLUG_MAX: usize = 40;
/// Highest count written; more is written as this.
pub const COUNT_MAX: u32 = 999_999;
/// The window counted, in seconds.
pub const WINDOW_SECS: u64 = 24 * 60 * 60;
/// How far ahead of `now` a line's time may be and still count (clocks drift a little).
pub const AHEAD_SECS: u64 = 5 * 60;

/// One row of the summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: Kind,
    pub source: Source,
    /// Empty when there is none or it did not pass [`slug_ok`].
    pub slug: String,
    pub count_24h: u32,
    /// UTC seconds of the newest line counted.
    pub last_at: u64,
}

/// The kind of error in `line`, if it is one this summary counts.
pub fn kind_of(line: &str) -> Option<Kind> {
    let has = |w: &str| line.contains(w);
    if has("PHP Fatal error") || has("PHP Parse error") || has("PHP Recoverable fatal error") {
        Some(Kind::Fatal)
    } else if has("PHP Warning") {
        Some(Kind::Warning)
    } else if has("PHP Notice") || has("PHP Deprecated") || has("PHP Strict Standards") {
        Some(Kind::Notice)
    } else if has("upstream") && (has("[error]") || has("[crit]") || has("[alert]")) {
        Some(Kind::Http500)
    } else {
        None
    }
}

/// The part of the site `line` points at first, and the raw name after the marker (not
/// yet checked). A plugin or theme marker earlier in the line wins over a later one.
pub fn source_of(line: &str) -> (Source, &str) {
    const MARKS: &[(&str, Source)] = &[
        ("wp-content/plugins/", Source::Plugin),
        ("wp-content/mu-plugins/", Source::Plugin),
        ("wp-content/themes/", Source::Theme),
        ("/wp-includes/", Source::Core),
        ("/wp-admin/", Source::Core),
    ];
    let first = MARKS
        .iter()
        .filter_map(|(m, s)| line.find(m).map(|at| (at, *m, *s)))
        .min_by_key(|(at, _, _)| *at);
    let Some((at, mark, source)) = first else {
        return (Source::Other, "");
    };
    if source == Source::Core {
        return (Source::Core, "");
    }
    let rest = &line[at + mark.len()..];
    let end = rest
        .find(|c: char| {
            c == '/' || c.is_whitespace() || c == '"' || c == '\'' || c == ':' || c == '('
        })
        .unwrap_or(rest.len());
    let name = &rest[..end];
    (source, name.strip_suffix(".php").unwrap_or(name))
}

/// Whether `slug` may be sent: `[a-z0-9][a-z0-9-]*`, at most [`SLUG_MAX`], not all digits,
/// and containing none of `forbidden` (compared without ASCII case; empty words skipped).
pub fn slug_ok(slug: &str, forbidden: &[String]) -> bool {
    let b = slug.as_bytes();
    let shape = !b.is_empty()
        && b.len() <= SLUG_MAX
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-');
    if !shape || b.iter().all(u8::is_ascii_digit) {
        return false;
    }
    !forbidden.iter().any(|w| {
        let w = w.trim().to_ascii_lowercase();
        !w.is_empty() && slug.contains(w.as_str())
    })
}

/// Days since 1970-01-01 of a calendar date (proleptic Gregorian).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = i64::from((m + 9) % 12);
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn num(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn secs(y: u32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> Option<u64> {
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    let days = days_from_civil(i64::from(y), mo, d);
    let t = days * 86_400 + i64::from(h) * 3600 + i64::from(mi) * 60 + i64::from(s);
    u64::try_from(t).ok()
}

/// `YYYY?MM?DD?HH:MM:SS` at the start of `s`, with `date_sep` between the date's parts and
/// `mid` between date and time.
fn ymd_hms(s: &str, date_sep: char, mid: char) -> Option<(u64, &str)> {
    let head = s.get(..19)?;
    let c: Vec<char> = head.chars().collect();
    if c.len() != 19
        || c[4] != date_sep
        || c[7] != date_sep
        || c[10] != mid
        || c[13] != ':'
        || c[16] != ':'
    {
        return None;
    }
    let t = secs(
        num(&head[0..4])?,
        num(&head[5..7])?,
        num(&head[8..10])?,
        num(&head[11..13])?,
        num(&head[14..16])?,
        num(&head[17..19])?,
    )?;
    Some((t, &s[19..]))
}

/// The UTC time a log line was written, from its start: the journal's `short-iso`
/// (`2026-11-30T12:34:56+0000`, `+00:00`, `Z`), nginx's own (`2026/11/30 12:34:56`, taken
/// as UTC) or PHP's (`[30-Nov-2026 12:34:56 UTC]`, UTC only). `None`: not one of these.
pub fn line_time(line: &str) -> Option<u64> {
    if let Some((t, rest)) = ymd_hms(line, '-', 'T') {
        let off = |sign: i64, hh: &str, mm: &str| -> Option<u64> {
            let o = i64::from(num(hh)?) * 3600 + i64::from(num(mm)?) * 60;
            u64::try_from(i64::try_from(t).ok()? - sign * o).ok()
        };
        let sign = match rest.chars().next()? {
            'Z' => return Some(t),
            '+' => 1,
            '-' => -1,
            _ => return None,
        };
        let r = &rest[1..];
        return match (r.get(..2), r.get(2..3)) {
            (Some(hh), Some(":")) => off(sign, hh, r.get(3..5)?),
            (Some(hh), _) => off(sign, hh, r.get(2..4)?),
            _ => None,
        };
    }
    if let Some((t, _)) = ymd_hms(line, '/', ' ') {
        return Some(t);
    }
    // [30-Nov-2026 12:34:56 UTC]
    let r = line.strip_prefix('[')?;
    let (stamp, _) = r.split_once(']')?;
    let (date, rest) = stamp.split_once(' ')?;
    let (time, zone) = rest.split_once(' ')?;
    if zone != "UTC" {
        return None;
    }
    let mut d = date.split('-');
    let (dd, mon, yy) = (d.next()?, d.next()?, d.next()?);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mo = u32::try_from(MONTHS.iter().position(|m| *m == mon)? + 1).ok()?;
    let mut t = time.split(':');
    secs(
        num(yy)?,
        mo,
        num(dd)?,
        num(t.next()?)?,
        num(t.next()?)?,
        num(t.next()?)?,
    )
}

/// The running summary of one site's logs.
#[derive(Debug)]
pub struct Summary {
    now: u64,
    forbidden: Vec<String>,
    rows: Vec<Row>,
    /// Error lines whose time could not be read (not counted: the window is not known).
    pub untimed: u32,
    /// Error lines older than the window or too far ahead.
    pub outside: u32,
}

impl Summary {
    /// A summary as of `now` (UTC seconds), keeping `forbidden` out of every slug.
    pub fn new(now: u64, forbidden: Vec<String>) -> Self {
        Summary {
            now,
            forbidden,
            rows: Vec::new(),
            untimed: 0,
            outside: 0,
        }
    }

    /// Count one log line. The line itself is not kept.
    pub fn add(&mut self, line: &str) {
        let Some(kind) = kind_of(line) else {
            return;
        };
        let Some(at) = line_time(line) else {
            self.untimed = self.untimed.saturating_add(1);
            return;
        };
        if at > self.now.saturating_add(AHEAD_SECS) || at + WINDOW_SECS < self.now {
            self.outside = self.outside.saturating_add(1);
            return;
        }
        let (source, raw) = source_of(line);
        let slug = if slug_ok(raw, &self.forbidden) {
            raw.to_string()
        } else {
            String::new()
        };
        if let Some(r) = self
            .rows
            .iter_mut()
            .find(|r| r.kind == kind && r.source == source && r.slug == slug)
        {
            r.count_24h = r.count_24h.saturating_add(1);
            r.last_at = r.last_at.max(at);
        } else {
            self.rows.push(Row {
                kind,
                source,
                slug,
                count_24h: 1,
                last_at: at,
            });
        }
    }

    /// The rows sent: most frequent first, then newest, then by kind / source / slug;
    /// at most [`ROWS_MAX`].
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = self.rows.clone();
        rows.sort_by(|a, b| {
            b.count_24h
                .cmp(&a.count_24h)
                .then(b.last_at.cmp(&a.last_at))
                .then(a.kind.cmp(&b.kind))
                .then(a.source.cmp(&b.source))
                .then(a.slug.cmp(&b.slug))
        });
        rows.truncate(ROWS_MAX);
        rows
    }
}

/// One row as it is sent: `err <kind> <source> <slug or -> <count> <last_at>`.
pub fn render(r: &Row) -> String {
    let slug = if r.slug.is_empty() {
        "-"
    } else {
        r.slug.as_str()
    };
    alloc::format!(
        "err {} {} {} {} {}",
        r.kind.as_str(),
        r.source.as_str(),
        slug,
        r.count_24h.min(COUNT_MAX),
        r.last_at
    )
}

/// Whether `line` is a row as [`render`] writes it, with a slug that passes the shape
/// check — the gate checks every line again before passing it on.
pub fn line_ok(line: &str) -> bool {
    let w: Vec<&str> = line.split(' ').collect();
    let [err, kind, source, slug, count, at] = w.as_slice() else {
        return false;
    };
    let digits = |s: &str, max: usize| {
        !s.is_empty() && s.len() <= max && s.bytes().all(|c| c.is_ascii_digit())
    };
    *err == "err"
        && ["fatal", "warning", "notice", "http500"].contains(kind)
        && ["plugin", "theme", "core", "other"].contains(source)
        && (*slug == "-" || slug_ok(slug, &[]))
        && digits(count, 6)
        && digits(at, 10)
        && line.len() <= 80
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    // 2026-11-30T12:00:00Z
    const NOW: u64 = 1_796_040_000;

    fn summary(lines: &[&str], forbidden: &[&str]) -> (Vec<Row>, String) {
        let mut s = Summary::new(NOW, forbidden.iter().map(|w| (*w).to_string()).collect());
        for l in lines {
            s.add(l);
        }
        let rows = s.rows();
        let out = rows.iter().map(render).collect::<Vec<_>>().join("\n");
        (rows, out)
    }

    #[test]
    fn the_three_time_shapes_read_as_the_same_utc_second() {
        assert_eq!(
            line_time("2026-11-30T12:00:00+0000 h php-fpm[1]: x"),
            Some(NOW)
        );
        assert_eq!(
            line_time("2026-11-30T20:00:00+08:00 h php-fpm[1]: x"),
            Some(NOW)
        );
        assert_eq!(line_time("2026-11-30T12:00:00Z x"), Some(NOW));
        assert_eq!(line_time("2026/11/30 12:00:00 [error] 7#7: x"), Some(NOW));
        assert_eq!(
            line_time("[30-Nov-2026 12:00:00 UTC] PHP Warning: x"),
            Some(NOW)
        );
        assert_eq!(
            line_time("[30-Nov-2026 12:00:00 Asia/Taipei] PHP Warning: x"),
            None
        );
        assert_eq!(line_time("PHP Warning: no time"), None);
        assert_eq!(line_time("2026-13-30T12:00:00Z x"), None);
    }

    #[test]
    fn e0_an_ordinary_plugin_error_comes_back_as_it_is() {
        let l = "[30-Nov-2026 11:00:00 UTC] PHP Fatal error:  Uncaught Error: x in /var/www/s-abc123/wp-content/plugins/woocommerce/includes/a.php:12";
        let l2 = "[30-Nov-2026 11:30:00 UTC] PHP Fatal error:  Uncaught Error: y in /var/www/s-abc123/wp-content/plugins/woocommerce/b.php:3";
        let (rows, out) = summary(&[l, l2], &["node7"]);
        assert_eq!(
            rows,
            vec![Row {
                kind: Kind::Fatal,
                source: Source::Plugin,
                slug: "woocommerce".into(),
                count_24h: 2,
                last_at: NOW - 1800,
            }],
            "reason: e0_row"
        );
        assert_eq!(
            out, "err fatal plugin woocommerce 2 1796038200",
            "reason: e0_render"
        );
    }

    #[test]
    fn e1_the_host_s_paths_names_and_ct_number_are_not_sent() {
        let l = "[30-Nov-2026 11:00:00 UTC] PHP Fatal error: on node7.dc.example.net in /var/lib/lxc/112/rootfs/var/www/s-abc123/htdocs/wp-content/plugins/foo/x.php:9";
        let (rows, out) = summary(&[l], &["node7", "dc.example.net", "112"]);
        for v in [
            "112", "node7", "example", "/var/lib", "/var/www", "s-abc123", "x.php",
        ] {
            assert!(!out.contains(v), "reason: leak_host {v} in {out}");
        }
        assert_eq!(
            (rows[0].source, rows[0].slug.as_str()),
            (Source::Plugin, "foo"),
            "reason: e1_row"
        );
    }

    #[test]
    fn e2_inside_and_visitor_addresses_are_not_sent() {
        let l = "2026/11/30 11:00:00 [error] 7#7: *1 upstream prematurely closed connection while reading response header from upstream, client: 203.0.113.7, server: node7.dc.example.net, request: \"GET / HTTP/1.1\", upstream: \"fastcgi://10.0.3.5:9000\", host: \"shop.example.com\"";
        let (rows, out) = summary(&[l], &["node7"]);
        for v in [
            "203.0.113.7",
            "10.0.3.5",
            "node7",
            "shop.example.com",
            "9000",
        ] {
            assert!(!out.contains(v), "reason: leak_addr {v} in {out}");
        }
        assert_eq!(
            (rows[0].kind, rows[0].source),
            (Kind::Http500, Source::Other),
            "reason: e2_row"
        );
    }

    #[test]
    fn e3_secrets_in_a_stack_are_not_sent() {
        let l = "[30-Nov-2026 11:00:00 UTC] PHP Warning:  mysqli_connect('localhost','wp','S3cr3t-xyz') DB_PASSWORD=S3cr3t-xyz in /var/www/s-abc123/wp-content/themes/blocksy/inc/db.php on line 4";
        let (rows, out) = summary(&[l], &[]);
        for v in ["S3cr3t-xyz", "DB_PASSWORD", "mysqli", "localhost"] {
            assert!(!out.contains(v), "reason: leak_secret {v} in {out}");
        }
        assert_eq!(
            (rows[0].kind, rows[0].source, rows[0].slug.as_str()),
            (Kind::Warning, Source::Theme, "blocksy"),
            "reason: e3_row"
        );
    }

    #[test]
    fn e4_an_email_is_not_sent() {
        let l = "[30-Nov-2026 11:00:00 UTC] PHP Warning:  bad user jane@example.com in /var/www/s-abc123/wp-includes/user.php on line 1";
        let (rows, out) = summary(&[l], &[]);
        for v in ["jane", "example.com", "@"] {
            assert!(!out.contains(v), "reason: leak_email {v} in {out}");
        }
        assert_eq!(
            (rows[0].source, rows[0].slug.as_str()),
            (Source::Core, ""),
            "reason: e4_row"
        );
    }

    #[test]
    fn e5_a_slug_made_of_the_host_s_name_or_ct_number_is_sent_empty() {
        let a = "[30-Nov-2026 11:00:00 UTC] PHP Notice: x in /var/www/s-abc123/wp-content/plugins/node7-tools/x.php on line 1";
        let b = "[30-Nov-2026 11:00:01 UTC] PHP Notice: x in /var/www/s-abc123/wp-content/plugins/112/x.php on line 1";
        let c = "[30-Nov-2026 11:00:02 UTC] PHP Notice: x in /var/www/s-abc123/wp-content/plugins/Acme_Client/x.php on line 1";
        let (rows, out) = summary(&[a, b, c], &["node7", "112"]);
        for v in ["node7", "112", "Acme", "acme"] {
            assert!(!out.contains(v), "reason: leak_slug {v} in {out}");
        }
        assert_eq!(rows.len(), 1, "reason: e5_one_row");
        assert_eq!(
            (rows[0].source, rows[0].slug.as_str(), rows[0].count_24h),
            (Source::Plugin, "", 3),
            "reason: e5_row"
        );
    }

    #[test]
    fn only_the_last_day_is_counted_and_lines_without_a_time_are_set_aside() {
        let mut s = Summary::new(NOW, vec![]);
        s.add("[29-Nov-2026 11:59:59 UTC] PHP Warning: old in /x/wp-content/plugins/a/b.php");
        s.add("[29-Nov-2026 12:00:00 UTC] PHP Warning: edge in /x/wp-content/plugins/a/b.php");
        s.add("[30-Nov-2026 12:10:00 UTC] PHP Warning: ahead in /x/wp-content/plugins/a/b.php");
        s.add("PHP Warning: no time in /x/wp-content/plugins/a/b.php");
        s.add("[30-Nov-2026 11:00:00 UTC] just a line, no error");
        assert_eq!((s.rows()[0].count_24h, s.outside, s.untimed), (1, 2, 1));
    }

    #[test]
    fn at_most_fifty_rows_most_frequent_first() {
        let mut s = Summary::new(NOW, vec![]);
        for i in 0..60u32 {
            for _ in 0..=i {
                s.add(&alloc::format!(
                    "[30-Nov-2026 11:00:00 UTC] PHP Notice: x in /x/wp-content/plugins/p{i}/a.php"
                ));
            }
        }
        let rows = s.rows();
        assert_eq!(
            (rows.len(), rows[0].slug.as_str(), rows[0].count_24h),
            (50, "p59", 60)
        );
    }

    #[test]
    fn every_rendered_row_passes_the_gate_s_check_and_fits_eighty() {
        let long = "a".repeat(SLUG_MAX);
        let r = Row {
            kind: Kind::Warning,
            source: Source::Plugin,
            slug: long,
            count_24h: u32::MAX,
            last_at: 9_999_999_999,
        };
        let line = render(&r);
        assert!(line.len() <= 80 && line_ok(&line), "{line}");
        assert!(!line_ok("err fatal plugin Foo 1 2"));
        assert!(!line_ok("err fatal plugin foo 1 2 extra"));
        assert!(!line_ok("err boom plugin foo 1 2"));
        assert!(!line_ok("err fatal plugin 123 1 2"));
        assert!(line_ok("err http500 other - 3 1796040000"));
    }

    #[test]
    fn a_slug_is_only_its_folder_name() {
        assert_eq!(
            source_of("in /a/wp-content/mu-plugins/ez2-x.php on line 1"),
            (Source::Plugin, "ez2-x")
        );
        assert_eq!(
            source_of("in /a/wp-content/themes/blocksy/functions.php"),
            (Source::Theme, "blocksy")
        );
        assert_eq!(source_of("no path here"), (Source::Other, ""));
        assert!(!slug_ok(&"a".repeat(SLUG_MAX + 1), &[]));
        assert!(!slug_ok("-lead", &[]));
        assert!(slug_ok("seo-by-rank-math", &[]));
    }
}
