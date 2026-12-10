#!/usr/bin/env bash
# aib-knives: os=unix
# READ-swap-kill-tree-18992-1208 (9ad07 12-08) + afb95 REVIEW-pr945 M1: the scan adopts a child only while its parent
# pid is, in the same read, the process the tree recorded. A dead entry whose pid an unrelated
# newer process holds (Andy's zsh during the 12-08 swap) is nobody's parent, so that process's
# children are never adopted nor signalled. Each rule, broken, turns its own test red.
# Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rp() { python3 -I scripts/knife.py crates/aibd/src/platform/tree.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test tree "$3"; }
# RP1 a recorded pid now held by another process (same second, other unique id) still counts as the parent
rp '                        let parent_ours = running(sys, ppid, pstart) && self.unique_ok(ppid);' \
   '                        let parent_ours = (running(sys, ppid, pstart) && self.unique_ok(ppid)) || true; // knife' \
   a_child_of_a_recorded_pid_with_another_unique_id_is_not_adopted
# RP2 a recorded parent still running is not taken as the parent
rp '                        let parent_ours = running(sys, ppid, pstart) && self.unique_ok(ppid);' \
   '                        let parent_ours = running(sys, ppid, pstart) && self.unique_ok(ppid) && false; // knife' \
   a_child_of_a_recorded_parent_still_running_is_adopted
# RP3 a record whose pid another process holds now keeps the key (afb95 REVIEW-pr945 M1)
rp '                        .is_some_and(|p| reused(p.start_time(), **start, || start_fallback(**pid)))' \
   '                        .is_some_and(|p| reused(p.start_time(), **start, || start_fallback(**pid)) && false) // knife' \
   a_session_process_on_a_pid_a_dead_record_holds_is_still_stopped
