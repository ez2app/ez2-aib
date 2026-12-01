#!/usr/bin/env bash
# aib-knives: os=any
# MT1–MT6 (ebab8 11-28 18:42, 3e53b PRE-READ-mac-default-touchid K1–K4 K7): with AIBD_PAIRING / AIBD_OWNER_TOUCH
# unset, a Mac aibd pairs through its fingerprint key and lets the page ask it, like Windows; a plain Mac install
# makes the key; a value given still decides; unset is never the weak terminal pairing. Each, broken, turns its
# own test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function: one wrapper per file and test target
mp() { python3 -I scripts/knife.py crates/aibd/src/pairing.rs "$1" "$2" --expect-fail "pairing::tests::$3" \
  -- cargo test -p aibd --locked --lib "pairing::tests::$3"; }
ms() { python3 -I scripts/knife.py crates/aibd/src/selfcheck.rs "$1" "$2" --expect-fail "selfcheck::tests::$3" \
  -- cargo test -p aibd --locked --lib "selfcheck::tests::$3"; }
mi() { python3 -I scripts/knife.py crates/aibd/src/install.rs "$1" "$2" --expect-fail "install::tests::$3" \
  -- cargo test -p aibd --locked --lib "install::tests::$3"; }
mc() { python3 -I scripts/knife.py crates/aibd/src/ctl.rs "$1" "$2" --expect-fail "ctl::tests::$3" \
  -- cargo test -p aibd --locked --bin aibd "ctl::tests::$3"; }
# MT1 (K1 K2) macOS is not a system that proves the owner: unset pairing / owner asks stay off on a Mac
mp '    matches!(os, "windows" | "macos")' '    matches!(os, "windows")' \
   a_mac_aibd_pairs_through_its_fingerprint_unless_told_otherwise
# MT2 (K4) unset is the weak terminal pairing where the owner can be proven
mp '            None if presence_os => ConfirmChannel::TouchId,' '            None if presence_os => ConfirmChannel::TerminalUnverified,' \
   a_mac_aibd_pairs_through_its_fingerprint_unless_told_otherwise
# MT3 (K3) a value given no longer decides on a Mac: AIBD_PAIRING=off still pairs
mp '            _ => ConfirmChannel::from_env_value(v),' '            Some(_) if presence_os => ConfirmChannel::TouchId, _ => ConfirmChannel::from_env_value(v),' \
   a_mac_aibd_pairs_through_its_fingerprint_unless_told_otherwise
# MT4 selfcheck reads the pairing by the Windows-only rule: a Mac with nothing set says off
ms '    let ch = ConfirmChannel::from_env_here(env_value, crate::pairing::presence_os(os));' '    let ch = ConfirmChannel::from_env_here(env_value, windows);' \
   the_pairing_row_names_a_weak_pairing_and_never_fails
# MT5 (K7) a plain Mac install makes no pairing key (the default pairing then has none)
mi '            crate::pairing::presence_os(h.os),' '            false,' \
   a_plain_mac_install_makes_the_pairing_key
# MT6 the off hint no longer names the way back (taking AIBD_PAIRING out)
mc 'aibd install --unset-env AIBD_PAIRING; Windows:' 'aibd install --env AIBD_PAIRING=touchid; Windows:' \
   the_off_hint_names_the_weak_pairing
