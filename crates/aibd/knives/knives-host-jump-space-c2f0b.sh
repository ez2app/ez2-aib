#!/usr/bin/env bash
# aib-knives: os=unix
# host_exec through the jump from a folder with a blank (ebab8 11-29 10:36: rc 255, "Can't open user config file
# /Users/andyimkt/Library/Application"): -F names the run file alone and ssh starts in the run folder.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
hj() { python3 -I scripts/knife.py crates/aibd/src/host_jump.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "host_jump::tests::$3"; }
hx() { python3 -I scripts/knife.py crates/aibd/src/host_exec.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "host_jump::tests::$3"; }
# HJ1 -F is handed the whole path again: the jump's ssh is cut at the blank
hj '        name.into(),' '        config.with_file_name(name).display().to_string(), // knife (uses name: no unused-variable fake bite)' \
   the_jump_reads_the_run_file_from_a_folder_with_a_blank
# HJ2 ssh is not started in the run folder: the bare name finds no file
hx '        c.current_dir(d);' '        let _ = d; // knife' \
   the_jump_reads_the_run_file_from_a_folder_with_a_blank
# HJ3 any name goes to -F (a path, another run file, upper case)
hj "        .filter(|n| run_name_ok(n, \"cf\"))" "        .filter(|n| run_name_ok(n, \"cf\") || !n.is_empty()) // knife" \
   both_blocks_pin_what_a_direct_connection_pins
