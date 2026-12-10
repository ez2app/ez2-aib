#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# CS1-CS8 (18992 12-10, DESIGN-stop-computer-member r3 §4 step 8, §5a): a stopped key is cleaned out of the roster and
# the containers, whoever's it is, at the sites only the marks name too; done again it changes nothing and cuts nobody.
# Each knife, put in, must turn its test red. Run from the repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked "$4"; }
# CS1 the roster is not written
k stopclean '    if new_roster != roster' '    if new_roster != roster && new_roster.is_null() // knife' \
   sshkeycmd::tests::a_stopped_key_is_cleaned_once_whoever_s_it_is
# CS2 the timer cuts everybody at the site every minute
k sshkeycmd '    if (went || cutting == Cutting::Always) && host.disconnect(code, site.vmid).is_err() {' \
   '    if (went || cutting == Cutting::Always || true) && host.disconnect(code, site.vmid).is_err() { // knife' \
   sshkeycmd::tests::a_stopped_key_is_cleaned_once_whoever_s_it_is
# CS3 the container's file is written again every minute
k sshkeycmd '            if (here || cutting == Cutting::Always)' \
   '            if (here || cutting == Cutting::Always || true) // knife' \
   sshkeycmd::tests::a_stopped_key_is_cleaned_once_whoever_s_it_is
# CS4 the sites of the marks are left out
k stopclean '    let mut sites: Vec<String> = marked.to_vec();' \
   '    let mut sites: Vec<String> = marked[..0].to_vec(); // knife' \
   sshkeycmd::tests::a_line_no_roster_knows_goes_from_the_marked_site
# CS5 a key no roster has is not looked for in the containers
k stopclean '                    .find(|w| crate::jumpfile::fingerprints(w).iter().any(|f| f == fp));' \
   '                    .find(|w| crate::jumpfile::fingerprints(w).iter().any(|f| f == fp && false)); // knife' \
   sshkeycmd::tests::a_line_no_roster_knows_goes_from_the_marked_site
# CS6 a container that is not running is not said
k stopclean '            Ok(None) => done.ct_skipped += 1,' \
   '            Ok(None) => done.ct_skipped += 0, // knife' \
   sshkeycmd::tests::a_container_not_cleaned_is_never_said_done
# CS7 a site where nothing was ever owed is gone into for its key
k stopowed '        seen(at, of).is_some_and(|s| !s.nothing())' '        seen(at, of).is_some_and(|s| !s.nothing() || true) // knife' \
   stopowed::tests::the_sites_of_a_cause_are_those_where_something_was_owed
# CS8 a name that is no site's is passed over
k stopowed '    if !out.iter().all(|s| valid_code(s)) {' '    if !out.iter().all(|s| valid_code(s) || true) { // knife' \
   stopowed::tests::the_sites_of_a_cause_are_those_where_something_was_owed
