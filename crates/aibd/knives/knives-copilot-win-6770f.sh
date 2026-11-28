#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# CW1–CW5 (6770f 11-28; CW4 CW5 offline told apart, f163c r5 N2; 3e53b: copilot's Windows signer; f163c andywin copilot.exe leaf O "GitHub, Inc."): on Windows a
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
  '        let Some(org) = crate::provider_maker::policy_org(name).and(None::<&str>) else { // knife (keeps name used: -D warnings, ebab8 andywin n=55)' \
  --expect-fail session_policy_setup::tests::windows_writes_copilot_only_signed_by_github \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::windows_writes_copilot_only_signed_by_github
# CW3 a Windows look shows copilot signed with no check run (3e53b REVIEW-integ-n55 N1)
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '        crate::provider_maker::win_signed_by_org_cached(real, org).map(|got| {' \
  '        crate::provider_maker::win_signed_by_org_cached(real, org).or(Some(Ok(()))).map(|got| { // knife' \
  --expect-fail session_policy_setup::tests::a_windows_look_shows_copilot_only_once_its_signature_is_checked \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::a_windows_look_shows_copilot_only_once_its_signature_is_checked
# CW4 a revocation check that could not be made read as any refusal
python3 -I scripts/knife.py crates/aib-sys/src/wintrust.rs \
  '    REVOCATION_UNKNOWN.contains(&(rc as u32))' \
  '    REVOCATION_UNKNOWN.contains(&(rc as u32)) && rc == 0 // knife' \
  --expect-fail wintrust::tests::a_revocation_not_checked_is_told_apart \
  -- cargo test -p aib-sys --locked --lib wintrust::tests::a_revocation_not_checked_is_told_apart
# CW5 offline said as another signer in the window
python3 -I scripts/knife.py crates/aibd/src/session_policy_setup.rs \
  '    if e == aib_sys::wintrust::REVOCATION_UNCHECKED {' \
  '    if e == "none" { // knife' \
  --expect-fail session_policy_setup::tests::a_windows_check_made_offline_says_so \
  -- cargo test -p aibd --locked --lib session_policy_setup::tests::a_windows_check_made_offline_says_so
