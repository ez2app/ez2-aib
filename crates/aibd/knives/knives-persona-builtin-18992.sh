#!/usr/bin/env bash
# aib-knives: os=any
# PBR1–PBR3 (18992 12-12, 001c4 r25 run 2): with a cards file that cannot be read the built-in persona
# is still named (seat list, sender's label, window) and still starts again after aibd restarts, as it
# opens; no other persona does. Each knife turns its own test red on the reason written after it.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }

# PBR1 a broken cards file names nobody, the built-in seat shows null — reason: builtin_unnamed_on_a_broken_file
r the_built_in_persona_is_named_with_a_broken_cards_file crates/aibd/src/personas.rs \
  '        tracing::warn!(error = %e, "persona cards unreadable; only the built-in persona named");' \
  '        tracing::warn!(error = %e, "persona cards unreadable; only the built-in persona named"); if true { return Vec::new(); }'
# PBR2 the seat list reads the whole file again — reason: names_read_without_the_built_in
r the_built_in_persona_is_named_with_a_broken_cards_file crates/aibd/src/seats.rs \
  '    let cards = crate::personas::shown_cards(st.personas.as_ref());' \
  '    let cards = st.personas.cards().unwrap_or_default();'
# PBR3 a restart reads the whole file: the built-in seat is skipped as persona_missing — reason: builtin_not_started_on_a_broken_file
r the_built_in_persona_starts_again_with_a_broken_cards_file crates/aibd/src/revive.rs \
  'spawn_blocking(move || crate::personas::open_cards(personas.as_ref(), &u))' \
  'spawn_blocking(move || { let _ = &u; personas.cards() })'
