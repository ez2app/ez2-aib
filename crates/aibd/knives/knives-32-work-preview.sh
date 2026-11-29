#!/usr/bin/env bash
# aib-knives: os=unix
# a work seat in a preview (a9136 11-19, 519d0 12:02 8-hour goal): a preview opens safe and work seats, never dgrs.
# Each rule, broken, turns its own test red. Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
wp() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "seats::tests::$3"; }
# WP1 a work seat is refused in a preview again
wp '    in_preview && mode != "safe" && mode != "work" && mode != "host"' '    in_preview && mode != "safe" && mode != "host" // knife' \
   a_preview_opens_safe_seats_only
# WP2 any mode opens in a preview
wp '    in_preview && mode != "safe" && mode != "work" && mode != "host"' '    in_preview && mode == "dgrs" // knife' \
   a_preview_opens_safe_seats_only
# WP3 a host seat is refused in a preview again (08de5 11-29, ebab8 09:56)
wp '    in_preview && mode != "safe" && mode != "work" && mode != "host"' '    in_preview && mode != "safe" && mode != "work" // knife' \
   a_preview_opens_safe_seats_only
# WP4 the page asks the owner before it says what needs no person
wp '        open_refused_early(&req.provider, &req.mode, crate::preview::is_preview())' '        None::<Refusal> // knife' \
   an_open_that_needs_no_person_to_refuse_asks_for_no_fingerprint
