#!/usr/bin/env bash
# aib-knives: os=unix   # the GET test is cfg(unix) (the seat-input harness)
# SS6 (08de5 11-28; 3e53b REVIEW-spshown N2): GET session-policy says when a signer it shows is a
# kept answer past its time being checked again. Broken, it turns its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# SS6 (N2) the page is told a signer shown was rechecked when it was not
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '            "signatures_rechecking": rechecking,' \
  '            "signatures_rechecking": !rechecking, // knife' \
  --expect-fail the_page_writes_the_policy_once_after_a_fresh_owner_check \
  -- cargo test -p aibd --locked --test session_policy_setup the_page_writes_the_policy_once_after_a_fresh_owner_check
