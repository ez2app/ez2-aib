// SPDX-License-Identifier: Apache-2.0
//! `aib-public-leak --hide-words (--pre-push REMOTE [URL] | --range BASE..HEAD)`: the pre-push
//! check of this repository (scripts/hooks/pre-push), in Rust (Andy 12-22; was
//! `scripts/check-hide-words.py`, E6 L3, 4542e 11-12). The rules, words and exit codes are the
//! ones the Python check had.
//!
//! This repo is public. Some words (who runs our hosts, where they stand) must never land in it,
//! and the list of those words is itself private: it lives outside the repo and CI cannot see it.
//! So this check runs only on our own machines, from the pre-push hook.
//!
//! Files (one entry per line; blank lines and lines starting with `#` skipped):
//! - `$EZ2_HIDE_WORDS`, default `~/.ez2-aib/private/hide-words.txt`;
//! - `$EZ2_HIDE_WORDS_ALLOW`, default `~/.ez2-aib/private/hide-words-allow.txt`.
//!
//! Both must be mode 600 or tighter and owned by the user running the check; otherwise the check
//! refuses (exit 2) and prints nothing from them. Windows has no such mode: a list there is
//! refused, as before. No list file: one line, and it passes (exit 0).
//!
//! Matching (E6 plan section 7, L2):
//! - an entry shorter than 4 characters is ignored; upper and lower case are the same;
//! - whole word: the characters right before and after the hit must not be an ASCII letter or
//!   digit. For the entry `vendor-x`: `Vendor-X`, `vendor-x.example`, `vendor-x_api` and
//!   `用vendor-x主機` are hits; `vendor-xyz`, `myvendor-x` and `vendor-x2` are not. `_` and `-`
//!   count as boundaries, and so does every non-ASCII letter;
//! - a hit wholly inside an allow-list phrase on the same line does not count.
//!
//! What is read: every commit the push would add to the remote, each against its parent (a word
//! added and removed again later is still in history): the added lines, the paths it touches and
//! its message. A merge commit is read only for lines that are in none of its parents. Binary
//! files are not read, their names are.
//!
//! Output never shows an entry or the line that hit: a hit prints `<path>:<line> 命中第 N 個詞`,
//! N being the entry's line number in the list; a path that itself holds an entry is not printed.
//!
//! exit: 0 clean or skipped, 1 a hit (the push is blocked), 2 refused / could not check.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The exit code of a push that adds a listed word.
const HIT: u8 = 1;
const MIN_LEN: usize = 4;
const HIDDEN_PATH: &str = "<路徑含私有詞，不印>";
const USAGE: &str =
    "usage: aib-public-leak --hide-words (--pre-push REMOTE [URL] | --range BASE..HEAD)";

/// An entry (folded) and its line number in the list file.
type Term = (usize, String);

/// Upper and lower case folded together, as Python's `str.casefold` does: `ß` is `ss`, both
/// sigmas are one. `ı` stays itself, so it is no ASCII letter next to a word.
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
        } else if c == 'ı' {
            out.push(c);
        } else {
            let up = c.to_lowercase().flat_map(char::to_uppercase);
            out.extend(up.flat_map(char::to_lowercase));
        }
    }
    out
}

/// Python's `str.strip`: also the four separators U+001C to U+001F.
fn strip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}

/// Who this program runs as: the owner of a file it has just made.
#[cfg(unix)]
fn own_uid() -> std::io::Result<u32> {
    use std::os::unix::fs::MetadataExt;
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let p = std::env::temp_dir().join(format!("aib-hide-words-{}-{nanos}", std::process::id()));
    let f = std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(&p)?;
    let uid = f.metadata().map(|m| m.uid());
    let _ = std::fs::remove_file(&p);
    uid
}

#[cfg(unix)]
fn private(m: &std::fs::Metadata, kind: &str) -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let mode = m.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(format!("{kind} 權限太寬(要 600 或更嚴):0o{mode:o}"));
    }
    match own_uid() {
        Ok(me) if me == m.uid() => Ok(()),
        Ok(_) => Err(format!("{kind} 不是目前使用者的檔案")),
        Err(_) => Err("認不出目前的使用者".to_owned()),
    }
}

#[cfg(not(unix))]
fn private(_: &std::fs::Metadata, kind: &str) -> Result<(), String> {
    Err(format!("{kind} 權限太寬(要 600 或更嚴)"))
}

