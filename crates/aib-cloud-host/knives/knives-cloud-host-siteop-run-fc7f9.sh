#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# site-op-run, the root worker behind the gate's site operations (fc7f9 12-01): each knife takes
# away one check the worker makes before it changes anything, and the test that names it must fail.
set -euo pipefail
wk() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" \
         --expect-fail "site_operation_worker::tests::$4" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# the gate writes no proof beside the operation
wk site_operation_dispatch.rs '            &format!("{op}.proof"),' \
   '            &format!("{op}.proofx"), // knife' \
   create_runs_once_after_every_check
# started twice, the worker carries the operation out twice
wk site_operation_worker.rs '    // 1. claim: a new result file, or this run does nothing' \
   '    let _ = std::fs::remove_file(at.results.join(op)); // knife' \
   create_runs_once_after_every_check
# a plan changed in the gate's store is run
wk site_operation_worker.rs '    if s.id() != plan_id || s.tenant != gate_tenant || s.serial != serial {' \
   '    if s.id() != plan_id && false || s.tenant != gate_tenant || s.serial != serial { // knife' \
   a_plan_changed_in_the_store_is_refused
# a plan consumed under another operation is run under this one
wk site_operation_worker.rs '    if marker != format!("{op}\n") {' \
   '    if marker != format!("{op}\n") && false { // knife' \
   a_plan_consumed_by_another_operation_is_refused
# the proof is not bound to this plan
wk site_operation_worker.rs '        .and_then(|l| l.strip_prefix(plan_id))' \
   '        .and_then(|l| l.get(64..)) // knife' \
   a_proof_of_another_plan_is_refused
# a signature that is not the owner's is taken
wk site_operation_worker.rs '    .map_err(|_| "forbidden")?;' \
   '    .map_err(|_| "forbidden").unwrap_or(()); // knife' \
   a_signature_that_is_not_the_owners_is_refused
# no tenant map: a tenant is made up
wk site_operation_worker.rs '    .ok_or("no_tenant")?;' \
   '    .unwrap_or_else(|| "t-4my9g4".to_owned()); // knife' \
   no_tenant_map_no_work
# a domain another table took since the plan is opened again
wk site_operation_worker.rs '            if taken(at.tables, rule, &s.target).ok_or("no_table")? {' \
   '            if taken(at.tables, rule, &s.target).ok_or("no_table")? && false { // knife' \
   a_domain_taken_since_the_plan_is_refused
# a site gone from the tenant's table is archived
# (pv15 the archive arm now takes the row for its signed domain: the same let-else opens three
# arms, so the anchor runs from "archive" to the signed-domain check)
wk site_operation_worker.rs $'        "archive" => {\n            let Some(row) = mine.iter().find(|c| c.code == s.target) else {\n                return Err("forbidden");\n            };\n            if !archive_as_signed(&s, &row.domain) {' \
   $'        "archive" => {\n            let found = mine.iter().find(|c| c.code == s.target); // knife\n            if !found.is_none_or(|row| archive_as_signed(&s, &row.domain)) {' \
   a_site_gone_from_the_table_is_not_archived
# a new table line may reuse another table's container number
wk site_operation_worker.rs '        .any(|c| c.vmid == vmid || c.site == site || same_name(c))' \
   '        .any(|c| c.site == site || same_name(c)) // knife' \
   publish_adds_one_checked_line
# an operation stamped outside the plan's life is run
wk site_operation_worker.rs '    if t < s.issued || t > s.expires || t > now {' \
   '    if (t < s.issued || t > s.expires || t > now) && false { // knife' \
   an_operation_outside_the_plans_life_is_refused
ak() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" \
         --expect-fail "site_archive::tests::$4" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4"; }
# archive: another tenant's site is stopped
ak site_archive.rs '    if aib_cloud::site::record_tenant(&rec) != Some(tenant) {' \
   '    if aib_cloud::site::record_tenant(&rec) != Some(tenant) && false { // knife' \
   another_tenants_site_is_not_touched
# archive: a row naming another container is acted on
ak site_archive.rs '    if spec.ct != row.vmid || spec.primary() != row.domain || spec.code != row.site {' \
   '    if spec.ct != row.vmid && false || spec.primary() != row.domain || spec.code != row.site { // knife' \
   a_row_that_names_another_container_is_not_touched
# archive: an archived site is archived again
ak site_archive.rs '        Ok(Some(a)) if a["state"] == "archived" => {' \
   '        Ok(Some(a)) if a["state"] == "archived" && false => { // knife' \
   an_archived_site_is_not_archived_again
# archive: the container is left running
ak site_archive.rs '    if status.trim() != "stopped" {' \
   '    if status.trim() == "stopped" { // knife' \
   archive_takes_the_site_off_the_edge_stops_it_and_keeps_it
# archive: an edge configuration that did not validate is carried on from
ak site_archive.rs '        if host.write_entry(t).is_err() {' \
   '        if host.write_entry(t).is_err() && false { // knife' \
   a_step_that_fails_after_the_record_needs_a_person
# 08de5 M1: the tenant table is written without its lock
wk site_operation_worker.rs '    // same tenant each write the list without the other'"'"'s line' \
   '    let take_lock = |_: &Path| Some(()); // knife: publish takes no lock' \
   publish_waits_for_the_table_lock
# 08de5 M2: a plan is carried out again under a new operation id
wk site_operation_worker.rs '            let done = match claim_plan(at.results, &job.plan_id) {' \
   '            let done = match claim_plan(at.results, &job.plan_id).or(Ok::<(), &str>(())) { // knife' \
   a_plan_is_carried_out_once_under_any_operation_id
# ebab8 21:59: archiving without the host lock
ak site_archive.rs '    if let Err(c) = host.lock() {' \
   '    if let Err(c) = Some(()).map_or_else(|| host.lock(), Ok) { // knife' \
   archive_takes_the_site_off_the_edge_stops_it_and_keeps_it
# 08de5 L6: a site left half archived is answered as archived
ak site_archive.rs '        Ok(Some(_)) => return Done::NeedsRecovery("archive_unverified"),' \
   '        Ok(Some(_)) => return Done::Failed("already_archived"), // knife' \
   a_site_left_half_archived_is_not_called_archived
# CONTRACT §43: an archived site is offered the archive button again
ak site_archive.rs '        || host.mark_archived(&row.code).is_err()' \
   '        || Some(()).map_or_else(|| host.mark_archived(&row.code), Ok).is_err() // knife' \
   archive_takes_the_site_off_the_edge_stops_it_and_keeps_it
python3 -I scripts/knife.py crates/aib-cloud-host/src/gate.rs \
  '                    let can = if archived { "no" } else { "yes" };' \
  '                    let can = if archived && false { "no" } else { "yes" }; // knife' \
  --expect-fail gate::tests::the_owners_site_list_says_which_sites_may_be_archived \
  -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host the_owners_site_list_says_which_sites_may_be_archived
# 08de5 L8: an archived site whose marker was lost keeps its button for ever
ak site_archive.rs '            let _ = host.mark_archived(&row.code);' \
   '            // knife: the marker is not written again' \
   an_archived_site_is_not_archived_again
# 3e53b M1: a plan run after its end, judged by the operation id alone
wk site_operation_worker.rs '    if now < s.issued || now > s.expires.saturating_add(START_GRACE_SECS) {' \
   '    if (now < s.issued || now > s.expires.saturating_add(START_GRACE_SECS)) && false { // knife' \
   a_plan_run_after_its_end_on_roots_clock_is_refused
echo "knives-cloud-host-siteop-run-fc7f9: 24 bit"
