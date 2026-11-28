#!/usr/bin/env bash
# aib-knives: os=any
# SP1–SP3 (08de5 11-28; ebab8 21:05, 3e53b PRE-READ-spadd-speed 第 1 / 3 點; SP4–SP6 in
# knives-spadd-speed-unix-08de5.sh): every provider is looked at on its own thread under its
# caller's route, each answer its own and in order, each start and end said. Each, broken, turns
# its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
sp() { python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs "$1" "$2" --expect-fail "session_policy_setup::tests::$3" \
  -- cargo test -p aibd --locked --lib "session_policy_setup::tests::$3"; }
# SP1 (第 1 點) a thread under a writing checks from what is kept (the route not carried)
sp '        let got = in_route(r, || look(n, dirs));' \
   '        let got = in_route(if r == Route::Now { Route::Look } else { r }, || look(n, dirs));' \
   every_provider_is_looked_at_side_by_side_under_its_caller_s_route
# SP2 (第 1 點) one provider's answer handed to another
sp '    got.into_iter().map(|(l, _)| l).collect()' \
   '    got.into_iter().rev().map(|(l, _)| l).collect()' \
   every_provider_is_looked_at_side_by_side_under_its_caller_s_route
# SP3 (第 3 點) a provider's end is never said
sp '        step(n, Step::Checked);' \
   '        step(n, Step::Checking); // knife' \
   every_provider_is_looked_at_side_by_side_under_its_caller_s_route
