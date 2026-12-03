#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# CA1-CA2 (6770f 12-03, ebab8 12:55 四, 3e53b 12:50): a cf-only --check that is not clean says last that plan A leaves the
# edge firewall off on purpose (its non-zero is expected); a clean one says nothing more. Each knife must turn its test red.
# Run from the repo root.
set -eo pipefail
set -eu
ec() { python3 -I scripts/knife.py crates/aib-cloud-host/src/edgecmd.rs "$1" "$2" \
         --expect-fail "edgecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "edgecmd::tests::$3"; }
# CA1 the note never written
ec '            doc["note"] = json!(ROUTE_A_NOTE);' \
   '            let _ = &mut doc; // knife' \
   a_fetched_list_is_checked_and_its_change_shown
# CA2 the note written on a clean check too
ec '        if rc != 0 {' \
   '        if true { // knife' \
   a_fetched_list_is_checked_and_its_change_shown
