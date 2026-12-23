#!/usr/bin/env bash
# aib-knives: os=any
# SSL1–SSL5 (2026-12-23): claude's own words for each limit its error reference lists are heard as
# a used-up account, its five-hour "session limit" first; another "session limit", or one model's
# limit, is not one.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
k() { python3 -I scripts/knife.py "crates/aibd/src/$1" "$3" "$4" \
  --expect-fail "$2" -- cargo test -p aibd --locked --lib "$2"; }
# SSL1 a seat at its five-hour limit stays where it is (reason: session_limit_seat_left)
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '    "hit your session limit",' '    "hit your session limit!",' \
  --expect-fail a_claude_seat_goes_on_when_its_session_limit_is_hit \
  -- cargo test -p aibd --locked --test relay_session_limit
# SSL2 any session limit is the account's (reason: other_said_limit)
k account_relay.rs account_relay::tests::a_used_up_account_is_told_from_other_failures '    "hit your session limit",' '    "session limit",'
# SSL3 one model's limit takes the whole account (reason: other_said_limit)
k account_relay.rs account_relay::tests::a_used_up_account_is_told_from_other_failures '        || CLAUDE_USED_UP.iter().any(|w| low.contains(w))' '        || CLAUDE_USED_UP.iter().any(|w| low.contains(w)) || low.contains("opus limit")'
# SSL4 a spend limit is not heard (reason: limit_not_told)
k account_relay.rs account_relay::tests::a_used_up_account_is_told_from_other_failures '    "monthly spend limit",' '    "monthly spend limit!",'
# SSL5 a seat that ended at it does not say it was the usage (reason: session_limit_not_a_reason)
k slots.rs slots::tests::a_session_that_ended_for_its_usage_or_a_login_is_low_power '        "hit your session limit",' '        "hit your session limit!",'
echo "knives-session-limit: 全咬"
