#!/usr/bin/env bash
# aib-knives: os=unix
# DBT1 (AI Dev Flow 1.1b part 2a; FLOW 1.1 做法 r2 M3): the boot clock that counts sleep,
# crates/aib-sys/src/bootclock.rs. The OS clock itself (CLOCK_MONOTONIC on macOS, CLOCK_BOOTTIME
# on Linux) is not knifed: no test can put the machine to sleep. Broken, the knife turns its test
# red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
bc() { python3 -I scripts/knife.py crates/aib-sys/src/bootclock.rs "$1" "$2" --expect-fail "bootclock::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "bootclock::tests::"; }
# BC1 nanoseconds taken as microseconds: the clock runs a thousand times too fast
bc '    sec.checked_mul(1000)?.checked_add(nsec / 1_000_000)' \
   '    sec.checked_mul(1000)?.checked_add(nsec / 1_000) // knife' \
   seconds_and_nanoseconds_are_whole_milliseconds
