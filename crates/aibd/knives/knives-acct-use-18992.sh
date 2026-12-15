#!/usr/bin/env bash
# aib-knives: os=unix
# AUK1–AUK5 (18992 12-09; r9-3 acct_use, afb95 OPINION-acct-use-and-logout-afb95-1209 A): the
# account a family's next seats open with goes first in its order, the rest as they were; only an
# id of that family in the book; the ticket binds that family and that id; the one already first
# asks nothing; the built-in page of this pairing only.
# os=unix: the route test is unix (Windows not_yet_windows_verified).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test name written out: the knife contract reads only $1..$9 (001c4 r9 mini)
au() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail the_next_seats_account_changes_only_with_the_owners_ticket_for_it \
  -- cargo test -p aibd --locked --test acct_use_owner the_next_seats_account_changes_only_with_the_owners_ticket_for_it; }
# AUK1 the rest not kept as they were (reason: order_not_kept)
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '        .chain(order.iter().filter(|x| *x != id).cloned())' '        .chain(order.iter().filter(|x| !x.is_empty() || *x != id).cloned())' \
  --expect-fail account_relay::tests::the_account_used_goes_first_and_the_rest_keep_their_order \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_account_used_goes_first_and_the_rest_keep_their_order
# AUK2 an id not in the book asked for (afb95 A; reason: unknown_account_asked)
au '    if !order.contains(&id) {' '    if !order.contains(&id) && false {'
# AUK3 a ticket for one account takes another (afb95 A; reason: ticket_for_other_account_passed)
au $'    // the ticket binds the family and the id (afb95 A)\n    let bound = json!({"provider": provider, "id": id});' $'    // the ticket binds the family and the id (afb95 A)\n    let bound = json!({"provider": provider, "id": id.len().min(0)});'
# AUK4 the one already first asks the owner (reason: first_asked)
au '    if order.first() == Some(&id) {' '    if order.first() == Some(&id) && false {'
# AUK5 a user folder page or a carried pairing chooses it (afb95 A; reason: a_user_page_or_a_carried_pairing_chooses_the_account)
python3 -I scripts/knife.py crates/aibd/src/seat_input.rs '            if use_not_from_this_page {' '            if use_not_from_this_page && false {' \
  --expect-fail seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only \
  -- cargo test -p aibd --locked --lib seat_input::tests::accounts_change_from_the_built_in_page_in_this_pairing_only
echo "knives-acct-use: 全咬"
