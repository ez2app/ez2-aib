#!/usr/bin/env bash
# aib-knives: os=unix
# PV1–PV4 (18992 12-16; 9ad07 r41 ledger #10, Andy saw 1 project in a preview): the preview gets
# copies of the owner's project cards and library index made by this aibd; a link is never
# followed, the library itself is never handed, an unsafe brain path is not made.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
pv() { python3 -I scripts/knife.py crates/aibd/src/preview.rs "$1" "$2" \
  --expect-fail "$3" -- cargo test -p aibd --locked --lib "preview::copy_tests::$3"; }
# PV1 a link taken as a plain file (reason: link_followed)
pv '    std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && m.len() <= max)' '    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= max)' the_preview_gets_a_copy_of_the_library_index_never_the_library
# PV2 a project folder that is a link copied (reason: copied_count)
pv '        let is_dir = std::fs::symlink_metadata(&folder).is_ok_and(|m| m.is_dir());' '        let is_dir = std::fs::metadata(&folder).is_ok_and(|m| m.is_dir());' the_preview_gets_a_copy_of_the_project_cards_never_the_originals
# PV3 the library itself handed to the preview (reason: library_itself_handed)
pv $'    Some(copy)\n}' $'    Some(root.to_path_buf()).filter(|_| copy.is_dir())\n}' the_preview_gets_a_copy_of_the_library_index_never_the_library
# PV4 an unsafe brain path made (reason: unsafe_path_made)
pv '        if active && aib_store::brain_notes::rel_path_ok(p) {' '        if active && (aib_store::brain_notes::rel_path_ok(p) || p.starts_with("..")) {' the_preview_gets_a_copy_of_the_library_index_never_the_library
