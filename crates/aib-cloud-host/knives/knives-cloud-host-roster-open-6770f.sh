#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# RO7-RO13 (6770f 11-30; DESIGN-roster-in-first-site-6770f-1129 1-7, 3e53b pre-read; Andy 11-29 07:46): a customer's
# first site finds its account from the name alone at the plan, carries it into the opening record, finds it again at
# the dns step before the roster is written, and abandoning it takes the roster back only as written.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
rc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/cfdns.rs "$1" "$2" --expect-fail "cfdns::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "cfdns::tests::$3"; }
rs() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitecreatecmd.rs "$1" "$2" --expect-fail "sitecreatecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "sitecreatecmd::tests::$3"; }
# RO7 a customer without a roster is not asked about
rc '.is_none_or(|r| r.cloudflare_accounts.is_none()))' \
   '.is_some_and(|r| r.cloudflare_accounts.is_none())) // knife' \
   a_first_site_s_owner_is_found_from_the_name_alone
# RO8 other customers' rosters are not read: their account is taken
rc "        if other == tenant || other.starts_with('.') {" \
   '        if !other.is_empty() { // knife' \
   a_first_site_s_owner_stops_rather_than_guess
# RO9 an account that moved since the plan is written all the same
rc '    if now["account"] != planned["account"] || now["zone"] != planned["zone"] {' \
   '    if now["zone"] != planned["zone"] { // knife' \
   an_owner_that_moved_since_the_plan_writes_nothing
# RO10 a roster changed since it was written is taken back
rc '        return Ok(json!("kept_changed"));' \
   '        let _ = 0; // knife' \
   abandoning_a_first_site_takes_its_roster_back_as_written
# RO11 a roster that was there before is removed whole
rc '    if made["made"] == true {' \
   '    if made["made"] == false { // knife' \
   abandoning_a_first_site_takes_its_roster_back_as_written
# RO12 a stop in finding the owner does not stop the plan
rs '    } else if let Some(Err(w)) = &seen.owner {' \
   '    } else if let Some(Err(w)) = seen.owner.as_ref().filter(|_| false) { // knife' \
   a_first_site_s_owner_rides_from_the_plan_into_the_opening
# RO13 the opening record does not keep the account the plan found
rs '            record["roster_new"] = owner.clone();' \
   '            let _ = owner; // knife' \
   a_first_site_s_owner_rides_from_the_plan_into_the_opening
