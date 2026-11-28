#!/usr/bin/env bash
# aib-knives: os=any
# SS1–SS5 (08de5 11-28; SS5 3e53b REVIEW-spshown N1; SS6 in knives-sp-shown-unix-08de5.sh; n=55: GET session-policy waited seconds for codesign each time the ten
# minutes were up, Andy saw no 補登 box): what the page shows takes the very same file's kept
# signature answer whatever its age and says so, a changed file never; the showing is left off
# after (a panic too). The policy's writing and its 補登 still check now. Each, broken, turns
# its own test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
sm() { python3 -I scripts/knife.py crates/aibd/src/provider_fetch/maker.rs "$1" "$2" --expect-fail "provider_fetch::maker::tests::$3" \
  -- cargo test -p aibd --locked --lib "provider_fetch::maker::tests::$3"; }
sp() { python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs "$1" "$2" --expect-fail "session_policy_setup::tests::$3" \
  -- cargo test -p aibd --locked --lib "session_policy_setup::tests::$3"; }
# SS1 a changed file is shown the old file's answer
sm '    if *s != *now_stamp {' \
   '    if *s != *now_stamp && s.len == u64::MAX { // knife' \
   a_shown_answer_past_its_time_is_the_same_files_only
# SS2 an answer past its time is said fresh (nothing looks again)
sm '        cached_answer_in(g.as_ref(), &key, now_stamp, now).is_some(),' \
   '        cached_answer_in(g.as_ref(), &key, now_stamp, now).is_some() || s.len != u64::MAX, // knife' \
   a_shown_answer_past_its_time_is_the_same_files_only
# SS3 "an old answer was shown" is left on for the next look
sp '            SHOWN_OLD.with(|w| w.set(self.1));' \
   '            let _ = self.1; // knife' \
   a_shown_look_says_an_old_answer_was_used_and_is_left_after
# SS4 showing is never set (every look waits for codesign again)
sp '        SHOWING.with(|w| w.replace(true)),' \
   '        SHOWING.with(|w| w.replace(false)),' \
   a_shown_look_says_an_old_answer_was_used_and_is_left_after
# SS5 (N1) a writing inside a showing takes the kept answer, not one made now
sp '    if WRITING.with(std::cell::Cell::get) {' \
   '    if WRITING.with(std::cell::Cell::get) && !SHOWING.with(std::cell::Cell::get) { // knife' \
   a_shown_look_says_an_old_answer_was_used_and_is_left_after
