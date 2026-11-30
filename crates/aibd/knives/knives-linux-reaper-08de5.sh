#!/usr/bin/env bash
# aib-knives: os=unix   # the reaper tests are cfg(target_os = "linux"); elsewhere this file skips itself (no os=linux header value); only a Linux receipt's BITES count (3e53b)
# 3e53b RULING-linux-stop-unconfirmed + REVIEW-subreaper r1 乙: each Linux seat's root is aibd's reaper.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
if [ "$(uname -s)" != Linux ]; then echo "SKIP linux-reaper: not Linux"; exit 0; fi
lr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test linux_reaper "$4"; }
ll() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# LR1 the reaper never sets itself the subreaper
lr crates/aibd/src/platform/reaper.rs \
   '    let set = prctl::set_child_subreaper(true).map_err(|_| ());' \
   '    let set = prctl::set_child_subreaper(false).map_err(|_| ()); // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LR2 on without the read-back
ll crates/aibd/src/platform/reaper.rs \
   '    matches!((set, got), (Ok(()), Ok(true)))' \
   '    { let _ = got; set.is_ok() } // knife' \
   on_only_when_set_and_read_back_as_one
# LR3 the reaper waits for the seat only, not what it adopted
lr crates/aibd/src/platform/reaper.rs \
   '        match waitpid(None, None) {' \
   '        match waitpid(root, None) { // knife' \
   an_orphan_ending_while_the_seat_runs_is_reaped_within_a_second
# LR4 the reaper leaves when the seat ends, its adopted ones still running
lr crates/aibd/src/platform/reaper.rs \
   '            Ok(s) if s.pid() == Some(root) => end = Some(s),' \
   '            Ok(s) if s.pid() == Some(root) => { end = Some(s); break; } // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LR5 a seat ended by a signal reads as an exit code
lr crates/aibd/src/platform/reaper.rs \
   '            let _ = raise(sig);' \
   '            let _ = sig; // knife' \
   the_seats_exit_code_and_signal_come_through_the_reaper
# LR6 a reaper stop still reads as lineage_unavailable (the third state ignored)
lr crates/aibd/src/platform/tree.rs \
   '            lineage_unavailable: (self.lineage.is_none() && !self.lineage_not_needed)' \
   '            lineage_unavailable: (self.lineage.is_none() && !self.lineage_not_needed) || true // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
