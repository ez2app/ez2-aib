#!/usr/bin/env bash
# Knives for the Windows Job Object (aib-sys `job`, DECISION-8 item 2):
# break one guarantee at a time and require the named test to fail.
# Windows only (the tests need the real kernel). `aib-knife` has to be on the
# PATH (xtask/ci/knife-tools.sh); it puts job.rs back after every knife, and
# ends what a test left running, so nothing holds the output open.
#
#   scripts/check-win-job-knives.sh
#
# Every knife is run, also after one that did not bite; any such one is red: a
# test that stayed green, a knife that did not build, an anchor that is gone.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 2
miss=0
# one that hangs is red after 15 minutes and the others still run
export AIB_KNIFE_LIMIT_SECS=900
# no -q: only `test NAME ... FAILED` counts
k() { aib-knife scripts/knife.py crates/aib-sys/src/job.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-sys --locked -- "$3" || miss=1; }
# no-suspended
k 'pub const SPAWN_FLAGS: u32 = CREATE_SUSPENDED | CREATE_NEW_PROCESS_GROUP;' \
  'pub const SPAWN_FLAGS: u32 = CREATE_NEW_PROCESS_GROUP; const _: u32 = CREATE_SUSPENDED;' \
  a_grandchild_whose_parent_exited_is_still_in_the_job_and_dies
# no-terminate
k 'unsafe { TerminateJobObject(jh, exit_code) }' \
  '{ let _ = (jh, exit_code); let _ = TerminateJobObject; 1 }' \
  a_grandchild_whose_parent_exited_is_still_in_the_job_and_dies
# breakaway-ok
k 'pub const LIMIT_FLAGS: u32 = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;' \
  'pub const LIMIT_FLAGS: u32 = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;' \
  a_member_cannot_break_away
# no-kill-on-close
k 'pub const LIMIT_FLAGS: u32 = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;' \
  'pub const LIMIT_FLAGS: u32 = 0; const _: u32 = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;' \
  the_owner_crashing_kills_the_tree
# assign-fail-no-kill
k $'e, REAP_LIMIT, |c| {\n            let _ = c.kill();' \
  $'e, REAP_LIMIT, |c| {\n            let _ = c; // knife: left suspended / unmanaged' \
  a_failed_assign_leaves_no_process
# resume-fail-no-kill
k $'e, REAP_LIMIT, |c| {\n            let _ = c.kill();' \
  $'e, REAP_LIMIT, |c| {\n            let _ = c; // knife: left suspended / unmanaged' \
  resume_failure_terminates_the_child
# trust-the-kill
k '    match wait_handle(child.as_raw_handle() as HANDLE, limit) {' \
  '    let _ = limit; match Ok::<bool, SysError>(true) {' \
  a_child_that_is_not_gone_is_reported_not_reaped
# break-an-exited-root
k '        if p.wait(Duration::ZERO)? {' \
  '        if false && p.wait(Duration::ZERO)? {' \
  ctrl_break_refuses_a_stale_or_foreign_identity
# break-a-non-root
k '        if !is_root {' \
  '        if !is_root && false {' \
  ctrl_break_refuses_a_member_it_did_not_start
# no-clear-last-error
k '    unsafe { SetLastError(0) };' \
  '    let _ = SetLastError;' \
  a_failure_without_last_error_is_unknown
# record-after-resume
k $'        .and_then(|()| record_member(pid, record))\n        .and_then(|()| resume(pid));' \
  $'        .and_then(|()| resume(pid))\n        .and_then(|()| record_member(pid, record));' \
  the_member_is_recorded_before_the_child_runs
# j0-no-adopt
k '        assign(raw(&j0.job))?;' \
  '        let _ = assign; // knife: J0 created but the caller is not in it' \
  the_owner_dying_before_the_assign_still_kills_the_child
# j0-inheritable
k '        assign(raw(&j0.job))?;' \
  $'        assign(raw(&j0.job))?;\n        // knife: make the J0 handle inheritable\n        unsafe { windows_sys::Win32::Foundation::SetHandleInformation(raw(&j0.job), 1, 1) };' \
  the_owner_dying_before_the_assign_still_kills_the_child
# j0-breakaway-ok
k 'pub const LIMIT_FLAGS: u32 = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;' \
  'pub const LIMIT_FLAGS: u32 = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;' \
  j0_refuses_breakaway_loudly
if [ "$miss" -ne 0 ]; then
  echo "win job knives: at least one did not bite (its line above says how)"
  exit 1
fi
echo "win job knives: all bit"
