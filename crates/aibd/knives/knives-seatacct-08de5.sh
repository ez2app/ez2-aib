#!/usr/bin/env bash
# aib-knives: os=any
# SA1 (08de5 11-28, council seatacct A): an account book that cannot be written at a seat's open
# is an error, not the first account said as chosen. Broken, its test turns red. Run from the
# repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
sa() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" --expect-fail "account_relay::tests::$3" \
  -- cargo test -p aibd --locked --lib "account_relay::tests::$3"; }
# SA1 a book not written is taken as written
sa '    .unwrap_or(Err(AssignError::Unwritten))' \
   '    .unwrap_or(Ok(())) // knife' \
   an_account_book_not_written_is_an_error_not_the_first_account
