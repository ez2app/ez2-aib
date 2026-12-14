#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SK1-SK19 (18992 12-10, DESIGN-stop-computer-member r3 §4, §5a): a stopped key is out of every site of its tenant
# and of no other, what was open is cut once, and a run killed at any step is ended by the next. Each knife, put in,
# must turn its test red. Run from the repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked "$4"; }
# SK1 another tenant's site is done too
k stopkeys '        Ok(Some(_)) => return None,' '        Ok(Some(t)) if t.is_empty() => return None, Ok(Some(_)) => {} // knife' \
   stopkeys::tests::a_key_is_out_of_every_site_of_its_tenant_and_of_no_other
# SK2 every site of the tenant is cut, the key there or not
k stopkeys '        if !has_line && !owes {' '        if !has_line && !owes && false { // knife' \
   stopkeys::tests::a_site_of_the_tenant_without_the_key_is_not_cut
# SK3 cut once only: who had the key accepted just before stays in
k stopkeys '    for round in 0..2 {' '    for round in 0..1 { // knife' \
   stopkeys::tests::two_keys_cut_a_site_once_and_again_after_the_pause
# SK4 "due" does not count: killed between the line and the cut, the next run does not cut
k stopkeys '            Some(s) => s.due,' '            Some(s) => s.due && false, // knife' \
   stopkeys::tests::killed_at_any_step_the_next_run_ends_the_same
# SK5 a stop done again takes a site without a record for one that was cut
k stopkeys '            None => again || run.named' '            None => (again && false) || run.named' \
   stopkeys::tests::what_is_written_nowhere_is_said_and_not_cut_every_minute
# SK6 a connection that was not cut is marked cut
k stopkeys '                failed.insert(site, w);' '                failed.insert(site, w); failed.clear(); // knife' \
   stopkeys::tests::a_connection_that_stays_is_said_and_tried_again
# SK7 a failure about all the keys does not keep one from being blocked
k stopkeys '        let open = left.iter().any(|l| l.key.as_ref().is_none_or(|k| k == key));' \
   '        let open = left.iter().any(|l| l.key.as_ref().is_some_and(|k| k == key)); // knife' \
   stopkeys::tests::an_unwritten_list_does_not_keep_the_key_in
# SK8 a line an add wrote while there was no lock is taken out and its connection stays
k stopkeys '                if !debts.iter().any(|d| d.0 == cause) {' '                if !debts.iter().any(|d| d.0 == cause) && false { // knife' \
   stopkeys::tests::a_line_an_add_wrote_meanwhile_goes_too
# SK9 a named site is cut at every run
k stopkeys '            Some(s) => s.due,' '            Some(s) => s.due || run.named.contains_key(key), // knife' \
   stopkeys::tests::a_named_site_is_cut_once_though_its_line_is_gone
# SK10 a blocked key is done again
k stopkeys '        .filter(|k| !host.key_at(Stage::Blocked, tenant, k))' \
   '        .filter(|k| !host.key_at(Stage::Blocked, tenant, k) || true) // knife' \
   stopkeys::tests::a_blocked_key_is_passed_over
# SK11 blocked reads as done
k stopmarks '            Stage::Done => "done",' '            Stage::Done => "blocked", // knife' \
   stopmarks::tests::blocked_is_not_done
# SK12 a site of the tenant has no record and nobody says so
k stopkeys '            if !written {' '            if !written && false { // knife' \
   stopkeys::tests::a_site_whose_record_is_not_written_is_said
# SK13 a temporary file left by a killed stop keeps every later one from writing
k sshkeyhost '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file()) {' \
   '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file() && false) { // knife' \
   sshkeyhost::tests::a_stopped_key_goes_out_of_the_real_files_without_the_host_lock
# SK14 a link in its place is taken away
k sshkeyhost '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file()) {' \
   '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file() || true) { // knife' \
   sshkeyhost::tests::a_stopped_key_goes_out_of_the_real_files_without_the_host_lock
# SK15 without any lock the line stays
k sshkeyhost '            None => jumpfile::take_out_bare(&path, keys, self.owner, STOP_OP),' \
   '            None => jumpfile::take_out_bare(&path, &keys[..0], self.owner, STOP_OP), // knife' \
   sshkeyhost::tests::a_stopped_key_goes_out_of_the_real_files_without_the_host_lock
# SK16 a site whose line stays is cut every minute
k stopkeys '    let waits = stays && stopowed::waits(run.at, site, run.now);' \
   '    let waits = stays && stopowed::waits(run.at, site, run.now) && false; // knife' \
   stopkeys::tests::a_line_that_stays_has_its_site_cut_every_ten_minutes
# SK17 a debt written nowhere has everybody cut every minute
k stopkeys '        let its_minute = (run.now / 60).is_multiple_of(UNWRITTEN_MINUTES);' \
   '        let its_minute = (run.now / 60).is_multiple_of(UNWRITTEN_MINUTES) || true; // knife' \
   stopkeys::tests::what_is_written_nowhere_is_said_and_not_cut_every_minute
# SK18 done, though an add may have written at the same moment
k stopkeys '            if let Some(w) = word {' '            if let Some(w) = word.filter(|w| w.is_empty()) { // knife' \
   stopkeys::tests::without_the_files_own_lock_it_is_never_done
# SK19 keys in a file without a site record are passed over
k stopkeys '                Ok(k) if k.is_empty() => {}' '                Ok(k) if k.is_empty() || true => {} // knife' \
   stopkeys::tests::a_site_that_may_be_the_tenants_is_said
