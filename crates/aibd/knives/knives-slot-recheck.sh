#!/usr/bin/env bash
# A stopped seat only unreadable processes keep the slot of is looked at again after the first window (Andy 12-10).
# Run from the repo root: bash crates/aibd/knives/knives-slot-recheck.sh
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sr() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test sessions "$3"; }
# SR1 the window over, nothing looks any more (what kept 5b560 closed)
sr '        if !self.rescan_while(id, &op, pass_min, Some(end), !slow.is_zero()) {' \
   '        if !self.rescan_while(id, &op, pass_min, Some(end), !slow.is_zero()) || true { // knife' \
   a_slot_still_held_after_the_window_is_given_back_by_the_slow_recheck
# SR2 the slow pass has the first window's end, long gone: it never starts
sr '        self.rescan_while(id, &op, pass_min, None, false);' \
   '        self.rescan_while(id, &op, pass_min, None.or(Some(end)), false); // knife' \
   a_slot_still_held_after_the_window_is_given_back_by_the_slow_recheck
# SR3 a pass that still cannot look gives the slot back
sr '            if stop.releases_slot() {' \
   '            if stop.releases_slot() || true { // knife' \
   a_slot_that_stays_unreadable_stays_held_with_the_reason
# SR4 a slow pass that takes too long ends the looking (aeb5c L1)
sr '                    if window.is_some() {' \
   '                    if window.is_some() || true { // knife' \
   a_pass_that_takes_too_long_does_not_end_the_slow_recheck
