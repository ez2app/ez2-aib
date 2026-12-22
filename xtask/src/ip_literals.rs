//! `aib-xtask ip-literals [ROOT]` / `aib-xtask ip-literals --self-test` (Andy 12-22: Python that
//! AIB 2.0 needs is rewritten in Rust; was `scripts/check-ip-literals.py`).
//!
//! Every IP literal in the repo must sit in an allowed range (public repo hygiene). This repo is
//! public, so a real host address must never land in code, tests, fixtures or docs. The rule is an
//! allow-list, on purpose: it names only the ranges that are always safe and never names the
//! addresses it keeps out, so the check itself leaves no clue in the repo.
//!
//! Allowed (f1fae 11-11):
//! - 0.0.0.0, 127/8, 10/8, 172.16/12, 192.168/16, 169.254/16; 100.64.0.0/24 only (a sample slice
//!   of 100.64/10; the rest of that range is where tailnet addresses live, c477a 11-11 M1);
//!   192.0.2/24, 198.51.100/24, 203.0.113/24 (documentation); 255.x (masks);
//! - IPv6: `::`, `::1`, fe80::/10, fd00::/64 only (a sample slice of fc00::/7, same reason),
//!   ff00::/8, 2001:db8::/32 (documentation), and an IPv4-mapped one when the IPv4 inside is
//!   allowed.
//!
//! Not read as an address:
//! - four numbers that are part of something longer (a version, five numbers, `-rc1` after them),
//!   any number above 255, non-ASCII digits, and numbers inside an SVG path attribute (`d="..."`),
//!   which minified icons write with four numbers in a row;
//! - IPv6: only a form with `::` or all eight groups, and at least three groups written (so a
//!   slice `a[2::2]` or a line number `::141` is not one). Two are enough when the first group is
//!   written and the form is a network (followed by /len), ends in `::`, or has a full four-digit
//!   group (c477a L1: provider prefixes are usually written that short). A form followed by a
//!   dotted IPv4 is read through its IPv4 part.
//!
//! Also read (ebb36 L1): an address after a dot or an underscore (`static.A.B.C.D.<domain>`,
//! `x_A.B.C.D`), and the dashed form reverse names use (`ec2-A-B-C-D.<domain>`) when a dot and a
//! letter follow.
//!
//! Kept on purpose (a test that needs a public or reserved address, a well-known public
//! resolver): the line carries the marker `ip-literal-ok` and a reason. The marked lines are
//! listed on every run, so review sees them. The marker is for third-party or documentation
//! addresses only, never for an address of ours (c477a N2).
//!
//! Prints `test ip_literals ... ok` or `test ip_literals ... FAILED` (the form a knife reads).
//! exit: 0 every address allowed, 1 an address outside the list, 2 could not check.

use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MARKER: &str = "ip-literal-ok";

/// One address outside the allowed ranges.
#[derive(Debug, PartialEq, Eq)]
pub struct Hit {
    pub line: usize,
    pub literal: String,
    pub marked: bool,
}

fn at(b: &[u8], i: usize) -> Option<u8> {
    b.get(i).copied()
}

/// The byte `n` before `i`.
fn before(b: &[u8], i: usize, n: usize) -> Option<u8> {
    i.checked_sub(n).and_then(|j| at(b, j))
}

fn is(c: Option<u8>, f: fn(&u8) -> bool) -> bool {
    c.as_ref().is_some_and(f)
}

/// How many ASCII digits start at `i`.
fn digits(b: &[u8], i: usize) -> usize {
    b.iter().skip(i).take_while(|c| c.is_ascii_digit()).count()
}

fn allowed(o: [u16; 4]) -> bool {
    let [a, b, c, _] = o;
    o == [0, 0, 0, 0]
        || matches!(a, 10 | 127 | 255)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168)
        || (a == 169 && b == 254)
        || (a, b, c) == (100, 64, 0)
        || matches!((a, b, c), (192, 0, 2) | (198, 51, 100) | (203, 0, 113))
}

