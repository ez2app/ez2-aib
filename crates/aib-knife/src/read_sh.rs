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
    /// The file's control ([`CONTROL`]): a change that changes nothing leaves the tests green.
    Control {
        line: usize,
        cmd: Vec<String>,
    },
    NonKnifeAction {
        line: usize,
        raw: String,
    },
    /// The file leaves here on this system (`uname -s`): what follows is not run by bash either.
    EndsHere {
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

/// How a page knife file ends when one of its knives missed (36 files): the test alone, or with
/// what stands before and after the words it says. Nothing to run.
const MISS_ENDS: [(&str, &str, &str); 2] = [
    (
        r#"if [ -n "$KNIFE_MISS" ]; then"#,
        r#" echo ""#,
        r#"" >&2; exit 1; fi"#,
    ),
    (
        r#"[ -z "${KNIFE_MISS}" ]"#,
        r#" || { echo ""#,
        r#"" >&2; exit 1; }"#,
    ),
];

/// The whole line is one of [`MISS_ENDS`]; anything more on it is for the caller to flag.
fn miss_end(t: &str) -> bool {
    MISS_ENDS.iter().any(|(test, before, after)| {
        let Some(rest) = t.strip_prefix(test) else {
            return false;
        };
        rest.is_empty()
            || rest
                .strip_prefix(before)
                .and_then(|r| r.strip_suffix(after))
                .is_some_and(|said| !said.contains(['"', '`', '\\']) && !said.contains("$("))
    })
}

/// One plain command: no `;`, `&` or `|` outside quotes (what stands after one would be passed
/// over unread), but for `>&2`; nothing run inside it (`$(`, a backtick).
fn one_command(t: &str) -> bool {
    let (mut quote, mut before) = (None, ' ');
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some('\''), '\'') | (Some('"'), '"') => quote = None,
            (Some('\''), _) => {}
            (_, '`') => return false,
            (_, '$') if chars.peek() == Some(&'(') => return false,
            (_, '\\') => {
                chars.next();
            }
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, '#') if before.is_whitespace() => return true,
            (None, '&') if before == '>' => {}
            (None, ';' | '&' | '|') => return false,
            _ => {}
        }
        before = c;
    }
    quote.is_none()
}

/// How a knife file calls its control, word for word; anything else before `knife-control` (another
/// manifest, another program) is flagged as a line that is no knife.
const CONTROL: [&str; 8] = [
    "cargo",
    "run",
    "-q",
    "--locked",
    "-p",
    "aib-xtask",
    "--",
    "knife-control",
];

/// What `uname -s` says here.
fn uname() -> &'static str {
    match std::env::consts::OS {
        "linux" => "Linux",
        "macos" => "Darwin",
        other => other,
    }
}

