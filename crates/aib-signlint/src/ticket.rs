// SPDX-License-Identifier: Apache-2.0
//! T1 (PLAN-ticket-cap-line-08de5-1206 乙′, c9): on a sheet that uses the capability line (a
//! `# eu02-ssh:` line, or a `"$AIBD" consent ssh` declaration), the ticket never reaches the
//! sheet, so what is left to check is the sheet's shape:
//! - the ticket's name and the line's fd name do not appear at all (`EZ2_RUN_TICKET`,
//!   `EZ2_CONSENT_CAP_FD`): nothing in the sheet has any business with them;
//! - EU02 is reached only through `"$AIBD" consent ssh`: an `ssh` to an `eu02…` host is T1;
//! - no `<<-` heredoc (ebab8 17:32: consent reads a declaration's heredoc as bash would without
//!   tab rules; the sheets do not use them).
//!
//! The real guard is consent (the sheet never holds the ticket, and every request must be one of
//! its declarations); T1 tells the author early. Not ackable. A sheet that does not use the line
//! (S1, any other host) is not under T1.

use crate::{Finding, State};

const NAMES: [&str; 2] = ["EZ2_RUN_TICKET", "EZ2_CONSENT_CAP_FD"];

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
        t.starts_with("# eu02-ssh:") || t.starts_with("\"$AIBD\" consent ssh ")
    })
}

pub fn lint(text: &str, out: &mut Vec<Finding>) {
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
            if !consent && words[k + 1..].iter().any(|w| w.starts_with("eu02")) {
                out.push(t1(n, "連 EU02 只准 \"$AIBD\" consent ssh,不准直接 ssh"));
            }
        }
    }
}
