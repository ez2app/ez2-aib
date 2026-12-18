#!/usr/bin/env bash
# aib-knives: os=unix
# HR1–HR10 (18992 12-17; 9ad07 SPEC-hostbar-look-9ad07-1217, Andy 22:43 「數字要真的」): a host
# round says macOS heat as pmset's word (no degrees), swap used / total with high from 80 %, and
# who holds the machine, since when, how many wait; a value not read is left out.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
hr() { python3 -I scripts/knife.py crates/aibd/src/host_sampler.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "host_sampler::tests::$3"; }
# HR1 a speed limit of 70 % is not said throttled
hr '    } else if speed.is_some_and(|p| p < 100.0) {' '    } else if speed.is_some_and(|p| p < 50.0) {' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR2 two of pmset's three notes are said normal
hr '    } else if speed.is_some() || notes == Some(THERM_NOTES) {' '    } else if speed.is_some() || notes.is_some() {' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR3 swap at 80 % is not said high
hr '                   "used_pct": p, "high": p.is_some_and(|p| p >= SWAP_HIGH_PCT)}),' \
   '                   "used_pct": p, "high": p.is_some_and(|p| p > SWAP_HIGH_PCT)}),' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR4 a lease's what is not cut
hr '                            .take(LEASE_WHAT_MAX)' '                            .take(LEASE_WHAT_MAX * 2)' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR5 a later line's owner replaces the lease's own
hr '                    lease.entry(key).or_insert(val);' '                    lease.insert(key.to_owned(), val);' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR6 a lease is said with no state read
hr '    if lease.contains_key("state") {' '    if !lease.is_empty() {' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR7 no swap at all is said as a swap of 0
hr '    if let (Some(all), Some(used)) = (swap_all.filter(|a| *a > 0.0), swap_used) {' \
   '    if let (Some(all), Some(used)) = (swap_all.filter(|a| *a >= 0.0), swap_used) {' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR8 (9ad07 12-17) a pmset line not known is still said normal
hr '    let state = if other != Some(0) {' '    let state = if other.is_none() {' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR9 (9ad07 12-17) a direction mark in a lease's what is kept
hr '                            .filter(|c| !c.is_control() && !BIDI.contains(c))' \
   '                            .filter(|c| !c.is_control() || BIDI.contains(c))' \
   a_round_says_heat_swap_and_who_holds_the_machine
# HR10 (9ad07 12-17) an up time not read is said as 0
hr '                if let Ok(n) = v.trim().parse::<u64>() {' \
   '                if let Ok(n) = v.trim().parse::<u64>().or(Ok::<u64, std::num::ParseIntError>(0)) {' \
   a_round_says_heat_swap_and_who_holds_the_machine
