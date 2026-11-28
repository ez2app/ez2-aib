#!/usr/bin/env bash
# aib-knives: os=any
# TA1–TA2 (08de5 11-28; 3e53b REVIEW 00aa N1, on 6770f ee41 token_ask): the keychain is asked for
# the item's attributes only (never -g / -w), and with no seat HOME handed over this aibd's own
# HOME is kept. Each, broken, turns its own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
ta() { python3 -I scripts/knife.py crates/aibd/src/workspace.rs "$1" "$2" --expect-fail "workspace::tests::$3" \
  -- cargo test -p aibd --locked --lib "workspace::tests::$3"; }
# TA1 the secret itself is asked for
ta '    c.args(["find-generic-password", "-s", service]);' \
   '    c.args(["find-generic-password", "-w", "-s", service]); // knife' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
# TA2 a HOME is set with none handed over
ta '    if let Some(h) = home {' \
   '    if let Some(h) = home.or(Some(std::path::Path::new("/"))) { // knife' \
   a_brand_without_a_login_under_the_seat_home_is_not_logged_in
