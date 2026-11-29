#!/usr/bin/env bash
# aib-knives: os=any
# SO1–SO16 (08de5 11-28; SO16 n=60 merge, 3e53b N1 on 2f7da4206b, IFACE-seat-account-order-08de5-1128 r1, council seatacct + 3e53b D1): a
# seat's own account order is read in one place, checked, written alone, cleared when the seat is
# archived, and used at the open and the relay. Each, broken, turns its own test red. Run from the
# repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
sp() { python3 -I scripts/knife.py crates/aibd/src/seat_input.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test seat_acct_order "$3"; }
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
# SO3 writing a seat's order changes the family's order too
so '            Some(i) => b.seat_order.insert(seat.to_owned(), i.clone()),' \
   '            Some(i) => b.order.insert(family_name.to_owned(), i.clone()).and(b.seat_order.insert(seat.to_owned(), i.clone())), // knife' \
   a_seat_s_order_is_checked_and_only_its_own_entry_is_written
# SO4 an archived seat's order is kept
so '    if with_book(home, |b| b.seat_order.remove(seat)).is_err() {' \
   '    if with_book(home, |b| b.seat_order.get(seat).cloned()).is_err() { // knife' \
   an_archived_seat_s_order_is_cleared
# SO5 nine accounts are taken
so '    if ids.len() > PER_FAMILY_MAX {' \
   '    if ids.len() > PER_FAMILY_MAX * 2 { // knife' \
   a_seat_s_order_is_checked_and_only_its_own_entry_is_written
# SO6 a relay goes to an account at its limit (now stays used: dropping it is an unused-variable
# error under -D warnings, a compile-error bite; 90856 n=60 9a07)
so '            .find(|id| id != from && !self.full(id, now) && usable(id.as_str()))' \
   '            .find(|id| id != from && (!self.full(id, now) || true) && usable(id.as_str())) // knife' \
   a_relay_takes_the_first_free_account_in_the_seat_s_order
# SO7 an id listed twice is taken
so '    if ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id)) {' \
   '    if false && ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id)) { // knife' \
   a_seat_s_order_is_checked_and_only_its_own_entry_is_written
# SO8 the open picks by the family's order, not the seat's
so '            .pick_for(family_name, Some(seat_id), t, |id| usable(home, id))' \
   '            .pick_for(family_name, None, t, |id| usable(home, id)) // knife' \
   an_open_with_an_order_keeps_it_and_takes_its_first_account
# SO9 a relay goes to an account that is not logged in (agy-style usable ignored)
so '            .find(|id| id != from && !self.full(id, now) && usable(id.as_str()))' \
   '            .find(|id| id != from && !self.full(id, now) && (usable(id.as_str()) || true)) // knife' \
   a_relay_takes_the_first_free_account_in_the_seat_s_order
# SO10 archiving a seat keeps its order
si '                tokio::task::spawn_blocking(move || crate::account_relay::forget_seat_order(&sid))' \
   '                tokio::task::spawn_blocking(move || drop(sid)) // knife' \
   a_seat_s_own_account_order_is_set_by_the_page_and_goes_with_the_seat
# SO11 the page's order is not handed to the open
si '                req.account_order.as_deref(),' \
   '                req.account_order.as_deref().filter(|_| false), // knife' \
   a_seat_s_own_account_order_is_set_by_the_page_and_goes_with_the_seat
# SO12 an order naming no account opens a seat
si '        if let Err(reason) = crate::account_relay::seat_order_check(&book, &req.provider, ids) {' \
   '        if let Err(reason) = crate::account_relay::seat_order_check(&book, &req.provider, ids).or_else(|_| Ok::<(), &'\''static str>(())) { // knife' \
   a_seat_s_own_account_order_is_set_by_the_page_and_goes_with_the_seat
# SO13 a relay goes on round the order instead of back to a freed earlier account (3e53b 21:55)
so '        self.ordered_with(family, Some(seat))' \
   '        ({ let o = self.ordered_with(family, Some(seat)); let at = o.iter().position(|i| i == from).unwrap_or(0); o.iter().cycle().skip(at + 1).take(o.len()).cloned().collect::<Vec<_>>() }) // knife' \
   a_seat_goes_back_to_a_freed_earlier_account_only_when_its_own_is_full_next
# SO14 a relay back is said as forward
so '        (Some(f), Some(t)) if t < f => "back",' \
   '        (Some(f), Some(t)) if t > f => "back", // knife' \
   a_seat_goes_back_to_a_freed_earlier_account_only_when_its_own_is_full_next
# SO15 a user folder page sets a seat's order
sp '            let order_not_from_this_page = held_as_user_page(&page).await || page.carried;' \
   '            let order_not_from_this_page = page.carried && held_as_user_page(&page).await; // knife' \
   a_seat_s_own_account_order_is_set_by_the_page_and_goes_with_the_seat
# SO16 the account step does not get the page's order (a host seat's, or any). The field stays read
# (None alone leaves OpenReq.account_order never read: dead_code under -D warnings, a compile-error
# bite; 90856 n=60 22b4) and the text loses `as_deref()`, which the test reads (a mutant keeping it
# would pass)
sl '                req.account_order.as_deref(),' '                req.account_order.as_ref().map(Vec::as_slice).filter(|_| false), // knife' a_host_seat_takes_its_account_order_and_does_not_start_unwritten
