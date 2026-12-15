#!/usr/bin/env bash
# aib-knives: os=unix
# 席的通行碼改放檔案 (001c4 12-15, afb95 1, 2, 5): a program in a seat speaks with its own pass
# or not at all; the pass is read only from a plain file of its owner alone, holding one token.
# Each knife breaks one rule and must turn its own test red (scripts/knife.py: BITES only when the
# named test is among the failed); each still builds under RUSTFLAGS=-Dwarnings. Look for
# KNIFE-MISS line by line (set -u, no -e).
set -u
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
KNIFE_MISS=
# every path and test name written out in each wrapper (knife-anchors / aib-knife read only $1..$9)
kv() { python3 -I scripts/knife.py crates/aib-plan/src/via_aibd.rs "$1" "$2" \
  --expect-fail a_seat_speaks_with_its_own_pass_and_a_bad_pass_sends_nothing \
  -- cargo test -p aib-plan --locked --test seat_pass_send a_seat_speaks_with_its_own_pass_and_a_bad_pass_sends_nothing || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $3" >&2; }; }
kc() { python3 -I scripts/knife.py crates/aib-plan/src/card.rs "$1" "$2" \
  --expect-fail a_seat_speaks_with_its_own_pass_and_a_bad_pass_sends_nothing \
  -- cargo test -p aib-plan --locked --test seat_pass_send a_seat_speaks_with_its_own_pass_and_a_bad_pass_sends_nothing || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $3" >&2; }; }
ku() { python3 -I scripts/knife.py crates/aib-plan/src/via_aibd.rs "$1" "$2" \
  --expect-fail a_seat_pass_is_read_only_from_its_owners_own_file \
  -- cargo test -p aib-plan --locked --lib a_seat_pass_is_read_only_from_its_owners_own_file || { KNIFE_MISS="${KNIFE_MISS}x"; echo "KNIFE-MISS $3" >&2; }; }
# SP1 a pass file that is gone or wrong counts as "not a seat": aibd's start-up token goes instead
kv \
   '            Err(why) => SeatPass::Bad(why),' \
   '            Err(_why) => SeatPass::NotASeat, // knife' SP1
# SP2 a seat with a good pass still sends the start-up token
kc \
   '                        crate::via_aibd::SeatPass::Token(t) => Some(t),' \
   '                        crate::via_aibd::SeatPass::Token(t) => Some(t).filter(|_| false), // knife' SP2
# SP3 a pass open to the group or others is read
ku '        if before.permissions().mode() & 0o077 != 0 {' \
   '        if before.permissions().mode() & 0o077 != 0 && false { // knife' SP3
# SP4 a link is followed to the pass it points at
ku '    let before = std::fs::symlink_metadata(file).map_err(|_| "missing")?;' \
   '    let before = std::fs::metadata(file).map_err(|_| "missing")?; // knife' SP4
# SP5 a file of words is taken for a token
ku '    let one_token = !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic());' \
   '    let one_token = !t.is_empty() && (t.bytes().all(|b| b.is_ascii_graphic()) || true); // knife' SP5
# SP6 an empty path is read as a file name
ku '    if file.as_os_str().is_empty() {' \
   '    if file.as_os_str().is_empty() && false { // knife' SP6
if [ -n "$KNIFE_MISS" ]; then echo "knives-seat-pass-file-001c4: ${#KNIFE_MISS} 把不咬" >&2; exit 1; fi
echo "knives-seat-pass-file-001c4: 全咬"
