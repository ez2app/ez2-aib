#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# FI1 / FI3 / FI4 (6770f; DESIGN-fileid-6770f-1128 r0, 3e53b PRE-READ-fileid-3e53b-1128 L1–L2):
# on Windows the file id, not the creation time, tells a folder put back under the same name;
# a junction is opened as itself and refused unless followed. Each, broken, turns its own test
# red and still builds under -D warnings. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
fw() { python3 -I scripts/knife.py crates/aib-sys/src/fileid.rs "$1" "$2" --expect-fail "fileid::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "fileid::tests::$3"; }
# FI1 the creation time (which SetFileTime sets) is taken as the id
fw '        id: u128::from_le_bytes(ids.FileId.Identifier),' '        id: u128::from(basic.CreationTime.unsigned_abs()), // knife' a_folder_put_back_under_the_same_name_is_another_one
# FI3 a junction is opened through to where it leads
fw '            FILE_FLAG_OPEN_REPARSE_POINT' '            FILE_FLAG_OPEN_REPARSE_POINT & 0 // knife' a_junction_is_refused_unless_followed
# FI4 a reparse point opened as itself is taken as a folder
fw '    if !follow && basic.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {' '    if !follow && basic.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && false { // knife' a_junction_is_refused_unless_followed
