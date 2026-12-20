#!/usr/bin/env bash
# aib-knives: os=unix
# GA10: (page_prefs.rs; 18992 12-18; afb95 REVIEW-ghost-seats decision 2): a muted outside program is a bare
# name, never a path. Broken, its test turns red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
pp() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "page_prefs::tests::$3"; }
# GA10 a path is taken as a program name
pp "                    && !n.chars().any(|c| c == '/' || c == '\\\\' || c.is_control())" '                    && !n.chars().any(|c| c.is_control())' \
   ghost_mute_takes_seat_ids_with_known_kinds_and_bare_program_names
