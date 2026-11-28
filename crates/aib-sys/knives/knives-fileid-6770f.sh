#!/usr/bin/env bash
# aib-knives: os=unix   # FI5 tests a link (cfg(unix))
# FI5 / FI6 (6770f; DESIGN-fileid-6770f-1128 r0, 3e53b PRE-READ-fileid-3e53b-1128 L1–L2 /
# N2): a path with a NUL is refused; a link is itself unless followed (FI2 is in
# crates/aibd/knives/knives-diskclean-release-6770f.sh). FI1 / FI3 / FI4 (Windows) are in
# knives-fileid-win-6770f.sh. Each, broken, turns its own test red and still builds under
# -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
fx() { python3 -I scripts/knife.py crates/aib-sys/src/fileid.rs "$1" "$2" --expect-fail "fileid::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "fileid::tests::$3"; }
# FI6 a path with a NUL is passed on (cut at the NUL or refused by another error)
fx '    p.as_os_str().as_encoded_bytes().contains(&0)' '    p.as_os_str().as_encoded_bytes().contains(&0) && false // knife' a_path_with_a_nul_is_refused
# FI5 a link is followed when it should be itself
fx '        std::fs::symlink_metadata(p)?' '        std::fs::metadata(p)? // knife' a_link_is_itself_unless_followed
