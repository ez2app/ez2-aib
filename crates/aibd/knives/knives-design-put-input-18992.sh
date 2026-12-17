#!/usr/bin/env bash
# aib-knives: os=unix
# DS1–DS2 (18992 12-17; DESIGN-artifact-post-aibd r2): design_put is the built-in page's in this
# pairing only, and listed in the version. Each, broken, turns its own test red and still builds
# under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
ds() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" \
  --expect-fail a_picture_is_saved_for_design_from_the_built_in_page_only \
  -- cargo test -p aibd --locked --test design_put a_picture_is_saved_for_design_from_the_built_in_page_only; }
# DS1 art_design_page_only: a user folder page saves (reason: user_page_took)
ds '            if user_page_saves_none || page.carried {' '            if (user_page_saves_none || page.carried) && false {'
# DS2 not listed in the version (reason: act_not_listed)
ds '    crate::design_put::PUT,' '    // crate::design_put::PUT,'
echo "knives-design-put-input: 全咬"
