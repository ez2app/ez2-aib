#!/usr/bin/env bash
# aib-knives: os=unix   # K3 is a --lib unit test (any unix); K1 / K2 bite linux_reaper (cfg linux) and skip elsewhere
# pv16 (3e53b RULING-pv16-orphans-3e53b-1204 rule 6): the KILL round with the seat's reaper ON.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
lr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test linux_reaper "$4"; }
ll() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# K3 the group KILL after the steps under the reaper does not name reaper_killed_with_children
ll crates/aibd/src/platform/tree.rs \
   '    (!done || left > 0).then_some(GAP_REAPER_KILLED_WITH_CHILDREN)' \
   '    (false && (!done || left > 0)).then_some(GAP_REAPER_KILLED_WITH_CHILDREN) // knife' \
   platform::tree::tests::a_reaper_killed_with_its_children_is_a_gap_never_observed_clean
if [ "$(uname -s)" != Linux ]; then echo "SKIP orphans K1 / K2: not Linux"; exit 0; fi
# K1 step 1 sends the group KILL (the reaper dies with what is under it)
lr crates/aibd/src/platform/tree.rs \
   '                if self.signal_checked(&sys, &alive, To::Pid(pid, start), imp::Sig::Kill) {' \
   '                if { let _ = start; self.signal_checked(&sys, &alive, To::Group, imp::Sig::Kill) } { // knife' \
   a_grandchild_that_ignores_term_is_killed_under_the_reaper_never_with_it
# K2 the round does not go by the reaper's done (taken as never said). 90856 run 47254649083:
# done(ZERO) in its place still saw done 1 run in 3 (the rescans read /proc for a few ms,
# long enough for the reaper's line), so "no wait" cannot be told apart by timing
lr crates/aibd/src/platform/tree.rs \
   '            .is_some_and(|r| r.done(until.saturating_duration_since(Instant::now())));' \
   '            .is_some_and(|r| { let _ = (r, until); false }); // knife' \
   a_grandchild_that_ignores_term_is_killed_under_the_reaper_never_with_it
