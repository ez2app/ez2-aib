#!/usr/bin/env bash
# aib-knives: job=cloud-knives
# RO1-RO6 (6770f 11-29; DESIGN-roster-in-first-site-6770f-1129, 3e53b pre-read a-d; Andy 07:46): the zone and account
# of a new customer's first site are found by the host itself, from the name alone: one active zone, the one the name
# is delegated to, in an account no other customer has. Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
ro() { python3 -I scripts/knife.py crates/aib-cloud/src/sitedns.rs "$1" "$2" --expect-fail "$3" \
         -- cargo test -p aib-cloud --locked --lib "$3"; }
# RO1 any second word passes as the question without an account
ro '            if n == "status=active" {' \
   '            if n.starts_with("status=") { // knife' \
   sitedns::tests::the_only_question_without_an_account_is_one_name_s_active_zones
# RO2 a zone that is not active is taken
ro '            .filter(|z| same_name(&z.zone.name, name) && z.zone.status == "active")' \
   '            .filter(|z| same_name(&z.zone.name, name) && !z.zone.status.is_empty()) // knife' \
   sitedns::tests::a_new_customer_s_zone_is_found_delegated_and_no_one_else_s
# RO3 a zone the name is not delegated to is taken
ro '                if !same_servers(&one.name_servers, &servers) {' \
   '                if !same_servers(&one.name_servers, &servers) && servers.is_empty() { // knife' \
   sitedns::tests::a_new_customer_s_zone_is_found_delegated_and_no_one_else_s
# RO4 an account another customer has is taken
ro '                if others.contains(&one.zone.account) {' \
   '                if others.contains(&one.zone.account) && others.is_empty() { // knife' \
   sitedns::tests::a_new_customer_s_zone_is_found_delegated_and_no_one_else_s
# RO5 no servers on both sides are the same servers
ro '    !a.is_empty() && a == b' \
   '    a == b // knife' \
   sitedns::tests::a_found_zone_needs_its_servers_and_a_name_is_shown_clean
# RO6 a direction character stays in the name shown
ro '        .filter(|c| !c.is_control() && !format_char(*c))' \
   '        .filter(|c| !c.is_control() || format_char(*c)) // knife' \
   sitedns::tests::a_found_zone_needs_its_servers_and_a_name_is_shown_clean
