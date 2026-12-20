#!/usr/bin/env bash
# aib-knives: os=unix
# XS1–XS7 (msg_supersede.rs; 18992 12-18; r46 DESIGN-msg-need-wake r2 §1 A3, afb95 REVIEW §5-2
# and appendix): a seat's new letter of a working kind supersedes only that same sender's (row
# key) live letters of the same kind to the same seat; never the person's, never one on hold or
# closed; a queued one is archived, one the seat has only marked. Each rule, broken, turns its own
# test red. Run from the repo root.
set -eo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
xs() { python3 -I scripts/knife.py crates/aibd/src/msg_supersede.rs "$1" "$2" --expect-fail "$3" \
        -- cargo test -p aibd --locked --lib "msg_supersede::tests::$3"; }
# XS1 (MN5) another sender's letter is superseded
xs '        .filter(|r| r.message_id != new_id && r.from_key == from_key)' \
   '        .filter(|r| r.message_id != new_id && !from_key.is_empty())' \
   only_the_same_senders_letter_of_the_same_working_kind_is_superseded
# XS2 (§5-2) the person's letter is superseded
xs '        .filter(|r| s(r, "sender_kind").as_deref() == Some("seat"))' \
   '        .filter(|r| s(r, "sender_kind").as_deref() != Some("system"))' \
   only_the_same_senders_letter_of_the_same_working_kind_is_superseded
# XS3 (MN5) another kind is superseded
xs '        .filter(|r| s(r, "kind").as_deref() == Some(kind))' \
   '        .filter(|r| s(r, "kind").is_some() && !kind.is_empty())' \
   only_the_same_senders_letter_of_the_same_working_kind_is_superseded
# XS4 (MN5) a plain letter or a notice supersedes
xs $'    if !SUPERSEDE_KINDS.contains(&kind) {\n        return Vec::new();\n    }\n    let s = ' \
   $'    if kind.is_empty() && !SUPERSEDE_KINDS.contains(&kind) {\n        return Vec::new();\n    }\n    let s = ' \
   only_the_same_senders_letter_of_the_same_working_kind_is_superseded
# XS5 (MN11) a letter on hold for the person is superseded
xs '["queued", "claimed", "delivered", "read"];' '["queued", "hold_human", "delivered", "read"];' \
   a_held_or_closed_letter_is_never_superseded
# XS6 (MN6) a read letter is archived too
xs '    let mut it = if status == "queued" {' '    let mut it = if status != "done" {' \
   a_queued_letter_is_archived_and_a_read_one_only_marked
# XS7 (MN6) a queued letter stays queued
xs '            Decision::Allow(o) => o.item,' '            Decision::Allow(o) => o.item.into_iter().filter(|_| false).chain(item.clone()).collect(),' \
   a_queued_letter_is_archived_and_a_read_one_only_marked
