#!/usr/bin/env bash
# aib-knives: os=any
# KZ1–KZ4 (18992 12-15; Andy via 9ad07 12-15 「清空只刪沒加星的」, found by b58db): clearing the sent
# history with keep_starred keeps the texts that are a favourite's text and deletes the rest;
# keep_starred goes with all only; plain all still clears every one.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
K=crates/aibd/src/chat_keep.rs
# the test names written out: the knife contract reads only $1..$9
star_() { python3 -I scripts/knife.py crates/aibd/src/chat_keep.rs "$1" "$2" \
  --expect-fail chat_keep::tests::clearing_the_history_can_keep_the_starred \
  -- cargo test -p aibd --locked --lib chat_keep::tests::clearing_the_history_can_keep_the_starred; }
# KZ1 the starred deleted too (reason: counts)
star_ '            d.history.retain(|h| favs.iter().any(|f| f.text == h.text));' '            d.history.retain(|h| favs.iter().any(|f| f.text == h.text) && false);'
# KZ2 keep_starred not heard (reason: counts)
star_ '        (true, None) if keep_starred => {' '        (true, None) if keep_starred && false => {'
# KZ3 keep_starred without all taken (reason: keep_starred_without_all)
star_ '    if keep_starred && !all {' '    if keep_starred && !all && false {'
# KZ4 plain all leaves one (reason: all_kept_some)
star_ '        (true, None) => d.history.clear(),' '        (true, None) => d.history.truncate(1),'
