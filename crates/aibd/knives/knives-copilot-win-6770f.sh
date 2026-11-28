#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# CW1–CW2 (6770f 11-28; 3e53b: copilot's Windows signer; f163c andywin copilot.exe leaf O "GitHub, Inc."): on Windows a
# policy entry's signer is the Authenticode leaf O, checked at every start, and the page writes copilot only when its file
# is signed so. Each rule broken turns its test red. Run from the repo root.
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
# CW1 Windows signers not checked at the start
python3 -I scripts/knife.py crates/aibd/src/allowlist.rs \
  '    if cfg!(any(target_os = "macos", windows)) {' \
  '    if cfg!(target_os = "macos") { // knife' \
  --expect-fail allowlist::tests::a_windows_signer_named_is_checked_at_the_start \
  -- cargo test -p aibd --locked --lib allowlist::tests::a_windows_signer_named_is_checked_at_the_start
# CW2 the page writes copilot on Windows with no signature checked
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '        let Some(org) = crate::provider_maker::policy_org(name) else {' \
  '        let Some(org) = crate::provider_maker::policy_org("none") else { // knife' \
  --expect-fail session_policy_setup::tests::windows_writes_copilot_only_signed_by_github \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::windows_writes_copilot_only_signed_by_github
