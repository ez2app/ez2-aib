#!/usr/bin/env bash
# aib-knives: os=unix
# CE1–CE2 (9ad07 12-16, Andy 「還有什麼沒修的全修」): a seat whose session has ended
# (`ended_at` set) reads `stopped` in the contact list, also when the session's state is
# `stop_unconfirmed` (macOS: a root that exited by itself). Run from the repo root; -eo pipefail
# like GitHub's `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# CE1 an ended session is judged by its state again: stop_unconfirmed reads running
python3 -I scripts/knife.py crates/aibd/src/contacts_api.rs '    if ended {' '    if ended && false {' \
  --expect-fail contacts_api::tests::an_ended_session_is_stopped_whatever_its_state \
  -- cargo test -p aibd --locked --lib contacts_api::tests::an_ended_session_is_stopped_whatever_its_state
# CE2 the list takes an ended session for a running one again, as it took stop_unconfirmed (red
# on the real seat whose program ended, whatever state its end reads on this machine)
python3 -I scripts/knife.py crates/aibd/src/contacts_api.rs \
  '        let Some(presence) = presence_now(s.state, s.ended_at.is_some()) else {' \
  '        let Some(presence) = presence_now(if s.ended_at.is_some() { "running" } else { s.state }, false) else {' \
  --expect-fail a_seat_whose_program_ended_by_itself_reads_stopped \
  -- cargo test -p aibd --locked --test contacts a_seat_whose_program_ended_by_itself_reads_stopped
