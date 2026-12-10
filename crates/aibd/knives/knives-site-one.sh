#!/usr/bin/env bash
# aib-knives: os=unix   # the open's test is cfg(unix) (the seat-input harness)
# SO1-SO13: a site seat holds one customer's one site, as the host lists it for the card the page
# named, and its pushes go through that customer's card only. An older seat (a list of codes) runs
# no tool. A push that waited for the owner's window reads the seat and the card again before
# anything is sent. Broken, its test turns red. Run from the repo root.
set -eo pipefail
set -eu
umask 022
k() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kb() { python3 -I scripts/knife.py crates/aibd/src/site_bind.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
kh() { python3 -I scripts/knife.py crates/aibd/src/ez2_host.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
ks() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test site_seat_one_site "$3"; }
# SO1 two sites open
k 'pub const MAX_SITES: usize = 1;' \
  'pub const MAX_SITES: usize = 2;' \
  open_names_every_site
# SO2 an older list is read as any broken file (the person is not told to open a new one)
k '        return Err(REOPEN);' \
  '        return Err("site_unknown");' \
  an_older_seat_runs_nothing_and_a_seat_only_its_own_site
# SO3 a site the seat does not hold is asked of the host
k '    if ask.site().is_some_and(|s| s != held.site) {' \
  '    if ask.site().is_some_and(|s| s != held.site && s.is_empty()) {' \
  an_older_seat_runs_nothing_and_a_seat_only_its_own_site
# SO4 the seat is not read again after the wait
k '    holds(data, seat, held)?;' \
  '    let _ = holds(data, seat, held);' \
  a_waiting_push_is_checked_again_when_the_window_opens
# SO5 after the wait the same site of another customer will do
k '    if seat_held(data, seat)? == *held {' \
  '    if seat_held(data, seat)?.site == held.site {' \
  a_waiting_push_is_checked_again_when_the_window_opens
# SO6 the open does not say why several are refused
ks '    if req.sites.len() > crate::site_seat::MAX_SITES {' \
   '    if req.sites.len() > crate::site_seat::MAX_SITES + 1 {' \
   a_site_seat_is_refused_before_the_owner_is_asked
# SO7 one customer's call takes another customer's card
kh '        .filter(|r| r.role == "owner" && r.customer == customer)' \
   '        .filter(|r| r.role == "owner" && !customer.is_empty())' \
   a_customers_calls_take_that_customers_card
# SO8 while a code is renewed the first card in the book is taken
kh '    actor_of(&mine.iter().collect::<Vec<_>>(), now)' \
   '    actor_of(&mine.iter().take(1).collect::<Vec<_>>(), now)' \
   a_customers_calls_take_that_customers_card
# SO9 an expired card still opens a seat
kh '        return Err("site_card_expired");' \
   '        let _ = "site_card_expired";' \
   a_site_is_bound_only_as_its_cards_list_names_it
# SO10 another card stands in for the one the page named
kh '        .find(|r| r.id == card && r.role == "owner")' \
   '        .find(|r| !card.is_empty() && r.role == "owner")' \
   a_site_is_bound_only_as_its_cards_list_names_it
# SO11 a stopped site opens
kh '        return Err("site_stopped");' \
   '        let _ = "site_stopped";' \
   a_site_is_bound_only_as_its_cards_list_names_it
# SO12 the owner's window does not say which website
kb '&[&g.provider, "管理網站", &g.domain]' \
  '&[&g.provider, "管理網站"]' \
  open_names_every_site
# SO13 a site seat opens on Windows
k '    windows.then_some(NOT_ON_WINDOWS)' \
  '    (windows && cfg!(test) && false).then_some(NOT_ON_WINDOWS)' \
  open_names_every_site
echo "knives-site-one: all bite"
