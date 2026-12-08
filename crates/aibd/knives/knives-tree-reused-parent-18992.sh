#!/usr/bin/env bash
# aib-knives: os=unix
# READ-swap-kill-tree-18992-1208 (9ad07 12-08): the scan adopts a child only while its parent
# pid is, in the same read, the process the tree recorded. A dead entry whose pid an unrelated
# newer process holds (Andy's zsh during the 12-08 swap) is nobody's parent, so that process's
# children are never adopted nor signalled. Each rule, broken, turns its own test red.
# Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rp() { python3 -I scripts/knife.py crates/aibd/src/platform/tree.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test tree "$3"; }
# RP1 a reused recorded pid still counts as the parent (only the age check left)
rp '                        let parent_ours = running(sys, ppid, pstart) && self.unique_ok(ppid);' \
   '                        let parent_ours = (running(sys, ppid, pstart) && self.unique_ok(ppid)) || true; // knife' \
   a_child_of_a_reused_recorded_pid_is_never_adopted_nor_signalled
# RP2 a recorded parent still running is not taken as the parent
rp '                        let parent_ours = running(sys, ppid, pstart) && self.unique_ok(ppid);' \
   '                        let parent_ours = running(sys, ppid, pstart) && self.unique_ok(ppid) && false; // knife' \
   a_child_of_a_recorded_parent_still_running_is_adopted
