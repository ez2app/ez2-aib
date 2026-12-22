//! Dates written into test code that fall near today (`env-check` E19; suite-env 2c: "before the
//! whole suite, look for dates written in"). A test with such a date may be green today and red
//! tomorrow. Whether it reads the real clock or a fixed one is not judged here: every hit is
//! "not checked", for a person or a seat to look at.

use std::path::{Path, PathBuf};

/// Days before and after today that count as near.
pub const BEFORE: i64 = 7;
pub const AFTER: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// `path:line`, from the root, with `/`.
    pub at: String,
    /// As `YYYY-MM-DD`.
    pub date: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub near: Vec<Hit>,
    /// Every date read, near or not.
    pub dates: usize,
    /// Files that could not be read.
    pub unread: usize,
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date of a day number, the other way.
pub fn civil(day: i64) -> (i64, i64, i64) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn month(word: &str) -> Option<i64> {
    let w = word.to_ascii_lowercase();
    let full = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    let i = MONTHS
        .iter()
        .position(|m| *m == w)
        .or_else(|| full.iter().position(|m| *m == w))?;
    i64::try_from(i + 1).ok()
}

/// A line without its `//` comment (`https://` is not one).
fn code(line: &str) -> &str {
    let mut from = 0;
    while let Some(i) = line[from..].find("//") {
        let at = from + i;
        if at == 0 || !line[..at].ends_with(':') {
            return &line[..at];
        }
        from = at + 2;
    }
    line
}

/// The dates in one line of code, as day numbers; a date with no year is this year's.
pub fn dates_in(line: &str, this_year: i64) -> Vec<i64> {
    let words: Vec<(bool, &str)> = pieces(code(line));
    let num = |i: usize| -> Option<i64> {
        let (is_num, w) = words.get(i)?;
        (*is_num && w.len() <= 4).then(|| w.parse().ok())?
    };
    let good = |y: i64, m: i64, d: i64| {
        ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days(y, m, d))
    };
    let mut out = Vec::new();
    for i in 0..words.len() {
        let (is_num, w) = words[i];
        // 2026-12-25, 2026/12/25
        if is_num && w.len() == 4 && w.starts_with("20") {
            let sep = |j: usize| {
                words
                    .get(j)
                    .is_some_and(|(n, s)| !n && matches!(*s, "-" | "/"))
            };
            if sep(i + 1) && sep(i + 3) {
                if let (Some(y), Some(m), Some(d)) = (num(i), num(i + 2), num(i + 4)) {
                    out.extend(good(y, m, d));
                }
            }
        }
        // Dec 25, 25 Dec, with the year after it or not
        if let Some(m) = (!is_num).then(|| month(w)).flatten() {
            let blank = |j: usize| words.get(j).is_some_and(|(n, s)| !n && *s == " ");
            let day_after = blank(i + 1).then(|| num(i + 2)).flatten();
            let day_before = (i >= 2 && blank(i - 1)).then(|| num(i - 2)).flatten();
            let year_at = |j: usize| num(j).filter(|y| (2000..2100).contains(y));
            if let Some(d) = day_after.filter(|d| *d <= 31) {
                let y = year_at(i + 4).unwrap_or(this_year);
                out.extend(good(y, m, d));
            } else if let Some(d) = day_before.filter(|d| *d <= 31) {
                let y = year_at(i + 2).unwrap_or(this_year);
                out.extend(good(y, m, d));
            }
        }
    }
    out
}

/// Runs of digits, runs of letters, and every other character by itself.
fn pieces(s: &str) -> Vec<(bool, &str)> {
    let kind = |c: char| {
        if c.is_ascii_digit() {
            0
        } else if c.is_alphabetic() || c == '_' {
            1
        } else {
            2
        }
    };
    let mut out = Vec::new();
    let mut start = 0;
    let mut last: Option<u8> = None;
    for (i, c) in s.char_indices() {
        let k = kind(c);
        if last.is_some_and(|l| l != k || k == 2) {
            out.push((last == Some(0), &s[start..i]));
            start = i;
        }
        last = Some(k);
    }
    if start < s.len() {
        out.push((last == Some(0), &s[start..]));
    }
    out
}

