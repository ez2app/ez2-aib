#!/usr/bin/env bash
# aib-knives: os=unix
# SR3 (18992 12-18; afb95 REVIEW-r45-relogin appendix 1, M-backend): a revoke wakes every open
# event stream, so a revoked page's stream ends at once and not at the next stored event.
# Broken, it turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sw() { python3 -I scripts/knife.py crates/aibd/src/pairing.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test events_push "$3"; }
# SR3 a revoke wakes no stream (reason: revoked_stream_open)
sw '                crate::events_push::woke();' \
   '                if inner.revocations == 0 { crate::events_push::woke(); }' \
   a_revoked_pages_stream_ends_and_another_pages_goes_on