/// The entries of a private file with their line numbers, `None` when the file is not there.
fn read_private(path: &Path, kind: &str) -> Result<Option<Vec<Term>>, String> {
    let m = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(format!("{kind} 讀不到")),
    };
    if !m.is_file() {
        return Err(format!("{kind} 不是一般檔案"));
    }
    private(&m, kind)?;
    let text = std::fs::read_to_string(path).map_err(|_| format!("{kind} 讀不到"))?;
    Ok(Some(entries(&text)))
}

fn entries(text: &str) -> Vec<Term> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text); // as some editors save it
    text.replace("\r\n", "\n")
        .split(['\n', '\r'])
        .enumerate()
        .map(|(i, l)| (i + 1, strip(l).to_owned()))
        .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

fn terms(rows: Vec<Term>) -> Vec<Term> {
    rows.into_iter()
        .filter(|(_, s)| s.chars().count() >= MIN_LEN)
        .map(|(n, s)| (n, fold(&s)))
        .collect()
}

/// Every place `word` starts in `text`, overlapping ones too.
fn places(text: &str, word: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let step = word.chars().next().map_or(1, char::len_utf8);
    let mut from = 0;
    while let Some(k) = text.get(from..).and_then(|t| t.find(word)) {
        out.push((from + k, from + k + word.len()));
        from += k + step;
    }
    out
}

/// The entries (their line numbers in the list) that hit `text`, in list order.
fn line_hits(text: &str, terms: &[Term], allow: &[String]) -> Vec<usize> {
    let low = fold(text);
    let letter = |c: Option<&u8>| c.is_some_and(u8::is_ascii_alphanumeric);
    let b = low.as_bytes();
    let mut covered: Option<Vec<(usize, usize)>> = None;
    let mut out = Vec::new();
    for (n, t) in terms {
        let hit = places(&low, t).into_iter().any(|(s, e)| {
            if (s > 0 && letter(b.get(s - 1))) || letter(b.get(e)) {
                return false;
            }
            let spans =
                covered.get_or_insert_with(|| allow.iter().flat_map(|a| places(&low, a)).collect());
            !spans.iter().any(|(a, z)| *a <= s && e <= *z)
        });
        if hit {
            out.push(*n);
        }
    }
    out
}

fn git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let sub = args.first().copied().unwrap_or("");
    let o = Command::new("git")
        .current_dir(repo)
        .args(["-c", "core.quotepath=off"])
        .args(args)
        .output()
        .map_err(|_| format!("git {sub} 叫不起來"))?;
    if !o.status.success() {
        let rc = o.status.code().unwrap_or(-1);
        return Err(format!("git {sub} 失敗(rc {rc})"));
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The path on a `+++ ` line, `None` for /dev/null.
fn diff_path(line: &str) -> Option<&str> {
    let p = line.strip_prefix("+++ ")?;
    let p = p
        .strip_prefix('"')
        .and_then(|q| q.strip_suffix('"'))
        .unwrap_or(p);
    if p == "/dev/null" {
        return None;
    }
    Some(
        p.strip_prefix("a/")
            .or_else(|| p.strip_prefix("b/"))
            .unwrap_or(p),
    )
}

/// What a commit's diff says is new: a path, or a line of one.
#[derive(Debug, PartialEq, Eq)]
enum New<'a> {
    Path(&'a str),
    Line(&'a str, usize, &'a str),
}

/// Reads `git diff-tree -p -U0`, plain or combined (`--cc`: one mark column for each parent; a
/// line is new only when every column says `+`).
fn added(diff: &str) -> Vec<New<'_>> {
    let mut out = Vec::new();
    let (mut path, mut n, mut header, mut cols) = (None, 0usize, false, 1usize);
    for line in diff.split('\n') {
        if ["diff --git ", "diff --cc ", "diff --combined "]
            .iter()
            .any(|p| line.starts_with(p))
        {
            (header, path) = (true, None);
            continue;
        }
        if header {
            if line.starts_with("+++ ") {
                path = diff_path(line);
                out.extend(path.map(New::Path));
                continue;
            }
            if let Some(p) = line
                .strip_prefix("rename to ")
                .or_else(|| line.strip_prefix("copy to "))
            {
                out.push(New::Path(p));
                continue;
            }
            if !line.starts_with("@@") {
                continue;
            }
            header = false;
        }
        if line.starts_with("@@") {
            let rest = line.trim_start_matches('@');
            cols = line.len() - rest.len() - 1;
            n = rest
                .split(' ')
                .find_map(|w| w.strip_prefix('+'))
                .and_then(|w| w.split(',').next())
                .and_then(|w| w.parse::<usize>().ok())
                .map_or(0, |v| v.saturating_sub(1));
            continue;
        }
        let Some(p) = path else { continue };
        // the marks are ASCII, so a line that cannot be cut here has none
        let Some((marks, text)) = line.split_at_checked(cols) else {
            continue;
        };
        if marks.contains('-') || line.starts_with('\\') {
            continue;
        }
        n += 1;
        if marks.bytes().all(|c| c == b'+') {
            out.push(New::Line(p, n, text));
        }
    }
    out
}

