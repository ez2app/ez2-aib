#!/usr/bin/env bash
# aib-knives: os=unix
# DM1 (18992 12-17; afb95 DESIGN-artifact-post r2 N1): a picture the built-in page kept is told
# from one a seat posted. Broken, it turns its own test red and still builds under -D warnings.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
# DM1 the page's own picture is not remembered as the page's (reason: page_refused)
python3 -I scripts/knife.py crates/aibd/src/media.rs '            mark_page(&id);' '            mark_page(&id[..0]);' \
  --expect-fail a_picture_is_saved_for_design_from_the_built_in_page_only \
  -- cargo test -p aibd --locked --test design_put a_picture_is_saved_for_design_from_the_built_in_page_only
echo "knives-design-put-media: 全咬"
