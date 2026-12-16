#!/usr/bin/env bash
# aib-knives: os=any
# DM1–DM9 (18992 12-17; 9ad07 r41cb + afb95 r41 M2 / M2b, DNW30 rewritten): a seat's mode is changed
# only by the permission switch — one compare-and-set UPDATE in Store::set_mode, called from
# perm_switch and perm_apply only, in any crate; every reader reads seat_meta when it decides; a
# switch holds the seat (revive::hold) from its stop through its own restart, and aibd's own start
# and the page's 重開 take the same hold, so no start comes between with the mode as it was; aibd's
# own start reads the record again under its hold and leaves a seat that runs now (M2b). Each,
# broken, turns its own test red. Run from the repo root; -eo pipefail like `shell: bash`.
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
# DM3 a caller in another crate (red on a_mode_is_changed_and_nobody_looks)
dm crates/aib-store/src/seat_meta.rs \
   '    pub fn set_mode(' \
   '    pub fn set_mode( // s.set_mode('
hs() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_switch_holds_the_seat_from_its_stop_through_its_restart \
  -- cargo test -p aibd --locked --lib perm_switch::tests::a_switch_holds_the_seat_from_its_stop_through_its_restart; }
# DM4 the switch takes the hold and lets it go at once (red on switch_not_held)
hs crates/aibd/src/perm_switch.rs \
   '    let Some(_held) = crate::revive::hold(&seat_id) else {' \
   '    let Some(_held) = crate::revive::hold(&seat_id).map(drop) else {'
# DM5 the switch's restart takes a hold of its own, which its own hold refuses (red on restart_not_under_the_hold)
hs crates/aibd/src/perm_switch.rs \
   '    match crate::revive::restart_held(&st, &seat_id, by_json).await {' \
   '    match crate::revive::restart(&st, &seat_id, by_json).await {'
ho() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail aibd_own_start_leaves_a_held_seat_to_its_holder \
  -- cargo test -p aibd --locked --lib revive::tests::aibd_own_start_leaves_a_held_seat_to_its_holder; }
# DM6 aibd's own start lets the hold go before it starts the seat (red on own_start_not_held)
ho crates/aibd/src/revive.rs \
   '                    Some(_held) => own_start_held(&st, &seat).await,' \
   '                    Some(_held) => { drop(_held); own_start_held(&st, &seat).await }'
# DM7 the page's 重開 takes no hold (red on the restart's hold)
ho crates/aibd/src/revive.rs \
   '    let Some(_held) = hold(seat_id) else {' \
   '    let Some(_held) = hold(seat_id).map(drop) else {'
# DM8 aibd's own start starts from the list's copy read before its hold (red on own_start_not_held)
ho crates/aibd/src/revive.rs \
   '                    Some(_held) => own_start_held(&st, &seat).await,' \
   '                    Some(_held) => match rejoin_with(&st, &seat, meta, None, true).await { Ok(s) => Ok(s), Err(_) => own_start_held(&st, &seat).await },'
# DM9 aibd's own start starts a seat another start already runs (red on a_running_seat_started_again)
ho crates/aibd/src/revive.rs \
   $'    if runs {\n        return Err(Skip::Held);' \
   $'    if runs && seat.seat_id.is_empty() {\n        return Err(Skip::Held);'
