#!/usr/bin/env bash
# aib-knives: os=unix
# GA7–GA9 (ghost_read.rs; 18992 12-18; DESIGN-ghost-seats-9ad07-1218 r1 §2, afb95 M3): a seat that says it
# decides waits; a mute is per seat and kind; the status line is one line. Each rule, broken,
# turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
gr() { python3 -I scripts/knife.py crates/aibd/src/ghost_read.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "ghost_read::tests::$3"; }
# GA7 decide is not waiting
gr '        "reply" | "decide" => Some(Said::Waits),' '        "reply" => Some(Said::Waits),' \
   the_status_line_words_are_read_as_the_judge_needs_them
# GA8 any mute of a seat mutes every kind
gr '.is_some_and(|ks| ks.iter().any(|k| k.as_str() == Some(kind)))' '.is_some_and(|ks| !ks.is_empty() || kind.is_empty())' \
   a_seats_mute_is_per_kind
# GA9 the status line keeps its newlines
gr $'    let one = item.replace([\'\\n\', \'\\r\'], " ");' $'    let one = item.replace([\'\\r\'], " ");' \
   the_status_text_is_one_line_and_cut
