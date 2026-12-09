#!/usr/bin/env bash
# aib-knives: os=unix
# The partner public key is available only to the fresh built-in page.
set -eu
umask 022
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs 'crate::managed_host_web::partner_public(st).await' 'crate::managed_host_web::list(st).await' \
    --expect-fail managed_hosts_answer_the_built_in_page_in_this_pairing_only \
    -- cargo test --locked -p aibd --lib managed_hosts_answer_the_built_in_page_in_this_pairing_only
python3 -I scripts/knife.py crates/aibd/src/managed_host_web.rs '{"public_key": public, "fingerprint": fingerprint}' '{"public_key": public, "other": fingerprint}' \
    --expect-fail partner_public_response_contains_only_the_public_line_and_fingerprint \
    -- cargo test --locked -p aibd --lib partner_public_response_contains_only_the_public_line_and_fingerprint
