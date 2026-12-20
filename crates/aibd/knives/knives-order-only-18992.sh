#!/usr/bin/env bash
# aib-knives: os=any
# OQ1–OQ5 (18992 12-15; Andy via 9ad07: no 「Key 優先」, the order is the only rule): aibd
# never moves the order (no promote on a good turn, no OAuth taken back first); a seat starts on
# the first account of its order not at its limit, so it goes back to one ranked higher once it
# frees; the page says so.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/account_relay.rs
W=apps/web/dist/ws.js
# the test names written out: the knife contract reads only $1..$9
k() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_order_is_the_only_rule_and_only_the_owner_moves_it \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_order_is_the_only_rule_and_only_the_owner_moves_it; }
w() { python3 -I scripts/knife.py apps/web/dist/ws.js "$1" "$2" \
  --expect-fail the_page_says_the_order_is_the_only_rule \
  -- cargo test -p aibd --locked --test limit_card_page the_page_says_the_order_is_the_only_rule; }
# OQ1 a seat stays on its account until that one is full (reason: not_back_to_first)
k '        Ok(next) if next != cur => {' '        Ok(next) if next != cur && book.full(&cur, now) => {'
# OQ2 a start moves the order (reason: order_moved_on_limit)
k $'        Ok(next) if next != cur => {\n            book.seats' $'        Ok(next) if next != cur => {\n            book.order.insert(family_name.to_owned(), vec![next.clone()]);\n            book.seats'
# OQ3 the list does not say when the one ranked above frees (reason: ahead_reset_not_said)
k '                .take_while(|id| **id != now_on)' '                .take_while(|id| **id != now_on && false)'
# OQ4 the 帳號接力 note reads the old field (reason: old_rule_said)
w 'Number(P.ahead_earliest_reset) > nowS' 'Number(P.oauth_earliest_reset) > nowS'
# OQ5 the card says the old rule (reason: old_rule_said)
w 'When an account ranked above it recovers' 'Once verified working, auto-reclaims OAuth; when an account ranked above it recovers'