/// `if [ "$(uname -s)" = X ]; then` read as (does it hold, what stands after `then`).
fn os_if<'a>(t: &'a str, os: &str) -> Option<(bool, &'a str)> {
    let rest = t.strip_prefix(r#"if [ "$(uname -s)" "#)?;
    let (cond, then) = rest.split_once(" ]; then")?;
    let holds = match cond.split_once(' ')? {
        ("=", x) if !x.contains(' ') => x == os,
        ("!=", x) if !x.contains(' ') => x != os,
        _ => return None,
    };
    Some((holds, then.trim()))
}

/// `case "$(uname -s)" in X | Y)`, its one arm closed by a line `;; esac` (knives-agypin-001c4.sh):
/// whether the arm is run. Only names told apart here: a pattern (`MINGW*`) is flagged.
fn os_case(t: &str, os: &str) -> Option<bool> {
    let arm = t
        .strip_prefix(r#"case "$(uname -s)" in "#)?
        .strip_suffix(')')?;
    let names: Vec<&str> = arm.split('|').map(str::trim).collect();
    let known = names.iter().all(|n| ["Darwin", "Linux"].contains(n));
    known.then(|| names.contains(&os))
}

/// Commands that run no knife, passed over when the line is one command ([`one_command`]).
/// An `export` is not one of them: what it sets would not reach the knives here.
const PASSED_OVER: [&str; 4] = ["set ", "echo ", "printf ", "exit "];

/// The umask every knife file sets, and `aib-knife` itself ([`aib_sys::run_group::umask_022`]);
/// another one is flagged.
const UMASK: &str = "umask 022";

/// Whether `t` starts with the shell word `w`.
fn first_word(t: &str, w: &str) -> bool {
    t.strip_prefix(w).is_some_and(|r| {
        !r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })
}

fn is_benign_boilerplate(line: &str) -> bool {
    let t = line.trim();
    t.is_empty()
        || ROOT_CD.contains(&t)
        || t.starts_with('#')
        || miss_end(t)
        || t.split('#').next().is_some_and(|c| c.trim_end() == UMASK)
        || t == "fi"
        || t == "}"
        || (one_command(t)
            && (PASSED_OVER.iter().any(|w| t.starts_with(w))
                || (t.contains('=') && !t.contains(' '))))
}

pub(crate) fn parse_knife_py_tokens(tokens: &[String], name: String) -> Result<Knife, String> {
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

/// The words of one knife.py call: a wrapper's body with the call's arguments put in, again while
/// the body itself calls a wrapper (knives-site-bind-args.sh: `a() { f "$1" file.rs "$2" "$3"; }`).
fn expand(
    wrappers: &BTreeMap<String, Wrapper>,
    mut words: Vec<String>,
) -> Result<Vec<String>, String> {
    for _ in 0..4 {
        let Some(w) = words.first().and_then(|f| wrappers.get(f)) else {
            return Ok(words);
        };
        words = split_with(&w.body, Some(&words[1..]))?;
    }
    Err("wrappers call each other more than 4 deep".into())
}

/// Parse a `knives-*.sh` script into [`ShItem`]s, as bash would run it on this system.
pub fn parse_sh(src: &str) -> Vec<ShItem> {
    parse_sh_on(src, uname())
}

fn parse_sh_on(src: &str, os: &str) -> Vec<ShItem> {
    let mut items = Vec::new();
    let mut wrappers: BTreeMap<String, Wrapper> = BTreeMap::new();
    let mut knife_idx = 0usize;
    // inside an `if` on uname: whether the lines now read are the ones bash runs
    let mut branch: Option<bool> = None;
    // it is the arm of a `case`, not an `if`
    let mut in_case = false;
    let mut last = (1, String::new());

    for (lineno, line) in logical_lines(src) {
        let t = line.trim();
        last = (lineno, t.to_owned());
        match (branch, t) {
            (Some(_), ";; esac") if in_case => {
                branch = None;
                in_case = false;
                continue;
            }
            (Some(_), "fi") if !in_case => {
                branch = None;
                continue;
            }
            (Some(runs), "else") if !in_case => {
                branch = Some(!runs);
                continue;
            }
            // another arm would be bash's and passed over here with the first
            (Some(_), _) if in_case && t.contains(";;") => {
                items.push(ShItem::Unparseable {
                    line: lineno,
                    raw: t.to_owned(),
                    why: "a case arm not closed by a line `;; esac`".into(),
                });
                continue;
            }
            // not guessed, said (afb95 12-12 L2): after an `elif` this reader does not know which
            // lines bash runs; a `fi` with more on its line ends the `if`, and the more is unread
            (Some(_), _) if first_word(t, "elif") || first_word(t, "fi") => {
                branch = first_word(t, "elif").then_some(false);
                in_case = false;
                items.push(ShItem::Unparseable {
                    line: lineno,
                    raw: t.to_owned(),
                    why: "an elif, or a fi that is not alone on its line".into(),
                });
                continue;
            }
            // an `if` inside is flagged below even where it is not run: its `fi` would end ours
            (Some(false), _) if !t.starts_with("if ") && !t.starts_with("case ") => continue,
            _ => {}
        }
        if let (None, Some(runs)) = (branch, os_case(t, os)) {
            (branch, in_case) = (Some(runs), true);
            continue;
        }
        match os_if(t, os) {
            Some((holds, "")) if branch.is_none() => {
                branch = Some(holds);
                continue;
            }
            Some((holds, then)) if then.starts_with("echo ") && then.ends_with("; exit 0; fi") => {
                if holds {
                    items.push(ShItem::EndsHere {
                        line: lineno,
                        raw: t.to_owned(),
                    });
                    return items;
                }
                continue;
            }
            _ => {}
        }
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
                    Ok(tokens)
                        if tokens.iter().any(|x| x == "scripts/knife.py")
                            || tokens.first().is_some_and(|f| wrappers.contains_key(f)) =>
                    {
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

        if wrappers.contains_key(&words[0]) {
            knife_idx += 1;
            let name = format!("k{knife_idx:03}@L{lineno}");
            match expand(&wrappers, words).and_then(|toks| parse_knife_py_tokens(&toks, name)) {
                Ok(k) => items.push(ShItem::Knife(k)),
                Err(why) => items.push(ShItem::Unparseable {
                    line: lineno,
                    raw: t.to_owned(),
                    why,
                }),
            }
        } else if words.len() > CONTROL.len() && words.iter().zip(CONTROL).all(|(w, c)| w == c) {
            // before the next branch: a control may mark a line of scripts/knife.py itself
            items.push(ShItem::Control {
                line: lineno,
                cmd: words,
            });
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
    if branch.is_some() {
        items.push(ShItem::Unparseable {
            line: last.0,
            raw: last.1,
            why: "the file ends inside an if".into(),
        });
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
    fn a_control_is_read_with_its_words_and_nothing_like_it_is() {
        let sh = "cargo run -q --locked -p aib-xtask -- knife-control --name X0 \\\n  \
                  --mark scripts/knife.py '# a  mark' --run 'test a::=3' -- cargo test\n";
        let items = parse_sh(sh);
        let [ShItem::Control { line: 1, cmd }] = items.as_slice() else {
            panic!("not_a_control {items:?}");
        };
        assert_eq!(cmd[8..12], ["--name", "X0", "--mark", "scripts/knife.py"]);
        assert_eq!(cmd[12], "# a  mark", "words");
        for other in [
            "cargo run -q --locked -p aib-xtask -- knife-anchors --name X0",
            "cargo run -q -p aib-xtask -- knife-control --name X0",
            "cargo run -q --locked -p aib-xtask -- knife-control",
            "cargo run -q --locked -p aib-xtask -- knife-control --name \"$N\"",
        ] {
            let items = parse_sh(other);
            assert!(
                matches!(
                    items.as_slice(),
                    [ShItem::NonKnifeAction { .. } | ShItem::Unparseable { .. }]
                ),
                "taken {other}: {items:?}"
            );
        }
    }

    /// The test names of the knives read, and how many lines were flagged.
    fn names_on(sh: &str, os: &str) -> (Vec<String>, usize) {
        let items = parse_sh_on(sh, os);
        let flagged = items.iter().filter(|i| {
            matches!(
                i,
                ShItem::Unparseable { .. } | ShItem::NonKnifeAction { .. }
            )
        });
        let flagged = flagged.count();
        let names = items.iter().filter_map(|i| match i {
            ShItem::Knife(k) => Some(k.expect_fail.clone()),
            _ => None,
        });
        (names.collect(), flagged)
    }

    const K: &str = r#"k() { python3 -I scripts/knife.py a.rs "$1" "$2" --expect-fail "$3" -- cargo test "$3"; }"#;

    #[test]
    fn a_file_that_leaves_on_this_system_is_read_up_to_there() {
        // knives-orphans-6770f.sh
        let sh = format!(
            "{K}\nk a b first\nif [ \"$(uname -s)\" != Linux ]; then echo \"SKIP: x\"; exit 0; fi\nk a b second\n"
        );
        let want = |n: &[&str]| (n.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), 0);
        assert_eq!(
            names_on(&sh, "Linux"),
            want(&["first", "second"]),
            "goes_on"
        );
        assert_eq!(names_on(&sh, "Darwin"), want(&["first"]), "leaves");
        assert!(
            matches!(
                parse_sh_on(&sh, "Darwin").last(),
                Some(ShItem::EndsHere { line: 3, .. })
            ),
            "says_where_it_left"
        );
    }

    #[test]
    fn an_if_on_the_system_reads_the_branch_bash_runs() {
        // knives-any-file.sh AF4
        let sh = format!(
            "{K}\nif [ \"$(uname -s)\" = Darwin ]; then\n  k a b mac\nelse\n  k a b other\nfi\nk a b after\n"
        );
        let want = |n: &[&str]| (n.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), 0);
        assert_eq!(
            names_on(&sh, "Darwin"),
            want(&["mac", "after"]),
            "on_darwin"
        );
        assert_eq!(
            names_on(&sh, "Linux"),
            want(&["other", "after"]),
            "on_linux"
        );
    }

    #[test]
    fn a_case_on_the_system_reads_its_arm_where_bash_runs_it() {
        // knives-agypin-001c4.sh, knives-turntools-001c4.sh
        let arm = |names: &str, end: &str| {
            format!("{K}\ncase \"$(uname -s)\" in {names})\nk a b in\n{end}\nk a b after\n")
        };
        let want = |n: &[&str]| (n.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(), 0);
        for (names, os, read) in [
            ("Darwin | Linux", "Linux", &["in", "after"][..]),
            ("Darwin | Linux", "Darwin", &["in", "after"]),
            ("Darwin | Linux", "windows", &["after"]),
            ("Darwin", "Linux", &["after"]),
        ] {
            assert_eq!(
                names_on(&arm(names, ";; esac"), os),
                want(read),
                "{names} {os}"
            );
        }
        // a pattern, an arm not closed that way, another case inside: said, not guessed
        for sh in [
            arm("MINGW*", ";; esac"),
            arm("Darwin", "fi"),
            arm("Darwin", ";;\nLinux)\nk a b l\n;; esac"),
            arm("Darwin", "case x in y)\n;; esac\n;; esac"),
        ] {
            for os in ["Linux", "Darwin"] {
                assert_ne!(names_on(&sh, os).1, 0, "not_flagged {os} {sh}");
            }
        }
    }

    #[test]
    fn an_if_that_is_not_read_is_flagged() {
        // knives-presence.sh, knives-09-wake.sh: what decides them is not in the file
        for head in ["if ! no_se x; then", "if [ \"$e0\" -ne 1 ]; then"] {
            let (_, flagged) = names_on(&format!("{K}\n{head}\n  k a b t\nfi\n"), "Linux");
            assert_eq!(flagged, 1, "other_if {head}");
        }
        // one inside a branch, run or not, would take our `fi`
        for os in ["Linux", "Darwin"] {
            let sh = format!("{K}\nif [ \"$(uname -s)\" = Darwin ]; then\nif x; then\nfi\nfi\n");
            assert_eq!(names_on(&sh, os).1, 1, "if_in_if {os}");
        }
        // the two ends of the page files are no such if
        let ends = "if [ -n \"$KNIFE_MISS\" ]; then echo \"x: ${#KNIFE_MISS}\" >&2; exit 1; fi\n[ -z \"${KNIFE_MISS}\" ]\n[ -z \"${KNIFE_MISS}\" ] || { echo \"x\" >&2; exit 1; }\n";
        assert_eq!(names_on(ends, "Linux"), (Vec::new(), 0), "miss_ends");
    }

    /// afb95 12-12 L2: an `elif`, a `fi` with more on its line, a file that ends inside an `if`.
    #[test]
    fn an_if_not_closed_plainly_is_flagged() {
        let k = |t: &str| {
            format!("python3 -I scripts/knife.py a.rs x y --expect-fail {t} -- cargo test\n")
        };
        let head = "if [ \"$(uname -s)\" = Linux ]; then\n";
        for (sh, read, why) in [
            (
                format!("{head}{}elif true; then\n{}fi\n{}", k("a"), k("b"), k("c")),
                vec!["c"],
                "elif",
            ),
            (
                format!("{head}{}fi; true\n{}", k("a"), k("c")),
                vec!["c"],
                "fi_and_more",
            ),
            (
                format!("{head}{}fi # done\n{}", k("a"), k("c")),
                vec!["c"],
                "fi_and_words",
            ),
            (format!("{head}{}", k("a")), vec![], "never_closed"),
        ] {
            let (names, flagged) = names_on(&sh, "Darwin");
            assert_eq!(
                (names, flagged),
                (read.iter().map(|s| (*s).to_owned()).collect(), 1),
                "{why}"
            );
        }
    }

    /// aeb5c 12-12 L4: what this program does not do itself is said, not passed over.
    #[test]
    fn another_umask_and_an_export_are_flagged() {
        for line in ["umask 077", "umask 022 && true", "export A=1", "export A"] {
            assert_eq!(parse_sh(line).len(), 1, "passed_over {line}");
        }
    }

    /// afb95 12-12 L3: nothing else on a line that is passed over.
    #[test]
    fn a_line_passed_over_holds_one_command() {
        let knife = "python3 -I scripts/knife.py a.rs x y --expect-fail t -- cargo test";
        for ok in [
            r#"if [ -n "$KNIFE_MISS" ]; then echo "page: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi"#,
            r#"[ -z "${KNIFE_MISS}" ]"#,
            r#"[ -z "${KNIFE_MISS}" ] || { echo "light: ${#KNIFE_MISS} missed" >&2; exit 1; }"#,
            "echo 'a; b | c' \"d & $e\" >&2 # and; more",
            "exit 0",
            "X=1",
            "umask 022  # S88: as GitHub's",
        ] {
            assert_eq!(parse_sh(ok), Vec::new(), "flagged {ok}");
        }
        for (head, tail) in [
            (r#"[ -z "${KNIFE_MISS}" ] && "#, ""),
            (r#"if [ -n "$KNIFE_MISS" ]; then "#, "; fi"),
            (
                r#"if [ -n "$KNIFE_MISS" ]; then echo "x"; "#,
                r#"; echo "" >&2; exit 1; fi"#,
            ),
            ("set -e; ", ""),
            ("umask 022; ", ""),
            ("echo a && ", ""),
            ("echo \"$(", ")\""),
            ("exit 0 || ", ""),
        ] {
            let line = format!("{head}{knife}{tail}");
            // flagged, or read as the knife it is: only not passed over
            let items = parse_sh(&line);
            assert!(
                matches!(
                    items.as_slice(),
                    [
                        ShItem::Unparseable { .. }
                            | ShItem::NonKnifeAction { .. }
                            | ShItem::Knife(_)
                    ]
                ),
                "passed_over {line}: {items:?}"
            );
        }
    }

    #[test]
    fn a_wrapper_may_call_a_wrapper() {
        // knives-site-bind-args.sh
        let sh = "f() { python3 -I scripts/knife.py \"src/$2\" \"$3\" \"$4\" --expect-fail \"$1\" -- cargo test \"$1\"; }\na() { f \"$1\" a.rs \"$2\" \"$3\"; }\na t \"x y\" '$1 y'\nl() { l \"$1\"; }\n";
        let items = parse_sh_on(sh, "Linux");
        let Some(ShItem::Knife(k)) = items.first() else {
            panic!("nested wrapper: {items:?}");
        };
        assert_eq!(
            (k.file.as_str(), k.new.as_str()),
            ("src/a.rs", "$1 y"),
            "nested_args"
        );
        // one that calls itself is not known when it is read: flagged, no endless loop
        assert!(
            matches!(items.last(), Some(ShItem::Unparseable { line: 4, .. })),
            "self_call"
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
