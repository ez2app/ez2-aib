#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# OD1-OD4 (6770f 12-02, ebab8 07:16): the worker's own-domain checks added with the custom-domain line (3e53b M1 / L6).
# A create for an owner's own domain stops at root when this tenant already lists the name (OD1) or another tenant
# lists it live (OD2); publishing the table row holds a name this tenant already lists (OD3) and a name live anywhere
# (OD4), while another tenant's waiting row holds nothing. Each knife must turn its named test red. Run from the repo root.
set -eo pipefail
set -eu
od() { python3 -I scripts/knife.py crates/aib-cloud-host/src/site_operation_worker.rs "$1" "$2" \
         --expect-fail "site_operation_worker::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "site_operation_worker::tests::$3"; }
# OD1 this tenant's own row on the name does not stop a second own create
od '            if mine.iter().any(|c| c.domain == s.target) {' \
   '            if mine.iter().any(|c| c.domain == s.target) && false { // knife' \
   the_tenants_own_row_stops_a_second_own_create_at_root
# OD2 another tenant's live row on the name does not stop an own create
od '                .any(|c| c.domain == s.target && c.mark == gate::Mark::Live)' \
   '                .any(|c| c.domain == s.target && c.mark == gate::Mark::Live && false) // knife' \
   another_tenants_live_row_stops_an_own_create_at_root
# OD3 publish lists a name this tenant already waits on a second time
od '            && (!own_domain || c.mark == gate::Mark::Live || mine.iter().any(|m| m.code == c.code))' \
   '            && (!own_domain || c.mark == gate::Mark::Live || mine.iter().any(|m| m.code == c.code && false)) // knife' \
   publish_lets_an_own_domain_wait_under_two_tenants
# OD4 publish lists an own domain that is live under another tenant
od '            && (!own_domain || c.mark == gate::Mark::Live || mine.iter().any(|m| m.code == c.code))' \
   '            && (!own_domain || mine.iter().any(|m| m.code == c.code)) // knife' \
   publish_lets_an_own_domain_wait_under_two_tenants