/// A commit and how many parents it has.
type Commit = (String, usize);

fn rev_list(repo: &Path, args: &[&str]) -> Result<Vec<Commit>, String> {
    let mut argv = vec!["rev-list", "--parents"];
    argv.extend(args);
    Ok(git(repo, &argv)?
        .lines()
        .filter_map(|r| {
            let mut ids = r.split_whitespace();
            let first = ids.next()?.to_owned();
            Some((first, ids.count()))
        })
        .collect())
}

fn zero(sha: &str) -> bool {
    sha.bytes().all(|b| b == b'0')
}

/// The commits a push adds, from the ref lines git gives a pre-push hook.
fn commits_to_push(repo: &Path, refs: &str, remote: &str) -> Result<Vec<Commit>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let remotes = format!("--remotes={remote}");
    for row in refs.split('\n').filter(|r| !r.is_empty()) {
        // the local name can be anything that leads to a commit (`HEAD@{1 day ago}`), and a name on
        // either side can hold a space that is not ASCII: only the last three are cut off
        let f: Vec<&str> = row.rsplitn(4, ' ').collect();
        let (Some(&there), Some(&local), 4) = (f.first(), f.get(2), f.len()) else {
            return Err("看不懂 git 給的推送清單".to_owned());
        };
        if zero(local) {
            continue; // deleting a remote ref adds nothing
        }
        let mut args = vec![local, "--not"];
        let known = format!("{there}^{{commit}}");
        if !zero(there) && git(repo, &["cat-file", "-e", &known]).is_ok() {
            args.push(there);
        }
        args.push(&remotes);
        for c in rev_list(repo, &args)? {
            if seen.insert(c.0.clone()) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

/// Every hit in `commits`, one line each, naming no entry.
fn scan(
    repo: &Path,
    commits: &[Commit],
    terms: &[Term],
    allow: &[String],
) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    let mut cache: HashMap<String, Vec<usize>> = HashMap::new();
    let mut path_terms = |p: &str| -> Vec<usize> {
        cache
            .entry(p.to_owned())
            .or_insert_with(|| line_hits(p, terms, allow))
            .clone()
    };
    for (c, parents) in commits {
        let short = c.get(..10).unwrap_or(c);
        let shape = if *parents > 1 { "--cc" } else { "--root" };
        let mut told = HashSet::new();
        let mut tell_path = |p: &str, hits: &[usize], found: &mut Vec<String>| {
            if !hits.is_empty() && told.insert(p.to_owned()) {
                found.extend(
                    hits.iter()
                        .map(|k| format!("{HIDDEN_PATH} 命中第 {k} 個詞(檔名;commit {short})")),
                );
            }
        };
        // the name list first: a binary or empty file has no +++ line. A deleted path is left
        // out, so taking a leak away never blocks
        let names = git(
            repo,
            &[
                "diff-tree",
                "-r",
                "--name-only",
                "-z",
                "--no-commit-id",
                "--diff-filter=d",
                shape,
                c,
            ],
        )?;
        for p in names.split('\0').filter(|p| !p.is_empty()) {
            tell_path(p, &path_terms(p), &mut found);
        }
        let diff = git(
            repo,
            &[
                "diff-tree",
                "-p",
                "-U0",
                "--no-color",
                "--no-ext-diff",
                "--no-commit-id",
                "-r",
                shape,
                c,
            ],
        )?;
        for new in added(&diff) {
            match new {
                New::Path(p) => tell_path(p, &path_terms(p), &mut found),
                New::Line(p, n, text) => {
                    let hits = line_hits(text, terms, allow);
                    if hits.is_empty() {
                        continue;
                    }
                    let shown = if path_terms(p).is_empty() {
                        p
                    } else {
                        HIDDEN_PATH
                    };
                    found.extend(
                        hits.iter()
                            .map(|k| format!("{shown}:{n} 命中第 {k} 個詞(commit {short})")),
                    );
                }
            }
        }
        let msg = git(repo, &["log", "-1", "--format=%B", c])?;
        for (i, text) in msg.split('\n').enumerate() {
            for k in line_hits(text, terms, allow) {
                found.push(format!(
                    "commit 訊息第 {} 行 命中第 {k} 個詞(commit {short})",
                    i + 1
                ));
            }
        }
    }
    Ok(found)
}

/// `$var`, else `~/.ez2-aib/private/<name>`; `~` is the home folder.
fn list_path(var: &str, name: &str) -> Result<PathBuf, String> {
    let given = std::env::var_os(var).filter(|v| !v.is_empty());
    let home = || {
        std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE").filter(|_| cfg!(windows)))
            .map(PathBuf::from)
            .ok_or_else(|| "找不到家目錄".to_owned())
    };
    match given.map(PathBuf::from) {
        Some(p) => match p.strip_prefix("~") {
            Ok(rest) => Ok(home()?.join(rest)),
            // somebody else's home: not looked up, and not taken for a list that is not there
            Err(_) if p.to_string_lossy().starts_with('~') => {
                Err(format!("{var} 不能用 ~名字，請寫完整路徑"))
            }
            Err(_) => Ok(p),
        },
        None => Ok(home()?.join(".ez2-aib").join("private").join(name)),
    }
}

/// What to print on standard output (nothing to stop), or the hits.
enum Verdict {
    Pass(String),
    Hits(Vec<String>),
}

fn judge(repo: &Path, args: &[String], stdin: &mut dyn std::io::Read) -> Result<Verdict, String> {
    let list = list_path("EZ2_HIDE_WORDS", "hide-words.txt")?;
    let allow = list_path("EZ2_HIDE_WORDS_ALLOW", "hide-words-allow.txt")?;
    let Some(rows) = read_private(&list, "hide-words 清單")? else {
        return Ok(Verdict::Pass("hide-words 略過：沒有私有清單".to_owned()));
    };
    let terms = terms(rows);
    let allow: Vec<String> = read_private(&allow, "hide-words 白名單")?
        .unwrap_or_default()
        .iter()
        .map(|(_, s)| fold(s))
        .collect();
    if terms.is_empty() {
        return Ok(Verdict::Pass(format!(
            "hide-words 略過：清單沒有 {MIN_LEN} 字元以上的詞"
        )));
    }
    let commits = if args[0] == "--pre-push" {
        let mut refs = Vec::new();
        stdin
            .read_to_end(&mut refs)
            .map_err(|_| "讀不到 git 給的推送清單".to_owned())?;
        commits_to_push(repo, &String::from_utf8_lossy(&refs), &args[1])?
    } else {
        match args[1].split_once("..") {
            Some((base, head)) if !base.is_empty() && !head.is_empty() => {
                rev_list(repo, &[head, "--not", base])?
            }
            _ => return Err("--range 要寫成 <base>..<head>".to_owned()),
        }
    };
    let found = scan(repo, &commits, &terms, &allow)?;
    if found.is_empty() {
        let n = commits.len();
        return Ok(Verdict::Pass(format!(
            "hide-words ok:{n} 個 commit 沒有命中"
        )));
    }
    Ok(Verdict::Hits(found))
}

/// The arguments after `--hide-words`; the exit code.
pub fn run(args: &[String]) -> u8 {
    let good = match args.first().map(String::as_str) {
        Some("--pre-push") => args.len() >= 2,
        Some("--range") => args.len() == 2,
        _ => false,
    };
    if !good {
        eprintln!("{USAGE}");
        return 2;
    }
    // a panic message may quote the text it stumbled over: never let one carry list content out
    std::panic::set_hook(Box::new(|_| {
        eprintln!("✖ hide-words 檢查出錯,擋下推送");
    }));
    let judged =
        std::panic::catch_unwind(|| judge(Path::new("."), args, &mut std::io::stdin().lock()));
    match judged {
        Ok(Ok(Verdict::Pass(line))) => {
            println!("{line}");
            0
        }
        Ok(Ok(Verdict::Hits(found))) => {
            for f in &found {
                eprintln!("✖ hide-words:{f}");
            }
            eprintln!(
                "✖ 擋下推送：新增內容含私有 hide-words 共 {} 處。改掉(含歷史 commit)再推;誤報請加進白名單，不要用 --no-verify 繞。",
                found.len()
            );
            HIT
        }
        Ok(Err(why)) => {
            eprintln!("✖ hide-words 拒絕執行:{why}");
            2
        }
        Err(_) => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(list: &str) -> Vec<Term> {
        terms(entries(list))
    }

    #[test]
    fn the_list_skips_comments_blanks_and_short_entries_and_keeps_line_numbers() {
        let got = rows("# fake list\n\nVendor-X\r\n  xyz-cloud \nabc\n中文主機\n");
        let want = [(3, "vendor-x"), (4, "xyz-cloud"), (6, "中文主機")];
        assert_eq!(
            got,
            want.map(|(n, s)| (n, s.to_owned())),
            "reason: list_read_wrong"
        );
    }

    #[test]
    fn a_hit_is_a_whole_word_and_case_does_not_matter() {
        let t = rows("\n\nVendor-X\n\nabc\n");
        for s in [
            "vendor-x",
            "VENDOR-X",
            "vendor-x.example",
            "vendor-x_api",
            "VENDOR-X_TOKEN",
            "api-vendor-x",
            "用vendor-x主機",
            "(vendor-x)",
            "x=vendor-x;",
            "éVendor-Xé",
            // a near-miss before a real hit on the same line still finds the real one
            "vendor-xyz and vendor-x",
        ] {
            assert_eq!(line_hits(s, &t, &[]), [3], "reason: whole_word_missed {s}");
        }
        for s in [
            "vendor-xyz",
            "myvendor-x",
            "vendor-x2",
            "2vendor-x",
            "abc",
            "vendor",
        ] {
            assert!(
                line_hits(s, &t, &[]).is_empty(),
                "reason: part_of_a_word_hit {s}"
            );
        }
    }

    #[test]
    fn letters_of_other_scripts_fold_like_the_1x_check() {
        assert_eq!(fold("STRASSE ſ Σς İ ﬁ µ ı"), "strasse s σσ i\u{307} fi μ ı");
        assert_eq!(fold("Straße"), "strasse", "reason: sharp_s_not_folded");
        assert_eq!(line_hits("Große-Str", &rows("grosse-str"), &[]), [1]);
        // a dotless i is no ASCII letter: the word before it still ends there
        assert_eq!(
            line_hits("vendor-xı", &rows("vendor-x"), &[]),
            [1],
            "reason: dotless_i_hides_a_word"
        );
    }

    #[test]
    fn an_allowed_phrase_covers_only_a_hit_wholly_inside_it() {
        let t = rows("vendor-x");
        let allow = [fold("the Vendor-X protocol")];
        assert!(line_hits("see The vendor-x Protocol", &t, &allow).is_empty());
        assert_eq!(
            line_hits("the vendor-x protocol, and vendor-x itself", &t, &allow),
            [1],
            "reason: allow_covers_too_much"
        );
        assert_eq!(line_hits("the vendor-x proto", &t, &allow), [1]);
    }

    #[test]
    fn a_plain_diff_gives_paths_and_added_lines_with_their_numbers() {
        let d = "diff --git a/x b/x\nindex 1..2\n--- a/x\n+++ b/x\n@@ -1,2 +3,2 @@ fn f\n-old\n+new\n++++ b/no\n\\ No newline at end of file\ndiff --git a/o b/n\nsimilarity index 100%\nrename from o\nrename to n\ndiff --git a/g b/g\n--- a/g\n+++ /dev/null\n@@ -1 +0,0 @@\n-gone\n";
        assert_eq!(
            added(d),
            [
                New::Path("x"),
                New::Line("x", 3, "new"),
                New::Line("x", 4, "+++ b/no"),
                New::Path("n"),
            ],
            "reason: diff_read_wrong"
        );
    }

    #[test]
    fn a_combined_diff_counts_only_lines_no_parent_has() {
        let d = "diff --cc k\nindex 1,2..3\n--- a/k\n+++ b/k\n@@@ -1,2 -1,2 +1,4 @@@\n +side\n+ main\n++evil\n--gone\n  two\n";
        assert_eq!(
            added(d),
            [New::Path("k"), New::Line("k", 3, "evil")],
            "reason: merge_line_of_a_parent_counted"
        );
    }
}
