#!/usr/bin/env bash
# aib-knives: os=any
# SO1–SO16 (08de5 11-28; SO16 n=60 merge, 3e53b N1 on 2f7da4206b, IFACE-seat-account-order-08de5-1128 r1, council seatacct + 3e53b D1;
# 9ad07 12-15 乙: the act and the open's account_order retired, SO3 SO5 SO7 SO8 SO12 gone, SO11 SO15 SO16 on the retirement): a
# seat's own account order kept in a book is read in one place, cleared when the seat is archived and used at
# the relay; an open that sends one is not given it and is told; no page act sets one. Each, broken, turns its own test red. Run from the
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
pa() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "account_relay::tests::$3" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
si() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test seat_acct_order "$3"; }
sl() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "seats::tests::$3" \
  -- cargo test -p aibd --locked --lib "seats::tests::$3"; }
so() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "account_relay::tests::$3" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
# SO1 the seat's order is not read
so '        let Some(mine) = seat.and_then(|s| self.seat_order.get(s)) else {' \
   '        let Some(mine) = seat.and_then(|s| self.seat_order.get(s)).filter(|_| false) else { // knife' \
   a_seat_s_order_puts_its_listed_accounts_first_and_the_rest_after
# SO2 an id no longer an account is kept in the order
so '            if base.contains(id) && !out.contains(id) {' \
   '            if !out.contains(id) { // knife' \
   a_seat_s_order_puts_its_listed_accounts_first_and_the_rest_after
# SO4 an archived seat's order is kept
so '    if with_book(home, |b| b.seat_order.remove(seat)).is_err() {' \
   '    if with_book(home, |b| b.seat_order.get(seat).cloned()).is_err() { // knife' \
   an_archived_seat_s_order_is_cleared
# SO6 a relay goes to an account at its limit (now stays used: dropping it is an unused-variable
# error under -D warnings, a compile-error bite; 90856 n=60 9a07)
so $'                    && !self.full(id, now)\n                    && usable(id.as_str())' \
   $'                    && (!self.full(id, now) || true)\n                    && usable(id.as_str()) // knife' \
   a_relay_takes_the_first_free_account_in_the_seat_s_order
# SO9 a relay goes to an account that is not logged in (agy-style usable ignored)
so $'                    && !self.full(id, now)\n                    && usable(id.as_str())' \
   $'                    && !self.full(id, now)\n                    && (usable(id.as_str()) || true) // knife' \
   a_relay_takes_the_first_free_account_in_the_seat_s_order
# SO10 archiving a seat keeps its order
si '                tokio::task::spawn_blocking(move || crate::account_relay::forget_seat_order(&sid))' \
   '                tokio::task::spawn_blocking(move || drop(sid)) // knife' \
   a_seat_s_kept_order_is_read_and_an_open_with_one_says_it_was_not_taken
# SO13 a relay goes on round the order instead of back to a freed earlier account (3e53b 21:55)
so '        self.ordered_with(family, Some(seat))' \
   '        ({ let o = self.ordered_with(family, Some(seat)); let at = o.iter().position(|i| i == from).unwrap_or(0); o.iter().cycle().skip(at + 1).take(o.len()).cloned().collect::<Vec<_>>() }) // knife' \
   a_seat_goes_back_to_a_freed_earlier_account_only_when_its_own_is_full_next
# SO14 a relay back is said as forward
so '        (Some(f), Some(t)) if t < f => "back",' \
   '        (Some(f), Some(t)) if t > f => "back", // knife' \
   a_seat_goes_back_to_a_freed_earlier_account_only_when_its_own_is_full_next
# SO11 an open that sends an order is not told it was not taken
si '            if req.account_order.is_some() {' \
   '            if req.account_order.is_some() && false { // knife' \
   a_seat_s_kept_order_is_read_and_an_open_with_one_says_it_was_not_taken
# SO15 the act without a fingerprint is a page act again
pa $'    crate::account_relay::PIN,\n' $'    crate::account_relay::PIN,\n    crate::account_relay::SEAT_ORDER_RETIRED,\n' \
   a_conversation_cannot_ask_for_a_seat_s_account_order
# SO16 the open's step does not say the order was not taken
sl '                response["warn"] = serde_json::json!(ACCOUNT_ORDER_RETIRED);' '                response["warn_"] = serde_json::json!(ACCOUNT_ORDER_RETIRED); // knife' a_host_seat_takes_its_account_order_and_does_not_start_unwritten
