#!/usr/bin/env bash
# aib-knives: os=unix   # PJ8–PJ9's act test is cfg(unix) (the seat-input harness); the book test runs anywhere
# PJ1–PJ10 (18992 12-15; SPEC-host-plugin-seat-source A, Andy): a seat's own 算力來源 comes
# first for it; at its limit the seat goes on with the next in order and back to it at a start
# once it frees (not when it cannot be used here); the list says which one, how it stands and
# 正常 / 快用完 / 到上限; it is chosen from the built-in page only with the owner's fingerprint
# for that seat and that account.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/account_relay.rs
I=crates/aibd/src/seat_input.rs
# the test names written out: the knife contract reads only $1..$9
k() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_seat_s_own_account_comes_first_and_it_goes_back_once_that_one_frees \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_seat_s_own_account_comes_first_and_it_goes_back_once_that_one_frees; }
a() { python3 -I scripts/knife.py "$1" "$2" "$3" \
  --expect-fail a_seat_s_own_account_changes_only_with_the_owners_ticket_for_it \
  -- cargo test -p aibd --locked --test seat_acct_pin a_seat_s_own_account_changes_only_with_the_owners_ticket_for_it; }
# PJ1 a resumed seat does not go back to its own once it frees (reason: not_back_to_pin)
k $'    if keeps_conversation\n        && !back_to_pin' $'    if keeps_conversation\n        && (!back_to_pin || true)'
# PJ2 its own taken back though not usable here (reason: unusable_pin_taken)
k '&& usable(p) && book.ordered(family_name).contains(p)' '&& (usable(p) || true) && book.ordered(family_name).contains(p)'
# PJ3 an account not of the family pinned (reason: unknown_pinned)
k 'if !b.ordered(family_name).iter().any(|x| x == id) {' 'if !b.ordered(family_name).iter().any(|x| x == id) && false {'
# PJ4 its own at its limit not said (reason: pin_full_not_said)
k '} else if self.full(pin, now) {' '} else if self.full(pin, now) && false {'
# PJ5 the book's account read before the running one (reason: running_not_read)
k '} else if running.or_else(|| self.seats.get(seat)) == Some(pin) {' '} else if self.seats.get(seat).or(running) == Some(pin) {'
# PJ6 快用完 only past 80% (reason: near_not_said)
k '>= cap * NEAR_CAP)' '> cap * NEAR_CAP)'
# PJ7 the act's body reads another key (reason: bad_body_read)
k 'matches!(k.as_str(), "type" | "seat_id" | "id" | "ticket")' 'matches!(k.as_str(), "type" | "seat_id" | "id" | "ticket" | "ids")'
# PJ8 a ticket for another account lets it through (reason: ticket_for_other_account_passed)
a crates/aibd/src/account_relay.rs $'        return crate::repos::not_approved();\n    }\n    let (fam, sid, want)' $'        let _ = crate::repos::not_approved();\n    }\n    let (fam, sid, want)'
# PJ9 a user folder page pins (reason: user_page_pinned)
a crates/aibd/src/seat_input.rs 'let pin_not_from_this_page = held_as_user_page(&page).await || page.carried;' 'let pin_not_from_this_page = page.carried && held_as_user_page(&page).await;'
# PJ10 the list does not say it (reason: pin_not_listed)
a crates/aibd/src/account_relay.rs '"seat_pinned": seat_pins(&book, &run, t),' '"seat_pinned_": seat_pins(&book, &run, t),'
echo "knives-seat-pin: 全咬"
