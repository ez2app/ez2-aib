#!/usr/bin/env bash
# aib-knives: job=cloud-host-knives
# GL1-GL7 (c2f0b 12-03; f163c dispatch L1 + 216d5 L6, ebab8 12-03 11:32 a / b / c): two operations on one site code
# never run at once whatever their actions; a plan consumed without its record still holds its target; go-live looks at
# its site again under the tables lock before it claims the name. Each knife must turn its own test red. Run from the
# repo root.
set -eo pipefail
set -eu
t() { python3 -I scripts/knife.py "crates/aib-cloud-host/src/$1" "$2" "$3" \
         --expect-fail "$4::tests::$5" \
         -- cargo test -p aib-cloud-host --locked --bin aib-cloud-host "$4::tests::$5"; }
D=site_operation_dispatch
W=site_operation_worker
# GL1 (a) busy matches only the same action again: an open archive lets a go-live of the site through
t $D.rs $'        if same_target(&plan.action, &plan.target, action, target)\n' \
   $'        if plan.action == action && plan.target == target\n' \
   $D an_unfinished_archive_holds_its_site_for_a_golive
# GL2 (c) a consumed plan with no record is not looked at
t $D.rs '        if same_target(&plan.action, &plan.target, action, target) {' \
   '        if false && same_target(&plan.action, &plan.target, action, target) {' \
   $D a_consumed_plan_without_a_record_holds_its_target
# GL3 (b) root's archived marker not read again under the lock
t $W.rs '    if archived {' \
   '    if false && archived {' \
   $W golive_looks_at_its_site_again_under_the_lock
# GL4 (b) the row (taken out, another domain, not waiting) not read again under the lock
t $W.rs '    if !waiting || d::others_open(op_place(at), "golive", &job.target, op) {' \
   '    if d::others_open(op_place(at), "golive", &job.target, op) {' \
   $W golive_looks_at_its_site_again_under_the_lock
# GL5 (b) another operation on the site not looked for under the lock
t $W.rs '    if !waiting || d::others_open(op_place(at), "golive", &job.target, op) {' \
   '    if !waiting {' \
   $W golive_looks_at_its_site_again_under_the_lock
# GL6 (b) the claim does not run the look at all
t $W.rs '    still()?;' \
   '    let _ = still();' \
   $W golive_looks_at_its_site_again_under_the_lock
# GL7 the worker counts its own running operation as another one (every go-live refused)
t $D.rs '        if except == Some(op) {' \
   '        if false && except == Some(op) {' \
   $W golive_looks_at_its_site_again_under_the_lock
echo "GL1-GL7 bit"
