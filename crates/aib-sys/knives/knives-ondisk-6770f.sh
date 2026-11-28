#!/usr/bin/env bash
# aib-knives: os=unix
# OD1 (6770f; f163c REVIEW-chain-6770f-f163c-1b78c277 L2): a file is counted by what it takes on
# disk, not its length (a sparse disk image says terabytes). OD2 (Windows) is in
# knives-ondisk-win-6770f.sh; OD3 / OD4 (aibd) in crates/aibd/knives/knives-diskclean-dev-6770f.sh.
# Broken, it turns its test red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
od() { python3 -I scripts/knife.py crates/aib-sys/src/ondisk.rs "$1" "$2" --expect-fail "ondisk::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "ondisk::tests::$3"; }
# OD1 the length is counted when it is more than the blocks
od '    m.blocks().saturating_mul(512)' '    m.blocks().saturating_mul(512).max(m.len()) // knife' a_sparse_file_counts_what_it_holds_not_its_length
