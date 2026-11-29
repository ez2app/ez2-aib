#!/usr/bin/env bash
# aib-knives: os=unix
# web-live (ebab8 11-27; 3e53b PRE-READ-web-live r1): the dev feature that reads page files from a
# folder must say so, so the release smoke (aibd-release.yml) can refuse a package that has it.
set -eu
# WL2: the constant hard-coded false ⇒ a web-live build would pass the release smoke unseen
python3 -I scripts/knife.py crates/aibd/src/static_files.rs \
  'pub const WEB_LIVE: bool = cfg!(feature = "web-live");' \
  'pub const WEB_LIVE: bool = false; // knife' \
  --expect-fail web_live_build_says_so \
  -- cargo test -p aibd --locked --features web-live --lib web_live_build_says_so
# WL3: the row's note written under another key ⇒ the release smoke cannot read web_live
# (the line dropped altogether leaves `let mut row` unused: -D warnings stops the build, no test runs)
python3 -I scripts/knife.py crates/aibd/src/selfcheck.rs \
  '    row.notes.push(("web_live", on.to_string()));' \
  '    row.notes.push(("web_live_knife", on.to_string()));' \
  --expect-fail web_live_row_says_true_or_false \
  -- cargo test -p aibd --locked --lib web_live_row_says_true_or_false
# WL4: the constant hard-coded true ⇒ every build would say web_live true (a normal build goes red)
python3 -I scripts/knife.py crates/aibd/src/static_files.rs \
  'pub const WEB_LIVE: bool = cfg!(feature = "web-live");' \
  'pub const WEB_LIVE: bool = true; // knife' \
  --expect-fail a_normal_build_is_not_web_live \
  -- cargo test -p aibd --locked --lib a_normal_build_is_not_web_live
