#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SC1-SC2 (18992 12-09, customer ssh P1, r7 §3, 5b560 on 6(a), 001c4 M1): `roster check` on a roster from before
# expires / sites still reads it, ends 6 while any ssh key is left to migrate, and leaves the entry lines as they were.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
sc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/rostercmd.rs "$1" "$2" --expect-fail "rostercmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "rostercmd::tests::$3"; }
# SC1 check says ok with a key left to migrate
sc '                0 => Ok(vec![line]),' \
   '                0 | 1 => Ok(vec![line]), // knife' \
   an_old_roster_keeps_its_entry_lines_and_check_says_what_is_left
# SC2 check ends 2 (refused) instead of 6, a sheet cannot tell it from a bad roster
sc '                    Err(6)' \
   '                    Err(2) // knife' \
   an_old_roster_keeps_its_entry_lines_and_check_says_what_is_left