/// The part of a source file that is test code: all of a file under `tests/` or `test/`, else
/// what follows its first `#[cfg(test)]`. `(first line number, text)`.
fn test_part<'a>(rel: &str, text: &'a str) -> Option<(usize, &'a str)> {
    if rel.split('/').any(|p| p == "tests" || p == "test") {
        return Some((1, text));
    }
    let at = text.find("#[cfg(test)]")?;
    Some((text[..at].matches('\n').count() + 1, &text[at..]))
}

pub fn in_text(rel: &str, text: &str, today: i64, found: &mut Found) {
    let Some((first, part)) = test_part(rel, text) else {
        return;
    };
    let year = civil(today).0;
    for (i, line) in part.lines().enumerate() {
        for d in dates_in(line, year) {
            found.dates += 1;
            if (today - BEFORE..=today + AFTER).contains(&d) {
                let (y, m, dd) = civil(d);
                found.near.push(Hit {
                    at: format!("{rel}:{}", first + i),
                    date: format!("{y:04}-{m:02}-{dd:02}"),
                });
            }
        }
    }
}

/// Look through the test code under `root`: Rust in `crates` and `xtask`, page tests in `apps`.
pub fn scan(root: &Path, today: i64) -> Found {
    let mut found = Found::default();
    let mut files: Vec<PathBuf> = Vec::new();
    for top in ["crates", "xtask", "apps"] {
        walk(&root.join(top), &mut files, &mut found.unread);
    }
    files.sort();
    for f in files {
        let rel = f
            .strip_prefix(root)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        match std::fs::read_to_string(&f) {
            Ok(t) => in_text(&rel, &t, today, &mut found),
            Err(_) => found.unread += 1,
        }
    }
    found
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>, unread: &mut usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        *unread += usize::from(dir.exists());
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        // a link is not followed: it may lead out of the tree, or round in it
        let Ok(t) = e.file_type() else { continue };
        if t.is_dir() {
            let name = e.file_name();
            if name != "target" && name != "node_modules" {
                walk(&p, out, unread);
            }
        } else if t.is_file()
            && p.extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| matches!(x, "rs" | "js" | "cjs" | "mjs"))
        {
            out.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_number_and_its_date_go_both_ways() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(days(2000, 3, 1), 11_017);
        for d in [-1, 0, 59, 11_016, 20_000, 24_855] {
            let (y, m, dd) = civil(d);
            assert_eq!(days(y, m, dd), d, "day {d}");
        }
    }

    #[test]
    fn dates_are_read_as_numbers_and_as_month_names() {
        let one = |s: &str| {
            dates_in(s, 2031)
                .iter()
                .map(|d| civil(*d))
                .collect::<Vec<_>>()
        };
        assert_eq!(one(r#"let a = "2031-05-04T10:00";"#), [(2031, 5, 4)]);
        assert_eq!(one("2031/05/04"), [(2031, 5, 4)]);
        assert_eq!(one("\"May 4\""), [(2031, 5, 4)], "no_year_is_this_year");
        assert_eq!(one("\"4 May 2030\""), [(2030, 5, 4)]);
        assert_eq!(one("may 4 be"), [(2031, 5, 4)], "a_false_hit_is_only_said");
        assert!(one("x // since 2031-05-04").is_empty(), "comment");
        assert_eq!(one("\"https://a/2031-05-04\""), [(2031, 5, 4)], "a_url");
        assert!(one("2031-13-04 20310-05-04 1.2031").is_empty(), "no_date");
    }

    #[test]
    fn only_test_code_near_today_is_said() {
        let today = days(2031, 5, 10);
        let body = "let far = \"2031-07-30\";\nlet a = \"2031-05-04\";\n\
                    let old = \"2031-05-02\";\nlet b = \"2031-07-09\";\n";
        let mut f = Found::default();
        in_text("crates/a/tests/t.rs", body, today, &mut f);
        let at: Vec<&str> = f.near.iter().map(|h| h.at.as_str()).collect();
        assert_eq!(at, ["crates/a/tests/t.rs:2", "crates/a/tests/t.rs:4"]);
        assert_eq!(f.dates, 4);
        // product code is not looked at, its test part is, with the file's own line numbers
        let mut g = Found::default();
        let src = "let a = \"2031-05-04\";\n#[cfg(test)]\nlet b = \"2031-05-05\";\n";
        in_text("crates/a/src/lib.rs", src, today, &mut g);
        assert_eq!(g.near.len(), 1, "test_part_only");
        assert_eq!(g.near[0].at, "crates/a/src/lib.rs:3");
    }
}
