#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
set -euo pipefail
python3 -I scripts/knife.py crates/aib-cloud-host/src/site_operation_proof.rs \
  '        && (domain == zone' '        && (false // knife: refuse the allowed zone apex' \
  --expect-fail site_operation_proof::tests::create_allows_the_apex_and_one_label_inside_the_host_zone \
  -- cargo test -p aib-cloud-host --locked --lib create_allows_the_apex_and_one_label_inside_the_host_zone
python3 -I scripts/knife.py crates/aib-cloud/src/sitedns.rs \
  '    if records.iter().any(occupies) {' \
  '    if records.iter().any(occupies) && names.iter().all(|name| *name != zone) { // knife: allow occupied apex' \
  --expect-fail sitedns::fresh_opening_refuses_an_occupied_zone_apex \
  -- cargo test -p aib-cloud --locked --lib fresh_opening_refuses_an_occupied_zone_apex