/// Four runs of one to three digits with `sep` between them, from `i`: the numbers and the end.
/// Each run is the whole run: what may follow it (`sep`, or a character that is not a digit)
/// leaves no shorter reading.
fn four(b: &[u8], i: usize, sep: u8) -> Option<([u16; 4], usize)> {
    let mut out = [0u16; 4];
    let mut p = i;
    for (k, slot) in out.iter_mut().enumerate() {
        if k > 0 {
            if at(b, p) != Some(sep) {
                return None;
            }
            p += 1;
        }
        let n = digits(b, p);
        if !(1..=3).contains(&n) {
            return None;
        }
        for c in &b[p..p + n] {
            *slot = *slot * 10 + u16::from(c - b'0');
        }
        p += n;
    }
    Some((out, p))
}

/// A dotted IPv4 that starts at `i`. No letter or digit glued on either side. A dot or an
/// underscore in front is read through unless a digit stands before it: that is a longer dotted
/// number (1.2.3.4.5), not an address.
fn dotted(b: &[u8], i: usize) -> Option<([u16; 4], usize)> {
    let one = before(b, i, 1);
    if is(one, u8::is_ascii_alphanumeric)
        || (matches!(one, Some(b'.' | b'_')) && is(before(b, i, 2), u8::is_ascii_digit))
    {
        return None;
    }
    let (o, e) = four(b, i, b'.')?;
    let (next, then) = (at(b, e), at(b, e + 1));
    let glued = is(next, u8::is_ascii_alphanumeric)
        || next == Some(b'_')
        || (next == Some(b'.') && is(then, u8::is_ascii_digit))
        || (next == Some(b'-') && is(then, u8::is_ascii_alphanumeric));
    (!glued).then_some((o, e))
}

/// The dashed form that starts at `i`, only when a dot and a letter follow, so dates and version
/// runs are not read. A dash in front is read through after a word (`ec2-`), not after another
/// number.
fn dashed(b: &[u8], i: usize) -> Option<([u16; 4], usize)> {
    let one = before(b, i, 1);
    if is(one, u8::is_ascii_digit) {
        return None;
    }
    if one == Some(b'-') && is(before(b, i, 2), u8::is_ascii_digit) {
        // one digit after a letter is the end of a word; anything else is a number of its own
        if !is(before(b, i, 3), u8::is_ascii_alphabetic) {
            return None;
        }
    }
    let (o, e) = four(b, i, b'-')?;
    (at(b, e) == Some(b'.') && is(at(b, e + 1), u8::is_ascii_alphabetic)).then_some((o, e))
}

/// The groups of an IPv6 form from `p`, `done` of them read: the longest reading that ends well.
fn groups(b: &[u8], p: usize, done: usize) -> Option<usize> {
    if done < 7 && at(b, p) == Some(b':') {
        for n in (0..=hex(b, p + 1)).rev() {
            if let Some(e) = groups(b, p + 1 + n, done + 1) {
                return Some(e);
            }
        }
    }
    let next = at(b, p);
    let glued = is(next, u8::is_ascii_alphanumeric)
        || matches!(next, Some(b'_' | b':'))
        || (next == Some(b'.') && is(at(b, p + 1), u8::is_ascii_digit));
    (done >= 2 && !glued).then_some(p)
}

/// How many hexadecimal digits start at `i`, at most four.
fn hex(b: &[u8], i: usize) -> usize {
    b.iter()
        .skip(i)
        .take(4)
        .take_while(|c| c.is_ascii_hexdigit())
        .count()
}

/// The end of an IPv6 form that starts at `i`. A dot or an underscore in front is read through
/// (host.2a00:..., ebb36 L1) unless a hex digit stands before it.
fn colons(b: &[u8], i: usize) -> Option<usize> {
    let one = before(b, i, 1);
    if is(one, u8::is_ascii_alphanumeric)
        || one == Some(b':')
        || (matches!(one, Some(b'.' | b'_')) && is(before(b, i, 2), u8::is_ascii_hexdigit))
    {
        return None;
    }
    (0..=hex(b, i)).rev().find_map(|n| groups(b, i + n, 0))
}

