#!/usr/bin/env bash
# aib-knives: os=unix
# RY1–RY8 (reply_once.rs; 18992 12-18; DESIGN-r46-reply-once-18992-1218 r2, afb95 REVIEW c3ba46d9 + appendix
# 4ec15e2a): only a dgrs seat's letter to a safe or work seat carries one answer; the answer goes to
# that letter's sender, within 24 hours and 4096 bytes, once. Each rule, broken, turns its own test
# red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
ry() { python3 -I scripts/knife.py crates/aibd/src/reply_once.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "reply_once::tests::$3"; }
# RY1 the allowance is not written (RA1)
ry '    (from_mode == Some("dgrs") && answers).then(' '    (from_mode == Some("dgrs") && answers && false).then(' \
   only_a_dgrs_seats_letter_to_a_safe_or_work_seat_carries_one_answer
# RY2 every letter to a safe seat carries one (RA2)
ry '    (from_mode == Some("dgrs") && answers).then(' '    (from_mode.is_some() && answers).then(' \
   only_a_dgrs_seats_letter_to_a_safe_or_work_seat_carries_one_answer
# RY3 an answer to another seat than the letter's sender (RA3 / M2, RA12)
ry '    if orig.from_key != format!("seat:{to}") {' '    if orig.from_key.is_empty() && to.is_empty() {' \
   an_answer_goes_to_the_letters_sender_once_within_its_time_and_size
# RY4 the answer is not counted (RA4)
ry '    if allow.get("left").and_then(Value::as_i64).unwrap_or(0) < 1 {' '    if allow.get("left").and_then(Value::as_i64).unwrap_or(0) < 0 {' \
   an_answer_goes_to_the_letters_sender_once_within_its_time_and_size
# RY5 the time is not kept (RA5)
ry '    if now > until {' '    if now > until + 1 {' \
   an_answer_goes_to_the_letters_sender_once_within_its_time_and_size
# RY6 4096 off by one (RA6)
ry '    if len > MAX_BYTES {' '    if len >= MAX_BYTES {' \
   an_answer_goes_to_the_letters_sender_once_within_its_time_and_size
# RY7 a letter that came to another seat is answered
ry '    if orig.to_key != format!("seat:{from}") {' '    if orig.to_key.is_empty() && from.is_empty() {' \
   an_answer_goes_to_the_letters_sender_once_within_its_time_and_size
# RY8 a page's letter grants an answer
ry '    let Some(allow) = orig.item.get("reply_allow").filter(|_| by_seat) else {' '    let Some(allow) = orig.item.get("reply_allow").filter(|_| by_seat || true) else {' \
   a_letter_without_an_allowance_or_not_a_seats_grants_nothing
