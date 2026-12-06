#!/usr/bin/env bash
# aib-seathook sheetguard knives (fc7f9 12-06, HOOK-sheet-snippet-guard-fc7f9-1206-r1, c2f0b r1 可).
# Same runner as knives-01-prepush.sh (crates/aib-knife/run-knives.sh rust). Run from the repo root.
# Each knife must turn its own test red.
# aib-knives: os=unix
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
set -eu
sk() { python3 -I scripts/knife.py "crates/aib-seathook/src/$1" "$2" "$3" --expect-fail "$4" \
         -- cargo test -p aib-seathook --locked $5; }
# SGD1 a shell that names a sheet runs it (bash SIGN-x.sh passes)
sk sheetguard.rs '                Err("a shell only as bash -n <file>".into())' \
   '                targets_ok(redirs, none) // knife' \
   table_rows_5_to_27_are_g_wl '--test sheetguard'
# SGD2 ssh / scp / rsync with a sheet is no longer its own rule (falls to G-WL)
sk sheetguard.rs '        if SSH_LIKE.contains(&name.as_str()) {' \
   '        if false && SSH_LIKE.contains(&name.as_str()) { // knife' \
   table_rows_1_to_4_ssh_like_is_g_ssh '--test sheetguard'
# SGD3 a heredoc body or a comment that names a sheet counts as naming one (writing a document is blocked)
sk sheetguard.rs '        if !skip.iter().any(|&(a, b)| n >= a && n < b) {' \
   '        if n < usize::MAX { // knife' \
   everyday_commands_that_name_a_sheet_still_pass '--test sheetguard'
# SGD4 a seat that cannot be told is let through (c2f0b L1)
sk sheetguard.rs '        None => true,' '        None => false, // knife' \
   seat_that_cannot_be_told_is_judged '--test sheetguard'
# SGD5 timeout in front of ssh is not taken off, so timeout 15 ssh … < SIGN-x is not G-SSH
sk sheetguard.rs '            "timeout" => &["-s", "-k", "--signal", "--kill-after"],' \
   '            "timeout-knife" => &["-s", "-k", "--signal", "--kill-after"],' \
   more_ways_round_that_are_still_caught '--test sheetguard'
# SGD6 a heredoc body handed to a shell, ssh or an interpreter names nothing (c2f0b dbf9afedd4 M1)
sk sheetguard.rs '            if names_sheet(body) {' \
   '            if false && names_sheet(body) { // knife' \
   heredoc_bodies_given_to_a_shell_ssh_or_interpreter_count '--test sheetguard'
# SGD7 a body handed to cat that a shell reads down the pipe names nothing (c2f0b 9b2fe26fea M1′)
sk sheetguard.rs '    if runner && all_bodies.iter().any(|b| names_sheet(b)) {' \
   '    if runner && all_bodies.iter().any(|b| names_sheet(b)) && false { // knife' \
   a_body_given_to_cat_still_counts_when_a_runner_is_down_the_pipe '--test sheetguard'
# SGD8 SIGN- anywhere counts (DESIGN-notes.md is blocked again; f163c r3 L1)
sk sheetguard.rs '    text.contains("sheetcut/") || text.match_indices("SIGN-").any(|(i, _)| word_start(i))' \
   '    text.contains("sheetcut/") || text.match_indices("SIGN-").any(|(i, _)| word_start(i) || i < usize::MAX) // knife' \
   sign_counts_only_at_the_start_of_a_word '--test sheetguard'
