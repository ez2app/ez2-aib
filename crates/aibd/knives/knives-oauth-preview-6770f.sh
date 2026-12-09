#!/usr/bin/env bash
# aib-knives: os=unix
# OG1–OG3 (6770f; ebab8 11-28 10:27, Andy's preview n=46 409 after the fingerprint): an OAuth
# account whose login cannot start here (a preview: login_in_parent) is refused before the
# card, the folder and the book; /version says so first. Each, broken, turns its own test red
# and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# OG1 an OAuth account in a preview goes on to the card
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '    if method != "oauth" {' '    if method != "oauth" || !method.is_empty() { // knife' \
  --expect-fail account_relay::tests::an_oauth_account_that_cannot_log_in_here_is_refused_before_the_card -- cargo test -p aibd --locked --lib account_relay::tests::an_oauth_account_that_cannot_log_in_here_is_refused_before_the_card
# OG2 the refusal is not where acct_add asks first
python3 -I scripts/knife.py crates/aibd/src/account_relay.rs '    if let Some((status, why)) = oauth_refusal(' '    if let Some((status, why)) = self::oauth_refusal( // knife' \
  --expect-fail account_relay::tests::an_oauth_account_that_cannot_log_in_here_is_refused_before_the_card -- cargo test -p aibd --locked --lib account_relay::tests::an_oauth_account_that_cannot_log_in_here_is_refused_before_the_card
# OG3 /version says a login may start in a preview
python3 -I scripts/knife.py crates/aibd/src/workspace.rs '        "login_allowed": login_reason.is_none(),' '        "login_allowed": login_reason.is_some(), // knife' \
  --expect-fail workspace::tests::the_page_and_the_seat_say_the_same_network -- cargo test -p aibd --locked --lib workspace::tests::the_page_and_the_seat_say_the_same_network
echo "oauth preview knives: 3/3 bite"