/// Whether `s` is an IPv6 literal outside the list. `network`: the text goes on with /len.
fn v6_outside(s: &str, network: bool) -> bool {
    if !s.contains("::") && s.bytes().filter(|c| *c == b':').count() != 7 {
        return false;
    }
    let written: Vec<&str> = s.split(':').filter(|g| !g.is_empty()).collect();
    let short_ok = !s.starts_with(':')
        && (network || s.ends_with("::") || written.iter().any(|g| g.len() == 4));
    if written.len() < if short_ok { 2 } else { 3 } {
        return false;
    }
    let Ok(a) = s.parse::<Ipv6Addr>() else {
        return false;
    };
    let g = a.segments();
    let safe = a.is_unspecified()
        || a.is_loopback()
        || g[0] & 0xffc0 == 0xfe80
        || g[..4] == [0xfd00, 0, 0, 0]
        || g[0] & 0xff00 == 0xff00
        || g[..2] == [0x2001, 0x0db8];
    let mapped = a
        .to_ipv4_mapped()
        .is_some_and(|v| allowed(v.octets().map(u16::from)));
    !safe && !mapped
}

/// Every `d="..."` on the line, also escaped inside a string literal (`d=\"...\"`).
fn svg_paths(line: &str) -> Vec<(usize, usize)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(k) = line[i..].find("d=") {
        let s = i + k;
        i = s + 1;
        let word = line[..s]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
        let q = s + 2 + usize::from(at(b, s + 2) == Some(b'\\'));
        if word || !matches!(at(b, q), Some(b'"' | b'\'')) {
            continue;
        }
        if let Some(n) = b[q + 1..].iter().position(|c| Some(*c) == at(b, q)) {
            i = q + 1 + n + 1;
            out.push((s, i));
        }
    }
    out
}

/// Lines as Python's `str.splitlines` cuts them: the line numbers are the ones the 1.x check gave.
fn lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if matches!(
            c,
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{1c}'
                ..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        ) {
            out.push(&text[start..i]);
            start = i + c.len_utf8();
            if c == '\r' && it.next_if(|(_, n)| *n == '\n').is_some() {
                start += 1;
            }
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Every address on `line` outside the list: the dotted ones, the dashed ones, the IPv6 ones.
fn scan_line(line: &str) -> Vec<String> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    if !b.iter().any(u8::is_ascii_digit) && !line.contains("::") {
        return out;
    }
    let svg = svg_paths(line);
    let in_svg = |i: usize| svg.iter().any(|(s, e)| (*s..*e).contains(&i));
    for (sep, read) in [
        (
            b'.',
            dotted as fn(&[u8], usize) -> Option<([u16; 4], usize)>,
        ),
        (b'-', dashed),
    ] {
        if !b.contains(&sep) {
            continue;
        }
        let mut i = 0;
        while i < b.len() {
            let found = if b[i].is_ascii_digit() {
                read(b, i)
            } else {
                None
            };
            let Some((o, e)) = found else {
                i += 1;
                continue;
            };
            if !in_svg(i) && o.iter().all(|n| *n <= 255) && !allowed(o) {
                out.push(line[i..e].to_owned());
            }
            i = e;
        }
    }
    let mut i = 0;
    while b.contains(&b':') && i < b.len() {
        let starts = b[i].is_ascii_hexdigit() || b[i] == b':';
        let Some(e) = starts.then(|| colons(b, i)).flatten() else {
            i += 1;
            continue;
        };
        let network = at(b, e) == Some(b'/') && is(at(b, e + 1), u8::is_ascii_digit);
        if !in_svg(i) && v6_outside(&line[i..e], network) {
            out.push(line[i..e].to_owned());
        }
        i = e;
    }
    out
}

