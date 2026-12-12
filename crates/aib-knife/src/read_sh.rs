//! Pure parser for existing `knives-*.sh` files (DESIGN-swift-knife-08de5-1129 r4).
//!
//! Reads `.sh` knife scripts without `source` or shell execution:
//! - joins backslash-continued lines;
//! - parses simple shell quotes (`'...'`, `"..."`, `'\''`);
//! - extracts wrapper functions `name() { python3 -I scripts/knife.py ...; }` and direct
//!   `python3 -I scripts/knife.py ...` calls;
//! - flags unparseable knife calls and non-knife executable lines explicitly so nothing
//!   is silently skipped.

use crate::spec::{Knife, DEFAULT_TIMEOUT_S};
use std::collections::BTreeMap;

/// One parsed entry from a `.sh` knife script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShItem {
    Knife(Knife),
    Unparseable {
        line: usize,
        raw: String,
        why: String,
    },
    NonKnifeAction {
        line: usize,
        raw: String,
    },
}

#[derive(Debug, Clone)]
struct Wrapper {
    body: String,
}

/// Join physical lines ending with unescaped `\` into `(start_line_1based, text)`.
fn logical_lines(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut start = 1usize;
    for (idx, raw) in src.lines().enumerate() {
        let lineno = idx + 1;
        if cur.is_empty() {
            start = lineno;
        }
        let trimmed_cr = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(prefix) = trimmed_cr.strip_suffix('\\') {
            cur.push_str(prefix);
            cur.push(' ');
        } else {
            cur.push_str(trimmed_cr);
            out.push((start, std::mem::take(&mut cur)));
        }
    }
    if !cur.is_empty() {
        out.push((start, cur));
    }
    out
}

/// Split a shell command string into words, honoring `'...'`, `"..."`, and `\`.
/// Strips trailing `|| { ... }` or `;` error-counting suffixes when outside quotes.
/// `$` of any kind is refused: outside a wrapper there is nothing to put there.
pub fn split_shell_words(s: &str) -> Result<Vec<String>, String> {
    split_with(s, None)
}

/// The value of `$1` … `$9` (or `${1}`) at `chars`, which stand just after the `$`.
fn positional(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    args: Option<&[String]>,
) -> Result<String, String> {
    let Some(args) = args else {
        return Err("a $ outside a wrapper function".into());
    };
    let digit = |c: Option<char>| c.and_then(|c| c.to_digit(10)).filter(|n| *n >= 1);
    let n = match chars.peek().copied() {
        Some('{') => {
            chars.next();
            let n = digit(chars.next()).ok_or("only $1 to $9 are read in a wrapper")?;
            if chars.next() != Some('}') {
                return Err("only $1 to $9 are read in a wrapper".into());
            }
            n
        }
        c => {
            let n = digit(c).ok_or("only $1 to $9 are read in a wrapper")?;
            chars.next();
            n
        }
    };
    args.get(n as usize - 1)
        .cloned()
        .ok_or_else(|| format!("missing positional arg ${n}"))
}

/// The rest of a `$'...'` string (bash's ANSI-C quotes: multi-line anchors are written so); `chars`
/// stand just after its opening quote. An escape not listed here is refused, not guessed.
fn ansi_c(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Result<String, String> {
    let mut out = String::new();
    loop {
        match chars.next() {
            None => return Err("unclosed $' quote".into()),
            Some('\'') => return Ok(out),
            Some('\\') => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some(c @ ('\\' | '\'' | '"' | '?')) => out.push(c),
                _ => return Err("an escape in $'...' that is not read".into()),
            },
            Some(c) => out.push(c),
        }
    }
}

