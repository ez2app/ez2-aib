//! AI Dev Flow: the rules a ticket names (`rules`, `R` and a number), given to the seat that has
//! to name them. The form refuses a ticket with none, and the text they are of is a file of
//! AIB's own project no seat of another one can read, so a writer made a number up.
//!
//! - `rules` of `dev_flow_task_read` ([`rules_json`]): `list`, each number with a line of what it
//!   asks; `need`, those the cell asks for at least. Before a claim, all there is to pick from;
//!   after it, those the claim names and those a review of the work may be held to.
//! - A project of the person's own is given the rules that hold for any work ([`Of::Any`]); one
//!   whose rulebook checks rules by number (2.1.5 「AIB 開發」) is AIB's own work and has them all.
//! - It only tells. What a claim and a review must name, and what is refused, is as it was
//!   ([`crate::dev_flow_tickets`], `dev_flow_steps`): a number is not checked against this list.
//!
//! The lines are short words for the repository's DEV-RULES, which stay the rule; a test holds each
//! number to be one of them.

use aib_core::graph::{words_of, RULES_ALL, RULES_CHECKED, RULES_LEAST};
use aib_store::flow::Cell;
use serde_json::{json, Value};

/// Whose work a rule is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    /// Any work.
    Any,
    /// AIB's own.
    Aib,
}

use Of::{Aib, Any};

/// Each rule a ticket may name, whose it is, and what it asks in a line.
const RULES: [(&str, Of, &str); 32] = [
    ("R1", Aib, "Rust only: no Python file is added or changed; web pages are not affected."),
    ("R2", Aib, "No home-made waiting: a timer goes through the registry with a name and an end; a page does not poll."),
    ("R3", Aib, "aibd starts only the programs on its list."),
    ("R4", Aib, "main changes only through a pull request; no force push, no branch deleted."),
    ("R8", Any, "Who wrote a change does not review it."),
    ("R9", Aib, "2.0 and 1.x never write each other's data."),
    ("R10", Aib, "One write path into the database."),
    ("R11", Aib, "Commands carry an idempotency key; a credential never goes in a URL."),
    ("R12", Aib, "Stop only your own processes, and only when it is sure which they are."),
    ("R13", Aib, "Idle costs almost nothing: events, not polling."),
    ("R14", Aib, "The public API only grows; a page survives a value it does not know."),
    ("R15", Aib, "In the browser: redraw only on change, do less when the tab is hidden."),
    ("R16", Aib, "It runs on macOS and Windows and stays Linux-compatible."),
    ("R17", Any, "A change that touches sign-in, permissions or personal data is said to be so, for a security review."),
    ("R18", Any, "What protects something has a test, and the test turns red when it is broken."),
    ("R19", Any, "Verified means opened or run for real, the way a person would; what was not is said."),
    ("R20", Any, "A workaround is not a fix: the cause is fixed."),
    ("R21", Any, "A hand-in ends with what was run, what was only read, and what differs between systems."),
    ("R22", Aib, "Every word a person sees is there in English, Traditional Chinese, Japanese and Korean."),
    ("R23", Any, "What a person sees has everyday names, no internal codes or program names."),
    ("R24", Aib, "A guard is the person's own confirmation, a signature or an OS permission; a flag or a file is none."),
    ("R25", Any, "When something cannot be read or is not sure, refuse and say so; never guess and go on."),
    ("R26", Aib, "A looser check is held in both directions."),
    ("R27", Any, "Tests never touch real hosts, accounts or data."),
    ("R28", Any, "Keys, passwords, host names and addresses never go into the files or the logs."),
    ("R29", Aib, "The local API answers on 127.0.0.1 only; a body with an unknown key is refused."),
    ("R30", Any, "What comes from outside is not trusted: it is checked, and never run or put in a page as it is."),
    ("R31", Aib, "A pull request from a fork never runs on our own machines."),
    ("R32", Any, "Personal data stays on the person's computer: not in logs, not sent out."),
    ("R33", Aib, "A running service or a host is changed only by a script the person runs."),
    ("R34", Aib, "git never runs with more rights than the AI that can write the folder."),
    ("R43", Aib, "A design says what it costs in energy."),
];