pub fn scan_text(text: &str) -> Vec<Hit> {
    let mut out = Vec::new();
    for (n, line) in lines(text).into_iter().enumerate() {
        let marked = line.contains(MARKER);
        out.extend(scan_line(line).into_iter().map(|literal| Hit {
            line: n + 1,
            literal,
            marked,
        }));
    }
    out
}

#[cfg(unix)]
fn path_of(raw: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(raw))
}

#[cfg(not(unix))]
fn path_of(raw: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(raw).into_owned())
}

pub(crate) fn tracked_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !o.status.success() {
        return Err(format!("git ls-files: {}", o.status));
    }
    Ok(o.stdout
        .split(|c| *c == 0)
        .filter(|p| !p.is_empty())
        .map(path_of)
        .collect())
}

/// The whole report and the exit code.
pub fn check(root: &Path) -> Result<(String, u8), String> {
    use std::fmt::Write as _;
    let files = tracked_files(root)?;
    if files.is_empty() {
        return Err("git lists no file here: nothing would be checked".to_owned());
    }
    let (mut bad, mut kept, mut there) = (Vec::new(), Vec::new(), false);
    for path in files {
        let full = root.join(&path);
        // a link is read where it points, if that is in the repo; a submodule is a folder
        if !std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file()) {
            continue;
        }
        there = true;
        let raw = std::fs::read(&full).map_err(|e| format!("{}: {e}", path.display()))?;
        if raw.contains(&0) {
            continue; // binary
        }
        for h in scan_text(&String::from_utf8_lossy(&raw)) {
            let line = format!("{}:{}: {}", path.display(), h.line, h.literal);
            if h.marked { &mut kept } else { &mut bad }.push(line);
        }
    }
    if !there {
        return Err("not one of the files git lists is here: nothing was checked".to_owned());
    }
    let mut out = String::new();
    for k in &kept {
        let _ = writeln!(out, "  kept ({MARKER}): {k}");
    }
    for b in &bad {
        let _ = writeln!(out, "::error::{b} is outside the allowed ranges (use 192.0.2.x / 198.51.100.x / 203.0.113.x, or 2001:db8::/32 for IPv6)");
    }
    let (n, k) = (bad.len(), kept.len());
    let _ = writeln!(
        out,
        "ip_literals: {n} outside the list, {k} kept with {MARKER}"
    );
    let word = if bad.is_empty() { "ok" } else { "FAILED" };
    let _ = writeln!(out, "test ip_literals ... {word}");
    Ok((out, u8::from(!bad.is_empty())))
}

