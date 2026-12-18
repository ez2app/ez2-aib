#!/usr/bin/env bash
# aib-knives: os=unix
# GA1–GA3, GA6 (ghost_act.rs; 18992 12-18; DESIGN-ghost-seats-9ad07-1218 r1 §3, afb95 REVIEW-ghost-seats
# decision 1 / M1): a mute adds or removes one known kind of one seat and keeps the rest; a seat
# id is the 2.0 shape only. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ga() { python3 -I scripts/knife.py crates/aibd/src/ghost_act.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_act::tests::$3"; }
# GA1 a mute turned off stays
ga '        a.retain(|y| y.as_str() != Some(x));' '        a.retain(|y| y.as_str() != Some(x) || !on);' \
   a_mute_adds_and_removes_one_kind_of_one_seat_and_keeps_the_rest
# GA2 a seat with no kind muted is kept as an empty list
ga '            seats.remove(id);' '            seats.get(id);' \
   a_mute_adds_and_removes_one_kind_of_one_seat_and_keeps_the_rest
# GA3 an unknown kind is muted
ga '        if !crate::ghost::KIND_WORDS.contains(&kind) {' '        if crate::ghost::KIND_WORDS.is_empty() && kind.is_empty() {' \
   a_mute_that_is_not_one_known_change_is_refused
# GA6 a seat id in upper-case hex is taken
ga ".all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))" '.all(|b| b.is_ascii_hexdigit())' \
   the_ask_line_is_fixed_and_one_line