/// [`split_shell_words`], with `args` put in for `$1` … `$9` as bash does: in `"..."` as they
/// are, outside quotes cut into words at blanks (an empty one leaves no word), never in `'...'`.
fn split_with(s: &str, args: Option<&[String]>) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut has_token = false;
    let mut chars = s.chars().peekable();
    enum State {
        Plain,
        Single,
        Double,
    }
    let mut st = State::Plain;

    while let Some(c) = chars.next() {
        match st {
            State::Plain => match c {
                '#' if !has_token => break,
                ' ' | '\t' => {
                    if has_token {
                        words.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                }
                '\'' => {
                    st = State::Single;
                    has_token = true;
                }
                '"' => {
                    st = State::Double;
                    has_token = true;
                }
                '\\' => {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                        has_token = true;
                    } else {
                        return Err("dangling backslash".into());
                    }
                }
                '$' if chars.peek() == Some(&'\'') => {
                    chars.next();
                    cur.push_str(&ansi_c(&mut chars)?);
                    has_token = true;
                }
                '$' => {
                    for v in positional(&mut chars, args)?.chars() {
                        if v == ' ' || v == '\t' || v == '\n' {
                            if has_token {
                                words.push(std::mem::take(&mut cur));
                                has_token = false;
                            }
                        } else {
                            cur.push(v);
                            has_token = true;
                        }
                    }
                }
                '`' => return Err("a command substitution".into()),
                '|' if chars.peek() == Some(&'|') => {
                    if has_token {
                        words.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                    break;
                }
                ';' => {
                    if has_token {
                        words.push(std::mem::take(&mut cur));
                        has_token = false;
                    }
                    break;
                }
                _ => {
                    cur.push(c);
                    has_token = true;
                }
            },
            State::Single => {
                if c == '\'' {
                    st = State::Plain;
                } else {
                    cur.push(c);
                }
            }
            State::Double => match c {
                '"' => st = State::Plain,
                // bash: only before $ ` " \ does a backslash go away
                '\\' => match chars.next() {
                    Some(n @ ('$' | '`' | '"' | '\\')) => cur.push(n),
                    Some(n) => {
                        cur.push('\\');
                        cur.push(n);
                    }
                    None => return Err("dangling backslash in double quote".into()),
                },
                '$' => cur.push_str(&positional(&mut chars, args)?),
                '`' => return Err("a command substitution".into()),
                _ => cur.push(c),
            },
        }
    }
    match st {
        State::Plain => {}
        State::Single => return Err("unclosed single quote".into()),
        State::Double => return Err("unclosed double quote".into()),
    }
    if has_token {
        words.push(cur);
    }
    Ok(words)
}

/// The two ways the knife files go to the repo root (127 files, 18992 12-12). aib-knife runs every
/// knife from the root of its own copy, so the line says what is already so; a copy with no `.git`
/// (a `git archive` on the test machines) needs no git for it. Any other `cd` stays flagged.
const ROOT_CD: [&str; 2] = [
    r#"cd "$(git rev-parse --show-toplevel)""#,
    r#"cd "$(git rev-parse --show-toplevel)" || exit 2"#,
];

fn is_benign_boilerplate(line: &str) -> bool {
    let t = line.trim();
    t.is_empty()
        || ROOT_CD.contains(&t)
        || t.starts_with('#')
        || t.starts_with("set ")
        || t.starts_with("umask ")
        || t.starts_with("export ")
        || t.starts_with("if ")
        || t == "fi"
        || t.starts_with("fi ")
        || t.starts_with("fi;")
        || t.starts_with("echo ")
        || t.starts_with("printf ")
        || t.starts_with("exit ")
        || t == "}"
        || (t.contains('=') && !t.contains(' '))
}

fn parse_knife_py_tokens(tokens: &[String], name: String) -> Result<Knife, String> {
    let pos = tokens
        .iter()
        .position(|t| t == "scripts/knife.py")
        .ok_or_else(|| "missing scripts/knife.py".to_owned())?;
    let rest = &tokens[pos + 1..];
    let sep = rest
        .iter()
        .position(|t| t == "--")
        .ok_or_else(|| "missing `--` before command".to_owned())?;
    let before = &rest[..sep];
    let cmd = rest[sep + 1..].to_vec();
    if cmd.is_empty() || cmd.iter().any(|c| c.is_empty()) {
        return Err("empty command after `--`".into());
    }
    let mut positional = Vec::new();
    let mut expect_fail = None;
    let mut i = 0;
    while i < before.len() {
        if before[i] == "--expect-fail" {
            let val = before
                .get(i + 1)
                .ok_or_else(|| "missing value after --expect-fail".to_owned())?;
            expect_fail = Some(val.clone());
            i += 2;
        } else {
            positional.push(before[i].clone());
            i += 1;
        }
    }
    if positional.len() != 3 {
        return Err(format!(
            "expected 3 positional args (FILE OLD NEW), got {}",
            positional.len()
        ));
    }
    let expect_fail = expect_fail.ok_or_else(|| "missing --expect-fail".to_owned())?;
    if positional[0].is_empty() || positional[1].is_empty() || expect_fail.is_empty() {
        return Err("empty file, old, or expect_fail".into());
    }
    Ok(Knife {
        name,
        file: positional[0].clone(),
        old: positional[1].clone(),
        new: positional[2].clone(),
        expect_fail,
        cmd,
        timeout_s: DEFAULT_TIMEOUT_S,
    })
}

