#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# HW1 (DESIGN-hostmode-3e53b-1123 §5 W4, GAP-hostmode-windows-c2f0b-1129 item 1): on Windows a stopped host run ends
# with everything it started (the ssh a ProxyJump starts), because the run is started inside its own Job Object.
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
kn() { python3 -I scripts/knife.py crates/aibd/src/host_exec.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test host_exec_tree_windows "$3" || fail=1; }
# HW1 the run is started outside its Job: the stop ends ssh.exe alone, the jump's ssh stays (bites a_stop_kills_the_whole_tree: jump_child_left_running)
kn '    let spawned = job.spawn(&mut c).ok();' '    let spawned = c.spawn().ok();' a_stop_kills_the_whole_tree
ks() { python3 -I scripts/knife.py crates/aibd/src/host_ssh.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test host_exec_tree_windows "$3" || fail=1; }
# HW2 (3e53b REVIEW-hostwin4 N2) ssh.exe is started with no environment at all: it ends at once, no host run connects (bites the_system_ssh_reaches_the_network_with_systemroot_alone)
ks '        cmd.env("SystemRoot", root);' '        let _ = root;' the_system_ssh_reaches_the_network_with_systemroot_alone
exit "$fail"
