// SPDX-License-Identifier: Apache-2.0
//! T1 (PLAN-ticket-cap-line-08de5-1206 乙′, c9): on a sheet that uses the capability line (a
//! `# gate-ssh:` line, or a `"$AIBD" consent ssh` declaration), the ticket never reaches the
//! sheet, so what is left to check is the sheet's shape:
//! - the ticket's name and the line's fd name do not appear at all (`EZ2_RUN_TICKET`,
//!   `EZ2_CONSENT_CAP_FD`): nothing in the sheet has any business with them;
//! - a gate host is reached only through `"$AIBD" consent ssh`: a plain `ssh` to a name of a gate
//!   host is T1. Which hosts run the gate is this Mac's `hosts.json` ([`crate::gates`]); when
//!   none could be read, every plain `ssh` in such a sheet is T1 (fail-closed);
//! - no `<<-` heredoc (ebab8 17:32: consent reads a declaration's heredoc as bash would without
//!   tab rules; the sheets do not use them).
//!
//! The real guard is consent (the sheet never holds the ticket, and every request must be one of
//! its declarations); T1 tells the author early. Not ackable. A sheet that does not use the line
//! (S1, any other host) is not under T1.

use crate::gates::GateBook;
use crate::{Finding, State};

const NAMES: [&str; 2] = ["EZ2_RUN_TICKET", "EZ2_CONSENT_CAP_FD"];
/// The sheet header that pins where the capability line's ssh goes.
pub const SSH_LINE: &str = "# gate-ssh:";

fn t1(line: usize, msg: &str) -> Finding {
    Finding {
        rule: "T1",
        line,
        state: State::Yes,
        msg: msg.to_owned(),
    }
}

/// Does the sheet use the capability line?
pub fn uses_line(text: &str) -> bool {
    text.lines().any(|l| {
        let t = l.trim_start();
        t.starts_with(SSH_LINE) || t.starts_with("\"$AIBD\" consent ssh ")
    })
}

pub fn lint(text: &str, book: &GateBook, out: &mut Vec<Finding>) {
    if !uses_line(text) {
        return;
    }
    for (i, l) in text.lines().enumerate() {
        let n = i + 1;
        let t = l.trim_start();
        if t.starts_with('#') {
            continue;
        }
        if NAMES.iter().any(|w| l.contains(w)) {
            out.push(t1(
                n,
                "用能力線的單裡不准出現 EZ2_RUN_TICKET / EZ2_CONSENT_CAP_FD",
            ));
        }
        if l.contains("<<-") {
            out.push(t1(n, "用能力線的單不准用 <<- heredoc"));
        }
        let words: Vec<&str> = l
            .split(|c: char| c.is_whitespace() || c == ';' || c == '|' || c == '&' || c == '(')
            .map(|w| w.trim_matches(['"', '\'']))
            .collect();
        let ssh_at = words
            .iter()
            .position(|w| *w == "ssh" || *w == "/usr/bin/ssh");
        if let Some(k) = ssh_at {
            let consent = k > 0 && words[k - 1] == "consent";
            // `user@host` names the host after the @
            let to_gate = words[k + 1..]
                .iter()
                .any(|w| book.word_of(w.rsplit('@').next().unwrap_or(w)).is_some());
            if !consent && book.is_empty() {
                out.push(t1(
                    n,
                    "讀不到有登入閘的主機清單(hosts.json):用能力線的單不准直接 ssh",
                ));
            } else if !consent && to_gate {
                out.push(t1(
                    n,
                    "連有登入閘的主機只准 \"$AIBD\" consent ssh,不准直接 ssh",
                ));
            }
        }
    }
}
