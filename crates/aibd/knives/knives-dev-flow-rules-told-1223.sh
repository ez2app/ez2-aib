#!/usr/bin/env bash
# aib-knives: os=unix
# AI Dev Flow, the rules a ticket names (crates/aibd/src/dev_flow_rules.rs, 2026-12-23): a seat had
# to name a number it had no way to look up, so it made one up. Told too little and told what is
# not its project's are both held. Each knife must turn its own test red. Run from the repo root.
set -euo pipefail
umask 022
kr() { python3 -I scripts/knife.py crates/aibd/src/dev_flow_rules.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aibd --locked --lib "$3"; }

# DRT1 a seat that has not claimed is given none to pick from
kr '        None => aib || *of == Any,' '        None => aib && *of == Any,' \
   a_persons_project_is_given_the_rules_of_any_work
# DRT2 the other way: a person's own project is told AIB's own rules ("Rust only")
kr '        None => aib || *of == Any,' '        None => aib || *of == Any || *of == Aib,' \
   a_persons_project_is_given_the_rules_of_any_work
# DRT3 what the cell asks for at least is not told
kr '        if !need.contains(&r.as_str()) {' '        if need.contains(&r.as_str()) {' \
   a_seat_is_told_the_rules_it_has_to_name
# DRT4 a reviewer is not told the rules of a page it is held to
kr '        page || need.contains(&r)' '        (page && need.is_empty()) || need.contains(&r)' \
   a_seat_is_told_the_rules_it_has_to_name
# DRT5 after the claim all of them are told again, at every read
kr '        Some(named) => named.iter().any(|n| n.trim() == *r) || held(r),' \
   '        Some(named) => !named.is_empty() || held(r),' \
   a_persons_project_is_given_the_rules_of_any_work
# DRT6 a number that is no rule is given
kr '    ("R43", Aib, "A design says what it costs in energy."),' \
   '    ("R143", Aib, "A design says what it costs in energy."),' \
   every_number_is_a_rule_there_is
# DRT7 the read does not carry them
python3 -I scripts/knife.py crates/aibd/src/dev_flow_read.rs \
  '    v["rules"] = crate::dev_flow_rules::rules_json(&cells, named.as_deref());' \
  '    let _ = crate::dev_flow_rules::rules_json(&cells, named.as_deref());' \
  --expect-fail a_seat_is_told_the_rules_it_has_to_name \
  -- cargo test -p aibd --locked --lib a_seat_is_told_the_rules_it_has_to_name

# DRT0 the control: a change to a comment only must leave these tests green (R18)
cargo run -q --locked -p aib-xtask -- knife-control --name DRT0 \
  --mark crates/aibd/src/dev_flow_rules.rs '/// Whose work a rule is of.' \
  --run 'test dev_flow_rules::tests::=2' \
  -- cargo test -p aibd --locked --lib dev_flow_rules::tests::
