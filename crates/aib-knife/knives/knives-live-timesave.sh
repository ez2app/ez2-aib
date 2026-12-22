#!/usr/bin/env bash
# aib-knives: os=unix
# What each knife is doing, told as it changes (crates/aib-knife/src/live.rs). Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kv() { python3 -I scripts/knife.py crates/aib-knife/src/live.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-knife --locked --lib "$3"; }
kt() { python3 -I scripts/knife.py crates/aib-knife/src/runner.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-timesave-plugins --locked --test together "$3"; }
# LI1 red in another test is told as "not caught"
kv '        Outcome::Survived if rc != Some(0) => (State::Wrong, None),' \
   '        Outcome::Survived if rc != Some(0) => (State::Miss, None), // knife' \
   red_in_another_test_and_no_test_at_all_are_not_a_miss
# LI2 no test ran at all, and it is told as "not caught"
kv '        if !(l.contains(" 0 passed; 0 failed;")) {' '        if !l.is_empty() { // knife' \
   red_in_another_test_and_no_test_at_all_are_not_a_miss
# LI3 a knife without its anchor is told nothing
kt '                live::tell(ear, k, &Live::no_run("anchor", None));' '                // knife' \
   every_knife_is_told_live_with_an_end_and_a_place
# LI4 a knife whose test was red before is told nothing
kt '                live::tell(ear, k, &Live::no_run("base-red", base.output.as_deref()));' '                // knife' \
   every_knife_is_told_live_with_an_end_and_a_place
# LI5 it is not told that a knife runs, only that it ended
kt '        live::tell(ear, k, &Live::at(live::State::Run));' '        // knife' \
   every_knife_is_told_live_with_an_end_and_a_place
# LI6 it has heard enough, and the next knife is started all the same
kt '        if ear.is_some_and(|e| e.enough()) {' '        if ear.is_some_and(|e| e.enough()) && false { // knife' \
   knives_stop_at_the_first_red_one_and_go_on_from_there
