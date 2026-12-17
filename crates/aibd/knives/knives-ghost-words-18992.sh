#!/usr/bin/env bash
# aib-knives: os=unix
# GA5: (owner_ok.rs; 18992 12-18; afb95 REVIEW-ghost-seats decision 1): the batch's fingerprint window
# names the safe seats on it. Broken, its test turns red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ow() { python3 -I scripts/knife.py crates/aibd/src/owner_ok.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_act::tests::$3"; }
# GA5 the safe seats are not named
ow '                format!("。含安全席 {}", safe.join("、"))' '                format!("。含安全席 {}", safe.len())' \
   the_rest_windows_name_the_seat_what_blocks_and_the_batch
