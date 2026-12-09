#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# EM4, EM6 (18992 12-10, customer ssh P4-a): the customer command takes --member from the key's entry only as a code.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
cu() { python3 -I scripts/knife.py crates/aib-cloud-host/src/customercmd.rs "$1" "$2" --expect-fail "customercmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "customercmd::tests::$3"; }
# EM4 a member word that is not an id is taken
cu '    if member.is_some_and(|m| !aib_cloud::site::valid_code(m)) {' \
   '    if member.is_some_and(|m| !aib_cloud::site::valid_code(m)) && false { // knife' \
   the_site_comes_from_our_side_only
# EM6 --member given twice: the last one is taken (afb95 N2 on 0c721347d0)
cu '            "--member" if member.is_some() => return Err("--member given twice".to_owned()),' \
   '            "--member" if member.is_some() && false => return Err("--member given twice".to_owned()), // knife' \
   the_site_comes_from_our_side_only
