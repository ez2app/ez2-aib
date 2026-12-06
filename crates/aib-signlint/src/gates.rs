// SPDX-License-Identifier: Apache-2.0
//! Which hosts run the root login gate, read from this Mac's own `~/.ez2-aib/hosts.json`
//! (ebab8 22:36 A: no host word in the public code). The repo only knows the shape:
//!
//! - a server entry of `hosts.json` (`"servers"`, a list or a map of entries) with
//!   `"login_gate": "<word>"` runs the gate; `<word>` is what tickets carry (the gate's
//!   `login-gate.host` file holds the same word) and must be 1–16 lower-case letters or digits;
//! - the names that reach it in a sheet (`HOST=` values, `consent ssh <host>`, the words after a
//!   plain `ssh`) are that entry's `ssh` value and the word itself, compared case-insensitively;
//! - anything unreadable or malformed reads as no gate host at all: aibd then issues no ticket
//!   (the sheet runs as before in the log period).
//!
//! Only aibd reads it (which sheets get a ticket, the word on it). signlint T1 does not: a sheet
//! that uses the capability line may not make any plain `ssh` (c2f0b (a) on c11).
//!
//! **Not a guard** (c2f0b N1, f163c N): `hosts.json` is this account's own file, any program of the
//! account can change it. It only tells consent which sheets to ask a ticket for. What holds is the
//! host's gate (the ticket's host word and host key) and consent (the finger window shows the
//! target; the sheet never holds the ticket).
//!
//! Parsing only here; [`GateBook::from_home`] is the one read of the file.

use std::path::Path;

/// One gate host: the word on tickets and the names a sheet may use for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    pub word: String,
    /// lower case, the word first
    pub names: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateBook {
    pub gates: Vec<Gate>,
}

/// The word rule of the gate's host file (and of the ticket's `hosts=`).
pub fn word_ok(w: &str) -> bool {
    (1..=16).contains(&w.len())
        && w.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

fn name_ok(n: &str) -> bool {
    (1..=64).contains(&n.len())
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

impl GateBook {
    /// From the text of a `hosts.json`; anything malformed is an empty book.
    pub fn parse(text: &str) -> Self {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
            return Self::default();
        };
        let entries: Vec<&serde_json::Value> = match v.get("servers") {
            Some(serde_json::Value::Array(a)) => a.iter().collect(),
            Some(serde_json::Value::Object(m)) => m.values().collect(),
            _ => return Self::default(),
        };
        let mut gates: Vec<Gate> = Vec::new();
        for e in entries {
            let Some(word) = e.get("login_gate").and_then(|w| w.as_str()) else {
                continue;
            };
            if !word_ok(word) || gates.iter().any(|g| g.word == word) {
                return Self::default(); // a bad or repeated word: trust none of it
            }
            let mut names = vec![word.to_owned()];
            if let Some(s) = e.get("ssh").and_then(|s| s.as_str()) {
                let s = s.to_ascii_lowercase();
                if !name_ok(&s) {
                    return Self::default();
                }
                if !names.contains(&s) {
                    names.push(s);
                }
            }
            gates.push(Gate {
                word: word.to_owned(),
                names,
            });
        }
        // one name, one gate
        let mut seen = std::collections::BTreeSet::new();
        if !gates
            .iter()
            .flat_map(|g| g.names.iter())
            .all(|n| seen.insert(n.clone()))
        {
            return Self::default();
        }
        Self { gates }
    }

    /// `<home>/.ez2-aib/hosts.json`; missing or unreadable is an empty book.
    pub fn from_home(home: &Path) -> Self {
        std::fs::read_to_string(home.join(".ez2-aib/hosts.json"))
            .map(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    /// The gate word a sheet's host name stands for (case-insensitive), if it is a gate host.
    pub fn word_of(&self, name: &str) -> Option<&str> {
        let n = name.to_ascii_lowercase();
        self.gates
            .iter()
            .find(|g| g.names.contains(&n))
            .map(|g| g.word.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.gates.is_empty()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const BOOK: &str = r#"{"servers": [
        {"name": "A", "ssh": "gate-a-ts", "login_gate": "gatea"},
        {"name": "B", "ssh": "plain-b-ts"},
        {"name": "R", "ssh": "gate-a-rescue"}
    ]}"#;

    #[test]
    fn a_gate_host_is_named_by_its_ssh_and_its_word() {
        let b = GateBook::parse(BOOK);
        assert_eq!(b.word_of("gate-a-ts"), Some("gatea"));
        assert_eq!(b.word_of("GATE-A-TS"), Some("gatea"), "reason: case");
        assert_eq!(b.word_of("gatea"), Some("gatea"));
        assert_eq!(b.word_of("plain-b-ts"), None, "reason: no_login_gate_field");
        assert_eq!(
            b.word_of("gate-a-rescue"),
            None,
            "reason: rescue_is_its_own_entry"
        );
        assert_eq!(b.word_of("gate-a-tss"), None, "reason: whole_name_only");
    }

    #[test]
    fn a_map_of_servers_reads_the_same() {
        let b =
            GateBook::parse(r#"{"servers": {"a": {"ssh": "gate-a-ts", "login_gate": "gatea"}}}"#);
        assert_eq!(b.word_of("gate-a-ts"), Some("gatea"));
    }

    #[test]
    fn anything_malformed_is_no_gate_host_at_all() {
        for bad in [
            "",
            "not json",
            r#"{"hosts": []}"#,
            r#"{"servers": [{"ssh": "x", "login_gate": "Gate-A"}]}"#,
            r#"{"servers": [{"ssh": "x", "login_gate": "gatea"}, {"ssh": "y", "login_gate": "gatea"}]}"#,
            r#"{"servers": [{"ssh": "x y", "login_gate": "gatea"}]}"#,
            r#"{"servers": [{"ssh": "gateb", "login_gate": "gatea"}, {"ssh": "z", "login_gate": "gateb"}]}"#,
        ] {
            assert!(GateBook::parse(bad).is_empty(), "reason: {bad:?}");
        }
        assert!(GateBook::from_home(Path::new("/nonexistent")).is_empty());
    }
}
