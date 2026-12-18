#!/usr/bin/env bash
# aib-knives: os=unix
# GA5, GM1 (owner_ok.rs; 18992 12-18; afb95 REVIEW-ghost-seats decision 1, REVIEW-r46-ghost-43b843c81
# M1): the batch's fingerprint window names the safe seats on it; a program's name is in the end
# window whole or the window is not opened, never cut. Broken, its test turns red. Run from the
# repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ow() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_act::tests::$3"; }
# GA5 the safe seats are not named
ow '                format!("。含安全席 {}", safe.join("、"))' '                format!("。含安全席 {}", safe.len())' \
   the_rest_windows_name_the_seat_what_blocks_and_the_batch
ow2() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_end::tests::$3"; }
# GM1 (afb95 M1) a name longer than the window shows is put in it
ow2 '                    && e.chars().count() <= crate::ghost_end::EXE_SHOWN' \
    '                    && e.chars().count() <= crate::ghost_end::EXE_SHOWN * 2' \
    a_name_too_long_for_the_window_is_refused_not_cut
