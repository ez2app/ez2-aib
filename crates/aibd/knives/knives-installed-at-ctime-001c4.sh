#!/usr/bin/env bash
# aib-knives: os=unix
# IC1 (001c4 12-09; 5b560 / aeb5c): on Mac / Linux 「安裝於」 is the program file's ctime, which the swap's
# rename into place sets; the mtime a `cp -p` kept (r5 showed 15:28Z) is not it. Broken, it turns
# installed_at_is_when_the_file_was_put_in_place_or_none red (reason: kept_mtime_shown).
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
python3 -I scripts/knife.py crates/aibd/src/selfcheck.rs '    u64::try_from(m.ctime()).ok()' '    u64::try_from(m.mtime()).ok()' \
  --expect-fail installed_at_is_when_the_file_was_put_in_place_or_none \
  -- cargo test -p aibd --locked --lib selfcheck::tests::installed_at_is_when_the_file_was_put_in_place_or_none
