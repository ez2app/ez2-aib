#!/usr/bin/env bash
# aib-knives: os=unix
# Bridge sender tier knives BT1a–BT5, BT1c, BT3c (DESIGN-bridge-sender-tier-6770f-1203; 3e53b REVIEW-design-bridge-tier-r0 L1 / N4):
# a 1.x letter to a moved dgrs seat is judged dgrs only when the row is the mirror's and its ledger letter matches,
# the sender is a seat of the cabin in bridge.json, a live dgrs seat there, and the receiver stands for that code.
# Each condition, broken, turns its own test red. Run from the repo root.
set -eo pipefail
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
# knife-spec reads only $1..$9 of a function (no default-value form): one wrapper per test target
bt() { python3 -I scripts/knife.py crates/aibd/src/bridge_tier.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "$3"; }
bi() { python3 -I scripts/knife.py crates/aibd/src/seat_send.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --test seat_bridge_dgrs "$3"; }
# BT1a a row any writer made counts as the mirror's
bt '    row.idem_owner.as_deref() == Some(crate::import::OWNER)' \
   '    (true || row.idem_owner.as_deref() == Some(crate::import::OWNER)) // knife' \
   a_row_not_shaped_by_the_mirror_has_no_tier
# BT1b the ledger letter need not be the row's
bt '        && t(letter, "id") == dm_id' \
   '        && (true || t(letter, "id") == dm_id) // knife' \
   a_row_whose_ledger_letter_is_gone_or_other_has_no_tier
# BT2a a person's row counts as a seat's
bt '    s(&row.item, "sender_kind") == "seat"' \
   '    (true || s(&row.item, "sender_kind") == "seat") // knife' \
   a_person_or_another_cabin_has_no_tier
# BT2b another cabin's seat counts as this cabin's
bt '        && t(letter, "sender_hub") == format!("{HUB_PREFIX}{cabin}")' \
   '        && (true || t(letter, "sender_hub") == format!("{HUB_PREFIX}{cabin}")) // knife' \
   a_person_or_another_cabin_has_no_tier
# BT3a a sender not a live dgrs seat counts
bt '    !from.is_empty() && live_dgrs.iter().any(|c| c == from)' \
   '    !from.is_empty() && (true || live_dgrs.iter().any(|c| c == from)) // knife' \
   a_sender_not_a_live_dgrs_seat_has_no_tier
# BT3b a 1.x seat file of any mode counts as dgrs
bt '        .filter(|v| t(v, "mode") == DGRS)' \
   '        .filter(|v| true || t(v, "mode") == DGRS) // knife' \
   only_dgrs_seat_files_of_the_cabin_count
# BT4 a receiver that does not stand for that code counts
bt '    !dm_to.is_empty() && moved_code == Some(dm_to)' \
   '    !dm_to.is_empty() && (true || moved_code == Some(dm_to)) // knife' \
   a_receiver_not_moved_from_that_code_has_no_tier
# BT5 redeliver never asks the tier (the bridge letter is refused again)
bi '                        crate::bridge_tier::tier(&row, &to, &f).map(str::to_owned)' \
   '                        crate::bridge_tier::tier(&row, &to, &f).map(str::to_owned).filter(|_| false) // knife' \
   a_dgrs_seats_letter_crosses_to_a_moved_dgrs_seat_and_a_safe_ones_does_not
# BT1c a ledger letter from another seat than the row's counts (f163c REVIEW-bridgetier N1)
bt '        && crate::dm_import::sender_of(letter).as_deref() == Some(from)' \
   '        && (true || crate::dm_import::sender_of(letter).as_deref() == Some(from)) // knife' \
   a_row_whose_ledger_letter_is_gone_or_other_has_no_tier
# BT3c a seat file that is a link or too big is read (3e53b REVIEW-bridgetier N2)
bt '            std::fs::symlink_metadata(f.path()).is_ok_and(|m| m.is_file() && m.len() <= SEAT_MAX)' \
   '            std::fs::symlink_metadata(f.path()).is_ok_and(|m| true || (m.is_file() && m.len() <= SEAT_MAX)) // knife' \
   a_seat_file_that_is_a_link_or_too_big_is_not_read
