#!/usr/bin/env bash
# aib-knives: os=unix
# DESIGN-model-live r1 (18992; afb95 REVIEW-model-live 9d8780ce): a page's own `live` field is never taken (afb95 q_b9bc4146).
# Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# MP1 (afb95 q_b9bc4146) a page's own `live` field is taken
python3 -I scripts/knife.py crates/aibd/src/seat_model.rs \
   '            "type" | "seat_id" | "model" | "idem_key" | "ticket"' \
   '            "type" | "seat_id" | "model" | "idem_key" | "ticket" | "live"' \
   --expect-fail a_page_cannot_say_live \
   -- cargo test -p aibd --locked --lib seat_model::tests::a_page_cannot_say_live
