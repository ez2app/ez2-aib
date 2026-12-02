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
    tokens: Vec<String>,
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
pub fn split_shell_words(s: &str) -> Result<Vec<String>, String> {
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
                '\\' => {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    } else {
                        return Err("dangling backslash in double quote".into());
                    }
                }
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

fn is_benign_boilerplate(line: &str) -> bool {
    let t = line.trim();
    t.is_empty()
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

fn expand_wrapper(wrapper: &Wrapper, args: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::with_capacity(wrapper.tokens.len());
    for t in &wrapper.tokens {
        if let Some(rest) = t.strip_prefix('$') {
            if let Ok(idx) = rest.parse::<usize>() {
                if idx >= 1 && idx <= args.len() {
                    out.push(args[idx - 1].clone());
                    continue;
                }
                return Err(format!("missing positional arg ${idx}"));
            }
        }
        out.push(t.clone());
    }
    Ok(out)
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
                match split_shell_words(inner) {
                    Ok(tokens) if tokens.iter().any(|x| x == "scripts/knife.py") => {
                        wrappers.insert(fname.to_owned(), Wrapper { tokens });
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
            match expand_wrapper(w, &words[1..]).and_then(|toks| parse_knife_py_tokens(&toks, name))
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
