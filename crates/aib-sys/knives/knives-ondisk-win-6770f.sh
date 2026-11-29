#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# OD2 (6770f; f163c REVIEW-chain-6770f-f163c-1b78c277 L2): on Windows a file is counted by the
# clusters it holds (GetCompressedFileSizeW), not its length. Broken, it turns its test red and
# still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
ow() { python3 -I scripts/knife.py crates/aib-sys/src/ondisk.rs "$1" "$2" --expect-fail "ondisk::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "ondisk::tests::$3"; }
# OD2 the length is counted when it is more than the clusters held
ow '    (u64::from(high) << 32) | u64::from(low)' '    ((u64::from(high) << 32) | u64::from(low)).max(m.len()) // knife' a_sparse_file_counts_what_it_holds_not_its_length
