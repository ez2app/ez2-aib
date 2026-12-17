#!/usr/bin/env bash
# aib-knives: os=unix
# SR1–SR2 (18992 12-18; afb95 REVIEW-r45-relogin appendix 1, M-backend; 9ad07 q_4767fef1): an open
# event stream ends once the pairing that opened it is revoked, and a stream whose pairing still
# holds goes on. Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
sr() { python3 -I scripts/knife.py crates/aibd/src/events_push.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test events_push "$3"; }
# SR1 a revoked page's stream goes on (reason: revoked_stream_open)
sr '            if !opener_holds(&c, pairing.as_deref()) {' \
   '            if !opener_holds(&c, pairing.as_deref()) && CLOSING.load(Ordering::SeqCst) {' \
   a_revoked_pages_stream_ends_and_another_pages_goes_on
# SR2 every page's stream is ended, the one not revoked too (reason: other_stream_ended)
sr '        Caller::Page(p) => pairing.is_some_and(|pr| pr.confirmed_digest(p.digest)),' \
   '        Caller::Page(p) => pairing.is_some_and(|pr| pr.confirmed_digest(p.digest) && p.preview),' \
   a_revoked_pages_stream_ends_and_another_pages_goes_on
