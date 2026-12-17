#!/usr/bin/env bash
# aib-knives: os=any
# PL1–PL5 (18992 12-18; 9ad07 q_00d1ec79 CPU design 1, conditions a–c): ledger_cards lists
# pending again only when the folder's own mtime moved; a listing of a folder changed under
# 2 s ago is not kept; the cards read the same as listing every time; a new, a removed and an
# in-place written file show at the next list. Each, broken, turns its own test red and still
# builds under -D warnings. Run from the repo root.
# Not knifed alone: the per-file stat on every list (in_place_write_missed) has no cheaper
# mutant that still builds without dead code; the test checks it.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# the test names written out: the knife contract reads only $1..$9
pl() { python3 -I scripts/knife.py crates/aibd/src/ledger_cards.rs "$1" "$2" --expect-fail "ledger_cards::tests::$3" \
        -- cargo test -p aibd --locked --lib "ledger_cards::tests::$3"; }
# PL1 a kept listing is never used again: the folder is read on every list (reason: unchanged_folder_reread)
pl '        Some(l) if l.mtime == Some(mtime) => return l.names.clone(),' \
   '        Some(l) if l.mtime == Some(mtime) && l.reads == 0 => return l.names.clone(),' \
   pending_is_listed_again_only_when_it_changes
# PL2 a kept listing is used whatever the folder's mtime (reason: new_file_missed)
pl '        Some(l) if l.mtime == Some(mtime) => return l.names.clone(),' \
   '        Some(l) if l.mtime.is_some() || l.mtime == Some(mtime) => return l.names.clone(),' \
   pending_is_listed_again_only_when_it_changes
# PL3 a listing of a folder changed under 2 s ago is kept (reason: young_listing_kept)
pl '    let keep = now.duration_since(mtime).is_ok_and(|age| age >= FRESH);' \
   '    let keep = now.duration_since(mtime).is_ok_and(|age| age >= FRESH || age < FRESH);' \
   a_listing_of_a_folder_changed_under_two_seconds_ago_is_not_kept
# PL4 the listing keeps only the reviews (reason: listing_differs)
pl 'const LISTED: [&str; 2] = ["REVIEW-", "HANDOFF-"];' 'const LISTED: [&str; 2] = ["REVIEW-", "HANDOFF-~"];' \
   pending_is_listed_again_only_when_it_changes
# PL5 the listing drops names the old read kept (reason: listing_differs)
pl "            .filter(|n| LISTED.iter().any(|p| n.starts_with(p)) && !n.contains(['/', '\\\\']))" \
   "            .filter(|n| LISTED.iter().any(|p| n.starts_with(p)) && !n.contains(['/', '\\\\']) && !n.ends_with(\".txt\"))" \
   pending_is_listed_again_only_when_it_changes
echo "knives-pending-listing: 全咬"
