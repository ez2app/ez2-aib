// SPDX-License-Identifier: Apache-2.0
//! C1 (afb95 DESIGN-screen-perm-seat-inherit-fix r0 §4, SI5): every `codesign` that signs
//! (`-s` / `--sign`) passes the hardened runtime (`--options runtime`, `-o runtime`,
//! `--options=…runtime…`) and no `--entitlements`. Without the runtime, a program of the same
//! user can load its own code into `aib-capture` (`DYLD_INSERT_LIBRARIES`) and borrow its Screen
//! Recording tick; an entitlement could undo the runtime. Not ackable.
//!
//! Read line by line (a line ending in `\` goes on with the next); a `#` line is a comment. A
//! `codesign` word (or one ending in `/codesign`) starts a command that runs to `;`, `|`, `&&`,
//! `||` or the end of the line.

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

fn is_codesign(w: &str) -> bool {
    let w = bare(w);
    w == "codesign" || w.ends_with("/codesign")
}

fn is_end(w: &str) -> bool {
    matches!(w, ";" | "|" | "&&" | "||" | "&") || w.ends_with(';')
}

fn has_runtime(v: &str) -> bool {
    bare(v).split(',').any(|o| o == "runtime")
}

/// One `codesign` command's words (after the program): what C1 says about it, if anything.
fn judge(words: &[&str]) -> Option<&'static str> {
    let signs = words.iter().any(|w| {
        let w = bare(w);
        w == "-s" || w == "--sign" || w.starts_with("--sign=")
    });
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
            if is_codesign(words[k]) {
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
