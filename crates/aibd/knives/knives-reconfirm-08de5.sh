#!/usr/bin/env bash
# aib-knives: os=unix
# re-confirm knives RK1–RK3 (08de5 11-29; 3e53b 56f1bb9050 L1 / L2, ebab8 11:38): the window that
# re-confirms a carried pairing names what started it by the seat's own mode, and the page does
# not choose those words. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rk() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
# RK1 a work seat's typing is named a dgrs seat's again
rk '        Some("work") => "type_work",' \
   '        Some("work") => "type_dgrs", // knife' \
   the_reconfirm_key_for_typing_follows_the_seats_mode
# RK2 the page names a full-rights seat's typing as another mode's
rk '        Some(_) => Err("reconfirm_act_mismatch"),' \
   '        Some(_) => Ok(()), // knife' \
   a_typing_reconfirm_is_the_named_seats_own_key_or_refused
# RK3 the lighter words are taken with no seat named
rk '        None => Err("reconfirm_seat_missing"),' \
   '        None => Ok(()), // knife' \
   a_typing_reconfirm_is_the_named_seats_own_key_or_refused
