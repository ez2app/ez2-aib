#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# GL1-GL7, OA1-OA2 (c2f0b 12-03; f163c dispatch L1 + 216d5 L6, ebab8 12-03 11:32 a / b / c): two operations on one site code
# never run at once whatever their actions; a plan consumed without its record still holds its target; go-live looks at
# its site again under the tables lock before it claims the name. Each knife must turn its own test red. Run from the
# repo root.
set -eo pipefail
set -eu
t() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" \
         --expect-fail "$4::tests::$5" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4::tests::$5"; }
# GL1 (a) busy matches only the same action again: an open archive lets a go-live of the site through
t site_operation_dispatch.rs '    a_target == b_target && (a == b || (CODE_ACTIONS.contains(&a) && CODE_ACTIONS.contains(&b)))' \
   '    a_target == b_target && a == b' \
   site_operation_dispatch an_unfinished_archive_holds_its_site_for_a_golive
# GL2 (c) a consumed plan with no record is not looked at
t site_operation_dispatch.rs '        if except == Some(op.as_str()) || std::fs::symlink_metadata(ops_dir.join(&op)).is_ok() {' \
   '        if true || except == Some(op.as_str()) || std::fs::symlink_metadata(ops_dir.join(&op)).is_ok() {' \
   site_operation_dispatch a_consumed_plan_without_a_record_holds_its_target
# GL3 (b) root's archived marker not read again under the lock
t site_operation_worker.rs '    if archived {' \
   '    if false && archived {' \
   site_operation_worker golive_looks_at_its_site_again_under_the_lock
# GL4 (b) the row (taken out, another domain, not waiting) not read again under the lock
#   (variants keep every variable used: CI builds them with -D warnings, 90856 12-03)
t site_operation_worker.rs '    if !waiting || d::others_open(op_place(at), "golive", &job.target, op) {' \
   '    if (false && !waiting) || d::others_open(op_place(at), "golive", &job.target, op) {' \
   site_operation_worker golive_looks_at_its_site_again_under_the_lock
# GL5 (b) another operation on the site not looked for under the lock
t site_operation_worker.rs '    if !waiting || d::others_open(op_place(at), "golive", &job.target, op) {' \
   '    if !waiting || (false && d::others_open(op_place(at), "golive", &job.target, op)) {' \
   site_operation_worker golive_looks_at_its_site_again_under_the_lock
# GL6 (b) the claim does not run the look at all
t site_operation_worker.rs '    still()?;' \
   '    let _ = still();' \
   site_operation_worker golive_looks_at_its_site_again_under_the_lock
# GL7 the worker counts its own running operation as another one (every go-live refused)
t site_operation_dispatch.rs '        if except == Some(op) {' \
   '        if false && except == Some(op) {' \
   site_operation_worker golive_looks_at_its_site_again_under_the_lock
# OA1 (M1 on 59edd2926a) an operation that is over still has its plan read: an old archive, done, holds its site
t site_operation_dispatch.rs '        if matches!(state_of(at, op, 0).as_str(), "succeeded" | "failed") {' \
   '        if false && matches!(state_of(at, op, 0).as_str(), "succeeded" | "failed") {' \
   site_operation_dispatch an_old_archive_record_holds_only_its_site_and_only_until_over
# OA2 (M1 on 59edd2926a) busy reads plans strictly: an old eight-line archive not over holds every target
t site_operation_dispatch.rs '    let v1 = l.first() == Some(&"ez2-site-plan-v1") && (8..=9).contains(&l.len());' \
   '    let v1 = l.first() == Some(&"ez2-site-plan-v1") && Stored::parse(&text).is_some();' \
   site_operation_dispatch an_old_archive_record_holds_only_its_site_and_only_until_over
echo "GL1-GL7 OA1-OA2 bit"