const PICK_SAYS: &str = "name in the claim's rules those this work touches (at least need); \
                         the numbers are the ones in list";
const HELD_SAYS: &str = "what the numbers of the claim ask, and those a review may be held to";

/// Whether `cells` check rules by their numbers: AIB's own development.
fn by_number(cells: &[Cell]) -> bool {
    let has = |c: &Cell, k: &str| !words_of(&c.settings, k).is_empty();
    let keys = [RULES_LEAST, RULES_ALL, RULES_CHECKED];
    cells.iter().any(|c| keys.iter().any(|k| has(c, k)))
}

/// `rules` of a task's read: of the rulebook's `cells`, and `claimed`, the numbers its latest
/// claim names (none: there is no claim yet).
pub(crate) fn rules_json(cells: &[Cell], claimed: Option<&[String]>) -> Value {
    let aib = by_number(cells);
    let of_claim = cells.iter().filter(|c| c.kind == "claim");
    let mut need: Vec<&str> = Vec::new();
    for r in of_claim.flat_map(|c| words_of(&c.settings, RULES_LEAST)) {
        if !need.contains(&r.as_str()) {
            need.push(r);
        }
    }
    let held = |r: &str| {
        let page = aib && crate::dev_flow_tickets::PAGE_RULES.contains(&r);
        page || need.contains(&r)
    };
    let given = |(r, of, _): &&(&str, Of, &str)| match claimed {
        None => aib || *of == Any,
        Some(named) => named.iter().any(|n| n.trim() == *r) || held(r),
    };
    let list: Vec<Value> = RULES
        .iter()
        .filter(given)
        .map(|(r, _, says)| json!({ "rule": r, "says": says }))
        .collect();
    let says = if claimed.is_none() {
        PICK_SAYS
    } else {
        HELD_SAYS
    };
    json!({ "says": says, "need": need, "list": list })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_store::flow::{builtin_cells, BUILTIN_GENERAL};

    fn numbers(v: &Value) -> Vec<&str> {
        let list = v["list"].as_array().expect("reason: no_list");
        list.iter().filter_map(|r| r["rule"].as_str()).collect()
    }

    // RUL1 every number given is one a ticket takes and one of the rules there are, once, and
    // each of those AIB itself holds a ticket to has its line
    #[test]
    fn every_number_is_a_rule_there_is() {
        // the DEV-RULES are R1 to this one and their numbers do not move; not read here: a change of
        // docs alone runs no Rust test (xtask's docs_only_ci holds it so)
        const LAST: usize = 55;
        for (i, (r, _, says)) in RULES.iter().enumerate() {
            assert!(aib_core::graph::rule_number(r));
            let there = r[1..].parse().is_ok_and(|n: usize| (1..=LAST).contains(&n));
            assert!(there, "reason: no_such_rule {r}");
            assert!(
                !RULES[..i].iter().any(|(o, _, _)| o == r),
                "reason: twice {r}"
            );
            assert!((20..=130).contains(&says.len()), "reason: no_line {r}");
        }
        for r in crate::dev_flow_tickets::PAGE_RULES {
            assert!(
                RULES.iter().any(|(o, _, _)| *o == r),
                "reason: not_said {r}"
            );
        }
    }

    // RUL2 a project of the person's own is given what holds for any work, and none of AIB's own
    // (no "Rust only"); after the claim only what it names
    #[test]
    fn a_persons_project_is_given_the_rules_of_any_work() {
        let cells = builtin_cells(BUILTIN_GENERAL);
        let v = rules_json(&cells, None);
        let all = numbers(&v);
        assert!(
            all.contains(&"R18") && all.contains(&"R25"),
            "reason: nothing_to_pick"
        );
        assert!(
            !all.contains(&"R1") && !all.contains(&"R22"),
            "reason: aibs_own_given"
        );
        assert_eq!(v["need"], json!([]));
        let v = rules_json(&cells, Some(&["R25".to_owned(), " R1 ".to_owned()]));
        assert_eq!(numbers(&v), ["R1", "R25"], "reason: not_the_claims");
    }
}
