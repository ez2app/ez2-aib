#!/usr/bin/env bash
# aib-knives: job=aibd-knives
# RC1-RC10 (6770f 11-29; IFACE-site-first r3 / r4, 3e53b PRE-READ-site-first-r3-reach-after-register L2 L3 (c)): what an ssh
# that ended means, what of it leaves the paired page, what may go on, and when a check connects at all.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
rc() { python3 -I scripts/knife.py crates/aibd/src/site_reach.rs "$1" "$2" --expect-fail "site_reach::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_reach::tests::$3"; }
# RC1 a wrong host key is read after the time limit: it becomes "unreachable"
rc '    if KEY_WORDS.iter().any(|w| err.contains(w)) {' \
   '    if !timed_out && KEY_WORDS.iter().any(|w| err.contains(w)) { // knife' \
   an_ssh_that_ended_is_one_of_seven_and_a_wrong_host_key_is_never_unreachable
# RC2 a refusal that names the jump user is told as the container's
rc '            (true, false) => Code::HopRefused,' \
   '            (true, false) => Code::TargetRefused, // knife' \
   an_ssh_that_ended_is_one_of_seven_and_a_wrong_host_key_is_never_unreachable
# RC3 a refusal that does not tell its side is guessed
rc '            _ => Code::Other,
        };' \
   '            _ => Code::HopRefused, // knife
        };' \
   an_ssh_that_ended_is_one_of_seven_and_a_wrong_host_key_is_never_unreachable
# RC4 which side refused leaves the paired page
rc '        Some(_) => "not_ok",' \
   '        Some(c) => c.as_str(), // knife' \
   only_three_words_leave_the_paired_page_and_only_ok_opens
# RC5 a host seat is asked for though the check did not get in
rc '    code == Code::Ok
}' \
   '    code == Code::Ok || code == Code::Unreachable // knife
}' \
   only_three_words_leave_the_paired_page_and_only_ok_opens
# RC6 a wrong host key may be tried again
rc '    !matches!(code, Code::Ok | Code::HostkeyMismatch)' \
   '    !matches!(code, Code::Ok) // knife' \
   only_three_words_leave_the_paired_page_and_only_ok_opens
# RC7 a kept answer counts for a row that was changed
rc '        Some((p, code, at)) if p == pin_now => Shown::Last(code, at),' \
   '        Some((p, code, at)) if !p.is_empty() || p == pin_now => Shown::Last(code, at), // knife' \
   a_kept_answer_counts_only_for_the_row_as_it_is_now
# RC8 a second check of a row starts while one runs
rc '                return Turn::Busy;' \
   '                return Turn::Run; // knife' \
   one_check_a_row_at_a_time_and_a_fresh_answer_is_used_again
# RC9 an answer is used again past its time
rc '            if p == pin_now && now >= *at && now - *at < REUSE_SECS {' \
   '            if p == pin_now && now >= *at && now - *at < REUSE_SECS * 100 { // knife' \
   one_check_a_row_at_a_time_and_a_fresh_answer_is_used_again
# RC10 a check that never said it ended holds its row for good (3e53b L1 on 01f3db9d7d)
rc '            if now < *since || now - *since <= HELD_SECS {
                return Turn::Busy;' \
   '            if now < *since || now - *since <= HELD_SECS || true { // knife
                return Turn::Busy;' \
   one_check_a_row_at_a_time_and_a_fresh_answer_is_used_again
