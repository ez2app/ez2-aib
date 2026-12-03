#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# GL1-GL13 (6770f 12-02, go-live on the entry, plan A; GL12-13 f163c 20:47 M1 the health policy; ebab8 10:47 / 10:48 / 11:47 / 12:16 / 12:18, f163c L2 / M1 / L, 3e53b L5 / L8 / L11): the one-time
# block goes on, both names are fetched back, one write takes it off and puts the own block on; every way out after
# the one-time block is on goes through the one way back (the file before go-live put back and read back); a one-time
# block left behind refuses the next go-live; step 0 runs again once it is off; the own block has no http:// block of
# its own (Caddy's 308 on 80); the two kept copies never share a name. Each knife must turn its test red.
# Run from the repo root.
set -eo pipefail
set -eu
sl() { python3 -I scripts/knife.py crates/aib-cloud-host/src/sitelive.rs "$1" "$2" \
         --expect-fail "sitelive::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "sitelive::tests::$3"; }
sf() { python3 -I scripts/knife.py crates/aib-cloud-host/src/owndomain_entry.rs "$1" "$2" \
         --expect-fail "sitelive::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "sitelive::tests::$3"; }
sw() { python3 -I scripts/knife.py crates/aib-cloud-host/src/site_operation_worker.rs "$1" "$2" \
         --expect-fail "site_operation_worker::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "site_operation_worker::tests::$3"; }
gt() { python3 -I scripts/knife.py crates/aib-cloud-host/src/gate.rs "$1" "$2" \
         --expect-fail "gate::tests::$3" \
         -- cargo test -p aib-cloud-host --locked --bin ez2-host-gate "gate::tests::$3"; }
# GL1 a way out after the one-time block is on that does not put the file before go-live back
sl '        Err((code, why)) => golive_undo(runner, &before, &text, code, &why),' \
   '        Err((code, why)) => if code.is_empty() { golive_undo(runner, &before, &text, code, &why) } else { GoLiveEnd::Failed(code, why) }, // knife' \
   golive_entry_puts_the_file_before_back_on_every_failure
# GL2 the own block planned on top of the one-time block (it would stay)
sl '    let planned = match edge_with_block(&text, go.site, go.names, &own_block) {' \
   '    let planned = match edge_with_block(&with, go.site, go.names, &own_block) { // knife' \
   golive_entry_takes_the_one_time_block_off_and_goes_live
# GL3 no step 0 once the one-time block is off
sl '    let again = shield_check_with(runner, live, health);' \
   '    let again: Vec<String> = { let _ = (live, health); Vec::new() }; // knife' \
   golive_entry_puts_the_file_before_back_on_every_failure
# GL4 a one-time block left behind is not looked for
sl '    let left = aib_cloud::shield::reach_left(&text);' \
   '    let left = aib_cloud::shield::reach_left(""); // knife' \
   golive_entry_refuses_a_one_time_block_left_behind
# GL5 the second kept copy takes the first one's name (the file before go-live lost)
sl '    edge_write_kept_as(runner, planned, "-reach").map_err(|e| ("unavailable", e))?;' \
   '    edge_write_kept_as(runner, planned, "").map_err(|e| ("unavailable", e))?; // knife' \
   golive_entry_takes_the_one_time_block_off_and_goes_live
# GL6 the own block with http:// names (no 308 from Caddy on 80)
sf '        names.join(", ")' \
   '        names.iter().map(|n| format!("http://{n}")).collect::<Vec<_>>().join(", ") // knife' \
   golive_entry_takes_the_one_time_block_off_and_goes_live
# GL7 with_www signed, the www name left out of go-live
sw '        names.push(format!("www.{domain}"));' \
   '        names.push(domain.clone()); // knife' \
   golive_claims_once_then_settles_the_books
# GL8 go-live without the host lock (f163c M1, 3e53b L8)
sl '    match crate::opstore::under_lock(p, op, pid, || Ok(go())) {' \
   '    match Ok::<GoLiveEnd, String>({ let _ = (p, op, pid); go() }) { // knife' \
   golive_runs_holding_the_host_lock
# GL9 go-live carried out before it is open on the host (ebab8 12:18 one)
sw '    if !does.golive_open() {' \
   '    if false && !does.golive_open() { // knife' \
   golive_is_refused_until_it_is_open
# GL10 an http:// left in the entry after go-live (f163c L: the no-http assertion on its own)
sf 'reverse_proxy {ip}:80' \
   'reverse_proxy http://{ip}:80' \
   golive_entry_takes_the_one_time_block_off_and_goes_live
# GL11 the golive line for every site, live ones too (fc7f9 12:39: aibd keeps 64 lines)
gt '                for c in by_domain.iter().filter(|c| c.mark == Mark::Waiting) {' \
   '                for c in by_domain.iter().filter(|c| c.mark == Mark::Waiting || true) { // knife' \
   the_owners_site_list_says_golive_only_for_a_site_waiting_for_dns
# GL12 the check before the writes reads the entry without the host's health policy (f163c 20:47 M1)
sl '    let unguarded = aib_cloud::shield::findings_with(&planned, &own, health);' \
   '    let unguarded = { let _ = health; aib_cloud::shield::findings(&planned, &own) }; // knife' \
   golive_entry_reads_the_entry_with_the_health_policy
# GL13 step 0 after the writes reads the entry without the policy go-live was given
sl '    let again = shield_check_with(runner, live, health);' \
   '    let again = { let _ = health; shield_check(runner, live) }; // knife' \
   golive_entry_reads_the_entry_with_the_health_policy
