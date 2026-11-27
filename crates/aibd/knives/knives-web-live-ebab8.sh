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
# WL3: the selfcheck row never written ⇒ the release smoke's grep finds nothing
python3 -I scripts/knife.py crates/aibd/src/selfcheck.rs \
  '    on.then(|| {' \
  '    (on && false).then(|| { // knife' \
  --expect-fail web_live_row_only_in_a_dev_build \
  -- cargo test -p aibd --locked --lib web_live_row_only_in_a_dev_build
