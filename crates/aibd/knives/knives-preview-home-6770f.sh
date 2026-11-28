#!/usr/bin/env bash
# aib-knives: os=any
# PH1 (6770f 11-28, ebab8 20:13: the preview's stand-in HOME misread three times that day): inside a
# preview the user's ~/.local/bin, searched for the AI programs, is the real home's it was handed.
# Each knife breaks the rule and turns its test red. Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# PH1 the preview's own HOME searched for the user's programs
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '    if let Some(h) = crate::seats::home_dir(&lookup) {' \
  '    if let Some(h) = crate::seats::home_dir(|k| lookup(k).filter(|_| k != "AIBD_PREVIEW")) { // knife' \
  --expect-fail session_policy_setup::tests::the_user_s_local_bin_is_the_real_home_s_inside_a_preview \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::the_user_s_local_bin_is_the_real_home_s_inside_a_preview
