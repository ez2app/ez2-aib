#!/usr/bin/env bash
# aib-knives: os=any
# KM1–KM5 (18992 12-15; Andy via 9ad07: 200 USD a key a month, Taipei's month): a new month's
# first spend starts from 0, the same month adds on, a key capped last month is free again
# before anything is spent, a book kept before months counts its spend as this month's.
# Not knifed: SPEND_RESET_DAY (the 1st: no day is before it, a knife would change nothing).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
F=crates/aibd/src/account_relay.rs
# the test name written out: the knife contract reads only $1..$9
km() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::a_keys_spend_starts_again_each_taipei_month \
  -- cargo test -p aibd --locked --lib account_relay::tests::a_keys_spend_starts_again_each_taipei_month; }
# KM1 a new month adds on to the last (reason: new_month_not_from_zero)
km '    if b.key_spent_month.get(acct).is_some_and(|m| *m != month) {' '    if b.key_spent_month.get(acct).is_some_and(|m| *m != month) && month.is_empty() {'
# KM2 every spend starts from 0 (reason: same_month_started_again)
km '    if b.key_spent_month.get(acct).is_some_and(|m| *m != month) {' '    if b.key_spent_month.get(acct).is_some_and(|m| *m != month || !month.is_empty()) {'
# KM3 the month read in UTC (reason: month_not_taipei)
km 'const TAIPEI_S: i64 = 8 * 3600;' 'const TAIPEI_S: i64 = 0;'
# KM4 last month's spend still read (reason: last_month_still_capped)
km $'        if stale {\n            return 0.0;' $'        if stale && false {\n            return 0.0;'
# KM5 a book from before months loses its spend (reason: old_spend_dropped)
km '    if b.key_spent_month.get(acct).is_some_and(|m| *m != month) {' '    if b.key_spent_month.get(acct).is_none_or(|m| *m != month) {'
echo "knives-key-month: 全咬"