/// Parse a `knives-*.sh` script into [`ShItem`]s.
pub fn parse_sh(src: &str) -> Vec<ShItem> {
    let mut items = Vec::new();
    let mut wrappers: BTreeMap<String, Wrapper> = BTreeMap::new();
    let mut knife_idx = 0usize;

    for (lineno, line) in logical_lines(src) {
        let t = line.trim();
        if is_benign_boilerplate(t) {
            continue;
        }
        // Wrapper definition: `fn() { python3 -I scripts/knife.py ... ; }`
        if let Some((hdr, body)) = t.split_once("() {") {
            let fname = hdr.trim();
            if !fname.is_empty() && fname.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                let inner = body
                    .trim()
                    .trim_end_matches('}')
                    .trim()
                    .trim_end_matches(';')
                    .trim();
                // the words as they are written, $1..$9 left in (a check only: the arguments of
                // each call are put in when it is called)
                let marks: Vec<String> = (1..=9).map(|n| format!("${n}")).collect();
                match split_with(inner, Some(&marks)) {
                    Ok(tokens) if tokens.iter().any(|x| x == "scripts/knife.py") => {
                        wrappers.insert(
                            fname.to_owned(),
                            Wrapper {
                                body: inner.to_owned(),
                            },
                        );
                        continue;
                    }
                    Ok(_) => {
                        items.push(ShItem::Unparseable {
                            line: lineno,
                            raw: t.to_owned(),
                            why: "wrapper does not call scripts/knife.py".into(),
                        });
                        continue;
                    }
                    Err(why) => {
                        items.push(ShItem::Unparseable {
                            line: lineno,
                            raw: t.to_owned(),
                            why,
                        });
                        continue;
                    }
                }
            }
        }

        let words = match split_shell_words(t) {
            Ok(w) => w,
            Err(why) => {
                items.push(ShItem::Unparseable {
                    line: lineno,
                    raw: t.to_owned(),
                    why,
                });
                continue;
            }
        };
        if words.is_empty() {
            continue;
        }

        if let Some(w) = wrappers.get(&words[0]) {
            knife_idx += 1;
            let name = format!("k{knife_idx:03}@L{lineno}");
            match split_with(&w.body, Some(&words[1..]))
                .and_then(|toks| parse_knife_py_tokens(&toks, name))
            {
                Ok(k) => items.push(ShItem::Knife(k)),
                Err(why) => items.push(ShItem::Unparseable {
                    line: lineno,
                    raw: t.to_owned(),
                    why,
                }),
            }
        } else if words.iter().any(|x| x == "scripts/knife.py") {
            knife_idx += 1;
            let name = format!("k{knife_idx:03}@L{lineno}");
            match parse_knife_py_tokens(&words, name) {
                Ok(k) => items.push(ShItem::Knife(k)),
                Err(why) => items.push(ShItem::Unparseable {
                    line: lineno,
                    raw: t.to_owned(),
                    why,
                }),
            }
        } else {
            items.push(ShItem::NonKnifeAction {
                line: lineno,
                raw: t.to_owned(),
            });
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wrapper_and_backslash_continuation() {
        let sh = r#"#!/usr/bin/env bash
set -eo pipefail
lr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test linux_reaper "$4"; }
lr crates/aibd/src/platform/reaper.rs \
   '    let a = 1;' \
   '    let a = 2;' \
   my_test_name
"#;
        let items = parse_sh(sh);
        assert_eq!(items.len(), 1, "{items:?}");
        let ShItem::Knife(k) = &items[0] else {
            panic!("expected knife: {items:?}");
        };
        assert_eq!(k.file, "crates/aibd/src/platform/reaper.rs");
        assert_eq!(k.old, "    let a = 1;");
        assert_eq!(k.new, "    let a = 2;");
        assert_eq!(k.expect_fail, "my_test_name");
        assert_eq!(
            k.cmd,
            vec![
                "cargo",
                "test",
                "-p",
                "aibd",
                "--locked",
                "--test",
                "linux_reaper",
                "my_test_name"
            ]
        );
    }

    #[test]
    fn a_wrapper_takes_its_arguments_as_bash_does() {
        // $1 inside a word, $5 outside quotes cut into words, "$4" whole (knives-ez2-host-c2f0b.sh)
        let sh = r#"ez() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$2" "$3" --expect-fail "$4" \
  -- cargo test -p aibd --locked $5 "$4"; }
ez a.rs 'x $1 y' 'z' "a test" '--test page'
ez a.rs 'x' 'z' t ''
"#;
        let items = parse_sh(sh);
        let [ShItem::Knife(k), ShItem::Knife(e)] = items.as_slice() else {
            panic!("ez2_host wrapper: {items:?}");
        };
        assert_eq!(k.file, "crates/aibd/src/a.rs");
        // a value put in is not read again, and single quotes keep $ as it is
        assert_eq!(k.old, "x $1 y");
        assert_eq!(k.expect_fail, "a test");
        let want = [
            "cargo", "test", "-p", "aibd", "--locked", "--test", "page", "a test",
        ];
        assert_eq!(k.cmd, want, "split_unquoted");
        // an empty $5 outside quotes leaves no word
        assert_eq!(
            e.cmd,
            ["cargo", "test", "-p", "aibd", "--locked", "t"],
            "empty_unquoted"
        );
    }

    #[test]
    fn double_quotes_keep_a_backslash_bash_keeps() {
        // knives-custom-screen-page.sh CSP3: \w stays, \\\\ is two, \" and \$ lose theirs
        let w = split_shell_words(r#"k "/@[\w-]*\\\\/" "a \"b\" \$c""#);
        assert_eq!(
            w.as_deref(),
            Ok(&[
                "k".to_owned(),
                r#"/@[\w-]*\\/"#.to_owned(),
                r#"a "b" $c"#.to_owned()
            ][..])
        );
    }

    #[test]
    fn ansi_c_quotes_are_read_as_bash_reads_them() {
        let w = split_shell_words(r#"k $'a\n  b\tc' $'it\'s \\n \"x\" $1' $'' end"#);
        let want = ["k", "a\n  b\tc", "it's \\n \"x\" $1", "", "end"].map(str::to_owned);
        assert_eq!(w, Ok(want.to_vec()), "ansi_c_words");
        assert!(split_shell_words(r"k $'\x41'").is_err(), "unlisted_escape");
        assert!(split_shell_words(r"k $'open").is_err(), "unclosed");
        // inside double quotes $' is no quote: a $ that is not read
        assert!(split_shell_words(r#"k "$'a'""#).is_err(), "in_double");
    }

    #[test]
    fn a_dollar_or_a_backtick_that_is_not_read_is_flagged() {
        for (line, why) in [
            ("k $X", "dollar_var"),
            ("k \"$X\"", "dollar_var_quoted"),
            ("k `ls`", "backtick"),
            ("k \"$(ls)\"", "dollar_paren"),
        ] {
            assert!(split_shell_words(line).is_err(), "{why}");
        }
        // missing and unsupported arguments of a wrapper
        let two = ["a".to_owned(), "b".to_owned()];
        assert!(split_with("k $3", Some(&two)).is_err(), "missing_arg");
        assert!(split_with("k $@", Some(&two)).is_err(), "dollar_at");
        assert_eq!(
            split_with("k ${2}x", Some(&two)),
            Ok(vec!["k".to_owned(), "bx".to_owned()])
        );
    }

    #[test]
    fn the_line_to_the_repo_root_is_passed_over_and_other_cds_are_not() {
        for line in ROOT_CD {
            let items = parse_sh(&format!("set -eu\n{line}\n"));
            assert_eq!(items, Vec::new(), "root_cd {line}");
        }
        for other in [
            "cd crates/aibd",
            r#"cd "$(git rev-parse --show-cdup)""#,
            "cd /",
        ] {
            let items = parse_sh(&format!("{other}\n"));
            assert!(
                // flagged either way: a line that is no knife, or a $( that is not read
                matches!(
                    items.as_slice(),
                    [ShItem::NonKnifeAction { raw, .. } | ShItem::Unparseable { raw, .. }] if raw == other
                ),
                "other_cd {other}: {items:?}"
            );
        }
    }

    #[test]
    fn parses_escaped_single_quotes_and_flags_non_knife() {
        let sh = r#"
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" --expect-fail the_page_is_checked_without_a_browser -- cargo test -p aibd --test page_static; }
k 'hasAct('\''ez2'\'')' 'false'
cp foo bar
"#;
        let items = parse_sh(sh);
        assert_eq!(items.len(), 2, "{items:?}");
        assert!(
            matches!(&items[0], ShItem::Knife(k) if k.old == "hasAct('ez2')" && k.new == "false")
        );
        assert!(matches!(&items[1], ShItem::NonKnifeAction { raw, .. } if raw == "cp foo bar"));
    }
}
