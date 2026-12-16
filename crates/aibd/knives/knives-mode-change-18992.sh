#!/usr/bin/env bash
# aib-knives: os=any
# DM1–DM2 (18992 12-17; 9ad07 r41cb, DNW30 rewritten): a seat's mode is changed only by the
# permission switch — one compare-and-set UPDATE in Store::set_mode, called from perm_switch and
# perm_apply only; every reader reads seat_meta when it decides. Each, broken, turns its own test
# red. Run from the repo root; -eo pipefail like `shell: bash`.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
dm() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seats_mode_is_changed_only_by_the_permission_switch \
  -- cargo test -p aibd --locked --lib dev_flow_api::tests::called::a_seats_mode_is_changed_only_by_the_permission_switch; }
# DM1 a second statement in the store that writes the mode (red on a_mode_is_changed_and_nobody_looks)
dm crates/aib-store/src/seat_meta.rs \
   '                "UPDATE seat_meta SET model = ?2, model_pinned = 1, updated_at = ?3 WHERE seat_id = ?1",' \
   '                "UPDATE seat_meta SET model = ?2, model_pinned = 1, updated_at = ?3 WHERE seat_id = ?1 AND mode = mode",'
# DM2 a caller outside the two permission files (red on a_mode_is_changed_and_nobody_looks)
dm crates/aibd/src/dev_flow_steps.rs \
   '        let mode = self.st.store.seat_meta(seat).ok()?.and_then(|m| m.mode);' \
   '        let mode = self.st.store.seat_meta(seat).ok()?.and_then(|m| m.mode); // store.set_mode(seat)'
