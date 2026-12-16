#!/usr/bin/env bash
# aib-knives: os=any
# SC1–SC6 (9ad07 / b58db 12-16, ledger #1 "seat colours never collide"): page_prefs keeps
# seat_colors as {"<5 of 0-9 a-f>": 0..=11}, at most HOMES_MAX seats, nothing else.
# Run from the repo root; -eo pipefail like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sc() { python3 -I scripts/knife.py crates/aibd/src/page_prefs.rs "$1" "$2" \
  --expect-fail page_prefs::tests::the_seat_colours_take_their_shape_only \
  -- cargo test -p aibd --locked --lib page_prefs::tests::the_seat_colours_take_their_shape_only; }
# SC1 seat_colors not kept (red on good_refused: pref_not_found)
sc '        SEAT_COLORS => seat_colors_ok(value),' \
   '        SEAT_COLORS if value.is_null() => seat_colors_ok(value),'
# SC2 a 6-character key taken (red on bad_colours_taken six)
sc $'    s.len() == 5\n        && s.bytes()' \
   $'    (5..=6).contains(&s.len())\n        && s.bytes()'
# SC3 an upper-case key taken (red on bad_colours_taken upper)
sc $'    s.len() == 5\n        && s.bytes()\n            .all(|b| b.is_ascii_digit() || (b\'a\'..=b\'f\').contains(&b))' \
   $'    s.len() == 5\n        && s.bytes()\n            .all(|b| b.is_ascii_digit() || (b\'a\'..=b\'f\').contains(&b.to_ascii_lowercase()))'
# SC4 colour 12 taken (red on bad_colours_taken twelve)
sc '        if !c.as_u64().is_some_and(|c| c <= COLORS_LAST) {' \
   '        if !c.as_u64().is_some_and(|c| c <= COLORS_LAST + 1) {'
# SC5 201 seats taken (red on bad_colours_taken over)
sc '    if o.len() > HOMES_MAX {' \
   '    if o.len() > HOMES_MAX + 1 {'
# SC6 the key check removed (red on bad_colours_taken not_hex)
sc '        if !seat_code_ok(k) {' \
   '        if !seat_code_ok(k) && k.len() != 5 {'
