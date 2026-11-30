#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# RO7-RO18 (6770f 11-30; RO17-RO18 ebab8 #908 knife-anchors; RO14-RO16 f163c roster M1 / L2 / L3; DESIGN-roster-in-first-site-6770f-1129 1-7, 3e53b pre-read; Andy 11-29 07:46): a customer's
# first site finds its account from the name alone at the plan, carries it into the opening record, finds it again at
# the dns step before the roster is written, and abandoning it takes the roster back only as written.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eo pipefail
set -eu
rc() { python3 -I scripts/knife.py crates/aib-cloud-host/src/cfdns.rs "$1" "$2" --expect-fail "cfdns::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "cfdns::tests::$3"; }
rr() { python3 -I scripts/knife.py crates/aib-cloud-host/src/siteremovecmd.rs "$1" "$2" --expect-fail "siteremovecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "siteremovecmd::tests::$3"; }
rs() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitecreatecmd.rs "$1" "$2" --expect-fail "sitecreatecmd::tests::$3" \
         -- cargo test -p aib-cloud-host --locked "sitecreatecmd::tests::$3"; }
# RO7 a customer without a roster is not asked about
rc '.is_none_or(|r| r.cloudflare_accounts.is_none()))' \
   '.is_some_and(|r| r.cloudflare_accounts.is_none())) // knife' \
   a_first_site_s_owner_is_found_from_the_name_alone
# RO8 other customers' rosters are not read: their account is taken
rc "        if other == tenant || other.starts_with('.') {" \
   "        if other == tenant || other.starts_with('.') || !other.is_empty() { // knife" \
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
# RO14 the platform's own account may be written into a customer's roster
rc '        others.push(own);' \
   '        others.truncate(others.len()); let _ = own; // knife' \
   the_platform_s_own_account_is_never_a_customer_s
# RO15 a roster's own mode is left to the umask
rc '        fs::set_permissions(file, fs::Permissions::from_mode(mode))' \
   '        fs::set_permissions(file, fs::Permissions::from_mode(mode & 0o755)) // knife' \
   a_roster_without_accounts_gets_only_the_field
# RO16 removing a first site does not say what became of its roster
rr '                removed["roster"] = roster;' \
   '                let _ = roster; // knife' \
   a_removed_first_site_s_record_says_what_became_of_its_roster
# RO17 the account found at the dns step is not kept in the opening record (ebab8 #908 knife-anchors)
rc '        crate::sitecreatecmd::write_record(opening, &spec.code, record)?;' \
   '        let _ = opening; // knife' \
   a_dns_step_stopped_after_the_roster_still_keeps_what_it_wrote
# RO18 a roster file that says it is another customer's is used all the same
rc '    if tenant != roster.tenant_id {' \
   '    if tenant != roster.tenant_id && false { // knife' \
   a_roster_that_names_another_customer_is_not_used
