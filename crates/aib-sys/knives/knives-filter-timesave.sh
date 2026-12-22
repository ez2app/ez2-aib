#!/usr/bin/env bash
# aib-knives: os=unix
# aib_sys::filter, the one call that asks a time-saving plugin (DESIGN-four-plugins-delta-1222-r3 §2, §5): each limit
# broken turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kf() { python3 -I scripts/knife.py crates/aib-sys/src/filter.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-sys --locked --lib "$3"; }
# FI1 an answer over the cap is cut and taken as whole
kf '            if n > room {' '            if n > room && false { // knife' \
   an_answer_over_the_cap_is_too_much_and_never_a_cut_one
# FI2 at the limit it is called ended well
kf '            break Ended::Late;' '            break Ended::Exit(Some(0)); // knife' \
   one_that_never_reads_is_killed_at_the_limit_and_has_no_answer
# FI3 something outside the tree still holds the output, and the answer is taken
kf '                ended = Ended::HeldOpen;' '                // knife' \
   a_child_that_left_the_tree_and_holds_the_output_is_said
# FI4 our environment goes with it
kf '        .env_clear()' '        // knife' nothing_of_our_environment_goes_with_it
# FI5 what it left in its own tree is not ended
kf $'            crate::run_group::kill_group(self.0.id());\n            self.1 = true;' '            self.1 = true; // knife' \
   a_child_left_in_its_tree_is_ended_and_the_answer_stands
# FI6 a stop is not listened to
kf '        if asked() {' '        if asked() && false { // knife' asked_to_stop_ends_it
# FI7 the reading of one that writes for ever goes on after the answer
kf '            if done.load(Ordering::SeqCst) {' '            if done.load(Ordering::SeqCst) && cap == 0 { // knife' no_reader_stays_behind
