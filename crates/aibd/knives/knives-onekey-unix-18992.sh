#!/usr/bin/env bash
# aib-knives: os=unix
# OK33 (18992 12-12, afb95 REVIEW-onekey-full N3): a seal is opened without following a link and
# the opened file itself checked. Unix only: its test makes a symlink (Windows needs a right for
# that; not_yet_windows_verified). The knife turns its own test red on the reason written after it.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
cd "$(git rev-parse --show-toplevel)"
r() { python3 -I scripts/knife.py "$2" "$3" "$4" --expect-fail "$1" -- cargo test -p aibd --locked --lib "$1"; }

# OK33 (N3) a seal that is a link is followed and read — reason: link_read
r a_seal_that_is_a_link_is_not_read crates/aibd/src/sealed_key.rs \
  '    let file = crate::send_back::open_nofollow(p).map_err(|_| "seal_unsafe")?;' \
  '    let file = std::fs::File::open(p).map_err(|_| "seal_unsafe")?;'
