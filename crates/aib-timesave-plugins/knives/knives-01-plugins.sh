#!/usr/bin/env bash
# aib-knives: os=unix
# The four time-saving plugins' own rules. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
pg() { python3 -I scripts/knife.py crates/aib-timesave-plugins/src/bin/timesave-grade.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --bin timesave-grade "$3"; }
pp() { python3 -I scripts/knife.py crates/aib-timesave-plugins/src/bin/timesave-precheck.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --bin timesave-precheck "$3"; }
ps_() { python3 -I scripts/knife.py crates/aib-timesave-plugins/src/bin/timesave-shadow.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --bin timesave-shadow "$3"; }
ph() { python3 -I scripts/knife.py crates/aib-timesave-plugins/src/bin/timesave-hosts.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --bin timesave-hosts "$3"; }
pa() { python3 -I scripts/knife.py crates/aib-timesave-api/src/lib.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-api --locked --lib "$3"; }
# TP1 one that did not run the last time does not come first
pg '                Some(l) if !matches!(l.state.as_str(), "bit" | "unsure") => RankWhy::LastRed,' '                Some(l) if l.state == "miss" => RankWhy::LastRed, // knife' \
   red_last_time_comes_first_then_touched_then_new_then_quick
# TP2 a text that is there twice is no trouble
pp '                    .is_some_and(|t| t.matches(text.as_str()).count() != 1),' '                    .is_some_and(|t| t.matches(text.as_str()).count() == 0), // knife' \
   what_is_missing_is_said_by_its_place_and_what_is_not_known_is_not
# TP3 a run that failed is named as the same again
ps_ '            (l.state == "bit" && l.tree.as_ref() == Some(tree) && l.env.as_ref() == Some(env))' '            (l.tree.as_ref() == Some(tree) && l.env.as_ref() == Some(env))' \
   only_a_pass_on_the_very_same_everything_is_named
# TP4 other settings are named as the same
ps_ '            (l.state == "bit" && l.tree.as_ref() == Some(tree) && l.env.as_ref() == Some(env))' '            (l.state == "bit" && l.tree.as_ref() == Some(tree) && !env.is_empty())' \
   only_a_pass_on_the_very_same_everything_is_named
# TP5 with one machine it still sends things about
ph '    if hosts.len() < 2 {' '    if hosts.is_empty() { // knife' \
   the_long_ones_are_spread_and_one_machine_is_left_alone
# TP6 an opinion may carry a field of its own (a command)
pa $'#[serde(deny_unknown_fields)]\npub struct Rank {' $'// knife\npub struct Rank {' \
   an_answer_with_anything_more_than_its_form_does_not_read
