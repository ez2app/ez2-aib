#!/usr/bin/env bash
# aib-knives: os=unix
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
# the same stop runs for half an hour now: what it takes for its own (afb95 12-11 M1). Fakes only, no process is signalled
li() { python3 -I scripts/knife.py crates/aibd/src/lineage.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
tr_() { python3 -I scripts/knife.py crates/aibd/src/platform/tree.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
# SR5 the id of whoever holds the pid now is taken for the dead record's
li '        if info.start_sec(pid)? != start {' \
   '        if info.start_sec(pid)? != start && false { // knife' \
   a_reused_pid_never_lends_its_unique_id_to_the_dead_record
# SR6 a start that cannot be read counts as the record's own
li '        if info.start_sec(pid)? != start {' \
   '        if info.start_sec(pid).unwrap_or(start) != start { // knife' \
   a_reused_pid_never_lends_its_unique_id_to_the_dead_record
# SR7 a start sysinfo cannot read is never asked for again
tr_ '        0 => start != 0 && fallback().is_ok_and(|t| t != start),' \
   '        0 => start != 0 && fallback().is_ok_and(|t| t != start) && false, // knife' \
   a_pid_is_reused_only_when_another_start_was_read
