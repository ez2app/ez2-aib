#!/usr/bin/env bash
# aib-knives: os=macos   # 90856 11-25: its knives mutate or test code that only builds on macOS
# aib-sys presence_macos knives (ebb36 11-13, PLAN-t135b): each knife takes one check
# away and must turn its own test red. Run from the repo root.
set -eu
# FILE is written out (not a variable): aib-xtask knife-anchors reads every
# scripts/knife.py call and only understands plain text and $1..$9.
ks() { python3 -I scripts/knife.py crates/aib-sys/src/presence_macos.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-sys --locked --lib "$3"; }
# KS1 needs a Secure Enclave: knives-by-hand-presence-se.sh (KS7 is there too, against a key made on that Mac)
# KS2 the probe lets an unknown failure through (here: the key does not restore)
ks '    let key = restore(blob, Some(&*ctx)).map_err(|_| SeError::KeyProbeFailed)?;' \
   '    let Ok(key) = restore(blob, Some(&*ctx)) else { return Ok(()) }; // knife' \
   a_blob_that_gives_no_key_fails_the_probe_and_has_no_public_key
# KS3 app cancel is not a cancel
ks '        ("com.apple.LocalAuthentication", -2 | -3 | -4 | -9) => SeError::Cancel,' \
   '        ("com.apple.LocalAuthentication", -2 | -3 | -4) => SeError::Cancel, // knife' \
   errors_map_like_the_1x_helper
# KS4 an unknown LocalAuthentication error is not a refusal
ks '        ("com.apple.LocalAuthentication", _) => SeError::AuthFailed,' \
   '        ("com.apple.LocalAuthentication", _) => SeError::KeyProbeFailed, // knife' \
   errors_map_like_the_1x_helper
# KS5 an empty reason is signed
ks '    if reason.trim().is_empty() {' \
   '    if false && reason.trim().is_empty() { // knife' \
   bad_arguments_are_refused_before_the_secure_enclave_is_asked
# KS6 no size cap on what is signed
ks '    if msg.is_empty() || msg.len() > SIGN_MAX {' \
   '    if msg.is_empty() { // knife' \
   bad_arguments_are_refused_before_the_secure_enclave_is_asked
# KS7 every signature verifies: a fixed vector, no Secure Enclave asked (afb95 bd63928ccd L1)
ks '    Ok(ok != 0)' \
   '    Ok(ok != 0 || true) // knife' \
   the_shared_fixed_vector_verifies_on_macos_too
# KS8 errSecAuthFailed falls to se_error (c477a T135-b L1)
ks '        ("NSOSStatusErrorDomain", -25293) => SeError::AuthFailed,' \
   '        ("NSOSStatusErrorDomain", -25292) => SeError::AuthFailed, // knife' \
   errors_map_like_the_1x_helper
# KS9 (S10-2b-1 §7a) the finger-only window keeps the "Use Password…" button
ks 'pub const FINGER_ONLY_FALLBACK_TITLE: &str = "";' \
   'pub const FINGER_ONLY_FALLBACK_TITLE: &str = "Use Password"; // knife' \
   the_finger_only_window_offers_no_password_and_refuses_the_same
# KS10 (S10-2b-1 §8-3) the signing step after the fingerprint may show another window
ks 'pub const SIGN_AFTER_FINGER_INTERACTION_NOT_ALLOWED: bool = true;' \
   'pub const SIGN_AFTER_FINGER_INTERACTION_NOT_ALLOWED: bool = false; // knife' \
   the_finger_only_window_offers_no_password_and_refuses_the_same
# KS11 (S10-2b-1 §8-3) a key that wants another window after the fingerprint is not called a mismatch
ks '    if wanted_a_window {' \
   '    if false && wanted_a_window { // knife' \
   the_finger_only_window_offers_no_password_and_refuses_the_same
# KS12 (3e53b REVIEW-s102b L2) the finger-only window's fallback title is never set
ks '        unsafe { ctx.setLocalizedFallbackTitle(Some(&t)) };' \
   '        let _ = &t; // knife' \
   the_finger_only_path_sets_its_window_and_no_second_one
# KS13 (3e53b REVIEW-s102b L2) the signing step after the fingerprint is not set to show nothing
ks '    unsafe { ctx.setInteractionNotAllowed(SIGN_AFTER_FINGER_INTERACTION_NOT_ALLOWED) };' \
   '    // knife: interaction left allowed' \
   the_finger_only_path_sets_its_window_and_no_second_one
echo "aib-sys presence knives: all bit"
