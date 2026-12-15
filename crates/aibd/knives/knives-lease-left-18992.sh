#!/usr/bin/env bash
# aib-knives: os=any
# LZ1–LZ9 (18992 12-16; b58db 12-16 「lease_left 請排進 acct_list」): a disable keeps, on that
# disable only, the seats whose stop row said lease_left; acct_list lists them as lease_left,
# null when none; an older book reads with none and none is not written.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
# the test name written out: the knife contract reads only $1..$9
ll() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_seats_that_left_a_lease_are_kept_on_the_disable_and_listed \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_seats_that_left_a_lease_are_kept_on_the_disable_and_listed; }
# LZ1 a row without lease_left true kept (reason: wrong_seats_kept)
ll '        .filter(|r| r["lease_left"] == true)' '        .filter(|r| r["lease_left"] != false)'
# LZ2 only the first seat kept (reason: wrong_seats_kept)
ll '        .filter_map(|r| r["seat"].as_str().map(str::to_owned))' '        .filter_map(|r| r["seat"].as_str().map(str::to_owned)).take(1)'
# LZ3 another time's disable written (reason: other_disable_written)
ll '        if let Some(d) = b.disabled.get_mut(id).filter(|d| d.at == at) {' '        if let Some(d) = b.disabled.get_mut(id).filter(|d| d.at == at || true) {'
# LZ4 the seats not written (reason: lease_left_not_kept)
ll '            d.lease_left = left;' '            d.lease_left = left.into_iter().take(0).collect();'
# LZ5 the list drops them (reason: lease_left_not_listed)
ll '.map(|d| &d.lease_left).filter(|v| !v.is_empty()),' '.map(|d| &d.lease_left).filter(|v| v.is_empty()),'
# LZ6 an empty list listed, not null (reason: empty_lease_left_listed)
ll '.map(|d| &d.lease_left).filter(|v| !v.is_empty()),' '.map(|d| &d.lease_left).filter(|v| !v.is_empty() || true),'
# LZ7 none written into the book (reason: empty_written)
ll '    #[serde(default, skip_serializing_if = "Vec::is_empty")]' '    #[serde(default)]'
# LZ8 an older book (no field) does not read
ll '    #[serde(default, skip_serializing_if = "Vec::is_empty")]' '    #[serde(skip_serializing_if = "Vec::is_empty")]'
# LZ9 the disable does not keep its rows (reason: disable_does_not_keep)
ll '    let left = lease_left_of(&seats);' '    let left = lease_left_of(&seats[..0]);'