/// (text, how many addresses must be reported without a marker). `~` stands for a dot: this file is
/// read by this check and by aib-public-leak, and neither should see an address in a sample.
#[rustfmt::skip] // one sample and its marker on one line
const SELF: [(&str, usize); 42] = [
    ("host = 203.0.113.10", 0),
    ("a 192.0.2.1 b 198.51.100.7", 0),
    ("lo 127.0.0.1 any 0.0.0.0 mask 255.255.255.0", 0),
    ("10.1.2.3 172.16.0.1 172.31.255.255 192.168.1.1 169.254.169.254", 0),
    ("sample 100.64.0.1 100.64.0.254", 0),
    ("100.64.1.0 100.127.255.254 100.100.1.1", 3), // rest of 100.64/10 is not a sample; ip-literal-ok
    ("8.8.8.8", 1),                                // ip-literal-ok
    ("203~0~114~10", 1), // just past the documentation range
    ("198~51~101~1 192~0~3~1", 2),
    ("100~63~255~255 100~128~0~1", 2), // both sides of 100.64/10
    ("172~15~0~1 172~32~0~1", 2), // both sides of 172.16/12
    ("0.0.0.1", 1),      // only 0.0.0.0 itself; ip-literal-ok
    ("ip=9~9~009~9,", 1), // leading zeros are still an address
    ("\"1.1.1.1/32\"", 1), // ip-literal-ok
    ("public 1.1.1.1 # ip-literal-ok: well-known resolver", 0),
    ("v1.2.3.4 1.2.3.4.5 1.2.3.4-rc1 a1.2.3.4 999.1.1.1", 0),
    ("1.2.3.4-", 1), // ip-literal-ok
    ("2001:db8::1 [2001:db8:4b::2]:443 ::1 :: fe80::1%eth0 fd00::1 ff02::1", 0),
    ("fd12:3456::1 fc00::5 fd00:0:0:1::1", 3), // unique-local outside the fd00::/64 sample; ip-literal-ok
    ("2a00:1::/32 2a00:1:: 2a00::1", 3), // two groups: a network, a trailing ::, a full group; ip-literal-ok
    ("2a0::1/32 2a0::1", 1), // two short groups are read only as a network; ip-literal-ok
    ("a[1::2] x[10::5] 2001:db8::/32 fd00::/64", 0), // short slices stay unread; sample networks pass
    ("::ffff:127.0.0.1 ::ffff:7f00:1 ::ffff:10.0.0.1", 0),
    ("argv[2::2] a[1::2] see ::141 and ::1:1455 BC:24:11:AA:BB:CC 12:34:56", 0),
    ("2001:db9::1", 1), // just past the documentation range; ip-literal-ok
    ("dns6 2606:4700:4700::1111", 1), // ip-literal-ok
    ("1:2:3:4:5:6:7:8", 1), // all eight groups; ip-literal-ok
    ("::ffff:8.8.8.8", 1), // the IPv4 inside is read; ip-literal-ok
    ("\u{ff11}.2.3.4", 0), // fullwidth digit is not ASCII
    ("<path d=\"M12 4.1 2~3~3~5 1.7z\"/>", 0), // SVG path data
    ("<path d=\"M1 2\"/> 8~8~4~4 data-d=\"8~8~4~4\"", 2), // outside d="", or in another attribute
    ("\"<path d=\\\"M4.1 2~3~3~5 1.7z\\\"/>\"", 0), // escaped inside a JS string
    ("static.8~8~4~4.clients.example.net x_8~8~4~4 host.8~8~4~4", 3), // reverse-name forms, ebb36 L1
    ("ec2-8-8-4-4.compute.example.net 8-8-4-4.ip.example.net", 2), // dashed reverse names; ip-literal-ok
    ("1.2.3.4.5.6 v2.1.2.3.4 2026-11-11-12.log 1-2-3-4-5.x 10-0-0-1.example.net", 0),
    ("1-2-3-4-5.x", 0), // a longer dashed run at the start of a line
    ("host.2a00:1:2::1 x_2a00:1:2::1", 2), // IPv6 after a dot or underscore, ebb36 L1; ip-literal-ok
    ("a22-8-8-4-4.x b2-8-8-4-4.x", 1), // two digits before the dash are a number, one ends a word; ip-literal-ok
    ("\u{5b57}d=\"8~8~4~4\"", 1), // a letter of any script before d= is another attribute
    ("d=\"8~8~4~4", 1),           // no closing quote, not an attribute
    ("8~8~4~4\r8~8~4~4\u{2028}8~8~4~4", 3), // every line end is one
    ("1:2:3:4:5:6:7:8:9 1:2:3:4:5:6:7:: ::1:2:3:4:5:6:7:8", 0), // more than eight groups
];

fn self_test() -> u8 {
    let mut fails = 0;
    for (text, want) in SELF {
        let got = scan_text(&text.replace('~', "."))
            .iter()
            .filter(|h| !h.marked)
            .count();
        if got != want {
            fails += 1;
            println!("self-test: {text:?}: reported {got}, want {want}");
        }
    }
    println!("self-test: {}/{}", SELF.len() - fails, SELF.len());
    let word = if fails == 0 { "ok" } else { "FAILED" };
    println!("test ip_literals_self_test ... {word}");
    u8::from(fails > 0)
}

