#!/usr/bin/env bash
# aib-knives: os=unix   # the 補登 test is cfg(unix) (the seat-input harness)
# SP4–SP6 (08de5 11-28; 3e53b PRE-READ-spadd-speed 第 2 點 刀 a / b / c, 第 3 點): a 補登's resend
# checks every signature now and writes only the very text approved (a kept answer that differs
# is refused); each provider's look is journalled. Each, broken, turns its test red and still
# builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file and test target
sa() { python3 -I scripts/knife.py crates/aibd/src/session_policy_add.rs "$1" "$2" --expect-fail "$3" \
  -- cargo test -p aibd --locked --test session_policy_add_route "$3"; }
# SP4 (刀 a / c) the resend words its text from kept answers, as the first trip does
sa '    if resend {' \
   '    if resend && dirs.is_empty() {' \
   a_resend_writes_only_what_its_own_check_now_finds_as_approved
# SP5 (刀 b) a resend whose check now differs from the approved text writes anyway
sa '            if !crate::owner_ok::approved_for(&t, &ask) {' \
   '            if !crate::owner_ok::approved_for(&t, &ask) && t.is_empty() {' \
   a_resend_writes_only_what_its_own_check_now_finds_as_approved
# SP6 (第 3 點) a provider's look is never journalled for the page
sa '    if store.append(vec![ev]).is_err() {' \
   '    if ev.payload.is_null() && store.append(vec![ev]).is_err() {' \
   a_resend_writes_only_what_its_own_check_now_finds_as_approved
