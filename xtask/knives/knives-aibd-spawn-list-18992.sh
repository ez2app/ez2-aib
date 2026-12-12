#!/usr/bin/env bash
# aib-knives: os=any
# The list of the programs aibd starts is checked by the ordinary tests (5b560 12-13). Run from the repo root.
set -eu
sl() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail aibd_spawn::tests::the_list_is_of_this_tree \
  -- cargo test -p aib-xtask --locked aibd_spawn::tests::; }
# SL1 a file that starts a program has no row
sl docs/policy/aibd-spawn-allow.tsv 'crates/aibd/src/hotkeys.rs' '# crates/aibd/src/hotkeys.rs'
# SL2 it starts one more than its row says
sl crates/aibd/src/hotkeys.rs '        let mut c = Command::new(exe);' '        let _ = Command::new(exe); let mut c = Command::new(exe);'
# SL3 a row is of a file that starts none
sl docs/policy/aibd-spawn-allow.tsv 'crates/aibd/src/host_exec.rs' 'crates/aibd/src/host_exec_gone.rs'
# SL4 a program only a test starts is counted
sl crates/aibd/src/test_script.rs '#![cfg(test)]' '#![cfg(not(windows))]'
echo "KNIVES-OK aibd-spawn-list 4"
