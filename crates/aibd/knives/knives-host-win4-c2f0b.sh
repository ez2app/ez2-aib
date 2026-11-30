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
# the values moved to the platform layer (platform::system_values; 3e53b REVIEW-c2f0b-ez2after-four L1)
ks() { python3 -I scripts/knife.py crates/aibd/src/platform/mod.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test host_exec_tree_windows "$3" || fail=1; }
# HW2 (3e53b REVIEW-hostwin4 N2) ssh.exe gets no SystemRoot: it starts but cannot use the network (bites the_system_ssh_reaches_the_network_with_the_two_names_it_needs)
ks '        c.env("SystemRoot", root);' '        let _ = root;' the_system_ssh_reaches_the_network_with_the_two_names_it_needs
# HW5 (andywin 11-29 probe) ssh.exe gets no ProgramData: it ends at once and says nothing, no host run starts (bites the same test)
ks '        c.env("ProgramData", data);' '        let _ = data;' the_system_ssh_reaches_the_network_with_the_two_names_it_needs
kr() { python3 -I scripts/knife.py crates/aibd/src/receipt_link.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3" || fail=1; }
# HW3 the receipts key's ssh-keygen is started with no environment again (bites receipt_link::tests::windows_ssh_keygen_makes_the_receipts_key: receipts_key_not_made)
kr '        let made = crate::host_ssh::system_env(&mut Command::new(keygen))' '        let made = Command::new(keygen).env_clear()' receipt_link::tests::windows_ssh_keygen_makes_the_receipts_key
# HW4 (3e53b REVIEW-hostwin4 L1) a receipts key others may read is used on Windows (bites the same test: open_key_taken)
kr '        && crate::platform::windows::verify_owner_only(p).is_ok()' '        && (crate::platform::windows::verify_owner_only(p).is_ok() || p.exists())' receipt_link::tests::windows_ssh_keygen_makes_the_receipts_key
exit "$fail"
