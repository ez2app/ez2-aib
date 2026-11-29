#!/usr/bin/env bash
# aib-knives: os=macos   # set_low's own test is macOS only (setpriority; Windows lowers the Job)
# P1 perf-thermal (DESIGN-plugins-perf-clean-ebab8-1127 r1 §B; 3e53b PRE-READ-plugins-perf-clean r1
# B1, knife P1): lowering a session's processes checks each recorded pid's start time and unique id
# right before the call; by pid alone a reused pid (another program) would be lowered.
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
pt() { python3 -I scripts/knife.py crates/aibd/src/platform/tree.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test tree "$3" || fail=1; }
# P1 a recorded pid is lowered by the pid alone (no start time / unique id check)
pt '            let ours = running_now(pid, start) && self.unique_ok(pid);' '            let ours = { let _ = (running_now(pid, start), self.unique_ok(pid)); true };' set_low_never_lowers_a_reused_pid
exit "$fail"
