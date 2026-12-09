#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# SWH (001c4 12-10, customer ssh P2b-2 on 18992's SshHost; DESIGN-p2b-sshkey-sweep r1-r4, P2a-0 r1 §4 /
# §7b / §7c, r3 §H): the host's sweep writes the jump file first and stops a site whose jump write
# failed, writes nothing in a dry run, refuses to run before the cut-over, counts a failed disconnect,
# leaves an orphan's (missing) hop alone, takes only its three ways of being called; archive, owner
# removal and site remove stop on drop_site before anything is taken down. RealHost's own knives are
# RH1-15 (knives-cloud-host-sshkeyhost-001c4.sh); SWH7-16 moved there. Each knife must turn its own
# test red. Run from the repo root.
set -eo pipefail
set -eu
k() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# SWH1 a failed jump write goes on to the container
k sshkeysweep.rs '            return write_rc(&bad);' \
  '            rc = worse(rc, write_rc(&bad)); // knife' \
  sshkeysweep::tests::a_failed_jump_write_stops_that_site_and_the_others_are_still_swept
# SWH2 a dry run writes
k sshkeysweep.rs '        if dry {' \
  '        if dry && false { // knife' \
  sshkeysweep::tests::a_dry_run_writes_nothing_and_prints_each_plan
# SWH3 no jump block is only logged
k sshkeysweep.rs $'"refused:not_cut_over"));\n                return 2;' \
  $'"refused:not_cut_over"));\n                return 0; // knife' \
  sshkeysweep::tests::no_jump_block_stops_the_run_and_a_different_one_is_only_logged
# SWH4 a failed disconnect is not counted
k sshkeysweep.rs '    if plan.disconnect && host.disconnect(code, site).is_err() {' \
  '    if plan.disconnect && host.disconnect(code, site).is_err() && false { // knife' \
  sshkeysweep::tests::a_failed_disconnect_is_four_after_the_files_are_written
# SWH5 an orphan's hop (it has no record) is "closed"
k sshkeysweep.rs '            hop_on: site.as_ref().is_some_and(|s| s.hop_on),' \
  '            hop_on: site.as_ref().is_none_or(|s| s.hop_on), // knife' \
  sshkeysweep::tests::the_jump_file_is_written_before_the_container_then_the_sessions_are_cut
# SWH6 a misspelt --dry-run sweeps
k sshkeysweep.rs '        [a] if a == "--dry-run" => Ok(Ask::DryRun),' \
  '        [a] if a.starts_with("--dry") => Ok(Ask::DryRun), // knife' \
  sshkeysweep::tests::the_arguments_are_one_of_three_and_the_units_print_word_for_word
# SWH17 archive goes on after drop_site failed
k site_archive.rs '    if let Err(bad) = host.drop_ssh(&row.site) {' \
  '    if let Err(bad) = host.drop_ssh(&row.site).or(Ok::<(), crate::sshkeycmd::DropBad>(())) { // knife' \
  site_archive::tests::archive_takes_the_site_s_ssh_keys_first_and_a_stop_there_changes_nothing
# SWH18 owner removal goes on to DNS after drop_site failed
k site_remove_op.rs '    if let Err(bad) = host.drop_ssh(&row.site) {' \
  '    if let Err(bad) = host.drop_ssh(&row.site).or(Ok::<(), crate::sshkeycmd::DropBad>(())) { // knife' \
  site_remove_op::tests::the_ssh_keys_go_before_dns_and_a_stop_there_leaves_the_container
# SWH19 site remove destroys after drop_site failed
k siteremovecmd.rs '            host.drop_ssh(held, &spec.code).map_err(|b| {' \
  '            host.drop_ssh(held, &spec.code).or(Ok::<(), crate::sshkeycmd::DropBad>(())).map_err(|b| { // knife' \
  siteremovecmd::tests::the_ssh_keys_go_in_the_destroy_step_and_a_stop_there_destroys_nothing
