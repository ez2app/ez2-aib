#!/usr/bin/env bash
# aib-knives: os=unix
# ET1–ET4 (08de5 11-30; DECISION-council-ez2scope-ebab8-1130 0b): the Ez2 host card's actions
# are one table; `ez2_host_run` answers its reading rows only, each with the argument its row
# takes, and the page reads the table's argument shape as it is.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
et() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "ez2_host::tests::$3"; }
# ET1 a writing row is answered by the read-only act
et '        .filter(|a| !a.writes)?;' \
   '        .filter(|a| !a.writes || a.finger)?; // knife' \
   a_writing_row_is_never_answered_by_run
# ET2 a row without an argument takes one
et '        (Arg::None, None) => Some(a.name.to_owned()),' \
   '        (Arg::None, _) => Some(a.name.to_owned()), // knife' \
   a_writing_row_is_never_answered_by_run
# ET3 a container code of any shape reaches the gate
et '        (Arg::Ct, Some(c)) if ct_ok(c) => Some(format!("{} {c}", a.name)),' \
   '        (Arg::Ct, Some(c)) if ct_ok(c) || !c.is_empty() => Some(format!("{} {c}", a.name)), // knife' \
   only_the_three_read_only_actions_reach_the_gate
# ET4 the page is told a container row takes nothing
et '"arg": match a.arg { Arg::None => "none", Arg::Ct => "ct", Arg::Domain | Arg::AnyDomain => "site" },' \
   '"arg": match a.arg { Arg::None => "none", Arg::Ct => "none", Arg::Domain | Arg::AnyDomain => "site" }, // knife' \
   the_card_actions_are_one_table_the_page_reads
echo "KNIVES-OK ez2-acttable 4"
