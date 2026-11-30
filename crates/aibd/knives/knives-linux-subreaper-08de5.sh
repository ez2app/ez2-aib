#!/usr/bin/env bash
# aib-knives: os=unix   # the subreaper tests are cfg(target_os = "linux"); on macOS this file skips itself (no os=linux header value)
# 3e53b RULING-linux-stop-unconfirmed 甲: aibd as the child subreaper on Linux.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
if [ "$(uname -s)" != Linux ]; then echo "SKIP linux-subreaper: not Linux"; exit 0; fi
lr() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test linux_subreaper "$4"; }
ll() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
# LS1 the subreaper is never set (M2)
lr crates/aibd/src/platform/subreaper.rs \
   '    if prctl::set_child_subreaper(true).is_err() {' \
   '    if false && prctl::set_child_subreaper(true).is_err() { // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LS2 On without reading it back (M2)
ll crates/aibd/src/platform/subreaper.rs \
   '    read_back(prctl::get_child_subreaper().map_err(|_| ()))' \
   '    read_back(prctl::get_child_subreaper().map(|_| true).map_err(|_| ())) // knife' \
   the_set_is_read_back_and_comes_before_the_runtime
# LS3 the reap takes any child (waitpid(-1)), not the one pid (M3)
lr crates/aibd/src/platform/subreaper.rs \
   '            Id::Pid(nix::unistd::Pid::from_raw(raw)),' \
   '            { let _ = raw; Id::All }, // knife' \
   reaping_an_adopted_pid_leaves_aibds_own_children_to_their_wait
# LS4 an exited (zombie) process counts as still running (M4)
lr crates/aibd/src/platform/tree.rs \
   '        Some(p) if matches!(p.status(), ProcessStatus::Zombie | ProcessStatus::Dead) => Ident::Gone,' \
   '        Some(p) if matches!(p.status(), ProcessStatus::Dead) => Ident::Gone, // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
# LS5 what the stop found and aibd adopted is never reaped (M3: pids.max)
lr crates/aibd/src/platform/tree.rs \
   '                let _ = super::subreaper::reap_adopted(pid);' \
   '                let _ = pid; // knife' \
   a_double_forked_setsid_grandchild_is_adopted_stopped_reaped_and_observed_clean
