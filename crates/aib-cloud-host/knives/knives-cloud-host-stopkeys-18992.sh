#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SK1-SK15 (18992 12-10, DESIGN-stop-computer-member r3 §4, §5a): a stopped key is out of every site of its tenant
# and of no other, what was open is cut once, and a run killed at any step is ended by the next. Each knife, put in,
# must turn its test red. Run from the repo root.
set -euo pipefail
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1.rs" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked "$4"; }
S=stopkeys::tests; M=stopmarks::tests; H=sshkeyhost::tests
# SK1 another tenant's site is done too
k stopkeys '    if matches!(&whose, Ok(Some(t)) if t != tenant) {' \
   '    if matches!(&whose, Ok(Some(t)) if t != tenant && t.is_empty()) { // knife' \
   $S::a_key_is_out_of_every_site_of_its_tenant_and_of_no_other
# SK2 every site of the tenant is cut, the key there or not
k stopkeys '        if has_line || mark == Some(Cut::Due) || (is_named && mark.is_none()) {' \
   '        if has_line || mark == Some(Cut::Due) || (is_named && mark.is_none()) || true { // knife' \
   $S::a_site_of_the_tenant_without_the_key_is_not_cut
# SK3 cut once only: who had the key accepted just before stays in
k stopkeys '    for round in 0..2 {' '    for round in 0..1 { // knife' \
   $S::two_keys_cut_a_site_once_and_again_after_the_pause
# SK4 "due" does not count: killed between the line and the cut, the next run does not cut
k stopkeys '        if has_line || mark == Some(Cut::Due) || (is_named && mark.is_none()) {' \
   '        if has_line || (mark == Some(Cut::Due) && false) || (is_named && mark.is_none()) { // knife' \
   $S::killed_at_any_step_the_next_run_ends_the_same
# SK5 the site is not named in "due" before its line goes
k stopkeys '            if mark != Some(Cut::Due) {' '            if mark != Some(Cut::Due) && false { // knife' \
   $S::killed_at_any_step_the_next_run_ends_the_same
# SK6 a connection that was not cut is marked cut
k stopkeys '                failed.insert(site, w);' '                failed.insert(site, w); failed.clear(); // knife' \
   $S::a_connection_that_stays_is_said_and_tried_again
# SK7 a failure about all the keys does not keep one from being blocked
k stopkeys '        let open = left.iter().any(|l| l.key.as_ref().is_none_or(|k| k == key));' \
   '        let open = left.iter().any(|l| l.key.as_ref().is_some_and(|k| k == key)); // knife' \
   $S::an_unwritten_list_does_not_keep_the_key_in
# SK8 a line an add wrote while the lock was waited for is taken out and its connection stays
k stopkeys '                if !due.contains(&key) {' '                if !due.contains(&key) && false { // knife' \
   $S::a_line_an_add_wrote_meanwhile_goes_too
# SK9 a named site is cut at every run
k stopkeys '        if has_line || mark == Some(Cut::Due) || (is_named && mark.is_none()) {' \
   '        if has_line || mark == Some(Cut::Due) || is_named { // knife' \
   $S::a_named_site_is_cut_once_though_its_line_is_gone
# SK10 a blocked key is done again
k stopkeys '        .filter(|k| !host.key_at(Stage::Blocked, tenant, k))' \
   '        .filter(|k| !host.key_at(Stage::Blocked, tenant, k) || true) // knife' \
   $S::a_blocked_key_is_passed_over
# SK11 blocked reads as done
k stopmarks '            Stage::Done => "done",' '            Stage::Done => "blocked", // knife' \
   $M::blocked_is_not_done
# SK12 a mark cut short reads as cut
k stopmarks '    Some(if text == Cut::Done.text() {' \
   '    Some(if Cut::Done.text().starts_with(&text) { // knife' \
   $M::a_mark_cut_short_is_still_due
# SK13 a temporary file left by a killed stop keeps every later one from writing
k sshkeyhost '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file()) {' \
   '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file() && false) { // knife' \
   $H::a_stopped_key_goes_out_of_the_real_files_without_the_host_lock
# SK14 a link in its place is taken away
k sshkeyhost '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file()) {' \
   '            if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file() || true) { // knife' \
   $H::a_stopped_key_goes_out_of_the_real_files_without_the_host_lock
# SK15 without the lock's file the line stays
k sshkeyhost '                jumpfile::take_out_bare(&path, keys, self.owner, STOP_OP).map_err(word)?;' \
   '                jumpfile::take_out_bare(&path, &keys[..0], self.owner, STOP_OP).map_err(word)?; // knife' \
   $H::a_stopped_key_goes_out_of_the_real_files_without_the_host_lock
