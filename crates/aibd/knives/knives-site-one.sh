#!/usr/bin/env bash
# aib-knives: os=unix   # the open's test is cfg(unix) (the seat-input harness)
# SO1-SO6: a site seat holds one site. Opening takes one code only; a list of several (a seat
# opened before the rule) runs no tool; a push that waited for the owner's window reads the list
# again before anything is sent. Broken, its test turns red. Run from the repo root.
set -eo pipefail
set -eu
umask 022
k() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --lib "$3"; }
ks() { python3 -I scripts/knife.py crates/aibd/src/seats.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test site_seat_one_site "$3"; }
# SO1 two sites open
k 'pub const MAX_SITES: usize = 1;' \
  'pub const MAX_SITES: usize = 2;' \
  open_names_every_site
# SO2 an older list of several is read as its first site
k '        [one] => Ok(one.clone()),' \
  '        [one, ..] if !one.is_empty() => Ok(one.clone()),' \
  a_seat_with_several_sites_runs_nothing
# SO3 a site the seat does not hold is asked of the host
k '    if ask.site().is_some_and(|s| s != own) {' \
  '    if ask.site().is_some_and(|s| s != own && s.is_empty()) {' \
  a_seat_with_several_sites_runs_nothing
# SO4 the list is not read again after the wait
k '    holds(data, seat, site)?;' \
  '    let _ = holds(data, seat, site);' \
  a_waiting_push_is_checked_again_when_the_window_opens
# SO5 after the wait any one site will do
k '    if seat_site(data, seat)? == site {' \
  '    if seat_site(data, seat)? == site || !site.is_empty() {' \
  a_waiting_push_is_checked_again_when_the_window_opens
# SO6 the open does not say why several are refused
ks '    if req.sites.len() > crate::site_seat::MAX_SITES {' \
   '    if req.sites.len() > crate::site_seat::MAX_SITES + 1 {' \
   several_sites_are_refused_before_the_owner_is_asked
echo "knives-site-one: all bite"
