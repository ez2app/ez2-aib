#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SL1-SL7 (18992 12-10, DESIGN-stop-computer-member r3 §3, §7): the stop command says how far it came, lists no key
# nobody has, and its timer waits only for what is shut out. Each knife, put in, must turn its test red. Run from the
# repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked "$4"; }
# SL1 a key that only waits for its clean-up takes the host lock every minute for ever
k stopcmd '    !blocked || now.saturating_sub(at) < AT_FIRST_SECS || (now / 60).is_multiple_of(LATER_MINUTES)' \
   '    !blocked || now.saturating_sub(at) < AT_FIRST_SECS || (now / 60).is_multiple_of(LATER_MINUTES.min(1)) // knife' \
   stopcmd::tests::the_timer_waits_only_for_what_is_shut_out
# SL2 a key that may still get in waits too
k stopcmd '    !blocked || now.saturating_sub(at) < AT_FIRST_SECS || (now / 60).is_multiple_of(LATER_MINUTES)' \
   '    (!blocked && now == 0) || now.saturating_sub(at) < AT_FIRST_SECS || (now / 60).is_multiple_of(LATER_MINUTES) // knife' \
   stopcmd::tests::the_timer_waits_only_for_what_is_shut_out
# SL3 a key nobody has goes on the list that only grows
k stopline '    unlisted && not_in_roster && no_record && in_no_file' \
   '    unlisted && not_in_roster && no_record && in_no_file && false // knife' \
   sshkeycmd::tests::a_key_nobody_has_is_not_listed
# SL4 a key left only in a jump file is "unknown" and stays
k stopline '    unlisted && not_in_roster && no_record && in_no_file' \
   '    unlisted && not_in_roster && no_record && (in_no_file || true) // knife' \
   sshkeycmd::tests::a_key_nobody_has_is_not_listed
# SL5 a roster that cannot be read is "no such key"
k stopline 'serde_json::from_str::<Value>(&t).is_ok_and(|roster| key_of(&roster, fp).is_none())' \
   'serde_json::from_str::<Value>(&t).map_or(true, |roster| key_of(&roster, fp).is_none())' \
   sshkeycmd::tests::a_key_nobody_has_is_not_listed
# SL6 shut out but not cleaned up ends 0
k stopline '        rc: ended.iter().map(Ended::exit_code).max().unwrap_or(0),' \
   '        rc: ended.iter().map(Ended::exit_code).max().unwrap_or(0) / 8, // knife' \
   sshkeycmd::tests::the_stop_command_says_how_far_it_came
# SL7 the timer's unit fails while a container is stopped
k stopline 'SuccessExitStatus=7' 'SuccessExitStatus=0' stopline::tests::the_timer_runs_resume_every_minute
