#!/usr/bin/env bash
# aib-knives: os=unix
# G1 (6770f 12-05; c2f0b MAP-1x-to-2x, f163c L1): a seat that took a terminal seat's place is told that seat's old code
# as AIB_SEAT_CODE, from the live move in aibd's record; no other seat has the name, a request cannot set it, and no
# seat inherits it from aibd's own start. Mutants keep names used.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
ks() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" -- cargo test -p aibd --locked --lib "$3"; }
# G1-1 a moved seat is not told its old code
ks '    if let Some(code) = moved {' '    if let Some(code) = moved.filter(|_| false) { // knife' a_moved_seat_is_told_its_old_code_and_no_other_seat_is
# G1-2 every seat is given a code, moved or not
ks '    let moved = crate::seat_dm::moved_code(db, seat_id);' '    let moved = crate::seat_dm::moved_code(db, seat_id).or(Some(String::new())); // knife' a_moved_seat_is_told_its_old_code_and_no_other_seat_is
# G1-3 the value is not the recorded code
ks '        env.push((crate::allowlist::SEAT_CODE_ENV.to_owned(), code.to_owned()));' '        env.push((crate::allowlist::SEAT_CODE_ENV.to_owned(), code.to_uppercase())); // knife' a_moved_seat_is_told_its_old_code_and_no_other_seat_is
# G1-4 a seat inherits the name from aibd's own start
ks '    w.push(crate::allowlist::SEAT_CODE_ENV.to_owned());' '    w.push(String::new()); // knife' a_moved_seat_is_told_its_old_code_and_no_other_seat_is
# G1-5 a request may set the old code when the policy lists the name
python3 -I scripts/knife.py crates/aibd/src/allowlist.rs '        || env_name_eq(SEAT_CODE_ENV, name)' '        || (false && env_name_eq(SEAT_CODE_ENV, name)) // knife' --expect-fail a_seat_s_own_env_names_are_never_allowed_from_a_request -- cargo test -p aibd --locked --lib a_seat_s_own_env_names_are_never_allowed_from_a_request
# G1-6 (RETRO-pv17 C6): the start of a session drops the code the library holds
python3 -I scripts/knife.py crates/aibd/src/seats.rs '    req.env = match tokio::task::spawn_blocking(move || seat_env_of(&db, &sid, &own)).await {' '    req.env = match tokio::task::spawn_blocking(move || seat_env_of(&db, &sid, &own).into_iter().filter(|(k, _)| k != crate::allowlist::SEAT_CODE_ENV).collect()).await { // knife' --expect-fail a_moved_seat_s_next_start_has_its_old_code_in_its_environment_and_the_other_has_not -- cargo test -p aibd --locked --test seat_code_env a_moved_seat_s_next_start_has_its_old_code_in_its_environment_and_the_other_has_not
# G1-7 (c2f0b 12-06 乙): a seat's session leaving the queue starts with the env of its open
python3 -I scripts/knife.py crates/aibd/src/sessions.rs '                env: self.env_at_start(q.rec.seat_id.as_deref(), q.env),' '                env: self.env_at_start(None, q.env), // knife' --expect-fail a_seat_moved_while_it_waited_for_a_slot_starts_with_its_old_code -- cargo test -p aibd --locked --test seat_code_env a_seat_moved_while_it_waited_for_a_slot_starts_with_its_old_code
# G1-8 a seat moved away while it waited still says it is that seat
python3 -I scripts/knife.py crates/aibd/src/sessions.rs '        env.retain(|(k, _)| k != allowlist::SEAT_CODE_ENV);' '        env.retain(|(k, _)| !k.is_empty()); // knife' --expect-fail a_queued_seat_s_env_takes_the_old_code_the_library_holds_at_its_start -- cargo test -p aibd --locked --lib a_queued_seat_s_env_takes_the_old_code_the_library_holds_at_its_start
# G1-9 a seat moved in while it waited is not told its code
python3 -I scripts/knife.py crates/aibd/src/sessions.rs '        if let Some(code) = code_of(seat) {' '        if let Some(code) = code_of(seat).filter(|_| false) { // knife' --expect-fail a_queued_seat_s_env_takes_the_old_code_the_library_holds_at_its_start -- cargo test -p aibd --locked --lib a_queued_seat_s_env_takes_the_old_code_the_library_holds_at_its_start
