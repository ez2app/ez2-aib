// SPDX-License-Identifier: Apache-2.0
//! C1 (afb95 DESIGN-screen-perm-seat-inherit-fix r0 §4, SI5): every `codesign` that signs
//! (`-s` / `--sign`) passes the hardened runtime (`--options runtime`, `-o runtime`,
//! `--options=…runtime…`) and no `--entitlements`. Without the runtime, a program of the same
//! user can load its own code into `aib-capture` (`DYLD_INSERT_LIBRARIES`) and borrow its Screen
//! Recording tick; an entitlement could undo the runtime. Not ackable.
//!
//! Read line by line (a line ending in `\` goes on with the next); a `#` line is a comment. A
//! `codesign` word (or one ending in `/codesign`), or a variable the file sets to one (`CS=/usr/bin/
//! codesign` ⇒ `$CS`, `"${CS}"`: afb95 REVIEW 2d691dcd3b L1), starts a command that runs to `;`,
//! `|`, `&&`, `||` or the end of the line. Signing is `-s`, `--sign`, `--sign=…`, or a run of
//! short options with an `s` in it (`-fs`; `-dv` is not: L2).

use crate::{Finding, State};

fn c1(line: usize, msg: &str) -> Finding {
    Finding {
        rule: "C1",
        line,
        state: State::Yes,
        msg: msg.to_owned(),
    }
}

fn bare(w: &str) -> &str {
    w.trim_matches(|c| c == '"' || c == '\'')
}

fn names_codesign(w: &str) -> bool {
    let w = bare(w);
    w == "codesign" || w.ends_with("/codesign")
}

/// The variables the file sets to codesign (`NAME=…codesign`, `readonly` / `local` / `export`
/// in front too).
fn codesign_vars(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for l in text.lines() {
        for w in l.split_whitespace() {
            let Some((name, value)) = w.split_once('=') else {
                continue;
            };
            let ok_name = !name.is_empty()
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                && !name.starts_with(|c: char| c.is_ascii_digit());
            if ok_name && names_codesign(value) {
                out.push(name.to_owned());
            }
        }
    }
    out
}

fn is_codesign(w: &str, vars: &[String]) -> bool {
    if names_codesign(w) {
        return true;
    }
    let w = bare(w);
    let Some(v) = w.strip_prefix('$') else {
        return false;
    };
    let v = v
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .unwrap_or(v);
    vars.iter().any(|n| n == v)
}

/// `-s`, or a run of short options holding an `s` (`-fs`); never a long option.
fn is_sign_option(w: &str) -> bool {
    let w = bare(w);
    if w == "--sign" || w.starts_with("--sign=") {
        return true;
    }
    w.strip_prefix('-').is_some_and(|run| {
        !run.is_empty()
            && !run.starts_with('-')
            && run.chars().all(|c| c.is_ascii_alphabetic())
            && run.contains('s')
    })
}

fn is_end(w: &str) -> bool {
    matches!(w, ";" | "|" | "&&" | "||" | "&") || w.ends_with(';')
}

fn has_runtime(v: &str) -> bool {
    bare(v).split(',').any(|o| o == "runtime")
}

/// One `codesign` command's words (after the program): what C1 says about it, if anything.
fn judge(words: &[&str]) -> Option<&'static str> {
    let signs = words.iter().any(|w| is_sign_option(w));
    if !signs {
        return None;
    }
    if words.iter().any(|w| bare(w).starts_with("--entitlements")) {
        return Some("codesign 簽章帶了 --entitlements:aibd / aib-capture 一筆 entitlement 都不給");
    }
    let mut runtime = false;
    for (i, w) in words.iter().enumerate() {
        let w = bare(w);
        if let Some(v) = w.strip_prefix("--options=") {
            runtime |= has_runtime(v);
        } else if w == "--options" || w == "-o" {
            runtime |= words.get(i + 1).is_some_and(|v| has_runtime(v));
        }
    }
    (!runtime).then_some("codesign 簽章沒帶 --options runtime(hardened runtime)")
}

pub fn lint(text: &str, out: &mut Vec<Finding>) {
    let vars = codesign_vars(text);
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let first = i + 1;
        let mut logical = String::new();
        loop {
            let l = lines[i];
            i += 1;
            match l.strip_suffix('\\') {
                Some(head) if i < lines.len() => {
                    logical.push_str(head);
                    logical.push(' ');
                }
                _ => {
                    logical.push_str(l);
                    break;
                }
            }
        }
        if logical.trim_start().starts_with('#') {
            continue;
        }
        let words: Vec<&str> = logical.split_whitespace().collect();
        let mut k = 0;
        while k < words.len() {
            if is_codesign(words[k], &vars) {
                let end = words[k + 1..]
                    .iter()
                    .position(|w| is_end(w))
                    .map_or(words.len(), |p| k + 1 + p);
                if let Some(why) = judge(&words[k + 1..end]) {
                    out.push(c1(first, why));
                }
                k = end;
            }
            k += 1;
        }
    }
}
