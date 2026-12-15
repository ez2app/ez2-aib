#!/usr/bin/env bash
# aib-knives: os=any
# KF1–KF5 (18992 12-15; Andy 全面切 Key、訂閱備用 via 9ad07, GUIDE-all-apikey-18992-1215 C): with
# 「Key 優先」 on, a subscription that frees is not moved back before the keys nor seats bound back
# to it, a turn on it does not put it first; the book keeps it; on asks the owner first.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/account_relay.rs
# the test names written out: the knife contract reads only $1..$9
keep_() { python3 -I scripts/knife.py "$K" "$1" "$2" \
  --expect-fail account_relay::tests::keys_first_keeps_the_keys_first_and_the_subscription_as_the_backup \
  -- cargo test -p aibd --locked --lib account_relay::tests::keys_first_keeps_the_keys_first_and_the_subscription_as_the_backup; }
ask_() { python3 -I scripts/knife.py "$K" "$1" "$2" \
  --expect-fail account_relay::tests::keys_first_on_asks_the_owner_and_only_the_built_in_page_sets_it \
  -- cargo test -p aibd --locked --lib account_relay::tests::keys_first_on_asks_the_owner_and_only_the_built_in_page_sets_it; }
# KF1 the subscription taken back all the same (reason: reclaimed_with_keys_first)
keep_ '    if book.keys_first.contains(family_name) {' '    if book.keys_first.contains(family_name) && false {'
# KF2 a turn on the subscription puts it first (reason: subscription_put_first)
keep_ '    let stays = oauth && book.keys_first.contains(family_name);' '    let stays = oauth && book.keys_first.contains(family_name) && false;'
# KF3 the subscription not known as one (reason: subscription_put_first)
keep_ '        || book.account(acct_id).is_some_and(|a| a.method == "oauth");' '        || book.account(acct_id).is_some_and(|a| a.method == "api_key");'
# KF4 the book does not keep it (reason: not_kept)
keep_ '    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]' '    #[serde(default, skip_serializing)]'
# KF5 on written without the owner (reason: on_not_asked)
ask_ $'    if on {\n        let keys = book' $'    if on && false {\n        let keys = book'
