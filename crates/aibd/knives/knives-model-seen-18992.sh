#!/usr/bin/env bash
# aib-knives: os=unix
# DESIGN-model-live r1 (18992; afb95 REVIEW-model-live 9d8780ce): the default a seat's session said is never moved by a later /model or set_model (§2).
# Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# MS1 (§2) a switch after the start moves the default
python3 -I scripts/knife.py crates/aibd/src/model_seen.rs '    if first {' '    if first || !model.is_empty() {' \
   --expect-fail a_switch_after_the_start_does_not_move_the_default \
   -- cargo test -p aibd --locked --lib model_seen::tests::a_switch_after_the_start_does_not_move_the_default
