#!/usr/bin/env bash
# aib-knives: os=unix
# G5 信橋 seat_move (DESIGN-g5-bridge-7ebca-1121 r1 §1; 5d33a PREREAD-g5-bridge M1)
set -euo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)"
sv() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" -- cargo test -p aibd --locked $5; }
# SV1 an old code with no folder in the 1.x ledger is moved
sv crates/aibd/src/seat_move.rs \
   '    if !f.in_ledger {' \
   '    if false && !f.in_ledger { // knife' \
   a_seat_is_moved_by_the_owners_finger_only_and_moved_back_by_the_page \
   '--test seat_move a_seat_is_moved_by_the_owners_finger_only_and_moved_back_by_the_page'
# SV2 a ticket for another move writes this one
sv crates/aibd/src/seat_move.rs \
   '    if ask_of(old_code, seat_id, String::new()).params != approved {' \
   '    if false && ask_of(old_code, seat_id, String::new()).params != approved { // knife' \
   the_ticket_is_for_this_move_only \
   '--lib seat_move::tests::the_ticket_is_for_this_move_only'
# SV3 the move asks no window (seat.move missing from WIRED)
sv crates/aibd/src/owner_ok.rs \
   '    crate::seat_move::OP,  // seat.move (G5 信橋, 5d33a PREREAD-g5-bridge M1)' \
   '    // knife: seat.move not wired' \
   every_operation_constant_is_wired \
   '--lib owner_ok::tests::every_operation_constant_is_wired'
# SV4 a 1.x code is moved into a host seat (3e53b 11-29 12:31)
sv crates/aibd/src/seat_move.rs \
   '    if f.mode.as_deref() == Some("host") {' \
   '    if false && f.mode.as_deref() == Some("host") { // knife' \
   a_host_seat_is_no_target_of_a_move \
   '--lib seat_move::tests::a_host_seat_is_no_target_of_a_move'
# SV5 the same, on a real host seat in the real stores (refused before the owner is asked)
sv crates/aibd/src/seat_move.rs \
   '        mode: store.seat_meta(seat_id).ok().flatten().and_then(|m| m.mode),' \
   '        mode: store.seat_meta(seat_id).ok().flatten().and_then(|m| m.mode).filter(|_| false), // knife' \
   another_seats_words_do_not_reach_a_host_seat_and_the_owners_do \
   '--test host_seat_person_only another_seats_words_do_not_reach_a_host_seat_and_the_owners_do'
