#!/usr/bin/env bash
# aib-xtask knife-fleet queue knives QK0-QK8 (⑦, 001c4 12-17; afb95 REVIEW-r45-knife-fleet-queue-handoff-r0
# M1-M4, L1, L2): a host that drops out is taken over by another, one script at a time. Each knife
# breaks one rule and must turn its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kq() { python3 -I scripts/knife.py xtask/src/knife_fleet_queue.rs "$1" "$2" --expect-fail "$3" \
       -- cargo test -p aib-xtask --locked "knife_fleet_queue::tests::$3"; }
# QK0 control: a comment changes, the eight queue tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name QK0 \
  --mark xtask/src/knife_fleet_queue.rs '/// How long a claim may take before it is LOST: twice the estimate and ten minutes to get ready;' \
  --run 'test knife_fleet_queue::tests::=8' \
  -- cargo test -p aib-xtask --locked knife_fleet_queue::tests
# QK1 (M1) a host whose script went LOST is free at once: it takes another while the first may still run
kq '                    b.hosts.insert(h, HostSt::Unsure(id));' \
   '                    b.hosts.insert(h, HostSt::Free); drop(id); // knife' \
   a_stuck_host_takes_no_second_script_and_another_takes_over
# QK2 (M2) a ledger with NOT-RUN rows is DONE
kq '    if not_run > 0 {' '    if not_run > statuses.len() { // knife' \
   done_needs_the_head_every_row_and_no_not_run
# QK3 (M2) a ledger of another head is DONE
kq '    if m["commit"].as_str() != Some(commit) {' \
   '    if m["commit"].as_str() != Some(commit) && commit.is_empty() { // knife' \
   done_needs_the_head_every_row_and_no_not_run
# QK4 (M2) a ledger short of rows is DONE
kq '    if seen.len() != sc.knives.len() {' '    if seen.len() > sc.knives.len() { // knife' \
   done_needs_the_head_every_row_and_no_not_run
# QK5 (M3) a late whole run with another result is not compared
kq '                    if !diff.is_empty() {' '                    if diff.len() > chosen.len() { // knife' \
   a_late_whole_run_is_compared_and_a_different_one_is_red
# QK6 (M4) the ledger is not checked against the sha its DONE named
kq '                if d["ledger_sha"].as_str() != Some(sha.as_str()) {' \
   '                if d["ledger_sha"].as_str() != Some(sha.as_str()) && sha.is_empty() { // knife' \
   merge_checks_the_ledger_against_the_done_event
# QK7 (L1) a plan without an estimate gives a ttl of 0
kq '        3600' '        0 // knife' ttl_is_never_zero
# QK8 (L2) a restarted coordinator writes no RESUME
kq '    let resumed = ev.all.len() > 1;' '    let resumed = ev.all.len() > usize::MAX - 1; // knife' \
   a_restart_resumes_an_open_claim
