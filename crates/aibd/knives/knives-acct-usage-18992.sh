#!/usr/bin/env bash
# aib-knives: os=any
# AU1–AU8 (18992 12-15; 9ad07 / Andy 17:1x A B D): each account's stream reading is kept under
# that account (not the brand's last seat's), says when it was seen and whether that is over
# 30 minutes ago, and an id aibd would not give is no row; the account list says when an account
# at its limit frees, that a claude account's renewal is 「查不到」 (never worked out), that a key
# has no end and its spend is aibd's own count.
# Not knifed: saw_quota's call to seen_for (the store is process-wide; the unit tests read the
# pure functions it calls).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
U=crates/aibd/src/account_usage.rs
F=crates/aibd/src/account_relay.rs
# the test names written out: the knife contract reads only $1..$9
kept() { python3 -I scripts/knife.py crates/aibd/src/account_usage.rs "$1" "$2" \
  --expect-fail account_usage::tests::a_reading_is_kept_under_its_own_account_with_when_it_was_seen \
  -- cargo test -p aibd --locked --lib account_usage::tests::a_reading_is_kept_under_its_own_account_with_when_it_was_seen; }
list() { python3 -I scripts/knife.py crates/aibd/src/account_relay.rs "$1" "$2" \
  --expect-fail account_relay::tests::the_list_says_when_a_limit_frees_and_what_is_not_known \
  -- cargo test -p aibd --locked --lib account_relay::tests::the_list_says_when_a_limit_frees_and_what_is_not_known; }
# AU1 two accounts of one engine share a row (reason: accounts_share_a_row)
kept '&& a.get("account") == b.get("account")' '&& (a.get("account") == b.get("account") || a.is_object())'
# AU2 an old reading not said old (reason: stale_not_said)
kept '        let stale = seen.is_none_or(|t| now - t > STALE_SECS);' '        let stale = seen.is_none_or(|t| now - t > STALE_SECS) && false;'
# AU3 a brand's row shown as an account's (reason: engine_row_shown_as_account)
kept $'        let Some(a) = r.get("account").and_then(Value::as_str) else {\n            continue;\n        };' $'        let a = r.get("account").and_then(Value::as_str).unwrap_or("claude:first");'
# AU4 an id aibd would not give kept (reason: odd_account_kept)
kept '                .filter(|a| crate::account_relay::any_id_ok(a))?' '                .filter(|a| crate::account_relay::any_id_ok(a) || !a.is_empty())?'
# AU5 a claude renewal not said (reason: renewal_not_said)
python3 -I scripts/knife.py crates/aibd/src/account_usage.rs '    p["renews_said"] = json!(RENEWS_UNKNOWN);' '    p["renews_said"] = json!(RENEWS_UNKNOWN.get(..0));' \
  --expect-fail account_usage::tests::a_claude_accounts_renewal_is_said_not_known \
  -- cargo test -p aibd --locked --lib account_usage::tests::a_claude_accounts_renewal_is_said_not_known
# AU6 a limit already past said (reason: past_until_said)
list '.map(|l| l.until).filter(|u| *u > t),' '.map(|l| l.until).filter(|u| *u > t || *u > 0),'
# AU7 a key said to end as a subscription does (reason: key_end_not_said)
list '"expires_said": if a.is_some_and(|a| a.method == "api_key") { KEY_NO_END }' '"expires_said": if a.is_some_and(|a| a.method == "api_key" && a.id.is_empty()) { KEY_NO_END }'
# AU8 a key's own count not said to be aibd's (reason: local_spend_not_said)
list '.then_some(KEY_SPENT_LOCAL),' '.then_some(KEY_SPENT_LOCAL).filter(|_| false),'
echo "knives-acct-usage: 全咬"
