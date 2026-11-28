#!/usr/bin/env bash
# aib-knives: os=unix
# CT1 (6770f IFACE-confirm-typed-6770f-1128; 3e53b PRE-READ-confirm-typed-3e53b-1128 N3): only the
# very phrase counts as typed. The window itself is
# tested by hand (f163c H10); the caller's knives (anything but Typed refuses the ticket) are in
# crates/aibd/knives. Broken, each turns its test red and still builds under -D warnings.
# Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
ct() { python3 -I scripts/knife.py crates/aib-sys/src/typed.rs "$1" "$2" --expect-fail "typed::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "typed::tests::$3"; }
# CT1 a text with the phrase in it (spaces, a zero-width character, a second copy) is taken
ct '    !phrase.is_empty() && typed == phrase' '    !phrase.is_empty() && typed.contains(phrase) // knife' only_the_very_phrase_is_typed
# CT1b an empty phrase is typed by typing nothing
ct '    !phrase.is_empty() && typed == phrase' '    typed == phrase // knife' only_the_very_phrase_is_typed
