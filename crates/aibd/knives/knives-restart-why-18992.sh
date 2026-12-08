#!/usr/bin/env bash
# aib-knives: os=unix
# RW1 (18992; 5b560 12-08): a seat restart refused after the fingerprint shows aibd's reason
# (restart_refused's message) on the card, not the bare code. Broken, it turns the page test
# red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_is_checked_without_a_browser \
  -- cargo test -p aibd --locked --test page_static the_page_is_checked_without_a_browser; }
# RW1 the card refused after the fingerprint says only "restart_refused"
k "    if (codes.includes('restart_refused')) return { why: restartWhyOf(e), again: false, known: false };" "    if (codes.includes('restart_refused') && !codes.length) return { why: restartWhyOf(e), again: false, known: false };"
