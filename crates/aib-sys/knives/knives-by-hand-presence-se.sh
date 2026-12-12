#!/usr/bin/env bash
# aib-knives: os=macos
# aib-knives: job=mac-by-hand   # no CI cell runs this job: a receipt from a person's Mac does
# The presence_macos knives that need a Secure Enclave, which a CI Mac has not; their tests are #[ignore]d there
# and run here with --include-ignored (keys without an owner ACL; an owner key cannot be made over ssh).
# Run again whenever the signing part of presence_macos.rs changes (the probe, sign, verify); the receipt says
# which Mac, terminal or ssh, and has the raw output. Run from the repo root.
set -eu
ks() { python3 -I scripts/knife.py crates/aib-sys/src/presence_macos.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aib-sys --locked --lib "$3" -- --include-ignored; }
# KS1 (SE) a key that signs without asking passes the probe
ks '        Ok(_) => Err(SeError::WeakKey),' \
   '        Ok(_) => Ok(()), // knife' \
   probe_calls_a_key_without_an_owner_acl_weak
# KS7 (SE) every signature verifies
ks '    Ok(ok != 0)' \
   '    Ok(ok != 0 || true) // knife' \
   a_signature_verifies_only_for_the_signed_message
