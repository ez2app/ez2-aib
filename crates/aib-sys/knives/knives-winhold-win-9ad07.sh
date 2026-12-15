#!/usr/bin/env bash
# aib-knives: os=windows
# aib-knives: job=rust-windows
# WHD2-WHD6 (FLOW 3.4.4, 6.3; afb95 3.4.4 r1 L1; Andy 12-12: Mac and Windows both): on Windows AI
# Dev Flow deletes and moves by the handle it looked at, under folders held open, never through a
# junction and never over another file. Each, broken, turns its own test red and still builds
# under -D warnings. The rest of the clean's and the after-merge tests run on Windows too
# (cargo test). Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-anchors reads only $1..$9 of a function: one wrapper per file
wh() { python3 -I scripts/knife.py crates/aib-sys/src/winhold.rs "$1" "$2" --expect-fail "winhold::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "winhold::tests::$3"; }
wf() { python3 -I scripts/knife.py crates/aib-sys/src/fileid.rs "$1" "$2" --expect-fail "fileid::tests::$3" \
  -- cargo test -p aib-sys --locked --lib "fileid::tests::$3"; }
# WHD2 a held folder shares its deletion: it can be renamed and another put in its place
wh '    const STAYS: u32 = 3;' '    const STAYS: u32 = 7;' a_held_folder_stays_and_a_junction_is_refused
# WHD3 what is opened through a junction is taken as the held folder's own
wh '            if at.get(..cut) == Some(self.real.as_slice()) {' '            if at.get(..cut) == Some(self.real.as_slice()) || !self.real.is_empty() {' a_held_folder_stays_and_a_junction_is_refused
# WHD7 a name that only begins as the file's own is taken as it (where it is used, Held::holds, only
# a disk that makes short names can tell: WHD2's test asks it there, no knife)
wh '    real.len() == asked.len() && real' '    real.len() >= asked.len() && real' a_short_name_is_not_the_files_own
# WHD4 a junction is held as a folder
wh '            if !plain_dir(m) {' '            if !plain_dir(m) && path.as_os_str().is_empty() {' a_held_folder_stays_and_a_junction_is_refused
# WHD5 a rename replaces the file there
wf '    bytes[at..at + 4].copy_from_slice(&said.to_ne_bytes());' '    bytes[0] = 1; bytes[at..at + 4].copy_from_slice(&said.to_ne_bytes());' an_open_file_is_renamed_never_over_another_and_removed
# WHD6 a read-only file is not removed
wf '            | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,' '            | (FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE & 0),' an_open_file_is_renamed_never_over_another_and_removed
