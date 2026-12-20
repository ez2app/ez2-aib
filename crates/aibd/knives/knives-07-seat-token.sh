#!/usr/bin/env bash
# aib-knives: os=unix
# S89-talk-1 knives ST1–ST5 (b4297 11-18, DECISION-council-seat-talk-519d0-1118): a seat token
# lists its own cabin and sends, nothing else; a request cannot set it; it dies with the seat.
# ST6–ST13 (001c4 12-14, MEASURE-seat-pass-001c4-1214): the token is in a file, never in an
# environment, and the file goes with it.
# Each rule, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
st_lib() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --lib "$4"; }
st_pairing() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test pairing "$4"; }
st_seat_code_env() { python3 -I scripts/knife.py "$1" "$2" "$3" --expect-fail "$4" \
        -- cargo test -p aibd --locked --test seat_code_env "$4"; }
# ST1 a seat token reaches every route (pairing, opening seats, sessions)
st_pairing crates/aibd/src/guard.rs \
   '        let ok = (path == SEATS && matches!(*req.method(), Method::GET | Method::HEAD))' \
   '        let ok = true || (path == SEATS && matches!(*req.method(), Method::GET | Method::HEAD)) // knife' \
   a_seat_token_only_lists_seats_and_sends_and_dies_with_the_seat
# ST2 a seat sees the seats of every cabin
st_lib crates/aibd/src/seats.rs \
   '        .filter(|v| v["cabin"] == cabin)' \
   '        .filter(|v| v["cabin"] == cabin || v["cabin"] != cabin) // knife' \
   a_seat_sees_only_the_seats_of_its_own_cabin
# ST3 a request may hand a session a seat token
st_lib crates/aibd/src/allowlist.rs \
   '        || env_name_eq(crate::seat_token::ENV, name)' \
   '        || (false && env_name_eq(crate::seat_token::ENV, name)) // knife' \
   a_seat_s_own_env_names_are_never_allowed_from_a_request
# ST4 a replaced token keeps working
st_lib crates/aibd/src/seat_token.rs \
   '            g.by_key.remove(&old);' \
   '            let _ = old; // knife' \
   a_seat_token_names_its_seat_until_replaced_or_revoked
# ST5 a seat's list carries the stopped seats too (519d0 L2)
st_lib crates/aibd/src/seats.rs \
   '            id == me || live.iter().any(|l| l == id)' \
   '            true || id == me || live.iter().any(|l| l == id) // knife' \
   a_seat_sees_only_the_seats_of_its_own_cabin

# ST6 the token itself is in the seat's environment again
st_seat_code_env crates/aibd/src/seats.rs \
   '    req.env.push((crate::seat_token::ENV.to_owned(), file));' \
   '    req.env.push((crate::seat_token::OLD_ENV.to_owned(), std::fs::read_to_string(&file).unwrap_or_default())); req.env.push((crate::seat_token::ENV.to_owned(), file));' \
   a_seat_s_pass_is_in_a_file_of_aibd_s_and_never_in_its_environment
# ST7 a stopped seat's file stays
st_lib crates/aibd/src/seat_token.rs \
   '        if let Some(f) = g.files.remove(seat_id) {' \
   '        if let Some(f) = g.files.remove(seat_id).filter(|_| false) {' \
   a_token_is_handed_over_in_a_file_that_goes_with_it
# ST8 the last run's files stay
st_seat_code_env crates/aibd/src/server.rs \
   '    if let Err(e) = crate::seat_token::clear_stale(&dirs.data_dir()) {' \
   '    if let Err(e) = crate::seat_token::clear_stale(&dirs.data_dir().join("not-there")) {' \
   a_seat_s_pass_is_in_a_file_of_aibd_s_and_never_in_its_environment
# ST9 the file is where a work seat may read it
st_lib crates/aibd/src/seat_token.rs \
   '    data.join("run").join("seat-pass")' \
   '    data.join("seat-pass")' \
   a_token_is_handed_over_in_a_file_that_goes_with_it
# ST10 the file is open to every account
st_lib crates/aibd/src/seat_token.rs \
   '        crate::platform::write_private_file(&file, token.as_bytes())?;' \
   '        std::fs::write(&file, token.as_bytes())?;' \
   a_token_is_handed_over_in_a_file_that_goes_with_it
# ST11 a token that is no longer the seat's is written over the new one
st_lib crates/aibd/src/seat_token.rs \
   '        if !plain || g.by_seat.get(seat_id) != Some(&key_of(token)) {' \
   '        if !plain || (g.by_seat.get(seat_id) != Some(&key_of(token)) && token.is_empty()) {' \
   a_token_is_handed_over_in_a_file_that_goes_with_it
# ST12 an id that is not a plain name is made into a path
st_lib crates/aibd/src/seat_token.rs \
   '        if !plain || g.by_seat.get(seat_id) != Some(&key_of(token)) {' \
   '        if (!plain && token.is_empty()) || g.by_seat.get(seat_id) != Some(&key_of(token)) {' \
   a_token_is_handed_over_in_a_file_that_goes_with_it
# ST13 a request may name the file a seat's token is read from, under the old name too
st_lib crates/aibd/src/allowlist.rs \
   '        || env_name_eq(crate::seat_token::OLD_ENV, name)' \
   '        || (false && env_name_eq(crate::seat_token::OLD_ENV, name)) // knife' \
   a_seat_s_own_env_names_are_never_allowed_from_a_request
