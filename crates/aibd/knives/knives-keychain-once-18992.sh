#!/usr/bin/env bash
# aib-knives: os=unix
# DESIGN-keychain-once r1 (18992; afb95 REVIEW-keychain-once 92fc82d9 + app. 1 2b129ddb): the
# helper asks the running aibd with the seat's token; aibd reads a key once, keeps it only while a
# seat runs on it, gives it once a minute only to that seat, writes no key in its event, and
# talks only to loopback over a token file of this user's alone. Each rule, broken, turns its
# own test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
kh() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
# KH1 (M1 ②) a key handed out again within the minute
kh '        .is_some_and(|at| now.duration_since(*at) < KEY_EVERY)' \
   '        .is_some_and(|at| now.duration_since(*at) < KEY_EVERY && k.0.is_empty())' \
   a_seat_gets_its_key_once_a_minute
# KH2 (M1 ③) a seat with no running session gets its key
kh '    if !live {' '    if !live && asked.is_empty() {' \
   only_a_running_claude_seat_on_that_key_account_gets_it
# KH3 (M1 ③) another account's key is given
kh '    if provider != Some("claude") || book_id != Some(asked) {' \
   '    if provider != Some("claude") || (book_id != Some(asked) && book_id.is_none()) {' \
   only_a_running_claude_seat_on_that_key_account_gets_it
# KH4 (L1) the store is read on every ask
kh '        if let Some(k) = h.get_mut(id) {' '        if let Some(k) = h.get_mut(id).filter(|_| id.is_empty()) {' \
   a_key_is_read_once_and_wiped_when_no_seat_runs_on_it
# KH5 (L2) a key no running seat uses stays in memory
kh '    h.retain(|_, k| !k.seats.is_empty());' '    h.retain(|_, k| !k.seats.is_empty() || !k.key.is_empty());' \
   a_key_is_read_once_and_wiped_when_no_seat_runs_on_it
# KH6 (M1 ①) the served event carries more than who and which account
kh '    json!({"seat": seat, "account": id, "at": at})' \
   '    json!({"seat": seat, "account": id, "at": at, "key_of": id})' \
   the_served_event_and_the_helper_carry_no_key
# KH7 (L3) the helper talks to an aibd that is not on loopback
kh '    if !addr.ip().is_loopback() {' '    if !addr.ip().is_loopback() && addr.port() == 0 {' \
   the_served_event_and_the_helper_carry_no_key
# KH8 (L3) a token file others may read is taken
kh '        if m.mode() & 0o777 != 0o600 || m.uid() != nix::unistd::getuid().as_raw() {' \
   '        if m.mode() & 0o700 != 0o600 || m.uid() != nix::unistd::getuid().as_raw() {' \
   the_served_event_and_the_helper_carry_no_key
# KH9 (afb95 code N2) a key read for a start that failed stays in memory
kh '            key_seat_ended(&seat);' '            key_seat_ended(&seat[..0]);' \
   a_key_read_for_a_start_that_failed_does_not_stay
