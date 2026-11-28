#!/usr/bin/env bash
# aib-knives: os=any
# TA1–TA2, AG1–AG3, AK1–AK3 (08de5 11-28; 3e53b REVIEW 00aa N1, on 6770f ee41 token_ask; AG: agy 1.5.19 keeps its
# login in the keychain, ebab8 20:22 + 3e53b 20:22 four conditions): the keychain is asked for
# the item's attributes only (never -g / -w), and with no seat HOME handed over this aibd's own
# HOME is kept. AK1–AK3 (08de5 11-28 21:3x, ebab8 21:29): agy's item is service gemini AND account
# antigravity, both asked in one question. Each, broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
ta() { python3 -I scripts/knife.py crates/aibd/src/workspace.rs "$1" "$2" --expect-fail "workspace::tests::$3" \
  -- cargo test -p aibd --locked --lib "workspace::tests::$3"; }
# TA1 the secret itself is asked for
ta '        c.args([flag, key]);' \
   '        c.args(["-w", flag, key]); // knife' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
# TA2 a HOME is set with none handed over
ta '    if let Some(h) = home {' \
   '    if let Some(h) = home.or(Some(std::path::Path::new("/"))) { // knife' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
# AG1 another account's HOME (no login keychain) takes the seat's keychain item as its login
ta '        || (seat == Some(home) && keychain())' \
   '        || (seat.is_some() && keychain()) // knife' \
   agy_is_logged_in_by_its_file_or_by_the_seat_home_s_keychain_only
# AG2 the keychain item is not taken as agy's login
ta '        || (seat == Some(home) && keychain())' \
   '        || (seat == Some(home) && keychain() && home.as_os_str().is_empty()) // knife' \
   agy_is_logged_in_by_its_file_or_by_the_seat_home_s_keychain_only
# AG3 the account is asked as a service
ta '        KeyBy::Account => "-a",' \
   '        KeyBy::Account => "-s",' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
# AK1 another service is asked
ta 'pub const AGY_KEYCHAIN_SERVICE: &str = "gemini";' \
   'pub const AGY_KEYCHAIN_SERVICE: &str = "jetski-standalone-oauth-token";' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
# AK2 another account is asked
ta 'pub const AGY_KEYCHAIN_ACCOUNT: &str = "antigravity";' \
   'pub const AGY_KEYCHAIN_ACCOUNT: &str = "antigravity-oauth-token";' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
# AK3 only the service is asked (any other tool's gemini item would pass for agy's)
ta '    (KeyBy::Account, AGY_KEYCHAIN_ACCOUNT),' \
   '    // knife: account not asked' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
# AG5 (3e53b REVIEW-agyacct N1) agy on macOS told as looked for in its file only
ta '    brand == "agy" && !macos' \
   '    brand == "agy" && (!macos || brand.len() == 3) // knife' \
   agy_off_macos_is_told_as_looked_for_in_its_file_only