pub fn run(args: &[String]) -> u8 {
    let root = match args {
        [] => ".",
        [one] if one == "--self-test" => return self_test(),
        [one] if !one.starts_with('-') => one.as_str(),
        _ => {
            eprintln!("usage: aib-xtask ip-literals [ROOT | --self-test]");
            return 2;
        }
    };
    // the whole repo, wherever in it this is started
    let up = Command::new("git")
        .args(["-C", root, "rev-parse", "--show-cdup"])
        .output();
    let up = match up {
        // `../` for each folder, so whatever the path to the repo holds
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_owned(),
        _ => String::new(), // `check` says what is wrong
    };
    match check(&Path::new(root).join(up)) {
        Ok((text, rc)) => {
            print!("{text}");
            rc
        }
        Err(e) => {
            eprintln!("ip-literals: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OUT: &str = "8.8.8.8"; // ip-literal-ok: a well-known public resolver

    #[test]
    fn every_sample_reads_as_it_should() {
        for (text, want) in SELF {
            let got = scan_text(&text.replace('~', "."))
                .iter()
                .filter(|h| !h.marked)
                .count();
            assert_eq!(got, want, "reason: ip_sample {text:?}");
        }
    }

    #[test]
    fn a_marked_line_is_kept_and_listed() {
        let hits = scan_text(&format!("x\npublic {OUT} # {MARKER}: resolver"));
        assert_eq!(
            hits,
            [Hit {
                line: 2,
                literal: OUT.to_owned(),
                marked: true
            }],
            "reason: marked_line_not_listed"
        );
    }

    fn repo(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (name, body) in files {
            std::fs::write(t.path().join(name), body).unwrap();
        }
        for args in [&["init", "-q"][..], &["add", "-A"]] {
            let o = Command::new("git")
                .arg("-C")
                .arg(t.path())
                .args(args)
                .output()
                .unwrap();
            assert!(o.status.success());
        }
        t
    }

    #[test]
    fn a_tree_with_an_address_outside_is_red_and_says_where() {
        let t = repo(&[
            ("a.txt", format!("ok 192.0.2.1\nbad {OUT}\n").as_bytes()),
            ("b.bin", format!("{OUT}\0").as_bytes()),
        ]);
        // not tracked: not read
        std::fs::write(t.path().join("c.txt"), OUT).unwrap();
        let (out, rc) = check(t.path()).unwrap();
        assert_eq!(rc, 1, "reason: outside_address_passed {out}");
        assert!(
            out.contains(&format!("::error::a.txt:2: {OUT} is outside")),
            "{out}"
        );
        assert!(
            out.contains("ip_literals: 1 outside the list, 0 kept"),
            "{out}"
        );
        assert!(out.ends_with("test ip_literals ... FAILED\n"), "{out}");
    }

    #[test]
    fn started_in_a_folder_it_checks_the_whole_repo() {
        let t = repo(&[("a.txt", OUT.as_bytes())]);
        let sub = t.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("b.txt"), "x").unwrap();
        let add = ["-C", sub.to_str().unwrap(), "add", "b.txt"];
        assert!(Command::new("git").args(add).status().unwrap().success());
        let rc = run(&[sub.to_str().unwrap().to_owned()]);
        assert_eq!(rc, 1, "reason: only_the_folder_was_read");
    }

    #[test]
    fn a_clean_tree_is_green() {
        let t = repo(&[("a.txt", b"ok 192.0.2.1\n")]);
        let (out, rc) = check(t.path()).unwrap();
        assert_eq!(
            (rc, out.ends_with("test ip_literals ... ok\n")),
            (0, true),
            "{out}"
        );
    }

    #[test]
    fn nothing_listed_is_not_green() {
        let t = repo(&[]);
        let e = check(t.path()).expect_err("reason: empty_list_passed");
        assert!(e.contains("git lists no file here"), "reason: {e}");
        let gone = repo(&[("a.txt", b"x")]);
        std::fs::remove_file(gone.path().join("a.txt")).unwrap();
        assert!(check(gone.path()).is_err(), "reason: nothing_read_passed");
        let bare = tempfile::tempdir().unwrap();
        assert!(check(bare.path()).is_err(), "reason: no_git_passed");
    }
}
