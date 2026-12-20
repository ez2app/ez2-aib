#!/usr/bin/env bash
# aib-knives: os=any
# QR0–QR8 (001c4 12-17; r41 M1, aeb5c VERIFY-r41-f05017fdda: every queued seat on a second
# account ended policy_refused / env_not_allowed at its dequeue, safe and work): the account
# folder the relay gave a seat after the gate is aibd's, so the dequeue does not judge it again;
# only that name with the book's folder for that seat, never the name alone, never a session
# without a seat. Each knife breaks one rule and must turn its own test red.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
rq() { python3 -I scripts/knife.py crates/aibd/src/sessions.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aibd --locked --lib "sessions::tests::$3"; }
ra() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
         --expect-fail "$3" -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
# QR0 control: a comment changes, all three tests stay green
cargo run -q --locked -p aib-xtask -- knife-control --name QR0 \
  --mark crates/aibd/src/sessions.rs '/// The env a queued session'"'"'s dequeue judges at the gate again ([`Sessions`] `regate`): all of' \
  --run 'test sessions::tests::a_queued_seat_s_relay_folder_is_aibds_and_a_request_s_env_is_judged=1' --tail a_queued_seat_s_relay \
  -- cargo test -p aibd --locked --lib sessions::tests::a_queued_seat_s_relay_folder_is_aibds_and_a_request_s_env_is_judged \
  --then --run 'test account_relay::tests::a_seat_s_relay_env_is_its_book_account_s_folder_only=1' --tail a_seat_s_relay_env \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_s_relay_env_is_its_book_account_s_folder_only \
  --then --run 'test account_relay::tests::a_queued_seat_whose_account_moved_is_judged_again=1' --tail a_queued_seat_whose \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_queued_seat_whose_account_moved_is_judged_again
# QR1 the relay's folder judged again at the dequeue (red: relay_folder_judged_again; the M1 itself)
rq '        .filter(|(k, v)| !seat.is_some_and(|s| relay(s, k, v)))' \
   '        .filter(|(k, v)| !seat.is_some_and(|s| relay(s, k, v) && k.is_empty())) // knife' \
  a_queued_seat_s_relay_folder_is_aibds_and_a_request_s_env_is_judged
# QR2 (control the other way) a session with no seat passes what a book would say (red: request_env_not_judged)
rq '        .filter(|(k, v)| !seat.is_some_and(|s| relay(s, k, v)))' \
   '        .filter(|(k, v)| !relay(seat.unwrap_or_default(), k, v)) // knife' \
  a_queued_seat_s_relay_folder_is_aibds_and_a_request_s_env_is_judged
# QR3 the dequeue asks a stand-in that passes nothing, not the relay's book (red: regate_not_wired)
rq '            crate::account_relay::is_seat_env,' \
   '            |_: &str, _: &str, _: &str| false, // knife' \
  a_queued_seat_s_relay_folder_is_aibds_and_a_request_s_env_is_judged
# QR4 any value of the family's name passes (red: other_folder_passed / any_home_passed)
ra '    crate::allowlist::env_name_eq(f.env, name) && dir.to_string_lossy() == value' \
   '    crate::allowlist::env_name_eq(f.env, name) && (dir.to_string_lossy() == value || !value.is_empty()) // knife' \
  a_seat_s_relay_env_is_its_book_account_s_folder_only
# QR5 any name with the folder passes (red: other_name_passed)
ra '    crate::allowlist::env_name_eq(f.env, name) && dir.to_string_lossy() == value' \
   '    (crate::allowlist::env_name_eq(f.env, name) || !name.is_empty()) && dir.to_string_lossy() == value // knife' \
  a_seat_s_relay_env_is_its_book_account_s_folder_only
# QR6 an account the book does not list passes (red: unlisted_account_passed)
ra '    if id == first_id(f.name) || book.account(id).is_none() {' \
   '    if id == first_id(f.name) && book.account(id).is_none() { // knife' \
  a_seat_s_relay_env_is_its_book_account_s_folder_only
# QR7 a seat the book does not name takes another seat's account (red: seat_not_in_book_passed)
ra '    let Some(id) = book.seats.get(seat_id).map(String::as_str) else {' \
   '    let Some(id) = book.seats.get(seat_id).or_else(|| book.seats.get("s1")).map(String::as_str) else { // knife' \
  a_seat_s_relay_env_is_its_book_account_s_folder_only
# QR8 (9ad07 12-17) a queued seat moved to another account passes with its old folder: any account's folder of the book counts (red: queued_old_account_passed)
ra '    crate::allowlist::env_name_eq(f.env, name) && dir.to_string_lossy() == value' \
   '    crate::allowlist::env_name_eq(f.env, name) && (dir.to_string_lossy() == value || book.accounts.iter().any(|a| folder_of(home, &a.id).is_some_and(|d| d.to_string_lossy() == value))) // knife' \
  a_queued_seat_whose_account_moved_is_judged_again
echo "knives-queued-relay-env: 全咬"
