#!/usr/bin/env bash
# aib-knives: os=unix
# QE1–QE3 (18992 12-16; 9ad07 andymini r40x ee0be55819: every queued seat ended policy_refused):
# a queued seat's start is gated again at its dequeue, and the git / PATH names aibd gives a
# seat after the gate (548a00a29: every seat's git refuses ssh) are aibd's, not asked for, so
# they are not judged again; a name a request might give is. os=unix: the queued seat's
# end-to-end test runs a fake provider.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# QE1 a queued seat's git names judged by the gate again (red: the gate did not refuse aibd's own env)
python3 -I scripts/knife.py crates/aibd/src/sessions.rs '        .filter(|(k, _)| !(seat.is_some() && allowlist::seat_set_after_gate(k)))' '        .filter(|(k, _)| !(seat.is_some() && allowlist::seat_set_after_gate(k) && k.is_empty()))' \
  --expect-fail a_queued_seat_session_starts_when_a_slot_frees \
  -- cargo test -p aibd --locked --test seats_open a_queued_seat_session_starts_when_a_slot_frees
# QE2 the numbered git config keys not aibd's (reason: git_env_regated)
python3 -I scripts/knife.py crates/aibd/src/allowlist.rs '        || numbered("GIT_CONFIG_KEY_")' '        || (numbered("GIT_CONFIG_KEY_") && name.is_empty())' \
  --expect-fail allowlist::tests::the_names_aibd_gives_a_seat_after_the_gate \
  -- cargo test -p aibd --locked --lib allowlist::tests::the_names_aibd_gives_a_seat_after_the_gate
# QE3 any name with the prefix taken as aibd's (reason: not_aibds)
python3 -I scripts/knife.py crates/aibd/src/allowlist.rs "            && name[prefix.len()..].bytes().all(|b| b.is_ascii_digit())" "            && name[prefix.len()..].bytes().all(|b| b.is_ascii() || b.is_ascii_digit())" \
  --expect-fail allowlist::tests::the_names_aibd_gives_a_seat_after_the_gate \
  -- cargo test -p aibd --locked --lib allowlist::tests::the_names_aibd_gives_a_seat_after_the_gate
echo "knives-queued-seat-env: 全咬"
