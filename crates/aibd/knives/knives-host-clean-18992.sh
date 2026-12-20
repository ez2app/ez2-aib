#!/usr/bin/env bash
# aib-knives: os=unix
# HE1–HE10 (18992 12-15; AIB plugin spec r4b §8, 9ad07 12-15): 「AIB 主機」's clean plan lists only.
# On a test machine: finished build output (nothing changed in 24 h, no process names it, the
# lease holds none of its IN-USE ids; the lease not read ⇒ an IN-USE file holds) and bundles
# older than 7 days; a seat's kept receipts and drafts and the runner's _work never listed; the
# lease's answer cut over lines read whole; the fixed remote word `p` lists from a made-up home.
# os=unix: the remote-word test runs /bin/sh.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
C=crates/aibd/src/host_clean.rs
S=crates/aibd/src/host_sampler.rs
# the test names written out: the knife contract reads only $1..$9
p() { python3 -I scripts/knife.py crates/aibd/src/host_clean.rs "$1" "$2" \
  --expect-fail host_clean::tests::a_host_clean_plan_lists_finished_build_output_and_old_bundles_only \
  -- cargo test -p aibd --locked --lib host_clean::tests::a_host_clean_plan_lists_finished_build_output_and_old_bundles_only; }
w() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail host_clean::tests::the_remote_plan_word_lists_from_a_made_up_home \
  -- cargo test -p aibd --locked --lib host_clean::tests::the_remote_plan_word_lists_from_a_made_up_home; }
# HE1 build output changed within 24 h listed (reason: recent_listed)
p '        let why = if recent {' '        let why = if recent && false {'
# HE2 build output a process names listed (reason: used_listed)
p '        } else if used {' '        } else if used && false {'
# HE3 build output the lease holds listed (reason: held_listed)
p '        } else if held {' '        } else if held && false {'
# HE4 the never-listed names listed (reason: never_listed_shown)
p '    NEVER.iter().any(|p| name.starts_with(p))' '    NEVER.iter().any(|p| name.starts_with(p) && false)'
# HE5 the lease not read and an IN-USE file taken as free (reason: unread_lease_listed)
p '            !lease_read' '            false && !lease_read'
# HE6 the lease's answer cut over lines not joined (reason: cut_lease_not_joined)
p '                lease.push_str(l);' '                lease.push_str(&l[..0]);'
# HE7 the runner's _work dropped from the never-listed names (reason: never_listed_shown)
p 'pub const NEVER: [&str; 3] = ["rv-18992-", "drafts-18992", "_work"];' 'pub const NEVER: [&str; 3] = ["rv-18992-", "drafts-18992", "_wrk"];'
# HE8 the remote word lists no bundle (reason: remote_plan_wrong)
w crates/aibd/src/host_sampler.rs 'echo "AIBP bundle ${b##*/} ${k:-x}"; done;' 'echo "AIBP bundl ${b##*/} ${k:-x}"; done;'
# HE9 any old folder listed, not only tgt-* (reason: remote_plan_wrong: xb-*/pw, .codex/cache)
w crates/aibd/src/host_sampler.rs "find \"\$W\" -mindepth 1 -maxdepth 1 -type d -name 'tgt-*' |" "find \"\$W\" -mindepth 1 -maxdepth 1 -type d -name '[!.]*' |"
# HE10 any old file listed, not only *.bundle (reason: remote_plan_wrong: wallpaper.jpg)
w crates/aibd/src/host_sampler.rs "find \"\$W\" -mindepth 1 -maxdepth 1 -type f -name '*.bundle' -mmin +10080 |" "find \"\$W\" -mindepth 1 -maxdepth 1 -type f -name '*' -mmin +10080 |"
echo "knives-host-clean: 全咬"
